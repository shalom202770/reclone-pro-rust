# Build and check the Rust + Tauri edition inside the Windows ARM64 VM, in a local copy (the Mac's node_modules and
# target folders are for macOS). Run as the desktop user (prlctl exec --current-user).
$ErrorActionPreference = 'Continue'
$src = 'Z:\Documents\reclone-pro-rust'
$dst = "$env:USERPROFILE\reclone-build"
$env:PATH = "C:\tools\node;$env:USERPROFILE\.cargo\bin;C:\Program Files\LLVM\bin;$env:PATH"
robocopy $src $dst /MIR /NFL /NDL /NJH /NJS /NP /XD node_modules target dist dist-electron test-results .git qa-baseline qa-tauri | Out-Null
Set-Location $dst
$env:ELECTRON_SKIP_BINARY_DOWNLOAD = '1'
$env:PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD = '1'
npm ci --no-audit --no-fund --loglevel=error
npm run build:vite --silent
Set-Location "$dst\src-tauri"
cargo build 2>&1 | Select-Object -Last 5
Write-Output "== clippy"
cargo clippy --all-targets -- -D warnings 2>&1 | Select-Object -Last 15
Write-Output "== test"
cargo test 2>&1 | Select-String -Pattern 'test result|FAILED|panicked|error' | Select-Object -First 10
Write-Output "BUILD-DONE"
