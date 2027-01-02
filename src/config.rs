use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RenderMode {
    /// Pure Win32 GDI + SDF anti-aliased pill (~1–2 MB idle RAM, supports Main + Taskbar).
    #[default]
    Gdi,
    /// Full Direct2D/DirectWrite pipeline (~6 MB idle RAM, unlocks all 15 skins).
    Direct2d,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SkinKind {
    #[default]
    CompactBar,
    MinimalNet,
    DualRow,
    NeumorphCard,
    ClayCard,
    GlassCard,
    SoftMint,
    BlossomRose,
    WarmSand,
    Starlight,
    FluentBlue,
    MetroTiles,
    BlueprintHud,
    RadialGauges,
    TelemetryGraph,
    VerticalCard,
    ClassicGrid,
}

impl SkinKind {
    /// Curated 15 skins shown in the balanced 3×5 visual gallery.
    pub const ALL: [SkinKind; 15] = [
        SkinKind::CompactBar,
        SkinKind::MinimalNet,
        SkinKind::DualRow,
        SkinKind::NeumorphCard,
        SkinKind::ClayCard,
        SkinKind::GlassCard,
        SkinKind::SoftMint,
        SkinKind::BlossomRose,
        SkinKind::WarmSand,
        SkinKind::Starlight,
        SkinKind::FluentBlue,
        SkinKind::MetroTiles,
        SkinKind::BlueprintHud,
        SkinKind::RadialGauges,
        SkinKind::TelemetryGraph,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            SkinKind::CompactBar => "Compact Bar",
            SkinKind::MinimalNet => "Minimal Net",
            SkinKind::DualRow => "Classic Dual-Row",
            SkinKind::NeumorphCard => "Neumorphic",
            SkinKind::ClayCard => "Claymorphic",
            SkinKind::GlassCard => "Glassmorphic",
            SkinKind::SoftMint => "Soft Mint",
            SkinKind::BlossomRose => "Blossom Rose",
            SkinKind::WarmSand => "Warm Sakura",
            SkinKind::Starlight => "Starlight Night",
            SkinKind::FluentBlue => "Horizon Blue",
            SkinKind::MetroTiles => "Metro Blocks",
            SkinKind::BlueprintHud => "Blueprint HUD",
            SkinKind::RadialGauges => "Radial Gauges",
            SkinKind::TelemetryGraph => "Telemetry Graph",
            SkinKind::VerticalCard => "Vertical Card",
            SkinKind::ClassicGrid => "Classic Grid",
        }
    }

    pub const fn subtitle(self) -> &'static str {
        match self {
            SkinKind::CompactBar => "Clean flat",
            SkinKind::MinimalNet => "Net-only flat",
            SkinKind::DualRow => "2-line flat",
            SkinKind::NeumorphCard => "Soft-UI bevel",
            SkinKind::ClayCard => "3D soft clay",
            SkinKind::GlassCard => "Crystal frost",
            SkinKind::SoftMint => "Botanical",
            SkinKind::BlossomRose => "Floral rose",
            SkinKind::WarmSand => "Cream sakura",
            SkinKind::Starlight => "Cosmic night",
            SkinKind::FluentBlue => "Blue glass",
            SkinKind::MetroTiles => "Color blocks",
            SkinKind::BlueprintHud => "Navy HUD",
            SkinKind::RadialGauges => "Arc gauges",
            SkinKind::TelemetryGraph => "Live graph",
            SkinKind::VerticalCard => "Stacked card",
            SkinKind::ClassicGrid => "2×2 panel",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ColorStyle {
    #[default]
    Slate,
    Monochrome,
    Emerald,
    Amber,
    Ocean,
    Sunset,
}

impl ColorStyle {
    pub const ALL: [ColorStyle; 6] = [
        ColorStyle::Slate,
        ColorStyle::Monochrome,
        ColorStyle::Emerald,
        ColorStyle::Amber,
        ColorStyle::Ocean,
        ColorStyle::Sunset,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            ColorStyle::Slate => "Slate",
            ColorStyle::Monochrome => "Mono",
            ColorStyle::Emerald => "Emerald",
            ColorStyle::Amber => "Amber",
            ColorStyle::Ocean => "Ocean",
            ColorStyle::Sunset => "Sunset",
        }
    }

    pub const fn swatch_hex(self) -> u32 {
        match self {
            ColorStyle::Slate => 0x60A5FA,
            ColorStyle::Monochrome => 0xA1A1AA,
            ColorStyle::Emerald => 0x34D399,
            ColorStyle::Amber => 0xF59E0B,
            ColorStyle::Ocean => 0x38BDF8,
            ColorStyle::Sunset => 0xF97316,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    System,
    Dark,
    Light,
    NeumorphLight,
    NeumorphDark,
    WarmSakura,
    SoftMint,
}

impl ThemeMode {
    pub const fn label(self) -> &'static str {
        match self {
            ThemeMode::System => "System",
            ThemeMode::Dark => "Dark",
            ThemeMode::Light => "Light",
            ThemeMode::NeumorphLight => "Soft Light",
            ThemeMode::NeumorphDark => "Soft Dark",
            ThemeMode::WarmSakura => "Warm Sakura",
            ThemeMode::SoftMint => "Soft Mint",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TaskbarBgMode {
    /// Fully transparent — no background pill ever.
    None,
    /// Transparent at rest, soft hover pill on mouseover.
    #[default]
    Hover,
    /// Translucent frosted pill matching taskbar theme.
    Frosted,
    /// Crisp solid pill matching taskbar theme.
    Solid,
}

impl TaskbarBgMode {
    pub const ALL: [TaskbarBgMode; 4] = [
        TaskbarBgMode::None,
        TaskbarBgMode::Hover,
        TaskbarBgMode::Frosted,
        TaskbarBgMode::Solid,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            TaskbarBgMode::None => "None",
            TaskbarBgMode::Hover => "Hover Only",
            TaskbarBgMode::Frosted => "Frosted",
            TaskbarBgMode::Solid => "Solid",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TaskbarColorMode {
    #[default]
    Theme,
    Monochrome,
    Accent,
}

impl TaskbarColorMode {
    pub const ALL: [TaskbarColorMode; 3] = [
        TaskbarColorMode::Theme,
        TaskbarColorMode::Monochrome,
        TaskbarColorMode::Accent,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            TaskbarColorMode::Theme => "Theme",
            TaskbarColorMode::Monochrome => "Mono",
            TaskbarColorMode::Accent => "Accent",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum UnitMode {
    #[default]
    Auto,
    Kb,
    Mb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FontWeightKind {
    Regular,
    #[default]
    Medium,
    SemiBold,
    Bold,
}

impl FontWeightKind {
    pub const ALL: [FontWeightKind; 4] = [
        FontWeightKind::Regular,
        FontWeightKind::Medium,
        FontWeightKind::SemiBold,
        FontWeightKind::Bold,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            FontWeightKind::Regular => "Regular",
            FontWeightKind::Medium => "Medium",
            FontWeightKind::SemiBold => "SemiBold",
            FontWeightKind::Bold => "Bold",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TaskbarLayout {
    #[default]
    DualRow,
    SingleRow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DockCorner {
    #[default]
    BottomRight,
    BottomLeft,
    TopRight,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub render_mode: RenderMode,
    pub skin: SkinKind,
    pub color_style: ColorStyle,
    pub theme: ThemeMode,
    pub units: UnitMode,
    /// `true` = Bytes/sec (KB/s, MB/s), `false` = bits/sec (Kbps, Mbps).
    pub unit_bytes: bool,
    /// Decimal digits after `.` (`0..=3`).
    pub decimal_places: u8,
    pub show_unit: bool,
    pub short_unit: bool,
    pub space_before_unit: bool,
    pub swap_up_down: bool,
    /// `false` = crisp vector arrows (`↓` / `↑`), `true` = short text labels (`DN` / `UP`) for Main Window.
    pub use_text_labels: bool,
    /// Independent arrow vs `DN` / `UP` label setting for the Taskbar Strip.
    #[serde(default)]
    pub taskbar_use_text_labels: bool,
    /// Independent `↓ / ↑` (or `DN / UP`) order swap for the Taskbar Strip.
    #[serde(default)]
    pub taskbar_swap_up_down: bool,
    pub font_family: String,
    pub font_size: f32,
    pub font_weight: FontWeightKind,
    pub font_italic: bool,
    pub dock: DockCorner,
    pub custom_x: i32,
    pub custom_y: i32,
    pub locked: bool,
    pub opacity: u8,
    pub refresh_ms: u32,
    pub auto_hide_fullscreen: bool,
    pub show_cpu: bool,
    pub show_ram: bool,
    /// Main floating widget visibility.
    pub widget_visible: bool,
    /// Taskbar companion window docked beside the clock / Wi-Fi tray area.
    pub show_taskbar_wnd: bool,
    pub taskbar_layout: TaskbarLayout,
    pub taskbar_show_cpu: bool,
    pub taskbar_show_ram: bool,
    pub taskbar_bg_mode: TaskbarBgMode,
    pub taskbar_color_mode: TaskbarColorMode,
    pub taskbar_show_border: bool,
    pub taskbar_show_meters: bool,
    pub taskbar_gap_px: i32,
    pub taskbar_font_size: f32,
    pub check_updates_on_start: bool,
    /// Optional network adapter LUID value (as u64) for single-adapter monitoring.
    /// `None` aggregates all active physical/non-loopback adapters.
    pub selected_interface_luid: Option<u64>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            render_mode: RenderMode::Gdi,
            skin: SkinKind::CompactBar,
            color_style: ColorStyle::Slate,
            theme: ThemeMode::System,
            units: UnitMode::Auto,
            unit_bytes: true,
            decimal_places: 1,
            show_unit: true,
            short_unit: false,
            space_before_unit: true,
            swap_up_down: false,
            use_text_labels: false,
            taskbar_use_text_labels: false,
            taskbar_swap_up_down: false,
            font_family: "Segoe UI Variable Text".to_string(),
            font_size: 11.5,
            font_weight: FontWeightKind::SemiBold,
            font_italic: false,
            dock: DockCorner::BottomRight,
            custom_x: 0,
            custom_y: 0,
            locked: false,
            opacity: 92,
            refresh_ms: 1000,
            auto_hide_fullscreen: true,
            show_cpu: true,
            show_ram: true,
            widget_visible: true,
            show_taskbar_wnd: false,
            taskbar_layout: TaskbarLayout::DualRow,
            taskbar_show_cpu: false,
            taskbar_show_ram: false,
            taskbar_bg_mode: TaskbarBgMode::None,
            taskbar_color_mode: TaskbarColorMode::Theme,
            taskbar_show_border: false,
            taskbar_show_meters: true,
            taskbar_gap_px: 8,
            taskbar_font_size: 10.5,
            check_updates_on_start: true,
            selected_interface_luid: None,
        }
    }
}

impl Config {
    pub fn config_path() -> Option<PathBuf> {
        let base = std::env::var_os("APPDATA")?;
        Some(PathBuf::from(base).join("TrafficMonitor").join("config.json"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        let Ok(raw) = fs::read_to_string(&path) else {
            return Self::default();
        };
        let clean = raw.trim_start_matches('\u{FEFF}');
        let mut cfg: Self = serde_json::from_str(clean).unwrap_or_default();
        cfg.sanitize();
        cfg
    }

    pub fn save(&self) {
        let Some(path) = Self::config_path() else {
            return;
        };
        let Some(parent) = path.parent() else {
            return;
        };
        if fs::create_dir_all(parent).is_err() {
            return;
        }
        let Ok(json) = serde_json::to_string_pretty(self) else {
            return;
        };
        let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
        if let Ok(mut file) = fs::File::create(&tmp) {
            use std::io::Write;
            if file.write_all(json.as_bytes()).is_ok() && file.sync_all().is_ok() {
                drop(file);
                let _ = fs::rename(&tmp, &path);
                return;
            }
        }
        let _ = fs::remove_file(&tmp);
    }

    fn sanitize(&mut self) {
        self.opacity = self.opacity.clamp(40, 100);
        self.decimal_places = self.decimal_places.min(3);
        self.font_size = self.font_size.clamp(8.5, 18.0);
        self.taskbar_font_size = self.taskbar_font_size.clamp(8.5, 15.0);
        self.taskbar_gap_px = self.taskbar_gap_px.clamp(2, 24);
        if self.font_family.trim().is_empty() {
            self.font_family = "Segoe UI Variable Text".to_string();
        }
        if !matches!(self.refresh_ms, 500 | 1000 | 2000) {
            self.refresh_ms = 1000;
        }
    }
}
