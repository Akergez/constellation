#!/usr/bin/env bash
# Pack an already built Constellation binary into an RPM package for x86_64.
#
#   cargo build --profile dist --locked
#   build-aux/package-rpm.sh [version]
#
# Intended to run on Fedora (or in a Fedora container) so rpmbuild records
# native ELF dependencies against Fedora's libavcodec/Wayland/fontconfig SONAMEs.
set -Eeuo pipefail

root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
cd -- "$root"

app_id=app.akergez.Constellation
binary=${CONSTELLATION_BINARY:-target/${CONSTELLATION_PROFILE:-dist}/constellation}
arch=$(uname -m)
version=${1:-$(sed -n '/^\[package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)}

[[ -x $binary ]] || { echo "$binary is not built" >&2; exit 1; }
command -v rpmbuild >/dev/null || { echo "rpmbuild is required" >&2; exit 1; }

topdir=$(mktemp -d)
trap 'rm -rf -- "$topdir"' EXIT
mkdir -p "$topdir"/{BUILD,BUILDROOT,RPMS,SOURCES,SPECS,SRPMS}

bin_abs=$(realpath "$binary")

cat > "$topdir/SPECS/constellation.spec" <<SPEC
%global debug_package %{nil}

Name:           constellation
Version:        ${version}
Release:        1
Summary:        Ambient LED strip backlight for Linux screens via Luch KMS and Skydimo
License:        GPL-3.0-only
URL:            https://github.com/Akergez/constellation

%description
Constellation captures the screen through Luch KMS, samples edge colors for
each side of the display, smooths transitions, and drives Skydimo USB LED
strips directly without HyperHDR.

%install
install -Dm755 "${bin_abs}" "%{buildroot}%{_bindir}/constellation"
install -Dm644 "${root}/data/${app_id}.desktop" \
  "%{buildroot}%{_datadir}/applications/${app_id}.desktop"
install -Dm644 "${root}/data/${app_id}.metainfo.xml" \
  "%{buildroot}%{_datadir}/metainfo/${app_id}.metainfo.xml"
install -Dm644 "${root}/data/icons/hicolor/scalable/apps/${app_id}.svg" \
  "%{buildroot}%{_datadir}/icons/hicolor/scalable/apps/${app_id}.svg"
install -Dm644 "${root}/data/icons/hicolor/symbolic/apps/${app_id}-symbolic.svg" \
  "%{buildroot}%{_datadir}/icons/hicolor/symbolic/apps/${app_id}-symbolic.svg"
install -Dm644 "${root}/LICENSE" \
  "%{buildroot}%{_licensedir}/constellation/LICENSE"

%files
%license %{_licensedir}/constellation/LICENSE
%{_bindir}/constellation
%{_datadir}/applications/${app_id}.desktop
%{_datadir}/metainfo/${app_id}.metainfo.xml
%{_datadir}/icons/hicolor/scalable/apps/${app_id}.svg
%{_datadir}/icons/hicolor/symbolic/apps/${app_id}-symbolic.svg
SPEC

rpmbuild --define "_topdir $topdir" -bb "$topdir/SPECS/constellation.spec"

rpm_file=$(find "$topdir/RPMS" -name "*.rpm" -print -quit)
[[ -f $rpm_file ]] || { echo "rpmbuild produced no rpm" >&2; exit 1; }

out="constellation-${version}-1.${arch}.rpm"
mkdir -p dist
cp "$rpm_file" "dist/$out"
(cd dist && sha256sum "$out" > "$out.sha256")

echo "dist/$out"
