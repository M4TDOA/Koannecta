<p align="center"><img src="docs/img/icon.png" width="104" alt=""></p>
<h1 align="center">Koannecta</h1>
<p align="center">One free, open-source Windows app for the settings of your gaming mice, keyboards, headsets, lights and displays, whatever the brand.</p>
<p align="center"><a href="https://github.com/M4TDOA/Koannecta/releases/latest"><b>Download</b></a> &nbsp; <a href="https://m4tdoa.github.io/Koannecta/"><b>Website</b></a></p>

![A mouse page with DPI stages, polling rate and wheel settings](docs/img/mouse.webp)

## Features

- **One place for every brand.** Devices appear when you connect them, with the settings each one reports.
- **Profiles.** Keep different settings for different games. A profile can switch on by itself while a program is in front, and everything returns to normal afterwards.
- **Lighting.** Set all lights to one color, or choose effects for each device and zone.
- **Windows settings.** Pointer speed, mouse acceleration, scrolling, key repeat and the Sticky Keys shortcut.
- **Displays.** Refresh rate, brightness, contrast and color balance.
- **Controller test.** Shows buttons, triggers and stick drift, and tests vibration.
- **Restores settings.** Devices that forget their settings when they lose power get them back when they reconnect.

| Lighting | Profiles |
| --- | --- |
| ![Lighting](docs/img/lighting.webp) | ![Profiles](docs/img/profiles.webp) |
| **Button actions** | **Displays** |
| ![Button actions](docs/img/buttons.webp) | ![Displays](docs/img/display.webp) |

*Screenshots show simulated devices.*

## Supported devices

What you can change depends on what the maker's device allows.

| Devices | Settings |
| --- | --- |
| **Logitech**, HID++ 2.0 and later | DPI, polling rate up to 8000 Hz, battery, wheel mode, scrolling, function keys, key locks, brightness |
| **Razer**, mice and keyboards | DPI stages, polling rate up to 8000 Hz, battery, wheel mode, light brightness, sleep time |
| **SteelSeries**, 76 mouse models (Aerox, Prime, Rival, Sensei) | DPI, polling rate, button actions, light colors, battery, sleep time |
| **ASUS ROG**, 10 mouse models (such as Chakram, Gladius II, Keris Wireless) | Profiles, DPI, polling rate, button response, angle snapping, button actions, lights |
| **Keychron and other keyboards with VIA** | Light brightness, effect, speed and color |
| **Lights from most brands**, including Corsair, MSI, Gigabyte and G.Skill | Color, effect, zones, speed and brightness, through [OpenRGB](https://openrgb.org) |
| **Headsets** from Logitech, SteelSeries, Corsair, HyperX and others | Sidetone, battery, equalizer preset and more, through [HeadsetControl](https://github.com/Sapd/HeadsetControl) |
| **Displays with DDC/CI** | Brightness, contrast, sharpness, color balance, volume and refresh rate |
| **Any mouse or keyboard** | Windows pointer and keyboard settings |

Other devices are listed as recognized. Open the device and select **Request support** to send its details.

> **Early release.** The device support was built from published protocol information and tested with simulated devices. No model has been confirmed on real hardware yet. Please [report](https://github.com/M4TDOA/Koannecta/issues/new?template=device.yml) what works and what does not.

## Installation

1. Download and run `Koannecta-Setup.exe` from the [latest release](https://github.com/M4TDOA/Koannecta/releases/latest). Administrator rights are not required. Koannecta is not code-signed, so Windows SmartScreen may display a warning.
2. Close the brand's own software (Synapse, G HUB, GG or Armoury Crate). Two programs controlling one device interfere with each other.
3. For lighting, open **Lighting** and select **Install lighting engine**. This downloads the official OpenRGB release and verifies its SHA-256 checksum.
4. For headsets, open **Settings** and follow the steps under **Headsets**.

Requires Windows 10 version 1809 or later, or Windows 11, 64-bit.

## Limitations

- Firmware updates, macros and profiles stored inside Logitech and Razer devices are not supported. Use the brand's software for those.
- Logitech gaming mice use either their own memory or Koannecta. Changing DPI or polling rate switches the mouse to Koannecta until it loses power.
- SteelSeries mice and most headsets cannot report their settings, so Koannecta shows the last values it sent.
- Button actions can be changed on SteelSeries and ASUS mice only.
- Memory and motherboard lights need the lighting engine to run with administrator access. Memory also needs the PawnIO driver.
- Koannecta changes real device settings. It never writes firmware.

## System changes and privacy

- Stores settings and the lighting engine in `%APPDATA%\ca.m4tdoa.koannecta`.
- **Start with Windows** adds one entry to the current user's startup programs.
- Koannecta does not collect or transmit any data. It downloads OpenRGB only when you ask for it.

## Building from source

| Folder | Contents |
| --- | --- |
| `src/drivers/` | Rust: one file for each device protocol |
| `src/` | Rust: devices, profiles, lighting, Windows settings and the application window (Tauri) |
| `ui/` | User interface (JavaScript, no build step) |
| `data/` | SteelSeries model table, generated by `tools/steelseries.py` |
| `tools/` | `check` lists the connected devices, `demo` runs the app with simulated devices in a browser |
| `installer/` | NSIS installer |
| `docs/` | Website |

On Ubuntu, with Rust, `mingw-w64`, `nsis`, `libwebkit2gtk-4.1-dev`, `libxdo-dev` and `libudev-dev`:

```sh
rustup target add x86_64-pc-windows-gnu
cargo build --release --bin koannecta --target x86_64-pc-windows-gnu
sh installer/package.sh
```

Tests: `cargo test`. To try the interface without any devices: `cargo run --bin demo`, then open `http://127.0.0.1:8099`.

## Credits

Developed by [M4TDOA](https://github.com/M4TDOA) and released under the [MIT license](LICENSE).
Built on the work of [rivalcfg](https://github.com/flozz/rivalcfg) (SteelSeries models) and [libratbag](https://github.com/libratbag/libratbag) (ASUS mice). Uses [Tauri](https://tauri.app), [hidapi](https://github.com/ruabmbua/hidapi-rs) and the Figtree typeface. [OpenRGB](https://openrgb.org) (GPL-2.0) and [HeadsetControl](https://github.com/Sapd/HeadsetControl) (GPL-3.0) are separate programs. See [Licenses.txt](Licenses.txt) for details.

Not made or endorsed by the brands mentioned. Their names are only used to say what Koannecta works with.
