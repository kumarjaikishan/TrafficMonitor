use crate::config::{ColorStyle, Config, TaskbarBgMode, TaskbarColorMode, TaskbarLayout, ThemeMode};
use crate::metrics::{Snapshot, format_speed_cfg};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, CLEARTYPE_QUALITY,
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DIB_RGB_COLORS, DT_LEFT, DT_NOPREFIX,
    DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, DrawTextW, FONT_CHARSET,
    FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION, FW_BOLD, FW_MEDIUM, FW_NORMAL, FW_SEMIBOLD,
    HBITMAP, HDC, HFONT, HGDIOBJ, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, HICON, ICONINFO, ULW_ALPHA, UpdateLayeredWindow,
};
use windows::core::w;

/// Lightweight color `(r, g, b, a)` (0..=255) with zero Direct2D/COM dependency.
#[derive(Clone, Copy)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgb {
    pub(crate) const fn hex(c: u32, a: u8) -> Self {
        Self {
            r: ((c >> 16) & 0xFF) as u8,
            g: ((c >> 8) & 0xFF) as u8,
            b: (c & 0xFF) as u8,
            a,
        }
    }
}

#[derive(Clone, Copy)]
pub struct LitePalette {
    pub bg: Rgb,
    pub bg_hover: Rgb,
    pub border: Rgb,
    pub divider: Rgb,
    pub text: Rgb,
    pub muted: Rgb,
    pub down: Rgb,
    pub up: Rgb,
    pub track: Rgb,
    pub bar: Rgb,
    pub warn: Rgb,
    pub crit: Rgb,
}

#[allow(dead_code)]
pub fn system_uses_dark() -> bool {
    let mut val: u32 = 0;
    let mut sz = std::mem::size_of::<u32>() as u32;
    let ok = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut val as *mut u32).cast()),
            Some(&mut sz),
        )
    };
    if ok.is_ok() { val == 0 } else { true }
}

impl LitePalette {
    pub fn resolve(mode: ThemeMode, accent: ColorStyle, opacity: u8, sys_dark: bool) -> Self {
        let a = ((opacity.clamp(45, 100) as u32) * 255 / 100) as u8;
        let is_dark = match mode {
            ThemeMode::Dark | ThemeMode::NeumorphDark => true,
            ThemeMode::Light | ThemeMode::NeumorphLight | ThemeMode::WarmSakura | ThemeMode::SoftMint => false,
            ThemeMode::System => sys_dark,
        };
        let mut p = match mode {
            ThemeMode::WarmSakura => Self {
                bg: Rgb::hex(0xFAF0E4, a.max(225)),
                bg_hover: Rgb::hex(0xF6E5D3, a.max(235)),
                border: Rgb::hex(0xD4A373, 190),
                divider: Rgb::hex(0xB07D62, 70),
                text: Rgb::hex(0x4A2E1B, 255),
                muted: Rgb::hex(0x8C6247, 255),
                down: Rgb::hex(0xC2410C, 255),
                up: Rgb::hex(0x0D9488, 255),
                track: Rgb::hex(0xB07D62, 55),
                bar: Rgb::hex(0xD97742, 230),
                warn: Rgb::hex(0xD97706, 255),
                crit: Rgb::hex(0xDC2626, 255),
            },
            ThemeMode::SoftMint => Self {
                bg: Rgb::hex(0xEDF9EC, a.max(225)),
                bg_hover: Rgb::hex(0xE1F4DF, a.max(235)),
                border: Rgb::hex(0x52B757, 200),
                divider: Rgb::hex(0x16A34A, 65),
                text: Rgb::hex(0x14532D, 255),
                muted: Rgb::hex(0x3F7D55, 255),
                down: Rgb::hex(0x16A34A, 255),
                up: Rgb::hex(0x0284C7, 255),
                track: Rgb::hex(0x16A34A, 50),
                bar: Rgb::hex(0x16A34A, 225),
                warn: Rgb::hex(0xD97706, 255),
                crit: Rgb::hex(0xE11D48, 255),
            },
            _ if is_dark => Self {
                bg: Rgb::hex(0x16191F, a),
                bg_hover: Rgb::hex(0x212630, a.min(248)),
                border: Rgb::hex(0xFFFFFF, 28),
                divider: Rgb::hex(0xFFFFFF, 26),
                text: Rgb::hex(0xF1F5F9, 255),
                muted: Rgb::hex(0x94A3B8, 255),
                down: Rgb::hex(0x60A5FA, 255),
                up: Rgb::hex(0x34D399, 255),
                track: Rgb::hex(0xFFFFFF, 28),
                bar: Rgb::hex(0x60A5FA, 225),
                warn: Rgb::hex(0xF59E0B, 255),
                crit: Rgb::hex(0xF43F5E, 255),
            },
            _ => Self {
                bg: Rgb::hex(0xFFFFFF, a.max(210)),
                bg_hover: Rgb::hex(0xF1F5F9, a.max(225)),
                border: Rgb::hex(0x0F172A, 32),
                divider: Rgb::hex(0x0F172A, 26),
                text: Rgb::hex(0x0F172A, 255),
                muted: Rgb::hex(0x64748B, 255),
                down: Rgb::hex(0x2563EB, 255),
                up: Rgb::hex(0x059669, 255),
                track: Rgb::hex(0x0F172A, 24),
                bar: Rgb::hex(0x2563EB, 225),
                warn: Rgb::hex(0xD97706, 255),
                crit: Rgb::hex(0xE11D48, 255),
            },
        };
        match accent {
            ColorStyle::Slate => {}
            ColorStyle::Monochrome => {
                p.down = if is_dark { Rgb::hex(0xE2E8F0, 255) } else { Rgb::hex(0x1E293B, 255) };
                p.up = if is_dark { Rgb::hex(0x94A3B8, 255) } else { Rgb::hex(0x475569, 255) };
                p.bar = p.down;
            }
            ColorStyle::Emerald => {
                p.down = if is_dark { Rgb::hex(0x34D399, 255) } else { Rgb::hex(0x059669, 255) };
                p.up = if is_dark { Rgb::hex(0x6EE7B7, 255) } else { Rgb::hex(0x047857, 255) };
                p.bar = p.down;
            }
            ColorStyle::Amber => {
                p.down = if is_dark { Rgb::hex(0xF59E0B, 255) } else { Rgb::hex(0xB45309, 255) };
                p.up = if is_dark { Rgb::hex(0xFCD34D, 255) } else { Rgb::hex(0xD97706, 255) };
                p.bar = p.down;
            }
            ColorStyle::Ocean => {
                p.down = if is_dark { Rgb::hex(0x38BDF8, 255) } else { Rgb::hex(0x0284C7, 255) };
                p.up = if is_dark { Rgb::hex(0x2DD4BF, 255) } else { Rgb::hex(0x0D9488, 255) };
                p.bar = p.down;
            }
            ColorStyle::Sunset => {
                p.down = if is_dark { Rgb::hex(0xFB923C, 255) } else { Rgb::hex(0xEA580C, 255) };
                p.up = if is_dark { Rgb::hex(0xFACC15, 255) } else { Rgb::hex(0xCA8A04, 255) };
                p.bar = p.down;
            }
        }
        p
    }

