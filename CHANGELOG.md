# Changelog

Version numbers follow [Semantic Versioning](https://semver.org). While the first number is 0, the second one grows with new features and the third one with fixes. Every package that leaves this repository gets a number of its own, so two different builds never share one.

## 0.2.0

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

## 0.1.0

The first builds for testing.
