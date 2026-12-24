#!/bin/bash
# readme.sh FOLDER TARGET: put the readme for users, in both languages, and the
# licences of what is built for this target there. Notepad needs the mark at the
# start to read Polish letters.
set -euo pipefail
to=$(mkdir -p "$1" && cd "$1" && pwd)
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
for file in README CZYTAJ; do
  { printf '\xef\xbb\xbf'; sed "s/{version}/$version/" "packaging/readme/$file.txt"; } > "$to/$file.txt"
done
cp LICENSE app/assets/OFL.txt "$to/"
for python in python3 python; do "$python" -c "" 2>/dev/null && break; done
"$python" packaging/licences.py "$2" "$to/THIRD-PARTY.txt"