    #[inline]
    pub(crate) fn bar_color(self, pct: f32) -> Rgb {
        if pct >= 90.0 { self.crit } else if pct >= 75.0 { self.warn } else { self.bar }
    }
    #[inline]
    pub(crate) fn metric_color(self, pct: f32) -> Rgb {
        if pct >= 90.0 { self.crit } else if pct >= 75.0 { self.warn } else { self.text }
    }
}

#[allow(dead_code)]
pub(crate) struct Dib {
    pub(crate) hdc: HDC,
    pub(crate) hbmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    pub(crate) w: i32,
    pub(crate) h: i32,
}

impl Dib {
    fn new(w: i32, h: i32) -> Option<Self> {
        unsafe {
            let hdc = CreateCompatibleDC(None);
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h, // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut ptr: *mut core::ffi::c_void = std::ptr::null_mut();
            let hbmp = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut ptr, None, 0).ok()?;
            let old = SelectObject(hdc, hbmp.into());
            let _ = SetBkMode(hdc, TRANSPARENT);
            Some(Self {
                hdc,
                hbmp,
                old,
                bits: ptr.cast(),
                w,
                h,
            })
        }
    }

    #[inline]
    pub(crate) fn pixels(&self) -> &[u32] {
        unsafe { std::slice::from_raw_parts(self.bits, (self.w * self.h) as usize) }
    }

    #[inline]
    pub(crate) fn pixels_mut(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize) }
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.hdc, self.old);
            let _ = DeleteObject(self.hbmp.into());
            let _ = DeleteDC(self.hdc);
        }
    }
}

pub struct LiteRenderer {
    dpi: u32,
    dib: Option<Dib>,
    bg_cache: Option<Dib>,
    bg_key: u64,
    mask: Option<Dib>,
    font_val: HFONT,
    font_lbl: HFONT,
    font_key: (String, i32, u8, bool),
    last_key: Option<u64>,
}

impl Drop for LiteRenderer {
    fn drop(&mut self) {
        unsafe {
            if !self.font_val.is_invalid() {
                let _ = DeleteObject(self.font_val.into());
            }
            if !self.font_lbl.is_invalid() {
                let _ = DeleteObject(self.font_lbl.into());
            }
        }
    }
}

#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LiteLayout {
    CompactBar,
    DualRow,
}

impl LiteRenderer {
    pub fn new(dpi: u32) -> Self {
        Self {
            dpi: dpi.max(96),
            dib: None,
            bg_cache: None,
            bg_key: 0,
            mask: None,
            font_val: HFONT::default(),
            font_lbl: HFONT::default(),
            font_key: (String::new(), 0, 0, false),
            last_key: None,
        }
    }

    #[allow(dead_code)]
    pub(crate) fn dpi(&self) -> u32 { self.dpi }
    #[allow(dead_code)]
    pub(crate) fn last_key(&self) -> Option<u64> { self.last_key }
    #[allow(dead_code)]
    pub(crate) fn set_last_key(&mut self, k: Option<u64>) { self.last_key = k; }
    #[allow(dead_code)]
    pub(crate) fn bg_key(&self) -> u64 { self.bg_key }
    #[allow(dead_code)]
    pub(crate) fn set_bg_key(&mut self, k: u64) { self.bg_key = k; }
    #[allow(dead_code)]
    pub(crate) fn sync_fonts_public(&mut self, cfg: &Config) { self.sync_fonts(cfg); }
    #[allow(dead_code)]
    pub(crate) fn surfaces_and_fonts(&mut self) -> (Option<&mut Dib>, Option<&Dib>, Option<&mut Dib>, HFONT, HFONT) {
        (self.dib.as_mut(), self.bg_cache.as_ref(), self.mask.as_mut(), self.font_val, self.font_lbl)
    }
    #[allow(dead_code)]
    pub(crate) fn ensure_surfaces(&mut self, pw: i32, ph: i32) {
        if self.dib.as_ref().is_none_or(|d| d.w != pw || d.h != ph) {
            self.dib = Dib::new(pw, ph);
        }
        if self.bg_cache.as_ref().is_none_or(|d| d.w != pw || d.h != ph) {
            self.bg_cache = Dib::new(pw, ph);
            self.bg_key = 0;
        }
        if self.mask.as_ref().is_none_or(|d| d.w != pw || d.h != ph) {
            self.mask = Dib::new(pw, ph);
        }
    }
    #[allow(dead_code)]
    pub(crate) fn bg_cache_mut(&mut self) -> Option<&mut Dib> { self.bg_cache.as_mut() }

    pub fn set_dpi(&mut self, dpi: u32) {
        let d = dpi.max(96);
        if self.dpi != d {
            self.dpi = d;
            self.dib = None;
            self.bg_cache = None;
            self.bg_key = 0;
            self.mask = None;
            self.last_key = None;
            self.font_key.1 = 0; // force font rebuild at new DPI
        }
    }

    pub fn invalidate(&mut self) {
        self.last_key = None;
        self.bg_key = 0;
    }

    #[allow(dead_code)]
    pub fn logical_size(cfg: &Config, layout: LiteLayout) -> (f32, f32) {
        let size_scale = (cfg.font_size / 11.5).clamp(0.85, 1.45);
        let dec_extra = if cfg.show_unit {
            match cfg.decimal_places { 0 => -4.0, 1 => 0.0, 2 => 7.0, _ => 14.0 }
        } else { -16.0 };
        let short_extra = if cfg.show_unit && cfg.short_unit { -14.0 } else { 0.0 };
        let net_w = ((62.0 + dec_extra + short_extra) * size_scale).max(40.0).ceil();
        let ind_w = if cfg.use_text_labels { 22.0 } else { 10.0 };
        match layout {
            LiteLayout::CompactBar => {
                let mut w = 10.0 * 2.0 + ind_w + net_w + 10.0 + ind_w + net_w;
                if cfg.show_cpu {
                    w += 8.0 + 1.0 + 8.0 + 54.0;
                }
                if cfg.show_ram {
                    w += 8.0 + 1.0 + 8.0 + 54.0;
                }
                let h = (cfg.font_size + 16.0).max(28.0).ceil();
                (w.ceil(), h)
            }
            LiteLayout::DualRow => {
                let has_stats = cfg.show_cpu || cfg.show_ram;
                let w = if has_stats {
                    10.0 + ind_w + net_w + 9.0 + 1.0 + 9.0 + 54.0 + 10.0
                } else {
                    10.0 + ind_w + net_w + 10.0
                };
                let h = (cfg.font_size * 2.0 + 18.0).max(40.0).ceil();
                (w.ceil(), h)
            }
        }
    }

