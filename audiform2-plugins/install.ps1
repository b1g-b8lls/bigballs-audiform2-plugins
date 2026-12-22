# Builds Cutroom and Ambit and copies them, with their presets, into AudiForm 2's plug-ins
# folder on Windows. Then press Reload Native Plug-ins in the Audio Plug-In Manager.
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot
$env:CARGO_TARGET_DIR = "$PSScriptRoot\target"
cargo build --release -p cutroom -p ambit
$dest = Join-Path $env:APPDATA "Audiform2\plugins"
foreach ($p in @("cutroom", "ambit")) {
    $presets = Join-Path $dest "presets\com.b1g-b8lls.$p"
    New-Item -ItemType Directory -Force -Path $presets | Out-Null
    Copy-Item "target\release\$p.dll" $dest
    Copy-Item "$p\presets\*.af2preset" $presets
}
Write-Host "Installed Cutroom and Ambit, with their presets, in $dest"
