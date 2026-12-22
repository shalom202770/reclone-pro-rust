# Reclone Pro Rust 1.0.4 — 2026-12-22

<div dir="rtl">

> **ב-Mac, בפעם הראשונה:** התוכנה עוד לא רשומה אצל Apple, ולכן ה-Mac חוסם אותה בפתיחה הראשונה. זה קורה רק פעם אחת:
> 1. פותחים את התוכנה, ובהודעה שמופיעה לוחצים **סיום**.
> 2. נכנסים ל**הגדרות המערכת** ← **פרטיות ואבטחה**, גוללים למטה ולוחצים **פתח בכל זאת** ליד Reclone Pro Rust.
> 3. מאשרים עם הסיסמה של ה-Mac או טביעת האצבע, ולוחצים שוב **פתח בכל זאת**.

### תיקונים

- **הורדת ffmpeg ב-Windows נכשלה.** שתי סיבות, ושתיהן תוקנו: התוכנה חיפשה את הקובץ במקום שבו כבר לא היה, ובדיקת ההפעלה הראשונה חיכתה פחות מדי זמן (ב-Windows ההפעלה הראשונה יכולה לקחת עשר שניות).
- ההורדה כבר לא תלויה במגבלת הבקשות של GitHub.

### קבצים

| מערכת | קובץ |
|---|---|
| macOS, מעבד Apple (M1 ומעלה) | `Reclone.Pro.Rust_1.0.4_aarch64.dmg` |
| macOS, מעבד Intel | `Reclone.Pro.Rust_1.0.4_x64.dmg` |
| Windows (רוב המחשבים) | `Reclone.Pro.Rust_1.0.4_x64-setup.exe` |
| Windows במעבד ARM | `Reclone.Pro.Rust_1.0.4_arm64-setup.exe` |
| Linux | `Reclone.Pro.Rust_1.0.4_amd64.AppImage` או `Reclone.Pro.Rust_1.0.4_amd64.deb` |

קובצי ה-`.sig`, ה-`.app.tar.gz` וה-`latest.json` משמשים את מנגנון העדכונים, ולא צריך אותם להתקנה. טביעות האצבע (SHA-256) של כל הקבצים נמצאות ב-`SHA256SUMS.txt`.

</div>

---

## English

> **On a Mac, the first time:** the app is not registered with Apple yet, so macOS blocks it the first time you open it. This happens only once:
> 1. Open the app and click **Done** on the message.
> 2. Go to **System Settings → Privacy & Security**, scroll down and click **Open Anyway** next to Reclone Pro Rust.
> 3. Confirm with your Mac password or Touch ID, then click **Open Anyway** again.

### Fixed

- **The ffmpeg download failed on Windows.** Two causes, both fixed: the app looked for the file where it no longer was, and the first-start check waited too short (on Windows the first start can take ten seconds).
- The download no longer depends on GitHub's request limit.

### Files

| System | File |
|---|---|
| macOS, Apple Silicon (M1 or later) | `Reclone.Pro.Rust_1.0.4_aarch64.dmg` |
| macOS, Intel | `Reclone.Pro.Rust_1.0.4_x64.dmg` |
| Windows, x64 (most PCs) | `Reclone.Pro.Rust_1.0.4_x64-setup.exe` |
| Windows, ARM | `Reclone.Pro.Rust_1.0.4_arm64-setup.exe` |
| Linux, x64 | `Reclone.Pro.Rust_1.0.4_amd64.AppImage` or `Reclone.Pro.Rust_1.0.4_amd64.deb` |

The `.sig` and `.app.tar.gz` files and `latest.json` are for the built-in updater; you do not need them to install. SHA-256 checksums of every file are in `SHA256SUMS.txt`.