    #[allow(dead_code)]
    pub fn pixel_size(&self, cfg: &Config, layout: LiteLayout) -> (i32, i32) {
        let s = self.dpi as f32 / 96.0;
        let (lw, lh) = Self::logical_size(cfg, layout);
        ((lw * s).ceil().max(1.0) as i32, (lh * s).ceil().max(1.0) as i32)
    }

    pub fn taskbar_logical_size(cfg: &Config) -> (f32, f32) {
        let sz_scale = (cfg.taskbar_font_size / 11.5).clamp(0.75, 1.35);
        let dec_extra = if cfg.show_unit {
            match cfg.decimal_places { 0 => -4.0, 1 => 0.0, 2 => 7.0, _ => 14.0 }
        } else { -16.0 };
        let short_extra = if cfg.show_unit && cfg.short_unit { -14.0 } else { 0.0 };
        let net_w = ((60.0 + dec_extra + short_extra) * sz_scale).max(38.0).ceil();
        let ind_w = if cfg.taskbar_use_text_labels { 22.0 } else { 10.0 };
        match cfg.taskbar_layout {
            TaskbarLayout::DualRow => {
                let mut w = 8.0 + ind_w + net_w + 8.0;
                if cfg.taskbar_show_cpu || cfg.taskbar_show_ram {
                    w += 10.0 + 1.0 + 50.0;
                }
                let h = (cfg.taskbar_font_size * 2.0 + 12.0).clamp(32.0, 44.0).ceil();
                (w.ceil(), h)
            }
            TaskbarLayout::SingleRow => {
                let mut w = 8.0 + ind_w + net_w + 10.0 + ind_w + net_w + 8.0;
                if cfg.taskbar_show_cpu { w += 64.0; }
                if cfg.taskbar_show_ram { w += 64.0; }
                let h = (cfg.taskbar_font_size + 14.0).clamp(24.0, 36.0).ceil();
                (w.ceil(), h)
            }
        }
    }

