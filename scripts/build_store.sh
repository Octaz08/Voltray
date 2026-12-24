#!/bin/sh
# Prepares Voltray's package for the Microsoft Store in dist/store/layout: the
# same exe as everywhere else, the manifest and the pictures. Then, on
# Windows, scripts/pack_store.ps1 makes the .msix out of it (Microsoft's
# makepri and makeappx don't run elsewhere). Needs Python with PIL.
# Who publishes it comes from Partner Center (Product identity):
#   STORE_NAME, STORE_PUBLISHER ("CN=…") and STORE_PUBLISHER_NAME.
# Without them it's a test package, which only installs in developer mode.
# EXE: an exe that's already built (else scripts/build_release.sh makes it).
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
name=${STORE_NAME:-VoltrayTest}
publisher=${STORE_PUBLISHER:-CN=VoltrayTest}
publisher_name=${STORE_PUBLISHER_NAME:-Voltray test}
display=${STORE_DISPLAY_NAME:-Voltray}

if [ -z "${EXE:-}" ]; then
    "$root/scripts/build_release.sh"
    EXE="$root/app/target/x86_64-pc-windows-gnu/release/voltray.exe"
fi
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/app/Cargo.toml" | head -1)
# The Store wants four numbers, the first not 0 and the last 0: 0.20.1 is
# 1.20.1.0 there, 1.0.0 will be 2.0.0.0. The app itself says its own version.
package_version=${STORE_VERSION:-$((${version%%.*} + 1)).${version#*.}.0}

out="$root/dist/store"
rm -rf "$out"
mkdir -p "$out/layout"
python3 "$root/store/images.py" "$out/layout/Images"
sed -e '/^<!--.*-->$/d' \
    -e "s|@NAME@|$name|" -e "s|@PUBLISHER@|$publisher|" -e "s|@VERSION@|$package_version|" \
    -e "s|@PUBLISHER_NAME@|$publisher_name|" -e "s|@DISPLAY_NAME@|$display|" \
    "$root/store/AppxManifest.xml" >"$out/layout/AppxManifest.xml"
if grep -n '@[A-Z_]*@' "$out/layout/AppxManifest.xml"; then exit 1; fi
cp "$EXE" "$out/layout/voltray.exe"
cp "$root/LICENSE" "$out/layout/LICENSE.txt"
cp "$root/store/priconfig.xml" "$root/scripts/pack_store.ps1" "$out/"
echo "dist/store/layout: $name $package_version"
