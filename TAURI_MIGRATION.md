# Reclone Pro — Rust + Tauri edition: migration plan

Status: **all four phases done; tested on macOS, Windows 11 ARM64 and Ubuntu ARM64** (branch `rust-tauri`, from tag `electron-locked` = `08b1791`). Next: the first release (§4f).

> **בקצרה בעברית:** בונים את מהדורת Tauri בתיקייה חדשה `src-tauri/` ליד `electron/` (לא במקומו). הממשק ב-`src/ui/` לא משתנה. רק `src/ui/lib/backend.ts` יבחר בזמן ריצה בין המנוע של Electron למנוע של Tauri. כל 65 הפעולות מחולקות ל-4 שלבים בהמשך המסמך. אחרי שלב ב' יש עצירת חובה למעבר ל-Sonnet.

---

## 0. Ground rules (from the user)

- Parallel edition. `electron/`, `package.json` Electron scripts, `electron-builder` config and the `electron-locked` tag stay untouched and working.
- `src/ui/` stays 100% the same: dark theme default, light theme, RTL, `dir="ltr"` paths, own icons. The only frontend file that changes is `src/ui/lib/backend.ts` (plus one new file next to it).
- File-action testing only inside `/tmp/reclone-qa-sandbox` (alias remotes `QA_ענן_ניסוי`, `QA_גיבוי`, `RCLONE_CONFIG=/tmp/reclone-qa-sandbox/rclone.conf`). Never the real disk or the accounts שלום_רגיל / שלום_מורחב. Never delete `/tmp/reclone-qa-sandbox` or `docs/qa-baseline/`.
- No `git commit` without asking.
- All safety rules in `CLAUDE.md` §6 are ported 1:1 (dry-run before sync, `syncProblem` checks at preview AND at start, `--ignore-existing` for plain copies, no mirror in rules, `Path + "\u0000" + ID` keys, https + SHA256 for downloads, no shell — `std::process::Command` with arg arrays only).

## 1. What I checked on this Mac

| Tool | Status |
|---|---|
| macOS 27.3, Apple Silicon (arm64) | OK |
| Xcode Command Line Tools (`/Library/Developer/CommandLineTools`, clang 21) | OK — enough for desktop Tauri |
| rustup 1.29 / rustc 1.97.1 / cargo 1.97.1 | OK (Tauri plugins need ≥ 1.94) |
| clippy, rustfmt, rust-analyzer | OK |
| Rust target `aarch64-apple-darwin` | OK. **Missing:** `x86_64-apple-darwin` (only needed for an Intel / universal build: `rustup target add x86_64-apple-darwin`) |
| Node 26.14 / npm 11.21 | OK |
| rclone 1.76.0, ffmpeg 9.1, Homebrew | OK (installed system-wide; the app also downloads its own copies) |
| Tauri CLI | **Missing.** Plan: `npm i -D @tauri-apps/cli@2.13.1` (latest on npm today) — no global `cargo install` needed |
| `@tauri-apps/api` | **Missing.** Latest 2.13.0 |

Windows / Linux builds are done in CI (GitHub Actions matrix), not on this Mac. Linux needs `libwebkit2gtk-4.1-dev build-essential libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev`; Windows needs MSVC Build Tools + WebView2.

Note: the Context7 MCP server is not authorized in this session, so the docs were read straight from `v2.tauri.app` (commands, channels/events, capabilities, updater, shell/sidecar, dialog, notification, opener, single-instance, store, config, asset protocol, webview drag-drop).

## 2. Architecture

```
reclone-pro-rust/
├─ electron/                 unchanged (Electron edition)
├─ src/
│  ├─ types/backend.ts       unchanged — the contract (65 members)
│  └─ ui/lib/
│     ├─ backend.ts          ONE small change: pick electronAPI or tauriBackend at runtime
│     └─ backend.tauri.ts    NEW: implements Backend with invoke() / Channel / listen()
└─ src-tauri/                NEW
   ├─ tauri.conf.json        identifier, window, updater, CSP, bundle
   ├─ capabilities/main.json least-privilege permission list
   ├─ build.rs
   └─ src/
      ├─ main.rs / lib.rs    builder, plugins, command registration
      ├─ engine/rcd.rs       long-lived `rclone rcd` (port of electron/rcd.ts)
      ├─ engine/cli.rs       rclone CLI runner + binary detection (port of getRclonePath)
      ├─ transfers.rs        transfer queue, child processes, pause/resume/cancel, 100 ms throttle
      ├─ files.rs            list, mkdir, delete, rename, move, checksum, metadata, duplicates
      ├─ remotes.rs          list / create / union / delete / key / config read-write
      ├─ sync.rs             dry-run preview + syncProblem + filters
      ├─ search.rs           streamed search batches
      ├─ preview.rs          getPreview / thumbnails / `reclone-stream` protocol with Range
      ├─ tools.rs            ffmpeg / archive / image convert
      ├─ downloads.rs        rclone + ffmpeg download, SHA256 verify, unpack
      ├─ share_link.rs       port of shareLink.ts (+ its unit tests in Rust)
      ├─ bwlimit.rs          port of bwlimit.ts (+ unit tests)
      ├─ logs.rs             log ring buffer + push to UI
      └─ updater.rs          wraps tauri-plugin-updater into the existing onUpdaterStatus shape
```

### 2.1 How `backend.ts` switches (no component changes)

```ts
const impl = (): Backend | undefined =>
  window.electronAPI ?? ('__TAURI_INTERNALS__' in window ? tauriBackend : undefined);
```