    fn sync_font_size(&mut self, cfg: &Config, font_size: f32) {
        let wt_code = cfg.font_weight as u8;
        let sz_key = (font_size * 10.0).round() as i32;
        if self.font_key.0 == cfg.font_family
            && self.font_key.1 == sz_key
            && self.font_key.2 == wt_code
            && self.font_key.3 == cfg.font_italic
        {
            return;
        }
        unsafe {
            if !self.font_val.is_invalid() {
                let _ = DeleteObject(self.font_val.into());
            }
            if !self.font_lbl.is_invalid() {
                let _ = DeleteObject(self.font_lbl.into());
            }
        }
        let scale = self.dpi as f32 / 96.0;
        let px_val = -(font_size.clamp(8.5, 18.0) * 96.0 / 72.0 * scale * 0.80).round() as i32;
        let px_lbl = -(((font_size - 2.0).max(7.5)) * 96.0 / 72.0 * scale * 0.80).round() as i32;
        let weight = match cfg.font_weight {
            crate::config::FontWeightKind::Regular => FW_NORMAL.0 as i32,
            crate::config::FontWeightKind::Medium => FW_MEDIUM.0 as i32,
            crate::config::FontWeightKind::SemiBold => FW_SEMIBOLD.0 as i32,
            crate::config::FontWeightKind::Bold => FW_BOLD.0 as i32,
        };
        let fam_w: Vec<u16> = cfg.font_family.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            self.font_val = CreateFontW(
                px_val, 0, 0, 0, weight, cfg.font_italic as u32, 0, 0,
                FONT_CHARSET(0), FONT_OUTPUT_PRECISION(0), FONT_CLIP_PRECISION(0),
                CLEARTYPE_QUALITY, 0, windows::core::PCWSTR(fam_w.as_ptr()),
            );
            self.font_lbl = CreateFontW(
                px_lbl, 0, 0, 0, FW_MEDIUM.0 as i32, 0, 0, 0,
                FONT_CHARSET(0), FONT_OUTPUT_PRECISION(0), FONT_CLIP_PRECISION(0),
                CLEARTYPE_QUALITY, 0, windows::core::PCWSTR(fam_w.as_ptr()),
            );
        }
        self.font_key = (cfg.font_family.clone(), sz_key, wt_code, cfg.font_italic);
    }

    fn sync_fonts(&mut self, cfg: &Config) {
        self.sync_font_size(cfg, cfg.font_size);
    }

    pub fn render_taskbar(
        &mut self,
        hwnd: HWND,
        pos_x: i32,
        pos_y: i32,
        cfg: &Config,
        snap: &Snapshot,
        hovered: bool,
        dark_tb: bool,
    ) {
        let down_str = format_speed_cfg(snap.down_bps, cfg);
        let up_str = format_speed_cfg(snap.up_bps, cfg);
        let cpu_r = snap.cpu_pct.round() as i32;
        let ram_r = snap.ram_pct.round() as i32;
        let mut h: u64 = 0xcbf29ce484222325;
        let mut push = |v: u64| { h ^= v; h = h.wrapping_mul(0x100000001b3); };
        push(0x7B00); push(pos_x as u64); push(pos_y as u64); push(self.dpi as u64);
        push(hovered as u64); push(dark_tb as u64);
        push(cfg.taskbar_layout as u64); push(cfg.taskbar_bg_mode as u64);
        push(cfg.taskbar_color_mode as u64); push(cfg.taskbar_show_border as u64);
        push(cfg.taskbar_show_meters as u64); push(cfg.taskbar_show_cpu as u64);
        push(cfg.taskbar_show_ram as u64); push((cfg.taskbar_font_size * 10.0).round() as i32 as u64);
        push(cfg.color_style as u64); push(cfg.taskbar_swap_up_down as u64); push(cfg.taskbar_use_text_labels as u64);
        push(cfg.font_weight as u64); push(cfg.font_italic as u64);
        if cfg.taskbar_show_cpu { push(cpu_r as u64); }
        if cfg.taskbar_show_ram { push(ram_r as u64); }
        for b in down_str.bytes().chain(std::iter::once(0xFE)).chain(up_str.bytes()).chain(std::iter::once(0xFD)).chain(cfg.font_family.bytes()) {
            push(b as u64);
        }
        if self.last_key == Some(h) {
            return;
        }

        self.sync_font_size(cfg, cfg.taskbar_font_size);
        let s = self.dpi as f32 / 96.0;
        let (lw, lh) = Self::taskbar_logical_size(cfg);
        let pw = (lw * s).ceil().max(1.0) as i32;
        let ph = (lh * s).ceil().max(1.0) as i32;
        if self.dib.as_ref().is_none_or(|d| d.w != pw || d.h != ph) {
            self.dib = Dib::new(pw, ph);
        }
        if self.mask.as_ref().is_none_or(|d| d.w != pw || d.h != ph) {
            self.mask = Dib::new(pw, ph);
        }
        let (Some(dib), Some(mask)) = (self.dib.as_mut(), self.mask.as_mut()) else {
            return;
        };

        let p = LitePalette::resolve(cfg.theme, cfg.color_style, 100, dark_tb);
        let accent = Rgb::hex(cfg.color_style.swatch_hex(), 255);
        let fg = match cfg.taskbar_color_mode {
            TaskbarColorMode::Accent => accent,
            _ => if dark_tb { Rgb::hex(0xF8FAFC, 246) } else { Rgb::hex(0x18181B, 240) },
        };
        let muted = if dark_tb { Rgb::hex(0xCBD5E1, 200) } else { Rgb::hex(0x52525B, 215) };
        let div = if dark_tb { Rgb::hex(0xFFFFFF, 42) } else { Rgb::hex(0x18181B, 42) };
        let (down_c, up_c) = match cfg.taskbar_color_mode {
            TaskbarColorMode::Monochrome => (fg, muted),
            TaskbarColorMode::Accent => (accent, Rgb { a: 200, ..accent }),
            TaskbarColorMode::Theme => (p.down, p.up),
        };
        let bg = match cfg.taskbar_bg_mode {
            TaskbarBgMode::None => Rgb { r: 0, g: 0, b: 0, a: 0 },
            TaskbarBgMode::Hover => {
                if hovered {
                    if dark_tb { Rgb::hex(0xFFFFFF, 24) } else { Rgb::hex(0x000000, 18) }
                } else {
                    Rgb { r: 0, g: 0, b: 0, a: 0 }
                }
            }
            TaskbarBgMode::Frosted => {
                if dark_tb { Rgb::hex(0x1E222A, 145) } else { Rgb::hex(0xFFFFFF, 160) }
            }
            TaskbarBgMode::Solid => {
                if dark_tb { Rgb::hex(0x161920, 242) } else { Rgb::hex(0xF8FAFC, 245) }
            }
        };
        let border = if cfg.taskbar_show_border {
            if dark_tb { Rgb::hex(0xFFFFFF, 42) } else { Rgb::hex(0x0F172A, 38) }
        } else {
            Rgb { r: 0, g: 0, b: 0, a: 0 }
        };

        if bg.a == 0 && border.a == 0 {
            dib.pixels_mut().fill(0);
        } else {
            draw_rounded_pill(dib.pixels_mut(), pw, ph, 5.0 * s, bg, border, 1.0 * s.max(1.0));
        }

        let sz_scale = (cfg.taskbar_font_size / 11.5).clamp(0.75, 1.35);
        let dec_extra = if cfg.show_unit {
            match cfg.decimal_places { 0 => -4.0, 1 => 0.0, 2 => 7.0, _ => 14.0 }
        } else { -16.0 };
        let short_extra = if cfg.show_unit && cfg.short_unit { -14.0 } else { 0.0 };
        let net_w = ((60.0 + dec_extra + short_extra) * sz_scale).max(38.0).ceil();
        let ((s1, d1, c1), (s2, d2, c2)) = if cfg.taskbar_swap_up_down {
            ((up_str, false, up_c), (down_str, true, down_c))
        } else {
            ((down_str, true, down_c), (up_str, false, up_c))
        };

        let ind_w = if cfg.taskbar_use_text_labels { 22.0 } else { 10.0 };
        let mut items: Vec<(String, i32, i32, i32, i32, Rgb, bool, bool)> = Vec::with_capacity(8);
        match cfg.taskbar_layout {
            TaskbarLayout::DualRow => {
                let row_h = (lh - 4.0) * 0.5;
                let x0 = 8.0_f32;
                if cfg.taskbar_use_text_labels {
                    items.push((if d1 { "DN" } else { "UP" }.to_string(), (x0 * s) as i32, (2.0 * s) as i32, ((x0 + ind_w) * s) as i32, ((2.0 + row_h) * s) as i32, c1, false, true));
                    items.push((if d2 { "DN" } else { "UP" }.to_string(), (x0 * s) as i32, ((2.0 + row_h) * s) as i32, ((x0 + ind_w) * s) as i32, ((2.0 + row_h * 2.0) * s) as i32, c2, false, true));
                } else {
                    draw_arrow(dib.pixels_mut(), pw, ph, (x0 + 4.0) * s, (2.0 + row_h * 0.5) * s, d1, c1, s);
                    draw_arrow(dib.pixels_mut(), pw, ph, (x0 + 4.0) * s, (2.0 + row_h * 1.5) * s, d2, c2, s);
                }
                items.push((s1, ((x0 + ind_w) * s) as i32, (2.0 * s) as i32, ((x0 + ind_w + net_w) * s) as i32, ((2.0 + row_h) * s) as i32, fg, true, false));
                items.push((s2, ((x0 + ind_w) * s) as i32, ((2.0 + row_h) * s) as i32, ((x0 + ind_w + net_w) * s) as i32, ((2.0 + row_h * 2.0) * s) as i32, fg, true, false));
                if cfg.taskbar_show_cpu || cfg.taskbar_show_ram {
                    let dx = x0 + ind_w + net_w + 6.0;
                    draw_vline(dib.pixels_mut(), pw, ph, (dx * s) as i32, (6.0 * s) as i32, ((lh - 6.0) * s) as i32, div);
                    let sx = dx + 6.0;
                    let right = lw - 6.0;
                    if cfg.taskbar_show_cpu && cfg.taskbar_show_ram {
                        items.push(("C".to_string(), (sx * s) as i32, (2.0 * s) as i32, ((sx + 12.0) * s) as i32, ((2.0 + row_h) * s) as i32, muted, false, true));
                        items.push((format!("{cpu_r}%"), ((sx + 10.0) * s) as i32, (2.0 * s) as i32, (right * s) as i32, ((2.0 + row_h) * s) as i32, fg, true, false));
                        items.push(("M".to_string(), (sx * s) as i32, ((2.0 + row_h) * s) as i32, ((sx + 12.0) * s) as i32, ((2.0 + row_h * 2.0) * s) as i32, muted, false, true));
                        items.push((format!("{ram_r}%"), ((sx + 10.0) * s) as i32, ((2.0 + row_h) * s) as i32, (right * s) as i32, ((2.0 + row_h * 2.0) * s) as i32, fg, true, false));
                        if cfg.taskbar_show_meters {
                            draw_bar(dib.pixels_mut(), pw, ph, (sx * s) as i32, ((2.0 + row_h - 2.0) * s) as i32, ((right - sx) * s) as i32, 2, snap.cpu_pct, p.track, p.bar_color(snap.cpu_pct));
                            draw_bar(dib.pixels_mut(), pw, ph, (sx * s) as i32, ((lh - 3.5) * s) as i32, ((right - sx) * s) as i32, 2, snap.ram_pct, p.track, p.bar_color(snap.ram_pct));
                        }
                    } else {
                        let (lbl, pct, rpct) = if cfg.taskbar_show_cpu { ("CPU", snap.cpu_pct, cpu_r) } else { ("RAM", snap.ram_pct, ram_r) };
                        items.push((lbl.to_string(), (sx * s) as i32, (2.0 * s) as i32, (right * s) as i32, ((lh * 0.48) * s) as i32, muted, false, true));
                        items.push((format!("{rpct}%"), (sx * s) as i32, ((lh * 0.40) * s) as i32, (right * s) as i32, ((lh - 3.0) * s) as i32, fg, true, false));
                        if cfg.taskbar_show_meters {
                            draw_bar(dib.pixels_mut(), pw, ph, (sx * s) as i32, ((lh - 4.0) * s) as i32, ((right - sx) * s) as i32, 2, pct, p.track, p.bar_color(pct));
                        }
                    }
                }
            }
            TaskbarLayout::SingleRow => {
                let mut x = 8.0_f32;
                let cy = lh * 0.5;
                if cfg.taskbar_use_text_labels {
                    items.push((if d1 { "DN" } else { "UP" }.to_string(), (x * s) as i32, 0, ((x + ind_w) * s) as i32, ph, c1, false, true));
                } else {
                    draw_arrow(dib.pixels_mut(), pw, ph, (x + 4.0) * s, cy * s, d1, c1, s);
                }
                x += ind_w;
                items.push((s1, (x * s) as i32, 0, ((x + net_w) * s) as i32, ph, fg, true, false));
                x += net_w + 10.0;
                if cfg.taskbar_use_text_labels {
                    items.push((if d2 { "DN" } else { "UP" }.to_string(), (x * s) as i32, 0, ((x + ind_w) * s) as i32, ph, c2, false, true));
                } else {
                    draw_arrow(dib.pixels_mut(), pw, ph, (x + 4.0) * s, cy * s, d2, c2, s);
                }
                x += ind_w;
                items.push((s2, (x * s) as i32, 0, ((x + net_w) * s) as i32, ph, fg, true, false));
                x += net_w;
                for (enabled, lbl, pct, rpct) in [(cfg.taskbar_show_cpu, "CPU", snap.cpu_pct, cpu_r), (cfg.taskbar_show_ram, "RAM", snap.ram_pct, ram_r)] {
                    if !enabled { continue; }
                    x += 7.0;
                    draw_vline(dib.pixels_mut(), pw, ph, (x * s) as i32, (6.0 * s) as i32, ((lh - 6.0) * s) as i32, div);
                    x += 7.0;
                    items.push((lbl.to_string(), (x * s) as i32, 0, ((x + 22.0) * s) as i32, ph, muted, false, true));
                    items.push((format!("{rpct}%"), ((x + 20.0) * s) as i32, 0, ((x + 50.0) * s) as i32, ph, fg, true, false));
                    if cfg.taskbar_show_meters {
                        draw_bar(dib.pixels_mut(), pw, ph, (x * s) as i32, ((lh - 4.5) * s) as i32, (50.0 * s) as i32, 2, pct, p.track, p.bar_color(pct));
                    }
                    x += 50.0;
                }
            }
        }

        mask.pixels_mut().fill(0);
        unsafe {
            let prev = SelectObject(mask.hdc, self.font_val.into());
            SetTextColor(mask.hdc, COLORREF(0x00FFFFFF));
            for (txt, x0, y0, x1, y1, color, right, is_lbl) in &items {
                let _ = SelectObject(mask.hdc, if *is_lbl { self.font_lbl } else { self.font_val }.into());
                let mut wide: Vec<u16> = txt.encode_utf16().collect();
                let mut rc = RECT { left: *x0, top: *y0, right: *x1, bottom: *y1 };
                let flags = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | if *right { DT_RIGHT } else { DT_LEFT };
                DrawTextW(mask.hdc, &mut wide, &mut rc, flags);
                composite_text_mask(dib.pixels_mut(), mask.pixels_mut(), pw, *x0, *y0, *x1, *y1, *color);
                for yy in (*y0).max(0)..(*y1).min(ph) {
                    let row = (yy * pw) as usize;
                    for xx in (*x0).max(0)..(*x1).min(pw) {
                        mask.pixels_mut()[row + xx as usize] = 0;
                    }
                }
            }
            let _ = SelectObject(mask.hdc, prev);
            // Guarantee every pixel has alpha >= 1 (visually invisible 0x01000000) so the entire
            // taskbar strip catches hover, right-click, and double-click even with Background: None.
            for px in dib.pixels_mut() {
                if (*px >> 24) == 0 {
                    *px = 0x0100_0000;
                }
            }
            let pt_dst = POINT { x: pos_x, y: pos_y };
            let sz = SIZE { cx: pw, cy: ph };
            let pt_src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(hwnd, None, Some(&pt_dst), Some(&sz), Some(dib.hdc), Some(&pt_src), COLORREF(0), Some(&blend), ULW_ALPHA);
        }
        self.last_key = Some(h);
    }

    #[allow(dead_code)]
    pub fn render(
        &mut self,
        hwnd: HWND,
        pos_x: i32,
        pos_y: i32,
        cfg: &Config,
        layout: LiteLayout,
        snap: &Snapshot,
        hovered: bool,
        sys_dark: bool,
    ) {
        let down_str = format_speed_cfg(snap.down_bps, cfg);
        let up_str = format_speed_cfg(snap.up_bps, cfg);
        let cpu_r = snap.cpu_pct.round() as i32;
        let ram_r = snap.ram_pct.round() as i32;
        let key = compute_key(pos_x, pos_y, cfg, layout, &down_str, &up_str, cpu_r, ram_r, hovered, sys_dark, self.dpi);
        if self.last_key == Some(key) {
            return;
        }

        self.sync_fonts(cfg);
        let (pw, ph) = self.pixel_size(cfg, layout);
        let needs_dib = match &self.dib {
            Some(d) => d.w != pw || d.h != ph,
            None => true,
        };
        if needs_dib {
            self.dib = Dib::new(pw, ph);
        }
        let Some(dib) = self.dib.as_mut() else {
            return;
        };

        let s = self.dpi as f32 / 96.0;
        let p = LitePalette::resolve(cfg.theme, cfg.color_style, cfg.opacity, sys_dark);
        let bg = if hovered { p.bg_hover } else { p.bg };

        // 1. Pure-Rust anti-aliased rounded pill background + crisp 1px border (zero D2D/WARP!)
        draw_rounded_pill(dib.pixels_mut(), pw, ph, 6.0 * s, bg, p.border, 1.0 * s.max(1.0));

        let ((s1, d1, c1), (s2, d2, c2)) = if cfg.swap_up_down {
            ((up_str, false, p.up), (down_str, true, p.down))
        } else {
            ((down_str, true, p.down), (up_str, false, p.up))
        };
        let size_scale = (cfg.font_size / 11.5).clamp(0.85, 1.45);
        let dec_extra = if cfg.show_unit {
            match cfg.decimal_places { 0 => -4.0, 1 => 0.0, 2 => 7.0, _ => 14.0 }
        } else { -16.0 };
        let short_extra = if cfg.show_unit && cfg.short_unit { -14.0 } else { 0.0 };
        let net_w = ((62.0 + dec_extra + short_extra) * size_scale).max(40.0).ceil();

        let (lw, lh) = Self::logical_size(cfg, layout);
        let _ = lw;

        let ind_w = if cfg.use_text_labels { 22.0 } else { 10.0 };
        let mut text_items: Vec<(String, i32, i32, i32, i32, Rgb, bool, bool)> = Vec::with_capacity(8);
        // Tuple: (text, x0, y0, x1, y1, color, right_align, is_label)

        match layout {
            LiteLayout::CompactBar => {
                let mut x = 10.0_f32;
                let cy = lh * 0.5;
                if cfg.use_text_labels {
                    text_items.push((if d1 { "DN" } else { "UP" }.to_string(), (x * s) as i32, 0, ((x + ind_w) * s) as i32, ph, c1, false, true));
                } else {
                    draw_arrow(dib.pixels_mut(), pw, ph, (x + 4.0) * s, cy * s, d1, c1, s);
                }
                x += ind_w;
                text_items.push((s1, (x * s) as i32, 0, ((x + net_w) * s) as i32, ph, p.text, true, false));
                x += net_w + 10.0;

                if cfg.use_text_labels {
                    text_items.push((if d2 { "DN" } else { "UP" }.to_string(), (x * s) as i32, 0, ((x + ind_w) * s) as i32, ph, c2, false, true));
                } else {
                    draw_arrow(dib.pixels_mut(), pw, ph, (x + 4.0) * s, cy * s, d2, c2, s);
                }
                x += ind_w;
                text_items.push((s2, (x * s) as i32, 0, ((x + net_w) * s) as i32, ph, p.text, true, false));
                x += net_w;

                if cfg.show_cpu {
                    x += 8.0;
                    draw_vline(dib.pixels_mut(), pw, ph, (x * s) as i32, (6.5 * s) as i32, ((lh - 6.5) * s) as i32, p.divider);
                    x += 9.0;
                    text_items.push(("CPU".to_string(), (x * s) as i32, 0, ((x + 26.0) * s) as i32, ph - (3.0 * s) as i32, p.muted, false, true));
                    text_items.push((format!("{cpu_r}%"), ((x + 24.0) * s) as i32, 0, ((x + 54.0) * s) as i32, ph - (3.0 * s) as i32, p.metric_color(snap.cpu_pct), true, false));
                    draw_bar(dib.pixels_mut(), pw, ph, (x * s) as i32, ((lh - 5.0) * s) as i32, (54.0 * s) as i32, (2.2 * s).max(2.0) as i32, snap.cpu_pct, p.track, p.bar_color(snap.cpu_pct));
                    x += 54.0;
                }
                if cfg.show_ram {
                    x += 8.0;
                    draw_vline(dib.pixels_mut(), pw, ph, (x * s) as i32, (6.5 * s) as i32, ((lh - 6.5) * s) as i32, p.divider);
                    x += 9.0;
                    text_items.push(("RAM".to_string(), (x * s) as i32, 0, ((x + 26.0) * s) as i32, ph - (3.0 * s) as i32, p.muted, false, true));
                    text_items.push((format!("{ram_r}%"), ((x + 24.0) * s) as i32, 0, ((x + 54.0) * s) as i32, ph - (3.0 * s) as i32, p.metric_color(snap.ram_pct), true, false));
                    draw_bar(dib.pixels_mut(), pw, ph, (x * s) as i32, ((lh - 5.0) * s) as i32, (54.0 * s) as i32, (2.2 * s).max(2.0) as i32, snap.ram_pct, p.track, p.bar_color(snap.ram_pct));
                }
            }
            LiteLayout::DualRow => {
                let top_y = 3.0_f32;
                let row_h = (lh - 6.0) * 0.5;
                let bot_y = top_y + row_h;
                let x0 = 10.0_f32;

                if cfg.use_text_labels {
                    text_items.push((if d1 { "DN" } else { "UP" }.to_string(), (x0 * s) as i32, (top_y * s) as i32, ((x0 + ind_w) * s) as i32, ((top_y + row_h) * s) as i32, c1, false, true));
                    text_items.push((if d2 { "DN" } else { "UP" }.to_string(), (x0 * s) as i32, (bot_y * s) as i32, ((x0 + ind_w) * s) as i32, ((bot_y + row_h) * s) as i32, c2, false, true));
                } else {
                    draw_arrow(dib.pixels_mut(), pw, ph, (x0 + 4.0) * s, (top_y + row_h * 0.5) * s, d1, c1, s);
                    draw_arrow(dib.pixels_mut(), pw, ph, (x0 + 4.0) * s, (bot_y + row_h * 0.5) * s, d2, c2, s);
                }
                text_items.push((s1, ((x0 + ind_w) * s) as i32, (top_y * s) as i32, ((x0 + ind_w + net_w) * s) as i32, ((top_y + row_h) * s) as i32, p.text, true, false));
                text_items.push((s2, ((x0 + ind_w) * s) as i32, (bot_y * s) as i32, ((x0 + ind_w + net_w) * s) as i32, ((bot_y + row_h) * s) as i32, p.text, true, false));

                if cfg.show_cpu || cfg.show_ram {
                    let dx = x0 + ind_w + net_w + 9.0;
                    draw_vline(dib.pixels_mut(), pw, ph, (dx * s) as i32, (7.0 * s) as i32, ((lh - 7.0) * s) as i32, p.divider);
                    let sx = dx + 10.0;
                    let draw_stat = |items: &mut Vec<_>, px: &mut [u32], y: f32, lbl: &str, pct: f32, rpct: i32| {
                        items.push((lbl.to_string(), (sx * s) as i32, (y * s) as i32, ((sx + 26.0) * s) as i32, ((y + row_h - 2.0) * s) as i32, p.muted, false, true));
                        items.push((format!("{rpct}%"), ((sx + 24.0) * s) as i32, (y * s) as i32, ((sx + 54.0) * s) as i32, ((y + row_h - 2.0) * s) as i32, p.metric_color(pct), true, false));
                        draw_bar(px, pw, ph, (sx * s) as i32, ((y + row_h - 3.0) * s) as i32, (54.0 * s) as i32, (2.0 * s).max(2.0) as i32, pct, p.track, p.bar_color(pct));
                    };
                    if cfg.show_cpu && cfg.show_ram {
                        draw_stat(&mut text_items, dib.pixels_mut(), top_y, "CPU", snap.cpu_pct, cpu_r);
                        draw_stat(&mut text_items, dib.pixels_mut(), bot_y, "RAM", snap.ram_pct, ram_r);
                    } else if cfg.show_cpu {
                        draw_stat(&mut text_items, dib.pixels_mut(), (lh - row_h) * 0.5, "CPU", snap.cpu_pct, cpu_r);
                    } else {
                        draw_stat(&mut text_items, dib.pixels_mut(), (lh - row_h) * 0.5, "RAM", snap.ram_pct, ram_r);
                    }
                }
            }
        }

        // 2. Render crisp GDI text into cached black-mask scratch & alpha-composite onto DIB
        if self.mask.as_ref().is_none_or(|d| d.w != pw || d.h != ph) {
            self.mask = Dib::new(pw, ph);
        }
        if let Some(mask) = self.mask.as_mut() {
            mask.pixels_mut().fill(0);
            unsafe {
                let prev_font = SelectObject(mask.hdc, self.font_val.into());
                SetTextColor(mask.hdc, COLORREF(0x00FFFFFF));
                for (txt, x0, y0, x1, y1, color, right, is_lbl) in &text_items {
                    let f = if *is_lbl { self.font_lbl } else { self.font_val };
                    let _ = SelectObject(mask.hdc, f.into());
                    let mut wide: Vec<u16> = txt.encode_utf16().collect();
                    let mut rc = RECT { left: *x0, top: *y0, right: *x1, bottom: *y1 };
                    let flags = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | if *right { DT_RIGHT } else { DT_LEFT };
                    DrawTextW(mask.hdc, &mut wide, &mut rc, flags);
                    composite_text_mask(dib.pixels_mut(), mask.pixels_mut(), pw, *x0, *y0, *x1, *y1, *color);
                    // Clear only this item's tiny rect for the next glyph
                    for yy in (*y0).max(0)..(*y1).min(ph) {
                        let row = (yy * pw) as usize;
                        for xx in (*x0).max(0)..(*x1).min(pw) {
                            mask.pixels_mut()[row + xx as usize] = 0;
                        }
                    }
                }
                let _ = SelectObject(mask.hdc, prev_font);
            }
        }

        unsafe {
            let pt_dst = POINT { x: pos_x, y: pos_y };
            let sz = SIZE { cx: pw, cy: ph };
            let pt_src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(
                hwnd,
                None,
                Some(&pt_dst),
                Some(&sz),
                Some(dib.hdc),
                Some(&pt_src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
        }
        self.last_key = Some(key);
    }
}

#[inline]
pub(crate) fn premul(c: Rgb, cov: f32) -> u32 {
    let a = ((c.a as f32 / 255.0) * cov).clamp(0.0, 1.0);
    let r = (c.r as f32 * a).round() as u32;
    let g = (c.g as f32 * a).round() as u32;
    let b = (c.b as f32 * a).round() as u32;
    let aa = (a * 255.0).round() as u32;
    (aa << 24) | (r << 16) | (g << 8) | b
}

#[inline]
pub(crate) fn blend_over(dst: u32, src: Rgb, cov: f32) -> u32 {
    let sa = ((src.a as f32 / 255.0) * cov).clamp(0.0, 1.0);
    if sa <= 0.002 {
        return dst;
    }
    let da = ((dst >> 24) & 0xFF) as f32 / 255.0;
    let dr = ((dst >> 16) & 0xFF) as f32 / 255.0;
    let dg = ((dst >> 8) & 0xFF) as f32 / 255.0;
    let db = (dst & 0xFF) as f32 / 255.0;
    let inv = 1.0 - sa;
    let oa = sa + da * inv;
    let or = (src.r as f32 / 255.0) * sa + dr * inv;
    let og = (src.g as f32 / 255.0) * sa + dg * inv;
    let ob = (src.b as f32 / 255.0) * sa + db * inv;
    ((oa.clamp(0.0, 1.0) * 255.0).round() as u32) << 24
        | ((or.clamp(0.0, 1.0) * 255.0).round() as u32) << 16
        | ((og.clamp(0.0, 1.0) * 255.0).round() as u32) << 8
        | (ob.clamp(0.0, 1.0) * 255.0).round() as u32
}

/// Exact SDF anti-aliased rounded rectangle with crisp 1px border (no Direct2D needed!).
fn draw_rounded_pill(px: &mut [u32], w: i32, h: i32, r: f32, bg: Rgb, border: Rgb, bw: f32) {
    let hw = w as f32 * 0.5;
    let hh = h as f32 * 0.5;
    let rad = r.min(hw - 0.5).min(hh - 0.5);
    let bx = hw - rad - 0.5;
    let by = hh - rad - 0.5;
    for y in 0..h {
        let dy = (y as f32 + 0.5 - hh).abs() - by;
        let row = (y * w) as usize;
        for x in 0..w {
            let dx = (x as f32 + 0.5 - hw).abs() - bx;
            let qx = dx.max(0.0);
            let qy = dy.max(0.0);
            let dist = (qx * qx + qy * qy).sqrt() + dx.max(dy).min(0.0) - rad;
            let cov = (0.5 - dist).clamp(0.0, 1.0);
            if cov <= 0.002 {
                px[row + x as usize] = 0;
                continue;
            }
            let base = premul(bg, cov);
            let bcov = (0.5 - (dist + bw)).clamp(0.0, 1.0);
            let ring = (cov - bcov).clamp(0.0, 1.0);
            px[row + x as usize] = if ring > 0.002 {
                blend_over(base, border, ring)
            } else {
                base
            };
        }
    }
}

pub(crate) fn draw_vline(px: &mut [u32], w: i32, h: i32, x: i32, y0: i32, y1: i32, col: Rgb) {
    if x < 0 || x >= w {
        return;
    }
    for y in y0.max(0)..y1.min(h) {
        let i = (y * w + x) as usize;
        px[i] = blend_over(px[i], col, 1.0);
    }
}

pub(crate) fn draw_bar(px: &mut [u32], pw: i32, ph: i32, x: i32, y: i32, bw: i32, bh: i32, pct: f32, track: Rgb, fill: Rgb) {
    let fw = ((bw as f32) * (pct / 100.0).clamp(0.0, 1.0)).round() as i32;
    for yy in y.max(0)..(y + bh).min(ph) {
        let row = (yy * pw) as usize;
        for xx in x.max(0)..(x + bw).min(pw) {
            let col = if xx - x < fw { fill } else { track };
            px[row + xx as usize] = blend_over(px[row + xx as usize], col, 1.0);
        }
    }
}

pub(crate) fn draw_line_aa(px: &mut [u32], w: i32, h: i32, x0: f32, y0: f32, x1: f32, y1: f32, thick: f32, col: Rgb) {
    let min_x = (x0.min(x1) - thick - 1.0).floor().max(0.0) as i32;
    let max_x = (x0.max(x1) + thick + 1.0).ceil().min((w - 1) as f32) as i32;
    let min_y = (y0.min(y1) - thick - 1.0).floor().max(0.0) as i32;
    let max_y = (y0.max(y1) + thick + 1.0).ceil().min((h - 1) as f32) as i32;
    let vx = x1 - x0;
    let vy = y1 - y0;
    let len2 = (vx * vx + vy * vy).max(0.0001);
    let half = thick * 0.5;
    for y in min_y..=max_y {
        let py = y as f32 + 0.5;
        let row = (y * w) as usize;
        for x in min_x..=max_x {
            let pxf = x as f32 + 0.5;
            let t = (((pxf - x0) * vx + (py - y0) * vy) / len2).clamp(0.0, 1.0);
            let dx = pxf - (x0 + t * vx);
            let dy = py - (y0 + t * vy);
            let d = (dx * dx + dy * dy).sqrt() - half;
            let cov = (0.6 - d).clamp(0.0, 1.0);
            if cov > 0.01 {
                px[row + x as usize] = blend_over(px[row + x as usize], col, cov);
            }
        }
    }
}

pub(crate) fn draw_arrow(px: &mut [u32], w: i32, h: i32, cx: f32, cy: f32, down: bool, col: Rgb, s: f32) {
    let hh = 3.8 * s;
    let wing = 2.5 * s;
    let t = 1.35 * s;
    draw_line_aa(px, w, h, cx, cy - hh, cx, cy + hh, t, col);
    if down {
        draw_line_aa(px, w, h, cx - wing, cy + hh - wing, cx, cy + hh, t, col);
        draw_line_aa(px, w, h, cx + wing, cy + hh - wing, cx, cy + hh, t, col);
    } else {
        draw_line_aa(px, w, h, cx - wing, cy - hh + wing, cx, cy - hh, t, col);
        draw_line_aa(px, w, h, cx + wing, cy - hh + wing, cx, cy - hh, t, col);
    }
}

pub(crate) fn composite_text_mask(dst: &mut [u32], mask: &[u32], w: i32, x0: i32, y0: i32, x1: i32, y1: i32, col: Rgb) {
    let h = (dst.len() as i32) / w;
    for y in y0.max(0)..y1.min(h) {
        let row = (y * w) as usize;
        for x in x0.max(0)..x1.min(w) {
            let m = mask[row + x as usize];
            if m == 0 {
                continue;
            }
            let r = (m >> 16) & 0xFF;
            let g = (m >> 8) & 0xFF;
            let b = m & 0xFF;
            // Average ClearType RGB subpixel coverage into smooth grayscale alpha
            let cov = ((r + g + b) as f32) / (3.0 * 255.0);
            if cov > 0.01 {
                dst[row + x as usize] = blend_over(dst[row + x as usize], col, cov);
            }
        }
    }
}

#[allow(dead_code)]
fn compute_key(
    pos_x: i32,
    pos_y: i32,
    cfg: &Config,
    layout: LiteLayout,
    down_s: &str,
    up_s: &str,
    cpu_r: i32,
    ram_r: i32,
    hovered: bool,
    sys_dark: bool,
    dpi: u32,
) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let mut push = |v: u64| {
        h ^= v;
        h = h.wrapping_mul(0x100000001b3);
    };
    push(pos_x as u64);
    push(pos_y as u64);
    push(dpi as u64);
    push(hovered as u64);
    push(sys_dark as u64);
    push(layout as u64);
    push(cfg.theme as u64);
    push(cfg.color_style as u64);
    push(cfg.show_cpu as u64);
    push(cfg.show_ram as u64);
    push(cfg.swap_up_down as u64);
    push(cfg.use_text_labels as u64);
    push(cfg.opacity as u64);
    push(cfg.font_weight as u64);
    push(cfg.font_italic as u64);
    push((cfg.font_size * 10.0).round() as i32 as u64);
    push(cpu_r as u64);
    push(ram_r as u64);
    for b in down_s.bytes().chain(std::iter::once(0xFE)).chain(up_s.bytes()).chain(std::iter::once(0xFD)).chain(cfg.font_family.bytes()) {
        push(b as u64);
    }
    h
}

