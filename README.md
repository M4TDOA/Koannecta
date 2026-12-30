<p align="center"><img src="docs/img/icon.png" width="104" alt=""></p>
<h1 align="center">Koannecta</h1>
<p align="center">One open-source Windows app for the settings of your gaming mice, keyboards, headsets, lights and displays, whatever the brand.</p>
<p align="center"><a href="https://github.com/M4TDOA/Koannecta/releases/latest"><b>Download</b></a> &nbsp; <a href="https://m4tdoa.github.io/Koannecta/"><b>Website</b></a></p>

![A mouse page with DPI stages, polling rate and wheel settings](docs/img/mouse.webp)

## Features

- **One place for every brand.** Devices appear when you connect them, with the settings each one reports.
- **Profiles.** Keep different settings for different games. A profile can switch on by itself while a program is in front, and everything returns to normal afterwards.
- **No conflicts.** Shows when G HUB, Synapse, GG, Armoury Crate, iCUE, NGENUITY or another brand app is also controlling a device. Close it, stop it from starting with Windows, or turn it back on. Koannecta can also leave those devices alone, or close such apps by itself.
- **Drivers.** Scans the whole computer for missing drivers and updates, and installs them from Windows Update and NVIDIA. For ASUS motherboards, it also gets the newest drivers for that exact board from the maker, verifies their published checksums and starts their setup.
- **Favorites.** Pin devices, and remove devices you do not want to see.
- **Nothing else to install.** The lighting and headset engines set themselves up.
- **Lighting.** Set all lights to one color, or choose effects for each device and zone. Fans, pumps and LED strips on a motherboard's RGB headers can be flashed to find them, then named.
- **Themes.** 13 color themes, or follow Windows.
- **Windows settings.** Pointer speed, mouse acceleration, scrolling, key repeat and the Sticky Keys shortcut.
- **Displays.** Refresh rate, brightness, contrast and color balance.
- **Controller test.** Shows buttons, triggers and stick drift, and tests vibration.
- **Restores settings.** Devices that forget their settings when they lose power get them back when they reconnect.

| Lighting | Profiles |
| --- | --- |
| ![Lighting](docs/img/lighting.webp) | ![Profiles](docs/img/profiles.webp) |
| **RGB headers** | **Known devices** |
| ![RGB headers](docs/img/headers.webp) | ![Known devices](docs/img/known.webp) |
| **GameSir G7 Pro** | **Themes** |
| ![Controller settings](docs/img/controller.webp) | ![The Ocean theme](docs/img/theme-ocean.webp) |
| **Apps** | **Drivers** |
| ![Apps](docs/img/apps.webp) | ![Drivers](docs/img/drivers.webp) |
| **Logitech PRO X2 SUPERSTRIKE** | **Displays** |
| ![Logitech settings](docs/img/logitech.webp) | ![Displays](docs/img/display.webp) |

*Screenshots show simulated devices.*

## Supported devices

What you can change depends on what the maker's device allows.

