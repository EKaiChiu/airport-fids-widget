<div align="center">

# Airport FIDS Widget

[简体中文](./README.md) | [English](./README_EN.md)

A compact, classic airport FIDS flight board widget for your Windows desktop.

[![Version](https://img.shields.io/badge/version-1.0.0-00b4ff?style=flat-square)](./package.json)
[![License: MIT](https://img.shields.io/badge/license-MIT-e2d810?style=flat-square)](./LICENSE)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11-0d2569?style=flat-square)](https://tauri.app/)

</div>

---

## Screenshots

![Main Board Preview](./docs/screenshots/main-board.png)

<p align="center">
  <img src="./docs/screenshots/settings.png" alt="Preferences Preview" width="49%" />
  <img src="./docs/screenshots/tray-menu.png" alt="Tray Menu Preview" width="49%" />
</p>

---

## Why This Widget

- **Ready out of the box**: Built-in keyless live feeds for `HKG`, `PVG`, and `SHA`.
- **Lightweight**: Built with Tauri v2 and Rust (~`30 MB` idle RAM; settings window is destroyed on close).
- **Stays out of your way**: Sits on the desktop bottom layer with no taskbar button, plus optional hover auto-hide and fullscreen auto-sleep.

---

## Highlights

- **Palettes × Layouts**: Mix 4 color palettes (`HKG`, `HND`, `FRA`, `OLED`) with 3 layout skeletons (`Classic`, `Split-Flap`, `ATC`), plus opacity, solid mode, continuous scaling (`75%–150%`), and alliance logo styles.
- **5,300+ Offline Airport Code Search**: Search by 3-letter IATA airport/city code (e.g. `SHA` → `SHA` + `PVG`) or exact 4-letter ICAO code (e.g. `ZGSZ` → `SZX`).
- **Real SkyLink Quota Tracking**: Displays live remaining quota and reset countdown from response headers, with automatic cooldown protection on rate limits.
- **Decoupled Languages**: Keep the board in English while tray menus and preferences stay in your native language (or vice versa).
- **Cached-Only Multi-Airport Rotation**: Cycle through locally cached airports every `15s / 30s / 60s` with zero extra API calls.

---

## Quick Start

### Option 1: Download Release (Recommended)

Grab the latest build from [Releases](https://github.com/YOUR_USERNAME/airport-fids-widget/releases):

- **Installer**: `Airport FIDS_1.0.0_x64-setup.exe`
- **Portable**: `airport-fids-widget.exe`

> `HKG`, `PVG`, and `SHA` work immediately without an API key. For other airports, add your SkyLink API Key under **Tray → Settings... → API**.

### Option 2: Build From Source

Requires Windows 10/11 (x64), Node.js 18+, and the Rust toolchain.

```bash
npm install
npm run tauri dev                  # Run in development
npm run tauri build -- --bundles nsis  # Build Release installer & exe
```

---

## Data & Privacy

All settings, caches, and quota records stay strictly local:

```text
%APPDATA%\com.flightdata.fids-widget\
```

> **Security notice**: Never commit `config.json`, `.env`, or `*.key` files containing real API keys to a public repository.

---

## Architecture

For internal details on caching, flight status transitions, fullscreen detection, and multi-DPI windowing, see [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md).

## License

Released under the [MIT License](./LICENSE).
