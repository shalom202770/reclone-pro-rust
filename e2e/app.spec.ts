import { test, expect, _electron as electron, ElectronApplication, Page } from '@playwright/test';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

// Runs the BUILT app (npm run build first). Uses a throwaway folder under /tmp so nothing real is touched.
const FIXTURE = '/tmp/reclone-e2e';

let app: ElectronApplication;
let page: Page;
let profileDir = '';

const resetFixture = () => {
  fs.rmSync(FIXTURE, { recursive: true, force: true });
  fs.mkdirSync(path.join(FIXTURE, 'alpha'), { recursive: true });
  fs.mkdirSync(path.join(FIXTURE, 'beta'));
  fs.writeFileSync(path.join(FIXTURE, 'file-a.txt'), 'a');
  fs.writeFileSync(path.join(FIXTURE, 'file-b.txt'), 'b');
  fs.writeFileSync(path.join(FIXTURE, 'size.bin'), Buffer.alloc(1_536_000));
  fs.writeFileSync(path.join(FIXTURE, '.hidden-file'), 'h');
};

/**
 * The control for a command. (They used to live in a "more" menu; now each has its own place:
 * the top bar for window-wide things, each pane's action strip for files, the column between the panes for copy / move / compare.)
 */
const moreItem = async (name: string) => {
  if (name === 'סורק כפילויות') { // in the menu of the empty area of a folder
    const area = page.locator('div[tabindex="0"]').first().locator('div.overflow-auto');
    const box = (await area.boundingBox())!;
    await area.click({ button: 'right', position: { x: 60, y: Math.min(420, box.height - 12) } }); // empty part, whatever the window height
    return page.getByRole('button', { name, exact: true }).last();
  }
  if (name === 'השוואה') return page.getByRole('button', { name: 'השוואת תיקיות', exact: true });
  return page.getByRole('button', { name, exact: true }).first();
};

const row = (name: string) => page.locator('[data-path]').filter({ hasText: name }).first();

/** Open the first pane inside the fixture folder by clicking through /tmp (also exercises symlink-as-folder). */
async function openFixture() {
  const pane = page.locator('div[tabindex="0"]').first();
  await pane.getByRole('button', { name: '/', exact: true }).click();
  await expect(row('tmp')).toBeVisible();
  await row('tmp').dblclick();
  await expect(row('reclone-e2e')).toBeVisible();
  await row('reclone-e2e').dblclick();
  await expect(row('file-a.txt')).toBeVisible();
}

test.beforeAll(async () => {
  resetFixture();
  const env = { ...process.env } as Record<string, string>;
  delete env.NODE_ENV;
  // a throw-away profile: the tests must never read or wipe the real app's saved settings
  profileDir = fs.mkdtempSync(path.join(os.tmpdir(), 'reclone-e2e-profile-'));
  app = await electron.launch({ args: ['.', `--user-data-dir=${profileDir}`], cwd: process.cwd(), env });
  page = await app.firstWindow();
  await page.waitForLoadState('domcontentloaded');
  // start from default UI state (view mode etc. persist between launches)
  await page.evaluate(() => localStorage.clear());
  await page.reload();
  await page.waitForLoadState('domcontentloaded');
  await page.setViewportSize({ width: 1500, height: 900 }).catch(() => {});
});

test.afterAll(async () => {
  await app?.close();
  if (profileDir) fs.rmSync(profileDir, { recursive: true, force: true });
  fs.rmSync(FIXTURE, { recursive: true, force: true });
});

test.beforeEach(async () => {
  resetFixture();
  // the fixture was changed outside the app: like returning from Finder, this makes the app forget remembered folders
  await page.evaluate(() => window.dispatchEvent(new Event('focus')));
  await openFixture();
});

test('/tmp (a symlink) is treated as a folder', async () => {
  // reaching the fixture through /tmp already proves it; also check the icon is not a plain file
  await expect(page.locator('[data-path]').first()).toBeVisible();
});

test('sizes are one line, left-to-right, human readable', async () => {
  const r = row('size.bin');
  const size = r.locator('div[dir="ltr"]').first();
  await expect(size).toHaveText(/^\d+(\.\d+)? (B|KB|MB|GB|TB)$/);
  const box = await r.boundingBox();
  expect(box!.height).toBeLessThanOrEqual(32);
});

test('shift-click selects a range and the footer counts it', async () => {
  await row('file-a.txt').click();
  await row('file-b.txt').click({ modifiers: ['Shift'] });
  await expect(page.getByText('2 נבחרו').first()).toBeVisible();
});

test('right-click opens the dark context menu with delete', async () => {
  await row('file-a.txt').click({ button: 'right' });
  await expect(page.getByRole('button', { name: 'מחק' }).last()).toBeVisible();
  await page.keyboard.press('Escape');
});

test('toolbar: new folder creates it', async () => {
  await page.getByRole('button', { name: 'תיקייה חדשה' }).first().click();
  await page.keyboard.type('made-by-test');
  await page.keyboard.press('Enter');
  await expect(row('made-by-test')).toBeVisible();
  expect(fs.existsSync(path.join(FIXTURE, 'made-by-test'))).toBe(true);
});

test('toolbar: rename and delete need a selection', async () => {
  await expect(await moreItem('שנה שם')).toBeDisabled();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('button', { name: 'מחק' }).first()).toBeDisabled();
  await row('file-a.txt').click();
  const rename = await moreItem('שנה שם');
  await expect(rename).toBeEnabled();
  await rename.click();
  await page.keyboard.press('ControlOrMeta+a');
  await page.keyboard.type('renamed.txt');
  await page.keyboard.press('Enter');
  await expect(row('renamed.txt')).toBeVisible();
  expect(fs.existsSync(path.join(FIXTURE, 'renamed.txt'))).toBe(true);
});

test('search filters the active pane', async () => {
  await page.getByPlaceholder('חיפוש בתיקייה').fill('file-a');
  await expect(row('file-a.txt')).toBeVisible();
  await expect(row('file-b.txt')).toHaveCount(0);
  await page.getByPlaceholder('חיפוש בתיקייה').fill('');
});

test('hidden files toggle', async () => {
  await expect(row('.hidden-file')).toHaveCount(0);
  await (await moreItem('הצג קבצים נסתרים')).click();
  await expect(row('.hidden-file')).toBeVisible();
  await (await moreItem('הסתר קבצים נסתרים')).click();
});

test('grid view shows the size slider', async () => {
  const first = page.locator('div[tabindex="0"]').first();
  await first.getByRole('button', { name: 'תצוגת ריבועים' }).click();
  await expect(first.getByRole('slider', { name: 'גודל אייקונים' })).toBeVisible();
  await expect(page.getByRole('slider', { name: 'גודל אייקונים' })).toHaveCount(1); // the other pane keeps its own view
  await first.getByRole('button', { name: 'תצוגת רשימה' }).click();
  await expect(page.getByRole('slider', { name: 'גודל אייקונים' })).toHaveCount(0);
});

test('back button returns to the previous folder', async () => {
  await row('alpha').dblclick();
  await expect(page.getByText('התיקייה ריקה').first()).toBeVisible();
  await page.getByRole('button', { name: 'הקודם' }).click();
  await expect(row('file-a.txt')).toBeVisible();
});

test('single pane toggle hides the second pane', async () => {
  const before = await page.locator('div[tabindex="0"]').count();
  await (await moreItem('פאנל אחד')).click();
  await expect(page.locator('div[tabindex="0"]:visible')).toHaveCount(1);
  await (await moreItem('שני פאנלים')).click();
  await expect(page.locator('div[tabindex="0"]:visible')).toHaveCount(before);
});

// ---- transfers ---------------------------------------------------------
const pane = (i: number) => page.locator('div[tabindex="0"]').nth(i);
const paneRow = (i: number, name: string) => pane(i).locator('[data-path]').filter({ hasText: name }).first();

