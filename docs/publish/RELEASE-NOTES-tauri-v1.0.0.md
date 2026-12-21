# Reclone Pro Rust 1.0.0 — 2026-12-21

<div dir="rtl">

> **ב-Mac, בפעם הראשונה:** התוכנה עוד לא רשומה אצל Apple, ולכן ה-Mac חוסם אותה בפתיחה הראשונה. זה קורה רק פעם אחת:
> 1. פותחים את התוכנה, ובהודעה שמופיעה לוחצים **סיום**.
> 2. נכנסים ל**הגדרות המערכת** ← **פרטיות ואבטחה**, גוללים למטה ולוחצים **פתח בכל זאת** ליד Reclone Pro Rust.
> 3. מאשרים עם הסיסמה של ה-Mac או טביעת האצבע, ולוחצים שוב **פתח בכל זאת**.

הגרסה הראשונה של Reclone Pro במהדורת Rust + Tauri. הממשק והיכולות כמו בגרסה 1.0.7 של Electron, והמנוע מתחת נכתב מחדש ב-Rust. מהדורת Electron נשארת וממשיכה לקבל גרסאות משלה. למהדורת Rust יש מספור משלה, שמתחיל כאן ב-1.0.0.

האפליקציה מותקנת בשם **Reclone Pro Rust**, כך שאפשר להחזיק אותה ליד מהדורת Electron. שתיהן משתמשות באותם חשבונות rclone, וההגדרות של כל אחת נפרדות. העדכונים מגיעים רק מהמאגר הזה: מהדורה אחת אף פעם לא מתקינה את השנייה.

### מה שונה לעומת Electron

- ממשק מלא באנגלית: כשבוחרים English בהגדרות, כל החלון מתהפך (הסרגל הצדדי משמאל, הטקסט משמאל לימין), וגם הודעות השגיאה וההתראות של המנוע עוברות לאנגלית.
- השהיית העברה עובדת עכשיו גם ב-Windows.
- העברה של כמה פריטים לתיקייה לא דורסת פריט קיים עם אותו שם. היא נעצרת ואומרת איזה שם תפוס.
- מחיקה של תיקיית הבית, של שורש כונן או של חשבון ענן שלם נחסמת.
- מפתחות וסיסמאות לא נכתבים ליומן כשמוסיפים חשבון.
- טביעת אצבע (checksum) עובדת גם על קבצים בענן.
- כותרות ההתראות פשוטות, בלי סמלים.
- הורדה קטנה בהרבה: האפליקציה משתמשת ברכיב התצוגה של המערכת במקום לצרף עותק משלה של Chromium.

### ידוע

- ב-Mac הגרסה עדיין לא חתומה על ידי Apple, ובפתיחה הראשונה צריך לאשר אותה בהגדרות המערכת (השלבים למעלה).
- חיפוש, סנכרון וכללים אוטומטיים נבדקו על תיקיות במחשב, ועוד לא על כל ספקי הענן.
- עדיין אי אפשר לערוך חשבון קיים מתוך האפליקציה.
- ביטול גרירה עם Escape מעל תיקייה מעתיק את הקבצים לשם ב-macOS וב-Windows.

### קבצים

| מערכת | קובץ |
|---|---|
| macOS, מעבד Apple (M1 ומעלה) | `Reclone.Pro.Rust_1.0.0_aarch64.dmg` |
| macOS, מעבד Intel | `Reclone.Pro.Rust_1.0.0_x64.dmg` |
| Windows (רוב המחשבים) | `Reclone.Pro.Rust_1.0.0_x64-setup.exe` |
| Windows במעבד ARM | `Reclone.Pro.Rust_1.0.0_arm64-setup.exe` |
| Linux | `Reclone.Pro.Rust_1.0.0_amd64.AppImage` או `Reclone.Pro.Rust_1.0.0_amd64.deb` |

קובצי ה-`.sig`, ה-`.app.tar.gz` וה-`latest.json` משמשים את מנגנון העדכונים, ולא צריך אותם להתקנה. טביעות האצבע (SHA-256) של כל הקבצים נמצאות ב-`SHA256SUMS.txt`.

</div>

---

## English

> **On a Mac, the first time:** the app is not registered with Apple yet, so macOS blocks it the first time you open it. This happens only once:
> 1. Open the app and click **Done** on the message.
> 2. Go to **System Settings → Privacy & Security**, scroll down and click **Open Anyway** next to Reclone Pro Rust.
> 3. Confirm with your Mac password or Touch ID, then click **Open Anyway** again.

First release of the Rust + Tauri edition of Reclone Pro. Same interface and features as Reclone Pro 1.0.7 (Electron); the engine underneath is rewritten in Rust. The Electron edition is not replaced and keeps getting its own releases. The Rust edition is numbered on its own, starting here at 1.0.0.

It installs as **Reclone Pro Rust**, so it can sit next to the Electron edition. Both use the same rclone accounts; their app settings are separate. Updates come only from this repository: neither edition ever installs the other.

### Changed compared with the Electron edition

- A full English interface: choosing English in Settings flips the whole window (sidebar on the left, text left to right), and the engine's error messages and notifications switch to English too.
- Pausing a transfer works on Windows.
- Moving several items into a folder no longer replaces an item with the same name; it stops and says which name is taken.
- Deleting your home folder, a drive root or a whole cloud account is refused.
- Client secrets and tokens are not written to the log when an account is added.
- Checksums also work for cloud files.
- Notifications use plain titles.
- A much smaller download: the app uses the system's web view instead of shipping its own copy of Chromium.

### Known issues

- The macOS build is not signed or notarized by Apple. It has to be allowed once in System Settings (steps at the top).
- Search, sync and automatic rules were tested on local folders, not yet on every cloud provider.
- An existing account cannot be edited in the app yet.
- Cancelling a drag with Escape over a folder copies the files there on macOS and Windows.

### Files

| System | File |
|---|---|
| macOS, Apple Silicon (M1 or later) | `Reclone.Pro.Rust_1.0.0_aarch64.dmg` |
| macOS, Intel | `Reclone.Pro.Rust_1.0.0_x64.dmg` |
| Windows, x64 (most PCs) | `Reclone.Pro.Rust_1.0.0_x64-setup.exe` |
| Windows, ARM | `Reclone.Pro.Rust_1.0.0_arm64-setup.exe` |
| Linux, x64 | `Reclone.Pro.Rust_1.0.0_amd64.AppImage` or `Reclone.Pro.Rust_1.0.0_amd64.deb` |

The `.sig` and `.app.tar.gz` files and `latest.json` are for the built-in updater; you do not need them to install. SHA-256 checksums of every file are in `SHA256SUMS.txt`.
