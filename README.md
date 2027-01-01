<div align="center">

<img src="screenshots/app_icon.png" alt="TrafficMonitor by webnex labs" width="88" height="88" />

# TrafficMonitor by webnex labs

**Ultra-lightweight, privacy-first Windows network speed, CPU, and RAM monitor written from scratch in pure Rust.**

Pure Win32 GDI default (**all 15 skins @ ~1.45–1.66 MB** Task Manager RAM) + optional Direct2D · **735 KB** single portable `.exe` · **Zero telemetry**

[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20(x64)-0078D6?style=flat-square)](release/TrafficMonitor.exe)
[![Language](https://img.shields.io/badge/Built%20with-Rust%20%2B%20Win32%20GDI%20%2F%20Direct2D-DEA584?style=flat-square)](Cargo.toml)
[![Binary Size](https://img.shields.io/badge/Binary-735%20KB%20Portable-10B981?style=flat-square)](release/TrafficMonitor.exe)
[![Memory](https://img.shields.io/badge/Idle%20RAM-~1.45%20MB%20(GDI)-059669?style=flat-square)](#efficiency-comparison)
[![Privacy](https://img.shields.io/badge/Telemetry-Zero%20Data%20Collection-2563EB?style=flat-square)](#privacy--security)
[![License](https://img.shields.io/badge/License-MIT-64748B?style=flat-square)](LICENSE)

</div>

---

## Download & Run (Portable — Choose Your Edition)

Two standalone executables are published in every release — **zero installation, zero DLLs, zero admin rights**:

| Edition | Download | Size | Idle RAM (Task Mgr) | Best For |
| --- | --- | ---: | ---: | --- |
| **Standard (`TrafficMonitor.exe`)** | **[Download](https://github.com/kumarjaikishan/TrafficMonitor/raw/main/release/TrafficMonitor.exe)** | **735 KB** | **~1.45–1.66 MB** (`GDI`, all **15** skins!) / `~6.3 MB` (`Direct2D`) | Full left-sidebar Settings & Skins UI, all **15 skins natively on pure GDI** (no auto-switch to D2D), auto-updater |
| **UltraLite (`TrafficMonitor-UltraLite.exe`)** | **[Download](https://github.com/kumarjaikishan/TrafficMonitor/raw/main/release/TrafficMonitor-UltraLite.exe)** | **442 KB** | **~1.21 MB** (Main + Taskbar + Tray) | Minimum possible RAM/DLL footprint (`26` DLLs, zero D2D/DWrite/WinHTTP/COM) |

Grab either file directly above or from **[GitHub Releases](https://github.com/kumarjaikishan/TrafficMonitor/releases)**, then double-click to run.

> **Verify integrity (optional):**
> ```powershell
> Get-FileHash .\TrafficMonitor.exe -Algorithm SHA256
> Get-FileHash .\TrafficMonitor-UltraLite.exe -Algorithm SHA256
> ```
> Compare against [`release/SHA256SUMS.txt`](release/SHA256SUMS.txt):
> ```
> BBF2F369EAACDB1CA22FF2E8B0A11C9188C4CB27A0537F3EF749FACACDC03333  TrafficMonitor.exe
> F81F16631F87347A863C6C000DA11E674ED11C6FB9077E7866463DE30C717348  TrafficMonitor-UltraLite.exe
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

### Ultra-Light `GDI (Lite)` Mode (Default — ~1.45 MB RAM)
Pure Win32 GDI with anti-aliased SDF rounded pills, crisp vector arrows (or `DN / UP` text), semantic load indicators (neutral → amber ≥ 75% → rose ≥ 90%), and full Taskbar Strip support — zero Direct2D/WARP overhead at idle:

![GDI Lite Widget](screenshots/gdi_widget.png)

### Floating Taskbar-Companion Bar (`Direct2D` Mode)
Optional Direct2D/DirectWrite rendering mode for the same **15 built-in procedural skins** with tabular numerals (`tnum`), soft shadows, frosted glass, live graphs, and floral illustrations:

![Floating Bar](screenshots/floating_bar.png)

### Skins & Appearance Gallery (15 Live Skins — Real System Metrics)
All **15 built-in procedural skins** (including **Neumorphic**, **Claymorphic**, and **Glassmorphic** in both Light & Dark!) previewed live with real download/upload, CPU, and RAM values, 7 surface themes, and 6 accent colors — running natively on pure `GDI (Lite)` with zero auto-switch to `Direct2D`:

![Skins Gallery — Live Previews](screenshots/skins_soft_light.png)

### Skins & Appearance Gallery — Neumorphic Dark (`Soft Dark`)

![Skins Gallery — Neumorphic Dark](screenshots/skins_soft_dark.png)

### Surface Themes — `Warm Sakura` & `Soft Mint`

![Skins Gallery — Warm Sakura](screenshots/skins_warm_sakura.png)

![Skins Gallery — Soft Mint](screenshots/skins_soft_mint.png)

### Taskbar Strip Customization (`Taskbar` Tab)
Live Windows 11 taskbar preview with **Background (`None` / `Hover Only` / `Frosted` / `Solid`)**, **Color Mode (`Theme` / `Mono` / `Accent`)**, **Border**, **Mini CPU/RAM Meters**, **Gap From Tray**, **Layout (`2-Row` / `Single Row`)**, independent **CPU/RAM** toggles, and independent **Taskbar Font Size**:

![Taskbar Strip Settings](screenshots/settings_taskbar.png)

### Display, Rendering & Units Settings (`GDI / Direct2D` + `DN / UP` Labels)
Switch between **`GDI (Lite)`** (`~1.45 MB`) and **`Direct2D`** (`~6 MB`), toggle **`↓ / ↑ Arrows`** vs. **`DN / UP Text`**, control **Bytes vs. Bits**, **0–3 decimal places**, short units, CPU/RAM toggles (all skins compact tightly when hidden!), refresh rate, opacity, fullscreen auto-hide, and startup:

![Display & Units Settings](screenshots/settings_display.png)

### Typography Settings
Live font preview with **font size stepper (`8.5`–`18.0 pt`)**, **Regular / Medium / SemiBold / Bold** weights, **Italic** toggle, and installed system font selector:

![Typography Settings](screenshots/settings_typography.png)

### Built-in Auto-Updater (`Updates` Tab)
Lightweight native **WinHTTP + BCrypt SHA-256** updater — checks GitHub Releases silently on startup (toggleable), prompts before installing, verifies checksums, and swaps `TrafficMonitor.exe` cleanly in place:

![Updates Tab — Soft Light](screenshots/settings_updates.png)

![Updates Tab — Dark](screenshots/settings_updates_dark.png)

---

## Built-in Skins (15 Procedural Layouts — Pure GDI + Optional Direct2D)

Every skin is drawn procedurally in pure Rust — zero external `.bmp` packs, razor-sharp at any DPI (`100%`–`200%`). All **15 skins** run natively on pure **`GDI (Lite)`** using cached static background DIB layers (`~1.45–1.66 MB` Task Manager RAM), and you can optionally switch to **`Direct2D`** anytime in **Display & Units**. Standard flat skins (**Compact Bar**, **Minimal Net**, **Classic Dual-Row**, **Radial Gauges**, **Telemetry Graph**) always stay crisp & flat even when `Soft Light` / `Soft Dark` is selected as the Settings surface theme.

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
- **Dual rendering engine (`GDI (Lite)` default + optional `Direct2D`)** — **All 15 skins** run natively on pure GDI with cached static background layers at **`~1.45–1.66 MB`** RAM (never auto-switches to `Direct2D`!). Switch manually to `Direct2D` anytime in **Display & Units**
- **Out-of-process Settings & Skins UI** — Left-sidebar Settings runs in a separate `--settings-ui` helper process with live sync; closing it immediately frees 100% of Direct2D + WinHTTP/TLS RAM
- **`↓ / ↑ Arrows` or `DN / UP Text` labels** — Switch speed direction indicators anytime in **Display & Units** (applies to Main Widget, Taskbar Strip, and skins)
- **Tight dynamic sizing** — Turning off CPU and/or RAM shrinks every skin cleanly (including `Warm Sakura`, `Soft Mint`, `Blossom Rose`, `Starlight Night`, `Neumorphic`, `Claymorphic`, and `Glassmorphic`) with zero wasted space
- **Full speed formatting control** — `Auto / KB / MB` scale, `Bytes (B/s)` vs. `Bits (bps)`, **0–3 decimal places**, `Show Unit`, `Short Unit (K/M/G)`, `Space Before Unit`, and `Swap ↑ / ↓`
- **Live typography customization** — Font family picker (enumerates installed Windows fonts), size stepper (`8.5`–`18.0 pt`), weights (`Regular` / `Medium` / `SemiBold` / `Bold`), and `Italic`
- **Smart desktop integration** — Per-Monitor DPI v2 aware, magnetic work-area edge snapping, position lock, fullscreen auto-hide (multi-monitor safe), single-instance wake, and automatic tray recovery on `explorer.exe` restart (`TaskbarCreated`)
- **Per-adapter monitoring** — Monitor all active physical adapters or pick a specific network adapter from the right-click menu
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

| Metric | **UltraLite** (`.exe`, Pure GDI) | **Standard** (`GDI` default) | **Standard** (`Direct2D` mode) | Classic C++/MFC 32-bit |
| --- | --- | --- | --- | --- |
| Executable size | **442 KB** | **735 KB** | **735 KB** | ~1.6 MB + `.NET` DLLs |
| Loaded DLLs | **26** | **32** | 42 | — |
| Idle Task Manager `Memory` | **~1.21 MB** (Main + Taskbar + Tray) | **~1.45–1.66 MB** (all 15 skins + Taskbar) | ~6.3 MB | ~2.0–3.0 MB (`~5.0 MB` w/ Settings) |
| Idle `PrivateBytes` | **~1.72 MB** | **~2.00–2.19 MB** | ~10.0 MB | — |
| Idle CPU | **< 0.1%** | **< 0.1%** | < 0.4% | < 1% |
| Auto-updater / network calls | **None (100% offline)** | Optional out-of-proc GitHub check | Optional | Optional |
| UI / Skins | Compact & Dual-Row, 5 themes, Taskbar Strip, `DN/UP`, tray menu | All **15** skins natively on pure GDI + out-of-proc Settings UI | All **15** skins on Direct2D | GDI / MFC + BMP skins |

> **Note:** On Windows, `WorkingSet64` includes shared OS DLL pages mapped across processes. Measured Task Manager `Memory` (`WorkingSetPrivate`) is **~1.21 MB** on `UltraLite`, **~1.45–1.66 MB** on `Standard` (`GDI` default, all 15 skins), and **~6.3 MB** in optional `Direct2D` mode.

---

## Build from Source

Requires [Rust](https://rustup.rs/) (stable) on Windows 10/11:

```powershell
git clone https://github.com/kumarjaikishan/TrafficMonitor.git
cd TrafficMonitor
cargo build --release
```

Output binaries: `target\release\TrafficMonitor.exe` and `target\release\TrafficMonitor-UltraLite.exe`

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
