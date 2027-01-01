use crate::config::{ColorStyle, ThemeMode};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW,
};
use windows::core::w;

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub is_dark: bool,
    pub is_neu: bool,
    /// Outer window backdrop (for Settings window & cards).
    pub app_bg: D2D1_COLOR_F,
    pub surface: D2D1_COLOR_F,
    pub surface_alt: D2D1_COLOR_F,
    pub surface_hover: D2D1_COLOR_F,
    pub border: D2D1_COLOR_F,
    pub border_hover: D2D1_COLOR_F,
    pub divider: D2D1_COLOR_F,
    pub grid_line: D2D1_COLOR_F,
    pub neu_hi: D2D1_COLOR_F,
    pub neu_lo: D2D1_COLOR_F,
    pub text_primary: D2D1_COLOR_F,
    pub text_muted: D2D1_COLOR_F,
    pub down_accent: D2D1_COLOR_F,
    pub down_fill: D2D1_COLOR_F,
    pub up_accent: D2D1_COLOR_F,
    pub bar_track: D2D1_COLOR_F,
    pub bar_normal: D2D1_COLOR_F,
    pub warn: D2D1_COLOR_F,
    pub critical: D2D1_COLOR_F,
    pub ui_accent: D2D1_COLOR_F,
}

pub const fn rgba(hex: u32, a: f32) -> D2D1_COLOR_F {
    let r = ((hex >> 16) & 0xFF) as f32 / 255.0;
    let g = ((hex >> 8) & 0xFF) as f32 / 255.0;
    let b = (hex & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F { r, g, b, a }
}

pub const fn with_alpha(c: D2D1_COLOR_F, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a,
    }
}

impl Palette {
    pub fn resolve(mode: ThemeMode, style: ColorStyle, opacity_pct: u8) -> Self {
        let alpha = (opacity_pct.clamp(40, 100) as f32) / 100.0;
        let mut p = match mode {
            ThemeMode::Dark => Self::dark(alpha),
            ThemeMode::Light => Self::light(alpha),
            ThemeMode::NeumorphLight => Self::neu_light(alpha),
            ThemeMode::NeumorphDark => Self::neu_dark(alpha),
            ThemeMode::WarmSakura => Self::warm_sakura(alpha),
            ThemeMode::SoftMint => Self::soft_mint(alpha),
            ThemeMode::System => {
                if system_uses_dark_theme() {
                    Self::dark(alpha)
                } else {
                    Self::light(alpha)
                }
            }
        };
        let is_dark = p.is_dark;
        p.apply_style(style, is_dark);
        p
    }

    /// Redesigned deep obsidian-slate Dark mode (rich depth, crisp contrast).
    pub fn dark(alpha: f32) -> Self {
        let down = rgba(0x3B82F6, 1.0);
        Self {
            is_dark: true,
            is_neu: false,
            app_bg: rgba(0x0D0F12, 1.0),
            surface: rgba(0x16191F, alpha),
            surface_alt: rgba(0x1D2129, (alpha + 0.02).min(0.99)),
            surface_hover: rgba(0x222731, (alpha + 0.04).min(0.99)),
            border: rgba(0xFFFFFF, 0.08),
            border_hover: rgba(0xFFFFFF, 0.16),
            divider: rgba(0xFFFFFF, 0.07),
            grid_line: rgba(0xFFFFFF, 0.05),
            neu_hi: rgba(0xFFFFFF, 0.04),
            neu_lo: rgba(0x000000, 0.40),
            text_primary: rgba(0xF1F5F9, 1.0),
            text_muted: rgba(0x94A3B8, 1.0),
            down_accent: down,
            down_fill: with_alpha(down, 0.16),
            up_accent: rgba(0x10B981, 1.0),
            bar_track: rgba(0xFFFFFF, 0.08),
            bar_normal: rgba(0x60A5FA, 0.85),
            warn: rgba(0xF59E0B, 1.0),
            critical: rgba(0xF43F5E, 1.0),
            ui_accent: rgba(0x3B82F6, 1.0),
        }
    }

