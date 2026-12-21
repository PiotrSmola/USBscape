# USBscape

Explore USB connections, find devices running below their advertised speed, and measure storage performance. USBscape is a native Rust desktop application with an English and Polish interface. It runs locally without a WebView, telemetry, or a custom driver.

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

To try the map without a USB device, open PowerShell in the extracted folder and run `.\USBscape.exe --demo`. Select the orange warning above the map to find the free port suggested for the flash drive. Switch to **Expert** to see port numbers and device identifiers. This mode uses sample data and disables storage tests and ejection. Close the demo and launch the executable normally to see your own hardware.

<details>
<summary>Preview the USB map and device inspector in Polish</summary>

![Expert view of the demo USB tree, a slow flash drive on port 3 and the selected 10 Gb/s SSD](docs/usbscape-map-pl.png)

</details>

- On Windows, click the tray icon or press **Win+Shift+U**. The first launch opens a compact panel. Pin it to keep it visible. Use **Full map** for the complete window. Close the window to return to the tray and use **Quit** in the tray menu to exit. If the hotkey is taken, choose a different letter in Settings.
- On Linux and macOS the application starts in the full window. Closing it exits. Tray integration, autostart, notifications and physical-disk read mode are Windows-specific.
- Select **Settings → Language / Język → English** or **Polski**. Choose a theme and adjust glass effects or motion.
- Use the mouse wheel to zoom around the pointer, drag the canvas to pan, and double-click the background to fit. Select a port to inspect it or edit its label. Toggle Expert for identifiers and detailed port information. Click a hub's expansion mark to collapse its branch. **Ctrl+F** or **Cmd+F** focuses search. Use Tab and Enter to navigate controls.
- Orange highlights a slower link or a problem. The USB speed is a negotiated link rate. Controller overhead, storage hardware, hubs and cables affect actual throughput. Power values come from descriptors. The hub budget includes known requests from inspected devices. A lower bound is marked with ≥.
- The **2×** button toggles the magnifier. Settings also includes a draggable port layout. Port labels follow the physical location reported by the OS.

## Storage tests

Use **Speed test**, choose a mounted USB volume and a profile, then review the confirmation. Plugging in a drive never starts a test. Test files are created exclusively under a unique `USBscape-test-*` directory on the selected volume. Cleanup runs on success, error or cancellation. An abrupt disconnection or crash can leave an empty directory.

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

- **Windows** uses SetupAPI, Configuration Manager, USB hub IOCTLs and disk numbers. Storage tests require a drive letter. Details are read on demand. Some hubs restrict descriptor access. USB4, Gen 2×2 and internal/companion port information can be incomplete. SuperSpeedPlus is reported conservatively when the precise lane rate is unknown.
- **Linux** uses sysfs, nusb, `lsblk` and `findmnt` from util-linux, and `udisksctl` for safe removal. The build targets Ubuntu 24.04 x64 with Wayland or X11 and a working graphics driver. X11 sessions require `libxkbcommon-x11-0` on Ubuntu. Test targets must have a filesystem UUID and a normal mount under `/media/`, `/run/media/` or `/mnt/`. Unmounting and power-off require desktop authorization. Containers without USB sysfs access can use demo mode.
- **macOS** uses IOKit through nusb, `ioreg` and `diskutil`. It shows connected port paths. Empty ports and detailed power information are not generally exposed. Only external volumes that can be associated with USB storage and mounted under `/Volumes` are eligible. Some APFS, encrypted or virtual configurations may not appear.
- Hardware notifications are coalesced before a fresh scan. Use Refresh after mounting a volume manually. The Liquid Glass shader applies an edge effect to the dotted canvas. Windows adds system backdrop effects when supported.

## Local data and diagnostics

USBscape stores preferences in `settings.toml`, labels and measurements in `usbscape.redb`, and local errors in a rotating log.

| OS | Directory |
| --- | --- |
| Windows | `%LOCALAPPDATA%\USBscape` |
| Linux | `$XDG_DATA_HOME/USBscape` or `HOME/.local/share/USBscape` |
| macOS | `HOME/Library/Application Support/USBscape` |

For portable storage, place an empty file named `portable` beside the executable in a writable folder. This opts into keeping local data there. Keep the application and its settings off the drive being tested.

```text
USBscape.exe --map
USBscape.exe --demo
USBscape.exe --record
USBscape.exe --replay usbscape-123456789.json
USBscape.exe --self-test
USBscape.exe --self-test --demo
```

Use `./usbscape` on Linux or the binary inside `USBscape.app/Contents/MacOS` on macOS. Demo and replay are read-only with respect to devices. Record writes a new timestamped JSON capture to the current directory. Settings can export a ZIP with a capture and log. Captures contain identifiers, paths, volume names and possibly serial numbers. Inspect them before sharing. Nothing is uploaded automatically.

## Build and test

Install the current stable Rust toolchain. Windows builds need Visual Studio Build Tools with Desktop development with C++ and the Windows SDK. On Linux install a C toolchain, pkg-config, X11/Wayland and graphics runtime libraries. On macOS install Xcode Command Line Tools.

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo build --locked --release -p usbscape
cargo run --locked -p usbscape -- --demo
```

The executable is in `target/release`. To verify the graphics pipeline separately, set `USBSCAPE_RENDER_DIR` to an existing scratch directory and run `cargo test -p usbscape render_reference_views -- --ignored` with a wgpu adapter. `--smoke-ui` starts the demo, renders several frames and exits. For hardware validation, compare the map against a known topology, attach and remove a USB hub, check drive letters or mount paths, and compare the same spare drive on two ports. CI runners cannot demonstrate those physical behaviors.

## License

GNU GPL version 3. See [LICENSE](LICENSE). The embedded Inter font subsets are distributed under the [SIL Open Font License](app/assets/OFL.txt).
