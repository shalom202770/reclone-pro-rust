//! The `reclone-stream` URI scheme: serves files to the page with HTTP byte ranges, so video and audio can be
//! scrubbed (seeking) and PDFs read in pieces. Tauri port of Electron's `local-resource://` and `reclone-stream://`
//! handlers (`electron/main.ts`):
//!   /local?p=<absolute path>          a file on this computer
//!   /cloud?r=<remote>&p=<path>        a cloud file read through the background engine (`rclone rcd --rc-serve`);
//!                                     the engine's password is added here and never reaches the page
//!
//! URL shape (built only by Rust, the page never assembles it):
//!   macOS / Linux: `reclone-stream://localhost/local?p=<percent-encoded absolute path>`
//!   Windows:       `http://reclone-stream.localhost/local?p=<...>`

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use percent_encoding::{percent_decode_str, utf8_percent_encode, NON_ALPHANUMERIC};
use tauri::http::{header, Request, Response, StatusCode};

pub const SCHEME: &str = "reclone-stream";

/// Largest piece sent for one open-ended range request ("bytes=0-"). The player asks again for the rest.
const MAX_CHUNK: u64 = 4 * 1024 * 1024;

fn base_url() -> String {
    if cfg!(windows) {
        format!("http://{SCHEME}.localhost")
    } else {
        format!("{SCHEME}://localhost")
    }
}

/// Address the page can load for a local file.
pub fn local_url(path: &str) -> String {
    format!("{}/local?p={}", base_url(), utf8_percent_encode(path, NON_ALPHANUMERIC))
}

/// Address the page can load for a cloud file (streamed through the engine).
pub fn cloud_url(remote: &str, path: &str) -> String {
    format!("{}/cloud?r={}&p={}", base_url(), utf8_percent_encode(remote, NON_ALPHANUMERIC), utf8_percent_encode(path, NON_ALPHANUMERIC))
}

/// Cloud request: proxied to the engine with its password. An open-ended range is capped so a huge video is never
/// read into memory in one piece.
pub async fn handle_cloud(request: &Request<Vec<u8>>, engine: &crate::rcd::Engine) -> Response<Vec<u8>> {
    if request.method() == tauri::http::Method::OPTIONS {
        return status(StatusCode::NO_CONTENT);
    }
    let q = request.uri().query().unwrap_or("");
    let (Some(remote), Some(path)) = (query_param(q, "r"), query_param(q, "p")) else {
        return status(StatusCode::BAD_REQUEST);
    };
    let Some((engine_base, auth)) = engine.serve_endpoint().await else {
        return status(StatusCode::SERVICE_UNAVAILABLE);
    };
    let enc = |s: &str| utf8_percent_encode(s, NON_ALPHANUMERIC).to_string();
    let file = path.split('/').filter(|x| !x.is_empty()).map(enc).collect::<Vec<_>>().join("/");
    let url = format!("{engine_base}/[{}:]/{file}", enc(&remote));
    let mut req = engine.http().get(url).header(header::AUTHORIZATION, auth);
    if let Some(range) = request.headers().get(header::RANGE).and_then(|v| v.to_str().ok()) {
        let range = match range.trim().strip_prefix("bytes=").and_then(|r| r.strip_suffix('-')) {
            Some(start) if start.parse::<u64>().is_ok() && !start.contains(',') => {
                let s: u64 = start.parse().unwrap_or(0);
                format!("bytes={s}-{}", s + MAX_CHUNK - 1)
            }
            _ => range.to_string(),
        };
        req = req.header(header::RANGE, range);
    }
    let Ok(res) = req.send().await else {
        return status(StatusCode::BAD_GATEWAY);
    };
    let code = StatusCode::from_u16(res.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    let headers = res.headers().clone();
    let Ok(body) = res.bytes().await else {
        return status(StatusCode::BAD_GATEWAY);
    };
    let mut b = base(code).header(header::ACCEPT_RANGES, "bytes");
    let ct = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("");
    b = b.header(header::CONTENT_TYPE, if ct.is_empty() || ct == "application/octet-stream" { mime_of(&path) } else { ct });
    if let Some(cr) = headers.get(header::CONTENT_RANGE).and_then(|v| v.to_str().ok()) {
        b = b.header(header::CONTENT_RANGE, cr);
    }
    b.header(header::CONTENT_LENGTH, body.len()).body(body.to_vec()).unwrap_or_default()
}

pub fn mime_of(path: &str) -> &'static str {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "ogv" => "video/ogg",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "ogg" | "opus" => "audio/ogg",
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

fn query_param(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        (k == key).then(|| percent_decode_str(&v.replace('+', " ")).decode_utf8_lossy().into_owned())
    })
}

