#!/bin/sh
# Builds the setup wizard people download: the release exe (build_release.sh),
# wrapped in a per-user NSIS installer. Needs makensis (apt install nsis) and Pillow.
# Usage: scripts/build_installer.sh   -> dist/VoltraySetup-<version>.exe, and its SHA-256
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/app/Cargo.toml" | head -n 1)
"$root/scripts/build_release.sh"
python3 "$root/scripts/make_installer_art.py" "$root/installer/welcome.bmp"
mkdir -p "$root/dist"
out="$root/dist/VoltraySetup-$version.exe"
makensis -V2 -DVERSION="$version" \
    -DEXE="$root/app/target/x86_64-pc-windows-gnu/release/voltray.exe" \
    -DOUT="$out" "$root/installer/voltray.nsi"
sha256sum "$out"
