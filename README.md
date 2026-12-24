<p align="center"><img src="docs/images/logo.png" alt="USBscape logo" width="104"></p>

<h1 align="center">USBscape</h1>

<p align="center"><b>See what is plugged into your computer, what runs slower than it could, and whether the port or the cable is to blame.</b><br>
Windows 10 and 11, with ports for Linux and macOS · English and Polish · <a href="#install">Install</a></p>

> Preview build. It still has to be [checked with real USB devices](#what-has-been-tested). Back up valuable files before you test a drive.

![Map of USB ports, cables and devices. A USB stick runs at 480 Mb/s although it can do 5 Gb/s, and a pale cable leads to the port to move it to](docs/images/map.webp)

USB hides its problems. A fast drive in the wrong port or on a phone cable still works, only many times slower, and nothing tells you. USBscape draws every port, cable and device, says in plain words what is wrong and measures the drive so you can check it yourself.

It is a native Rust application. No WebView, no custom driver, no account, no telemetry.

## Features

- **Map** – a cable is as thick as what the device can do and filled as far as the link really goes. Orange means slower than it could be, with the free port to move the device to.
- **Port assistant** – one list of what to move, swap or power differently across the whole computer.
- **Speed test** – a verdict in one sentence, the numbers, a chart over time and the same drive in your other ports. Save the result as PNG or CSV.
- **Cable comparison** – measure a drive, swap the cable, measure again and see which cable is slow.
- **Fake drive check** – fills the free space and reads every block back to find drives that lie about their size.
- **Connection history** – every connect, disconnect and speed change, with a warning about a device that keeps dropping out.
- **Safe eject** – if a drive is busy, it names the programs that hold its files.
- **Thunderbolt and USB4** – docks and links up to 80 Gb/s on the same map.
- **Tray panel** – everything important one click away, or with **Win+Shift+U**. Notifications tell you when a device connects too slowly.
- **Tour and news** – the first start leads through the window, and after an update a short list shows what changed.
- **Live glass** – on Windows the desktop shines through the panes and bends at their edges. You choose how clear they are, down to solid.

<p align="center">
  <img src="docs/images/tray-panel.webp" width="400" alt="Tray panel with a list of devices and the last speed test, light">
  <img src="docs/images/tray-panel-dark.webp" width="400" alt="The same tray panel over a dark desktop">
</p>

## Find the slow link

1. **Look for orange.** The map and the tray panel mark every device that runs below its speed.
2. **Move it.** A pale cable leads to a free port that is fast enough.
3. **Still slow? Compare cables.** Open **Speed test → Compare cables**, measure, swap the cable, keep the port and measure again.

![Two cables compared. The one from the phone only reaches 480 Mb/s](docs/images/cables.webp)

**Endurance** shows what a short benchmark hides: the moment a drive fills its fast cache and slows down.

![Speed test of an SSD. After 40 seconds of writing the speed falls from 947 to 420 MB/s](docs/images/speed-test.webp)

## Install

There is no public release yet. Test builds are attached to the workflow runs: open the latest successful run, scroll to **Artifacts** and download the file for your system. You need to be signed in to GitHub, and artifacts expire after 30 days.

| System | Workflow | Artifact |
| --- | --- | --- |
| Windows 10 and 11 x64, installer | [Windows](https://github.com/PiotrSmola/ProjektBezNazwy2/actions/workflows/windows.yml) | `USBscape-Setup-Windows-x64` |
| Windows 10 and 11 x64, portable | [Windows](https://github.com/PiotrSmola/ProjektBezNazwy2/actions/workflows/windows.yml) | `USBscape-Windows-x64` |
| Linux x64, built on Ubuntu 24.04 | [Linux and macOS](https://github.com/PiotrSmola/ProjektBezNazwy2/actions/workflows/ports.yml) | `USBscape-Linux-x64` |
| macOS, Apple Silicon and Intel | [Linux and macOS](https://github.com/PiotrSmola/ProjektBezNazwy2/actions/workflows/ports.yml) | `USBscape-macOS-universal` |

The builds are not signed, so SmartScreen or Gatekeeper may warn you. The Windows files come with `SHA256SUMS` to compare against. The Windows installer works for the current user and needs no administrator rights.

The same installer also updates: it finds the installed version, closes the program if it runs, replaces it and keeps settings, port names and history. It asks before going back to an older version. [CHANGELOG.md](CHANGELOG.md) lists what each version brings.

**No interesting devices at hand?** Start the demo. It uses sample data, touches no drive and saves nothing:

```powershell
.\USBscape.exe --demo
```

### What works where

| | Windows | Linux | macOS |
| --- | :---: | :---: | :---: |
| Map, advice, speed test, cable comparison, history, eject | ✓ | ✓ | ✓ |
| Free ports on the map | ✓ | ✓ | – |
| Thunderbolt and USB4 | Windows 11 | ✓ | ✓ |
| Tray panel, notifications, start with the system | ✓ | – | – |
| Desktop visible through the glass | Windows 10 2004+ | – | – |
| Raw read of a disk | ✓ | – | – |

## Resource use

Release build on a GitHub Actions Windows machine, before Thunderbolt support was added:

| Situation | Processor | Memory in use |
| --- | ---: | ---: |
| Map open, nothing moving, glass on | 1.3% of one core | 106 MB |
| Map open, nothing moving, glass off | 0% | 73 MB |

In the tray the program uses no processor time, but it keeps the panel ready so that it opens at once. That takes about 125 MB, as Task Manager showed on one Windows 11 computer; most of it probably belongs to the graphics driver.

The test machine has no graphics card, so moving glass is drawn by the processor there and takes more than one core. The [full report (PL)](docs/zuzycie-zasobow.md) has those numbers, the method and its limits. Version 0.3.2 needs about half the time per picture when the mouse moves over the map, measured the same way without a graphics card.

## Architecture highlights

- **A map from the system's own data** – SetupAPI and hub IOCTLs on Windows, sysfs on Linux, IOKit on macOS. All of them produce one `Capture`, which can be saved and replayed on another computer.
- **Advice as plain functions** – the rules read a snapshot and return findings, so they are tested without hardware.
- **Honest unknowns** – a speed that the system does not report is shown as unknown.
- **Glass on the GPU** – WGSL shaders blur and refract what lies under each pane. A window where nothing changes is not redrawn, and glass whose background stays the same is reused. It runs on the graphics card of the main screen, at around 60 pictures a second even on faster screens.
- **Quiet in the tray** – the panel waits off the screen and draws only when the devices change.
- **Careful with drives** – a test never starts by itself, writes only new files in its own folder and deletes them afterwards. Raw access is read-only and asks you to type the device's name.
- **Pictures from code** – devices and sockets are modelled in a Blender script, [`art/render.py`](art/render.py).

## Tech stack

| Area | Technologies |
| --- | --- |
| App | Rust 2024, egui 0.32, wgpu 25 with WGSL shaders |
| USB on Windows | `windows-sys`: SetupAPI, Configuration Manager, hub IOCTLs |
| USB on Linux and macOS | `nusb`, sysfs, IOKit |
| Storage tests | overlapped unbuffered I/O on Windows, uncached positioned I/O elsewhere, CRC32 |
| Data | redb, TOML settings |
| Pictures | Blender (Python) |
| Quality | unit and UI tests, clippy, GitHub Actions, a click-through of the real app on Windows |

| Folder | Contents |
| --- | --- |
| `app` | window, tray panel, glass engine |
| `usb-core` | USB and Thunderbolt tree, speeds, advice |
| `disk-bench` | storage tests |
| `storage` | settings, labels, history |
| `cli` | `usbscape-cli`: the same data in a terminal |
| `installer`, `packaging`, `site` | installer, UI and resource checks, download page |

## What has been tested

- **Automated** – 65 unit and UI tests. The UI tests find controls by the names that screen readers get and click them, in both languages. CI builds and tests on Windows, Linux and macOS.
- **On a Windows runner** – a script clicks through the finished app, takes screenshots, and installs and removes the installer.
- **Not yet** – a systematic check with real USB devices, a Thunderbolt or USB4 dock, the load on an ordinary graphics card and display scaling of 125–200%. These are the parts most likely to need fixes.

## Build

You need the current stable Rust toolchain. On Windows add Visual Studio Build Tools with **Desktop development with C++**, on Linux a C toolchain, `pkg-config` and X11 or Wayland libraries, on macOS the Xcode Command Line Tools.

```bash
git clone https://github.com/PiotrSmola/ProjektBezNazwy2.git
cd ProjektBezNazwy2
cargo run --locked -p usbscape -- --demo
```

The checks that CI runs:

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

The version lives only in `Cargo.toml`. Raise it, and describe it in `CHANGELOG.md`, for every package that others get. `packaging/windows-cross.sh` builds the Windows installer on Linux.

Pushing a tag that matches the version, such as `v0.3.2`, builds every package and leaves a draft release to review.

## Privacy

- USBscape never connects to the internet. Settings, port names and history stay in a folder on your computer, listed in the [reference](docs/reference.md#local-data-and-command-line).
- An exported report contains device identifiers, volume names and possibly serial numbers. Look through it before you share it.
- While the window is transparent, screen recordings and screen sharing leave it out. Print Screen and Win+Shift+S still catch it.

## Limits

- What a cable can do is not reported by the system. USBscape finds a slow cable by comparing measurements.
- A Thunderbolt dock appears twice: once as the link, once as the USB hubs inside it. Older Thunderbolt 3 PCs with Intel's own software are not listed.
- Drives connected over PCI Express are not measured.
- macOS does not report empty ports. Some hubs refuse to describe themselves.
- Passing the fake drive check covers the free space that was tested, not the whole drive.

More in the [reference](docs/reference.md).

## Screenshots

| Dark theme | Speed test, dark |
| --- | --- |
| ![Map in the dark theme](docs/images/map-dark.webp) | ![Speed test in the dark theme](docs/images/speed-test-dark.webp) |

| Thunderbolt dock | Connection history |
| --- | --- |
| ![Map with a Thunderbolt dock at 40 Gb/s](docs/images/thunderbolt.webp) | ![Timeline of a USB stick that keeps disconnecting](docs/images/connections.webp) |

| Test history | Settings |
| --- | --- |
| ![Results of earlier tests](docs/images/history.webp) | ![Settings with the transparency slider and the port layout](docs/images/settings.webp) |

![The tour. A cable runs from the explanation to the port assistant](docs/images/tour.webp)

<p align="center"><img src="docs/images/notification.webp" width="360" alt="Notification about a USB stick that is slower than it can be"></p>

All pictures show sample data, drawn by the app's own renderer over a plain wallpaper.

## License

[GNU GPL version 3](LICENSE). The embedded Inter font is distributed under the [SIL Open Font License](app/assets/OFL.txt).
