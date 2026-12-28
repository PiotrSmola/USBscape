#!/bin/sh
# Install USBscape for the current user, or update it. No administrator rights
# are needed. uninstall.sh takes it away again.
set -eu
cd "$(dirname "$0")"
data=${XDG_DATA_HOME:-${HOME:?}/.local/share}
bin=${HOME:?}/.local/bin
app=$data/usbscape-app
mkdir -p "$app" "$bin" "$data/applications" "$data/icons/hicolor/256x256/apps"
# A running copy keeps its old file, the next start uses the new one.
for file in usbscape usbscape-cli README.txt CZYTAJ.txt LICENSE OFL.txt THIRD-PARTY.txt CHANGELOG.md uninstall.sh; do
  cp "$file" "$app/$file.new"
  mv -f "$app/$file.new" "$app/$file"
done
ln -sf "$app/usbscape" "$bin/usbscape"
ln -sf "$app/usbscape-cli" "$bin/usbscape-cli"
cp usbscape.png "$data/icons/hicolor/256x256/apps/usbscape.png"
sed "s|^Exec=.*|Exec=\"$app/usbscape\"|" USBscape.desktop > "$data/applications/USBscape.desktop"
if command -v update-desktop-database > /dev/null; then
  update-desktop-database "$data/applications" || true
fi
echo "USBscape is in the list of programs. / USBscape jest na liście programów."
