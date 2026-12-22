// Cloud video playback check (development build only). Uses the demo account in the sandbox:
//   RCLONE_CONFIG=/tmp/reclone-qa-sandbox/demo/rclone.conf RECLONE_DATA_DIR=<temp dir> \
//   RECLONE_SELFTEST=$PWD/src-tauri/selftest/video.js npm run tauri:dev
(async () => {
  const say = (m) => window.__TAURI_INTERNALS__.invoke('selftest_report', { msg: 'selftest ' + m });
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  for (let i = 0; i < 100 && !window.__recloneBackend; i++) await sleep(100);
  const b = window.__recloneBackend;
  try {
    const s = await b.getSettings();
    if (!String(s.rcloneConfigPath).includes('/reclone-qa-sandbox/')) { say('FAIL refusing to run: config is ' + s.rcloneConfigPath); return; }
    const pv = await b.getPreview('GoogleDrive', 'סרטון בדיקה.mp4', 0);
    say('info preview ' + JSON.stringify(pv));
    for (const range of ['bytes=0-1', 'bytes=0-']) {
      const t = performance.now();
      try {
        const r = await fetch(pv.url, { headers: { Range: range } });
        const buf = await r.arrayBuffer();
        say(`info fetch ${range}: ${r.status} type=${r.headers.get('content-type')} range=${r.headers.get('content-range')} len=${buf.byteLength} in ${Math.round(performance.now() - t)}ms`);
      } catch (e) { say(`FAIL fetch ${range}: ${e}`); }
    }
    const v = document.createElement('video');
    v.muted = true; v.preload = 'auto'; v.style.cssText = 'position:fixed;left:0;top:0;width:320px;height:180px;z-index:99999';
    document.body.appendChild(v);
    const t0 = performance.now();
    for (const ev of ['loadstart', 'loadedmetadata', 'loadeddata', 'canplay', 'playing', 'stalled', 'waiting', 'error', 'abort', 'suspend']) {
      v.addEventListener(ev, () => say(`info video ${ev} at ${Math.round(performance.now() - t0)}ms` + (ev === 'error' ? ` code=${v.error && v.error.code} msg=${v.error && v.error.message}` : '')));
    }
    v.src = pv.url;
    v.play().catch((e) => say('info play() rejected: ' + e));
    await sleep(15000);
    say(`info after 15s: readyState=${v.readyState} networkState=${v.networkState} currentTime=${v.currentTime.toFixed(2)} duration=${v.duration}`);
    say(v.readyState >= 3 && v.currentTime > 0.5 ? 'PASS cloud video plays' : 'FAIL cloud video does not play');
  } catch (e) { say('FAIL ' + (e && e.stack || e)); }
  say('done');
})();
