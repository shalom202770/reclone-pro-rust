// Shared drives + start-up update check self-test: clicks through the real window of a development build.
// No Google account is used. RECLONE_DATA_DIR/bin/rclone is a small wrapper that answers `backend drives` with two
// made-up drives and passes everything else to the real rclone; RCLONE_CONFIG holds one made-up Drive account
// (`fake_drive`, invalid token). Give the build an older version (`--config '{"version":"1.0.3"}'`) so that the
// start-up check finds the published one. How to run: TAURI_MIGRATION.md, "Shared drives".
(async () => {
  const say = (m) => window.__TAURI_INTERNALS__.invoke('selftest_report', { msg: 'selftest ' + m });
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const until = async (f, ms = 15000) => { for (let i = 0; i < ms / 100; i++) { const v = await f(); if (v) return v; await sleep(100); } return null; };
  let pass = 0; let fail = 0;
  const ok = (name, cond, detail = '') => { if (cond) { pass++; say('PASS ' + name); } else { fail++; say('FAIL ' + name + (detail ? ': ' + detail : '')); } };
  const button = (re, root = document) => [...root.querySelectorAll('button')].find((b) => re.test(b.textContent));
  try {
    const b = await until(() => window.__recloneBackend);
    if (!b) { say('FAIL no backend on window'); return; }
    const text = await b.readConfigContent();
    if (!text.includes('[fake_drive]') || (text.match(/^\[/gm) || []).length !== 1) { say('FAIL refusing to run: not the made-up config'); return; }

    const show = await until(() => button(/הצג עדכון|Show update/), 40000);
    ok('start-up update notice appears', !!show);
    await sleep(3000);
    if (show) show.click();
    const dl = await until(() => button(/הורד עדכון|Download/));
    ok('it opens the updates page with a download button', !!dl);
    await sleep(3000);

    const dlg = document.querySelector('[role=dialog]');
    button(/חשבונות|Accounts/, dlg).click();
    const open = await until(() => button(/^\s*(תיקיות משותפות|Shared folders)\s*$/, dlg));
    ok('drive account has a shared drives button', !!open);
    open.click();
    const add = await until(() => dlg.querySelector('button[aria-label$=" Office"]'));
    ok('shared drives are listed', !!add && dlg.textContent.includes('עמותה לדוגמה') && dlg.textContent.includes('Office'));
    await sleep(3000);
    add.click();
    const shared = await until(async () => (await b.listRemotes()).find((r) => r.isSharedDrive));
    ok('added as its own account', shared && shared.name.startsWith('fake_drive_') && shared.type === 'drive', JSON.stringify(shared));
    ok('the original account is unchanged', (await b.listRemotes()).some((r) => r.name === 'fake_drive' && !r.isSharedDrive));
    const conf = await b.readConfigContent();
    ok('the id, sign-in and key were copied', /team_drive = 0AOffice/.test(conf) && (conf.match(/^token = /gm) || []).length === 2 && (conf.match(/^client_secret = /gm) || []).length === 2);
    const logs = JSON.stringify(await b.getLogBacklog());
    ok('no secret in the log', !logs.includes('made-up-secret') && !logs.includes('made-up-token'));
    const again = await b.addSharedDrive('fake_drive', '0AOffice', 'Office');
    ok('a second add gets a free name', again === shared.name + '_2', again);
    ok('a bad drive id is refused', await b.addSharedDrive('fake_drive', '--x=1 y', 'x').then(() => false, () => true));
    dlg.querySelector('button[aria-label="הוסף שותפו איתי"], button[aria-label="Add Shared with me"]').click();
    const mine = await until(async () => (await b.listRemotes()).find((r) => r.isSharedWithMe));
    ok('"Shared with me" is added as its own account', mine && mine.name.startsWith('fake_drive_') && !mine.isSharedDrive, JSON.stringify(mine));
    ok('its setting is in the config', /shared_with_me = true/.test(await b.readConfigContent()));
    const why = await b.createFolder(mine.name, '', 'x').then(() => 'allowed', (e) => String(e?.message ?? e));
    ok('a new folder on its top level is refused with a reason', /שותפו איתי|Shared with me/.test(why), why);
    const ren = await b.renameItem(mine.name, 'a', 'b').then(() => 'allowed', (e) => String(e?.message ?? e));
    ok('renaming on its top level is refused', /שותפו איתי|Shared with me/.test(ren), ren);
    await sleep(1500);
  } catch (e) { fail++; say('FAIL exception ' + (e?.stack || e)); }
  say(`DONE pass=${pass} fail=${fail}`);
})();