`backend.tauri.ts` is a plain object that satisfies `Backend`:
- Request/response members → `invoke('command_name', { ...args })`. Rust returns the exact same JSON shapes the Electron IPC returns today (same field names, same Hebrew error strings), so components see no difference.
- `on…` members must return a **synchronous** unsubscribe, but Tauri's `listen()` returns a Promise. The wrapper keeps the pending promise and unlistens when it resolves (`let off; listen(...).then(f => off = f); return () => off ? off() : pending.then(f => f())`).
- High-rate streams (transfer progress, search batches, install progress) use **one `Channel` each, registered once at start-up**; low-rate ones (log lines, updater status) use events.
- `isMac` / `isWindows` / `platform` are plain values: read synchronously from `@tauri-apps/plugin-os` `platform()`.
- The Electron bundle is unaffected: `@tauri-apps/api` is only reached when `__TAURI_INTERNALS__` exists.

### 2.2 Identity and updates (separate from Electron)

| | Electron (today) | Tauri (planned) |
|---|---|---|
| Bundle id | `com.reclone.pro` | `com.reclone.pro.rs` (different id → own data folder, own Keychain/notification identity, both can be installed side by side) |
| App name in /Applications | `Reclone Pro.app` | different product name so the two `.app` bundles never overwrite each other — **open question Q1** |
| Updater | electron-updater, GitHub `releases/latest` + `latest-mac.yml` | `tauri-plugin-updater`, own minisign key pair, `latest.json` |
| Release tags | `v1.0.x` | `tauri-v1.0.x` |

Why a separate channel matters: electron-updater reads the **latest** release of `shalom202770/reclone-pro`. If a Tauri release ever becomes "latest", every Electron user gets an update error (no `latest-mac.yml`). Options are in **Q2**.

Updater key: generated by the user with `npm run tauri signer generate -- -w ~/.tauri/reclone-pro.key`. Only the **public** key goes into `tauri.conf.json`; the private key + password go only into GitHub Actions secrets `TAURI_SIGNING_PRIVATE_KEY` / `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. Claude never sees or stores it. Losing it means installed copies can never update — keep a backup.

`bundle.createUpdaterArtifacts: true` → macOS `.app.tar.gz` + `.sig`, Windows NSIS + `.sig`, Linux AppImage + `.sig`; `tauri-action` writes `latest.json`.

### 2.3 Rclone engine: `rcd` or plain commands? — Recommendation: **hybrid, same as Electron today**

- **`rclone rcd` in the background for everything short** (list folders, about/free space, mkdir, delete, rename/move single items, public link, stat, search listing, streaming files to Quick Look via `--rc-serve`). Reason: the Google login token and directory knowledge stay warm, so a click costs one localhost HTTP call instead of a new process (measured as the big speed win in the Electron edition). Port 1:1: `127.0.0.1` only, random port, random 48-hex password passed via env (`RCLONE_RC_USER/PASS`, never argv), PID file + kill leftover on start, 3 failures → 60 s cool-down, `RcdUnavailable` → automatic fallback to CLI, `RcdRequestError` → real error. Implemented with `tokio::process` + `reqwest` (rustls).
- **Each transfer = its own `rclone` child process** (as today), not an `rcd` async job. Reasons:
  1. Pause/resume needs per-transfer process control. `rcd` has `job/stop` but no pause, and `--bwlimit` in rcd is global for all jobs.
  2. One failed/killed transfer never touches the shared engine that the file browser depends on.
  3. Same flags as today (`--use-json-log --stats=1s`, `--ignore-existing`, `--no-traverse` for single files, `--fast-list` for trees, bw timetable), so the error-message mapping (`formatRcloneError`) ports unchanged.
- **Progress:** stderr JSON stats lines parsed in Rust → per-task 100 ms throttle (send at most every 100 ms; status changes like completed/failed/paused go out at once and drop a pending update — exact port of `electron/main.ts:95-116`) → one `Channel<TransferEvent>`.
- **Pause / resume / cancel:**
  - macOS + Linux: `SIGSTOP` / `SIGCONT` / `SIGTERM` to the child (via `nix`), as today.
  - Windows: Electron's `proc.kill('SIGSTOP')` **does not work on Windows today**. Tauri edition: `NtSuspendProcess` / `NtResumeProcess` (via `windows-sys`), cancel via `TerminateProcess` on a Job Object so rclone's own children die too. This is an improvement, not just parity.
  - On app quit: all transfer children and `rcd` are killed (no orphans), PID file removed.
- Later (already on the roadmap, not in this migration): progress from `core/stats` instead of parsing logs.

### 2.4 Things WebKit / Tauri do differently (must be prototyped in phase A, not discovered in phase D)

1. **Files dropped from Finder.** Tauri has no `File.path` / `webUtils.getPathForFile`. Tauri gives real paths through `getCurrentWebview().onDragDropEvent` (`type: 'drop', paths: string[]`). Plan: `backend.tauri.ts` listens to that event and keeps the last dropped paths; `getPathForFile(file)` returns the path whose file name matches `file.name`. `FileBrowser.tsx:712` stays as is. To verify: that HTML5 `drop` still fires inside the page on macOS while Tauri's native drag-drop handler is on (docs say it must be turned off on Windows for HTML5 DnD; then Windows needs the same lookup fed differently). **Prototype in phase A.**
2. **Streaming video/PDF with byte ranges.** Electron uses two custom schemes (`reclone-stream://` → rcd with auth header, `local-resource://` → local file with Range). Tauri: `register_asynchronous_uri_scheme_protocol("reclone-stream", …)` doing the same proxy + Range in Rust. URLs differ per OS (`reclone-stream://localhost/…` on macOS/Linux, `http://reclone-stream.localhost/…` on Windows) — the Rust side builds them, and `getPreview` already returns the URL, so the UI does not care. Seeking in WKWebView `<video>` over a custom scheme is the biggest unknown; **fallback** if it fails: a tiny `127.0.0.1` HTTP server in Rust with a random token in the URL. **Prototype in phase A.**
3. **Window look.** Electron: `titleBarStyle: hiddenInset`, `trafficLightPosition {16,16}`, `vibrancy: under-window`, transparent background. Tauri: `titleBarStyle: "Overlay"`, `hiddenTitle: true`, `trafficLightPosition`, `transparent: true` + `windowEffects` (under-window vibrancy). Must keep the traffic-light safe area so they never cover `מועדפים`.
4. **CSS.** WebKit (Safari engine) instead of Chromium: check `backdrop-filter` (autoprefixer already adds `-webkit-`), scrollbars, `:focus-visible`, native `<input type=range>` styling (glass slider, grid-size slider), RTL caret/selection, `scrollbar-gutter`. Windows uses WebView2 (Chromium) and Linux WebKitGTK, so all three are checked.
5. **pdf.js worker + CSP.** Tauri injects a CSP; it must allow `blob:`, the `reclone-stream` scheme and the pdf.js worker.
6. **Settings storage.** UI settings live in `localStorage` (`appSettings.ts`). Under Tauri this is WebKit storage for the new bundle id — separate from Electron's (see **Q3**).

