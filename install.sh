#!/bin/sh
# Builds the plug-ins in this workspace and copies them, with their presets,
# into AudiForm 2's plug-ins folder. Then press Reload Native Plug-ins in the
# Audio Plug-In Manager (or wait: AudiForm 2 reloads changed plug-ins while
# nothing plays).
set -e
cd "$(dirname "$0")"
export CARGO_TARGET_DIR="$PWD/target"
cargo build --release -p cutroom -p ambit -p descant

case "$(uname -s)" in
    Darwin) dest="$HOME/Library/Application Support/Audiform2/plugins"; ext=dylib; pre=lib ;;
    MINGW*|MSYS*|CYGWIN*) dest="$APPDATA/Audiform2/plugins"; ext=dll; pre= ;;
    *) dest="${XDG_DATA_HOME:-$HOME/.local/share}/Audiform2/plugins"; ext=so; pre=lib ;;
esac
for p in cutroom ambit descant; do
    mkdir -p "$dest/presets/com.b1g-b8lls.$p"
    cp "target/release/${pre}$p.$ext" "$dest/"
    cp $p/presets/*.af2preset "$dest/presets/com.b1g-b8lls.$p/"
done
echo "Installed Cutroom, Ambit and Descant, with their presets, in $dest"