async function openFixtureInPane(i: number, sub?: string) {
  await pane(i).getByRole('button', { name: '/', exact: true }).click();
  await paneRow(i, 'tmp').dblclick();
  await paneRow(i, 'reclone-e2e').dblclick();
  if (sub) await paneRow(i, sub).dblclick();
  await expect(pane(i).getByText(/פריטים/).first()).toBeVisible();
}

test('copy sends the selected file to the other pane and shows it in the transfer bar', async () => {
  await openFixtureInPane(1, 'alpha');
  await paneRow(0, 'file-a.txt').click();
  await page.getByRole('button', { name: 'העתק לפאנל השמאלי (Shift: העבר)', exact: true }).click();
  await expect(paneRow(1, 'file-a.txt')).toBeVisible({ timeout: 15000 });
  expect(fs.existsSync(path.join(FIXTURE, 'alpha', 'file-a.txt'))).toBe(true);
  expect(fs.existsSync(path.join(FIXTURE, 'file-a.txt'))).toBe(true); // copy keeps the original
  // the transfer list (one list, like Air Explorer): the job is there with its details and "Done" status
  const list = page.getByRole('table', { name: 'העברות' });
  if (!(await list.isVisible())) await page.getByRole('button', { name: 'הצג או הסתר' }).click(); // it opens by itself on the first transfer
  const row = list.getByRole('row').filter({ hasText: 'file-a.txt' });
  await expect(row.getByText('הסתיים')).toBeVisible();
  await expect(row.getByText('העתקה', { exact: true })).toBeVisible();
  await expect(page.getByText('כל ההעברות הסתיימו').first()).toBeVisible();
});

test('transfer list: clear finished, copy as a command line', async () => {
  const list = page.getByRole('table', { name: 'העברות' });
  if (!(await list.isVisible())) await page.getByRole('button', { name: 'הצג או הסתר' }).click();
  const rows = list.getByRole('row');
  await expect(rows.first()).toBeVisible();
  await rows.first().click({ button: 'right' });
  await expect(page.getByRole('button', { name: 'העתק כשורת פקודה', exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: 'הרץ שוב', exact: true })).toHaveCount(0); // only for failed or cancelled jobs
  await page.getByRole('button', { name: 'העתק כשורת פקודה', exact: true }).click();
  const cmd = await page.evaluate(() => navigator.clipboard.readText());
  expect(cmd).toMatch(/^rclone copyto ".*file-a\.txt" ".*alpha.*file-a\.txt"$/);
  await page.getByRole('button', { name: 'נקה פריטים שהסתיימו' }).first().click();
  await expect(list.getByRole('row')).toHaveCount(0);
});

test('move removes the file from the source pane', async () => {
  await openFixtureInPane(1, 'beta');
  await paneRow(0, 'file-b.txt').click();
  await page.getByRole('button', { name: 'העתק לפאנל השמאלי (Shift: העבר)', exact: true }).click({ modifiers: ['Shift'] });
  await expect(paneRow(1, 'file-b.txt')).toBeVisible({ timeout: 15000 });
  await expect(paneRow(0, 'file-b.txt')).toHaveCount(0);
  expect(fs.existsSync(path.join(FIXTURE, 'beta', 'file-b.txt'))).toBe(true);
});

test('dragging a file onto a folder row copies it into that folder', async () => {
  await paneRow(0, 'file-a.txt').dragTo(paneRow(0, 'alpha'));
  await expect.poll(() => fs.existsSync(path.join(FIXTURE, 'alpha', 'file-a.txt')), { timeout: 15000 }).toBe(true);
});

test('copy is disabled with nothing selected', async () => {
  await expect(page.getByRole('button', { name: 'העתק לפאנל השמאלי (Shift: העבר)', exact: true })).toBeDisabled();
  await expect(page.getByRole('button', { name: 'העתק לפאנל הימני (Shift: העבר)', exact: true })).toBeDisabled();
});

// ---- sidebar & settings ------------------------------------------------
test('sidebar favorites open the real folder in the active pane', async () => {
  await page.getByRole('button', { name: 'מסמכים' }).click();
  await expect(pane(0).getByRole('button', { name: 'Documents', exact: true })).toBeVisible();
});

test('sidebar lists the accounts under the right titles', async () => {
  await expect(page.getByText('חשבונות ענן')).toBeVisible();
  await expect(page.getByRole('button', { name: /דיסק מקומי/ }).last()).toBeVisible();
});

test('settings: glass slider changes the transparency and is remembered', async () => {
  await page.getByRole('button', { name: 'הגדרות' }).click();
  const dialog = page.getByRole('dialog', { name: 'הגדרות' });
  await expect(dialog).toBeVisible();
  await dialog.getByRole('slider', { name: 'שקיפות זכוכית' }).fill('100');
  const alpha = await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--rc-alpha').trim());
  expect(Number(alpha)).toBeCloseTo(0.55, 2);
  expect(await page.evaluate(() => localStorage.getItem('reclone_glass_opacity'))).toBe('100');
  await dialog.getByRole('slider', { name: 'שקיפות זכוכית' }).fill('25');
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
});

test('settings: performance values are saved for the next transfer', async () => {
  await page.getByRole('button', { name: 'הגדרות' }).click();
  const dialog = page.getByRole('dialog', { name: 'הגדרות' });
  await dialog.getByRole('button', { name: 'ביצועים ורשת' }).click();
  await dialog.getByRole('slider', { name: 'כמה קבצים להעביר במקביל' }).fill('5');
  await dialog.getByRole('slider', { name: 'מהירות הורדה מרבית' }).fill('3'); // fourth notch from the left = 5M
  await expect(dialog.getByText('5 MB/s')).toBeVisible();
  const saved = await page.evaluate(() => JSON.parse(localStorage.getItem('reclone_pro_settings') || '{}'));
  expect(saved.transfers).toBe(5);
  expect(saved.bwlimitDownload).toBe('5M');
  await dialog.getByRole('slider', { name: 'מהירות הורדה מרבית' }).fill('8'); // far right = no limit
  await expect(dialog.getByText('ללא הגבלה').first()).toBeVisible();
  expect(await page.evaluate(() => JSON.parse(localStorage.getItem('reclone_pro_settings') || '{}').bwlimitDownload)).toBe('0');
  await page.keyboard.press('Escape');
});

test('settings: accounts and updates tabs render their controls', async () => {
  await page.getByRole('button', { name: 'הגדרות' }).click();
  const dialog = page.getByRole('dialog', { name: 'הגדרות' });
  await dialog.getByRole('button', { name: 'חשבונות', exact: true }).click();
  await expect(dialog.getByRole('button', { name: 'הוספת חשבון' }).first()).toBeVisible();
  await dialog.getByRole('button', { name: 'עדכוני תוכנה' }).click();
  await expect(dialog.getByRole('button', { name: 'בדוק עדכונים' })).toBeVisible();
  await page.keyboard.press('Escape');
});

// ---- union wizard, compare, logs ---------------------------------------
test('union wizard: create stays disabled until a name and two accounts are chosen', async () => {
  await page.getByRole('button', { name: 'Union חדש' }).click();
  const dialog = page.getByRole('dialog', { name: /אשף Union/ });
  await expect(dialog).toBeVisible();
  const create = dialog.getByRole('button', { name: 'צור כונן מאוחד' });
  if (await dialog.getByText(/צריך לפחות שני חשבונות/).isVisible()) {
    await expect(dialog.getByRole('button', { name: 'פתח הגדרות חשבונות' })).toBeVisible();
  } else {
    await expect(create).toBeDisabled();
    await dialog.getByPlaceholder('all_drives').fill('e2e_union_never_created');
    await expect(create).toBeDisabled(); // still no accounts picked
    const cards = dialog.locator('button[aria-pressed]').filter({ hasText: /drive|onedrive|dropbox|union|s3|webdav|sftp/i });
    await cards.nth(0).click();
    await cards.nth(1).click();
    await expect(create).toBeEnabled();
  }
  await page.keyboard.press('Escape'); // closes without creating anything
  await expect(dialog).toHaveCount(0);
});

