# Run one self-test (src-tauri/selftest/<name>.js) in the Windows VM's desktop session against the VM's own sandbox.
# Usage (as the desktop user): windows-selftest.ps1 downloads|phase-b|phase-c
param([string]$Name)
$ErrorActionPreference = 'Continue'
$b = "$env:USERPROFILE\reclone-build"
$log = "$env:USERPROFILE\selftest-$Name.log"
$env:PATH = "C:\tools\node;$env:USERPROFILE\.cargo\bin;C:\Program Files\LLVM\bin;$env:PATH"
$env:RCLONE_CONFIG = 'C:\tmp\reclone-qa-sandbox\rclone.conf'
$env:RECLONE_DATA_DIR = "$env:USERPROFILE\reclone-data"
$env:RECLONE_SELFTEST = "$b\src-tauri\selftest\$Name.js"
if ($Name -eq 'phase-b') { $env:RCLONE_DISABLE = 'Copy' } else { Remove-Item Env:RCLONE_DISABLE -ErrorAction SilentlyContinue }
robocopy 'Z:\Documents\reclone-pro-rust\src-tauri\selftest' "$b\src-tauri\selftest" /E /NFL /NDL /NJH /NJS /NP | Out-Null
New-Item -ItemType Directory -Force $env:RECLONE_DATA_DIR | Out-Null
Set-Location $b
Remove-Item $log -ErrorAction SilentlyContinue
$p = Start-Process cmd.exe -ArgumentList "/c npm run tauri:dev > `"$log`" 2>&1" -WindowStyle Hidden -PassThru
for ($i = 0; $i -lt 400; $i++) {
  Start-Sleep -Seconds 2
  if ((Test-Path $log) -and (Select-String -Path $log -Pattern 'selftest DONE|refusing|panicked' -Quiet)) { break }
}
Select-String -Path $log -Pattern 'selftest' | ForEach-Object { $_.Line }
# stop only what this run started: the app, its vite dev server and the sandbox engine
Get-Process reclone-pro-rust -ErrorAction SilentlyContinue | Stop-Process -Force
Get-CimInstance Win32_Process | Where-Object { $_.CommandLine -match 'reclone-build' -and $_.Name -match 'node|cmd' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
Start-Sleep -Seconds 2
Get-CimInstance Win32_Process | Where-Object { $_.CommandLine -match 'rcd' -and $_.CommandLine -match 'reclone-qa-sandbox' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
Write-Output 'RUN-DONE'
