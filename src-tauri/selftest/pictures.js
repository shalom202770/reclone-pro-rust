// Picture editor, picture to PDF and full screen in the real web view (development build only; demo account in the sandbox):
//   RCLONE_CONFIG=/tmp/reclone-qa-sandbox/demo/rclone.conf RECLONE_DATA_DIR=<temp dir> \
//   RECLONE_SELFTEST=$PWD/src-tauri/selftest/pictures.js npm run tauri:dev
(async () => {
  const say = (m) => window.__TAURI_INTERNALS__.invoke('selftest_report', { msg: 'selftest ' + m });
  const call = (cmd, args) => window.__TAURI_INTERNALS__.invoke(cmd, args);
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const ok = (name, cond, more = '') => say(`${cond ? 'PASS' : 'FAIL'} ${name}${cond ? '' : ': ' + more}`);
  const until = async (f, ms = 15000) => { for (let i = 0; i < ms / 100; i++) { const v = f(); if (v) return v; await sleep(100); } return null; };
  const NAME = 'תמונה לבדיקה.png';
  try {
    await sleep(4000);
    const s = await call('get_settings');
    if (!String(s.rcloneConfigPath).includes('/reclone-qa-sandbox/')) { say('FAIL refusing to run: config is ' + s.rcloneConfigPath); return; }
    const pane = () => document.querySelector('div[tabindex="0"]');
    const button = (text, root = document) => [...root.querySelectorAll('button')].filter((b) => (b.getAttribute('aria-label') || b.textContent).trim() === text).pop();
    const tile = (name) => [...pane().querySelectorAll('[data-path]')].find((e) => e.dataset.path === name);
    pane().dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));
    [...document.querySelectorAll('button')].find((b) => b.textContent.trim().startsWith('GoogleDrive')).click();
    await until(() => tile(NAME));
    const menu = async (name, item) => {
      const e = tile(name); const r = e.getBoundingClientRect();
      e.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.left + 20, clientY: r.top + 10, button: 2 }));
      (await until(() => button(item), 3000)).click();
    };
    const dlg = () => document.querySelector('[role="dialog"][aria-label="עריכת תמונה"]');
    const size = () => dlg()?.querySelector('[data-testid="edit-size"]')?.textContent;
    const drag = async (a, b) => {
      const st = dlg().querySelector('[data-testid="edit-stage"]'); const r = st.getBoundingClientRect();
      const ev = (t, p, to) => to.dispatchEvent(new PointerEvent(t, { bubbles: true, button: 0, clientX: r.left + r.width * p[0], clientY: r.top + r.height * p[1] }));
      ev('pointerdown', a, st); await sleep(60);
      for (let i = 1; i <= 8; i++) { ev('pointermove', [a[0] + ((b[0] - a[0]) * i) / 8, a[1] + ((b[1] - a[1]) * i) / 8], window); await sleep(16); }
      ev('pointerup', b, window); await sleep(200);
    };

    await menu(NAME, 'ערוך תמונה');
    await until(size);
    ok('editor opens a cloud picture', size() === '2880 × 1520', size());
    button('חיתוך', dlg()).click(); await sleep(200);
    await drag([0.999, 0.999], [0.5, 0.75]);
    say('shot crop'); await sleep(5000);
    button('חתוך', dlg()).click(); await sleep(400);
    const cropped = size(); ok('crop', /^14\d\d × 11\d\d$/.test(cropped), cropped);
    button('מסגרת', dlg()).click(); await sleep(100); await drag([0.55, 0.3], [0.9, 0.5]);
    button('חץ', dlg()).click(); await sleep(100); await drag([0.2, 0.8], [0.52, 0.45]);
    button('עט', dlg()).click(); await sleep(100); button('צבע 4', dlg()).click(); await drag([0.1, 0.2], [0.4, 0.25]);
    button('טקסט', dlg()).click(); await sleep(100); button('צבע 2', dlg()).click();
    const st = dlg().querySelector('[data-testid="edit-stage"]'); const r = st.getBoundingClientRect();
    st.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0, clientX: r.left + r.width * 0.5, clientY: r.top + r.height * 0.87 }));
    const field = await until(() => dlg().querySelector('input[aria-label="טקסט"]'), 2000);
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(field, 'שלום, זה טקסט 2026'); field.dispatchEvent(new Event('input', { bubbles: true })); await sleep(100);
    field.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); await sleep(400);
    say('shot marks'); await sleep(5000);
    button('שמור', dlg()).click(); await until(() => button('שמור כעותק'), 2000);
    say('shot save'); await sleep(4500);
    button('שמור כעותק').click();
    ok('copy saved in the cloud', !!(await until(() => !dlg() && tile('תמונה לבדיקה (ערוך).png'), 20000)));

    // replace: the same name must show the new picture at once
    const before = tile(NAME)?.querySelector('img')?.src;
    await menu(NAME, 'ערוך תמונה'); await until(size);
    button('סיבוב', dlg()).click(); await sleep(400); const turned = size();
    button('שמור', dlg()).click(); (await until(() => button('החלף את המקור'), 2000)).click();
    await sleep(500); button('החלף את המקור').click();
    await until(() => !dlg(), 20000); await sleep(2500);
    await menu(NAME, 'ערוך תמונה'); await until(size);
    ok('replaced picture opens as the new one', size() === turned && turned === '1520 × 2880', `${size()} / ${turned}`);
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })); await sleep(500);
    const after = tile(NAME)?.querySelector('img');
    ok('its thumbnail is new too', !after || (after.src !== before && after.naturalHeight > after.naturalWidth), `${after?.src === before} ${after?.naturalWidth}x${after?.naturalHeight}`);

    await menu(NAME, 'המר ל-PDF');
    ok('picture to PDF in the cloud', !!(await until(() => tile('תמונה לבדיקה.pdf'), 20000)));

    // full screen for real: the window grows to the screen and comes back
    const small = [innerWidth, innerHeight];
    tile('תמונה לבדיקה (ערוך).png').dispatchEvent(new MouseEvent('click', { bubbles: true })); await sleep(300);
    pane().dispatchEvent(new KeyboardEvent('keydown', { key: ' ', bubbles: true, cancelable: true }));
    const look = () => document.querySelector('[role="dialog"][aria-label="תצוגה מקדימה"]');
    (await until(() => look() && button('מסך מלא', look()), 15000)).click();
    await until(() => innerWidth > small[0] + 50, 6000); await sleep(1500);
    const box = look().getBoundingClientRect();
    ok('full screen: the window grew and the picture fills it', innerWidth > small[0] && Math.round(box.width) === innerWidth && Math.round(box.height) === innerHeight, `${small} -> ${innerWidth},${innerHeight}; ${box.width}x${box.height}`);
    say('shot full'); await sleep(4000);
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await until(() => innerWidth === small[0] && innerHeight === small[1], 6000);
    ok('Escape returns to the window, the preview stays', !!look() && innerWidth === small[0], `${innerWidth}`);
  } catch (e) { say('FAIL ' + (e && e.stack || e)); }
  say('done');
})();