### 2.5 Testing without Playwright-Electron

Playwright's `_electron` cannot drive a Tauri app, and `tauri-driver` (WebDriver) does **not** support macOS. Plan:
- **Rust unit + integration tests** (`cargo test`) for every command, run against the sandbox remotes only (`RCLONE_CONFIG=/tmp/reclone-qa-sandbox/rclone.conf`). Includes ports of the existing `shareLink` / `bwlimit` specs and the safety rules (`syncProblem`, `--ignore-existing`, mirror refused on roots).
- **Frontend contract test**: a small script that calls every one of the 65 `Backend` members on the Tauri build in debug mode and checks the JSON shape matches the Electron one.
- **Visual QA on macOS** against `docs/qa-baseline/*.png` (40 screenshots): app launched with `RCLONE_CONFIG` pointing to the sandbox and a throw-away data dir (env `RECLONE_DATA_DIR`, debug builds only), screenshots taken with screen capture, compared side by side.
- **Linux/Windows**: `tauri-driver` + WebdriverIO in CI (optional, later).

## 3. All 65 `Backend` members → 4 phases

Counts: **A 7 · B 25 · C 32 · D 1 = 65.** "UI uses" = currently called from `src/ui` / `src/App.tsx`; members marked *(unused)* are still implemented, because the contract is the contract.

### Phase A — Tauri skeleton (Sonnet is fine) — 7 members

Goal: `npm run tauri dev` opens the real UI in a native window, sidebar visible, no engine yet. Plus the two risk prototypes from §2.4 (drag-drop paths, streamed video with seeking) as throw-away spikes.

| # | Member | Tauri implementation |
|---|---|---|
| 1 | `isMac` | `plugin-os` `platform() === 'macos'` |
| 2 | `isWindows` | `platform() === 'windows'` |
| 3 | `platform` | mapped to Node names (`darwin`/`win32`/`linux`) so existing checks keep working |
| 4 | `windowMinimize` *(unused)* | `getCurrentWindow().minimize()` |
| 5 | `windowMaximize` *(unused)* | `toggleMaximize()` |
| 6 | `windowClose` *(unused)* | `close()` |
| 7 | `windowControl` *(unused)* | dispatch to the three above |

Also in A: `src-tauri/` scaffold (Tauri 2.13), `tauri.conf.json` (identifier, product name, window 1400×900 min 1024×700 like Electron, overlay title bar, vibrancy, CSP, `frontendDist: ../dist`, `devUrl: http://localhost:5173`), capability file, `single-instance` plugin, icons generated from `resources/logo-source/mark.png` via `scripts/gen-logo-icons.py` + `tauri icon`, updater plugin wired with the public key and the separate endpoint (no release yet), npm scripts `tauri:dev` / `tauri:build` added **next to** the Electron scripts. Done = window opens, `npm run build` still passes, Electron `npm run test:e2e` still passes.

### Phase B — Rust core (**Opus**) — 25 members

Engine, logs, listing, transfers, sync preview, search, streaming preview, updates.

