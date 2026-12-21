#!/bin/sh
# Build tools for the Rust + Tauri edition in an Ubuntu ARM64 VM (Parallels). Run as root (prlctl exec).
# Ubuntu packages (Tauri's Linux prerequisites) + Node.js LTS (nodejs.org, SHASUMS256-checked) + rustup for the
# desktop user (static.rust-lang.org, sha256-checked).
set -eu
USER_NAME=${1:-parallels}
export DEBIAN_FRONTEND=noninteractive
apt-get update -q
apt-get install -y -q libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev \
  libayatana-appindicator3-dev librsvg2-dev pkg-config rsync unzip zip xdotool

NODE_VER=v26.15.1
if [ ! -x /opt/node/bin/node ]; then
  cd /tmp
  F=node-$NODE_VER-linux-arm64.tar.xz
  curl -fsSLO "https://nodejs.org/dist/$NODE_VER/$F"
  curl -fsSL "https://nodejs.org/dist/$NODE_VER/SHASUMS256.txt" | grep " $F\$" | sha256sum -c -
  mkdir -p /opt/node && tar -xJf "$F" -C /opt/node --strip-components=1 && rm "$F"
fi
# prlctl exec runs with umask 077: make Node readable for every user
chown -R root:root /opt/node && chmod -R a+rX /opt/node
/opt/node/bin/node --version

HOME_DIR=$(getent passwd "$USER_NAME" | cut -d: -f6)
if [ ! -x "$HOME_DIR/.cargo/bin/cargo" ]; then
  cd /tmp
  curl -fsSLo rustup-init https://static.rust-lang.org/rustup/dist/aarch64-unknown-linux-gnu/rustup-init
  echo "$(curl -fsSL https://static.rust-lang.org/rustup/dist/aarch64-unknown-linux-gnu/rustup-init.sha256 | cut -d' ' -f1)  rustup-init" | sha256sum -c -
  chmod +x rustup-init && cp rustup-init "$HOME_DIR/rustup-init" && chown "$USER_NAME" "$HOME_DIR/rustup-init"
  su - "$USER_NAME" -c "./rustup-init -y --default-toolchain stable --profile minimal -c clippy && rm ./rustup-init"
fi
su - "$USER_NAME" -c '$HOME/.cargo/bin/rustc --version'
echo SETUP-DONE
