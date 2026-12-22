# USBscape

Map USB connections, find devices that run slower than they can, learn which port or cable is to blame, and measure storage speed. USBscape is a native Rust desktop application with an English and Polish interface. It runs locally without a WebView, telemetry, or a custom driver.

**Preview build.** Back up valuable files before testing a drive. A defective or counterfeit device can corrupt existing data even when the program writes only new files.

## Download a test build

Open **Actions** in this repository. Select the most recent successful run for your branch and download the relevant item under **Artifacts**. GitHub requires an account with access to the repository. Artifacts expire after 30 days.

| Workflow | Artifact | How to run |
| --- | --- | --- |
| [Windows](https://github.com/PiotrSmola/ProjektBezNazwy2/actions/workflows/windows.yml) | `USBscape-Windows-x64` | Extract and run `USBscape.exe` on Windows 10 or 11 x64. |
| Windows | `USBscape-Setup-Windows-x64` | Extract and run the per-user installer. It adds a Start menu shortcut. |
| [Linux and macOS](https://github.com/PiotrSmola/ProjektBezNazwy2/actions/workflows/ports.yml) | `USBscape-Linux-x64` | Extract the inner `.tar.gz` and run `./USBscape/usbscape` from a graphical session. |
| Linux and macOS | `USBscape-macOS-universal` | Extract the inner ZIP and move `USBscape.app` to Applications. The bundle contains Apple Silicon and Intel executables. |

The Windows binaries are unsigned. The macOS app has a local ad hoc signature and has not been notarized. SmartScreen or Gatekeeper may warn about these builds. Verify the source and compare the SHA-256 digest with `SHA256SUMS` before running. For example, in the extracted Windows folder run `Get-FileHash .\USBscape.exe -Algorithm SHA256` in PowerShell.

## First run

To look around without your own devices, run `.\USBscape.exe --demo` in PowerShell from the extracted folder. Everything works on sample data, including a simulated speed test. No drive is touched and nothing is saved.

![Map of the demo USB tree with a slow flash drive and the port to move it to](docs/usbscape-map-pl.png)

- **Map.** A cable is as thick as what the device can do and filled as far as the link really goes. Its colour is the link speed, orange means slower than it could be. Scroll to zoom, drag to move, double-click to fit. **Ctrl+F** searches. The toolbar below the map has filters, a 2× lens and **Every port and detail**, which adds identifiers and built-in devices.
- **Port assistant.** With nothing selected, the pane on the right lists what to move, swap or power differently across the whole computer.
- **Speed test.** A verdict, the numbers, a chart and the same drive in other ports. Save a result as PNG or CSV in `Pictures/USBscape`.
- **Compare cables.** Under **Speed test**. Measure a drive, swap the cable, keep the port and measure again.
- **Connections.** Under **History**. Every connect, disconnect and speed change, with a timeline and a warning after repeated dropouts. Changes are recorded only while USBscape runs.
- **Eject.** If a drive is busy, USBscape names the programs that hold its files. On Windows it can miss programs of other users.

On Windows the app also lives in the tray. Click the icon or press **Win+Shift+U** for the panel, right-click for the menu. Closing the window leaves the icon, **Quit** ends the program. On Linux and macOS there is only the window, and closing it exits. Autostart, notifications and raw reads are Windows-only.

![Tray panel over a colourful desktop](docs/usbscape-panel-pl.png)

**Glass.** On Windows 10 version 2004 and later the desktop shines through the panel, notifications and the full window, live and refracted at the edges. The first start asks how clear it should be. Change it with **Settings → Transparency**, where 0% is solid. While the window is transparent, recordings and screen sharing leave it out. Print Screen and Win+Shift+S still catch it. On battery or a slow GPU the glass turns to a frosted version, without a GPU to solid panels. On Linux and macOS only the panes inside the window are glass.

## Storage tests

Use **Speed test**, choose a mounted USB volume and a profile, then review the confirmation. Plugging in a drive never starts a test. Test files are created exclusively under a unique `USBscape-test-*` directory on the selected volume. Cleanup runs on success, error or cancellation. An abrupt disconnection or crash can leave an empty directory.

![Result of an endurance test with the moment the drive slows down](docs/usbscape-test-pl.png)

| Profile | Workload |
| --- | --- |
| Quick | 256 MiB file, sequential 1 MiB reads and writes at Q8 |
| Standard | 1 GiB file, sequential 1 MiB Q8/Q1 and random 4 KiB Q32/Q1 reads and writes |
| Endurance | Continuous writes up to half of available space or 20 minutes |
| Verify capacity | Fill most available space with session-tagged, numbered blocks, then verify every block and its CRC |
| Raw read | Windows only, elevated and typed name confirmation required. Read the first 256 MiB of the physical disk. No raw writes. |

Quick and Standard prefill the file, discard a read warm-up and report the median of three passes, with minimum, maximum and IOPS. Random passes are limited to five seconds each. Writes across all passes exceed the temporary file size. Capacity verification leaves a reserve of 1% of available space, bounded to 64 MiB–1 GiB, and checks only the tested region. A passing result cannot certify the entire drive. Use a disposable empty drive for this test.

Windows uses overlapped unbuffered I/O, write-through and an IO completion port. Linux uses direct, synchronous file I/O. macOS requests uncached, synchronous I/O. The Unix implementations use parallel positioned I/O workers. Filesystems that reject uncached I/O can return an error. Read and write speeds use decimal MB/s. Grades compare sequential speed to a practical link-speed reference, independent of drive model. Test history is keyed by device identity and port. Devices without a stable serial can have separate histories after moving ports.

## Platform notes

- **Thunderbolt and USB4** routers are a separate controller on the map, with speeds up to 80 Gb/s. A dock therefore appears twice: once as the Thunderbolt link, once as the USB hubs inside it. Windows needs version 11 with Microsoft's USB4 driver; its link speed comes from undocumented properties and stays unknown when they hold anything unexpected. Older Thunderbolt 3 PCs with Intel's own software are not listed. Linux reads `/sys/bus/thunderbolt`, macOS `system_profiler`. Drives connected over PCI Express are not measured.
- **Windows** uses SetupAPI, Configuration Manager, USB hub IOCTLs and disk numbers. Storage tests require a drive letter. Details are read on demand. Some hubs restrict descriptor access. Gen 2×2 and internal/companion port information can be incomplete. SuperSpeedPlus is reported conservatively when the precise lane rate is unknown.
- **Linux** uses sysfs, nusb, `lsblk` and `findmnt` from util-linux, and `udisksctl` for safe removal. The build targets Ubuntu 24.04 x64 with Wayland or X11 and a working graphics driver. X11 sessions require `libxkbcommon-x11-0` on Ubuntu. Test targets must have a filesystem UUID and a normal mount under `/media/`, `/run/media/` or `/mnt/`. Unmounting and power-off require desktop authorization. Containers without USB sysfs access can use demo mode.
- **macOS** uses IOKit through nusb, `ioreg` and `diskutil`. It shows connected port paths. Empty ports and detailed power information are not generally exposed. Only external volumes that can be associated with USB storage and mounted under `/Volumes` are eligible. Some APFS, encrypted or virtual configurations may not appear.
- Hardware notifications are coalesced before a fresh scan. Use Refresh after mounting a volume manually.

## Local data and diagnostics

USBscape stores preferences in `settings.toml`, labels and measurements in `usbscape.redb`, and local errors in a rotating log.

| OS | Directory |
| --- | --- |
| Windows | `%LOCALAPPDATA%\USBscape` |
| Linux | `$XDG_DATA_HOME/USBscape` or `HOME/.local/share/USBscape` |
| macOS | `HOME/Library/Application Support/USBscape` |

For portable storage, place an empty file named `portable` beside the executable in a writable folder. This opts into keeping local data there. Keep the application and its settings off the drive being tested.

```text
USBscape.exe --demo
USBscape.exe --background
USBscape.exe --record
USBscape.exe --replay usbscape-123456789.json
USBscape.exe --self-test
USBscape.exe --self-test --demo
```

`usbscape-cli` prints the same information in a terminal:

```text
usbscape-cli tree
usbscape-cli drives
usbscape-cli advice
usbscape-cli json
```

Use `./usbscape` on Linux or the binary inside `USBscape.app/Contents/MacOS` on macOS. Demo and replay are read-only with respect to devices. Record writes a new timestamped JSON capture to the current directory. Settings can export a ZIP with a capture and log. Captures contain identifiers, paths, volume names and possibly serial numbers. Inspect them before sharing. Nothing is uploaded automatically.

## Build and test

Install the current stable Rust toolchain. Windows builds need Visual Studio Build Tools with Desktop development with C++ and the Windows SDK. On Linux install a C toolchain, pkg-config, X11/Wayland and graphics runtime libraries. On macOS install Xcode Command Line Tools.

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo build --locked --release -p usbscape -p usbscape-cli
cargo run --locked -p usbscape -- --demo
```

The executable is in `target/release`. To verify the graphics pipeline separately, set `USBSCAPE_RENDER_DIR` to an existing scratch directory and run `cargo test -p usbscape render_every_view -- --ignored` with a wgpu adapter. `--smoke-ui` starts the demo, renders several frames and exits. For hardware validation, compare the map against a known topology, attach and remove a USB hub, check drive letters or mount paths, and compare the same spare drive on two ports. CI runners cannot demonstrate those physical behaviors.

The pictures of devices and sockets come from `art/render.py`, a Blender script. Its first lines say how to run it.

## Release

Set the version in `Cargo.toml`, merge, then push a matching tag such as `v0.2.0`. The release workflow runs every check, builds the Windows installer and portable ZIP, the Linux and macOS packages, `SHA256SUMS` and `latest.json`, and leaves a draft release to review. `site/` is a static download page for any host, for example Cloudflare Pages. Code signing and in-app updates are not set up yet.

## License

GNU GPL version 3. See [LICENSE](LICENSE). The embedded Inter font subsets are distributed under the [SIL Open Font License](app/assets/OFL.txt).