/// Parses `bytes=a-b`, `bytes=a-` and `bytes=-n` (the last n bytes). Returns an inclusive range, or None if unsatisfiable.
pub fn parse_range(header_value: &str, size: u64) -> Option<(u64, u64)> {
    let spec = header_value.trim().strip_prefix("bytes=")?;
    let first = spec.split(',').next()?.trim();
    let (a, b) = first.split_once('-')?;
    if size == 0 {
        return None;
    }
    let (start, end) = match (a.trim(), b.trim()) {
        ("", "") => return None,
        ("", n) => {
            let n: u64 = n.parse().ok()?;
            (size.saturating_sub(n), size - 1)
        }
        (s, "") => {
            let s: u64 = s.parse().ok()?;
            (s, (s + MAX_CHUNK - 1).min(size - 1))
        }
        (s, e) => (s.parse().ok()?, e.parse::<u64>().ok()?.min(size - 1)),
    };
    (start <= end && start < size).then_some((start, end))
}

/// The page is served from another origin (`tauri://localhost`, or the Vite dev server), so `fetch()` reads of
/// this scheme (pdf.js, text preview) need CORS headers. Only our own webview can reach this scheme.
fn base(code: StatusCode) -> tauri::http::response::Builder {
    Response::builder()
        .status(code)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::ACCESS_CONTROL_ALLOW_HEADERS, "Range")
        .header(header::ACCESS_CONTROL_EXPOSE_HEADERS, "Content-Range, Content-Length, Accept-Ranges")
}

fn status(code: StatusCode) -> Response<Vec<u8>> {
    base(code).body(Vec::new()).unwrap_or_default()
}

/// Answers one request. Runs on a worker thread (file reads block).
pub fn handle_local(request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let uri = request.uri();
    if request.method() == tauri::http::Method::OPTIONS {
        return status(StatusCode::NO_CONTENT);
    }
    if uri.path() != "/local" {
        return status(StatusCode::NOT_FOUND);
    }
    let Some(path) = uri.query().and_then(|q| query_param(q, "p")) else {
        return status(StatusCode::BAD_REQUEST);
    };
    let Ok(mut file) = File::open(&path) else {
        return status(StatusCode::NOT_FOUND);
    };
    let size = match file.metadata() {
        Ok(m) if m.is_file() => m.len(),
        _ => return status(StatusCode::NOT_FOUND),
    };
    let mime = mime_of(&path);
    let range = request.headers().get(header::RANGE).and_then(|v| v.to_str().ok());

    let Some(range) = range else {
        // whole file (pictures, small PDFs)
        let mut body = Vec::with_capacity(size as usize);
        if file.read_to_end(&mut body).is_err() {
            return status(StatusCode::INTERNAL_SERVER_ERROR);
        }
        return base(StatusCode::OK)
            .header(header::CONTENT_TYPE, mime)
            .header(header::ACCEPT_RANGES, "bytes")
            .header(header::CONTENT_LENGTH, body.len())
            .body(body)
            .unwrap_or_default();
    };

    let Some((start, end)) = parse_range(range, size) else {
        return base(StatusCode::RANGE_NOT_SATISFIABLE)
            .header(header::CONTENT_RANGE, format!("bytes */{size}"))
            .body(Vec::new())
            .unwrap_or_default();
    };
    let len = end - start + 1;
    let mut body = vec![0u8; len as usize];
    if file.seek(SeekFrom::Start(start)).is_err() || file.read_exact(&mut body).is_err() {
        return status(StatusCode::INTERNAL_SERVER_ERROR);
    }
    base(StatusCode::PARTIAL_CONTENT)
        .header(header::CONTENT_TYPE, mime)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, len)
        .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{size}"))
        .body(body)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(parse_range("bytes=0-1", 100), Some((0, 1)));
        assert_eq!(parse_range("bytes=10-", 100), Some((10, 99)));
        assert_eq!(parse_range("bytes=-30", 100), Some((70, 99)));
        assert_eq!(parse_range("bytes=50-500", 100), Some((50, 99)));
        assert_eq!(parse_range("bytes=100-", 100), None);
        assert_eq!(parse_range("bytes=-", 100), None);
        assert_eq!(parse_range("items=0-1", 100), None);
        let big = 100 * 1024 * 1024;
        assert_eq!(parse_range("bytes=0-", big), Some((0, MAX_CHUNK - 1)));
    }

    #[test]
    fn url_round_trip() {
        let p = "/tmp/a b/שלום#?.mp4";
        let url = local_url(p);
        let q = url.split_once('?').unwrap().1;
        assert_eq!(query_param(q, "p").as_deref(), Some(p));
    }
}
