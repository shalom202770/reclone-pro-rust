<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./docs/publish/assets/logo-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="./docs/publish/assets/logo-light.png">
    <img alt="Reclone Pro" src="./docs/publish/assets/logo-light.png" width="200">
  </picture>
</p>

<div dir="rtl">

# Reclone Pro Rust

**תוכנה לניהול קבצים בענן ובמחשב, במקום אחד.**

רואים את Google Drive, OneDrive, Dropbox ושירותי ענן נוספים ליד התיקיות שבמחשב, ומעבירים קבצים ביניהם בגרירה, כמו בסייר הקבצים הרגיל.

התוכנה בעברית. אפשר לעבור לאנגלית בהגדרות.

[English below](#english)

</div>

<p align="center"><img src="./docs/publish/assets/screenshot.png" alt="התוכנה פתוחה: שני חלונות, חשבון ענן בכל צד" width="860"></p>

<div dir="rtl">

## מה אפשר לעשות

<p align="center"><img src="./docs/publish/assets/features.png" alt="שני חלונות זה לצד זה · כל החשבונות במקום אחד · הצצה במקש רווח · סנכרון עם בדיקה מראש · העברות אוטומטיות · איחוד חשבונות" width="860"></p>

ועוד: חיפוש קובץ לפי שם בכל החשבון, קישור שיתוף בלחיצה אחת, ורשימת העברות שאפשר לעצור, להמשיך או לבטל בה.

**הקבצים שלך שמורים:** העתקה רגילה אף פעם לא כותבת על קובץ שכבר קיים, ופעולות מסוכנות (כמו מחיקה של כל החשבון) חסומות.

## הורדה והתקנה

נכנסים לדף [ההורדות](https://github.com/shalom202770/reclone-pro-rust/releases) ובוחרים את הקובץ שמתאים למחשב:

| המחשב שלך | הקובץ להורדה |
|---|---|
| Mac עם מעבד Apple (M1 ומעלה) | הקובץ שנגמר ב-`aarch64.dmg` |
| Mac ישן יותר עם מעבד Intel | הקובץ שנגמר ב-`x64.dmg` |
| Windows (רוב המחשבים) | הקובץ שנגמר ב-`x64-setup.exe` |
| Windows במחשב עם מעבד ARM (למשל Surface עם Snapdragon) | הקובץ שנגמר ב-`arm64-setup.exe` |
| Linux | הקובץ שנגמר ב-`.AppImage` |

לא בטוחים איזה Mac יש לכם? לוחצים על התפוח בפינה של המסך ← "אודות Mac הזה". אם כתוב Apple M משהו, זה מעבד Apple.

### בפעם הראשונה ב-Mac

ה-Mac עשוי לחסום את התוכנה בפתיחה הראשונה, כי היא עדיין לא רשומה אצל Apple. זה קורה רק פעם אחת:

1. פותחים את הקובץ שהורד וגוררים את **Reclone Pro Rust** לתיקיית **יישומים**.
2. פותחים את התוכנה. מופיעה הודעה שאי אפשר לאמת אותה. לוחצים **סיום**.
3. פותחים **הגדרות המערכת** ← **פרטיות ואבטחה**, גוללים למטה, ולוחצים **פתח בכל זאת** ליד Reclone Pro Rust.
4. מאשרים עם הסיסמה של ה-Mac או טביעת האצבע, ולוחצים שוב **פתח בכל זאת**.

מעכשיו התוכנה תיפתח רגיל.

## איך מתחילים

1. **בפתיחה הראשונה** התוכנה בודקת אם יש במחשב את Rclone, הרכיב שמתחבר לשירותי הענן. אם אין, היא מציעה להוריד אותו. לוחצים אישור, וזה לוקח כמה שניות.
2. **מוסיפים חשבון ענן:** הגדרות ← חשבונות ← הוספת חשבון. בוחרים שירות (למשל Google Drive), והדפדפן נפתח להתחברות.
3. **זהו.** החשבון מופיע בצד, ואפשר להתחיל לעבוד.

## עדכונים

התוכנה מתעדכנת מתוכה: **הגדרות ← עדכוני תוכנה**. אם יש גרסה חדשה, לוחצים **הורד עדכון** ואז **התקן והפעל מחדש**.

## מה עוד לא עובד

- עדיין אי אפשר לערוך חשבון קיים. אפשר למחוק אותו ולהוסיף מחדש.
- חיפוש וסנכרון עוד לא נבדקו על כל שירותי הענן.

נתקלתם בבעיה? [ספרו לנו כאן](https://github.com/shalom202770/reclone-pro-rust/issues), ותכתבו מה עשיתם ומה קרה.

</div>

<details>
<summary><b>למתקדמים</b></summary>

<div dir="rtl">

- זו מהדורת Rust + Tauri של [Reclone Pro](https://github.com/shalom202770/reclone-pro). הממשק זהה, המנוע שונה, והתוכנה קטנה בהרבה.
- החשבונות נשמרים בקובץ `rclone.conf` של rclone, כך שהם עובדים גם בפקודת `rclone` בטרמינל ובמהדורת Electron.
- rclone ו-ffmpeg לא נמצאים בתוך ההורדה. הם יורדים מהאתרים הרשמיים כשמבקשים, ונבדקים מול טביעת האצבע (SHA-256) של המפרסם.
- התוכנה מדברת עם rclone רק בתוך המחשב (`127.0.0.1`, עם סיסמה שמתחלפת בכל הפעלה).
- גרסאות נוספות: Windows על ARM (`arm64-setup.exe`) ו-Linux בפורמט `.deb`.
- בדיקת קובץ שהורד: `shasum -a 256 <קובץ>` ב-Mac וב-Linux, `Get-FileHash <קובץ>` ב-Windows. משווים לטביעת האצבע שבדף ההורדות.
- בנייה מהקוד: Rust 1.94 ומעלה ו-Node.js 22 ומעלה, ואז `npm ci` ו-`npm run tauri:build`.
- רישיון: MIT. ‏rclone ו-ffmpeg שומרים על הרישיונות שלהם.

</div>
</details>

---

<a id="english"></a>

## English

**A file manager for your cloud storage and your computer, in one place.**

See Google Drive, OneDrive, Dropbox and other cloud services next to the folders on your computer, and move files between them by dragging, like in Finder or File Explorer.

The app is in Hebrew by default. Switch to English in **Settings → Appearance & language**; the whole window then reads left to right.

<p align="center"><img src="./docs/publish/assets/screenshot-en.png" alt="The app in English: two panes, a cloud account on each side" width="860"></p>

<p align="center"><img src="./docs/publish/assets/features-en.png" alt="Two panes side by side · All your accounts in one place · Quick Look with Space · Sync with a preview · Automatic transfers · Combine accounts" width="860"></p>

Also: search a whole account by name, share a file with a link in one click, and a transfers list where you can pause, resume or cancel. A normal copy never overwrites a file that already exists.

**Download:** go to [Releases](https://github.com/shalom202770/reclone-pro-rust/releases) and pick the file for your computer: `aarch64.dmg` for a Mac with an Apple chip (M1 or later), `x64.dmg` for an older Intel Mac, `x64-setup.exe` for Windows, `arm64-setup.exe` for Windows on ARM, `.AppImage` or `.deb` for Linux.

**First start on a Mac:** macOS may block the app the first time, because it is not registered with Apple yet. Open it once and click **Done** on the message, then go to **System Settings → Privacy & Security**, click **Open Anyway** next to Reclone Pro Rust, and confirm with your password or Touch ID. Only needed once.

**Getting started:** on first start the app offers to download Rclone, the part that talks to cloud services. Then add an account in **Settings → Accounts → Add account**; your browser opens to sign in.

**Updates:** **Settings → Software updates**, then **Download update** and **Install & restart**.

**Not yet:** editing an existing account (remove it and add it again); search and sync are not yet tested on every cloud service. Found a problem? [Tell us](https://github.com/shalom202770/reclone-pro-rust/issues) what you did and what happened.

License: MIT.
