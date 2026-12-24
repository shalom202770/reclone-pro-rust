# Reclone Pro Rust 1.0.5 — 2026-12-24

<div dir="rtl">

> **ב-Mac, בפעם הראשונה:** התוכנה עוד לא רשומה אצל Apple, ולכן ה-Mac חוסם אותה בפתיחה הראשונה. זה קורה רק פעם אחת:
> 1. פותחים את התוכנה, ובהודעה שמופיעה לוחצים **סיום**.
> 2. נכנסים ל**הגדרות המערכת** ← **פרטיות ואבטחה**, גוללים למטה ולוחצים **פתח בכל זאת** ליד Reclone Pro Rust.
> 3. מאשרים עם הסיסמה של ה-Mac או טביעת האצבע, ולוחצים שוב **פתח בכל זאת**.

### חדש

- **אחסון שיתופי של Google Drive.** בהגדרות, בלשונית חשבונות, ליד כל חשבון Google Drive יש כפתור **אחסון שיתופי**. הוא מציג את תיקיות האחסון השיתופי של הארגון או הצוות, ו**הוסף** מכניס כל אחת לסרגל הצד כחשבון נפרד, בלי להתחבר שוב.
- **בדיקת עדכונים בהפעלה.** כשיש גרסה חדשה מופיעה הודעה קטנה. אפשר לכבות את זה בהגדרות, בלשונית עדכוני תוכנה.
- הסבר במסך החיבור מה לעשות כשגוגל מציגה "הגישה חסומה" (403).

### תיקונים

- **הורדת ffmpeg עמידה יותר, בעיקר ב-Windows.** עד שלושה ניסיונות, מעבר לגרסה אחרת אם אחת נכשלת, והורדה שנתקעת כבר לא מחכה לנצח. אם זה בכל זאת נכשל, מוצגת הסיבה המדויקת.

### קבצים

| מערכת | קובץ |
|---|---|
| macOS, מעבד Apple (M1 ומעלה) | `Reclone.Pro.Rust_1.0.5_aarch64.dmg` |
| macOS, מעבד Intel | `Reclone.Pro.Rust_1.0.5_x64.dmg` |
| Windows (רוב המחשבים) | `Reclone.Pro.Rust_1.0.5_x64-setup.exe` |
| Windows במעבד ARM | `Reclone.Pro.Rust_1.0.5_arm64-setup.exe` |
| Linux | `Reclone.Pro.Rust_1.0.5_amd64.AppImage` או `Reclone.Pro.Rust_1.0.5_amd64.deb` |

קובצי ה-`.sig`, ה-`.app.tar.gz` וה-`latest.json` משמשים את מנגנון העדכונים, ולא צריך אותם להתקנה. טביעות האצבע (SHA-256) של כל הקבצים נמצאות ב-`SHA256SUMS.txt`.

</div>

---

## English

> **On a Mac, the first time:** the app is not registered with Apple yet, so macOS blocks it the first time you open it. This happens only once:
> 1. Open the app and click **Done** on the message.
> 2. Go to **System Settings → Privacy & Security**, scroll down and click **Open Anyway** next to Reclone Pro Rust.
> 3. Confirm with your Mac password or Touch ID, then click **Open Anyway** again.

### New

- **Google Drive shared drives.** In Settings, Accounts, each Google Drive account has a **Shared drives** button. It lists the shared drives of your organization or team, and **Add** puts each one in the sidebar as its own account, with no second sign-in.
- **Update check at start.** A small message appears when a new version is out. It can be turned off in Settings, Software updates.
- The sign-in screen explains what to do when Google shows "Access blocked" (403).

### Fixed

- **A sturdier ffmpeg download, mainly on Windows.** Up to three tries, a move to another build when one fails, and a stalled download no longer waits forever. If it still fails, the exact reason is shown.

### Files

| System | File |
|---|---|
| macOS, Apple Silicon (M1 or later) | `Reclone.Pro.Rust_1.0.5_aarch64.dmg` |
| macOS, Intel | `Reclone.Pro.Rust_1.0.5_x64.dmg` |
| Windows, x64 (most PCs) | `Reclone.Pro.Rust_1.0.5_x64-setup.exe` |
| Windows, ARM | `Reclone.Pro.Rust_1.0.5_arm64-setup.exe` |
| Linux, x64 | `Reclone.Pro.Rust_1.0.5_amd64.AppImage` or `Reclone.Pro.Rust_1.0.5_amd64.deb` |

The `.sig` and `.app.tar.gz` files and `latest.json` are for the built-in updater; you do not need them to install. SHA-256 checksums of every file are in `SHA256SUMS.txt`.