    /// Redesigned cool porcelain Light mode (clean Apple/Linear clarity, zero glare).
    pub fn light(alpha: f32) -> Self {
        let down = rgba(0x2563EB, 1.0);
        Self {
            is_dark: false,
            is_neu: false,
            app_bg: rgba(0xF2F4F8, 1.0),
            surface: rgba(0xFFFFFF, alpha.max(0.55)),
            surface_alt: rgba(0xF7F8FB, (alpha + 0.02).max(0.55).min(1.0)),
            surface_hover: rgba(0xECEFF5, (alpha + 0.04).min(1.0)),
            border: rgba(0x0F172A, 0.08),
            border_hover: rgba(0x0F172A, 0.16),
            divider: rgba(0x0F172A, 0.07),
            grid_line: rgba(0x0F172A, 0.05),
            neu_hi: rgba(0xFFFFFF, 0.90),
            neu_lo: rgba(0x0F172A, 0.08),
            text_primary: rgba(0x0F172A, 1.0),
            text_muted: rgba(0x64748B, 1.0),
            down_accent: down,
            down_fill: with_alpha(down, 0.12),
            up_accent: rgba(0x059669, 1.0),
            bar_track: rgba(0x0F172A, 0.07),
            bar_normal: rgba(0x2563EB, 0.85),
            warn: rgba(0xD97706, 1.0),
            critical: rgba(0xE11D48, 1.0),
            ui_accent: rgba(0x2563EB, 1.0),
        }
    }

    /// Tactile Soft-UI Neumorphism Light (`#e6ebf2` base, crisp white top-left bevel, cool shadow).
    pub fn neu_light(alpha: f32) -> Self {
        let down = rgba(0x2563EB, 1.0);
        Self {
            is_dark: false,
            is_neu: true,
            app_bg: rgba(0xE6EBF2, 1.0),
            surface: rgba(0xE6EBF2, alpha.max(0.86)),
            surface_alt: rgba(0xDDE3EC, alpha.max(0.88)),
            surface_hover: rgba(0xEDF1F7, alpha.max(0.92)),
            border: rgba(0xFFFFFF, 0.45),
            border_hover: rgba(0x2563EB, 0.28),
            divider: rgba(0x94A3B8, 0.22),
            grid_line: rgba(0x94A3B8, 0.14),
            neu_hi: rgba(0xFFFFFF, 0.92),
            neu_lo: rgba(0xB8C2D1, 0.72),
            text_primary: rgba(0x1E293B, 1.0),
            text_muted: rgba(0x64748B, 1.0),
            down_accent: down,
            down_fill: with_alpha(down, 0.13),
            up_accent: rgba(0x059669, 1.0),
            bar_track: rgba(0xB8C2D1, 0.48),
            bar_normal: rgba(0x2563EB, 0.88),
            warn: rgba(0xD97706, 1.0),
            critical: rgba(0xE11D48, 1.0),
            ui_accent: rgba(0x2563EB, 1.0),
        }
    }

    /// Tactile Soft-UI Neumorphism Dark (`#1e222a` base, subtle rim highlight, deep shadow).
    pub fn neu_dark(alpha: f32) -> Self {
        let down = rgba(0x60A5FA, 1.0);
        Self {
            is_dark: true,
            is_neu: true,
            app_bg: rgba(0x1E222A, 1.0),
            surface: rgba(0x1E222A, alpha.max(0.88)),
            surface_alt: rgba(0x171A21, alpha.max(0.90)),
            surface_hover: rgba(0x242933, alpha.max(0.92)),
            border: rgba(0xFFFFFF, 0.04),
            border_hover: rgba(0x60A5FA, 0.30),
            divider: rgba(0x000000, 0.28),
            grid_line: rgba(0xFFFFFF, 0.04),
            neu_hi: rgba(0x2D333F, 0.95),
            neu_lo: rgba(0x0F1116, 0.88),
            text_primary: rgba(0xE2E8F0, 1.0),
            text_muted: rgba(0x8A97AB, 1.0),
            down_accent: down,
            down_fill: with_alpha(down, 0.16),
            up_accent: rgba(0x34D399, 1.0),
            bar_track: rgba(0x0F1116, 0.55),
            bar_normal: rgba(0x60A5FA, 0.88),
            warn: rgba(0xF59E0B, 1.0),
            critical: rgba(0xF43F5E, 1.0),
            ui_accent: rgba(0x60A5FA, 1.0),
        }
    }

