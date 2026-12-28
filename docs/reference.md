# USBscape reference

Details that do not fit the [README](../README.md): what the storage tests do, how each system is read, and where data is kept.

## Storage tests

Test files are created exclusively under a unique `USBscape-test-*` directory on the selected volume. Cleanup runs on success, error or cancellation. An abrupt disconnection or crash can leave an empty directory.

| Profile | Workload |
| --- | --- |
| Quick | 256 MiB file, sequential 1 MiB reads and writes at Q8 |
| Standard | 1 GiB file, sequential 1 MiB Q8/Q1 and random 4 KiB Q32/Q1 reads and writes |
| Endurance | Continuous writes up to half of available space or 20 minutes |
| Real capacity | Fill most available space with session-tagged, numbered blocks, then verify every block and its CRC |
| Raw read | Windows only, elevated and typed name confirmation required. Read the first 256 MiB of the physical disk. No raw writes. |

Quick and Standard prefill the file, discard a read warm-up and report the median of three passes, with minimum, maximum and IOPS. Random passes are limited to five seconds each. Writes across all passes exceed the temporary file size. Real capacity leaves a reserve of 1% of available space, bounded to 64 MiB–1 GiB, and checks only the tested region. A passing result cannot certify the entire drive. Use a disposable empty drive for this test.

Windows uses overlapped unbuffered I/O, write-through and an IO completion port. Linux uses direct, synchronous file I/O. macOS requests uncached, synchronous I/O. The Unix implementations use parallel positioned I/O workers. Filesystems that reject uncached I/O can return an error. Read and write speeds use decimal MB/s. Grades compare sequential speed to a practical link-speed reference, independent of drive model. Test history is keyed by device identity and port. Devices without a stable serial can have separate histories after moving ports.

## Condition of a disk

**Tests → Health** shows what a disk records about itself (SMART). The program only reads. It never turns the record on, starts a self-test or changes a setting.

| Step | How it works |
| --- | --- |
| Rights | Systems let only an administrator ask a disk. On Windows a second copy of the program starts after your consent, reads that one disk, answers through a pipe and ends. On Linux `pkexec` does the same. If the program already runs with those rights, there is no question. |
| SATA disks | ATA commands inside SCSI ones (SAT), first the 12-byte form, then the 16-byte one: IDENTIFY DEVICE, SMART READ DATA, READ THRESHOLDS and RETURN STATUS. |
| NVMe disks | USB has no common way to reach them, so each maker of chips has its own. Known: ASMedia ASM236x, JMicron JMS581 and JMS583, Realtek RTL9210, RTL9211 and RTL9220, also under the names of the brands that use them. Read are the identity of the controller and the health log. |
| Sticks and cards | They keep no such record. The program does not send them any of these commands. |
| macOS | The system does not pass the question on to USB disks. Shown is the yes or no from `diskutil`, for the few disks that have one. |

**Good, needs attention, failing.** A disk is failing when it says so itself, when an early-warning attribute falls to the limit of its maker, when an NVMe disk reports used up spare blocks, read-only mode or lost reliability, or when its planned life is over. It needs attention at 10% of life or less, when it is too hot, when an attribute of age falls to its limit, and, for magnetic disks, with any replaced, pending or unreadable sector. A solid-state disk replaces blocks all its life, so for those only the wear counts. A good result is no promise: disks also die without a warning.

Makers do not agree on what most SATA attributes count. Life left and data written are shown only where the meaning is certain for the maker, every other value as the plain number.

## Memory cards

A reader is recognised by its name or chip, a card in it by a drive without or with a medium. No USB event tells that a card was put in, so every three seconds the program asks whether a medium is inside. It asks only drives of readers, and none when there is no reader. Cards in a slot of the computer that is not a USB device are listed as **Memory cards** while they are inside. Linux tells the kind, speed class and date of such a card, Windows mostly only the size. The link speed of these slots is not reported and stays unknown.

## Peripheral tests

The tests listen only while the window is in front and stop when you leave them.

| Test | How it works |
| --- | --- |
| Mouse reports | Windows Raw Input on a thread of its own, before the window sees anything, for rates up to 8000 Hz and above. When a busy computer hands over several reports at once, they are spread over the time they waited. The result is the rate that the fastest tenth of the measured moments reach. A mouse reports only while it moves, so move it fast. Elsewhere the program counts the movement events of the window system, which can join several reports into one. |
| Clicks | A second press within the double-click time of the system is a double click. A press less than 40 ms after the release counts as a fault of the switch, because no finger is that fast. Debouncing in the mouse or its software can hide such a fault. |
| Keys | A key lights up when the system reports it. A key that lights up without being pressed is ghosting, a key that stays dark is blocking. Hold Esc for a second and a half to leave. |
| Reaction | The time from the picture to the click or key, with the delay of the screen and the device in it. Good for comparing two devices, not for judging one. |
| Microphone | Up to 8 seconds from the chosen input, kept in memory. The noise is the level of the quietest tenth of the recording, the voice that of the loudest parts. 0 dB is the most the input can hold. |
| Sound | For headphones, speakers and sound cards. A clean sine from 20 Hz to 20 kHz for one or both sides, or a slow sweep. The scale is logarithmic, like hearing. |

## File systems