| # | Member | Notes |
|---|---|---|
| 8 | `detectRclone` | own copy in app data `bin/` first, then PATH + the macOS/Homebrew/Linux/Windows extra dirs from `main.ts:28-44`; returns version + config path |
| 9 | `getSettings` | same `AppSettings` shape |
| 10 | `setFastEngine` | turns `rcd` on/off (`RECLONE_NO_RCD=1` honoured) |
| 11 | `getLogBacklog` | ring buffer |
| 12 | `onLog` | event `rclone:log` |
| 13 | `listRemotes` | `config/listremotes` + `config/dump` (types, union detection), CLI fallback |
| 14 | `listItems` | `operations/list` (cloud), native `std::fs` + parallel stat (local), hidden-file rule, Drive `ID` kept |
| 15 | `getStorageUsage` | `operations/about` |
| 16 | `startTransfer` | child process per task, all flags from `rclone.ts:1257-1440`, pre-flight checks, `syncProblem` re-check at start |
| 17 | `pauseTransfer` | SIGSTOP / NtSuspendProcess |
| 18 | `resumeTransfer` | SIGCONT / NtResumeProcess |
| 19 | `cancelTransfer` | SIGTERM / TerminateJobObject |
| 20 | `onTransferProgress` | Channel, 100 ms throttle per task |
| 21 | `previewSync` | `rclone sync\|copy --dry-run --combined -`, guarded by `syncProblem` |
| 22 | `cancelSyncPreview` | kill the dry-run child |
| 23 | `searchStart` | streamed `lsjson -R` filtered by name, batched |
| 24 | `searchCancel` | kill |
| 25 | `onSearchBatch` | Channel |
| 26 | `onSearchDone` | event |
| 27 | `getPreview` | kinds image/convert/video/audio/pdf/text/none, size limits, `reclone-stream` URLs |
| 28 | `getThumbnailUrl` | Drive thumbnail link via rcd / local image URL |
| 29 | `checkForUpdates` | `tauri-plugin-updater` `check()`, maps to `{success,currentVersion,error}` |
| 30 | `downloadUpdate` | `download()` with progress → `onUpdaterStatus` |
| 31 | `installUpdate` | `install()` + `relaunch()` (plugin-process) |
| 32 | `onUpdaterStatus` | same status objects GlassSettings already understands (checking / available / not-available / progress / downloaded / error) |

Also in B: the `reclone-stream` protocol (cloud via rcd + local files, Range), log bus, app quit cleanup, PID file.

**⛔ MANDATORY STOP after phase B.** When `cargo check`, `cargo clippy -- -D warnings` and `npm run build` are all clean, work stops and the user is told to switch the model to **Sonnet** before phases C and D.

### Phase C — simple commands (**Sonnet**) — 32 members

| # | Member | Notes |
|---|---|---|
| 33 | `pickFilesForUpload` | `plugin-dialog` `open({ multiple: true })` + stat |
| 34 | `pickFolderForUpload` | `open({ directory: true })` |
| 35 | `getShareLink` | `operations/publiclink` + port of `cleanShareUrl` (strip `?usp=…`), 403 fallback kept |
| 36 | `createFolder` | `operations/mkdir` / `fs::create_dir` |
| 37 | `deleteItem` | `operations/purge` / `deletefile` (cloud); local = permanent `remove_dir_all` / `remove_file`, same as Electron today (`rclone.ts:997`). Moving local deletes to the system Trash would be a behaviour change — only with the user's OK |
| 38 | `renameItem` | `operations/movefile` / `moveto` |
| 39 | `moveItems` | |
| 40 | `createRemote` | `rclone config create`, OAuth URL detection → opener |
| 41 | `createUnionRemote` | name sanitising, `epall/ff` policies |
| 42 | `updateRemoteKey` | old key restored on failure; secret never logged |
| 43 | `checkGoogleClientId` | |
| 44 | `deleteRemote` | |
| 45 | `readConfigContent` | |
| 46 | `writeConfigContent` *(unused)* | |
| 47 | `showNotification` | `plugin-notification` |
| 48 | `setNativeTheme` | `window.setTheme()` |
| 49 | `openPath` | `plugin-opener` (cloud files downloaded to temp first, as today) |
| 50 | `openExternal` | `plugin-opener` `openUrl`, https only |
| 51 | `installViaHomebrew` *(unused)* | |
| 52 | `installRcloneDownload` | downloads.rclone.org, https, SHA256SUMS check, unzip in Rust (`zip` crate — avoids the Node `extract-zip` hang) |
| 53 | `onRcloneInstallProgress` | Channel |
| 54 | `installForWindows` *(unused)* | same downloader |
| 55 | `ffmpegStatus` | |
| 56 | `installFfmpeg` | martin-riedl.de (mac/linux), BtbN `gpl-shared` (win), SHA256 |
| 57 | `onFfmpegInstallProgress` | Channel |
| 58 | `mediaConvert` | ffmpeg child, also for cloud files (temp download/upload) |
| 59 | `imageConvert` | `sips` on mac / ffmpeg elsewhere — follow `main.ts:548` |
| 60 | `archiveCompress` | follow `main.ts:573` |
| 61 | `archiveExtract` | follow `main.ts:650`, zip-slip protection |
| 62 | `getChecksum` | md5 / sha256 (`rclone hashsum` for cloud) |
| 63 | `getFileMetadata` | |
| 64 | `findDuplicates` | |

Each command's exact arguments, temp folders and Hebrew error strings are copied from the matching handler in `electron/main.ts` / `electron/rclone.ts`, not re-invented.

### Phase D — WebKit polish + QA (**Sonnet**) — 1 member

| # | Member | Notes |
|---|---|---|
| 65 | `getPathForFile` | Finder drag-in via `onDragDropEvent` path lookup (design proven in phase A) |

Plus: traffic lights / RTL header safe area, glass slider + `--glass-opacity`, light theme surfaces, sliders, scrollbars, Quick Look video seeking + PDF thumbnails, context menus, drag between panes and to the sidebar, transfer drawer resize. Then the full sandbox QA run and the side-by-side comparison with the 40 screenshots in `docs/qa-baseline/`, written to `docs/qa-tauri/QA-REPORT.md`.

## 4. Definition of done per phase

| Phase | Done when |
|---|---|
| A | Window opens with the full UI; `npm run build` + Electron `npm run test:e2e` still green; both spikes answered (DnD paths, video seek) |
| B | `cargo check`, `cargo clippy -- -D warnings`, `cargo test` (sandbox only), `npm run build` clean → **STOP, switch to Sonnet** |
| C | All 65 members answer with Electron-identical shapes (contract test) |
| D | QA report vs baseline; Windows + Linux CI builds produce signed updater artifacts |

