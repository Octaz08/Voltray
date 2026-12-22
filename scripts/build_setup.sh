#!/bin/sh
# Builds the one setup that never changes (setup/): it downloads the latest
# version's setup from GitHub, checks its SHA-256 and runs it silently.
# Same care as build_release.sh: no build folders in the exe, DLLs from System32 only.
# Upload dist/VoltraySetup.exe to every release, next to VoltraySetup-<version>.exe,
# so releases/latest/download/VoltraySetup.exe always works.
# Usage: scripts/build_setup.sh   -> dist/VoltraySetup.exe, and its SHA-256
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root/setup"
cargo_home=${CARGO_HOME:-$HOME/.cargo}
rustup_home=${RUSTUP_HOME:-$HOME/.rustup}
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=home --remap-path-prefix=$root=voltray --remap-path-prefix=$rustup_home=rustup --remap-path-prefix=$cargo_home=cargo"
cargo build --release --target x86_64-pc-windows-gnu
exe=target/x86_64-pc-windows-gnu/release/VoltraySetup.exe
python3 "$root/scripts/pe_load_config.py" "$exe"
python3 "$root/scripts/pe_load_config.py" --check "$exe"
if strings "$exe" | grep -q -e "$HOME" -e "$root"; then
    echo "build folders still in the exe:" >&2
    strings "$exe" | grep -e "$HOME" -e "$root" | head >&2
    exit 1
fi
mkdir -p "$root/dist"
cp "$exe" "$root/dist/VoltraySetup.exe"
sha256sum "$root/dist/VoltraySetup.exe"
