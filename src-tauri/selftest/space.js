// "Not enough space" self-test: drops files on the window of a development build. No Google account is used:
// RECLONE_DATA_DIR/bin/rclone is a wrapper that answers `about` with 5 GB free, fails `copyto`, and passes the rest to
// the real rclone. RCLONE_CONFIG holds made-up Drive accounts `fake_drive` and `fake_shared` (with `team_drive`).
// RECLONE_NO_RCD=1 so that every call goes through the wrapper. BIG is a sparse 23 GB file (`mkfile -n 23g`).
(async () => {
  const say = (m) => window.__TAURI_INTERNALS__.invoke('selftest_report', { msg: 'selftest ' + m });
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const until = async (f, ms = 12000) => { for (let i = 0; i < ms / 100; i++) { const v = await f(); if (v) return v; await sleep(100); } return null; };
  let pass = 0; let fail = 0;
  const ok = (name, cond, detail = '') => { if (cond) { pass++; say('PASS ' + name); } else { fail++; say('FAIL ' + name + (detail ? ': ' + detail : '')); } };
  const button = (re) => [...document.querySelectorAll('button')].find((b) => re.test(b.textContent.trim()));
  const GB = 1024 ** 3;
  try {
    const b = await until(() => window.__recloneBackend);
    const text = b ? await b.readConfigContent() : '';
    const big = (text.match(/^# big = (.+)$/m) || [])[1];
    if (!big || (text.match(/^\[/gm) || []).length !== 2) { say('FAIL refusing to run: not the made-up config'); return; }
    await until(async () => (await b.getSettings()).rcloneDetected);

    const item = (over) => [{ srcRemote: 'Local Mac', srcPath: big, ...over }];
    const r = await b.checkSpace('fake_drive', 'a/big.bin', item({}));
    ok('measures a file whose size is not known', r.needed === 23 * GB && r.free === 5 * GB, JSON.stringify(r));
    ok('a shared drive is not judged by this account', (await b.checkSpace('fake_shared', 'big.bin', item({}))).free === null);
    const l = await b.checkSpace('Local Mac', big + '-new/x', item({}));
    ok('local disk: room of the target disk', l.free > 0, JSON.stringify(l));

    (await until(() => button(/^fake_drive$/))).click();
    await sleep(2500);
    const drop = (size) => {
      const dt = new DataTransfer();
      dt.setData('application/x-reclone-items', JSON.stringify({ remote: 'Local Mac', items: [{ Path: big, Name: 'big.bin', Size: size, IsDir: false }] }));
      const pane = [...document.querySelectorAll('button')].find((x) => /בחירת חשבון|account/i.test(x.getAttribute('aria-label') || x.title || '') && /fake_drive/.test(x.textContent));
      pane.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: dt }));
    };
    const rows = () => JSON.parse(localStorage.getItem('reclone_transfer_history') || '[]').length;
    const before = rows();
    drop(23 * GB);
    const anyway = await until(() => button(/^(התחל בכל זאת|Start anyway)$/));
    ok('a 23 GB file asks before it starts', !!anyway);
    const said = document.body.textContent;
    ok('the message has the account and both sizes', /fake_drive/.test(said) && /23 GB/.test(said) && /5 GB/.test(said));
    await sleep(1500);
    button(/^(בטל|ביטול|Cancel)$/).click();
    await sleep(2000);
    ok('cancel starts nothing', rows() === before && !button(/^(התחל בכל זאת|Start anyway)$/));
    drop(23 * GB);
    (await until(() => button(/^(התחל בכל זאת|Start anyway)$/))).click();
    ok('"start anyway" starts it', !!(await until(() => rows() === before + 1)));
    drop(3 * 1024 * 1024);
    ok('a small file starts with no question', !!(await until(() => rows() === before + 2)) && !button(/^(התחל בכל זאת|Start anyway)$/));
    drop(2 * GB);
    ok('a big file that fits starts with no question', !!(await until(() => rows() === before + 3)) && !button(/^(התחל בכל זאת|Start anyway)$/));
  } catch (e) { fail++; say('FAIL exception ' + (e?.stack || e)); }
  say(`DONE pass=${pass} fail=${fail}`);
})();
