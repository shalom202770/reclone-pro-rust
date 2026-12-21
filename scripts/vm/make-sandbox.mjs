// Builds the QA sandbox (same names and sizes as /tmp/reclone-qa-sandbox on the Mac) inside a Windows / Linux VM,
// with an rclone.conf holding the two "cloud" test accounts as aliases into it. Nothing outside <root> is touched.
//   node make-sandbox.mjs /tmp/reclone-qa-sandbox        (Linux)
//   node make-sandbox.mjs C:\tmp\reclone-qa-sandbox      (Windows)
import fs from 'node:fs';
import path from 'node:path';

const root = path.resolve(process.argv[2] || '');
if (!/reclone-qa-sandbox$/.test(root)) { console.error('refusing: root must end with reclone-qa-sandbox'); process.exit(1); }
const file = (rel, size, text) => {
  const p = path.join(root, rel);
  fs.mkdirSync(path.dirname(p), { recursive: true });
  if (text !== undefined) fs.writeFileSync(p, text);
  else {
    const fd = fs.openSync(p, 'w');
    const chunk = Buffer.alloc(1 << 20, 7);
    for (let left = size; left > 0; left -= chunk.length) fs.writeSync(fd, chunk, 0, Math.min(left, chunk.length));
    fs.closeSync(fd);
  }
};
const dir = (rel) => fs.mkdirSync(path.join(root, rel), { recursive: true });

fs.rmSync(root, { recursive: true, force: true });
dir('cloud-data/Archive 2025');
for (let i = 1; i <= 8; i++) file(`cloud-data/Documents/doc-${i}.txt`, 2, `${i}\n`);
file('cloud-data/Very_Long_English_File_Name_For_Testing_Truncation_And_Column_Widths_final_v3.docx', 2, 'x\n');
file('cloud-data/big-video.mp4', 120000000);
file('cloud-data/mixed שם מעורב Hebrew English 2026.xlsx', 2, 'x\n');
file('cloud-data/photo.jpg', 2500000);
file('cloud-data/readme.md', 6, '# QA\n\n');
file('cloud-data/דוח_שנתי_מפורט_של_הארגון_לשנת_2026_כולל_נספחים_וטבלאות_וסיכומים_סופיים.pdf', 2, 'x\n');
file('cloud-data/הערות.txt', 9, 'הערה\n');
file('cloud-data/תיקיית פרויקט/קובץ פנימי.txt', 2, 'x\n');
file('cloud-data/תמונה.png', 4096);
file('local/big-video.mp4', 120000000);
file('local/local-file.txt', 2, 'x\n');
file('local/photo.jpg', 2500000);
dir('local/מקומי - תיקייה');
file('local/קובץ מקומי.txt', 2, 'x\n');
const conf = `[QA_ענן_ניסוי]\ntype = alias\nremote = ${path.join(root, 'cloud-data')}\n\n[QA_גיבוי]\ntype = alias\nremote = ${path.join(root, 'local')}\n`;
fs.writeFileSync(path.join(root, 'rclone.conf'), conf);
console.log('sandbox ready in ' + root);
