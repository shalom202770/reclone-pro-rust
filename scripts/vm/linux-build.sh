#!/bin/sh
# Build and check the Rust + Tauri edition inside the Ubuntu VM, in a local copy (the Mac's node_modules and target
# folders are for macOS and must not be used here). Run as the desktop user.
set -eu
SRC=/media/psf/Home/Documents/reclone-pro-rust
DST=$HOME/reclone-build
export PATH=/opt/node/bin:$HOME/.cargo/bin:$PATH
rsync -a --delete --exclude node_modules --exclude src-tauri/target --exclude dist --exclude dist-electron \
  --exclude test-results --exclude .git --exclude 'docs/qa-*' "$SRC/" "$DST/"
cd "$DST"
ELECTRON_SKIP_BINARY_DOWNLOAD=1 PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD=1 npm ci --no-audit --no-fund --loglevel=error
npm run build:vite --silent
cd src-tauri
export CARGO_BUILD_JOBS=2
cargo build 2>&1 | tail -3
echo "== clippy"; cargo clippy --all-targets -- -D warnings 2>&1 | tail -3
echo "== test"; cargo test 2>&1 | grep -E "test result|FAILED|panicked" | head -5
echo BUILD-DONE