/// Minimal pure-GDI tray icon (zero Direct2D / zero DirectWrite!).
pub fn create_lite_tray_icon(dark_taskbar: bool) -> Option<HICON> {
    let sz = 32i32;
    let mut dib = Dib::new(sz, sz)?;
    let mask = Dib::new(sz, sz)?;
    dib.pixels_mut().fill(0);
    let accent = if dark_taskbar { Rgb::hex(0x60A5FA, 255) } else { Rgb::hex(0x2563EB, 255) };
    let fg = if dark_taskbar { Rgb::hex(0xF8FAFC, 255) } else { Rgb::hex(0x18181B, 255) };
    draw_line_aa(dib.pixels_mut(), sz, sz, 10.5, 6.0, 10.5, 26.0, 3.0, accent);
    draw_line_aa(dib.pixels_mut(), sz, sz, 5.5, 20.5, 10.5, 26.0, 3.0, accent);
    draw_line_aa(dib.pixels_mut(), sz, sz, 15.5, 20.5, 10.5, 26.0, 3.0, accent);
    draw_line_aa(dib.pixels_mut(), sz, sz, 21.5, 6.0, 21.5, 26.0, 3.0, fg);
    draw_line_aa(dib.pixels_mut(), sz, sz, 16.5, 11.5, 21.5, 6.0, 3.0, fg);
    draw_line_aa(dib.pixels_mut(), sz, sz, 26.5, 11.5, 21.5, 6.0, 3.0, fg);
    let ii = ICONINFO {
        fIcon: true.into(),
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: mask.hbmp,
        hbmColor: dib.hbmp,
    };
    unsafe { CreateIconIndirect(&ii).ok() }
}
