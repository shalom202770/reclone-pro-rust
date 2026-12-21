//! Cleans a public share link the way Air Explorer does, without ever breaking it. Port of `electron/shareLink.ts`;
//! the tests are every case of `e2e/shareLink.spec.ts`.
//!  - Only Google hosts are touched, and only Google's tracking parameter `usp` is removed.
//!  - Drive folder / file links get their short canonical form; a `resourcekey` is kept.
//!  - rclone's `drive.google.com/open?id=<ID>` becomes canonical when the caller knows folder or file.
//!  - Every other provider is returned untouched (their parameters are part of the address).

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC};
use url::Url;

/// What JavaScript's `encodeURIComponent` leaves alone.
const ENCODE_URI_COMPONENT: &AsciiSet =
    &NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'!').remove(b'~').remove(b'*').remove(b'\'').remove(b'(').remove(b')');

fn is_google(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    h == "google.com" || h.ends_with(".google.com")
}

fn id_ok(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub fn clean(raw: &str, is_dir: Option<bool>) -> String {
    let raw = raw.trim();
    let Ok(mut url) = Url::parse(raw) else { return raw.to_string() };
    if !matches!(url.scheme(), "http" | "https") || !url.host_str().is_some_and(is_google) {
        return raw.to_string();
    }
    // like URLSearchParams.delete: the query is always written again (spaces become "+")
    let pairs: Vec<(String, String)> = url.query_pairs().filter(|(k, _)| k != "usp").map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
    if url.query().is_some() {
        if pairs.is_empty() {
            url.set_query(None);
        } else {
            url.query_pairs_mut().clear().extend_pairs(pairs.iter());
        }
    }

    if url.host_str().map(str::to_ascii_lowercase).as_deref() == Some("drive.google.com") {
        let get = |name: &str| pairs.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone());
        let keep = get("resourcekey")
            .map(|k| format!("?resourcekey={}", percent_encoding::utf8_percent_encode(&k, ENCODE_URI_COMPONENT)))
            .unwrap_or_default();
        let segs: Vec<&str> = url.path().trim_end_matches('/').trim_start_matches('/').split('/').collect();

        // /drive/folders/<ID> or /drive/u/<n>/folders/<ID>
        let folder = match segs.as_slice() {
            ["drive", "folders", id] => Some(*id),
            ["drive", "u", n, "folders", id] if n.bytes().all(|b| b.is_ascii_digit()) => Some(*id),
            _ => None,
        };
        if let Some(id) = folder.filter(|i| id_ok(i)) {
            return format!("https://drive.google.com/drive/folders/{id}{keep}");
        }
        // /file/d/<ID>[/view|edit|preview]
        let file = match segs.as_slice() {
            ["file", "d", id] => Some(*id),
            ["file", "d", id, "view" | "edit" | "preview"] => Some(*id),
            _ => None,
        };
        if let Some(id) = file.filter(|i| id_ok(i)) {
            return format!("https://drive.google.com/file/d/{id}/view{keep}");
        }
        // what rclone prints: /open?id=<ID> (nothing else but resourcekey)
        if url.path() == "/open" {
            let only_id = pairs.iter().all(|(k, _)| k == "id" || k == "resourcekey");
            if let (Some(id), true, Some(dir)) = (get("id"), only_id, is_dir) {
                if id_ok(&id) {
                    return if dir {
                        format!("https://drive.google.com/drive/folders/{id}{keep}")
                    } else {
                        format!("https://drive.google.com/file/d/{id}/view{keep}")
                    };
                }
            }
        }
    }
    url.to_string()
}

#[cfg(test)]
mod tests {
    use super::clean;
    const ID: &str = "1M5IF-QGrst5PymZb9anolabnJ2Lqvs_3";

    #[test]
    fn drive_folder() {
        let want = format!("https://drive.google.com/drive/folders/{ID}");
        assert_eq!(clean(&format!("https://drive.google.com/drive/folders/{ID}?usp=sharing"), None), want);
        assert_eq!(clean(&format!("https://drive.google.com/drive/folders/{ID}?usp=drive_link"), None), want);
        assert_eq!(clean(&format!("https://drive.google.com/drive/u/0/folders/{ID}?usp=drivesdk"), None), want);
        assert_eq!(clean(&want, None), want);
    }

