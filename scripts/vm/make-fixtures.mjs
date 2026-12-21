// Fixtures for src-tauri/selftest/phase-c.js on any system (the Mac uses phase-c-setup.sh).
// Created ONLY in <sandbox>/local/selftest-rust/fixtures.
//   node make-fixtures.mjs <sandbox root> <path to ffmpeg>
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

const root = path.resolve(process.argv[2] || '');
const ffmpeg = process.argv[3] || 'ffmpeg';
if (!/reclone-qa-sandbox$/.test(root)) { console.error('refusing: root must end with reclone-qa-sandbox'); process.exit(1); }
const out = path.join(root, 'local', 'selftest-rust');
const fx = path.join(out, 'fixtures');
fs.rmSync(out, { recursive: true, force: true });
fs.mkdirSync(path.join(fx, 'dups', 'inner'), { recursive: true });
const ff = (args) => execFileSync(ffmpeg, ['-loglevel', 'error', '-y', ...args], { stdio: 'inherit' });
ff(['-f', 'lavfi', '-i', 'testsrc=size=160x120:rate=1', '-frames:v', '1', path.join(fx, 'sample.png')]);
ff(['-f', 'lavfi', '-i', 'testsrc=duration=2:size=160x120:rate=10', '-f', 'lavfi', '-i', 'sine=duration=2', '-shortest',
  '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-c:a', 'aac', path.join(fx, 'sample.mp4')]);
fs.writeFileSync(path.join(fx, 'dups', 'a.txt'), 'same content');
fs.writeFileSync(path.join(fx, 'dups', 'inner', 'b.txt'), 'same content');
fs.writeFileSync(path.join(fx, 'dups', 'c.txt'), 'other');
fs.writeFileSync(path.join(fx, 'שלום עולם.txt'), 'שלום');
console.log('fixtures ready in ' + fx);
