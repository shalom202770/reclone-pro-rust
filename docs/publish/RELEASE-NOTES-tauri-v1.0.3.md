# Reclone Pro Rust 1.0.3 — 2026-12-22

<div dir="rtl">

> **ב-Mac, בפעם הראשונה:** התוכנה עוד לא רשומה אצל Apple, ולכן ה-Mac חוסם אותה בפתיחה הראשונה. זה קורה רק פעם אחת:
> 1. פותחים את התוכנה, ובהודעה שמופיעה לוחצים **סיום**.
> 2. נכנסים ל**הגדרות המערכת** ← **פרטיות ואבטחה**, גוללים למטה ולוחצים **פתח בכל זאת** ליד Reclone Pro Rust.
> 3. מאשרים עם הסיסמה של ה-Mac או טביעת האצבע, ולוחצים שוב **פתח בכל זאת**.

### חדש

- **עריכת תמונות.** לחיצה ימנית על תמונה ← "ערוך תמונה": חיתוך, סיבוב, הקטנה, עט, חץ, מסגרת וטקסט. בשמירה בוחרים אם לשמור עותק או להחליף את המקור.
- **תמונות ל-PDF.** מסמנים תמונה אחת או כמה, לוחצים לחיצה ימנית, ומקבלים קובץ PDF אחד עם עמוד לכל תמונה.
- **מסך מלא** בתצוגה המקדימה, לתמונות ול-PDF.
- **טעינה נעימה יותר.** בזמן שתמונה או סרטון נטענים רואים את התמונה הממוזערת שלהם, מטושטשת קלות.
- **הגדלת תמונה בלחיצה אחת** במקום שתיים.

### תיקונים

- כפתור המסך המלא בנגן הסרטונים לא עבד ב-Mac.
- סרטון או PDF בענן שהוחלפו בקובץ חדש באותו שם יכלו להמשיך להציג את התוכן הישן.
- הוסר רווח ריק ליד הכפתורים בקצה הסרגל העליון.

### קבצים

| מערכת | קובץ |
|---|---|
| macOS, מעבד Apple (M1 ומעלה) | `Reclone.Pro.Rust_1.0.3_aarch64.dmg` |
| macOS, מעבד Intel | `Reclone.Pro.Rust_1.0.3_x64.dmg` |
| Windows (רוב המחשבים) | `Reclone.Pro.Rust_1.0.3_x64-setup.exe` |
| Windows במעבד ARM | `Reclone.Pro.Rust_1.0.3_arm64-setup.exe` |
| Linux | `Reclone.Pro.Rust_1.0.3_amd64.AppImage` או `Reclone.Pro.Rust_1.0.3_amd64.deb` |

קובצי ה-`.sig`, ה-`.app.tar.gz` וה-`latest.json` משמשים את מנגנון העדכונים, ולא צריך אותם להתקנה. טביעות האצבע (SHA-256) של כל הקבצים נמצאות ב-`SHA256SUMS.txt`.

</div>

---

## English

> **On a Mac, the first time:** the app is not registered with Apple yet, so macOS blocks it the first time you open it. This happens only once:
> 1. Open the app and click **Done** on the message.
> 2. Go to **System Settings → Privacy & Security**, scroll down and click **Open Anyway** next to Reclone Pro Rust.
> 3. Confirm with your Mac password or Touch ID, then click **Open Anyway** again.

### New

- **Picture editing.** Right-click a picture and choose "Edit picture": crop, rotate, make smaller, pen, arrow, box and text. When saving, choose between a copy and replacing the original.
- **Pictures to PDF.** Select one or more pictures, right-click, and get one PDF with a page for each picture.
- **Full screen** in the preview, for pictures and PDFs.
- **Softer loading.** While a picture or a video loads you see its own thumbnail, slightly blurred.
- **One click zooms a picture** instead of two.

### Fixed

- The full screen button of the video player did not work on a Mac.
- A cloud video or PDF replaced by a new file with the same name could go on showing the old content.
- Removed an empty gap next to the buttons at the end of the top bar.

### Files

| System | File |
|---|---|
| macOS, Apple Silicon (M1 or later) | `Reclone.Pro.Rust_1.0.3_aarch64.dmg` |
| macOS, Intel | `Reclone.Pro.Rust_1.0.3_x64.dmg` |
| Windows, x64 (most PCs) | `Reclone.Pro.Rust_1.0.3_x64-setup.exe` |
| Windows, ARM | `Reclone.Pro.Rust_1.0.3_arm64-setup.exe` |
| Linux, x64 | `Reclone.Pro.Rust_1.0.3_amd64.AppImage` or `Reclone.Pro.Rust_1.0.3_amd64.deb` |

The `.sig` and `.app.tar.gz` files and `latest.json` are for the built-in updater; you do not need them to install. SHA-256 checksums of every file are in `SHA256SUMS.txt`.
