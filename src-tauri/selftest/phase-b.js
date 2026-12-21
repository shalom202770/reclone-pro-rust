// Phase B sandbox self-test. Runs inside the development build's window and calls the engine exactly as the UI does
// (through window.__recloneBackend = backend.tauri.ts). Results are printed to the terminal as "[selftest] ...".
//
// Run (from the repo root):
//   RCLONE_CONFIG=/tmp/reclone-qa-sandbox/rclone.conf RCLONE_DISABLE=Copy RECLONE_DATA_DIR=<temp dir> \
//   RECLONE_SELFTEST=$PWD/src-tauri/selftest/phase-b.js npm run tauri:dev
//
// RCLONE_DISABLE=Copy: both sandbox accounts are folders on this disk, so rclone would copy server-side in a blink;
// with it the big file really streams and the speed limit, pause and resume can be tested.
//
// Safety: it refuses to run unless rclone uses the sandbox config, and it only writes under
// QA_גיבוי:selftest-rust (= /tmp/reclone-qa-sandbox/local/selftest-rust). Remove that one folder before and after a
// run: rm -rf /tmp/reclone-qa-sandbox/local/selftest-rust
(async () => {
  const say = (m) => window.__TAURI_INTERNALS__.invoke('selftest_report', { msg: 'selftest ' + m });
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  for (let i = 0; i < 100 && !window.__recloneBackend; i++) await sleep(100);
  const b = window.__recloneBackend;
  if (!b) { say('FAIL no backend on window (run with npm run tauri:dev)'); return; }
  let pass = 0; let fail = 0;
  const ok = (name, cond, detail = '') => { if (cond) { pass++; say('PASS ' + name); } else { fail++; say('FAIL ' + name + (detail ? ': ' + detail : '')); } };
  // works on macOS, Linux and Windows (sandbox in C:/tmp there); paths are compared with / and without case
  const WIN = navigator.userAgent.includes('Windows');
  const SB = WIN ? 'C:/tmp/reclone-qa-sandbox' : '/tmp/reclone-qa-sandbox';
  const norm = (p) => String(p || '').replace(/\\/g, '/');
  const same = (a, b) => norm(a).toLowerCase() === norm(b).toLowerCase();
  const SANDBOX_CONF = SB + '/rclone.conf';
  const SRC = 'QA_ענן_ניסוי';
  const DST = 'QA_גיבוי';
  const OUT = 'selftest-rust';

  try {
    // ---- rclone, safety guard ----
    let s = await b.getSettings();
    for (let i = 0; i < 50 && !s.rcloneDetected; i++) { await sleep(200); s = await b.getSettings(); }
    ok('rclone detected', s.rcloneDetected, JSON.stringify(s));
    if (!same(s.rcloneConfigPath, SANDBOX_CONF)) { say('FAIL refusing to run: config is ' + s.rcloneConfigPath); return; }
    const det = await b.detectRclone();
    ok('detectRclone', det.detected && same(det.configPath, SANDBOX_CONF), JSON.stringify(det));

    // ---- accounts, listing ----
    const remotes = await b.listRemotes();
    const names = remotes.map((r) => r.name);
    ok('listRemotes has local + both sandbox accounts', names[0] === 'Local Mac' && names.includes(SRC) && names.includes(DST), names.join(','));
    ok('listRemotes types', remotes.find((r) => r.name === SRC)?.type === 'alias' && remotes[0].isLocal === true);

    const root = await b.listItems(SRC, '');
    ok('cloud root listing', root.some((i) => i.Name === 'Documents' && i.IsDir && i.Path === 'Documents'), JSON.stringify(root.slice(0, 2)));
    ok('hidden files hidden by default', !root.some((i) => i.Name.startsWith('.')));
    const docsEngine = await b.listItems(SRC, 'Documents');
    ok('subfolder paths via engine', docsEngine.length > 0 && docsEngine.every((i) => i.Path === 'Documents/' + i.Name), docsEngine[0]?.Path);
    await b.setFastEngine(false);
    const docsCli = await b.listItems(SRC, 'Documents');
    ok('subfolder paths via command line', docsCli.length === docsEngine.length && docsCli.every((i) => i.Path === 'Documents/' + i.Name), docsCli[0]?.Path);
    await b.setFastEngine(true);
    const local = await b.listItems('Local Mac', SB + '/local');
    ok('local listing', local.some((i) => i.Name === 'קובץ מקומי.txt' && same(i.Path, SB + '/local/קובץ מקומי.txt') && !i.IsDir && i.MimeType === 'text/plain'), JSON.stringify(local.map((i) => i.Name)));
    ok('local listing ISO dates', local.every((i) => /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z$/.test(i.ModTime)));
    let missingErr = '';
    try { await b.listItems('Local Mac', SB + '/does-not-exist'); } catch (e) { missingErr = e.message; }
    ok('missing local folder rejects with a message', missingErr.length > 0, missingErr);

    const disk = await b.getStorageUsage('Local Mac');
    ok('local free space', disk.total > 0 && disk.free > 0 && disk.used > 0, JSON.stringify(disk));
    const cloud = await b.getStorageUsage(SRC);
    ok('cloud free space answered', typeof cloud.total === 'number', JSON.stringify(cloud));

    // ---- transfers ----
    const updates = {};
    const off = b.onTransferProgress((u) => { (updates[u.id] ||= []).push({ ...u, at: performance.now() }); });
    const waitFor = async (id, statuses, ms = 30000) => {
      const t0 = performance.now();
      while (performance.now() - t0 < ms) {
        const last = (updates[id] || []).filter((u) => u.status && u.status !== 'running').pop();
        if (last && statuses.includes(last.status)) return last;
        await sleep(50);
      }
      return null;
    };
    const task = (id, name, srcPath, dstPath, isDir, op) => ({ id, name, srcRemote: SRC, srcPath, dstRemote: DST, dstPath, size: 0, transferred: 0, percentage: 0, speed: '0 B/s', speedBytes: 0, eta: '--', status: 'queued', operation: op, startTime: Date.now(), isDir });
    const perf = { transfers: 4, checkers: 8, retries: 1, checksum: false, bwlimitDownload: '0', bwlimitUpload: '0' };

    await b.startTransfer(task('t-folder', 'Documents', 'Documents', `${OUT}/Documents`, true, 'copy'), perf);
    const done1 = await waitFor('t-folder', ['completed', 'failed']);
    ok('folder copy completes', done1?.status === 'completed', JSON.stringify(done1));
    const copied = await b.listItems(DST, `${OUT}/Documents`);
    ok('folder copy landed', copied.length === docsEngine.length, `${copied.length} vs ${docsEngine.length}`);

    // --ignore-existing: a second copy over the same target must not fail and must not overwrite
    await b.startTransfer(task('t-again', 'Documents', 'Documents', `${OUT}/Documents`, true, 'copy'), perf);
    ok('second copy (ignore existing) completes', (await waitFor('t-again', ['completed', 'failed']))?.status === 'completed');

    // a slow single file (speed limit) for progress, pause, resume, cancel
    const slow = { ...perf, bwlimitDownload: '4M', bwlimitUpload: '4M' };
    await b.startTransfer(task('t-big', 'big-video.mp4', 'big-video.mp4', `${OUT}/big-video.mp4`, false, 'copyto'), slow);
    await sleep(3500);
    const running = (updates['t-big'] || []).filter((u) => u.status === 'running');
    ok('progress updates arrive', running.length >= 2 && running.some((u) => u.transferred > 0), String(running.length));
    const gaps = running.slice(1).map((u, i) => u.at - running[i].at);
    ok('progress throttled to >= ~100ms', gaps.every((g) => g >= 90), gaps.map((g) => Math.round(g)).join(','));
    ok('progress shape', running.length > 0 && typeof running[0].speed === 'string' && running[0].speed.endsWith('MB/s') && typeof running[0].eta === 'string' && Array.isArray(running[0].subFiles), JSON.stringify(running[0]));

    await b.pauseTransfer('t-big');
    ok('pause reported', (await waitFor('t-big', ['paused'], 3000))?.status === 'paused');
    const before = (updates['t-big'] || []).length;
    await sleep(2500);
    const during = (updates['t-big'] || []).slice(before).filter((u) => u.status === 'running');
    ok('no progress while paused', during.length === 0, String(during.length));
    await b.resumeTransfer('t-big');
    await sleep(2500);
    const after = (updates['t-big'] || []).slice(before).filter((u) => u.status === 'running' && u.transferred > 0);
    ok('progress again after resume', after.length > 0);
    await b.cancelTransfer('t-big');
    ok('cancel reported', (await waitFor('t-big', ['cancelled'], 3000))?.status === 'cancelled');
    await sleep(1500);
    const lateFail = (updates['t-big'] || []).some((u) => u.status === 'failed');
    ok('no "failed" after cancel', !lateFail);

    // missing local source fails with a Hebrew message
    await b.startTransfer({ ...task('t-missing', 'x', SB + '/nope.bin', `${OUT}/nope.bin`, false, 'copyto'), srcRemote: 'Local Mac' }, perf);
    const miss = await waitFor('t-missing', ['failed'], 5000);
    ok('missing source fails clearly', miss?.status === 'failed' && /לא נמצאו/.test(miss.error || ''), miss?.error);
    off();

    // ---- sync preview and its guards ----
    const pv = await b.previewSync('p1', SRC, 'Documents', DST, `${OUT}/Documents`, 'mirror', false);
    ok('dry run: identical folders', !pv.error && pv.counts.same === docsEngine.length && pv.counts.copy === 0 && pv.counts.del === 0, JSON.stringify(pv.counts) + ' ' + pv.error);
    const pv2 = await b.previewSync('p2', SRC, '', DST, `${OUT}/Documents`, 'update', false);
    ok('dry run: new files counted with sizes', !pv2.error && pv2.counts.copy > 0 && pv2.bytes.copy > 0, JSON.stringify(pv2.counts) + JSON.stringify(pv2.bytes));
    ok('guard: same folder', (await b.previewSync('p3', SRC, 'Documents', SRC, 'Documents/', 'update', false)).error === 'blocked:same');
    ok('guard: nested folder', (await b.previewSync('p4', SRC, 'Documents', SRC, 'Documents/x', 'update', false)).error === 'blocked:nested');
    ok('guard: mirror onto account root', (await b.previewSync('p5', SRC, 'Documents', DST, '', 'mirror', false)).error === 'blocked:root');
    // a mirror sync whose target is the account root is refused again when it starts
    const synced = [];
    const off2 = b.onTransferProgress((u) => { if (u.id === 's-root') synced.push(u); });
    await b.startTransfer({ ...task('s-root', 'root', 'Documents', '', true, 'sync'), syncMode: 'mirror' }, perf);
    await sleep(800);
    off2();
    ok('guard at start: mirror onto root refused', synced.some((u) => u.status === 'failed' && u.error === 'blocked:root'), JSON.stringify(synced));

    // ---- search ----
    const found = [];
    let doneInfo = null;
    const offB = b.onSearchBatch((p) => { if (p.id === 'q1') found.push(...p.items); });
    const offD = b.onSearchDone((p) => { if (p.id === 'q1') doneInfo = p; });
    await b.searchStart('q1', SRC, '', 'doc');
    for (let i = 0; i < 100 && !doneInfo; i++) await sleep(100);
    ok('cloud search finds names', !!doneInfo && !doneInfo.error && found.some((i) => i.Path === 'Documents/doc-1.txt'), JSON.stringify(doneInfo) + ' ' + found.length);
    let localDone = null; const localFound = [];
    const offB2 = b.onSearchBatch((p) => { if (p.id === 'q2') localFound.push(...p.items); });
    const offD2 = b.onSearchDone((p) => { if (p.id === 'q2') localDone = p; });
    await b.searchStart('q2', 'Local Mac', SB + '/local', 'מקומי');
    for (let i = 0; i < 50 && !localDone; i++) await sleep(100);
    ok('local search finds Hebrew names', !!localDone && localFound.some((i) => i.Name === 'קובץ מקומי.txt'), localFound.map((i) => i.Name).join(','));
    offB(); offD(); offB2(); offD2();

    // ---- preview and thumbnails ----
    const pic = await b.getPreview(SRC, 'photo.jpg', 2500000);
    ok('cloud picture is streamed', pic.kind === 'image' && /reclone-stream/.test(pic.url || '') && /\/cloud\?/.test(pic.url || ''), JSON.stringify(pic));
    const r = await fetch(pic.url, { headers: { Range: 'bytes=0-99' } });
    ok('cloud stream answers a byte range', r.status === 206 && (await r.arrayBuffer()).byteLength === 100, String(r.status));
    const txt = await b.getPreview('Local Mac', SB + '/local/קובץ מקומי.txt');
    ok('local text preview', txt.kind === 'text' && typeof txt.text === 'string' && txt.truncated === false, JSON.stringify(txt));
    const cloudTxt = await b.getPreview(SRC, 'readme.md', 10);
    ok('cloud text preview (copied first)', cloudTxt.kind === 'text' && typeof cloudTxt.text === 'string', JSON.stringify(cloudTxt));
    ok('no preview for unknown kinds', (await b.getPreview(SRC, 'x.docx')).kind === 'none');
    const thumb = await b.getThumbnailUrl('Local Mac', SB + '/local/photo.jpg');
    ok('local picture thumbnail', /\/local\?p=/.test(thumb || ''), String(thumb));
    const thumbRes = await fetch(thumb);
    ok('thumbnail loads', thumbRes.ok, String(thumbRes.status));

    // ---- updates and log ----
    const upd = await b.checkForUpdates();
    ok('updater answers (up to date, or a clear Hebrew message)', upd.currentVersion === '1.0.7' && (upd.success || /מפתח|פורסמה/.test(upd.error || '')), JSON.stringify(upd));
    const logs = await b.getLogBacklog();
    ok('log backlog', logs.length > 5 && logs.every((l) => l.id && l.timestamp && l.level && typeof l.message === 'string'));
  } catch (e) {
    fail++;
    say('FAIL exception: ' + (e && e.message ? e.message : String(e)));
  }
  say(`DONE pass=${pass} fail=${fail}`);
})();