| Devices | Settings |
| --- | --- |
| **Logitech**, HID++ 2.0 and later | DPI, polling rate up to 8000 Hz, lift-off distance, battery, wheel mode, scrolling, function keys, key locks, brightness |
| **Logitech PRO X2 SUPERSTRIKE** | Also actuation point, rapid trigger and click strength for each main button |
| **Newer Logitech mice with profile format 7 or 8** | Also DPI stages, polling rate, lift-off distance and button actions saved in the mouse |
| **Razer**, mice and keyboards | DPI stages, polling rate up to 8000 Hz, battery, wheel mode, light effects and brightness, gaming mode, sleep time, low battery warning |
| **SteelSeries**, 76 mouse models (Aerox, Prime, Rival, Sensei) | DPI, polling rate, button actions, light colors, battery, sleep time |
| **ASUS ROG**, 10 mouse models (such as Chakram, Gladius II, Keris Wireless) | Profiles, DPI, polling rate, button response, angle snapping, button actions, lights |
| **Keychron and other keyboards with VIA** | Light brightness, effect, speed and color |
| **GameSir G7 Pro**, in its Xbox mode (Zenless Zone Zero, Shadow Ember, Wuchang, White and other editions) | Button actions, stick and trigger dead zones, response curves, hair trigger, vibration, sleep time, charging dock |
| **Lights from most brands**, including Corsair, MSI, Gigabyte and G.Skill | Color, effect, zones, speed and brightness, through [OpenRGB](https://openrgb.org) |
| **Headsets** from Logitech, SteelSeries, Corsair, HyperX and others | Sidetone, battery, equalizer preset and more, through [HeadsetControl](https://github.com/Sapd/HeadsetControl) |
| **Displays with DDC/CI** | Brightness, contrast, sharpness, color balance, volume and refresh rate |
| **Any mouse or keyboard** | Windows pointer and keyboard settings |

**Add devices** has a searchable list of more than 2,000 gaming and office devices, with what Koannecta can do for each. Other devices are listed as recognized. Open the device and select **Request support** to open a report that already has its details.

> **Early release.** The device support was built from published protocol information and tested with simulated devices. No model has been confirmed on real hardware yet. Please [report](https://github.com/M4TDOA/Koannecta/issues/new?template=device.yml) what works and what does not.

## Installation

1. Download and run `Koannecta-Setup.exe` from the [latest release](https://github.com/M4TDOA/Koannecta/releases/latest). Administrator rights are not required. Koannecta is not code-signed, so Windows SmartScreen may display a warning.
2. On first start, Koannecta downloads the official OpenRGB and HeadsetControl releases and verifies their SHA-256 checksums. This can be turned off in **Settings**.
3. If Koannecta says that a brand app also controls a device, close that app. **Apps** has options for this.

Requires Windows 10 version 1809 or later, or Windows 11, 64-bit.

## Limitations

- Firmware updates and macros are not supported. Use the brand's software for those.
- Logitech gaming mice use either their own memory or Koannecta. **Settings source** switches between them. The memory of a mouse is only written when its layout is recognized, and every write is read back and undone if it did not work.
- Some brand apps start again by themselves after closing. Turn off their startup and restart the computer.
- Motherboard drivers can be installed directly for ASUS boards. MSI is asked too, but its website refused the request in testing. For MSI and all other makers, Koannecta links to the website.
- BIOS files are only downloaded. You install them from the BIOS menu.
- A motherboard cannot tell what is plugged into its RGB headers. Parts that share a header through a splitter always look the same.
- On the GameSir G7 Pro, the settings of the profile in use are changed. Profiles are switched on the controller. Polling rate, gyro, triggers as buttons, and keyboard actions still need GameSir Nexus. Every change is read back, and undone if the controller did not keep it.
- SteelSeries mice and most headsets cannot report their settings, so Koannecta shows the last values it sent.
- Button actions can be changed on SteelSeries and ASUS mice, and on supported Logitech mice.
- Memory and motherboard lights need the lighting engine to run with administrator access. Memory also needs the PawnIO driver.
- Koannecta changes real device settings. It never writes firmware.

## System changes and privacy

- Stores settings and the lighting engine in `%APPDATA%\ca.m4tdoa.koannecta`.
- **Start with Windows** adds one entry to the current user's startup programs.
- Turning off a brand app's startup uses the same Windows setting as Task Manager, and sets its services to start manually. Koannecta remembers what it changed, to turn it back on.
- Koannecta does not collect any data. It connects to Codeberg and GitHub for the two engines, and to Windows Update, NVIDIA, and ASUS or MSI when you scan for drivers. ASUS and MSI receive the model name of the motherboard, and NVIDIA the model of the graphics card. The engine downloads can be turned off in **Settings**.

## Code signing policy

Releases are not signed yet. Koannecta is preparing to apply for free code signing provided by [SignPath.io](https://signpath.io), certificate by [SignPath Foundation](https://signpath.org).

- **Author, reviewer and approver:** [M4TDOA](https://github.com/M4TDOA). Changes by anyone else are reviewed before they are merged.
- **Build:** release files are built by [GitHub Actions](.github/workflows/build.yml) from the source code in this repository.
- **Privacy:** Koannecta does not send information to other systems, except for the connections listed under [System changes and privacy](#system-changes-and-privacy).

## Building from source

| Folder | Contents |
| --- | --- |
| `src/drivers/` | Rust: one file for each device protocol |
| `src/` | Rust: devices, profiles, lighting, Windows settings and the application window (Tauri) |
| `ui/` | User interface (JavaScript, no build step) |
| `data/` | SteelSeries model table, generated by `tools/steelseries.py`, and the list of known devices, generated by `tools/catalog.py` |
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

Developed by [M4TDOA](https://github.com/M4TDOA) with [Claude](https://github.com/claude), an AI assistant by Anthropic, and released under the [MIT license](LICENSE).
Built on the work of [rivalcfg](https://github.com/flozz/rivalcfg) (SteelSeries models) and [libratbag](https://github.com/libratbag/libratbag) (ASUS mice). The [Solaar](https://github.com/pwr-Solaar/Solaar) and OpenMouse projects documented the newer Logitech formats. Uses [Tauri](https://tauri.app), [hidapi](https://github.com/ruabmbua/hidapi-rs) and the Figtree typeface. [OpenRGB](https://openrgb.org) (GPL-2.0) and [HeadsetControl](https://github.com/Sapd/HeadsetControl) (GPL-3.0) are separate programs. See [Licenses.txt](Licenses.txt) for details.

Not made or endorsed by the brands mentioned. Their names are only used to say what Koannecta works with.
