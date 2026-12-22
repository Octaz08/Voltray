#!/bin/sh
# Builds the Windows exe handed out to people: cross-compiled, with the build
# machine's folders (home, repository, cargo registry) taken out of the exe,
# then points its PE header at `_load_config_used` (DLLs from System32 only).
# Usage: scripts/build_release.sh   (from anywhere; prints the exe's SHA-256)
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root/app"
cargo_home=${CARGO_HOME:-$HOME/.cargo}
rustup_home=${RUSTUP_HOME:-$HOME/.rustup}
# When several match, rustc applies the last one: most specific last.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=home --remap-path-prefix=$root=voltray --remap-path-prefix=$rustup_home=rustup --remap-path-prefix=$cargo_home=cargo"
cargo build --release --target x86_64-pc-windows-gnu
exe=target/x86_64-pc-windows-gnu/release/voltray.exe
python3 "$root/scripts/pe_load_config.py" "$exe"
python3 "$root/scripts/pe_load_config.py" --check "$exe"
if strings "$exe" | grep -q -e "$HOME" -e "$root"; then
    echo "build folders still in the exe:" >&2
    strings "$exe" | grep -e "$HOME" -e "$root" | head >&2
    exit 1
fi
sha256sum "$exe"
