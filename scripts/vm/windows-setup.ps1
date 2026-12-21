# Build tools for the Rust + Tauri edition in a Windows 11 ARM64 VM (Parallels).
# Run as administrator (prlctl exec runs as SYSTEM; it does not see the user's Z: drive, so copy this file to
# C:\Users\Public\reclone-setup first). Official sources only; Node is checked against SHASUMS256.
#   1. Visual Studio 2022 Build Tools: C++ tools for ARM64 + x64 and the Windows 11 SDK (Microsoft, aka.ms)
#   2. Node.js LTS (nodejs.org, zip into C:\tools\node)
# Rust is installed per user by windows-rust.ps1 (rustup keeps it in the user's profile).
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$work = 'C:\tools\setup'
New-Item -ItemType Directory -Force -Path $work | Out-Null
Start-Transcript -Path "$work\setup.log" -Append

# ---- Node.js LTS ----
$nodeVer = 'v26.15.1'
$nodeZip = "node-$nodeVer-win-arm64.zip"
if (-not (Test-Path 'C:\tools\node\node.exe')) {
  Invoke-WebRequest "https://nodejs.org/dist/$nodeVer/$nodeZip" -OutFile "$work\$nodeZip"
  $sums = (Invoke-WebRequest "https://nodejs.org/dist/$nodeVer/SHASUMS256.txt" -UseBasicParsing).Content
  if ($sums -is [byte[]]) { $sums = [Text.Encoding]::ASCII.GetString($sums) }
  $expected = ($sums -split "`n" | Where-Object { $_ -match " $([regex]::Escape($nodeZip))$" }) -split '\s+' | Select-Object -First 1
  $actual = (Get-FileHash "$work\$nodeZip" -Algorithm SHA256).Hash.ToLower()
  if ($actual -ne $expected) { throw "Node checksum mismatch" }
  Expand-Archive "$work\$nodeZip" -DestinationPath $work -Force
  Move-Item "$work\node-$nodeVer-win-arm64" 'C:\tools\node'
  Write-Output "node ok"
}

# ---- Visual Studio Build Tools (C++ for ARM64 and x64, Windows SDK) ----
if (-not (Test-Path 'C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Tools\MSVC')) {
  Invoke-WebRequest 'https://aka.ms/vs/17/release/vs_BuildTools.exe' -OutFile "$work\vs_BuildTools.exe"
  $sig = Get-AuthenticodeSignature "$work\vs_BuildTools.exe"
  if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch 'Microsoft Corporation') { throw "VS installer signature is not a valid Microsoft signature" }
  $p = Start-Process "$work\vs_BuildTools.exe" -Wait -PassThru -ArgumentList @(
    '--quiet', '--wait', '--norestart', '--nocache',
    '--add', 'Microsoft.VisualStudio.Workload.VCTools',
    '--add', 'Microsoft.VisualStudio.Component.VC.Tools.ARM64',
    '--add', 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64',
    '--add', 'Microsoft.VisualStudio.Component.Windows11SDK.26100'
  )
  Write-Output "vs_BuildTools exit code: $($p.ExitCode)"
}
# ---- Clang (ring and aws-lc, the TLS crypto libraries, need it to build for Windows on ARM64) ----
# The Visual Studio Clang component is not offered on ARM64, so the official LLVM installer is used (GitHub release,
# sha256 from the release's own asset digest).
$llvmVer = '23.1.8'
$llvmSha = '08098714c6cde071a01fd1b92b57fcd17bee3303d98fa7067595989f65606b0f'
if (-not (Test-Path 'C:\Program Files\LLVM\bin\clang.exe')) {
  $msi = "$work\LLVM-$llvmVer-woa64.msi"
  Invoke-WebRequest "https://github.com/llvm/llvm-project/releases/download/llvmorg-$llvmVer/LLVM-$llvmVer-woa64.msi" -OutFile $msi
  if ((Get-FileHash $msi -Algorithm SHA256).Hash.ToLower() -ne $llvmSha) { throw "LLVM checksum mismatch" }
  $p = Start-Process msiexec.exe -Wait -PassThru -ArgumentList @('/i', $msi, '/qn', '/norestart')
  Write-Output "LLVM install exit code: $($p.ExitCode)"
}
Write-Output "SETUP-DONE"
Stop-Transcript
