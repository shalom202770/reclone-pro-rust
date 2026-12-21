// Builds the updater's latest.json from the files of a release, after every build has uploaded its own.
// Usage: node scripts/ci/latest-json.mjs <folder with the release files> <repo owner/name> <tag> <version>
// Each updater bundle has a .sig next to it; its name says which platform it is for.
import fs from 'node:fs';
import path from 'node:path';

const [dir, repo, tag, version] = process.argv.slice(2);
if (!dir || !repo || !tag || !version) {
  console.error('usage: latest-json.mjs <dir> <owner/repo> <tag> <version>');
  process.exit(2);
}

// [file name pattern, platform keys the updater looks up]
const KINDS = [
  [/_aarch64\.app\.tar\.gz$/, ['darwin-aarch64', 'darwin-aarch64-app']],
  [/_x64\.app\.tar\.gz$/, ['darwin-x86_64', 'darwin-x86_64-app']],
  [/_amd64\.AppImage$/, ['linux-x86_64', 'linux-x86_64-appimage']],
  [/_amd64\.deb$/, ['linux-x86_64-deb']],
  [/_x64-setup\.exe$/, ['windows-x86_64', 'windows-x86_64-nsis']],
  [/_arm64-setup\.exe$/, ['windows-aarch64', 'windows-aarch64-nsis']],
];

const platforms = {};
for (const sigFile of fs.readdirSync(dir).filter((f) => f.endsWith('.sig')).sort()) {
  const file = sigFile.slice(0, -4);
  const kind = KINDS.find(([re]) => re.test(file));
  if (!kind) throw new Error(`no platform known for ${file}`);
  if (!fs.existsSync(path.join(dir, file))) throw new Error(`${sigFile} has no ${file}`);
  const entry = {
    signature: fs.readFileSync(path.join(dir, sigFile), 'utf8').trim(),
    url: `https://github.com/${repo}/releases/download/${tag}/${encodeURIComponent(file)}`,
  };
  for (const key of kind[1]) {
    if (platforms[key]) throw new Error(`two files for ${key}`);
    platforms[key] = entry;
  }
}
if (Object.keys(platforms).length === 0) throw new Error('no signed updater files found');

const out = { version, notes: `Reclone Pro Rust ${version}`, pub_date: new Date().toISOString(), platforms };
fs.writeFileSync(path.join(dir, 'latest.json'), JSON.stringify(out, null, 2) + '\n');
console.log(Object.keys(platforms).sort().join('\n'));