    /// Warm Sakura cream parchment surface theme (soft peach-cream + warm espresso ink).
    pub fn warm_sakura(alpha: f32) -> Self {
        let down = rgba(0xC2410C, 1.0);
        Self {
            is_dark: false,
            is_neu: false,
            app_bg: rgba(0xFBF2E8, 1.0),
            surface: rgba(0xFFF9F3, alpha.max(0.75)),
            surface_alt: rgba(0xF4E2D0, alpha.max(0.75)),
            surface_hover: rgba(0xF8EBDD, alpha.max(0.85)),
            border: rgba(0xB07D62, 0.24),
            border_hover: rgba(0xC2410C, 0.42),
            divider: rgba(0xB07D62, 0.18),
            grid_line: rgba(0xB07D62, 0.10),
            neu_hi: rgba(0xFFFFFF, 0.85),
            neu_lo: rgba(0xD4A373, 0.28),
            text_primary: rgba(0x4A2E1B, 1.0),
            text_muted: rgba(0x8C6247, 1.0),
            down_accent: down,
            down_fill: with_alpha(down, 0.13),
            up_accent: rgba(0x0D9488, 1.0),
            bar_track: rgba(0xB07D62, 0.18),
            bar_normal: rgba(0xD97742, 0.88),
            warn: rgba(0xD97706, 1.0),
            critical: rgba(0xDC2626, 1.0),
            ui_accent: rgba(0xC2410C, 1.0),
        }
    }

    /// Soft Mint botanical surface theme (airy cream-mint + crisp forest green ink).
    pub fn soft_mint(alpha: f32) -> Self {
        let down = rgba(0x16A34A, 1.0);
        Self {
            is_dark: false,
            is_neu: false,
            app_bg: rgba(0xEFF9EE, 1.0),
            surface: rgba(0xF9FEF8, alpha.max(0.75)),
            surface_alt: rgba(0xE3F4E1, alpha.max(0.75)),
            surface_hover: rgba(0xE9F7E7, alpha.max(0.85)),
            border: rgba(0x22C55E, 0.24),
            border_hover: rgba(0x16A34A, 0.44),
            divider: rgba(0x16A34A, 0.16),
            grid_line: rgba(0x16A34A, 0.10),
            neu_hi: rgba(0xFFFFFF, 0.88),
            neu_lo: rgba(0x86EFAC, 0.35),
            text_primary: rgba(0x14532D, 1.0),
            text_muted: rgba(0x3F7D55, 1.0),
            down_accent: down,
            down_fill: with_alpha(down, 0.13),
            up_accent: rgba(0x0284C7, 1.0),
            bar_track: rgba(0x16A34A, 0.15),
            bar_normal: rgba(0x16A34A, 0.86),
            warn: rgba(0xD97706, 1.0),
            critical: rgba(0xE11D48, 1.0),
            ui_accent: rgba(0x16A34A, 1.0),
        }
    }

