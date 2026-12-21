//! Speed limit with an optional daily "limited hours" window → rclone's `--bwlimit` value.
//! Port of `electron/bwlimit.ts`; the tests are the cases of `e2e/bwlimit.spec.ts`.

use crate::types::TransferSettings;

fn is_limit(v: &str) -> bool {
    !v.is_empty() && v != "0" && v != "Unlimited"
}

fn valid_time(v: &str) -> bool {
    let b = v.as_bytes();
    if b.len() != 5 || b[2] != b':' || !b.iter().enumerate().all(|(i, c)| i == 2 || c.is_ascii_digit()) {
        return false;
    }
    let h = (b[0] - b'0') * 10 + (b[1] - b'0');
    h <= 23 && b[3] <= b'5'
}

/// rclone timetable "HH:MM,UP:DOWN HH:MM,UP:DOWN"; each entry holds until the next one, wrapping at midnight.
/// Returns an empty string when nothing is limited.
pub fn build(s: &TransferSettings) -> String {
    let up = if is_limit(&s.bwlimit_upload) { s.bwlimit_upload.as_str() } else { "off" };
    let down = if is_limit(&s.bwlimit_download) { s.bwlimit_download.as_str() } else { "off" };
    let normal = if up == "off" && down == "off" { "off".to_string() } else { format!("{up}:{down}") };
    if let Some(w) = &s.bw_schedule {
        if w.enabled && is_limit(&w.limit) && valid_time(&w.from) && valid_time(&w.to) && w.from != w.to {
            let mut entries = [(w.from.as_str(), w.limit.clone()), (w.to.as_str(), normal.clone())];
            entries.sort_by(|a, b| a.0.cmp(b.0));
            return entries.iter().map(|(at, v)| format!("{at},{v}")).collect::<Vec<_>>().join(" ");
        }
    }
    if normal == "off" {
        String::new()
    } else {
        normal
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::BwSchedule;

    fn s(down: &str, up: &str, w: Option<(bool, &str, &str, &str)>) -> TransferSettings {
        TransferSettings {
            bwlimit_download: down.into(),
            bwlimit_upload: up.into(),
            bw_schedule: w.map(|(enabled, from, to, limit)| BwSchedule { enabled, from: from.into(), to: to.into(), limit: limit.into() }),
            ..Default::default()
        }
    }

    #[test]
    fn no_limits() {
        assert_eq!(build(&s("0", "0", None)), "");
    }

    #[test]
    fn plain_limits() {
        assert_eq!(build(&s("5M", "1M", None)), "1M:5M");
        assert_eq!(build(&s("5M", "0", None)), "off:5M");
    }

    #[test]
    fn daily_window() {
        let w = Some((true, "08:00", "18:00", "2M"));
        assert_eq!(build(&s("0", "0", w)), "08:00,2M 18:00,off");
        assert_eq!(build(&s("10M", "0", w)), "08:00,2M 18:00,off:10M");
    }

    #[test]
    fn across_midnight() {
        assert_eq!(build(&s("0", "0", Some((true, "22:00", "06:00", "500k")))), "06:00,off 22:00,500k");
    }

    #[test]
    fn ignored_windows() {
        assert_eq!(build(&s("0", "0", Some((false, "08:00", "18:00", "2M")))), "");
        assert_eq!(build(&s("0", "0", Some((true, "8:00", "18:00", "2M")))), "");
        assert_eq!(build(&s("0", "0", Some((true, "08:00", "08:00", "2M")))), "");
    }
}
