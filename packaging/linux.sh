#!/bin/bash
# Build every package for Linux x64: .deb, .rpm and an archive with an install
# script. Needs dpkg-dev, rpm and the libraries from the README.
# The packages work on systems with the C library of this one or a newer one.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
[ -n "${BUILT:-}" ] || cargo build --release --locked -p usbscape -p usbscape-cli
bin=${CARGO_TARGET_DIR:-target}/release
out=$PWD/setup
work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT
mkdir -p "$out"

# The files as they lie in the system.
root=$work/root
doc=$root/usr/share/doc/usbscape
install -Dm755 "$bin/usbscape" "$root/usr/bin/usbscape"
install -Dm755 "$bin/usbscape-cli" "$root/usr/bin/usbscape-cli"
strip "$root"/usr/bin/*
install -Dm644 packaging/linux/USBscape.desktop "$root/usr/share/applications/USBscape.desktop"
install -Dm644 docs/images/logo.png "$root/usr/share/icons/hicolor/256x256/apps/usbscape.png"
info=com.github.PiotrSmola.USBscape.metainfo.xml
mkdir -p "$root/usr/share/metainfo"
sed "s/{version}/$version/; s/{date}/$(date -u +%F)/" "packaging/linux/$info" > "$root/usr/share/metainfo/$info"
packaging/readme.sh "$doc" x86_64-unknown-linux-gnu
cp CHANGELOG.md "$doc/"
chmod -R u=rwX,go=rX "$root"

# Debian, Ubuntu, Mint.
deb=$work/deb
cp -r "$root" "$deb"
mkdir -p "$deb/DEBIAN" "$work/debian"
printf 'Files: *\nCopyright: Piotr Smoła\nLicense: GPL-3.0-only\n See /usr/share/common-licenses/GPL-3 and LICENSE in this folder.\n' > "$deb/usr/share/doc/usbscape/copyright"
printf 'Source: usbscape\n\nPackage: usbscape\nArchitecture: amd64\n' > "$work/debian/control"
needs=$(cd "$work" && dpkg-shlibdeps -O deb/usr/bin/usbscape deb/usr/bin/usbscape-cli 2> /dev/null | sed 's/^shlibs:Depends=//')
cat > "$deb/DEBIAN/control" <<EOF
Package: usbscape
Version: $version
Architecture: amd64
Maintainer: Piotr Smoła <piotrsmola2002@gmail.com>
Installed-Size: $(du -sk "$root" | cut -f1)
Depends: $needs, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libx11-xcb1, libxcursor1, libxi6, util-linux
Recommends: mesa-vulkan-drivers, udisks2, xdg-utils, pkexec | policykit-1
Section: utils
Priority: optional
Homepage: https://github.com/PiotrSmola/ProjektBezNazwy2
Description: See USB devices and find slow ports and cables
 USBscape draws every port, cable and device, says in plain words what runs
 slower than it could, and tests drives, cables, mice, keyboards, microphones
 and headphones.
EOF
dpkg-deb --root-owner-group -Zxz --build "$deb" "$out/USBscape-$version-linux-amd64.deb"

# Fedora, openSUSE. rpmbuild finds the libraries itself.
cat > "$work/usbscape.spec" <<EOF
Name: usbscape
Version: $version
Release: 1
Summary: See USB devices and find slow ports and cables
License: GPL-3.0-only
URL: https://github.com/PiotrSmola/ProjektBezNazwy2
Requires: util-linux
Recommends: vulkan-loader, mesa-vulkan-drivers, udisks2, xdg-utils, libxkbcommon-x11, polkit
%description
USBscape draws every port, cable and device, says in plain words what runs
slower than it could, and tests drives, cables, mice, keyboards, microphones
and headphones.
%install
cp -r $root/. %{buildroot}/
%files
/usr/bin/usbscape
/usr/bin/usbscape-cli
/usr/share/applications/USBscape.desktop
/usr/share/icons/hicolor/256x256/apps/usbscape.png
/usr/share/metainfo/$info
%doc /usr/share/doc/usbscape
EOF
rpmbuild -bb --quiet --define "_topdir $work/rpm" --define "_build_id_links none" --target x86_64 "$work/usbscape.spec"
cp "$work"/rpm/RPMS/x86_64/*.rpm "$out/USBscape-$version-linux-x86_64.rpm"

# Everything else.
tar=$work/USBscape-$version
packaging/readme.sh "$tar" x86_64-unknown-linux-gnu
cp "$root"/usr/bin/* CHANGELOG.md packaging/linux/{USBscape.desktop,install.sh,uninstall.sh} "$tar/"
cp docs/images/logo.png "$tar/usbscape.png"
chmod 755 "$tar"/*.sh
tar -C "$work" --owner=0 --group=0 -czf "$out/USBscape-$version-linux-x64.tar.gz" "USBscape-$version"
(cd "$out" && sha256sum USBscape-"$version"-linux-*)
