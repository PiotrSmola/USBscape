#!/bin/bash
# Build the Windows program and its installer on Linux, without GitHub Actions.
# Needs mingw-w64, the Rust target x86_64-pc-windows-gnu, 64 and 32-bit wine and
# Inno Setup 6 in wine. ISCC is the command that runs its compiler.
#   ISCC="wine C:/Inno/ISCC.exe" packaging/windows-cross.sh
set -euo pipefail
cd "$(dirname "$0")/.."
target=x86_64-pc-windows-gnu
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc-posix
cargo build --release --locked --target $target --target-dir target/winrel -p usbscape -p usbscape-cli
rm -rf dist
mkdir -p dist setup
cp "target/winrel/$target/release/usbscape.exe" dist/USBscape.exe
cp "target/winrel/$target/release/usbscape-cli.exe" dist/
packaging/readme.sh dist x86_64-pc-windows-msvc
cp CHANGELOG.md dist/
${ISCC:?command that runs ISCC.exe} "/DVersion=$version" installer/USBscape.iss
(cd setup && sha256sum "USBscape-Setup-$version-x64.exe" | tee SHA256SUMS)
