//! The language of the engine's own messages (errors, notifications, log lines). The page tells it which language the
//! interface shows (`set_language`), so a user who chose English gets English messages too. Hebrew is the default.

use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn set_english(on: bool) {
    ENGLISH.store(on, Ordering::Relaxed);
}

pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// `tr!("עברית {x}", "English {x}")` → a String in the current language (same arguments as `format!`).
#[macro_export]
macro_rules! tr {
    ($he:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::i18n::english() { format!($en $(, $arg)*) } else { format!($he $(, $arg)*) }
    };
}
