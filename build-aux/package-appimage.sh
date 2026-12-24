#!/usr/bin/env bash
# Pack an already built Constellation binary into an x86_64 AppImage.
#
#   cargo build --profile dist --locked
#   build-aux/package-appimage.sh [version]
#
# Requires rsvg-convert (librsvg2-bin) and linuxdeploy (set LINUXDEPLOY or
# place linuxdeploy-x86_64.AppImage in PATH).
set -Eeuo pipefail

root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
cd -- "$root"

app_id=app.akergez.Constellation
binary=${CONSTELLATION_BINARY:-target/${CONSTELLATION_PROFILE:-dist}/constellation}
arch=$(uname -m)
version=${1:-$(sed -n '/^\[package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)}

[[ -x $binary ]] || { echo "$binary is not built" >&2; exit 1; }
command -v rsvg-convert >/dev/null || { echo "rsvg-convert is required" >&2; exit 1; }

linuxdeploy=${LINUXDEPLOY:-linuxdeploy}
command -v "$linuxdeploy" >/dev/null || [[ -x $linuxdeploy ]] \
  || { echo "linuxdeploy is required (set LINUXDEPLOY=/path/to/linuxdeploy-x86_64.AppImage)" >&2; exit 1; }

stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
appdir=$stage/AppDir

# Render a 256x256 PNG icon from the vector icon for AppImage launchers.
icon_png="$stage/$app_id.png"
rsvg-convert -w 256 -h 256 "data/icons/hicolor/scalable/apps/$app_id.svg" -o "$icon_png"

# Install extra desktop metadata and vector icons into AppDir.
install -Dm644 "data/$app_id.metainfo.xml" \
  "$appdir/usr/share/metainfo/$app_id.metainfo.xml"
install -Dm644 "data/icons/hicolor/scalable/apps/$app_id.svg" \
  "$appdir/usr/share/icons/hicolor/scalable/apps/$app_id.svg"
install -Dm644 "data/icons/hicolor/symbolic/apps/$app_id-symbolic.svg" \
  "$appdir/usr/share/icons/hicolor/symbolic/apps/$app_id-symbolic.svg"
install -Dm644 LICENSE "$appdir/usr/share/licenses/constellation/LICENSE"

mkdir -p dist
out="constellation-${version}-linux-${arch}.AppImage"
out_abs="$root/dist/$out"

# NO_STRIP avoids failures on newer .relr.dyn binaries (dist profile already strips).
APPIMAGE_EXTRACT_AND_RUN=1 \
ARCH="$arch" \
NO_STRIP=true \
OUTPUT="$out_abs" \
LDAI_OUTPUT="$out_abs" \
  "$linuxdeploy" \
  --appdir "$appdir" \
  --executable "$binary" \
  --desktop-file "data/$app_id.desktop" \
  --icon-file "$icon_png" \
  --output appimage

[[ -f $out_abs ]] || { echo "linuxdeploy did not produce $out_abs" >&2; exit 1; }
chmod +x "$out_abs"
(cd dist && sha256sum "$out" > "$out.sha256")

echo "dist/$out"
