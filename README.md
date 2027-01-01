<div align="center">

<img src="screenshots/app_icon.png" alt="TrafficMonitor by webnex labs" width="88" height="88" />

# TrafficMonitor by webnex labs

**A lightweight, privacy-first Windows network speed, CPU, and RAM monitor.**

[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011-0078D6?style=flat-square)](release/TrafficMonitor.exe)
[![License](https://img.shields.io/badge/License-MIT-64748B?style=flat-square)](LICENSE)

</div>

---

## Download

Portable single-file downloads — no installer and no administrator rights required:

| Edition | Download | Size | Best For |
| --- | --- | ---: | --- |
| **Standard** (`TrafficMonitor.exe`) | **[Download](https://github.com/kumarjaikishan/TrafficMonitor/raw/main/release/TrafficMonitor.exe)** | **811 KB** | Full Settings, 15 skins, Taskbar Strip, Traffic History, and updates |
| **UltraLite** (`TrafficMonitor-UltraLite.exe`) | **[Download](https://github.com/kumarjaikishan/TrafficMonitor/raw/main/release/TrafficMonitor-UltraLite.exe)** | **442 KB** | Minimal offline desktop & taskbar monitor |

All releases are also available on **[GitHub Releases](https://github.com/kumarjaikishan/TrafficMonitor/releases)**.

Checksums are provided in [`release/SHA256SUMS.txt`](release/SHA256SUMS.txt).

---

## Features

- **Floating Widget & Taskbar Strip** — Keep both, only the floating window, or only the taskbar strip next to the system tray.
- **15 Built-in Skins** — Clean flat bars, Neumorphic, Claymorphic, Glassmorphic, botanical/floral themes, gauges, and live graph.
- **7 Themes & 6 Accents** — System, Dark, Light, Soft Light, Soft Dark, Warm Sakura, and Soft Mint.
- **Traffic History** — Daily, weekly, monthly, and yearly download/upload totals with List View, Calendar Heatmap View, Linear/Log scale, and CSV export.
- **Flexible Formatting** — `Auto / KB / MB`, Bytes or Bits, `0–3` decimal places, `↓ / ↑` arrows or `DN / UP` text labels, and independent CPU/RAM toggles.
- **Typography & Rendering** — Pick font family, size, weight, italic, and switch between `GDI (Lite)` and `Direct2D` anytime.
- **Smart Behavior** — Fullscreen auto-hide, edge snapping, position lock, adapter picker, DPI scaling, and optional launch at startup.
- **Optional Updates** — Check for new releases on startup and prompt before downloading or installing.

---

## Privacy & Security

- **No data collection** — zero analytics, ads, or tracking.
- **No admin rights** — read-only standard Windows monitoring.
- **Local storage** — settings and history stay on your PC.
- **Optional update check** — only checks GitHub Releases if enabled in **Settings → Updates**.

---

## Screenshots

### Floating Widget & Skins
![Skins Gallery — Light](screenshots/skins_soft_light.png)

![Skins Gallery — Dark](screenshots/skins_soft_dark.png)

![Skins Gallery — Warm Sakura](screenshots/skins_warm_sakura.png)

![Skins Gallery — Soft Mint](screenshots/skins_soft_mint.png)

### Taskbar Strip Settings
![Taskbar Strip Settings](screenshots/settings_taskbar.png)

### Display & Units
![Display & Units Settings](screenshots/settings_display.png)

### Typography
![Typography Settings](screenshots/settings_typography.png)

### Updates
![Updates](screenshots/settings_updates.png)

---

## Skins

| Skin | Style |
| --- | --- |
| **Compact Bar** *(default)* | Clean single-row bar with CPU & RAM meters |
| **Minimal Net** | Download & upload speeds only |
| **Classic Dual-Row** | Stacked 2-line speeds with CPU & RAM |
| **Neumorphic** | Soft sculpted card (Light & Dark) |
| **Claymorphic** | Soft rounded pillow style (Light & Dark) |
| **Glassmorphic** | Frosted crystal style (Light & Dark) |
| **Soft Mint** | Light botanical mint theme |
| **Blossom Rose** | Soft rose floral theme |
| **Warm Sakura** | Cream sakura blossom theme |
| **Starlight Night** | Dark cosmic night theme |
| **Horizon Blue** | Deep blue gradient card |
| **Metro Blocks** | Color-blocked tiles |
| **Blueprint HUD** | Dark navy HUD layout |
| **Radial Gauges** | Circular CPU & RAM arc gauges |
| **Telemetry Graph** | Live bandwidth curve with peak scale |

---

## Controls

| Action | Result |
| --- | --- |
| **Right-click** widget, taskbar strip, or tray icon | Open menu (`Show Main Window`, `Show Taskbar Window`, `Position`, `Lock Position`, `Auto-hide on Fullscreen`, `Network Adapter`, `Traffic History…`, `Open Task Manager`, `Launch at Startup`, `Reset Session Totals`, **`Settings…`**, `Exit`) |
| **Left-drag** widget *(when unlocked)* | Move anywhere and snap to screen edges |
| **Double-click** widget or taskbar strip | Open Windows Task Manager |
| **Left-click** tray icon | Show and bring the widget to front |
| **Esc** in Settings | Close Settings window |

---

## Build from Source

Requires Rust (stable) on Windows 10/11:

```powershell
git clone https://github.com/kumarjaikishan/TrafficMonitor.git
cd TrafficMonitor
cargo build --release
```

---

## License

Licensed under the [MIT License](LICENSE).
