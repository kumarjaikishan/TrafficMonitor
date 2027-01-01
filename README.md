<div align="center">

<img src="screenshots/app_icon.png" alt="TrafficMonitor by webnex labs" width="88" height="88" />

# TrafficMonitor by webnex labs

**Ultra-lightweight, privacy-first Windows network speed, CPU, and RAM monitor written from scratch in pure Rust.**

Native Win32 + Direct2D/DirectWrite · **640 KB** single portable `.exe` · **Zero telemetry** · **No .NET / No WebView / No kernel drivers**

[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20(x64)-0078D6?style=flat-square)](release/TrafficMonitor.exe)
[![Language](https://img.shields.io/badge/Built%20with-Rust%20%2B%20Win32%20%2F%20Direct2D-DEA584?style=flat-square)](Cargo.toml)
[![Binary Size](https://img.shields.io/badge/Binary-640%20KB%20Portable-10B981?style=flat-square)](release/TrafficMonitor.exe)
[![Privacy](https://img.shields.io/badge/Telemetry-Zero%20Data%20Collection-2563EB?style=flat-square)](#privacy--security)
[![License](https://img.shields.io/badge/License-MIT-64748B?style=flat-square)](LICENSE)

</div>

---

## Download & Run (Portable — No Installer)

Anyone can run **TrafficMonitor by webnex labs** immediately with zero installation or admin rights:

1. Download **[`release/TrafficMonitor.exe`](https://github.com/kumarjaikishan/TrafficMonitor/raw/main/release/TrafficMonitor.exe)** (640 KB standalone executable — no DLLs required), or grab the latest build from **[GitHub Releases](https://github.com/kumarjaikishan/TrafficMonitor/releases)**.
2. Double-click `TrafficMonitor.exe` — the **Floating Main Window** opens immediately above the taskbar (with the system tray icon).
3. Right-click the widget, taskbar strip, or tray icon and click **`Settings & Skins…`** to configure all skins, themes, taskbar strip, units, decimals, fonts, and updates.

> **Verify integrity (optional):**
> ```powershell
> Get-FileHash .\TrafficMonitor.exe -Algorithm SHA256
> ```
> Compare against [`release/SHA256SUMS.txt`](release/SHA256SUMS.txt):
> ```
> 55492AD86EF6CC6B8E1B77B5804117F72041CF92BAF9407B9B521540B956C229  TrafficMonitor.exe
> ```

> **Tip:** Launch directly into the Settings & Skins window anytime with:
> ```powershell
> .\TrafficMonitor.exe --gallery
> ```

---

## Privacy & Security

This project was rewritten from scratch in **English, auditable Rust** specifically for performance, memory safety, and peace of mind:

- **Zero data collection / zero telemetry** — no analytics, no crash reporters, no tracking IDs, no ads.
- **Optional GitHub-only update check** — uses native Windows WinHTTP solely to query `api.github.com/repos/kumarjaikishan/TrafficMonitor/releases/latest` (never sends user or system data). Prompts before downloading, verifies **mandatory SHA-256 via Windows BCrypt** against `SHA256SUMS.txt`, and can be toggled off anytime in **Settings → `Updates`**.
- **Zero kernel drivers & no admin rights required** — uses only documented, read-only standard Windows APIs (`GetIfTable2`, `GetSystemTimes`, `GlobalMemoryStatusEx`).
- **Zero DLL injection into `explorer.exe`** — the Windows 11 taskbar strip runs safely in its own isolated window alongside the system tray.
- **No external runtime dependencies** — no `.NET Framework`, no `LibreHardwareMonitorLib.dll`, no `WebView2`, no Electron.
- **100% local configuration** — settings are stored strictly on your PC at `%APPDATA%\TrafficMonitor\config.json`.
- **Reproducible CI builds** — see [`.github/workflows/release.yml`](.github/workflows/release.yml) for automated clean Windows builds from source.

---

## Screenshots

### Floating Taskbar-Companion Bar
Compact horizontal bar rendered with Direct2D/DirectWrite tabular numerals (`tnum`), crisp vector arrows, and semantic load indicators (neutral → amber ≥ 75% → rose ≥ 90%):

![Floating Bar](screenshots/floating_bar.png)

### Skins & Appearance Gallery — Neumorphic Light (`Soft Light`)
All **15 built-in procedural Direct2D skins** (including **Neumorphic**, **Claymorphic**, and **Glassmorphic** in both Light & Dark!) previewed live with real system metrics, 7 surface themes, and 6 accent colors:

![Skins Gallery — Neumorphic Light](screenshots/skins_soft_light.png)

### Skins & Appearance Gallery — Neumorphic Dark (`Soft Dark`)

![Skins Gallery — Neumorphic Dark](screenshots/skins_soft_dark.png)

### Surface Themes — `Warm Sakura` & `Soft Mint`

![Skins Gallery — Warm Sakura](screenshots/skins_warm_sakura.png)

![Skins Gallery — Soft Mint](screenshots/skins_soft_mint.png)

### Taskbar Strip Customization (`Taskbar` Tab)
Live Windows 11 taskbar preview with **Background (`None` / `Hover Only` / `Frosted` / `Solid`)**, **Color Mode (`Theme` / `Mono` / `Accent`)**, **Border**, **Mini CPU/RAM Meters**, **Gap From Tray**, **Layout (`2-Row` / `Single Row`)**, independent **CPU/RAM** toggles, and independent **Taskbar Font Size**:

![Taskbar Strip Settings](screenshots/settings_taskbar.png)

### Display & Unit Settings
Independent toggles to run **both**, **only the Floating Main Window**, or **only the Taskbar Strip (near clock / Wi-Fi)** — with separate **CPU / RAM** toggles for each, **Bytes vs. Bits**, **0–3 decimal places**, short units, refresh rate, opacity, fullscreen auto-hide, and startup toggle:

![Display & Units Settings](screenshots/settings_display.png)

### Typography Settings
Live font preview with **font size stepper (`8.5`–`18.0 pt`)**, **Regular / Medium / SemiBold / Bold** weights, **Italic** toggle, and installed system font selector:

![Typography Settings](screenshots/settings_typography.png)

### Built-in Auto-Updater (`Updates` Tab)
Lightweight native **WinHTTP + BCrypt SHA-256** updater — checks GitHub Releases silently on startup (toggleable), prompts before installing, verifies checksums, and swaps `TrafficMonitor.exe` cleanly in place:

![Updates Tab — Soft Light](screenshots/settings_updates.png)

![Updates Tab — Dark](screenshots/settings_updates_dark.png)

---

## Built-in Skins (15 Procedural Direct2D Layouts)

Every skin is drawn procedurally in pure Rust using Direct2D/DirectWrite — zero external image packs, razor-sharp at any DPI (`100%`–`200%`). Standard flat skins (**Compact Bar**, **Minimal Net**, **Classic Dual-Row**, **Radial Gauges**, **Telemetry Graph**) always stay crisp & flat even when `Soft Light` / `Soft Dark` is selected as the Settings surface theme.

| Skin | Style | Description |
| --- | --- | --- |
| **Compact Bar** *(default)* | Clean flat | Single-row horizontal bar with inline CPU & RAM meters |
| **Minimal Net** | Net-only flat | Download & upload speeds only — minimal footprint |
| **Classic Dual-Row** | 2-line flat | Compact 2-line stacked speeds + CPU/RAM |
| **Neumorphic** | Soft-UI bevel | Sculpted dual-bevel card with extruded arrow medallions & inset meter troughs (Light & Dark) |
| **Claymorphic** | 3D soft clay | Puffy pillow card with specular cushion highlight & plump pastel CPU/RAM pills (Light & Dark) |
| **Glassmorphic** | Crystal frost | Frosted glass with diagonal specular sheen, luminous refraction rim & frosted sub-pills (Light & Dark) |
| **Soft Mint** | Botanical | Cream-mint frame with glowing green rim & leaf illustration |
| **Blossom Rose** | Floral rose | Pearl-blush frame with rose border & cherry blossoms |
| **Warm Sakura** | Cream sakura | Warm parchment gradient with sakura branch & falling petals |
| **Starlight Night** | Cosmic night | Deep twilight navy with crescent moon, ringed planet & stars |
| **Horizon Blue** | Blue glass | Deep-blue directional gradient with angled geometric light planes |
| **Metro Blocks** | Color blocks | Bold 3-block panel (slate network, blue CPU, green RAM) |
| **Blueprint HUD** | Navy HUD | Navy-slate card with cyan rules, corner ticks & vector chip/RAM icons |
| **Radial Gauges** | Arc gauges | Circular CPU & RAM arc gauges with stacked speeds & session total |
| **Telemetry Graph** | Live graph | Live dual-series 40-sample bandwidth sparkline with peak scale & CPU/RAM footer |

### Surface Themes (7) & Accent Colors (6)
- **Themes:** `System` · `Dark` · `Light` · `Soft Light` (Neumorphic Light) · `Soft Dark` (Neumorphic Dark) · `Warm Sakura` · `Soft Mint`
- **Accents:** `Slate` · `Mono` · `Emerald` · `Amber` · `Ocean` · `Sunset`

---

## Key Features

- **Dual independent display modes** — Keep **both**, only the **Floating Main Window**, or only the **Taskbar Strip** (docked flush beside the Windows clock/Wi-Fi tray area)
- **Independent CPU & RAM toggles** — Show CPU/RAM in the Main Window while hiding them in the Taskbar Strip (or vice versa)
- **Full speed formatting control** — `Auto / KB / MB` scale, `Bytes (B/s)` vs. `Bits (bps)`, **0–3 decimal places**, `Show Unit`, `Short Unit (K/M/G)`, `Space Before Unit`, and `Swap ↑ / ↓`
- **Live typography customization** — Font family picker (enumerates installed Windows fonts), size stepper (`8.5`–`18.0 pt`), weights (`Regular` / `Medium` / `SemiBold` / `Bold`), and `Italic`
- **Smart desktop integration** — Per-Monitor DPI v2 aware, magnetic work-area edge snapping, position lock, fullscreen auto-hide (multi-monitor safe), single-instance wake, and automatic tray recovery on `explorer.exe` restart (`TaskbarCreated`)
- **Per-adapter monitoring** — Monitor all active physical adapters or pick a specific network adapter from the right-click menu
- **On-demand Settings UI** — Settings & Skins window is destroyed when closed, keeping idle footprint around **~6 MB private RAM**
- **Launch at startup** — Optional `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` toggle (no admin required)

---

## Controls

| Action | Result |
| --- | --- |
| **Right-click** floating bar, taskbar strip, or tray icon | Open clean menu (`Show Main Window`, `Show Taskbar Window`, `Position`, `Lock Position`, `Auto-hide on Fullscreen`, `Network Adapter`, **`Settings & Skins…`**, `Open Task Manager`, `Launch at Startup`, `Reset Session Totals`, `Exit`) |
| **Left-drag** floating bar *(when unlocked)* | Move anywhere with magnetic snap to screen edges |
| **Double-click** floating bar or taskbar strip | Open Windows Task Manager |
| **Left-click** tray icon | Reveal and bring the floating widget to front |
| **Double-click** tray icon | Open Windows Task Manager |
| **Esc** in Settings window | Close Settings and free its UI memory |

---

## Efficiency Comparison

| Metric | TrafficMonitor by webnex labs (Rust) | Classic C++/MFC Standard |
| --- | --- | --- |
| Executable size | **640 KB** (single `.exe`) | ~1.6 MB + `.NET` DLLs |
| Runtime dependencies | **None** | `.NET Framework` (for hardware sensors) |
| Idle private RAM | **~6 MB** (widget only) | ~5–15 MB Lite / higher with `.NET` |
| Idle CPU | **< 0.1%** | < 1% |
| Telemetry / tracking | **Zero** (optional GitHub update check) | Optional update check |
| UI rendering | Native Direct2D + DirectWrite | GDI / MFC + BMP skins |

> **Note:** On Windows, `Task Manager` / `WorkingSet64` also counts shared OS DLL pages (`d2d1.dll`, `dwrite.dll`, font caches) mapped by Windows across processes; private committed memory for the running widget alone is ~6 MB.

---

## Build from Source

Requires [Rust](https://rustup.rs/) (stable) on Windows 10/11:

```powershell
git clone https://github.com/kumarjaikishan/TrafficMonitor.git
cd TrafficMonitor
cargo build --release
```

Output binary: `target\release\TrafficMonitor.exe`

> **MinGW (`x86_64-pc-windows-gnu`) note:** If your Windows username contains spaces and WinLibs GCC fails with `cannot find default-manifest.o`, install the Windows 10/11 SDK for MSVC (`cargo build --release --target x86_64-pc-windows-msvc`) or pass a GCC `-specs` override excluding `default-manifest.o`.

---

## Configuration Location

Settings are saved atomically as readable JSON to:

```text
%APPDATA%\TrafficMonitor\config.json
```

Delete that file at any time to reset all settings to defaults.

---

## License

Released under the [MIT License](LICENSE). Built from scratch with Rust & [`windows-rs`](https://github.com/microsoft/windows-rs).
