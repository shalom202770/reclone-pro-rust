// Real download test (development build only). Downloads Rclone (downloads.rclone.org) and ffmpeg
// (ffmpeg.martin-riedl.de on macOS / Linux, BtbN on Windows) into RECLONE_DATA_DIR/bin — use a fresh temp folder:
//   RCLONE_CONFIG=/tmp/reclone-qa-sandbox/rclone.conf RECLONE_DATA_DIR=<new temp dir> \
//   RECLONE_SELFTEST=$PWD/src-tauri/selftest/downloads.js npm run tauri:dev
(async () => {
  const say = (m) => window.__TAURI_INTERNALS__.invoke('selftest_report', { msg: 'selftest ' + m });
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  for (let i = 0; i < 100 && !window.__recloneBackend; i++) await sleep(100);
  const b = window.__recloneBackend;
  // works on macOS, Linux and Windows (sandbox in C:/tmp there); paths are compared with / and without case
  const WIN = navigator.userAgent.includes('Windows');
  const SB = WIN ? 'C:/tmp/reclone-qa-sandbox' : '/tmp/reclone-qa-sandbox';
  const norm = (p) => String(p || '').replace(/\\/g, '/');
  const same = (a, b) => norm(a).toLowerCase() === norm(b).toLowerCase();
  let pass = 0; let fail = 0;
  const ok = (name, cond, detail = '') => { if (cond) { pass++; say('PASS ' + name); } else { fail++; say('FAIL ' + name + (detail ? ': ' + detail : '')); } };
  try {
    const s = await b.getSettings();
    if (!same(s.rcloneConfigPath, SB + '/rclone.conf')) { say('FAIL refusing to run: config is ' + s.rcloneConfigPath); return; }

    const rStages = [];
    const offR = b.onRcloneInstallProgress((p) => rStages.push(p));
    const t0 = performance.now();
    const r = await b.installRcloneDownload();
    offR();
    say(`info rclone took ${Math.round((performance.now() - t0) / 1000)}s, ${rStages.length} progress messages`);
    ok('rclone download + checksum + unpack', r.success && /\/bin\/rclone(\.exe)?$/.test(norm(r.path)), JSON.stringify(r));
    ok('rclone stages in order', ['version', 'download', 'verify', 'unpack', 'done'].every((st) => rStages.some((p) => p.stage === st)) && rStages.some((p) => p.stage === 'download' && p.percent === 100), JSON.stringify(rStages.map((p) => p.stage + p.percent).filter((_, i) => i % 10 === 0)));
    const after = await b.getSettings();
    ok('app now uses its own rclone', after.rcloneDetected && after.rclonePath === r.path && same(after.rcloneConfigPath, SB + '/rclone.conf'), JSON.stringify(after));
    ok('own rclone works (lists the sandbox)', (await b.listItems('QA_ענן_ניסוי', '')).some((i) => i.Name === 'Documents'));

    const fStages = [];
    const offF = b.onFfmpegInstallProgress((p) => fStages.push(p));
    const t1 = performance.now();
    const f = await b.installFfmpeg();
    offF();
    say(`info ffmpeg took ${Math.round((performance.now() - t1) / 1000)}s, ${fStages.length} progress messages`);
    ok('ffmpeg download + checksum + unpack', f.success && /\/bin\/ffmpeg\/ffmpeg(\.exe)?$/.test(norm(f.path)), JSON.stringify(f));
    ok('ffmpeg stages in order', ['version', 'download', 'verify', 'unpack', 'done'].every((st) => fStages.some((p) => p.stage === st)));
    const st = await b.ffmpegStatus();
    ok('app now uses its own ffmpeg', st.found && st.own && same(st.path, f.path) && st.version.length > 0, JSON.stringify(st));
  } catch (e) {
    fail++;
    say('FAIL exception: ' + (e && e.message ? e.message : String(e)));
  }
  say(`DONE pass=${pass} fail=${fail}`);
})();
