# Builds the AudiForm 2 versions and copies them into its plug-ins folder. Then
# press Reload Native Plug-ins in the Audio Plug-In Manager.
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot
$env:CARGO_TARGET_DIR = "$PSScriptRoot\target"
cargo build --release -p tonewheel-organ-af2 -p ladder-mono-af2 -p grand-piano-af2 -p string-machine-af2 -p funk-clav-af2
if ($LASTEXITCODE -ne 0) { throw "The build failed." }
$dest = Join-Path $env:APPDATA "Audiform2\plugins"
New-Item -ItemType Directory -Force -Path $dest | Out-Null
foreach ($p in "tonewheel_organ", "ladder_mono", "grand_piano", "string_machine", "funk_clav") {
    Copy-Item "target\release\${p}_af2.dll" $dest
}
Write-Host "Installed the five keyboards in $dest"
