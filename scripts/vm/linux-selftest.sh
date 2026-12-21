#!/bin/sh
# Run one self-test (src-tauri/selftest/<name>.js) in the Ubuntu VM's desktop session, against the VM's own sandbox.
# Usage (as the desktop user): sh linux-selftest.sh downloads|phase-b|phase-c
set -u
NAME=$1
B=$HOME/reclone-build
LOG=$HOME/selftest-$NAME.log
export PATH=/opt/node/bin:$HOME/.cargo/bin:$PATH
export XDG_RUNTIME_DIR=/run/user/$(id -u) WAYLAND_DISPLAY=wayland-0 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/$(id -u)/bus
export RCLONE_CONFIG=/tmp/reclone-qa-sandbox/rclone.conf RECLONE_DATA_DIR=$HOME/reclone-data
export RECLONE_SELFTEST=$B/src-tauri/selftest/$NAME.js CARGO_BUILD_JOBS=2
[ "$NAME" = phase-b ] && export RCLONE_DISABLE=Copy
rsync -a /media/psf/Home/Documents/reclone-pro-rust/src-tauri/selftest/ "$B/src-tauri/selftest/"
cd "$B"
npm run tauri:dev > "$LOG" 2>&1 &
for i in $(seq 1 400); do grep -q "selftest DONE\|refusing\|panicked" "$LOG" && break; sleep 2; done
grep "selftest" "$LOG"
pkill -f "target/debug/reclone-pro-rust"; pkill -f "node.*vite"; pkill -f "tauri dev"
sleep 2
pkill -f "rclone rcd.*reclone-qa-sandbox"
echo RUN-DONE