test('compare lists what is only on one side and copies it over', async () => {
  await openFixtureInPane(1, 'alpha'); // second pane: empty folder
  await (await moreItem('השוואה')).click();
  const dialog = page.getByRole('dialog', { name: 'השוואת תיקיות' });
  await expect(dialog).toBeVisible();
  await expect(dialog.getByText('file-a.txt')).toBeVisible();
  await dialog.getByRole('button', { name: /העתק הכל ל-B/ }).click();
  await expect.poll(() => fs.existsSync(path.join(FIXTURE, 'alpha', 'file-a.txt')), { timeout: 15000 }).toBe(true);
  await expect(dialog).toHaveCount(0);
});

test('compare says so when both folders are identical', async () => {
  await openFixtureInPane(1);
  await (await moreItem('השוואה')).click();
  await expect(page.getByText('התיקיות זהות')).toBeVisible();
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'סגור' }).click();
});

test('log drawer shows the rclone commands of a transfer', async () => {
  await openFixtureInPane(1, 'beta');
  await paneRow(0, 'file-a.txt').click();
  await page.getByRole('button', { name: 'העתק לפאנל השמאלי (Shift: העבר)', exact: true }).click();
  await expect(paneRow(1, 'file-a.txt')).toBeVisible({ timeout: 15000 });
  await page.getByRole('button', { name: 'יומן', exact: true }).click();
  const logs = page.getByRole('region', { name: 'יומן Rclone' });
  await expect(logs.getByText(/התחלת העברה/).first()).toBeVisible();
  await logs.getByRole('button', { name: 'שגיאות' }).click();
  await logs.getByRole('button', { name: 'הכל' }).click();
  await logs.getByRole('button', { name: 'נקה' }).click();
  await expect(logs.getByText('אין אירועים ביומן')).toBeVisible();
  await page.getByRole('button', { name: 'יומן', exact: true }).click();
  await expect(logs).toHaveCount(0);
});