## 4a. Phase A results (2026-12-21)

Built:
- `src-tauri/` (Tauri 2.13.1, crate `reclone-pro-rust`, bundle id `com.reclone.pro.rs`, product `Reclone Pro Rust`, version 1.0.7). macOS window settings in `tauri.macos.conf.json` (overlay title bar, hidden title, traffic lights placed by macOS (right side on a Hebrew system), transparent + under-window vibrancy); other systems get a solid `#0c0d10` window.
- Plugins: `single-instance` (a second launch focuses the open window), `os`. Capability `capabilities/default.json` = core defaults + minimize / toggle-maximize / close / start-dragging + `os:default`.
- Icons copied from `resources/icon.icns` / `icon.ico` (same logo as Electron); PNG sizes made with `tauri icon resources/icon.png`.
- `reclone-stream` URI scheme (`src-tauri/src/stream.rs`): local files with HTTP byte ranges and CORS, URL built in Rust. Unit tests for ranges and Hebrew/space/`#?` paths.
- CSP: in the Tauri build only, `vite.config.ts` removes the Electron CSP `<meta>` (detected by `TAURI_ENV_PLATFORM`), and Tauri injects its own from `tauri.conf.json`. The Electron `dist/index.html` is byte-for-byte as before.
- `src/ui/lib/backend.tauri.ts`: the 7 phase-A members, plus window dragging on `.mac-drag-region` (Tauri ignores CSS `-webkit-app-region`), double click zooms. `backend.ts`: one-line switch. No component changed.
- npm scripts `tauri`, `tauri:dev`, `tauri:build` (Electron scripts untouched). New deps: `@tauri-apps/api`, `@tauri-apps/plugin-os`, dev `@tauri-apps/cli`.

Checks: `cargo clippy --all-targets -D warnings` clean, `cargo test` 2/2, `npm run build` passes, `tauri build --debug --bundles app` builds `Reclone Pro Rust.app`, Electron `npm run test:e2e` 80/81 (the batch-rename test is flaky under the full run and passes alone).

Spike answers:
- **Video over `reclone-stream://` in WKWebView: works.** In the bundled app under the real CSP: metadata loads, seek to 7.0 s lands exactly, playback continues; `fetch` with `Range: bytes=100-199` → `206`, `Content-Range: bytes 100-199/46973`. The custom-scheme approach stays; no localhost HTTP fallback needed.
- **Drag from Finder (tested on screen with a sandbox file):** Tauri's native event gives the full real path, Hebrew intact (`/private/tmp/reclone-qa-sandbox/local/קובץ מקומי.txt`), but the page gets **no** HTML5 `drop` while the native handler is on, so `FileBrowser.tsx` would never see it. Turning the native handler off would give the page `File` objects with no path, so that is no option.
  **Phase D design (no component change):** `backend.tauri.ts` listens to `onDragDropEvent`; on `over`/`drop` it dispatches a synthetic `dragover`/`drop` `DragEvent` on `document.elementFromPoint(x / devicePixelRatio, y / devicePixelRatio)` with a `DataTransfer` holding empty `File`s named like the dropped items; `getPathForFile(file)` returns the remembered path for that name (same-name files from different folders are kept in drop order). `leave` dispatches `dragleave` so the drop highlight clears.
- **Traffic lights:** with `trafficLightPosition` set they landed in the top-left corner, partly outside the window, over the refresh button. Cause: the Mac runs in Hebrew (right-to-left), where macOS puts the window buttons on the right, and Tauri computes the custom position as if left-to-right. Fix: the setting was removed; macOS now places them itself, top-right above the sidebar, clear of `מועדפים` (checked on screen). They sit a little closer to the corner than Electron's 16 px inset; fine-tune in phase D only if the user wants it.

Setup note: in a fresh checkout under Node 26, Electron's own installer stops while unzipping (the `extract-zip` hang noted in CLAUDE.md). Fix: unzip `~/Library/Caches/electron/electron-v33.4.11-darwin-arm64.zip` with `ditto -x -k` into `node_modules/electron/dist` and write `node_modules/electron/path.txt` = `Electron.app/Contents/MacOS/Electron`.

Deferred to phase B (with the updater members): updater plugin + public key — the user has not generated the signing key yet, and the plugin cannot start without one.

## 4b. Phase B results (2026-12-21)

All 25 phase-B members are implemented in Rust and wired in `src/ui/lib/backend.tauri.ts` (32 of 65 done in total).

