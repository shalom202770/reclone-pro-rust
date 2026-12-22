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

/// Cloud request: proxied to the engine with its password.
///
/// Players read a file in many tiny ranges (QuickTime / MP4 parsing reads 8 bytes at a time while it walks the file's
/// boxes), and every request to the engine is a new Google Drive download that takes 1–3 s. So ranged requests are
/// served from a small memory cache of 2 MB blocks: a miss fetches the whole missing span in one engine request, the
/// tiny reads that follow are answered from memory. An open-ended range is capped so a huge video is never read into
/// memory in one piece. Requests without a Range header are passed through as before.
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
    let key = format!("{remote}\u{0}{path}");
    let range = request.headers().get(header::RANGE).and_then(|v| v.to_str().ok()).map(str::trim).map(str::to_string);
    let Some(range) = range else {
        return pass_through(engine, &url, &auth, None, &path).await;
    };
    let Some(spec) = range.strip_prefix("bytes=").filter(|r| !r.contains(',')) else {
        return pass_through(engine, &url, &auth, Some(range.clone()), &path).await;
    };
    let size = block_cache::size(&key);
    // "bytes=-n" (the last n bytes) needs the file size; until it is known, ask the engine directly
    let (start, end) = match spec.split_once('-') {
        Some(("", n)) => match (n.parse::<u64>(), size) {
            (Ok(n), Some(sz)) if n > 0 && sz > 0 => (sz.saturating_sub(n), sz - 1),
            _ => return pass_through(engine, &url, &auth, Some(range.clone()), &path).await,
        },
        Some((a, b)) => match (a.parse::<u64>(), b) {
            (Ok(a), "") => (a, a + MAX_CHUNK - 1),
            (Ok(a), b) => match b.parse::<u64>() {
                Ok(b) if b >= a => (a, b.min(a + MAX_CHUNK - 1)),
                _ => return status(StatusCode::RANGE_NOT_SATISFIABLE),
            },
            _ => return status(StatusCode::RANGE_NOT_SATISFIABLE),
        },
        None => return status(StatusCode::RANGE_NOT_SATISFIABLE),
    };
    if let Some(sz) = size {
        if start >= sz {
            return status(StatusCode::RANGE_NOT_SATISFIABLE);
        }
    }
    let end = size.map_or(end, |sz| end.min(sz - 1));
    // fetch the missing blocks of [start, end] in one engine request
    if let Some((m0, m1)) = block_cache::missing(&key, start / BLOCK, end / BLOCK) {
        let from = m0 * BLOCK;
        let to = (m1 + 1) * BLOCK - 1;
        let req = engine.http().get(&url).header(header::AUTHORIZATION, &auth).header(header::RANGE, format!("bytes={from}-{to}"));
        let Ok(res) = req.send().await else {
            return status(StatusCode::BAD_GATEWAY);
        };
        if res.status() == reqwest::StatusCode::RANGE_NOT_SATISFIABLE {
            return status(StatusCode::RANGE_NOT_SATISFIABLE);
        }
        if res.status() != reqwest::StatusCode::PARTIAL_CONTENT {
            // the engine did not answer with a piece: fall back to asking it for exactly what the player wanted
            return pass_through(engine, &url, &auth, Some(range.clone()), &path).await;
        }
        let total = res
            .headers()
            .get(header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit_once('/'))
            .and_then(|(_, t)| t.parse::<u64>().ok());
        let ct = res.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        let Ok(body) = res.bytes().await else {
            return status(StatusCode::BAD_GATEWAY);
        };
        block_cache::put(&key, from, &body, total, &ct);
    }
    let Some(sz) = block_cache::size(&key) else {
        return pass_through(engine, &url, &auth, Some(range.clone()), &path).await;
    };
    if start >= sz {
        return status(StatusCode::RANGE_NOT_SATISFIABLE);
    }
    let end = end.min(sz - 1);
    let Some(body) = block_cache::read(&key, start, end) else {
        return pass_through(engine, &url, &auth, Some(range.clone()), &path).await;
    };
    let ct = block_cache::content_type(&key);
    base(StatusCode::PARTIAL_CONTENT)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_TYPE, if ct.is_empty() || ct == "application/octet-stream" { mime_of(&path).to_string() } else { ct })
        .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{sz}"))
        .header(header::CONTENT_LENGTH, body.len())
        .body(body)
        .unwrap_or_default()
}

