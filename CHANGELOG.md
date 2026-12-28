# Changelog

Version numbers follow [Semantic Versioning](https://semver.org). While the first number is 0, the second one grows with new features and the third one with fixes. In Polish: [CHANGELOG.pl.md](CHANGELOG.pl.md). Every package that leaves this repository gets a number of its own, so two different builds never share one.

## 0.6.1 (2026-12-25)

**Fixed**

- The program ended when you pressed Test again on a drive that already had a chart. The question before the test and the lens on the chart wanted the same picture under their glass at the same moment. The same could happen when the tour started while the magnifier was open on the map.
- A mistake in drawing one picture no longer ends the program.

## 0.6.0 (2026-12-25)

**New**

- Linux: an icon in the system tray with a badge when something is too slow. A click opens the small panel, made of real glass that bends the desktop behind it. The menu lists every device. On Wayland, where programs may not place their windows, the menu and the full map take the place of the panel.
- Linux: notifications in the look of the desktop, with a button that leads to the device or its test.
- macOS: an icon in the menu bar with the small panel under it, and notifications. The program is in the Dock only while its window is open.
- Linux and macOS: start with the system, without a window.
- Linux and macOS: starting the program again brings the running copy to the front. After an update the old copy makes room for the new one.
- Linux: light or dark follows the desktop, and so does the wish for fewer animations.

**Changed**

- Linux: the window uses the graphics card that draws the desktop, not the fastest one in the computer.
- Linux and macOS: memory goes back to the system half a minute after the last window closes.

## 0.5.0 (2026-12-25)

**New**

- The condition of a disk (SMART): a verdict in one sentence, life left, temperature, hours of work, data written, and every attribute with its limits. For SATA disks in cases and for NVMe disks behind chips from ASMedia, JMicron and Realtek. The system asks for an administrator's consent, and nothing on the disk changes. Open it in Tests → Health, or from a disk on the map. In a terminal: `usbscape-cli health`.
- Memory cards. A card in the slot of the computer appears on the map, a card put into a reader is noticed, its kind, speed class and date of making are shown where the system knows them, and it can be ejected without its reader.
- More kinds of devices, each with a name and a 3D model of its own: sound cards, speakers, music instruments, Wi-Fi, capture cards, scanners, graphics tablets, displays, security keys, lights and fans, card readers and cards.
- In a wide window controllers stand side by side, so the map is larger.

**Changed**

- The pictures of devices take a sixth of the space they did.
- Speakers and sound cards have a test button too, and the test is called Sound.

**Fixed**

- On Linux and macOS a disk without an opened volume is known as a disk.

## 0.4.0 (2026-12-24)

**New**

- Tests for peripherals. Mouse: reports per second up to 8000, clicks, double clicks and buttons that click by themselves. Keyboard: every key, how many work at once and ghosting. Both: reaction time. Microphone: a trial recording with the level of your voice and of the noise. Headphones and speakers: tones from 20 Hz to 20 kHz, left and right.
- Two ports that are one socket can be joined by hand, and split again.
- File system of every drive: NTFS, exFAT, FAT, ReFS, ext4, btrfs, XFS, F2FS, APFS, HFS+, LUKS, BitLocker and more, also on partitions that the system does not open.
- How full a drive is: a level bar and the free space on the map, in the tray panel and in the list of tests, with the exact number of bytes in the details. It follows while files are being copied.
- Open a device or a port in the Windows Device Manager. On Linux the same button opens its system folder.
- Licences of the program and of everything it is built from, and a short readme for users, in English and Polish, in every package.
- Packages for Linux: `.deb`, `.rpm` and an archive with an install script. An installer for macOS.

**Fixed**

- The window is drawn again only when a move of the mouse changes something in it. Before, every report of the mouse asked for a new picture, up to 8000 times a second and even while the pointer was over another program. Only the frame limit of 0.3.2 kept the graphics card from more.
- A video under the glass costs one picture for each change of the desktop instead of two.
- Microphones are a kind of their own and are not shown as headphones.

## 0.3.3 (2026-12-24)

**Fixed**

- With the glass set to automatic, 0.3.2 could turn it frosted on screens faster than 90 Hz. The program counted its own waiting for the screen as slow drawing.

## 0.3.2 (2026-12-24)

**Fixed**

- Much less work for the graphics card. Glass is drawn again only where something under it changed, not on every mouse move. Moving the window shifts the blurred desktop instead of blurring it again.
- The program draws on the graphics card that the main screen is plugged into. It used to pick the weakest one, which in a desktop computer is the small one inside the processor.
- Screens faster than 90 Hz no longer make every movement cost two to four times as much. The desktop under the glass is copied less often.
- The shadow of the tray panel no longer ends in a straight line.

## 0.3.1 (2026-12-24)

**Fixed**

- The tray panel opens at once. Its window, shaders and pictures now wait ready in the background instead of being made anew on every click, and the animation starts with the first visible picture. The price is memory: the program keeps its graphics device while it is in the tray.

## 0.3.0 (2026-12-24)

**New**

- A tour of the window on the first start. A cable runs from each explanation to the place it is about. Start it again in Settings.
- After an update the program shows what changed since the version you had, once, and points at the new places. The list stays in Settings.

**Fixed**

- The window can be moved, resized, minimised and closed while a question is open.

## 0.2.0 (2026-12-23)

**New**

- A redesigned window, with modelled devices and sockets.
- Thunderbolt and USB4: docks with their link speed, and USB4 sockets known from their controller chip.
- One installer that installs, updates or repairs. It closes a running copy, keeps settings and warns before it replaces a newer version.
- Controllers named by their maker.

**Fixed**

- The tray panel no longer flashes empty when it opens.
- Keyboards with macros, such as the HyperX Alloy Origins, are not shown as mice.
- The current in mA is called declared, because nobody measures it. Phones show "not measured".
- No advice to move a device to a port that may be the same socket. The cable comes first.
- A hub counts as slow only when a device on it needs more.
- A port named USB-C by its owner is drawn as USB-C.

## 0.1.0 (2026-12-22)

The first builds for testing.
