// Dragging inside one account moves, to another account copies, and a file with the same name is never replaced.
// RCLONE_CONFIG holds only two alias accounts over throw-away folders: `mv_a` (Album/one.txt, Album/two.txt, Inner/,
// Inner/same.txt = OLD, same.txt = NEW, solo.txt) and `mv_b` (empty). Real rclone, nothing online.
(async () => {
  const say = (m) => window.__TAURI_INTERNALS__.invoke('selftest_report', { msg: 'selftest ' + m });
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const until = async (f, ms = 12000) => { for (let i = 0; i < ms / 100; i++) { const v = await f(); if (v) return v; await sleep(100); } return null; };
  let pass = 0; let fail = 0;
  const ok = (name, cond, detail = '') => { if (cond) { pass++; say('PASS ' + name); } else { fail++; say('FAIL ' + name + (detail ? ': ' + detail : '')); } };
  try {
    const b = await until(() => window.__recloneBackend);
    const text = b ? await b.readConfigContent() : '';
    if (!text.includes('[mv_a]') || !text.includes('[mv_b]') || (text.match(/^\[/gm) || []).length !== 2) { say('FAIL refusing to run: not the made-up config'); return; }
    await until(async () => (await b.getSettings()).rcloneDetected);
    const names = async (remote, path) => (await b.listItems(remote, path).catch(() => [])).map((i) => i.Name).sort().join();
    const history = () => JSON.parse(localStorage.getItem('reclone_transfer_history') || '[]');
    const open = async (name) => { (await until(() => [...document.querySelectorAll('button')].find((x) => x.textContent.trim() === name))).click(); await sleep(1500); };
    const drop = async (items, folder, keys = {}) => {
      const n = history().length;
      const dt = new DataTransfer();
      dt.setData('application/x-reclone-items', JSON.stringify({ remote: 'mv_a', items: items.map(([Path, IsDir]) => ({ Path, Name: Path.split('/').pop(), Size: 4, IsDir })) }));
      const at = folder ? document.querySelector(`[data-dir="1"][data-path="${folder}"]`) : [...document.querySelectorAll('button')].find((x) => /בחירת חשבון|account/i.test(x.getAttribute('aria-label') || x.title || '') && /mv_/.test(x.textContent));
      const fire = (type) => at.dispatchEvent(new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer: dt, ...keys }));
      fire('dragover'); await sleep(80); fire('drop');
      await until(() => history().length === n + items.length);
      return history()[0];
    };

    await open('mv_a');
    let t = await drop([['Album', true]], 'Inner');
    ok('a folder dragged into a folder of the same account moves', t?.operation === 'move' && t.status === 'completed', JSON.stringify(t));
    ok('it is gone from the old place and whole in the new one', !(await names('mv_a', '')).includes('Album') && (await names('mv_a', 'Inner/Album')) === 'one.txt,two.txt', await names('mv_a', ''));
    t = await drop([['solo.txt', false]], 'Inner', { altKey: true });
    ok('with Option it is copied', t?.operation === 'copyto' && (await names('mv_a', '')).includes('solo.txt') && (await names('mv_a', 'Inner')).includes('solo.txt'), JSON.stringify(t));
    t = await drop([['same.txt', false]], 'Inner');
    ok('a taken name is reported', t?.status === 'failed' && /same\.txt/.test(t.error), JSON.stringify(t));
    const old = await b.getFileContent?.('mv_a', 'Inner/same.txt').catch(() => null);
    say('info old file: ' + JSON.stringify(old)?.slice(0, 80));
    ok('and the file to move stays where it was', (await names('mv_a', '')).includes('same.txt'));
    await open('mv_b');
    t = await drop([['solo.txt', false]], null);
    ok('to another account it is copied', t?.operation === 'copyto' && t.status === 'completed' && (await names('mv_a', '')).includes('solo.txt') && (await names('mv_b', '')) === 'solo.txt', JSON.stringify(t));
  } catch (e) { fail++; say('FAIL exception ' + (e?.stack || e)); }
  say(`DONE pass=${pass} fail=${fail}`);
})();
