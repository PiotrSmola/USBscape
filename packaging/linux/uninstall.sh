#!/bin/sh
# Remove what install.sh installed. Settings and history stay in
# ~/.local/share/USBscape.
set -eu
data=${XDG_DATA_HOME:-${HOME:?}/.local/share}
app=$data/usbscape-app
for name in usbscape usbscape-cli; do
  link=${HOME:?}/.local/bin/$name
  if [ "$(readlink "$link" || true)" = "$app/$name" ]; then
    unlink "$link"
  fi
done
rm -f "${XDG_CONFIG_HOME:-${HOME:?}/.config}/autostart/USBscape.desktop"
rm -f "${data:?}/applications/USBscape.desktop" "${data:?}/icons/hicolor/256x256/apps/usbscape.png"
for file in usbscape usbscape-cli README.txt CZYTAJ.txt LICENSE OFL.txt THIRD-PARTY.txt CHANGELOG.md uninstall.sh; do
  rm -f "${app:?}/${file:?}"
done
rmdir "$app" 2> /dev/null || true
echo "USBscape was removed. / USBscape został usunięty."
