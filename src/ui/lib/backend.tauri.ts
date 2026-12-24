import { Channel, invoke as tauriInvoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { platform as osPlatform } from '@tauri-apps/plugin-os';
import type { Backend } from '../../types/backend';
import type { LogEntry, RcloneItem, TransferTask } from '../../types';

/**
 * The Rust + Tauri implementation of `Backend` (see `src/types/backend.ts`, `TAURI_MIGRATION.md`).
 * `backend.ts` picks it only when the page runs inside Tauri, so nothing here runs in the Electron edition.
 *
 * Members are added phase by phase. A member that is not here yet is answered by the fallback in `backend.ts`
 * (a rejected promise / no-op subscription), exactly as when no engine is attached.
 */

export const isTauri = (): boolean => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

/** Rust answers errors with a plain string; the UI reads `error.message`, as with Electron. */
const invoke = async <T>(cmd: string, args?: Record<string, unknown>): Promise<T> => {
  try {
    return await tauriInvoke<T>(cmd, args);
  } catch (e) {
    throw e instanceof Error ? e : new Error(typeof e === 'string' ? e : JSON.stringify(e));
  }
};

/** A Tauri event as an `on…` subscription: the unsubscribe function is returned at once, as the contract wants. */
const subscribe = <T>(event: string, cb: (payload: T) => void): (() => void) => {
  let off: UnlistenFn | undefined;
  let gone = false;
  listen<T>(event, (e) => cb(e.payload)).then((fn) => { if (gone) fn(); else off = fn; }).catch(() => {});
  return () => { gone = true; off?.(); };
};

/**
 * A high-rate stream (transfer progress, search results) arrives through one Channel registered with Rust the first
 * time someone listens; every listener on the page gets each message.
 */
const channelStream = <T>(registerCmd: string) => {
  const listeners = new Set<(p: T) => void>();
  let registered = false;
  return (cb: (p: T) => void): (() => void) => {
    listeners.add(cb);
    if (!registered) {
      registered = true;
      const ch = new Channel<T>();
      ch.onmessage = (msg) => listeners.forEach((l) => l(msg));
      invoke(registerCmd, { channel: ch }).catch(() => { registered = false; });
    }
    return () => { listeners.delete(cb); };
  };
};

const onTransfer = channelStream<Partial<TransferTask> & { id: string }>('subscribe_transfers');
const onSearch = channelStream<{ id: string; items: RcloneItem[] }>('subscribe_search');

/** Tauri names → the Node names the UI already compares against (`darwin`, `win32`, `linux`). */
const nodePlatform = (): string => {
  const p = osPlatform();
  return p === 'macos' ? 'darwin' : p === 'windows' ? 'win32' : p;
};

const win = () => getCurrentWindow();

/**
 * Drag and drop. While Tauri's native drag-drop is on (it must be: it is the only way to learn the real path of a file
 * dragged in from Finder / Explorer), the page receives NO `drop` event of its own — not for files from outside, and
 * not for drags inside the page either (between panes, to the sidebar). So every native drag event is passed on to
 * the page as ordinary `dragover` / `drop` / `dragleave` events on the element under the pointer:
 *  - files from outside: a `DataTransfer` with empty `File`s of the same names; `getPathForFile(file)` then returns
 *    the real path for that name;
 *  - a drag that started in the page: the same `application/x-reclone-items` data the pane put on it at `dragstart`,
 *    and the keys held (Shift = move, Option / Ctrl = copy) read from the system at the moment of the drop.
 * The UI code stays as it is.
 */
const DRAG_MIME = 'application/x-reclone-items'; // same as DRAG_MIME in components/FileBrowser.tsx
const droppedPaths = new Map<string, string[]>();
const baseName = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() || p;

function installDragBridge() {
  let lastTarget: Element | null = null;
  let names: string[] = [];
  let internal: string | null = null;
  let dropped = false;
  let lastOver: { x: number; y: number } | null = null;
  let leftWindow = false;
  // Measured on macOS: the position already is in page (CSS) pixels, although the type says physical. Elsewhere it
  // is divided by the screen scale (to be confirmed on Windows / Linux).
  const at = (pos: { x: number; y: number }) => {
    const r = nodePlatform() === 'darwin' ? 1 : window.devicePixelRatio || 1;
    return { x: pos.x / r, y: pos.y / r };
  };
  const fire = (type: 'dragover' | 'drop' | 'dragleave', target: Element, x: number, y: number, keys: 'move' | 'copy' | null = null) => {
    const dt = new DataTransfer();
    if (internal) dt.setData(DRAG_MIME, internal);
    else for (const n of names) dt.items.add(new File([], n));
    dt.dropEffect = keys === 'move' && internal ? 'move' : 'copy';
    target.dispatchEvent(new DragEvent(type, { bubbles: true, cancelable: true, composed: true, clientX: x, clientY: y, shiftKey: keys === 'move', altKey: keys === 'copy', dataTransfer: dt }));
  };
  const dropAt = async (x: number, y: number) => {
    dropped = true;
    const keys = internal ? await invoke<'move' | 'copy' | null>('drop_keys').catch(() => null) : null;
    const el = document.elementFromPoint(x, y);
    if (!el) return;
    fire('dragover', el, x, y, keys);
    // let React apply what dragover decided (the folder under the pointer) before the drop reads it; on Windows no
    // native "over" events come first, so without this pause a drop on a folder would land in the pane's own folder
    await new Promise((r) => setTimeout(r, 50));
    fire('drop', el, x, y, keys);
  };
  const reset = () => { lastTarget = null; names = []; internal = null; };

  // The pane's data is remembered as it is written: WebKitGTK (Linux) does not give it back through getData().
  let written: string | null = null;
  const setData = DataTransfer.prototype.setData;
  DataTransfer.prototype.setData = function (this: DataTransfer, format: string, data: string) {
    if (format === DRAG_MIME) written = data;
    return setData.call(this, format, data);
  };
  document.addEventListener('dragstart', () => { written = null; }, true);
  // bubble phase: runs after the pane's own dragstart handler has put its data on the drag
  document.addEventListener('dragstart', (e) => {
    internal = written || e.dataTransfer?.getData(DRAG_MIME) || null;
    dropped = false;
    lastOver = null;
    leftWindow = false;
  });
  // Where a page drag is released differs per engine (measured):
  //  - Linux (WebKitGTK): real `dragover` events reach the page, but `dragend` reports the START point;
  //  - macOS (WKWebView) and Windows (WebView2): no real `dragover`, but `dragend` has the exact release point.
  // So the last real dragover wins, else dragend's point. A real `drop` (the engine handled it) or a pointer that
  // left the window means nothing is dropped here.
  document.addEventListener('dragover', (e) => {
    if (e.isTrusted && internal) { lastOver = { x: e.clientX, y: e.clientY }; leftWindow = false; }
  }, true);
  document.addEventListener('dragleave', (e) => {
    if (e.isTrusted && internal && e.relatedTarget === null) leftWindow = true;
  }, true);
  document.addEventListener('drop', (e) => { if (e.isTrusted) dropped = true; }, true);
  document.addEventListener('dragend', (e) => {
    const point = lastOver ?? { x: e.clientX, y: e.clientY };
    setTimeout(() => {
      const inside = point.x >= 0 && point.y >= 0 && point.x <= window.innerWidth && point.y <= window.innerHeight;
      if (internal && !dropped && !leftWindow && inside) void dropAt(point.x, point.y).finally(reset);
      else if (!dropped) reset();
    }, 120);
  });

  getCurrentWebview().onDragDropEvent(async (event) => {
    const p = event.payload;
    if (p.type === 'enter') {
      names = p.paths.map(baseName);
    } else if (p.type === 'over') {
      if (!internal && names.length === 0) return;
      const { x, y } = at(p.position);
      const el = document.elementFromPoint(x, y);
      if (el !== lastTarget && lastTarget) fire('dragleave', lastTarget, x, y);
      lastTarget = el;
      if (el) fire('dragover', el, x, y);
    } else if (p.type === 'drop') {
      const { x, y } = at(p.position);
      if (p.paths.length) {
        internal = null;
        names = p.paths.map(baseName);
        droppedPaths.clear();
        for (const path of p.paths) {
          const n = baseName(path);
          droppedPaths.set(n, [...(droppedPaths.get(n) || []), path]);
        }
      }
      if (internal || names.length) await dropAt(x, y);
      reset();
    } else {
      // "left": the pointer left the window (or, for a drag from the page, sometimes the release itself: see dragend)
      if (lastTarget) fire('dragleave', lastTarget, 0, 0);
      lastTarget = null;
      if (!internal) names = [];
    }
  }).catch(() => {});
}

const control = (action: 'minimize' | 'maximize' | 'close') => {
  const w = win();
  (action === 'minimize' ? w.minimize() : action === 'maximize' ? w.toggleMaximize() : w.close()).catch(() => {});
};

export const tauriBackend: Partial<Backend> = {
  // ---- phase A: system and window ----
  // phase D: the real path of a file dropped from Finder / Explorer (see installDragBridge)
  getPathForFile: (file) => droppedPaths.get(file.name)?.shift() ?? '',
  get isMac() { return nodePlatform() === 'darwin'; },
  get isWindows() { return nodePlatform() === 'win32'; },
  get platform() { return nodePlatform(); },

  windowMinimize: () => control('minimize'),
  windowMaximize: () => control('maximize'),
  windowClose: () => control('close'),
  windowControl: (action) => control(action),

  // ---- phase B: engine, logs, folders, transfers, sync preview, search, preview, updates ----
  detectRclone: (customPath) => invoke('detect_rclone', { customPath }),
  getSettings: () => invoke('get_settings'),
  setFastEngine: (enabled) => invoke('set_fast_engine', { enabled }),
  getLogBacklog: () => invoke<LogEntry[]>('get_log_backlog'),
  onLog: (cb) => subscribe<LogEntry>('rclone:log', cb),

  listRemotes: () => invoke('list_remotes'),
  listItems: (remote, path, showHidden = false) => invoke('list_items', { remote, path, showHidden }),
  getStorageUsage: (remote) => invoke('get_storage_usage', { remote }),

  startTransfer: (task, settings) => invoke('start_transfer', { task, settings }),
  pauseTransfer: (taskId) => invoke('pause_transfer', { taskId }),
  resumeTransfer: (taskId) => invoke('resume_transfer', { taskId }),
  cancelTransfer: (taskId) => invoke('cancel_transfer', { taskId }),
  onTransferProgress: (cb) => onTransfer(cb),

  previewSync: (id, srcRemote, srcPath, dstRemote, dstPath, mode, checksum, filters) =>
    invoke('preview_sync', { id, srcRemote, srcPath, dstRemote, dstPath, mode, checksum, filters }),
  cancelSyncPreview: (id) => invoke('cancel_sync_preview', { id }),
  searchStart: (id, remote, path, term) => invoke('search_start', { id, remote, path, term }),
  searchCancel: (id) => invoke('search_cancel', { id }),
  onSearchBatch: (cb) => onSearch(cb),
  onSearchDone: (cb) => subscribe('search:done', cb),

  getPreview: (remote, filePath, size) => invoke('get_preview', { remote, filePath, size }),
  getThumbnailUrl: (remote, filePath, fileId) => invoke('get_thumbnail_url', { remote, filePath, fileId }),

  checkForUpdates: () => invoke('check_for_updates'),
  downloadUpdate: () => invoke('download_update'),
  installUpdate: () => { invoke('install_update').catch(() => {}); },
  onUpdaterStatus: (cb) => subscribe('updater:status', cb),

  // ---- phase C: files, accounts, system, downloads, tools ----
  getShareLink: (remote, filePath, isDir) => invoke('get_share_link', { remote, filePath, isDir }),
  createFolder: (remote, path, folderName) => invoke('create_folder', { remote, path, folderName }),
  deleteItem: (remote, itemPath, isDir) => invoke('delete_item', { remote, itemPath, isDir }),
  renameItem: (remote, oldPath, newPath) => invoke('rename_item', { remote, oldPath, newPath }),
  moveItems: (sourcePaths, targetDir, remote) => invoke('move_items', { sourcePaths, targetDir, remote }),

  createRemote: (name, type, params) => invoke('create_remote', { name, type, params }),
  createUnionRemote: (name, upstreams, policy) => invoke('create_union_remote', { name, upstreams, policy }),
  updateRemoteKey: (name, clientId, clientSecret) => invoke('update_remote_key', { name, clientId, clientSecret }),
  listSharedDrives: (remote) => invoke('list_shared_drives', { remote }),
  addSharedDrive: (source, driveId, driveName) => invoke('add_shared_drive', { source, driveId, driveName }),
  addSharedWithMe: (source) => invoke('add_shared_with_me', { source }),
  checkSpace: (dstRemote, dstPath, items) => invoke('check_space', { dstRemote, dstPath, items }),
  checkGoogleClientId: (clientId) => invoke('check_google_client_id', { clientId }),
  deleteRemote: (name) => invoke('delete_remote', { name }),
  readConfigContent: () => invoke('read_config_content'),
  writeConfigContent: (content) => invoke('write_config_content', { content }),
  installViaHomebrew: () => invoke('install_via_homebrew'),

  pickFilesForUpload: () => invoke('pick_files_for_upload'),
  pickFolderForUpload: () => invoke('pick_folder_for_upload'),
  showNotification: (title, body) => invoke('show_notification', { title, body }),
  setNativeTheme: (mode) => invoke('set_native_theme', { mode }),
  openPath: (filePath, remote) => invoke('open_path', { filePath, remote }),
  openExternal: (url) => invoke('open_external', { url }),

  installRcloneDownload: () => invoke('install_rclone_download'),
  installForWindows: () => invoke('install_rclone_download'),
  onRcloneInstallProgress: (cb) => subscribe('rclone:install-progress', cb),
  ffmpegStatus: () => invoke('ffmpeg_status'),
  installFfmpeg: () => invoke('install_ffmpeg'),
  onFfmpegInstallProgress: (cb) => subscribe('ffmpeg:install-progress', cb),

  mediaConvert: (inputPath, outputPath, preset, remote) => invoke('media_convert', { inputPath, outputPath, preset, remote }),
  saveFileBytes: (filePath, dataBase64, overwrite, remote, fileId) => invoke('save_file_bytes', { filePath, dataBase64, overwrite, remote, fileId }),
  windowButtonsSide: () => invoke('window_buttons_side'),
  setWindowFullscreen: (on) => invoke('set_window_fullscreen', { on }),
  imageConvert: (inputPath, targetFormat, remote) => invoke('image_convert', { inputPath, targetFormat, remote }),
  archiveCompress: (sourcePath, outputPath, remote) => invoke('archive_compress', { sourcePath, outputPath, remote }),
  archiveExtract: (archivePath, destDir, remote) => invoke('archive_extract', { archivePath, destDir, remote }),
  getChecksum: (filePath, algorithm, remote) => invoke('get_checksum', { filePath, algorithm, remote }),
  getFileMetadata: (filePath, remote) => invoke('get_file_metadata', { filePath, remote }),
  findDuplicates: (dirPath, remote) => invoke('find_duplicates', { dirPath, remote }),
};

/**
 * Window dragging. Electron reads the CSS `-webkit-app-region: drag` on `.mac-drag-region` (the top bar);
 * Tauri does not, so the same class is honoured here: a left press on empty bar space drags the window,
 * a double click zooms it (as in Finder). Buttons, fields and `.mac-no-drag` keep working normally.
 */
const INTERACTIVE = 'button, a, input, textarea, select, label, summary, [role="button"], [role="tab"], [role="menuitem"], [contenteditable="true"], .mac-no-drag';

function installWindowDrag() {
  document.addEventListener('mousedown', (e) => {
    if (e.button !== 0) return;
    const target = e.target as Element | null;
    if (!target?.closest('.mac-drag-region') || target.closest(INTERACTIVE)) return;
    if (e.detail === 2) win().toggleMaximize().catch(() => {});
    else win().startDragging().catch(() => {});
  });
}

/**
 * The engine's own messages (errors, notifications, log lines) follow the interface language. The translation
 * provider already writes the language to <html lang>, so it is read from there.
 */
function followLanguage() {
  let last = '';
  const send = () => {
    const lang = document.documentElement.lang === 'en' ? 'en' : 'he';
    if (lang === last) return;
    last = lang;
    invoke('set_language', { lang }).catch(() => { last = ''; });
  };
  send();
  new MutationObserver(send).observe(document.documentElement, { attributes: true, attributeFilter: ['lang'] });
}

if (isTauri()) { installWindowDrag(); installDragBridge(); followLanguage(); }

// development build only: lets the sandbox self-test (src-tauri/selftest/) call the engine exactly as the UI does
if (isTauri() && import.meta.env.DEV) (window as unknown as { __recloneBackend: Partial<Backend> }).__recloneBackend = tauriBackend;
