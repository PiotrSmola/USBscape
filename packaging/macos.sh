#!/bin/bash
# macos.sh ARM_FOLDER INTEL_FOLDER: make USBscape.app for both processors from
# the finished programs, and an installer that shows the readme and the licence.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT
mkdir -p setup "$work/payload"
app=$work/payload/USBscape.app
root=$app/Contents
mkdir -p "$root/MacOS" "$root/Resources"
cp packaging/Info.plist "$root/"
plutil -replace CFBundleShortVersionString -string "$version" "$root/Info.plist"
plutil -replace CFBundleVersion -string "$version" "$root/Info.plist"
for name in usbscape usbscape-cli; do
  lipo -create "$1/$name" "$2/$name" -output "$root/MacOS/$name"
  lipo "$root/MacOS/$name" -verify_arch arm64 x86_64
done
packaging/readme.sh "$root/Resources" aarch64-apple-darwin
cp CHANGELOG.md "$root/Resources/"
# The icon in every size that the Finder shows.
set="$work/usbscape.iconset"
mkdir "$set"
cp docs/images/logo.png "$work/icon.png"
for size in 16 32 128 256; do
  sips -z $size $size "$work/icon.png" --out "$set/icon_${size}x$size.png" > /dev/null
done
sips -z 32 32 "$work/icon.png" --out "$set/icon_16x16@2x.png" > /dev/null
sips -z 64 64 "$work/icon.png" --out "$set/icon_32x32@2x.png" > /dev/null
sips -z 256 256 "$work/icon.png" --out "$set/icon_128x128@2x.png" > /dev/null
iconutil -c icns "$set" -o "$root/Resources/usbscape.icns"
codesign --force --sign - "$root/MacOS/usbscape-cli"
codesign --force --sign - "$app"
codesign --verify --strict "$app"

mkdir -p "$work/res/en.lproj" "$work/res/pl.lproj"
# Without this the installer would update a copy that lies elsewhere.
pkgbuild --analyze --root "$work/payload" "$work/parts.plist" > /dev/null
plutil -replace 0.BundleIsRelocatable -bool NO "$work/parts.plist"
pkgbuild --root "$work/payload" --component-plist "$work/parts.plist" --install-location /Applications \
  --identifier com.github.PiotrSmola.USBscape --version "$version" "$work/USBscape-app.pkg"
for lang in en pl; do cp LICENSE "$work/res/$lang.lproj/LICENSE.txt"; done
cp "$root/Resources/README.txt" "$work/res/en.lproj/README.txt"
cp "$root/Resources/CZYTAJ.txt" "$work/res/pl.lproj/README.txt"
productbuild --distribution packaging/macos/distribution.xml --resources "$work/res" \
  --package-path "$work" "setup/USBscape-$version-macOS.pkg"
ditto -c -k --keepParent "$app" "setup/USBscape-$version-macOS.zip"
(cd setup && shasum -a 256 USBscape-"$version"-macOS.*)
