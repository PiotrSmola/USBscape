# Contributing to USBscape

Reports from real hardware help most. The program is built and tested on machines without interesting USB devices, so your dock, hub or strange cable is something no automatic test has seen.

## Report a problem

1. Look through the [open issues](https://github.com/PiotrSmola/ProjektBezNazwy2/issues) first. If yours is there, add what is different on your computer.
2. Open a new one with the **Something is wrong** form. A picture of the map and a saved report say more than a long description.
3. Save a report in **Settings → Save a report**. It holds device identifiers, volume names and possibly serial numbers, so read it before you attach it. You can replace serial numbers with `X`.

Found a security problem? Do not open an issue, follow [SECURITY.md](SECURITY.md).

## Propose a change

For a small fix just send a pull request. For anything that adds a screen, a setting or a dependency open an issue first, so that nobody writes code for nothing.

A pull request is easy to accept when it

- does one thing and says why,
- comes with a test, or explains why there cannot be one,
- keeps the texts in both languages, English and Polish. If you do not know one of them, say so and it will be added,
- works on Windows, Linux and macOS, or shows clearly on the screen what is missing where,
- does not make the program heavier without a reason, see [below](#keep-it-light).

By sending a change you agree to publish it under the [GNU GPL version 3](LICENSE), like the rest of the program.

## Build

You need the current stable [Rust toolchain](https://rustup.rs).

| System | Also needed |
| --- | --- |
| Windows | Visual Studio Build Tools with **Desktop development with C++** |
| Debian, Ubuntu | `sudo apt install build-essential pkg-config libasound2-dev libxkbcommon-x11-0` |
| Fedora | `sudo dnf install gcc pkgconf alsa-lib-devel libxkbcommon-x11` |
| macOS | Xcode Command Line Tools: `xcode-select --install` |

```bash
git clone https://github.com/PiotrSmola/ProjektBezNazwy2.git
cd ProjektBezNazwy2
cargo run --locked -p usbscape -- --demo
```

`--demo` shows a computer full of sample devices and touches no real one. Leave it out to see yours.

The checks that every change has to pass:

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

On Linux you can check the Windows code as well, with the target `x86_64-pc-windows-gnu` and MinGW:

```bash
cargo clippy --locked --workspace --all-targets --target x86_64-pc-windows-gnu -- -D warnings
```

The macOS code needs no Mac for this check, only `rustup target add aarch64-apple-darwin`:

```bash
cargo clippy --locked --workspace --all-targets --target aarch64-apple-darwin -- -D warnings
```

## Find your way

| Folder | Contents |
| --- | --- |
| `usb-core` | the tree of ports and devices, speeds, kinds of devices, advice. One reader per system, all of them fill the same `Capture` |
| `disk-bench` | the speed test, endurance and the fake drive check |
| `storage` | settings, port names, history |
| `app` | the window, the tray panel and the glass |
| `cli` | `usbscape-cli`, the same data in a terminal |
| `art` | the Blender script that makes the pictures of devices and sockets |
| `packaging`, `installer` | packages for all systems, resource and click-through checks |
| `site` | the web page. Edit `src/page.html`, `style.css` and `page.js`, then run `python3 site/build.py` |

In `app/src`:

| File | Contents |
| --- | --- |
| `main.rs` | the state of the program and the life of its windows |
| `pump.rs` | the event loop, and which mouse moves are worth a new picture |
| `map.rs`, `cable.rs` | the map |
| `glass.rs`, `*.wgsl` | the glass and its shaders |
| `bench.rs`, `gear.rs`, `input.rs`, `audio.rs` | tests of drives, cables and peripherals |
| `panel.rs`, `window.rs`, `inspector.rs`, `settings.rs` | the rest of what you see |
| `platform/` | everything that only Windows does |
| `words.rs` | texts and numbers in both languages |

Typical changes:

- **A device is shown as the wrong kind.** The rules are in `usb-core/src/kind.rs`, next to tests made of real descriptors. Add yours there.
- **Advice that is wrong or missing.** `usb-core/src/advice.rs` holds plain functions that read a snapshot.
- **A device you do not have.** Unpack a saved report and start with `--replay usbscape.json` to see that computer.

## How the interface is tested

The tests in `app/src/tests.rs` draw the real interface without a window, find controls by the names that screen readers get and click them. So every control needs such a name in both languages, which also makes the program usable without seeing it.

To look at pictures of all views, set `USBSCAPE_RENDER_DIR` as the [reference](docs/reference.md#checks-by-hand) describes.

## Keep it light

A tool that watches the USB ports must not be the reason why a computer is slow.

- A window where nothing changes draws nothing. Call `request_repaint` only for something that really moves.
- The tray uses no processor time.
- Measure before and after a change that draws or reads something new:

```bash
cargo test --release --locked -p usbscape cost_of -- --ignored --nocapture
```

It prints how long one picture of the map and of the panel takes in typical situations. On Windows, `packaging/measure.ps1` watches processor and memory use of the finished program.

## Versions and packages

The version lives only in `Cargo.toml`. Every package that others get has a new number and a section in [CHANGELOG.md](CHANGELOG.md), written for people who use the program. What deserves a mention in the program itself goes to `NEWS` in `app/src/tour.rs`. After that and after building the packages, `python3 site/build.py` puts the new version, its history and the sizes of the packages on the web page.

| Package | Made by |
| --- | --- |
| Windows installer | `packaging/windows-cross.sh` on Linux, or the Windows workflow |
| Linux `.deb`, `.rpm`, archive | `packaging/linux.sh` |
| macOS installer and ZIP | `packaging/macos.sh`, only on a Mac |

Pushing a tag that matches the version, such as `v0.4.0`, builds every package and leaves a draft release to review.
