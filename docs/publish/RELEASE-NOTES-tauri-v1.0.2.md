# Reclone Pro Rust 1.0.2 — 2026-12-22

<div dir="rtl">

> **ב-Mac, בפעם הראשונה:** התוכנה עוד לא רשומה אצל Apple, ולכן ה-Mac חוסם אותה בפתיחה הראשונה. זה קורה רק פעם אחת:
> 1. פותחים את התוכנה, ובהודעה שמופיעה לוחצים **סיום**.
> 2. נכנסים ל**הגדרות המערכת** ← **פרטיות ואבטחה**, גוללים למטה ולוחצים **פתח בכל זאת** ליד Reclone Pro Rust.
> 3. מאשרים עם הסיסמה של ה-Mac או טביעת האצבע, ולוחצים שוב **פתח בכל זאת**.

### תיקונים

- **סרטונים מהענן מתנגנים.** קודם סרטון מ-Google Drive נשאר על "מוריד מהענן לתצוגה…" ולא התחיל. עכשיו הוא מתחיל אחרי כמה שניות, בלי להוריד את כל הקובץ.
- **מעבר מרשימה לריבועים.** אחרי גלילה למטה ברשימה ומעבר לתצוגת ריבועים, נשארו על המסך שורות מהרשימה במקום הריבועים. זה תוקן.
- **אשף מפתח Google:** הסבר מה עושים כשגוגל דורשת אימות דו-שלבי, מה עושים כשמסך ההסכמה כבר מוגדר בפרויקט, ושורה נפרדת לכל חלק בדף של גוגל.

### קבצים

| מערכת | קובץ |
|---|---|
| macOS, מעבד Apple (M1 ומעלה) | `Reclone.Pro.Rust_1.0.2_aarch64.dmg` |
| macOS, מעבד Intel | `Reclone.Pro.Rust_1.0.2_x64.dmg` |
| Windows (רוב המחשבים) | `Reclone.Pro.Rust_1.0.2_x64-setup.exe` |
| Windows במעבד ARM | `Reclone.Pro.Rust_1.0.2_arm64-setup.exe` |
| Linux | `Reclone.Pro.Rust_1.0.2_amd64.AppImage` או `Reclone.Pro.Rust_1.0.2_amd64.deb` |

קובצי ה-`.sig`, ה-`.app.tar.gz` וה-`latest.json` משמשים את מנגנון העדכונים, ולא צריך אותם להתקנה. טביעות האצבע (SHA-256) של כל הקבצים נמצאות ב-`SHA256SUMS.txt`.

</div>

---

## English

> **On a Mac, the first time:** the app is not registered with Apple yet, so macOS blocks it the first time you open it. This happens only once:
> 1. Open the app and click **Done** on the message.
> 2. Go to **System Settings → Privacy & Security**, scroll down and click **Open Anyway** next to Reclone Pro Rust.
> 3. Confirm with your Mac password or Touch ID, then click **Open Anyway** again.

### Fixed

- **Cloud videos play.** A video from Google Drive used to stay on "Downloading from the cloud for preview…" and never start. It now starts after a few seconds, without downloading the whole file.
- **Switching from list to icons.** After scrolling down a list and switching to icon view, rows from the list stayed on screen instead of the icons. Fixed.
- **Google key wizard:** what to do when Google asks for 2-step verification, what to do when the consent screen is already set up in the project, and one line for each section of Google's page.

### Files

| System | File |
|---|---|
| macOS, Apple Silicon (M1 or later) | `Reclone.Pro.Rust_1.0.2_aarch64.dmg` |
| macOS, Intel | `Reclone.Pro.Rust_1.0.2_x64.dmg` |
| Windows, x64 (most PCs) | `Reclone.Pro.Rust_1.0.2_x64-setup.exe` |
| Windows, ARM | `Reclone.Pro.Rust_1.0.2_arm64-setup.exe` |
| Linux, x64 | `Reclone.Pro.Rust_1.0.2_amd64.AppImage` or `Reclone.Pro.Rust_1.0.2_amd64.deb` |

The `.sig` and `.app.tar.gz` files and `latest.json` are for the built-in updater; you do not need them to install. SHA-256 checksums of every file are in `SHA256SUMS.txt`.