/// One engine request answered as it came back (an open-ended range is capped at MAX_CHUNK).
async fn pass_through(engine: &crate::rcd::Engine, url: &str, auth: &str, range: Option<String>, path: &str) -> Response<Vec<u8>> {
    let mut req = engine.http().get(url).header(header::AUTHORIZATION, auth);
    if let Some(range) = range {
        let range = match range.strip_prefix("bytes=").and_then(|r| r.strip_suffix('-')) {
            Some(start) if start.parse::<u64>().is_ok() && !start.contains(',') => {
                let s: u64 = start.parse().unwrap_or(0);
                format!("bytes={s}-{}", s + MAX_CHUNK - 1)
            }
            _ => range,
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
    b = b.header(header::CONTENT_TYPE, if ct.is_empty() || ct == "application/octet-stream" { mime_of(path) } else { ct });
    if let Some(cr) = headers.get(header::CONTENT_RANGE).and_then(|v| v.to_str().ok()) {
        b = b.header(header::CONTENT_RANGE, cr);
    }
    b.header(header::CONTENT_LENGTH, body.len()).body(body.to_vec()).unwrap_or_default()
}

/// Drop what is in memory of a cloud file (it was just replaced).
pub fn forget(remote: &str, path: &str) {
    block_cache::remove(&format!("{remote}\u{0}{path}"), std::time::Duration::ZERO);
}

/// Same, when it was first read more than a minute ago: the file may have changed in the cloud since.
pub fn forget_if_old(remote: &str, path: &str) {
    block_cache::remove(&format!("{remote}\u{0}{path}"), std::time::Duration::from_secs(60));
}

/// Size of one cached piece of a cloud file.
const BLOCK: u64 = 2 * 1024 * 1024;

/// Recently read 2 MB pieces of cloud files, so a player's many small reads do not each go to the cloud.
mod block_cache {
    use super::BLOCK;
    use std::collections::{HashMap, VecDeque};
    use std::sync::{Arc, Mutex, OnceLock};
    use std::time::{Duration, Instant};

    /// Memory the cache may use; the oldest pieces are dropped first.
    const LIMIT: usize = 64 * 1024 * 1024;

    #[derive(Default)]
    struct FileEntry {
        since: Option<Instant>,
        size: Option<u64>,
        content_type: String,
        blocks: HashMap<u64, Arc<Vec<u8>>>,
    }

    #[derive(Default)]
    struct Cache {
        files: HashMap<String, FileEntry>,
        order: VecDeque<(String, u64)>,
        bytes: usize,
    }

    fn cache() -> &'static Mutex<Cache> {
        static C: OnceLock<Mutex<Cache>> = OnceLock::new();
        C.get_or_init(Default::default)
    }

    pub fn size(key: &str) -> Option<u64> {
        cache().lock().ok()?.files.get(key)?.size
    }

    pub fn content_type(key: &str) -> String {
        cache().lock().ok().and_then(|c| c.files.get(key).map(|f| f.content_type.clone())).unwrap_or_default()
    }

    /// The first and last missing block between `b0` and `b1` (inclusive), or None when all are in memory.
    pub fn missing(key: &str, b0: u64, b1: u64) -> Option<(u64, u64)> {
        let c = cache().lock().ok()?;
        let have = |b: u64| c.files.get(key).is_some_and(|f| f.blocks.contains_key(&b));
        let first = (b0..=b1).find(|&b| !have(b))?;
        let last = (b0..=b1).rev().find(|&b| !have(b))?;
        Some((first, last))
    }

    /// Store `data`, which starts at byte `from` (a block boundary), cut into blocks.
    pub fn put(key: &str, from: u64, data: &[u8], total: Option<u64>, content_type: &str) {
        let Ok(mut c) = cache().lock() else { return };
        let c = &mut *c;
        let entry = c.files.entry(key.to_string()).or_default();
        entry.since.get_or_insert_with(Instant::now);
        if total.is_some() {
            entry.size = total;
        }
        if !content_type.is_empty() {
            entry.content_type = content_type.to_string();
        }
        for (i, chunk) in data.chunks(BLOCK as usize).enumerate() {
            let b = from / BLOCK + i as u64;
            // a short block is only complete at the end of the file
            let complete = chunk.len() as u64 == BLOCK || entry.size.is_some_and(|sz| b * BLOCK + chunk.len() as u64 >= sz);
            if !complete {
                continue;
            }
            if entry.blocks.insert(b, Arc::new(chunk.to_vec())).is_none() {
                c.order.push_back((key.to_string(), b));
                c.bytes += chunk.len();
            }
        }
        while c.bytes > LIMIT {
            let Some((k, b)) = c.order.pop_front() else { break };
            if let Some(f) = c.files.get_mut(&k) {
                if let Some(v) = f.blocks.remove(&b) {
                    c.bytes -= v.len();
                }
            }
        }
    }

    /// Forget a file whose first piece was read at least `age` ago.
    pub fn remove(key: &str, age: Duration) {
        let Ok(mut c) = cache().lock() else { return };
        if c.files.get(key).and_then(|f| f.since).is_none_or(|t| t.elapsed() < age) {
            return;
        }
        if let Some(f) = c.files.remove(key) {
            c.bytes -= f.blocks.values().map(|b| b.len()).sum::<usize>();
            c.order.retain(|(k, _)| k != key);
        }
    }

    /// Bytes `start..=end` from memory, or None if a piece is missing.
    pub fn read(key: &str, start: u64, end: u64) -> Option<Vec<u8>> {
        let c = cache().lock().ok()?;
        let f = c.files.get(key)?;
        let mut out = Vec::with_capacity((end - start + 1) as usize);
        let mut pos = start;
        while pos <= end {
            let b = pos / BLOCK;
            let block = f.blocks.get(&b)?;
            let off = (pos - b * BLOCK) as usize;
            if off >= block.len() {
                return None;
            }
            let take = ((end - pos + 1) as usize).min(block.len() - off);
            out.extend_from_slice(&block[off..off + take]);
            pos += take as u64;
        }
        Some(out)
    }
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
    #[test]
    fn block_cache_reads_across_blocks_and_file_end() {
        let bs = BLOCK as usize;
        let data: Vec<u8> = (0..(bs * 2 + 100)).map(|i| (i % 251) as u8).collect();
        let total = data.len() as u64;
        let key = "test\u{0}a.mov";
        assert_eq!(block_cache::missing(key, 0, 2), Some((0, 2)));
        block_cache::put(key, 0, &data, Some(total), "video/quicktime");
        assert_eq!(block_cache::size(key), Some(total));
        assert_eq!(block_cache::missing(key, 0, 2), None);
        assert_eq!(block_cache::read(key, 0, 7).unwrap(), data[0..8].to_vec());
        let a = BLOCK - 4;
        assert_eq!(block_cache::read(key, a, a + 9).unwrap(), data[a as usize..a as usize + 10].to_vec());
        assert_eq!(block_cache::read(key, total - 5, total - 1).unwrap(), data[data.len() - 5..].to_vec());
        assert!(block_cache::read(key, total, total).is_none());
        assert_eq!(block_cache::content_type(key), "video/quicktime");
    }

    #[test]
    fn block_cache_forgets_a_replaced_file() {
        let key = "test\u{0}c.mov";
        block_cache::put(key, 0, &[7u8; 100], Some(100), "");
        block_cache::remove(key, std::time::Duration::from_secs(60)); // just read: kept
        assert!(block_cache::read(key, 0, 9).is_some());
        forget("test", "c.mov");
        assert!(block_cache::read(key, 0, 9).is_none());
        assert_eq!(block_cache::size(key), None);
    }

    #[test]
    fn block_cache_skips_a_cut_block() {
        let key = "test\u{0}b.mov";
        // half a block that is not the end of a 10 MB file: not stored, so it is fetched again later
        block_cache::put(key, 0, &vec![1u8; (BLOCK / 2) as usize], Some(10 * BLOCK), "");
        assert_eq!(block_cache::missing(key, 0, 0), Some((0, 0)));
    }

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