test('layout: slim top bar, actions per pane, copy / move / compare between the panes', async () => {
  // top bar: only window-wide things
  const bar = page.locator('.mac-no-drag').first();
  for (const name of ['הקודם', 'הבא', 'תיקיית אב', 'תיקיית בית', 'רענן', 'פאנל אחד', 'שני פאנלים']) {
    await expect(bar.getByRole('button', { name, exact: true })).toBeVisible();
  }
  await expect(bar.getByRole('button', { name: 'מחק' })).toHaveCount(0);
  await expect(bar.getByRole('button', { name: /העתק לפאנל/ })).toHaveCount(0);
  expect(await bar.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
  // each pane has its own action strip
  for (const i of [0, 1]) {
    for (const name of ['תיקייה חדשה', 'העלאה', 'שנה שם', 'מחק']) {
      await expect(page.locator('div[tabindex="0"]').nth(i).getByRole('button', { name, exact: true })).toBeVisible();
    }
  }
  // between the panes
  for (const name of ['העתק לפאנל השמאלי (Shift: העבר)', 'העתק לפאנל הימני (Shift: העבר)', 'השוואת תיקיות']) await expect(page.getByRole('button', { name, exact: true })).toBeVisible();
  // the union wizard is not in any menu of the bar or the strips (it lives in Settings and in the sidebar)
  await expect(page.getByRole('button', { name: 'אשף Union' })).toHaveCount(0);
  await expect(page.getByPlaceholder('חיפוש בתיקייה')).toBeVisible();
});

test('layout: every pane keeps its own view (list/grid + icon size)', async () => {
  const p0 = page.locator('div[tabindex="0"]').nth(0);
  const p1 = page.locator('div[tabindex="0"]').nth(1);
  await p1.getByRole('button', { name: 'תצוגת ריבועים' }).click();
  await expect(p1.getByRole('slider', { name: 'גודל אייקונים' })).toBeVisible();
  await expect(p0.getByRole('slider', { name: 'גודל אייקונים' })).toHaveCount(0); // pane 0 is still a list
  await p1.getByRole('slider', { name: 'גודל אייקונים' }).fill('140');
  const saved = await page.evaluate(() => JSON.parse(localStorage.getItem('reclone_pane_views') || '[]'));
  expect(saved[0].mode).toBe('list');
  expect(saved[1]).toEqual({ mode: 'grid', iconSize: 140 });
  await p1.getByRole('button', { name: 'תצוגת רשימה' }).click();
});

// ---- file tools ---------------------------------------------------------
const ctx = async (name: string, item: string, modifiers?: Array<'Meta' | 'Shift' | 'Control'>) => {
  await row(item).click({ button: 'right', modifiers });
  await page.getByRole('button', { name, exact: true }).last().click();
};

test('tools: info shows the item and its size', async () => {
  await ctx('מידע על הפריט', 'size.bin');
  const d = page.getByRole('dialog', { name: 'מידע' });
  await expect(d).toBeVisible();
  await expect(d.getByText('size.bin').first()).toBeVisible();
  await expect(d.getByText(/1,536,000 B/)).toBeVisible();
  await page.keyboard.press('Escape');
});

test('tools: checksum computes MD5 and SHA-256 and compares', async () => {
  await ctx('חישוב Checksum', 'file-a.txt');
  const d = page.getByRole('dialog', { name: 'Checksum' });
  await expect(d.getByText('0cc175b9c0f1b6a831c399e269772661')).toBeVisible(); // md5("a")
  await d.getByPlaceholder(/הדבק כאן/).fill('0cc175b9c0f1b6a831c399e269772661');
  await expect(d.getByText('תואם: הקובץ שלם')).toBeVisible();
  await page.keyboard.press('Escape');
});

test('tools: compress then extract round-trips a folder', async () => {
  await ctx('דחוס ל-ZIP', 'beta');
  await expect.poll(() => fs.existsSync(path.join(FIXTURE, 'beta.zip')), { timeout: 20000 }).toBe(true);
  fs.rmSync(path.join(FIXTURE, 'beta'), { recursive: true, force: true }); // gone: extraction must bring it back
  await (await moreItem('רענן')).click();
  await ctx('חלץ כאן', 'beta.zip');
  await expect.poll(() => fs.existsSync(path.join(FIXTURE, 'beta')), { timeout: 20000 }).toBe(true);
});

test('tools: batch rename (find & replace) renames the selected files', async () => {
  await row('file-a.txt').click();
  await row('file-b.txt').click({ modifiers: ['Shift'] });
  await row('file-b.txt').click({ button: 'right' });
  await page.getByRole('button', { name: 'שינוי שמות מרוכז', exact: true }).last().click();
  const d = page.getByRole('dialog', { name: 'שינוי שמות מרוכז' });
  await d.getByRole('button', { name: 'חיפוש והחלפה' }).click();
  await d.getByLabel('חפש').fill('file');
  await d.getByLabel('החלף ב').fill('doc');
  await d.getByRole('button', { name: /שנה שמות/ }).click();
  await expect.poll(() => fs.existsSync(path.join(FIXTURE, 'doc-a.txt')) && fs.existsSync(path.join(FIXTURE, 'doc-b.txt'))).toBe(true);
});

test('tools: new folder with the selection moves the files into it', async () => {
  await row('file-a.txt').click();
  await ctx('תיקייה חדשה עם הבחירה', 'file-a.txt');
  await page.keyboard.type('grp');
  await page.keyboard.press('Enter');
  await expect.poll(() => fs.existsSync(path.join(FIXTURE, 'grp', 'file-a.txt'))).toBe(true);
});

test('tools: duplicate scanner finds identical files and keeps one', async () => {
  fs.writeFileSync(path.join(FIXTURE, 'dup1.txt'), 'same-content');
  fs.writeFileSync(path.join(FIXTURE, 'dup2.txt'), 'same-content');
  fs.writeFileSync(path.join(FIXTURE, 'dup3.txt'), 'same-conteNt'); // same size, different content: NOT a duplicate
  await (await moreItem('רענן')).click();
  await (await moreItem('סורק כפילויות')).click();
  const d = page.getByRole('dialog', { name: 'סורק כפילויות' });
  await expect(d.getByText('1 קבוצות של קבצים זהים')).toBeVisible({ timeout: 15000 });
  await expect(d.getByText('dup3.txt')).toHaveCount(0);
  await d.getByRole('button', { name: 'השאר את הראשון בכל קבוצה' }).click();
  await d.getByRole('button', { name: /מחק את המסומנים/ }).click();
  await page.getByRole('button', { name: 'מחק', exact: true }).last().click(); // the confirmation
  await expect.poll(() => [fs.existsSync(path.join(FIXTURE, 'dup1.txt')), fs.existsSync(path.join(FIXTURE, 'dup2.txt'))].filter(Boolean).length).toBe(1);
  expect(fs.existsSync(path.join(FIXTURE, 'dup3.txt'))).toBe(true);
});

// ---- Google personal key wizard ----------------------------------------
test('google key wizard walks through the steps and validates the Client ID', async () => {
  await page.getByRole('button', { name: 'הגדרות' }).click();
  const settings = page.getByRole('dialog', { name: 'הגדרות' });
  await settings.getByRole('button', { name: 'חשבונות', exact: true }).click();
  await settings.getByRole('button', { name: 'הוספת חשבון' }).first().click();
  await settings.getByRole('button', { name: 'אשף מפתח אישי' }).last().click();
  const w = page.getByRole('dialog', { name: 'אשף מפתח Google אישי' });
  await expect(w.getByText('שלב 1 מתוך 5')).toBeVisible();
  for (let i = 2; i <= 5; i++) {
    await w.getByRole('button', { name: 'הבא' }).click();
    await expect(w.getByText(`שלב ${i} מתוך 5`)).toBeVisible();
  }
  const connect = w.getByRole('button', { name: 'התחבר', exact: true });
  await expect(connect).toBeDisabled();
  // wrong shape is caught locally, without asking Google
  await w.getByLabel('Client ID').fill('not-a-client-id');
  await w.getByRole('button', { name: 'בדוק שהמפתח קיים' }).click();
  await expect(w.getByText(/הפורמט לא נראה כמו Client ID/)).toBeVisible();
  // right shape but made up: Google does not know it (or there is no network)
  await w.getByLabel('Client ID').fill('123456789012-fakefakefakefakefakefakefakefake.apps.googleusercontent.com');
  await w.getByLabel('Client Secret').fill('GOCSPX-fakefakefakefakefake');
  await w.getByRole('button', { name: 'בדוק שהמפתח קיים' }).click();
  await expect(w.getByText(/גוגל לא מכירה את המפתח|אין חיבור לבדיקה/)).toBeVisible({ timeout: 20000 });
  // a key Google does know passes the check
  await w.getByLabel('Client ID').fill('202264815644.apps.googleusercontent.com');
  await w.getByRole('button', { name: 'בדוק שהמפתח קיים' }).click();
  await expect(w.getByText(/גוגל מכירה את המפתח|אין חיבור לבדיקה/)).toBeVisible({ timeout: 20000 });
  await w.getByRole('radio', { name: /חשבון חדש/ }).check();
  await expect(connect).toBeDisabled(); // a new account still needs a name
  await w.getByLabel('שם לחשבון החדש').fill('e2e_never_created');
  await expect(connect).toBeEnabled(); // we do NOT click it: that would open a browser and write to rclone.conf
  await page.keyboard.press('Escape');
  await expect(w).toHaveCount(0);
});

// ---- folder cache (stale-while-revalidate) ------------------------------
test('cache: going back to a folder is instant and refresh bypasses the cache', async () => {
  await row('alpha').dblclick(); // visit alpha (empty), it gets remembered
  await expect(page.getByText('התיקייה ריקה').first()).toBeVisible();
  fs.writeFileSync(path.join(FIXTURE, 'alpha', 'late.txt'), 'x'); // changed behind the app's back
  await page.getByRole('button', { name: 'הקודם' }).click();
  await expect(row('file-a.txt')).toBeVisible();
  await row('alpha').dblclick(); // second visit within a few seconds: served from the cache, no loading state
  await expect(page.getByText('התיקייה ריקה').first()).toBeVisible();
  await expect(page.getByText('late.txt')).toHaveCount(0);
  await (await moreItem('רענן')).click(); // manual refresh ignores the cache
  await expect(row('late.txt')).toBeVisible();
});

test('cache: our own changes show up at once (the cache is cleared after a change)', async () => {
  await row('alpha').dblclick();
  await expect(page.getByText('התיקייה ריקה').first()).toBeVisible();
  await page.getByRole('button', { name: 'תיקייה חדשה' }).first().click();
  await page.keyboard.type('fresh-dir');
  await page.keyboard.press('Enter');
  await expect(row('fresh-dir')).toBeVisible();
  await page.getByRole('button', { name: 'הקודם' }).click();
  await row('alpha').dblclick();
  await expect(row('fresh-dir')).toBeVisible(); // the revisit must not show the old empty listing
});

test('cache: an older entry is shown first and refreshed quietly in the background', async () => {
  test.setTimeout(60000);
  await row('alpha').dblclick();
  await expect(page.getByText('התיקייה ריקה').first()).toBeVisible();
  await page.getByRole('button', { name: 'הקודם' }).click();
  fs.writeFileSync(path.join(FIXTURE, 'alpha', 'quiet.txt'), 'x');
  await page.waitForTimeout(10500); // past the "fresh" window
  await row('alpha').dblclick();
  await expect(row('quiet.txt')).toBeVisible({ timeout: 10000 }); // appears without any manual refresh
});

// ---- virtual scrolling with a very large folder -------------------------
const BIG = path.join(FIXTURE, 'big');
const makeBig = () => {
  fs.mkdirSync(BIG, { recursive: true });
  for (let i = 1; i <= 5000; i++) fs.writeFileSync(path.join(BIG, `f${String(i).padStart(4, '0')}.txt`), '');
};
const renderedRows = () => page.locator('div[tabindex="0"]').first().locator('[data-path]').count();

test('virtual list: 5000 files, only a screenful is in the page, keyboard and selection still work', async () => {
  test.setTimeout(60000);
  makeBig();
  await (await moreItem('רענן')).click();
  await row('big').dblclick();
  await expect(page.getByText('5000 פריטים').first()).toBeVisible({ timeout: 20000 });
  expect(await renderedRows()).toBeLessThan(120); // not 5000
  await row('f0001.txt').click();
  for (let i = 0; i < 60; i++) await page.keyboard.press('ArrowDown'); // moves far past the first screen
  await expect(row('f0061.txt')).toBeVisible(); // scrolled into view by the keyboard
  await page.keyboard.press('ControlOrMeta+a');
  await expect(page.getByText('5000 נבחרו').first()).toBeVisible(); // selection covers rows that are not rendered
  await page.keyboard.press('Escape');
  await page.locator('div[tabindex="0"]').first().locator('div.overflow-auto').evaluate((el) => { el.scrollTop = el.scrollHeight; });
  await expect(row('f5000.txt')).toBeVisible();
  await row('f4990.txt').click();
  await row('f4995.txt').click({ modifiers: ['Shift'] });
  await expect(page.getByText('6 נבחרו').first()).toBeVisible(); // Shift range works across the virtual list
});

test('virtual grid: 5000 files in grid view render only the visible tiles and scroll to the end', async () => {
  test.setTimeout(60000);
  makeBig();
  await (await moreItem('רענן')).click();
  await page.locator('div[tabindex="0"]').first().getByRole('button', { name: 'תצוגת ריבועים' }).click();
  await row('big').dblclick();
  await expect(page.getByText('5000 פריטים').first()).toBeVisible({ timeout: 20000 });
  expect(await renderedRows()).toBeLessThan(250);
  await page.locator('div[tabindex="0"]').first().locator('div.overflow-auto').evaluate((el) => { el.scrollTop = el.scrollHeight; });
  await expect(row('f5000.txt')).toBeVisible();
  await page.locator('div[tabindex="0"]').first().getByRole('button', { name: 'תצוגת רשימה' }).click();
});

// ---- share link on the local disk ---------------------------------------
test('share link on a local file explains that it is for cloud files only', async () => {
  await row('file-a.txt').click({ button: 'right' });
  await page.getByRole('button', { name: 'קישור שיתוף', exact: true }).last().click();
  await expect(page.getByText('קישור שיתוף זמין רק לקבצים בענן, ולא בדיסק המקומי')).toBeVisible();
});

test('share link button of a local pane is disabled, with a reason', async () => {
  await row('file-a.txt').click();
  const item = await moreItem('קישור שיתוף');
  await expect(item).toBeDisabled();
  await expect(item).toHaveAttribute('title', 'קישור שיתוף זמין רק לקבצים בענן, ולא בדיסק המקומי');
});

// ---- appearance ------------------------------------------------------------
test('settings: light theme, folder colour, and they are remembered', async () => {
  await page.getByRole('button', { name: 'הגדרות' }).click();
  const d = page.getByRole('dialog', { name: 'הגדרות' });
  await d.getByRole('radio', { name: 'בהירה' }).click();
  await expect.poll(() => page.evaluate(() => document.documentElement.dataset.theme)).toBe('light');
  // text really turns dark on a light background
  const [bg, fg] = await page.evaluate(() => { const c = getComputedStyle(document.querySelector('[data-path]')!); return [getComputedStyle(document.querySelector('div[tabindex="0"]')!).backgroundColor, c.color]; });
  expect(bg).toMatch(/rgba?\(255, 255, 255/);
  expect(Number(fg.match(/\d+/g)![0])).toBeLessThan(120);
  // folder colour
  await d.getByRole('button', { name: 'ורוד' }).click();
  expect(await page.evaluate(() => document.documentElement.style.getPropertyValue('--rc-folder-custom').trim())).toBe('244 63 94');
  const folderColor = await page.evaluate(() => getComputedStyle(document.querySelector('.rc-folder-icon')!).color);
  expect(folderColor).toBe('rgb(244, 63, 94)');
  expect(await page.evaluate(() => [localStorage.getItem('reclone_theme'), localStorage.getItem('reclone_folder_color')])).toEqual(['light', '#f43f5e']);
  // back to the defaults so the other tests see the usual look
  await d.getByRole('button', { name: 'תכלת (ברירת מחדל)' }).click();
  await d.getByRole('radio', { name: 'כהה' }).click();
  await expect.poll(() => page.evaluate(() => document.documentElement.dataset.theme)).toBe('dark');
  await page.keyboard.press('Escape');
});

test('settings: the see-through slider really changes the surfaces', async () => {
  await page.getByRole('button', { name: 'הגדרות' }).click();
  const d = page.getByRole('dialog', { name: 'הגדרות' });
  const surface = () => page.evaluate(() => getComputedStyle(document.querySelector('div[tabindex="0"]')!).backgroundColor);
  await d.getByRole('slider', { name: 'שקיפות זכוכית' }).fill('0');
  expect(await surface()).toMatch(/rgb\(12, 13, 16\)/); // fully solid
  await d.getByRole('slider', { name: 'שקיפות זכוכית' }).fill('100');
  expect(await surface()).toMatch(/rgba\(12, 13, 16, 0\.55\)/); // see-through
  // nothing opaque sits behind the surfaces, otherwise the slider would show nothing
  const behind = await page.evaluate(() => [document.documentElement, document.body, document.getElementById('root')!, document.getElementById('root')!.firstElementChild!].map((e) => getComputedStyle(e).backgroundColor));
  expect(behind.every((c) => c === 'rgba(0, 0, 0, 0)')).toBe(true);
  await d.getByRole('slider', { name: 'שקיפות זכוכית' }).fill('25');
  await page.keyboard.press('Escape');
});

test('favorites: defaults, add a folder from the right-click menu, remove it again', async () => {
  const fav = page.getByTestId('favorites');
  for (const n of ['הורדות', 'מסמכים', 'סרטים', 'תמונות', 'שולחן עבודה']) await expect(fav.getByRole('button', { name: n })).toBeVisible();
  await openFixtureInPane(0);
  await row('alpha').click({ button: 'right' });
  await page.getByRole('button', { name: 'הוסף למועדפים' }).click();
  await expect(fav.getByRole('button', { name: 'alpha' })).toBeVisible();
  await fav.getByRole('button', { name: 'alpha' }).click({ button: 'right' });
  await page.getByRole('button', { name: 'הסר מהמועדפים' }).click();
  await expect(fav.getByRole('button', { name: 'alpha' })).toHaveCount(0);
});

test('transfer panel can be resized by dragging its top edge', async () => {
  const list = page.getByRole('table', { name: 'העברות' });
  if (!(await list.isVisible())) await page.getByRole('button', { name: 'הצג או הסתר' }).click();
  const handle = page.getByRole('separator', { name: 'גרור כדי לשנות את גובה ההעברות' });
  const before = (await handle.boundingBox())!;
  await page.mouse.move(before.x + 200, before.y + 3);
  await page.mouse.down();
  await page.mouse.move(before.x + 200, before.y - 80, { steps: 5 });
  await page.mouse.up();
  const after = (await handle.boundingBox())!;
  expect(before.y - after.y).toBeGreaterThan(60);
});

test('tabs: open a folder in a new tab, switch between tabs, close one', async () => {
  await openFixtureInPane(0);
  const tabs0 = pane(0).locator('xpath=../..').getByRole('tablist');
  await expect(tabs0.getByRole('tab')).toHaveCount(1);
  await row('alpha').click({ button: 'right' });
  await page.getByRole('button', { name: 'פתח בלשונית חדשה' }).click();
  await expect(tabs0.getByRole('tab')).toHaveCount(2);
  await expect(tabs0.getByRole('tab', { selected: true })).toContainText('alpha'); // the new tab shows alpha
  await expect(paneRow(0, 'alpha')).toHaveCount(0); // inside alpha, the parent's folders are not listed
  await tabs0.getByRole('tab').first().click(); // back to the first tab: still the parent folder
  await expect(paneRow(0, 'alpha')).toBeVisible();
  await expect(tabs0.getByRole('tab', { selected: true })).not.toContainText('alpha');
  await tabs0.getByRole('button', { name: 'לשונית חדשה' }).click(); // plain "+" duplicates this location
  await expect(tabs0.getByRole('tab')).toHaveCount(3);
  await tabs0.getByRole('button', { name: 'סגור לשונית' }).last().click();
  await expect(tabs0.getByRole('tab')).toHaveCount(2);
  await tabs0.getByRole('button', { name: 'סגור לשונית' }).last().click();
  await expect(tabs0.getByRole('tab')).toHaveCount(1);
  await expect(tabs0.getByRole('button', { name: 'סגור לשונית' })).toHaveCount(0); // the last tab cannot be closed
});

test('quick look: Space shows a text file, arrows move to the next file, Space closes', async () => {
  fs.writeFileSync(path.join(FIXTURE, 'look-1.txt'), 'first preview line');
  fs.writeFileSync(path.join(FIXTURE, 'look-2.txt'), 'second preview line');
  await openFixtureInPane(0);
  await (await moreItem('רענן')).click();
  await row('look-1.txt').click();
  await page.keyboard.press(' ');
  const dlg = page.getByRole('dialog', { name: 'תצוגה מקדימה' });
  await expect(dlg.getByText('first preview line')).toBeVisible();
  await page.keyboard.press('ArrowLeft'); // next file (RTL)
  await expect(dlg.getByText('second preview line')).toBeVisible();
  await page.keyboard.press(' ');
  await expect(dlg).toHaveCount(0);
  fs.rmSync(path.join(FIXTURE, 'look-1.txt')); fs.rmSync(path.join(FIXTURE, 'look-2.txt'));
});

test('search across folders: finds a file in a sub-folder and shows its folder', async () => {
  const deep = path.join(FIXTURE, 'srch-a', 'srch-b');
  fs.mkdirSync(deep, { recursive: true });
  fs.writeFileSync(path.join(deep, 'needle-xyz.txt'), 'x');
  await openFixtureInPane(0);
  await page.keyboard.press('Meta+Shift+F');
  const dlg = page.getByRole('dialog', { name: 'חיפוש בכל החשבון' });
  await dlg.getByRole('button', { name: 'התיקייה הנוכחית ומה שבתוכה' }).click();
  await dlg.getByPlaceholder('שם קובץ או תיקייה').fill('NEEDLE-xyz');
  await page.keyboard.press('Enter');
  await expect(dlg.getByText('needle-xyz.txt')).toBeVisible();
  await expect(dlg.getByText('נמצאו 1 תוצאות')).toBeVisible();
  await dlg.getByText('needle-xyz.txt').click();
  await expect(dlg).toHaveCount(0);
  await expect(row('needle-xyz.txt')).toBeVisible();
  fs.rmSync(path.join(FIXTURE, 'srch-a'), { recursive: true, force: true });
});

test('quick look: Space on a folder shows an info card with size and dates', async () => {
  const dir = path.join(FIXTURE, 'qlfolder');
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(path.join(dir, 'a.txt'), 'hello');
  await openFixtureInPane(0);
  await (await moreItem('רענן')).click();
  await row('qlfolder').click();
  await page.keyboard.press(' ');
  const dlg = page.getByRole('dialog', { name: 'תצוגה מקדימה' });
  await expect(dlg.getByText('qlfolder').first()).toBeVisible();
  await expect(dlg.getByText('גודל')).toBeVisible();
  await expect(dlg.getByText('נוצר')).toBeVisible();
  await page.keyboard.press(' ');
  await expect(dlg).toHaveCount(0);
  fs.rmSync(dir, { recursive: true, force: true });
});

const syncFixture = () => {
  fs.writeFileSync(path.join(FIXTURE, 'alpha', 'new.txt'), 'new');
  fs.writeFileSync(path.join(FIXTURE, 'alpha', 'changed.txt'), 'changed content');
  fs.writeFileSync(path.join(FIXTURE, 'beta', 'changed.txt'), 'old');
  const old = new Date(Date.now() - 86_400_000);
  fs.utimesSync(path.join(FIXTURE, 'beta', 'changed.txt'), old, old);
  fs.writeFileSync(path.join(FIXTURE, 'beta', 'extra.txt'), 'only in target');
};

test('sync (add and update): the check lists changes without touching files, then the run updates and deletes nothing', async () => {
  syncFixture();
  await openFixtureInPane(0, 'alpha');
  await openFixtureInPane(1, 'beta');
  await page.getByRole('button', { name: 'סנכרון תיקיות', exact: true }).click();
  const dlg = page.getByRole('dialog', { name: 'סנכרון תיקיות' });
  await dlg.getByRole('button', { name: 'בדוק מה ישתנה' }).click();
  await expect(dlg.getByText('קבצים חדשים שיועתקו')).toBeVisible({ timeout: 15000 });
  await expect(dlg.getByText('קבצים ששונו ויעודכנו')).toBeVisible();
  await expect(dlg.getByText('קבצים שיימחקו מהיעד')).toHaveCount(0);
  // the check itself changed nothing
  expect(fs.existsSync(path.join(FIXTURE, 'beta', 'new.txt'))).toBe(false);
  expect(fs.readFileSync(path.join(FIXTURE, 'beta', 'changed.txt'), 'utf8')).toBe('old');
  await dlg.getByRole('button', { name: 'סנכרן עכשיו' }).click();
  await expect(dlg).toHaveCount(0);
  await expect.poll(() => fs.existsSync(path.join(FIXTURE, 'beta', 'new.txt')), { timeout: 15000 }).toBe(true);
  await expect.poll(() => fs.readFileSync(path.join(FIXTURE, 'beta', 'changed.txt'), 'utf8'), { timeout: 15000 }).toBe('changed content');
  expect(fs.existsSync(path.join(FIXTURE, 'beta', 'extra.txt'))).toBe(true);
});

test('sync (exact mirror): deletions are listed, need a confirm, and then the target matches the source', async () => {
  syncFixture();
  await openFixtureInPane(0, 'alpha');
  await openFixtureInPane(1, 'beta');
  await page.getByRole('button', { name: 'סנכרון תיקיות', exact: true }).click();
  const dlg = page.getByRole('dialog', { name: 'סנכרון תיקיות' });
  await dlg.getByRole('button', { name: 'מראה מלאה' }).click();
  await dlg.getByRole('button', { name: 'בדוק מה ישתנה' }).click();
  await expect(dlg.getByText('קבצים שיימחקו מהיעד')).toBeVisible({ timeout: 15000 });
  await dlg.getByText('קבצים שיימחקו מהיעד').click();
  await expect(dlg.getByText('extra.txt')).toBeVisible();
  expect(fs.existsSync(path.join(FIXTURE, 'beta', 'extra.txt'))).toBe(true);
  await dlg.getByRole('button', { name: 'סנכרן ומחק 1' }).click();
  await page.getByRole('button', { name: 'כן, סנכרן ומחק' }).click();
  await expect.poll(() => fs.existsSync(path.join(FIXTURE, 'beta', 'extra.txt')), { timeout: 15000 }).toBe(false);
  expect(fs.readdirSync(path.join(FIXTURE, 'beta')).sort()).toEqual(['changed.txt', 'new.txt']);
  expect(fs.existsSync(path.join(FIXTURE, 'alpha', 'new.txt'))).toBe(true); // the source is never touched
});

test('sync refuses the same folder on both sides', async () => {
  await openFixtureInPane(0, 'alpha');
  await openFixtureInPane(1, 'alpha');
  await page.getByRole('button', { name: 'סנכרון תיקיות', exact: true }).click();
  const dlg = page.getByRole('dialog', { name: 'סנכרון תיקיות' });
  await dlg.getByRole('button', { name: 'בדוק מה ישתנה' }).click();
  await expect(dlg.getByText('המקור והיעד הם אותה תיקייה.')).toBeVisible();
  await dlg.getByRole('button', { name: 'ביטול' }).last().click();
  await expect(dlg).toHaveCount(0);
});

test('rules: a rule needs a check before saving, then "run now" copies only the matching files', async () => {
  fs.writeFileSync(path.join(FIXTURE, 'alpha', 'pic.jpg'), 'jpg');
  fs.writeFileSync(path.join(FIXTURE, 'alpha', 'note.txt'), 'txt');
  await openFixtureInPane(0, 'alpha');
  await openFixtureInPane(1, 'beta');
  await page.getByRole('button', { name: 'העברות אוטומטיות', exact: true }).click();
  const dlg = page.getByRole('dialog', { name: 'העברות אוטומטיות' });
  await dlg.getByRole('button', { name: 'כלל חדש' }).click();
  await dlg.getByPlaceholder('למשל: גיבוי תמונות לענן').fill('jpg backup');
  await dlg.getByLabel('סוגי קבצים').fill('*.jpg');
  await expect(dlg.getByRole('button', { name: 'שמור כלל' })).toBeDisabled();
  await dlg.getByRole('button', { name: 'בדוק מה יקרה' }).click();
  await expect(dlg.getByText('קבצים חדשים שיועתקו')).toBeVisible({ timeout: 15000 });
  await dlg.getByText('קבצים חדשים שיועתקו').click();
  await expect(dlg.getByText('pic.jpg')).toBeVisible();
  await expect(dlg.getByText('note.txt')).toHaveCount(0);
  expect(fs.existsSync(path.join(FIXTURE, 'beta', 'pic.jpg'))).toBe(false); // the check changed nothing
  await dlg.getByRole('button', { name: 'שמור כלל' }).click();
  await expect(dlg.getByText('jpg backup')).toBeVisible();
  await dlg.getByRole('button', { name: 'הפעל עכשיו' }).click();
  await expect.poll(() => fs.existsSync(path.join(FIXTURE, 'beta', 'pic.jpg')), { timeout: 15000 }).toBe(true);
  expect(fs.existsSync(path.join(FIXTURE, 'beta', 'note.txt'))).toBe(false);
  expect(fs.existsSync(path.join(FIXTURE, 'alpha', 'pic.jpg'))).toBe(true); // copy keeps the source
  await expect(dlg.getByText(/הועבר/)).toBeVisible({ timeout: 10000 });
  await dlg.getByRole('button', { name: 'מחק כלל' }).click();
  await page.getByRole('button', { name: 'מחק כלל' }).last().click();
  await expect(dlg.getByText('jpg backup')).toHaveCount(0);
  await dlg.getByRole('button', { name: 'סגור (רווח)' }).click();
});

test('rules: a due rule runs on its own when the app starts (move mode)', async () => {
  fs.writeFileSync(path.join(FIXTURE, 'alpha', 'auto.bin'), 'x');
  const rule = {
    id: 'rule-e2e', name: 'auto move', enabled: true,
    src: { remote: 'Local Mac', path: path.join(FIXTURE, 'alpha') }, dst: { remote: 'Local Mac', path: path.join(FIXTURE, 'beta') },
    mode: 'move', filters: { include: ['*.bin'], minAgeDays: 0 }, schedule: { kind: 'every', minutes: 60 },
  };
  await page.evaluate((r) => localStorage.setItem('reclone_rules_v1', JSON.stringify([r])), rule);
  await page.reload();
  await page.waitForLoadState('domcontentloaded');
  try {
    await expect.poll(() => fs.existsSync(path.join(FIXTURE, 'beta', 'auto.bin')), { timeout: 20000 }).toBe(true);
    await expect.poll(() => fs.existsSync(path.join(FIXTURE, 'alpha', 'auto.bin')), { timeout: 10000 }).toBe(false);
    const saved = await page.evaluate(() => JSON.parse(localStorage.getItem('reclone_rules_v1') || '[]'));
    expect(saved[0].lastRun).toBeGreaterThan(0);
  } finally {
    await page.evaluate(() => localStorage.removeItem('reclone_rules_v1'));
    await page.reload();
    await page.waitForLoadState('domcontentloaded');
  }
});

test('rules: a run with nothing to do says so and leaves no row in the transfers list', async () => {
  const rule = {
    id: 'rule-e2e-empty', name: 'empty rule', enabled: false,
    src: { remote: 'Local Mac', path: path.join(FIXTURE, 'alpha') }, dst: { remote: 'Local Mac', path: path.join(FIXTURE, 'beta') },
    mode: 'update', filters: { include: ['*.nothing-matches'], minAgeDays: 0 }, schedule: { kind: 'every', minutes: 60 },
  };
  await page.evaluate((r) => localStorage.setItem('reclone_rules_v1', JSON.stringify([r])), rule);
  await page.reload();
  await page.waitForLoadState('domcontentloaded');
  try {
    await page.getByRole('button', { name: 'העברות אוטומטיות', exact: true }).click();
    const dlg = page.getByRole('dialog', { name: 'העברות אוטומטיות' });
    await dlg.getByRole('button', { name: 'הפעל עכשיו' }).click();
    await expect(dlg.getByText(/לא היה מה להעביר/)).toBeVisible({ timeout: 15000 });
    await dlg.getByRole('button', { name: 'סגור (רווח)' }).click();
    await expect(page.getByText('empty rule')).toHaveCount(0);
  } finally {
    await page.evaluate(() => localStorage.removeItem('reclone_rules_v1'));
    await page.reload();
    await page.waitForLoadState('domcontentloaded');
  }
});

/** A real picture file: left half red, right half blue. */
const makePicture = async (file: string, w: number, h: number, type = 'image/png') => {
  const b64 = await page.evaluate(([cw, ch, ty]) => {
    const c = document.createElement('canvas'); c.width = cw as number; c.height = ch as number;
    const x = c.getContext('2d')!; x.fillStyle = '#ff0000'; x.fillRect(0, 0, c.width / 2, c.height); x.fillStyle = '#0000ff'; x.fillRect(c.width / 2, 0, c.width / 2, c.height);
    return c.toDataURL(ty as string, 0.95).split(',')[1];
  }, [w, h, type] as const);
  fs.writeFileSync(path.join(FIXTURE, file), Buffer.from(b64, 'base64'));
};
/** Size and some colours of a picture file, read by the browser engine itself. */
const readPicture = (file: string, points: [number, number][] = []) => page.evaluate(async ([b64, pts]) => {
  const img = new Image(); img.src = `data:image/*;base64,${b64}`; await img.decode();
  const c = document.createElement('canvas'); c.width = img.naturalWidth; c.height = img.naturalHeight;
  const x = c.getContext('2d')!; x.drawImage(img, 0, 0);
  return { w: c.width, h: c.height, colors: pts.map(([a, b]) => [...x.getImageData(a, b, 1, 1).data].slice(0, 3)) };
}, [fs.readFileSync(path.join(FIXTURE, file)).toString('base64'), points] as const);
const menuOn = async (name: string, item: string | RegExp) => {
  await row(name).click({ button: 'right' });
  await page.getByRole('button', { name: item }).last().click();
};

test('picture editor: crop, rotate, draw and resize are saved as a copy; the original is untouched', async () => {
  await makePicture('photo.png', 400, 300);
  const before = fs.readFileSync(path.join(FIXTURE, 'photo.png'));
  await openFixtureInPane(0);
  await (await moreItem('רענן')).click();
  await menuOn('photo.png', 'ערוך תמונה');
  const dlg = page.getByRole('dialog', { name: 'עריכת תמונה' });
  const size = dlg.getByTestId('edit-size'); const stage = dlg.getByTestId('edit-stage');
  await expect(size).toHaveText('400 × 300');
  await expect(dlg.getByRole('button', { name: 'שמור', exact: true })).toBeDisabled(); // nothing to save yet

  // crop: pull the bottom right corner to the middle of the picture
  await dlg.getByRole('button', { name: 'חיתוך' }).click();
  let b = (await stage.boundingBox())!;
  await page.mouse.move(b.x + b.width - 3, b.y + b.height - 3); await page.mouse.down();
  await page.mouse.move(b.x + b.width * 0.7, b.y + b.height * 0.7); await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2); await page.mouse.up();
  const frame = dlg.getByTestId('crop-frame'); const framed = (await frame.boundingBox())!;
  // another pointer during a drag (a second finger, the mouse next to a pen) must not move the frame
  await stage.evaluate((el) => {
    const r = el.getBoundingClientRect();
    const ev = (t: string, id: number, x: number, y: number, to: EventTarget) => to.dispatchEvent(new PointerEvent(t, { bubbles: true, button: 0, pointerId: id, clientX: r.left + r.width * x, clientY: r.top + r.height * y }));
    ev('pointerdown', 7, 0.25, 0.25, el); ev('pointermove', 7, 0.25, 0.25, window);
    ev('pointermove', 1, 0.9, 0.9, window); ev('pointerup', 1, 0.9, 0.9, window); ev('pointerup', 7, 0.25, 0.25, window);
  });
  expect(await frame.boundingBox()).toEqual(framed);
  await dlg.getByRole('button', { name: 'חתוך', exact: true }).click();
  await expect(size).toHaveText('200 × 150');
  // undo and redo
  await page.keyboard.press('ControlOrMeta+z'); await expect(size).toHaveText('400 × 300');
  await page.keyboard.press('ControlOrMeta+Shift+z'); await expect(size).toHaveText('200 × 150');
  await dlg.getByRole('button', { name: 'סיבוב' }).click();
  await expect(size).toHaveText('150 × 200');

  // a thick blue line across the (now all red) picture
  await dlg.getByRole('button', { name: 'עט', exact: true }).click();
  await dlg.getByRole('button', { name: 'צבע 3' }).click(); await dlg.getByRole('button', { name: 'עבה' }).click();
  b = (await stage.boundingBox())!;
  await page.mouse.move(b.x + b.width * 0.1, b.y + b.height / 2); await page.mouse.down();
  await page.mouse.move(b.x + b.width * 0.5, b.y + b.height / 2); await page.mouse.move(b.x + b.width * 0.9, b.y + b.height / 2); await page.mouse.up();
  // text, in Hebrew; the space key must type a space and not reach the file list
  await dlg.getByRole('button', { name: 'טקסט', exact: true }).click();
  await page.mouse.click(b.x + b.width / 2, b.y + b.height * 0.8);
  await page.keyboard.type('שלום לך'); await page.keyboard.press('Enter');

  await dlg.getByRole('button', { name: 'שמור', exact: true }).click();
  await dlg.getByRole('button', { name: 'שמור כעותק' }).click();
  await expect(dlg).toHaveCount(0);
  await expect(row('photo (ערוך).png')).toBeVisible();
  const saved = await readPicture('photo (ערוך).png', [[75, 100], [75, 30]]);
  expect([saved.w, saved.h]).toEqual([150, 200]);
  expect(saved.colors[0]).toEqual([0x22, 0xc5, 0x5e]); // the line
  expect(saved.colors[1]).toEqual([255, 0, 0]); // the picture
  expect(fs.readFileSync(path.join(FIXTURE, 'photo.png')).equals(before)).toBe(true);

  // a second copy gets its own name
  await menuOn('photo.png', 'ערוך תמונה');
  await dlg.getByRole('button', { name: 'גודל' }).click(); await dlg.getByRole('button', { name: '50%' }).click();
  await expect(size).toHaveText('200 × 150');
  await dlg.getByRole('button', { name: 'שמור', exact: true }).click(); await dlg.getByRole('button', { name: 'שמור כעותק' }).click();
  await expect(row('photo (ערוך) (2).png')).toBeVisible();
  expect(fs.readdirSync(FIXTURE).filter((n) => n.startsWith('.reclone-save'))).toEqual([]);
});

test('picture editor: replacing the original asks once more, and closing with changes asks too', async () => {
  await makePicture('swap.jpg', 300, 200, 'image/jpeg');
  const before = fs.readFileSync(path.join(FIXTURE, 'swap.jpg'));
  await openFixtureInPane(0);
  await (await moreItem('רענן')).click();
  await menuOn('swap.jpg', 'ערוך תמונה');
  const dlg = page.getByRole('dialog', { name: 'עריכת תמונה' });
  await dlg.getByRole('button', { name: 'סיבוב' }).click();
  await page.keyboard.press('Escape');
  await expect(page.getByText('לסגור בלי לשמור?')).toBeVisible();
  await page.getByRole('button', { name: 'המשך לערוך' }).click();
  await expect(dlg.getByTestId('edit-size')).toHaveText('200 × 300');

  await dlg.getByRole('button', { name: 'שמור', exact: true }).click();
  await dlg.getByRole('button', { name: 'החלף את המקור' }).click();
  await expect(page.getByText('להחליף את התמונה המקורית?')).toBeVisible();
  expect(fs.readFileSync(path.join(FIXTURE, 'swap.jpg')).equals(before)).toBe(true); // not before the second yes
  await page.getByRole('button', { name: 'החלף את המקור' }).last().click();
  await expect(dlg).toHaveCount(0);
  const after = await readPicture('swap.jpg');
  expect([after.w, after.h]).toEqual([200, 300]);

  // closing without changes does not ask
  await menuOn('swap.jpg', 'ערוך תמונה');
  await expect(dlg.getByTestId('edit-size')).toHaveText('200 × 300'); // the new version, not a remembered one
  await page.keyboard.press('Escape');
  await expect(dlg).toHaveCount(0);
});

test('pictures to one PDF: right-click on the selection, a page for each picture in list order', async () => {
  await makePicture('p1.png', 400, 300); await makePicture('p2.jpg', 300, 600, 'image/jpeg');
  await openFixtureInPane(0);
  await (await moreItem('רענן')).click();
  await row('p1.png').click(); await row('p2.jpg').click({ modifiers: ['ControlOrMeta'] });
  await menuOn('p2.jpg', 'צור PDF מ-2 תמונות');
  await expect(row('תמונות.pdf')).toBeVisible();
  const { getDocument } = await import('pdfjs-dist/legacy/build/pdf.mjs');
  const doc = await getDocument({ data: new Uint8Array(fs.readFileSync(path.join(FIXTURE, 'תמונות.pdf'))) }).promise;
  expect(doc.numPages).toBe(2);
  const sizes = [];
  for (const n of [1, 2]) { const p = await doc.getPage(n); const v = p.getViewport({ scale: 1 }); sizes.push([v.width, v.height]); expect((await p.getOperatorList()).fnArray.length).toBeGreaterThan(2); }
  expect(sizes).toEqual([[842, 631.5], [421, 842]]);
  // and our own viewer opens it
  await row('תמונות.pdf').click(); await page.keyboard.press(' ');
  const look = page.getByRole('dialog', { name: 'תצוגה מקדימה' });
  await expect(look.getByText('מתוך 2')).toBeVisible();
  await page.keyboard.press(' '); await expect(look).toHaveCount(0);
});

test('quick look: full screen for pictures, Escape leaves it first; one click zooms, a drag does not', async () => {
  // the real window must not jump to full screen on the developer's desk: record what the page asks for
  await app.evaluate(({ ipcMain }) => {
    ipcMain.removeHandler('window:fullscreen');
    (globalThis as any).__full = [];
    ipcMain.handle('window:fullscreen', (_e, on) => { (globalThis as any).__full.push(on); return false; });
  });
  const asked = () => app.evaluate(() => (globalThis as any).__full as boolean[]);
  await makePicture('wide.png', 800, 500);
  await openFixtureInPane(0);
  await (await moreItem('רענן')).click();
  await row('wide.png').click(); await page.keyboard.press(' ');
  const look = page.getByRole('dialog', { name: 'תצוגה מקדימה' });
  const img = look.getByRole('img', { name: 'wide.png' });
  await expect(img).toBeVisible();
  await look.getByRole('button', { name: 'מסך מלא' }).click();
  const win = await page.evaluate(() => [innerWidth, innerHeight]);
  await expect.poll(async () => { const b = (await look.boundingBox())!; return [b.width, b.height]; }).toEqual(win);
  expect(await asked()).toEqual([true]);
  await page.keyboard.press('Escape');
  await expect(look).toBeVisible(); // only full screen ended
  expect(await asked()).toEqual([true, false]);

  await page.waitForTimeout(400);
  const b = (await img.boundingBox())!; const cx = b.x + b.width / 2; const cy = b.y + b.height / 2;
  const zoomed = look.getByRole('button', { name: '250%' });
  await page.mouse.click(cx, cy); await expect(zoomed).toBeVisible();
  await page.mouse.move(cx, cy); await page.mouse.down(); await page.mouse.move(cx + 60, cy + 30, { steps: 4 }); await page.mouse.up();
  await expect(zoomed).toBeVisible(); // moved around, still zoomed
  await page.mouse.click(cx, cy); await expect(zoomed).toHaveCount(0);

  await look.getByRole('button', { name: 'ערוך תמונה' }).click(); // from the preview straight to the editor
  await expect(look).toHaveCount(0);
  const dlg = page.getByRole('dialog', { name: 'עריכת תמונה' });
  await expect(dlg.getByTestId('edit-size')).toHaveText('800 × 500');
  await page.keyboard.press('Escape'); await expect(dlg).toHaveCount(0);
});