For every partition of a USB drive the program shows the file system, the size and the label. On Windows it takes them from the opened volumes. For partitions without a letter it reads the first 68 KiB of the partition and recognises the signature. Windows often refuses that without administrator rights, and then the type from the partition table is shown. Linux uses `lsblk`, macOS `diskutil`. Encrypted partitions are shown as LUKS or BitLocker.

Free space is read again every three seconds while a window is open, and the window is redrawn only when the number changed. A drive counts as nearly full from 90%. On the map, volumes that share one container, such as APFS ones, count once.

## Platform notes

- **Thunderbolt and USB4** routers are a separate controller on the map, with speeds up to 80 Gb/s. A dock therefore appears twice: once as the Thunderbolt link, once as the USB hubs inside it. Windows needs version 11 with Microsoft's USB4 driver; its link speed comes from undocumented properties and stays unknown when they hold anything unexpected. Older Thunderbolt 3 PCs with Intel's own software are not listed. Linux reads `/sys/bus/thunderbolt`, macOS `system_profiler`. Drives connected over PCI Express are not measured.
- **Windows** uses SetupAPI, Configuration Manager, USB hub IOCTLs and disk numbers. Storage tests require a drive letter. Details are read on demand. Some hubs restrict descriptor access. Gen 2×2 and internal/companion port information can be incomplete. SuperSpeedPlus is reported conservatively when the precise lane rate is unknown.
- **Linux** uses sysfs, nusb, `lsblk` and `findmnt` from util-linux, and `udisksctl` for safe removal. The packages are built on Ubuntu 22.04 and need its C library or a newer one, ALSA, Wayland or X11, and a working graphics driver. Without the `.deb` or `.rpm`, X11 sessions may lack `libxkbcommon-x11`. Test targets must have a filesystem UUID and a normal mount under `/media/`, `/run/media/` or `/mnt/`. Unmounting and power-off require desktop authorization. Containers without USB sysfs access can use demo mode.
- **The Linux tray** needs a desktop with StatusNotifier icons: KDE Plasma, Xfce, Cinnamon, MATE, LXQt, or GNOME with the AppIndicator extension. Notifications go through `org.freedesktop.Notifications`. For its glass the panel takes one picture of the screen under it at the moment it opens, only on X11, and keeps it in memory until it closes. **Start with the system** writes `USBscape.desktop` to the autostart folder of your desktop.
- **macOS** uses IOKit through nusb, `ioreg` and `diskutil`. It shows connected port paths. Empty ports and detailed power information are not generally exposed. Only external volumes that can be associated with USB storage and mounted under `/Volumes` are eligible. Some APFS, encrypted or virtual configurations may not appear. A left click on the icon in the menu bar opens the panel, a right click the menu. **Start with the system** writes `com.github.PiotrSmola.USBscape.plist` to `HOME/Library/LaunchAgents`. Move the program to Applications first: from a folder of downloads the system runs a copy that is gone later.
- **USB4 sockets** without a dock are marked by their controller chip: ASMedia ASM4242, Intel Maple Ridge and Barlow Ridge. USB4 built into a processor is not marked, because a board does not have to wire it to every socket.
- **Paired ports.** A fast socket is two ports for Windows, a USB 2 and a USB 3 one. Some boards do not report which belong together. Such ports stay separate on the map until you join them in the panel of a port, and the advice is to check the cable first instead of naming a port that could be the same socket.
- **Current** in mA is what a device declares in its USB configuration, not a measurement. Phones and other devices that charge can draw several times more. Windows gives programs no general way to read the measured current of a port; tools from motherboard makers read it from their own hardware.
- Hardware notifications are coalesced before a fresh scan. Use Refresh after mounting a volume manually.

## Local data and command line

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
usbscape-cli health
usbscape-cli advice
usbscape-cli json
```

`usbscape-cli health` needs a terminal opened as an administrator on Windows, or `sudo` on Linux.

Use `./usbscape` on Linux or the binary inside `USBscape.app/Contents/MacOS` on macOS. Demo and replay are read-only with respect to devices. Record writes a new timestamped JSON capture to the current directory. Settings can export a ZIP with a capture and log. Captures contain identifiers, paths, volume names and possibly serial numbers. Inspect them before sharing. Nothing is uploaded automatically.

## Checks by hand

The executable is in `target/release`. To verify the graphics pipeline separately, set `USBSCAPE_RENDER_DIR` to an existing scratch directory and run `cargo test -p usbscape render_every_view -- --ignored` with a wgpu adapter. `--smoke-ui` starts the demo, renders several frames and exits. For hardware validation, compare the map against a known topology, attach and remove a USB hub, check drive letters or mount paths, and compare the same spare drive on two ports. CI runners cannot demonstrate those physical behaviors.

The pictures of devices and sockets come from `art/render.py`, a Blender script. Its first lines say how to run it.

## README pictures

The pictures come from the same test, with sample data over a plain wallpaper:

```sh
USBSCAPE_RENDER_DIR=out USBSCAPE_RENDER_LANG=en USBSCAPE_RENDER_SCALE=2 \
USBSCAPE_RENDER_BEHIND=wallpaper.png USBSCAPE_RENDER_THEME=light \
cargo test -p usbscape render_every_view -- --ignored
```

`USBSCAPE_RENDER_ONLY=map-slow` renders a single view. The wallpaper is measured in pixels of the finished picture.
