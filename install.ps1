# Builds Cutroom, Ambit and Descant and copies them, with their presets, into AudiForm 2's plug-ins
# folder on Windows. Then press Reload Native Plug-ins in the Audio Plug-In Manager.
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot
$env:CARGO_TARGET_DIR = "$PSScriptRoot\target"
cargo build --release -p cutroom -p ambit -p descant
$dest = Join-Path $env:APPDATA "Audiform2\plugins"
foreach ($p in @("cutroom", "ambit", "descant")) {
    $presets = Join-Path $dest "presets\com.b1g-b8lls.$p"
    New-Item -ItemType Directory -Force -Path $presets | Out-Null
    Copy-Item "target\release\$p.dll" $dest
    Copy-Item "$p\presets\*.af2preset" $presets
}
Write-Host "Installed Cutroom, Ambit and Descant, with their presets, in $dest"
