<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/banner-dark.svg">
  <img src="docs/banner-light.svg" alt="MarsDisplay" width="100%">
</picture>

**English** · [Italiano](README.it.md)

[![Release](https://img.shields.io/github/v/release/zChronoX/MarsDisplay?style=flat-square&label=Release&color=15181C)](https://github.com/zChronoX/MarsDisplay/releases/latest)
[![Platform](https://img.shields.io/badge/Windows-10%20%7C%2011-15181C?style=flat-square&logo=windows&logoColor=white)](#requirements)
[![Rust](https://img.shields.io/badge/Rust-native-15181C?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![License](https://img.shields.io/badge/License-MIT-15181C?style=flat-square)](LICENSE)

A lightweight replacement for the stock software of the **Mars Gaming MC-3TCORELCD** case display.<br>
One small executable, no installer, no admin rights.

</div>

---

<table>
  <tr>
    <td align="center" width="25%"><img src="docs/panel-dark.png" alt="Panel, dark theme" width="100%"></td>
    <td align="center" width="25%"><img src="docs/panel-light.png" alt="Panel, light theme" width="100%"></td>
    <td align="center" width="50%"><img src="docs/settings-dark.png" alt="Settings window" width="100%"></td>
  </tr>
  <tr>
    <td align="center"><sub>Panel · dark</sub></td>
    <td align="center"><sub>Panel · light</sub></td>
    <td align="center"><sub>Settings window with live preview</sub></td>
  </tr>
</table>

## Features

- **CPU and GPU gauges** with temperature, load, power and clock; the scale turns orange above 80 °C.
- **Your hardware by name**: CPU model and cores, motherboard and chipset, RAM type with its real speed, GPU bus.
- **Memory, disk C:, network** throughput and ping.
- **Weather** for any city, with an icon for the current conditions.
- **Now playing** from Spotify, YouTube Music, browsers and any app that uses Windows media controls.
- **Dark and light themes**, optional image or animated GIF background, four orientations.
- **English and Italian**, following the Windows language until you choose one.
- **Light on resources**: the panel is redrawn only when something changes (about 0.7 ms per frame), and nothing is drawn while the panel is unplugged and the window is closed.

## Requirements

| | |
|---|---|
| **System** | Windows 10 or 11, 64-bit |
| **Case** | Mars Gaming MC-3TCORELCD (HLVMAX `33C3:F101` controller). MacroSilicon MS9132 panels are also supported with `libusb0.dll`. |
| **CPU temperature and power** | [MSI Afterburner](https://www.msi.com/Landing/afterburner/graphics-cards) running, with *CPU temperature* and *CPU power* enabled in *Settings → Monitoring*. [HWiNFO](https://www.hwinfo.com) with *Shared Memory Support* works as a fallback. |
| **GPU data** | NVIDIA driver (read through NVML). |

## Getting started

1. Download `MarsDisplay-1.0.0-windows-x64.zip` from [Releases](https://github.com/zChronoX/MarsDisplay/releases/latest) and extract it anywhere.
2. Run `MarsDisplay.exe`. It lives in the system tray: left-click the icon for the preview and settings.
3. Set your weather location and turn on **Startup → With Windows**.

Settings are saved in `%APPDATA%\MarsDisplay\config.toml`. To keep them next to the executable instead (portable use), create an empty `config.toml` in the same folder.

## Command line

| Command | Description |
|---|---|
| `MarsDisplay.exe --sensors` | Shows what is read from Afterburner, HWiNFO and Windows |
| `MarsDisplay.exe --list-devices` | Lists the connected panel controllers |
| `MarsDisplay.exe --snapshot out.png [--theme light] [--lang en]` | Saves the panel as an image |
| `MarsDisplay.exe --minimized` | Starts in the tray |
| `MarsDisplay.exe --help` | All options |

## Building from source

```powershell
rustup target add x86_64-pc-windows-gnu
cargo build --release --features gui-subsystem
# target\release\MarsDisplay.exe
```

Without `--features gui-subsystem` the executable keeps a console window, which is handy for debugging. The icon and version information are embedded when `windres` (MinGW) is available.

<details>
<summary>Project layout</summary>

```text
src/
├── app.rs          shared state and the panel worker
├── config.rs       settings (config.toml)
├── i18n.rs         English and Italian texts
├── display/        USB output: HLVMAX serial, MS9132
├── render/         panel layout, text, icons, drawing primitives
├── telemetry/      Afterburner, HWiNFO, NVML, Windows counters, hardware info, weather
├── media/          now playing (Windows media controls)
└── ui/             tray and settings window
assets/             fonts, icon, resources
docs/               images used in this README
```

</details>

## Privacy

MarsDisplay only connects to [Open-Meteo](https://open-meteo.com) for the weather and pings `1.1.1.1` for the latency reading (changeable with `ping_host` in `config.toml`). It collects and sends nothing else.

## Acknowledgements

- [Google Sans Flex](https://fonts.google.com/specimen/Google+Sans+Flex), SIL Open Font License ([assets/fonts/OFL.txt](assets/fonts/OFL.txt))
- Weather data by [Open-Meteo.com](https://open-meteo.com), CC BY 4.0
- Sensor data from [MSI Afterburner](https://www.msi.com/Landing/afterburner/graphics-cards) and [HWiNFO](https://www.hwinfo.com) shared memory

MarsDisplay is an independent project, not affiliated with or endorsed by Mars Gaming. All trademarks belong to their owners.

## License

[MIT](LICENSE) © 2026 Giovanni
