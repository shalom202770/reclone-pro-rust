// Phase C sandbox self-test (development build only; same rules as phase-b.js).
// Setup:  node scripts/vm/make-fixtures.mjs /tmp/reclone-qa-sandbox <path to ffmpeg>   (any system)
// Run:    RCLONE_CONFIG=/tmp/reclone-qa-sandbox/rclone.conf RECLONE_DATA_DIR=<temp dir> \
//         RECLONE_SELFTEST=$PWD/src-tauri/selftest/phase-c.js npm run tauri:dev
// After:  rm -rf /tmp/reclone-qa-sandbox/local/selftest-rust
//
// Writes only under /tmp/reclone-qa-sandbox/local/selftest-rust (= QA_גיבוי:selftest-rust). It adds two temporary
// accounts to the SANDBOX rclone.conf and deletes them again. Not run here on purpose: the file pickers (they wait
// for a person), opening files / links, Homebrew, and the real Rclone / ffmpeg downloads.
(async () => {
  const say = (m) => window.__TAURI_INTERNALS__.invoke('selftest_report', { msg: 'selftest ' + m });
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  for (let i = 0; i < 100 && !window.__recloneBackend; i++) await sleep(100);
  const b = window.__recloneBackend;
  if (!b) { say('FAIL no backend on window'); return; }
  let pass = 0; let fail = 0;
  const ok = (name, cond, detail = '') => { if (cond) { pass++; say('PASS ' + name); } else { fail++; say('FAIL ' + name + (detail ? ': ' + detail : '')); } };
  const rejects = async (p) => { try { await p; return ''; } catch (e) { return e.message || 'rejected'; } };
  // works on macOS, Linux and Windows (sandbox in C:/tmp there); paths are compared with / and without case
  const WIN = navigator.userAgent.includes('Windows');
  const SB = WIN ? 'C:/tmp/reclone-qa-sandbox' : '/tmp/reclone-qa-sandbox';
  const norm = (p) => String(p || '').replace(/\\/g, '/');
  const same = (a, b) => norm(a).toLowerCase() === norm(b).toLowerCase();
  const ROOT = SB + '/local/selftest-rust';
  const FX = ROOT + '/fixtures';
  const CLOUD = 'QA_גיבוי';
  const CROOT = 'selftest-rust';
  const names = async (remote, path) => (await b.listItems(remote, path)).map((i) => i.Name).sort();

  try {
    const s = await b.getSettings();
    if (!same(s.rcloneConfigPath, SB + '/rclone.conf')) { say('FAIL refusing to run: config is ' + s.rcloneConfigPath); return; }
    ok('fixtures present', (await names('Local Mac', FX)).includes('sample.png'), (await names('Local Mac', FX)).join(','));

    // ---- folders, rename, move, delete (local) ----
    ok('local new folder', await b.createFolder('Local Mac', ROOT, 'תיקייה חדשה'));
    ok('local folder listed', (await names('Local Mac', ROOT)).includes('תיקייה חדשה'));
    ok('bad folder name refused', (await rejects(b.createFolder('Local Mac', ROOT, '../escape'))).length > 0);
    ok('local rename', await b.renameItem('Local Mac', ROOT + '/תיקייה חדשה', ROOT + '/שם חדש'));
    ok('rename visible', (await names('Local Mac', ROOT)).includes('שם חדש'));
    await b.createFolder('Local Mac', ROOT, 'move-src');
    await b.createFolder('Local Mac', ROOT + '/move-src', 'one');
    await b.createFolder('Local Mac', ROOT + '/move-src', 'two');
    const mv = await b.moveItems([ROOT + '/move-src/one', ROOT + '/move-src/two'], ROOT + '/move-dst');
    ok('move items', mv.success && (await names('Local Mac', ROOT + '/move-dst')).join(',') === 'one,two', JSON.stringify(mv));
    await b.createFolder('Local Mac', ROOT + '/move-src', 'one');
    const clash = await b.moveItems([ROOT + '/move-src/one'], ROOT + '/move-dst');
    ok('move never overwrites', !clash.success && /כבר קיים/.test(clash.error || ''), JSON.stringify(clash));
    ok('local delete folder', await b.deleteItem('Local Mac', ROOT + '/move-src', true));
    ok('deleted folder gone', !(await names('Local Mac', ROOT)).includes('move-src'));

    // ---- folders, rename, delete (cloud, through the engine) ----
    ok('cloud new folder', await b.createFolder(CLOUD, CROOT, 'ענן חדש'));
    ok('cloud folder listed', (await names(CLOUD, CROOT)).includes('ענן חדש'));
    ok('cloud rename', await b.renameItem(CLOUD, CROOT + '/ענן חדש', CROOT + '/ענן שונה'));
    ok('cloud rename visible', (await names(CLOUD, CROOT)).includes('ענן שונה'));
    ok('cloud delete folder', await b.deleteItem(CLOUD, CROOT + '/ענן שונה', true));
    ok('cloud deleted gone', !(await names(CLOUD, CROOT)).includes('ענן שונה'));
    ok('cloud account root delete refused', (await rejects(b.deleteItem(CLOUD, '', true))).length > 0);

    // ---- share link ----
    const l1 = await b.getShareLink('Local Mac', FX + '/sample.png', false);
    ok('share link refused for local', !l1.success && /cloud/.test(l1.error || ''), JSON.stringify(l1));
    const l2 = await b.getShareLink(CLOUD, CROOT + '/fixtures/sample.png', false);
    ok('share link on a provider without links fails cleanly', l2.success === false && typeof l2.error === 'string', JSON.stringify(l2));

    // ---- tools ----
    const md5L = await b.getChecksum(FX + '/dups/a.txt', 'md5');
    ok('local md5', md5L.success && md5L.hash === '793953ee398d864ec40252df9554c3e6', JSON.stringify(md5L));
    const shaL = await b.getChecksum(FX + '/dups/a.txt', 'sha256');
    const shaC = await b.getChecksum(CROOT + '/fixtures/dups/a.txt', 'sha256', CLOUD);
    ok('cloud sha256 equals local', shaL.success && shaC.success && shaL.hash === shaC.hash, JSON.stringify([shaL, shaC]));
    const metaL = await b.getFileMetadata(FX + '/dups');
    ok('local info', metaL.success && metaL.metadata.isDir && metaL.metadata.fileCount === 3 && metaL.metadata.dirCount === 1 && typeof metaL.metadata.modified === 'string', JSON.stringify(metaL));
    const metaC = await b.getFileMetadata(CROOT + '/fixtures/dups', CLOUD);
    ok('cloud info', metaC.success && metaC.metadata.fileCount === 3 && metaC.metadata.size === 29, JSON.stringify(metaC));
    const dup = await b.findDuplicates(FX + '/dups');
    ok('duplicates found by content', dup.success && dup.duplicates.length === 1 && dup.duplicates[0].files.length === 2 && dup.duplicates[0].size === 12, JSON.stringify(dup));

    const zipL = await b.archiveCompress(FX + '/dups', ROOT + '/dups.zip');
    ok('local zip', zipL.success && (await names('Local Mac', ROOT)).includes('dups.zip'), JSON.stringify(zipL));
    const unL = await b.archiveExtract(ROOT + '/dups.zip', ROOT + '/unzipped');
    ok('local unzip', unL.success && (await names('Local Mac', ROOT + '/unzipped/dups')).join(',') === 'a.txt,c.txt,inner', JSON.stringify(unL));
    const zipC = await b.archiveCompress(CROOT + '/fixtures/dups', CROOT + '/cloud-dups.zip', CLOUD);
    ok('cloud zip', zipC.success && (await names(CLOUD, CROOT)).includes('cloud-dups.zip'), JSON.stringify(zipC));
    const unC = await b.archiveExtract(CROOT + '/cloud-dups.zip', CROOT + '/cloud-unzipped', CLOUD);
    ok('cloud unzip', unC.success && (await names(CLOUD, CROOT + '/cloud-unzipped/dups')).includes('a.txt'), JSON.stringify(unC));

    const ff = await b.ffmpegStatus();
    ok('ffmpeg status', ff.found && typeof ff.version === 'string' && ff.version.length > 0, JSON.stringify(ff));
    const imgL = await b.imageConvert(FX + '/sample.png', 'jpeg');
    ok('local image convert', imgL.success && same(imgL.outputPath, FX + '/sample.jpg') && (await names('Local Mac', FX)).includes('sample.jpg'), JSON.stringify(imgL));
    const imgC = await b.imageConvert(CROOT + '/fixtures/sample.png', 'jpeg', CLOUD);
    ok('cloud image convert (next to original)', imgC.success && imgC.outputPath === CROOT + '/fixtures/sample.jpg', JSON.stringify(imgC));
    const vid = await b.mediaConvert(FX + '/sample.mp4', ROOT + '/sample-audio.mp3', 'mp3');
    ok('local media convert', vid.success && (await names('Local Mac', ROOT)).includes('sample-audio.mp3'), JSON.stringify(vid));
    const vidC = await b.mediaConvert(CROOT + '/fixtures/sample.mp4', CROOT + '/sample-web.mp4', 'web', CLOUD);
    ok('cloud media convert', vidC.success && (await names(CLOUD, CROOT)).includes('sample-web.mp4'), JSON.stringify(vidC));
    ok('unknown preset refused', (await b.mediaConvert(FX + '/sample.mp4', ROOT + '/x', 'evil')).success === false);

    // ---- accounts (sandbox config only) ----
    const before = await b.readConfigContent();
    ok('read config is the sandbox one', before.includes('[QA_ענן_ניסוי]'));
    ok('write config (same text back)', await b.writeConfigContent(before) && (await b.readConfigContent()) === before);
    ok('new alias account', await b.createRemote('QA_selftest_tmp', 'alias', { remote: ROOT }));
    let remotes = await b.listRemotes();
    ok('new account listed', remotes.some((r) => r.name === 'QA_selftest_tmp' && r.type === 'alias'));
    ok('new account usable', (await names('QA_selftest_tmp', '')).includes('fixtures'));
    ok('union account', await b.createUnionRemote('QA_union_tmp', ['QA_ענן_ניסוי', 'QA_גיבוי']));
    remotes = await b.listRemotes();
    ok('union listed as union', remotes.some((r) => r.name === 'QA_union_tmp' && r.isUnion === true));
    ok('delete alias account', await b.deleteRemote('QA_selftest_tmp'));
    ok('delete union account', await b.deleteRemote('QA_union_tmp'));
    const lines = (t) => t.replace(/\r\n/g, '\n').trim(); // rclone writes CRLF on Windows
    ok('config back as before', lines(await b.readConfigContent()) === lines(before));
    ok('bad account name refused', (await rejects(b.createRemote('-x', 'alias', {}))).length > 0);
    ok('bad Google key refused before anything runs', (await rejects(b.updateRemoteKey('QA_ענן_ניסוי', 'has space', 'x y'))).length > 0);
    ok('Google client id format check', (await b.checkGoogleClientId('not-a-client-id')).reason === 'format');

    // ---- system ----
    ok('theme', await b.setNativeTheme('dark'));
    ok('notification', await b.showNotification('Reclone Pro Rust', 'בדיקה עצמית: התראה עובדת'));
    ok('only web links leave the app', (await b.openExternal('file:///etc/passwd')) === false);
  } catch (e) {
    fail++;
    say('FAIL exception: ' + (e && e.message ? e.message : String(e)));
  }
  say(`DONE pass=${pass} fail=${fail}`);
})();