New Rust modules in `src-tauri/src/`:
- `types.rs` — the JSON shapes of `src/types/index.ts`, field for field.
- `paths.rs` — local-remote names, local / cloud path cleaning, `sync_problem` (same / nested / root), filter flags, Hebrew ETA and error texts. Unit tests, including all sync-safety cases.
- `bwlimit.rs` — port of `bwlimit.ts`; tests = every case of `e2e/bwlimit.spec.ts`.
- `logs.rs` — 300-line backlog + `rclone:log` event.
- `rclone.rs` — finding rclone (own copy in the app folder first, then the usual places, then PATH), running it with argument lists only (no shell, no console window on Windows).
- `rcd.rs` — the background `rclone rcd` engine: 127.0.0.1, random port, random password via environment only, PID file + leftover cleanup, 3 failures → 60 s cool-down, automatic fallback to the command line.
- `core.rs` — shared state and the "engine first, command line second" rule.
- `browse.rs` — accounts, folder listing (local in Rust, cloud via engine / CLI), free space (statvfs / GetDiskFreeSpaceExW).
- `transfers.rs` — one rclone child per transfer, JSON stats → progress, the 100 ms throttle (newest update wins, the last one is never lost, other statuses go out at once), pause / resume / cancel (Mac / Linux: SIGSTOP / SIGCONT / SIGTERM; Windows: every thread suspended / resumed, TerminateProcess — Electron's pause never worked on Windows), notification per finished / failed transfer, all children stopped on quit.
- `sync.rs` — dry run with counts, sizes and the 2000-line cap; refused up front by `sync_problem` and again when the sync starts.
- `search.rs` — local walk or `rclone lsf -R`, batches of 25 / 150 ms through a Channel, exactly one `search:done`.
- `preview.rs` — Quick Look kinds, cloud video / audio / PDF / pictures streamed through the engine, others copied to a temp folder (size caps as in Electron), sips for RAW / HEIC; thumbnails (pictures, ffmpeg video frames, Quick Look PDF pages, Google Drive thumbnails, cloud picture copies).
- `stream.rs` — `reclone-stream` now also serves `/cloud` through the engine (password added in Rust, open-ended ranges capped at 4 MB).
- `updater.rs` — `tauri-plugin-updater` against the separate repository (`shalom202770/reclone-pro-rust`, `latest.json`), statuses in the existing `updater:status` shape. Without a public key the check answers with a clear Hebrew message.
- `commands.rs` — all commands; progress and search results through Channels, logs / search end / updater status as events.

Sandbox self-test (`src-tauri/selftest/phase-b.js`, development build only, refuses to run unless rclone uses the sandbox config): **42 / 42 pass** — detection, accounts, cloud + local listing (engine and command line give the same paths), free space, folder copy, second copy with `--ignore-existing`, progress shape and ≥ 100 ms spacing, pause (no progress while paused), resume, cancel (no late "failed"), missing-source message, dry run counts and sizes, the three guards in the preview and the root guard again at start, cloud + Hebrew local search, streamed cloud picture with a byte range, local + cloud text preview, thumbnail, updater answer, log backlog. Run with `RCLONE_DISABLE=Copy` (see the script header). Its output folder `/tmp/reclone-qa-sandbox/local/selftest-rust` is removed after each run.

Found and fixed while testing:
- **Safety:** at start-up the engine could start before rclone had reported where its accounts file is, and so use the default `~/.config/rclone/rclone.conf` instead of `RCLONE_CONFIG`. It happened once in a test run; that engine only received requests for the sandbox account names, which do not exist in the real file, so nothing was read from or written to the real accounts. Fix: rclone is marked "found" only after its config path is known, `--config` is passed only with a path rclone itself reported, and `RCLONE_CONFIG` is the default guess.
- At start-up the window asked for the rclone status before detection finished and showed "Rclone is missing". The first status / listing questions now wait for detection (Electron finishes it before opening the window).
- Commands that start processes ran on the main thread and crashed; they are async now.
- `createUpdaterArtifacts` needs the private signing key, so it is off for local builds and will be turned on in CI only.

Finding in the **Electron** edition (not changed, it is locked): with the background engine on, `listItems` puts the folder in front of paths that `operations/list` already returns from the account root, so a cloud folder two levels deep gets `Documents/Documents/...`. The Rust edition handles both answers correctly.

Checks: `cargo check` clean, `cargo clippy --all-targets -D warnings` clean, `cargo test` 15 / 15, `npm run build` passes (Electron included), the bundled debug app opens a sandbox cloud account and closes its engine on Quit.

**⛔ Stop: phase B is done. Switch the model to Sonnet for phases C and D.**

## 4c. Phase C results (2026-12-21)

The remaining 32 phase-C members are implemented and wired: **64 of 65 done**. Only `getPathForFile` (Finder drag-in) is left, for phase D as planned.

- Updater: the user created the signing key; the **public** key (`~/.tauri/reclone-pro.key.pub`) is now in `tauri.conf.json → plugins.updater.pubkey`. The private key was not read or copied. With no release published yet in `shalom202770/reclone-pro-rust`, checking answers in Hebrew that no version has been published yet.
- New Rust modules: `share_link.rs` (port of `shareLink.ts`, tests = every case of `e2e/shareLink.spec.ts`), `files.rs` (new folder, delete, rename, move, share link), `accounts.rs` (create with browser sign-in, Union, personal Google key with roll-back, delete, read / write rclone.conf, Homebrew, Google client-id check), `system.rs` (file pickers, notification, window theme, open file, open link), `downloads.rs` (Rclone and ffmpeg: https only, ≤ 5 redirects, SHA256 before unpacking, zip unpacked in Rust with zip-slip protection — no `extract-zip`), `tools.rs` (media / image conversion, zip / extract, checksum, info, duplicates; cloud files worked on in a private temp folder with ASCII names; old temp folders cleaned at start).
- New plugins: `dialog`, `opener` (called from Rust, so no new page permissions).

Deliberate differences from Electron (all safer, none changes what the UI sends):
- Moving several items never overwrites an item with the same name in the target (Electron's `renameSync` silently replaced it); it stops with a Hebrew message.
- Deleting the home folder or a drive root on this computer, or a whole cloud account root, is refused.
- New folder names must be a single name (no `/`, `\`, `..`).
- Checksums also work for cloud files (`rclone hashsum … --download`); Electron only hashed local files.
- Client secrets, tokens and passwords are never written to the log (Electron logged the whole `rclone config create` command line).

Sandbox self-test `src-tauri/selftest/phase-c.js` (fixtures from `scripts/vm/make-fixtures.mjs`): **50 / 50 pass** — local and cloud new folder / rename / delete, bad name refused, move + no-overwrite, account-root delete refused, share link answers, md5 / sha256 (cloud equals local), info for local and cloud folders, duplicates by content, local and cloud zip / unzip, ffmpeg status, local and cloud image conversion, local and cloud media conversion, unknown preset refused, config read / write, create alias + Union accounts in the **sandbox** config and delete them again, bad account name and bad Google key refused, client-id format check, theme, notification, non-web links refused. The sandbox `rclone.conf` was backed up first and is byte-for-byte the same afterwards. Phase B self-test re-run: 42 / 42.

Real downloads (with the user's OK, `src-tauri/selftest/downloads.js`, fresh temp data folder, macOS arm64): **7 / 7 pass** — Rclone v1.76.1 from downloads.rclone.org and ffmpeg 9.1 from ffmpeg.martin-riedl.de, each SHA256-checked, unpacked in Rust (no Node `extract-zip` hang), progress stages version → download (to 100%) → verify → unpack → done, the app switched to its own copies and listed the sandbox with its own rclone; ~5 s each; temp work folders removed afterwards. Windows / Linux downloads were untested at that point. **Windows ARM64 (22 Dec 2026): 7 / 7 pass** after fixing two real bugs: the Windows ffmpeg build was looked up through GitHub's "latest release" API (now a dated `autobuild-…` release with different file names → "no Windows build"), and the start check of `ffmpeg.exe` waited only 8 s (the first start took 9 s with Windows scanning it). Now the list comes from `releases/download/latest/checksums.sha256` (`pick_windows_build`, unit-tested) and the wait is 30 s. Linux downloads still untested.

Not exercised automatically (need a person or would install software): the file pickers, opening a file / link, Homebrew install, Google / OneDrive / Dropbox sign-in, replacing a real Google key. Windows / Linux code paths compile only on those systems (CI).

Checks: `cargo check` clean, `cargo clippy --all-targets -D warnings` clean, `cargo test` 27 / 27, `npm run build` passes (Electron included).

## 4d. Phase D results (2026-12-21)

**All 65 `Backend` members are implemented.** Details and screenshots: `docs/qa-tauri/QA-REPORT.md`.

- `getPathForFile` + a drag bridge in `backend.tauri.ts`: with Tauri's native drag-drop on (the only way to get real paths from Finder / Explorer), the page gets no `drop` of its own — neither for outside files nor for drags inside the page. Every native drag event is re-dispatched to the page as `dragover` / `drop` / `dragleave` on the element under the pointer: outside files as empty `File`s with the same names (their real paths returned by `getPathForFile`), page drags with the `application/x-reclone-items` data captured at `dragstart`. Shift is read from the OS at release (new Rust command `shift_down`: CoreGraphics on macOS, `GetAsyncKeyState` on Windows). On macOS over the sidebar Tauri reports "left" instead of a drop, so page drags fall back to WebKit's `dragend` release point when it is inside the window.
- macOS drop positions are already CSS pixels (measured), so they are not divided by the screen scale; Windows / Linux still to be confirmed.
- Checked on screen in the sandbox: Finder → pane upload, pane → pane copy, pane → a specific folder in the other pane, folder → sidebar favorites, window drag by the top bar, traffic lights, Escape closing modals.
- Side-by-side with the current Electron edition at 1360×880 (`docs/qa-tauri/electron/` vs `docs/qa-tauri/tauri/`): main list, grid, context menu, four settings tabs, transfers drawer, log, compare, narrow window, light theme — no visual difference found. Only differences: log time format (24 h vs. 12 h) and the update tab saying "check failed" until the first Rust release is published.
- No component in `src/ui` changed in any phase.
- Not yet checked: Shift+drag on screen, everything on Windows / Linux (planned next in the Parallels VMs). (Later done: see §4e and §4f.)

## 4e. Windows and Linux round (Parallels VMs, 2026-12-21)

VMs: Windows 11 ARM64 and Ubuntu 26.04 ARM64 on this Mac, driven with `prlctl exec`. Setup / build / test scripts are in `scripts/vm/` (official sources only, every download checked: Node SHASUMS256, rustup .sha256, VS installer Authenticode, LLVM release digest). Each VM builds a local copy of the repo (`~/reclone-build`) with its own `node_modules`; its own sandbox comes from `scripts/vm/make-sandbox.mjs` (same names and sizes as the Mac one), phase-C fixtures from `make-fixtures.mjs`.

| | macOS arm64 | Ubuntu arm64 | Windows arm64 |
|---|---|---|---|
| build, `clippy -D warnings`, `cargo test` | ✅ 27/27 | ✅ 27/27 | ✅ 27/27 |
| downloads self-test (rclone + ffmpeg for that system) | 7/7 | 7/7 | 7/7 |
| phase B self-test (incl. pause / resume on Windows) | 42/42 | 42/42 | 42/42 |
| phase C self-test | 50/50 | 50/50 | 50/50 |
| app opens, RTL, accounts, free space | ✅ | ✅ | ✅ |
| page drag pane → folder in the other pane | ✅ | ✅ | ✅ |

Found and fixed in this round:
- Windows on ARM64 needs Clang for the TLS crypto crates (`ring`, `aws-lc`); the Visual Studio Clang component is not offered on ARM64, so the official LLVM installer is used (CI: x64 Windows runners do not need it).
- The paths unit test was macOS-only; split per system with real Windows cases (`C:\…`, `file:///C:/…`, `/c/Users/…`).
- Self-tests are now cross-platform (sandbox in `C:/tmp` on Windows, paths compared with `/`, CRLF-tolerant config compare — rclone writes CRLF on Windows).
- **Page drag and drop, per engine (measured):** WKWebView (macOS) sends native over / drop (sometimes "leave" instead of drop over the sidebar) and an exact `dragend` point; WebView2 (Windows) sends **no** native events for page drags but an exact `dragend` point; WebKitGTK (Linux) sends real `dragover` events but `dragend` reports the **start** point, and `getData()` does not return the pane's data. The bridge now: records the pane's data as it is written (`DataTransfer.setData`), drops at the last real `dragover` point if there was one, else at `dragend`'s point; nothing is dropped if the engine handled the drop itself or the pointer left the window; and it waits 50 ms between the synthetic `dragover` and `drop` so React has applied the target folder (without that, a drop on a folder landed in the pane's own folder on Windows).
- Known limit: Escape-cancel of a page drag cannot be told apart from a release on macOS / Windows (`dragend` says `none` in both cases), so a drag cancelled with Escape over a valid target is still dropped there.

## 4f. Clean-up before the first release (2026-12-21)

- The phase-A spikes (video seek, drag-drop logging: `RECLONE_SPIKE_VIDEO`, `RECLONE_SPIKE_DND`) are removed. Their answers are recorded in §4a, §4d and §4e.
- The self-test harness stays as a small debug-only module `src-tauri/src/selftest.rs` (`RECLONE_SELFTEST`, command `selftest_report`); it does nothing in release builds, and `window.__recloneBackend` is set only in development builds.
- One fixture script for every system: `scripts/vm/make-fixtures.mjs` (the macOS-only `phase-c-setup.sh` is gone).
- Notifications use plain titles without emoji ("ההעברה הושלמה", "ההעברה נכשלה", "עדכון מוכן להתקנה", "כונן Union נוצר") — the user found the rocket emoji "AI-looking".
- CLAUDE.md and docs/ROADMAP.md describe both editions.

Still to do for the first release: the separate GitHub repository, a CI workflow (macOS arm64 + x64, Windows x64 + arm64 — arm64 needs LLVM/Clang, Linux AppImage / deb) with `bundle.createUpdaterArtifacts` turned on there and the signing key from secrets, then the first `tauri-v1.0.7` release. A manual check of Shift+drag (move) by the user.

## 5. Open decisions (answered by the user before coding)

- **Q1** App name in /Applications for the Tauri edition.
- **Q2** Where Tauri releases and `latest.json` live (same repo with a separate tag/channel vs a separate repo).
- **Q3** Share accounts (`rclone.conf`) and UI settings with the Electron edition, or keep them apart.
- **Q4** Bundle rclone inside the app (sidecar) or keep "download on demand" like Electron.

Answers (user, 2026-12-21):
- **Q1:** `Reclone Pro Rust` (product name; bundle id `com.reclone.pro.rs`).
- **Q2:** a separate GitHub repository (e.g. `shalom202770/reclone-pro-rust`); updater endpoint `https://github.com/<owner>/<that-repo>/releases/latest/download/latest.json`. The Electron repo's releases are never touched.
- **Q3:** accounts shared (same `rclone.conf`, found the same way as the Electron edition), UI settings separate (own WebKit storage under the new bundle id).
- **Q4:** rclone downloaded on demand like Electron (no sidecar); ffmpeg too.

## Shared drives (1.0.5)

- `list_shared_drives` runs `rclone backend drives <remote>:`; `add_shared_drive` makes a new Drive account with the same sign-in and key plus `team_drive=<id>`. `RemoteInfo.isSharedDrive` marks such accounts. UI: `src/ui/components/SharedDrives.tsx` (Rust edition only).
- "Shared with me": `add_shared_with_me` does the same with `shared_with_me=true` (`RemoteInfo.isSharedWithMe`). Its top level is a list, not a folder (rclone would write to "My Drive"), so `Rclone::check_can_write` refuses writes there.
- Self-test `src-tauri/selftest/shared-drives.js` (14 checks, macOS): needs a throw-away `RCLONE_CONFIG` with one made-up account `[fake_drive]` (secret `made-up-secret`, token `made-up-token`), a wrapper at `RECLONE_DATA_DIR/bin/rclone` that answers `backend drives` with `Office` (id `0AOffice`) and `עמותה לדוגמה`, and `tauri dev --config` with an older version and another identifier. Not yet checked with a real Google account.
- ffmpeg on Windows: `.github/workflows/windows-check.yml` downloads, checks, unpacks and starts the real build on a Windows x64 runner with the app's own code (`real_windows_ffmpeg_download`).

## Dragging, free space, same names (1.0.6)

- A drop inside one account or one disk moves, elsewhere it copies; Shift = move, Option / Ctrl = copy (`dropOperation` in `src/ui/lib/paths.ts`, keys from the `drop_keys` command; not read on Linux). A cloud folder move is one server-side change when the target has no folder of that name.
- Single files must never get `--no-check-dest`: it switches `--ignore-existing` off and an existing file is replaced. A single file that rclone skipped is reported as failed. The locked Electron edition still has that flag (`electron/rclone.ts`).
- `check_space` (`src-tauri/src/space.rs`, `src/ui/lib/spaceCheck.ts`) runs before transfers of 50 MB or more or of unknown size; sizes are lower bounds, and shared drives are not judged. Syncs, rules and "try again" are not checked.
- Self-tests: `src-tauri/selftest/space.js` (9 checks) and `drag-move.js` (6 checks); their headers say what they need.
