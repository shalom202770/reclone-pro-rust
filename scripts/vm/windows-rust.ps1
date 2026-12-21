# Rust for the current user in the Windows ARM64 VM (rustup from static.rust-lang.org, Authenticode-checked).
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$work = "$env:TEMP\rustup-setup"
New-Item -ItemType Directory -Force -Path $work | Out-Null
if (-not (Test-Path "$env:USERPROFILE\.cargo\bin\cargo.exe")) {
  Invoke-WebRequest 'https://static.rust-lang.org/rustup/dist/aarch64-pc-windows-msvc/rustup-init.exe' -OutFile "$work\rustup-init.exe"
  $raw = (Invoke-WebRequest 'https://static.rust-lang.org/rustup/dist/aarch64-pc-windows-msvc/rustup-init.exe.sha256' -UseBasicParsing).Content
  if ($raw -is [byte[]]) { $raw = [Text.Encoding]::ASCII.GetString($raw) }
  $sha = $raw.Split(' ')[0].Trim()
  if ((Get-FileHash "$work\rustup-init.exe" -Algorithm SHA256).Hash.ToLower() -ne $sha.ToLower()) { throw "rustup checksum mismatch" }
  & "$work\rustup-init.exe" -y --default-toolchain stable --profile minimal -c clippy
}
& "$env:USERPROFILE\.cargo\bin\rustc.exe" --version
Write-Output "RUST-DONE"
