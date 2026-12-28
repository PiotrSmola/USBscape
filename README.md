<div align="center">

<img src="docs/images/logo.png" alt="" width="104">

# USBscape

https://usbscape.pages.dev/

**See what is plugged into your computer, what runs slower than it could, and whether the port or the cable is to blame.**

[![License: GPL v3](https://img.shields.io/badge/license-GPL--3.0-2f6f5e)](LICENSE)
[![Windows, Linux, macOS](https://img.shields.io/badge/runs%20on-Windows%20%7C%20Linux%20%7C%20macOS-3b5b8c)](#what-works-where)
[![Made with Rust](https://img.shields.io/badge/made%20with-Rust-b5532a)](CONTRIBUTING.md#build)

[Download](#download) | [Features](#features) | [What's new](CHANGELOG.md) | [Report a problem](CONTRIBUTING.md#report-a-problem) | [Contribute](CONTRIBUTING.md)

</div>

![Map of USB ports, cables and devices. A USB stick runs at 480 Mb/s although it can do 5 Gb/s, and a pale cable leads to the port to move it to](docs/images/map.webp)

USB hides its problems. A fast drive in the wrong port or on a phone cable still works, only many times slower, and nothing tells you. USBscape draws every port, cable and device, says in plain words what is wrong and measures the drive so you can check it yourself.

It is a small native program in English and Polish. No account, no telemetry, no driver to install, and it never connects to the internet.

> [!NOTE]
> This is a preview. It is well tested on computers without unusual hardware, but not yet [with many real devices](#how-it-is-tested). Keep a copy of important files before you test a drive.

## Features

**Find what is slow**

- **Map** of every port and device. A cable is as thick as what the device can do and filled as far as the link really goes. Orange means slower than it could be.
- **Advice** in one list: what to move, which cable to swap, what needs its own power, and which free port to use.
- **Cable comparison.** Measure a drive, swap the cable, measure again and see which cable is slow.
- **Thunderbolt and USB4** docks and links up to 80 Gb/s on the same map.

**Know your drives**

- **Speed test** with a verdict in one sentence, a chart over time and the same drive in your other ports. Save the result as a picture or CSV.
- **Condition of a disk** from its own record (SMART): life left, temperature, hours of work and bad sectors, with a verdict you can act on.
- **Fake drive check** that fills the free space and reads every block back, to find drives that lie about their size.
- **Free space and file system** of every drive, also of partitions that your system cannot open: NTFS, exFAT, ext4, btrfs, APFS, LUKS and others.
- **Memory cards** in readers and in the computer's own slot, with their speed class.
- **Safe eject** that names the programs still using a busy drive, and can let go of a card alone.

**Test what you touch and hear**

- **Mouse**: reports per second up to 8000, worn buttons, double clicks.
- **Keyboard**: every key, how many work at once, ghosting. And your reaction time, with both.
- **Microphone**: a trial recording with the level of your voice and of the noise.
- **Headphones and speakers**: tones from 20 Hz to 20 kHz, left and right.

**Always at hand**

- **Tray panel** one click away, on Windows also with <kbd>Win</kbd>+<kbd>Shift</kbd>+<kbd>U</kbd>, and a notification when something connects too slowly.
- **History** of every connect, disconnect and speed change, with a warning about a device that keeps dropping out.
- **Your own names** for ports, laid out as on your computer.
- **Real glass**: the desktop shines through the panes and bends at their edges. You choose how clear they are, down to solid.

<p align="center">
  <img src="docs/images/tray-panel.webp" width="400" alt="Tray panel with a list of devices and the last speed test, light">
  <img src="docs/images/tray-panel-dark.webp" width="400" alt="The same tray panel over a dark desktop">
</p>

## Download

There is no public release yet. Until then the packages are attached to the runs of the workflows below. Open the latest successful one, scroll to **Artifacts** and take the file for your system. You need to be signed in to GitHub, and files disappear after 30 days.

| System | Package | From |
| --- | --- | --- |
| Windows 10, 11 (x64) | installer, or portable in a ZIP | [Windows](https://github.com/PiotrSmola/ProjektBezNazwy2/actions/workflows/windows.yml) |
| Debian, Ubuntu 22.04 and newer | `.deb` | [Linux and macOS](https://github.com/PiotrSmola/ProjektBezNazwy2/actions/workflows/ports.yml) |
| Fedora, openSUSE | `.rpm` | [Linux and macOS](https://github.com/PiotrSmola/ProjektBezNazwy2/actions/workflows/ports.yml) |
| Other Linux (x64) | `.tar.gz` with `install.sh` | [Linux and macOS](https://github.com/PiotrSmola/ProjektBezNazwy2/actions/workflows/ports.yml) |
| macOS, Apple Silicon and Intel | installer, or a ZIP with the app | [Linux and macOS](https://github.com/PiotrSmola/ProjektBezNazwy2/actions/workflows/ports.yml) |

**Windows and macOS** will warn you, because the packages are not signed. On Windows choose **More info**, then **Run anyway**. On macOS open **System Settings → Privacy & Security** and choose **Open Anyway**. The Windows installer needs no administrator rights.

**Linux**, from the folder with the package:

```bash
sudo apt install ./USBscape-*-linux-amd64.deb
```

```bash
sudo dnf install ./USBscape-*-linux-x86_64.rpm
```

**To update**, install the new version over the old one. Settings, port names and history stay.

**Nothing interesting plugged in?** Start the program with `--demo`. It shows sample devices, touches no drive and saves nothing.

## Find the slow link

1. **Look for orange.** The map and the tray panel mark every device that runs below its speed.
2. **Move it.** A pale cable leads to a free port that is fast enough.
3. **Still slow? Compare cables.** Open **Tests → Cables**, measure, swap the cable, keep the port and measure again.

![Two cables compared. The one from the phone only reaches 480 Mb/s](docs/images/cables.webp)

**Endurance** shows what a short benchmark hides: the moment a drive fills its fast cache and slows down.

![Speed test of an SSD. After 40 seconds of writing the speed falls from 947 to 420 MB/s](docs/images/speed-test.webp)

**Health** reads what the disk records about itself. It works for disks in USB cases, not for sticks and cards, which keep no such record.

![Condition of an SSD: healthy, 97% of its life left, 38 °C, 1184 hours of work](docs/images/health.webp)

## Test a mouse, keyboard, microphone or headphones

The mouse test counts every report the mouse sends, not the ones the screen has time to show. The click test catches a worn switch that clicks twice. Hold several keys to see whether the keyboard loses one or makes one up.

![Keyboard test. Seven keys held at once are lit on a drawn keyboard](docs/images/keyboard.webp)

<p align="center">
  <img src="docs/images/mouse.webp" width="49%" alt="Mouse test. The mouse sends 1000 reports a second">
  <img src="docs/images/clicks.webp" width="49%" alt="Click test. The left button clicked twice within 12 ms, so its switch is worn">
</p>

<details>
<summary><b>More pictures</b></summary>

| Dark theme | Speed test, dark |
| --- | --- |
| ![Map in the dark theme](docs/images/map-dark.webp) | ![Speed test in the dark theme](docs/images/speed-test-dark.webp) |

| Thunderbolt dock | Connection history |
| --- | --- |
| ![Map with a Thunderbolt dock at 40 Gb/s](docs/images/thunderbolt.webp) | ![Timeline of a USB stick that keeps disconnecting](docs/images/connections.webp) |

| Microphone test | Sound test |
| --- | --- |
| ![A recording as a waveform, with the level of the voice and the noise](docs/images/microphone.webp) | ![A tone of 1 kHz with its place between 20 Hz and 20 kHz](docs/images/headphones.webp) |

| Test history | Settings |
| --- | --- |
| ![Results of earlier tests](docs/images/history.webp) | ![Settings with the transparency slider and the port layout](docs/images/settings.webp) |

| The tour | A notification |
| --- | --- |
| ![The tour. A cable runs from the explanation to the port assistant](docs/images/tour.webp) | ![Notification about a USB stick that is slower than it can be](docs/images/notification.webp) |

</details>

All pictures show sample data, drawn by the program itself over a plain wallpaper.

## What works where

| | Windows | Linux | macOS |
| --- | :---: | :---: | :---: |
| Map, advice, drive and cable tests, history, eject | ✓ | ✓ | ✓ |
| Memory cards in readers and slots | ✓ | ✓ | ✓ |
| Condition of a disk (SMART) | ✓ | ✓ | only a yes or no, and rarely |
| Microphone and sound tests, clicks, reaction time | ✓ | ✓ | ✓ |
| Mouse reports and keys of one chosen device | ✓ | – | – |
| File system of partitions that are not opened | ✓ | ✓ | ✓ |
| From a device to the system's own tool | Device Manager | its folder in `/sys` | System Information |
| Free ports on the map | ✓ | ✓ | – |
| Thunderbolt and USB4 | Windows 11 | ✓ | ✓ |
| Icon in the tray, notifications, start with the system | ✓ | ✓ | ✓ |
| Small panel at the icon | ✓ | X11, on Wayland a menu | ✓ |
| Desktop visible through the glass | Windows 10 2004+ | the panel, on X11 | – |
| Raw read of a disk | ✓ | – | – |

The dashes in the lower half are on the list for the coming versions. The macOS part of 0.6.0 has been built and checked by the compiler, but nobody has seen it run on a Mac yet.

<p align="center">
  <img src="docs/images/linux.webp" width="760" alt="The panel on an Xfce desktop. It hangs from the tray icon and the wallpaper shines through it">
</p>

## Light on your computer

A program that watches USB ports must not be the reason why a computer is slow.

| Situation | Processor | Memory in use |
| --- | ---: | ---: |
| Waiting in the tray, panel ready to open (Windows) | 0% | about 125 MB |
| Waiting in the tray (Linux) | 0% | 17 MB |
| Map open, nothing moving | 0%, or 1.3% of one core while the desktop shines through | 73–106 MB |
| One new picture of the map | less than 1 ms, the rest is up to the graphics card | |

- **It draws only what changed.** Moving the mouse costs next to nothing until it reaches something that reacts, even with a gaming mouse that sends 8000 reports a second.
- **It opens at once.** On Windows the panel is on the screen a few milliseconds after a click on the tray icon. On Linux it is made anew, which took a quarter of a second without a graphics card.
- **It stays calm on fast screens.** A screen with 240 Hz still gets about 60 pictures a second while something moves.
- **On battery** the glass gets simpler by itself. On an old computer turn it off in Settings.

Measured on a virtual machine without a graphics card, with version 0.6.0 or the last one that changed the number. How, and what it does not say: [full report (PL)](docs/zuzycie-zasobow.md).

## Privacy

- USBscape never connects to the internet. Settings, port names and history stay in [a folder on your computer](docs/reference.md#local-data-and-command-line).
- A test never starts by itself. It writes only new files in its own folder and deletes them afterwards.
- Recordings from the microphone test stay in memory and are gone when you leave the test.
- A report that you save contains device identifiers, volume names and possibly serial numbers. Read it before you share it.

## Questions

**Why does it not simply tell me what my cable can do?**
Most cables carry nothing that a computer could read, and systems rarely pass on the rest. USBscape finds a slow one by comparing measurements.

**Why is my dock on the map twice?**
A Thunderbolt or USB4 dock is two things for the system: a fast link, and the USB hubs inside the dock.

**My charging phone shows only 500 mA. Is that right?**
That is what the phone asked for as a USB device. Fast charging is agreed on separately, and Windows does not tell programs how much really flows.

**Why is there a socket on the map that my computer does not have?**
A fast socket is two ports for the system, and some boards do not say which belong together. Select one of them and choose **Join with another port**.

**Does passing the fake drive check mean that the drive is fine?**
It means that the free space it filled holds what was written. A drive with old files on it was checked only in part.

**There is no icon in the tray on GNOME.**
GNOME shows such icons only with the AppIndicator extension. Ubuntu comes with it, on other systems install it from [extensions.gnome.org](https://extensions.gnome.org/extension/615/appindicator-support/). Without it the program ends when you close its window.

**A window that I share or record does not show USBscape.**
While the glass is see-through, Windows leaves the window out of recordings, or it would see itself. Set **Transparency** to 0 in Settings. Print Screen and <kbd>Win</kbd>+<kbd>Shift</kbd>+<kbd>S</kbd> work always.

More about the tests, each system and the command line is in the [reference](docs/reference.md).

## Under the hood

- **A map from the system's own data.** SetupAPI and hub IOCTLs on Windows, sysfs on Linux, IOKit on macOS. All of them fill one `Capture`, which can be saved and replayed on another computer.
- **Advice as plain functions.** The rules read a snapshot and return findings, so they are tested without hardware.
- **Honest unknowns.** A speed that the system does not report is shown as unknown, never guessed.
- **Glass on the graphics card.** Shaders blur and bend what lies under each pane, and only where it changed.
- **Pictures from code.** Devices and sockets are modelled in a Blender script, [`art/render.py`](art/render.py).

Rust 2024 with [egui](https://github.com/emilk/egui) and [wgpu](https://github.com/gfx-rs/wgpu) for the window, [nusb](https://github.com/kevinmehall/nusb) for USB on Linux and macOS, [cpal](https://github.com/RustAudio/cpal) for sound and [redb](https://github.com/cberner/redb) for the history.

### How it is tested

- **103 automatic tests.** Those of the interface find controls by the names that screen readers get and click them, in both languages.
- **A click-through on Windows.** A script uses the finished program like a person, takes pictures, and installs, updates and removes it.
- **A small Xfce desktop on Linux**, where the tray icon, its panel and menu, notifications and updates are tried with real clicks.
- **Not yet:** a systematic check with real USB devices, anything that only a Mac can show, such as the icon in its menu bar and the installer, a Thunderbolt or USB4 dock, and display scaling of 125–200%. If you have any of these, [your report](CONTRIBUTING.md#report-a-problem) is worth a lot.

## Contribute

Reports from real hardware, translations of a clumsy sentence and code are all welcome. [CONTRIBUTING.md](CONTRIBUTING.md) explains how to build the program, where things are and what a good change looks like. To try it from source:

```bash
git clone https://github.com/PiotrSmola/ProjektBezNazwy2.git
cd ProjektBezNazwy2
cargo run --locked -p usbscape -- --demo
```

Security problems go to a [private report](SECURITY.md), not to the issues.

## License

USBscape is free software under the [GNU General Public License, version 3](LICENSE). You may use, study, share and change it, and whoever gets a changed version from you has the same rights.

It stands on the work of many others. The [Inter](https://github.com/rsms/inter) font is under the [SIL Open Font License](app/assets/OFL.txt), and every package lists all libraries with their licences in `THIRD-PARTY.txt`.
