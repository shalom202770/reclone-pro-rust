# Reclone Pro Rust 1.0.6 — 2026-12-24

<div dir="rtl">

> **ב-Mac, בפעם הראשונה:** התוכנה עוד לא רשומה אצל Apple, ולכן ה-Mac חוסם אותה בפתיחה הראשונה. זה קורה רק פעם אחת:
> 1. פותחים את התוכנה, ובהודעה שמופיעה לוחצים **סיום**.
> 2. נכנסים ל**הגדרות המערכת** ← **פרטיות ואבטחה**, גוללים למטה ולוחצים **פתח בכל זאת** ליד Reclone Pro Rust.
> 3. מאשרים עם הסיסמה של ה-Mac או טביעת האצבע, ולוחצים שוב **פתח בכל זאת**.

### חדש

- **גרירה מעבירה, כמו ב-Finder.** גרירה בתוך אותו חשבון או אותו דיסק מעבירה את התיקייה או הקובץ, בלי להעתיק את הקבצים מחדש. לחשבון אחר או לדיסק אחר היא מעתיקה. כדי להעתיק בכל זאת: Option ב-Mac, Ctrl ב-Windows.
- **אזהרה כשאין מספיק מקום.** לפני העלאה או העתקה גדולה התוכנה בודקת כמה מקום פנוי יש ביעד, ושואלת אם זה לא ייכנס.

### תיקונים

- **קובץ קיים כבר לא נדרס.** העתקה או העברה של קובץ בודד למקום שיש בו קובץ באותו שם הייתה עלולה להחליף אותו. עכשיו שום דבר לא משתנה, וההעברה מסומנת כנכשלה עם הסיבה.

### קבצים

| מערכת | קובץ |
|---|---|
| macOS, מעבד Apple (M1 ומעלה) | `Reclone.Pro.Rust_1.0.6_aarch64.dmg` |
| macOS, מעבד Intel | `Reclone.Pro.Rust_1.0.6_x64.dmg` |
| Windows (רוב המחשבים) | `Reclone.Pro.Rust_1.0.6_x64-setup.exe` |
| Windows במעבד ARM | `Reclone.Pro.Rust_1.0.6_arm64-setup.exe` |
| Linux | `Reclone.Pro.Rust_1.0.6_amd64.AppImage` או `Reclone.Pro.Rust_1.0.6_amd64.deb` |

קובצי ה-`.sig`, ה-`.app.tar.gz` וה-`latest.json` משמשים את מנגנון העדכונים, ולא צריך אותם להתקנה. טביעות האצבע (SHA-256) של כל הקבצים נמצאות ב-`SHA256SUMS.txt`.

</div>

---

## English

> **On a Mac, the first time:** the app is not registered with Apple yet, so macOS blocks it the first time you open it. This happens only once:
> 1. Open the app and click **Done** on the message.
> 2. Go to **System Settings → Privacy & Security**, scroll down and click **Open Anyway** next to Reclone Pro Rust.
> 3. Confirm with your Mac password or Touch ID, then click **Open Anyway** again.

### New

- **Dragging moves, as in Finder.** Dragging inside one account or one disk moves the folder or file, without copying the files again. To another account or disk it copies. To copy anyway, hold Option on a Mac or Ctrl on Windows.
- **A warning when there is not enough space.** Before a large upload or copy the app checks the free space at the target, and asks if it will not fit.

### Fixed

- **An existing file is no longer replaced.** Copying or moving a single file to a place that already had a file with the same name could replace it. Now nothing changes, and the transfer is marked as failed with the reason.

### Files

| System | File |
|---|---|
| macOS, Apple Silicon (M1 or later) | `Reclone.Pro.Rust_1.0.6_aarch64.dmg` |
| macOS, Intel | `Reclone.Pro.Rust_1.0.6_x64.dmg` |
| Windows, x64 (most PCs) | `Reclone.Pro.Rust_1.0.6_x64-setup.exe` |
| Windows, ARM | `Reclone.Pro.Rust_1.0.6_arm64-setup.exe` |
| Linux, x64 | `Reclone.Pro.Rust_1.0.6_amd64.AppImage` or `Reclone.Pro.Rust_1.0.6_amd64.deb` |

The `.sig` and `.app.tar.gz` files and `latest.json` are for the built-in updater; you do not need them to install. SHA-256 checksums of every file are in `SHA256SUMS.txt`.