    fn apply_style(&mut self, style: ColorStyle, is_dark: bool) {
        match style {
            ColorStyle::Slate => {}
            ColorStyle::Monochrome => {
                if is_dark {
                    self.down_accent = rgba(0xE2E8F0, 0.95);
                    self.down_fill = rgba(0xE2E8F0, 0.12);
                    self.up_accent = rgba(0x94A3B8, 0.90);
                    self.bar_normal = rgba(0xCBD5E1, 0.85);
                    self.ui_accent = rgba(0xE2E8F0, 1.0);
                } else {
                    self.down_accent = rgba(0x1E293B, 0.95);
                    self.down_fill = rgba(0x1E293B, 0.10);
                    self.up_accent = rgba(0x475569, 0.90);
                    self.bar_normal = rgba(0x334155, 0.85);
                    self.ui_accent = rgba(0x1E293B, 1.0);
                }
            }
            ColorStyle::Emerald => {
                if is_dark {
                    self.down_accent = rgba(0x34D399, 1.0);
                    self.down_fill = rgba(0x34D399, 0.16);
                    self.up_accent = rgba(0x6EE7B7, 0.90);
                    self.bar_normal = rgba(0x10B981, 0.88);
                    self.ui_accent = rgba(0x10B981, 1.0);
                } else {
                    self.down_accent = rgba(0x059669, 1.0);
                    self.down_fill = rgba(0x059669, 0.12);
                    self.up_accent = rgba(0x047857, 0.86);
                    self.bar_normal = rgba(0x059669, 0.86);
                    self.ui_accent = rgba(0x059669, 1.0);
                }
            }
            ColorStyle::Amber => {
                if is_dark {
                    self.down_accent = rgba(0xF59E0B, 1.0);
                    self.down_fill = rgba(0xF59E0B, 0.16);
                    self.up_accent = rgba(0xFCD34D, 0.88);
                    self.bar_normal = rgba(0xD97706, 0.88);
                    self.ui_accent = rgba(0xF59E0B, 1.0);
                } else {
                    self.down_accent = rgba(0xB45309, 1.0);
                    self.down_fill = rgba(0xD97706, 0.12);
                    self.up_accent = rgba(0xD97706, 0.85);
                    self.bar_normal = rgba(0xB45309, 0.85);
                    self.ui_accent = rgba(0xD97706, 1.0);
                }
            }
            ColorStyle::Ocean => {
                if is_dark {
                    self.down_accent = rgba(0x38BDF8, 1.0);
                    self.down_fill = rgba(0x38BDF8, 0.16);
                    self.up_accent = rgba(0x2DD4BF, 0.92);
                    self.bar_normal = rgba(0x0EA5E9, 0.88);
                    self.ui_accent = rgba(0x0EA5E9, 1.0);
                } else {
                    self.down_accent = rgba(0x0284C7, 1.0);
                    self.down_fill = rgba(0x0284C7, 0.12);
                    self.up_accent = rgba(0x0D9488, 0.90);
                    self.bar_normal = rgba(0x0284C7, 0.86);
                    self.ui_accent = rgba(0x0284C7, 1.0);
                }
            }
            ColorStyle::Sunset => {
                if is_dark {
                    self.down_accent = rgba(0xFB923C, 1.0);
                    self.down_fill = rgba(0xFB923C, 0.16);
                    self.up_accent = rgba(0xFACC15, 0.90);
                    self.bar_normal = rgba(0xF97316, 0.88);
                    self.ui_accent = rgba(0xEA580C, 1.0);
                } else {
                    self.down_accent = rgba(0xEA580C, 1.0);
                    self.down_fill = rgba(0xEA580C, 0.12);
                    self.up_accent = rgba(0xCA8A04, 0.90);
                    self.bar_normal = rgba(0xEA580C, 0.86);
                    self.ui_accent = rgba(0xEA580C, 1.0);
                }
            }
        }
    }

    pub fn metric_color(&self, pct: f32) -> D2D1_COLOR_F {
        if pct >= 90.0 {
            self.critical
        } else if pct >= 75.0 {
            self.warn
        } else {
            self.text_primary
        }
    }

    pub fn bar_fill_color(&self, pct: f32) -> D2D1_COLOR_F {
        if pct >= 90.0 {
            self.critical
        } else if pct >= 75.0 {
            self.warn
        } else {
            self.bar_normal
        }
    }
}

pub fn system_uses_dark_theme() -> bool {
    let mut value: u32 = 0;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut value as *mut u32).cast()),
            Some(&mut size),
        )
    };
    if status.is_ok() {
        value == 0
    } else {
        true
    }
}