    #[test]
    fn drive_file() {
        let want = format!("https://drive.google.com/file/d/{ID}/view");
        assert_eq!(clean(&format!("https://drive.google.com/file/d/{ID}/view?usp=sharing"), None), want);
        assert_eq!(clean(&format!("https://drive.google.com/file/d/{ID}/view?usp=drive_link"), None), want);
        assert_eq!(clean(&format!("https://drive.google.com/file/d/{ID}/edit?usp=drivesdk"), None), want);
        assert_eq!(clean(&format!("https://drive.google.com/file/d/{ID}"), None), want);
    }

    #[test]
    fn resourcekey_kept() {
        assert_eq!(
            clean(&format!("https://drive.google.com/drive/folders/{ID}?usp=sharing&resourcekey=0-abcDEF"), None),
            format!("https://drive.google.com/drive/folders/{ID}?resourcekey=0-abcDEF")
        );
        assert_eq!(
            clean(&format!("https://drive.google.com/file/d/{ID}/view?resourcekey=0-abcDEF&usp=sharing"), None),
            format!("https://drive.google.com/file/d/{ID}/view?resourcekey=0-abcDEF")
        );
    }

    #[test]
    fn open_id() {
        assert_eq!(clean(&format!("https://drive.google.com/open?id={ID}"), None), format!("https://drive.google.com/open?id={ID}"));
        assert_eq!(clean(&format!("https://drive.google.com/open?id={ID}&usp=drive_fs"), None), format!("https://drive.google.com/open?id={ID}"));
        assert_eq!(clean(&format!("https://drive.google.com/open?id={ID}"), Some(true)), format!("https://drive.google.com/drive/folders/{ID}"));
        assert_eq!(clean(&format!("https://drive.google.com/open?id={ID}&usp=drive_fs"), Some(true)), format!("https://drive.google.com/drive/folders/{ID}"));
        assert_eq!(clean(&format!("https://drive.google.com/open?id={ID}"), Some(false)), format!("https://drive.google.com/file/d/{ID}/view"));
        assert_eq!(
            clean(&format!("https://drive.google.com/open?id={ID}&resourcekey=0-k"), Some(false)),
            format!("https://drive.google.com/file/d/{ID}/view?resourcekey=0-k")
        );
    }

    #[test]
    fn other_parameters_untouched() {
        assert_eq!(clean(&format!("https://drive.google.com/uc?id={ID}&export=download"), Some(false)), format!("https://drive.google.com/uc?id={ID}&export=download"));
        assert_eq!(clean(&format!("https://drive.google.com/open?id={ID}&authuser=1"), Some(true)), format!("https://drive.google.com/open?id={ID}&authuser=1"));
        assert_eq!(clean("https://drive.google.com/open?id=has space", Some(true)), "https://drive.google.com/open?id=has+space");
    }

    #[test]
    fn docs_only_usp() {
        assert_eq!(clean(&format!("https://docs.google.com/document/d/{ID}/edit?usp=sharing"), None), format!("https://docs.google.com/document/d/{ID}/edit"));
        assert_eq!(clean(&format!("https://docs.google.com/spreadsheets/d/{ID}/edit?gid=0&usp=sharing"), None), format!("https://docs.google.com/spreadsheets/d/{ID}/edit?gid=0"));
    }

    #[test]
    fn other_providers() {
        for u in [
            "https://www.dropbox.com/scl/fo/abc123/xyz?rlkey=k3yK3Y&dl=0",
            "https://bucket.s3.amazonaws.com/file.zip?X-Amz-Algorithm=AWS4-HMAC-SHA256&X-Amz-Signature=deadbeef&usp=keepme",
            "https://1drv.ms/f/s!AbCdEf?e=Zzz",
        ] {
            assert_eq!(clean(u, None), u);
        }
        let fake = format!("https://drive.google.com.evil.example/drive/folders/{ID}?usp=sharing");
        assert_eq!(clean(&fake, None), fake);
    }

    #[test]
    fn not_a_url() {
        assert_eq!(clean("  not a url  ", None), "not a url");
        assert_eq!(clean("", None), "");
    }
}
