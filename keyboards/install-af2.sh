#!/bin/sh
# Builds the AudiForm 2 versions and copies them into its plug-ins folder. Then
# press Reload Native Plug-ins in the Audio Plug-In Manager.
set -e
cd "$(dirname "$0")"
export CARGO_TARGET_DIR="$PWD/target"
cargo build --release -p tonewheel-organ-af2 -p ladder-mono-af2 -p grand-piano-af2 -p string-machine-af2 -p funk-clav-af2
case "$(uname -s)" in
    Darwin) dest="$HOME/Library/Application Support/Audiform2/plugins"; ext=dylib ;;
    *) dest="${XDG_DATA_HOME:-$HOME/.local/share}/Audiform2/plugins"; ext=so ;;
esac
mkdir -p "$dest"
for p in tonewheel_organ ladder_mono grand_piano string_machine funk_clav; do
    cp "target/release/lib${p}_af2.$ext" "$dest/"
done
echo "Installed the five keyboards in $dest"
