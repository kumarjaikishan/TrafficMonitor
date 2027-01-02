use crate::config::{Config, FontWeightKind, SkinKind, TaskbarLayout};
use crate::metrics::{HISTORY_LEN, Snapshot, format_bytes, format_speed_cfg};
use crate::theme::{Palette, rgba, with_alpha};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN,
    D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_CAP_STYLE_ROUND,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_LINE_JOIN_ROUND, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
    D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES, D2D1_SWEEP_DIRECTION_CLOCKWISE,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory,
    ID2D1LinearGradientBrush, ID2D1SolidColorBrush, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_FEATURE, DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_ITALIC, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_MEDIUM,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_RANGE, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTypography,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP, HDC,
    HGDIOBJ, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, HICON, ICONINFO, ULW_ALPHA, UpdateLayeredWindow,
};
use windows::core::{Result, w};
use windows_numerics::Vector2 as D2D_POINT_2F;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BannerTheme {
    SoftMint,
    BlossomRose,
    WarmSand,
    Starlight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiBtnKind {
    NavItem,
    Primary,
    Switch,
    Segment,
    Stepper,
    FontItem,
}

pub struct UiButton {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub label: String,
    pub active: bool,
    pub kind: UiBtnKind,
}

// Shared layout constants (logical DIPs, scaled by monitor DPI).
const RADIUS_DIP: f32 = 6.0;
const BAR_HEIGHT_DIP: f32 = 28.0;
const PAD_X_DIP: f32 = 10.0;
const NET_COL_W_DIP: f32 = 60.0;
const ARROW_BOX_W_DIP: f32 = 10.0;
const SECTION_GAP_DIP: f32 = 8.0;
const STAT_LABEL_W_DIP: f32 = 26.0;
const STAT_VALUE_W_DIP: f32 = 30.0;
const STAT_COL_W_DIP: f32 = STAT_LABEL_W_DIP + STAT_VALUE_W_DIP;

pub fn logical_size(cfg: &Config) -> (f32, f32) {
    Renderer::logical_size_with_cfg(cfg.skin, cfg)
}

pub fn logical_size_for(skin: SkinKind, show_cpu: bool, show_ram: bool) -> (f32, f32) {
    match skin {
        SkinKind::CompactBar => {
            let mut w = PAD_X_DIP * 2.0
                + ARROW_BOX_W_DIP
                + NET_COL_W_DIP
                + 10.0
                + ARROW_BOX_W_DIP
                + NET_COL_W_DIP;
            if show_cpu {
                w += SECTION_GAP_DIP + 1.0 + SECTION_GAP_DIP + STAT_COL_W_DIP;
            }
            if show_ram {
                w += SECTION_GAP_DIP + 1.0 + SECTION_GAP_DIP + STAT_COL_W_DIP;
            }
            (w.ceil(), BAR_HEIGHT_DIP)
        }
        SkinKind::MinimalNet => {
            let w = 9.0 * 2.0 + ARROW_BOX_W_DIP + NET_COL_W_DIP + 10.0 + ARROW_BOX_W_DIP + NET_COL_W_DIP;
            (w.ceil(), 24.0)
        }
        SkinKind::DualRow => {
            let has_stats = show_cpu || show_ram;
            let w = if has_stats {
                10.0 + ARROW_BOX_W_DIP + NET_COL_W_DIP + 9.0 + 1.0 + 9.0 + STAT_COL_W_DIP + 10.0
            } else {
                10.0 + ARROW_BOX_W_DIP + NET_COL_W_DIP + 10.0
            };
            (w.ceil(), 42.0)
        }
        SkinKind::VerticalCard => {
            let mut h = 24.0 + 41.0 + 24.0; // header + net rows + session footer
            if show_cpu {
                h += 22.0;
            }
            if show_ram {
                h += 22.0;
            }
            if show_cpu || show_ram {
                h += 8.0; // divider spacing
            }
            (184.0, h)
        }
        SkinKind::TelemetryGraph => {
            let h = if show_cpu || show_ram { 92.0 } else { 72.0 };
            (236.0, h)
        }
        SkinKind::ClassicGrid => {
            let h = if show_cpu || show_ram { 80.0 } else { 50.0 };
            (218.0, h)
        }
        SkinKind::MetroTiles => {
            let mut w = 132.0; // left slate network block
            if show_cpu {
                w += 78.0;
            }
            if show_ram {
                w += 78.0;
            }
            (w, 60.0)
        }
        SkinKind::BlueprintHud => {
            let h = if show_cpu || show_ram { 92.0 } else { 50.0 };
            (226.0, h)
        }
        SkinKind::FluentBlue => {
            let w = if show_cpu || show_ram { 268.0 } else { 150.0 };
            (w, 54.0)
        }
        SkinKind::RadialGauges => {
            let mut w = 12.0 + 94.0 + 12.0; // net column + outer padding
            if show_cpu {
                w += 62.0;
            }
            if show_ram {
                w += 62.0;
            }
            (w, 82.0)
        }
        SkinKind::NeumorphCard => {
            let h = if show_cpu || show_ram { 68.0 } else { 44.0 };
            (242.0, h)
        }
        SkinKind::ClayCard => {
            let h = if show_cpu || show_ram { 70.0 } else { 46.0 };
            (244.0, h)
        }
        SkinKind::GlassCard => {
            let h = if show_cpu || show_ram { 66.0 } else { 44.0 };
            (244.0, h)
        }
        SkinKind::SoftMint
        | SkinKind::BlossomRose
        | SkinKind::WarmSand
        | SkinKind::Starlight => {
            let h = if show_cpu || show_ram { 54.0 } else { 34.0 };
            (248.0, h)
        }
    }
}

pub fn pixel_size(cfg: &Config, dpi: u32) -> (i32, i32) {
    let scale = dpi as f32 / 96.0;
    let (lw, lh) = logical_size(cfg);
    let w = (lw * scale).ceil() as i32;
    let h = (lh * scale).ceil() as i32;
    (w.max(1), h.max(1))
}

struct DibSurface {
    hdc: HDC,
    hbmp: HBITMAP,
    old_obj: HGDIOBJ,
    width: i32,
    height: i32,
}

impl DibSurface {
    fn new(width: i32, height: i32) -> Result<Self> {
        unsafe {
            let hdc = CreateCompatibleDC(None);
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height, // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
            let hbmp = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let old_obj = SelectObject(hdc, hbmp.into());
            Ok(Self {
                hdc,
                hbmp,
                old_obj,
                width,
                height,
            })
        }
    }
}

impl Drop for DibSurface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.hdc, self.old_obj);
            let _ = DeleteObject(self.hbmp.into());
            let _ = DeleteDC(self.hdc);
        }
    }
}

pub struct Renderer {
    d2d_factory: ID2D1Factory,
    dwrite_factory: IDWriteFactory,
    dc_target: ID2D1DCRenderTarget,
    stroke_style: ID2D1StrokeStyle,
    fmt_val_right: IDWriteTextFormat,
    fmt_val_left: IDWriteTextFormat,
    fmt_val_lg_left: IDWriteTextFormat,
    fmt_val_xl_center: IDWriteTextFormat,
    fmt_label: IDWriteTextFormat,
    fmt_micro: IDWriteTextFormat,
    fmt_micro_center: IDWriteTextFormat,
    fmt_micro_right: IDWriteTextFormat,
    ui_title: IDWriteTextFormat,
    ui_body: IDWriteTextFormat,
    ui_micro: IDWriteTextFormat,
    ui_center: IDWriteTextFormat,
    tb_val_fmt: IDWriteTextFormat,
    tb_lbl_fmt: IDWriteTextFormat,
    tb_typo_key: (String, i32, FontWeightKind, bool),
    brush: ID2D1SolidColorBrush,
    last_widget_key: Option<u64>,
    last_tb_key: Option<u64>,
    typography: IDWriteTypography,
    typo_key: (String, i32, FontWeightKind, bool),
    dib: Option<DibSurface>,
    dpi: u32,
}

fn dwrite_weight(w: FontWeightKind) -> DWRITE_FONT_WEIGHT {
    match w {
        FontWeightKind::Regular => DWRITE_FONT_WEIGHT_NORMAL,
        FontWeightKind::Medium => DWRITE_FONT_WEIGHT_MEDIUM,
        FontWeightKind::SemiBold => DWRITE_FONT_WEIGHT_SEMI_BOLD,
        FontWeightKind::Bold => DWRITE_FONT_WEIGHT_BOLD,
    }
}

/// Returns crisp curated system font families confirmed installed on this Windows machine.
pub fn available_fonts() -> Vec<String> {
    let candidates = [
        "Segoe UI Variable Text",
        "Segoe UI",
        "Cascadia Mono",
        "Cascadia Code",
        "Consolas",
        "Arial",
        "Tahoma",
        "Verdana",
        "Calibri",
        "Trebuchet MS",
    ];
    let mut found = Vec::new();
    let Ok(dw): Result<IDWriteFactory> =
        (unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) })
    else {
        return vec!["Segoe UI".to_string()];
    };
    let mut col = None;
    if unsafe { dw.GetSystemFontCollection(&mut col, false) }.is_err() {
        return vec!["Segoe UI".to_string()];
    }
    let Some(col) = col else {
        return vec!["Segoe UI".to_string()];
    };
    for name in candidates {
        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        let mut idx = 0u32;
        let mut exists = windows::core::BOOL::from(false);
        if unsafe { col.FindFamilyName(windows::core::PCWSTR(wide.as_ptr()), &mut idx, &mut exists) }.is_ok()
            && exists.as_bool()
        {
            found.push(name.to_string());
        }
    }
    if found.is_empty() {
        found.push("Segoe UI".to_string());
    }
    found
}

/// Extra width allowance when user picks more decimals or larger font size.
pub fn net_col_width(cfg: &Config) -> f32 {
    let size_scale = (cfg.font_size / 11.5).clamp(0.85, 1.55);
    let dec_extra = if cfg.show_unit {
        match cfg.decimal_places {
            0 => -4.0,
            1 => 0.0,
            2 => 7.0,
            _ => 14.0,
        }
    } else {
        -16.0
    };
    let short_extra = if cfg.show_unit && cfg.short_unit { -14.0 } else { 0.0 };
    ((NET_COL_W_DIP + dec_extra + short_extra) * size_scale).max(40.0).ceil()
}

pub fn net_pair_mode(s: &Snapshot, cfg: &Config, p: &Palette, swap: bool) -> ((String, bool, D2D1_COLOR_F), (String, bool, D2D1_COLOR_F)) {
    let down = (format_speed_cfg(s.down_bps, cfg), true, p.down_accent);
    let up = (format_speed_cfg(s.up_bps, cfg), false, p.up_accent);
    if swap {
        (up, down)
    } else {
        (down, up)
    }
}

pub fn net_pair(s: &Snapshot, cfg: &Config, p: &Palette) -> ((String, bool, D2D1_COLOR_F), (String, bool, D2D1_COLOR_F)) {
    net_pair_mode(s, cfg, p, cfg.swap_up_down)
}

impl Renderer {
    pub fn new(dpi: u32) -> Result<Self> {
        let d2d_factory: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };

        let dwrite_factory: IDWriteFactory =
            unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };

        let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: dpi as f32,
            dpiY: dpi as f32,
            ..Default::default()
        };
        let dc_target = unsafe { d2d_factory.CreateDCRenderTarget(&rt_props)? };
        unsafe {
            dc_target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        }

        let stroke_props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            ..Default::default()
        };
        let stroke_style = unsafe { d2d_factory.CreateStrokeStyle(&stroke_props, None)? };

        let fmt_val_right = create_text_format(
            &dwrite_factory,
            11.5,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
        )?;
        let fmt_val_left = create_text_format(
            &dwrite_factory,
            11.5,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?;
        let fmt_val_lg_left = create_text_format(
            &dwrite_factory,
            12.5,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?;
        let fmt_val_xl_center = create_text_format(
            &dwrite_factory,
            15.5,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT_CENTER,
        )?;
        let fmt_label = create_text_format(
            &dwrite_factory,
            9.5,
            DWRITE_FONT_WEIGHT_MEDIUM,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?;
        let fmt_micro = create_text_format(
            &dwrite_factory,
            9.0,
            DWRITE_FONT_WEIGHT_MEDIUM,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?;
        let fmt_micro_center = create_text_format(
            &dwrite_factory,
            8.5,
            DWRITE_FONT_WEIGHT_MEDIUM,
            windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT_CENTER,
        )?;
        let fmt_micro_right = create_text_format(
            &dwrite_factory,
            9.0,
            DWRITE_FONT_WEIGHT_MEDIUM,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
        )?;
        let ui_title = create_text_format(
            &dwrite_factory,
            13.0,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?;
        let ui_body = create_text_format(
            &dwrite_factory,
            10.5,
            DWRITE_FONT_WEIGHT_MEDIUM,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?;
        let ui_micro = create_text_format(
            &dwrite_factory,
            9.0,
            DWRITE_FONT_WEIGHT_MEDIUM,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?;
        let ui_center = create_text_format(
            &dwrite_factory,
            9.5,
            DWRITE_FONT_WEIGHT_MEDIUM,
            DWRITE_TEXT_ALIGNMENT_CENTER,
        )?;
        let tb_val_fmt = create_text_format(
            &dwrite_factory,
            10.5,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
        )?;
        let tb_lbl_fmt = create_text_format(
            &dwrite_factory,
            8.5,
            DWRITE_FONT_WEIGHT_MEDIUM,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?;
        let brush = unsafe { dc_target.CreateSolidColorBrush(&rgba(0xFFFFFF, 1.0), None)? };

        let typography = unsafe { dwrite_factory.CreateTypography()? };
        unsafe {
            typography.AddFontFeature(DWRITE_FONT_FEATURE {
                nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
                parameter: 1,
            })?;
        }

        Ok(Self {
            d2d_factory,
            dwrite_factory,
            dc_target,
            stroke_style,
            fmt_val_right,
            fmt_val_left,
            fmt_val_lg_left,
            fmt_val_xl_center,
            fmt_label,
            fmt_micro,
            fmt_micro_center,
            fmt_micro_right,
            ui_title,
            ui_body,
            ui_micro,
            ui_center,
            tb_val_fmt,
            tb_lbl_fmt,
            tb_typo_key: (String::new(), 0, FontWeightKind::SemiBold, false),
            brush,
            last_widget_key: None,
            last_tb_key: None,
            typography,
            typo_key: ("Segoe UI Variable Text".to_string(), 115, FontWeightKind::SemiBold, false),
            dib: None,
            dpi,
        })
    }

    pub fn sync_typography(&mut self, cfg: &Config) {
        let size_key = (cfg.font_size * 10.0).round() as i32;
        let key = (cfg.font_family.clone(), size_key, cfg.font_weight, cfg.font_italic);
        if self.typo_key == key {
            return;
        }
        let w = dwrite_weight(cfg.font_weight);
        let italic = cfg.font_italic;
        let sz = cfg.font_size.clamp(8.5, 18.0);
        let fam = &cfg.font_family;

        let make = |s: f32, wt: DWRITE_FONT_WEIGHT, al: DWRITE_TEXT_ALIGNMENT| {
            create_text_format_styled(&self.dwrite_factory, fam, s, wt, italic, al)
        };
        if let (Ok(vr), Ok(vl), Ok(vlg), Ok(vxl), Ok(lbl), Ok(mic), Ok(micc), Ok(micr)) = (
            make(sz, w, DWRITE_TEXT_ALIGNMENT_TRAILING),
            make(sz, w, DWRITE_TEXT_ALIGNMENT_LEADING),
            make((sz + 1.0).min(19.0), w, DWRITE_TEXT_ALIGNMENT_LEADING),
            make((sz + 3.5).min(22.0), w, DWRITE_TEXT_ALIGNMENT_CENTER),
            make((sz - 2.0).max(8.0), DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_LEADING),
            make((sz - 2.5).max(7.5), DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_LEADING),
            make((sz - 3.0).max(7.5), DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_CENTER),
            make((sz - 2.5).max(7.5), DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_TRAILING),
        ) {
            self.fmt_val_right = vr;
            self.fmt_val_left = vl;
            self.fmt_val_lg_left = vlg;
            self.fmt_val_xl_center = vxl;
            self.fmt_label = lbl;
            self.fmt_micro = mic;
            self.fmt_micro_center = micc;
            self.fmt_micro_right = micr;
            self.typo_key = key;
        }
    }

    pub fn invalidate_cache(&mut self) {
        self.last_widget_key = None;
        self.last_tb_key = None;
    }

    pub fn sync_taskbar_typography(&mut self, cfg: &Config) {
        let sz = cfg.taskbar_font_size.clamp(8.5, 15.0);
        let key = (cfg.font_family.clone(), (sz * 10.0).round() as i32, cfg.font_weight, cfg.font_italic);
        if self.tb_typo_key == key {
            return;
        }
        if let (Ok(vf), Ok(lf)) = (
            create_text_format_styled(
                &self.dwrite_factory,
                &cfg.font_family,
                sz,
                dwrite_weight(cfg.font_weight),
                cfg.font_italic,
                DWRITE_TEXT_ALIGNMENT_TRAILING,
            ),
            create_text_format_styled(
                &self.dwrite_factory,
                &cfg.font_family,
                (sz - 2.0).max(7.5),
                DWRITE_FONT_WEIGHT_MEDIUM,
                false,
                DWRITE_TEXT_ALIGNMENT_LEADING,
            ),
        ) {
            self.tb_val_fmt = vf;
            self.tb_lbl_fmt = lf;
            self.tb_typo_key = key;
        }
    }

    /// Computes logical `(width, height)` for the Taskbar companion window.
    pub fn taskbar_logical_size(cfg: &Config) -> (f32, f32) {
        let sz_scale = (cfg.taskbar_font_size / 11.5).clamp(0.75, 1.35);
        let dec_extra = if cfg.show_unit {
            match cfg.decimal_places { 0 => -4.0, 1 => 0.0, 2 => 7.0, _ => 14.0 }
        } else { -16.0 };
        let short_extra = if cfg.show_unit && cfg.short_unit { -14.0 } else { 0.0 };
        let net_w = ((NET_COL_W_DIP + dec_extra + short_extra) * sz_scale).max(38.0).ceil();
        let ind_w = tb_dir_width(cfg);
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
                if cfg.taskbar_show_cpu {
                    w += 64.0;
                }
                if cfg.taskbar_show_ram {
                    w += 64.0;
                }
                let h = (cfg.taskbar_font_size + 14.0).clamp(24.0, 36.0).ceil();
                (w.ceil(), h)
            }
        }
    }

    /// Renders the taskbar strip body into `(ox, oy) .. (ox + log_w, oy + log_h)`.
    /// Used both for the live taskbar window and the live preview in the `Taskbar` tab.
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn draw_taskbar_body(
        &self,
        brush: &ID2D1SolidColorBrush,
        ox: f32,
        oy: f32,
        log_w: f32,
        log_h: f32,
        cfg: &Config,
        snapshot: &Snapshot,
        hovered: bool,
        dark_taskbar: bool,
    ) -> Result<()> {
        let mut p = Palette::resolve(cfg.theme, cfg.color_style, 100);
        let accent = p.ui_accent;
        let fg = match cfg.taskbar_color_mode {
            crate::config::TaskbarColorMode::Accent => accent,
            _ => if dark_taskbar { rgba(0xF8FAFC, 0.96) } else { rgba(0x18181B, 0.94) },
        };
        let muted = if dark_taskbar { rgba(0xCBD5E1, 0.78) } else { rgba(0x52525B, 0.85) };
        let div = if dark_taskbar { rgba(0xFFFFFF, 0.16) } else { rgba(0x18181B, 0.16) };
        p.text_primary = fg;
        p.text_muted = muted;
        match cfg.taskbar_color_mode {
            crate::config::TaskbarColorMode::Monochrome => {
                p.down_accent = fg;
                p.up_accent = muted;
            }
            crate::config::TaskbarColorMode::Accent => {
                p.down_accent = accent;
                p.up_accent = with_alpha(accent, 0.78);
            }
            crate::config::TaskbarColorMode::Theme => {}
        }

        let sz = cfg.taskbar_font_size.clamp(8.5, 15.0);
        // Use cached formats when synced, otherwise fallback for Settings preview.
        let (tb_val_fmt, tb_lbl_fmt) = if self.tb_typo_key.1 == (sz * 10.0).round() as i32
            && self.tb_typo_key.0 == cfg.font_family
            && self.tb_typo_key.2 == cfg.font_weight
            && self.tb_typo_key.3 == cfg.font_italic
        {
            (self.tb_val_fmt.clone(), self.tb_lbl_fmt.clone())
        } else {
            (
                create_text_format_styled(
                    &self.dwrite_factory,
                    &cfg.font_family,
                    sz,
                    dwrite_weight(cfg.font_weight),
                    cfg.font_italic,
                    DWRITE_TEXT_ALIGNMENT_TRAILING,
                )?,
                create_text_format_styled(
                    &self.dwrite_factory,
                    &cfg.font_family,
                    (sz - 2.0).max(7.5),
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    false,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
            )
        };
        let sz_scale = (sz / 11.5).clamp(0.75, 1.35);
        let dec_extra = if cfg.show_unit {
            match cfg.decimal_places { 0 => -4.0, 1 => 0.0, 2 => 7.0, _ => 14.0 }
        } else { -16.0 };
        let short_extra = if cfg.show_unit && cfg.short_unit { -14.0 } else { 0.0 };
        let net_w = ((NET_COL_W_DIP + dec_extra + short_extra) * sz_scale).max(38.0).ceil();
        let ((s1, d1, c1), (s2, d2, c2)) = net_pair_mode(snapshot, cfg, &p, cfg.taskbar_swap_up_down);

        unsafe {
            let pill = D2D1_ROUNDED_RECT {
                rect: rect(ox + 0.5, oy + 0.5, ox + log_w - 0.5, oy + log_h - 0.5),
                radiusX: 5.0,
                radiusY: 5.0,
            };
            match cfg.taskbar_bg_mode {
                crate::config::TaskbarBgMode::None => {}
                crate::config::TaskbarBgMode::Hover => {
                    if hovered {
                        let hov_bg = if dark_taskbar { rgba(0xFFFFFF, 0.09) } else { rgba(0x000000, 0.07) };
                        brush.SetColor(&hov_bg);
                        self.dc_target.FillRoundedRectangle(&pill, brush);
                    }
                }
                crate::config::TaskbarBgMode::Frosted => {
                    let bg = if dark_taskbar { rgba(0x1E222A, 0.56) } else { rgba(0xFFFFFF, 0.62) };
                    brush.SetColor(&bg);
                    self.dc_target.FillRoundedRectangle(&pill, brush);
                }
                crate::config::TaskbarBgMode::Solid => {
                    let bg = if dark_taskbar { rgba(0x161920, 0.94) } else { rgba(0xF8FAFC, 0.95) };
                    brush.SetColor(&bg);
                    self.dc_target.FillRoundedRectangle(&pill, brush);
                }
            }
            if cfg.taskbar_show_border {
                let bdr = if dark_taskbar { rgba(0xFFFFFF, 0.16) } else { rgba(0x0F172A, 0.14) };
                brush.SetColor(&bdr);
                self.dc_target.DrawRoundedRectangle(&pill, brush, 1.0, None);
            }

            let ind_w = tb_dir_width(cfg);
            match cfg.taskbar_layout {
                TaskbarLayout::DualRow => {
                    let row_h = (log_h - 4.0) * 0.5;
                    let x0 = ox + 8.0;
                    self.draw_dir_mark_mode(brush, x0, oy + 2.0, oy + 2.0 + row_h, d1, c1, cfg.taskbar_use_text_labels, &tb_lbl_fmt)?;
                    self.draw_tabular_text(&s1, &tb_val_fmt, rect(x0 + ind_w, oy + 2.0, x0 + ind_w + net_w, oy + 2.0 + row_h), brush, fg)?;
                    self.draw_dir_mark_mode(brush, x0, oy + 2.0 + row_h, oy + 2.0 + row_h * 2.0, d2, c2, cfg.taskbar_use_text_labels, &tb_lbl_fmt)?;
                    self.draw_tabular_text(&s2, &tb_val_fmt, rect(x0 + ind_w, oy + 2.0 + row_h, x0 + ind_w + net_w, oy + 2.0 + row_h * 2.0), brush, fg)?;

                    if cfg.taskbar_show_cpu || cfg.taskbar_show_ram {
                        let dx = x0 + ind_w + net_w + 6.0;
                        self.draw_v_divider(brush, dx, oy + 6.0, oy + log_h - 6.0, div);
                        let sx = dx + 6.0;
                        let right = ox + log_w - 6.0;
                        if cfg.taskbar_show_cpu && cfg.taskbar_show_ram {
                            self.draw_tabular_text("C", &tb_lbl_fmt, rect(sx, oy + 2.0, sx + 12.0, oy + 2.0 + row_h), brush, muted)?;
                            self.draw_tabular_text(&format!("{:.0}%", snapshot.cpu_pct), &tb_val_fmt, rect(sx + 10.0, oy + 2.0, right, oy + 2.0 + row_h), brush, fg)?;
                            self.draw_tabular_text("M", &tb_lbl_fmt, rect(sx, oy + 2.0 + row_h, sx + 12.0, oy + 2.0 + row_h * 2.0), brush, muted)?;
                            self.draw_tabular_text(&format!("{:.0}%", snapshot.ram_pct), &tb_val_fmt, rect(sx + 10.0, oy + 2.0 + row_h, right, oy + 2.0 + row_h * 2.0), brush, fg)?;
                            if cfg.taskbar_show_meters {
                                self.draw_meter_bar(brush, sx, oy + 2.0 + row_h - 2.0, right - sx, 1.5, snapshot.cpu_pct, &p);
                                self.draw_meter_bar(brush, sx, oy + log_h - 3.5, right - sx, 1.5, snapshot.ram_pct, &p);
                            }
                        } else if cfg.taskbar_show_cpu {
                            self.draw_tabular_text("CPU", &tb_lbl_fmt, rect(sx, oy + 2.0, right, oy + log_h * 0.48), brush, muted)?;
                            self.draw_tabular_text(&format!("{:.0}%", snapshot.cpu_pct), &tb_val_fmt, rect(sx, oy + log_h * 0.40, right, oy + log_h - 3.0), brush, fg)?;
                            if cfg.taskbar_show_meters {
                                self.draw_meter_bar(brush, sx, oy + log_h - 4.0, right - sx, 2.0, snapshot.cpu_pct, &p);
                            }
                        } else {
                            self.draw_tabular_text("RAM", &tb_lbl_fmt, rect(sx, oy + 2.0, right, oy + log_h * 0.48), brush, muted)?;
                            self.draw_tabular_text(&format!("{:.0}%", snapshot.ram_pct), &tb_val_fmt, rect(sx, oy + log_h * 0.40, right, oy + log_h - 3.0), brush, fg)?;
                            if cfg.taskbar_show_meters {
                                self.draw_meter_bar(brush, sx, oy + log_h - 4.0, right - sx, 2.0, snapshot.ram_pct, &p);
                            }
                        }
                    }
                }
                TaskbarLayout::SingleRow => {
                    let mut x = ox + 8.0;
                    self.draw_dir_mark_mode(brush, x, oy, oy + log_h, d1, c1, cfg.taskbar_use_text_labels, &tb_lbl_fmt)?;
                    x += ind_w;
                    self.draw_tabular_text(&s1, &tb_val_fmt, rect(x, oy, x + net_w, oy + log_h), brush, fg)?;
                    x += net_w + 10.0;
                    self.draw_dir_mark_mode(brush, x, oy, oy + log_h, d2, c2, cfg.taskbar_use_text_labels, &tb_lbl_fmt)?;
                    x += ind_w;
                    self.draw_tabular_text(&s2, &tb_val_fmt, rect(x, oy, x + net_w, oy + log_h), brush, fg)?;
                    x += net_w;
                    if cfg.taskbar_show_cpu {
                        x += 7.0;
                        self.draw_v_divider(brush, x, oy + 6.0, oy + log_h - 6.0, div);
                        x += 7.0;
                        self.draw_tabular_text("CPU", &tb_lbl_fmt, rect(x, oy, x + 22.0, oy + log_h), brush, muted)?;
                        self.draw_tabular_text(&format!("{:.0}%", snapshot.cpu_pct), &tb_val_fmt, rect(x + 20.0, oy, x + 50.0, oy + log_h), brush, fg)?;
                        if cfg.taskbar_show_meters {
                            self.draw_meter_bar(brush, x, oy + log_h - 4.5, 50.0, 1.8, snapshot.cpu_pct, &p);
                        }
                        x += 50.0;
                    }
                    if cfg.taskbar_show_ram {
                        x += 7.0;
                        self.draw_v_divider(brush, x, oy + 6.0, oy + log_h - 6.0, div);
                        x += 7.0;
                        self.draw_tabular_text("RAM", &tb_lbl_fmt, rect(x, oy, x + 22.0, oy + log_h), brush, muted)?;
                        self.draw_tabular_text(&format!("{:.0}%", snapshot.ram_pct), &tb_val_fmt, rect(x + 20.0, oy, x + 50.0, oy + log_h), brush, fg)?;
                        if cfg.taskbar_show_meters {
                            self.draw_meter_bar(brush, x, oy + log_h - 4.5, 50.0, 1.8, snapshot.ram_pct, &p);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Renders the compact taskbar-embedded speed strip docked left of the clock / Wi-Fi tray.
    pub fn render_taskbar_and_present(
        &mut self,
        hwnd: HWND,
        pos_x: i32,
        pos_y: i32,
        cfg: &Config,
        snapshot: &Snapshot,
        hovered: bool,
        dark_taskbar: bool,
    ) -> Result<()> {
        self.sync_taskbar_typography(cfg);
        let key = compute_tb_key(pos_x, pos_y, cfg, snapshot, hovered, dark_taskbar, self.dpi);
        if self.last_tb_key == Some(key) {
            return Ok(());
        }
        let scale = self.dpi as f32 / 96.0;
        let (log_w, log_h) = Self::taskbar_logical_size(cfg);
        let px_w = (log_w * scale).ceil() as i32;
        let px_h = (log_h * scale).ceil() as i32;
        let dib_hdc = self.ensure_dib(px_w, px_h)?.hdc;
        let bind_rect = RECT { left: 0, top: 0, right: px_w, bottom: px_h };
        let brush = self.brush.clone();
        unsafe {
            self.dc_target.BindDC(dib_hdc, &bind_rect)?;
            self.dc_target.BeginDraw();
            // Clear with alpha = 1/255 (~0.0045) so the full strip receives hover & right-click
            // even when Background: None (completely invisible visually).
            self.dc_target.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.005 }));
            self.draw_taskbar_body(&brush, 0.0, 0.0, log_w, log_h, cfg, snapshot, hovered, dark_taskbar)?;
            let end_res = self.dc_target.EndDraw(None, None);
            if end_res.is_err() {
                return end_res;
            }
            let pt_dst = POINT { x: pos_x, y: pos_y };
            let size = SIZE { cx: px_w, cy: px_h };
            let pt_src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            UpdateLayeredWindow(
                hwnd,
                None,
                Some(&pt_dst),
                Some(&size),
                Some(dib_hdc),
                Some(&pt_src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )?;
        }
        self.last_tb_key = Some(key);
        Ok(())
    }

    pub fn logical_size_with_cfg(skin: SkinKind, cfg: &Config) -> (f32, f32) {
        let net_w = net_col_width(cfg);
        let ind_w = dir_width(cfg);
        let show_cpu = cfg.show_cpu;
        let show_ram = cfg.show_ram;
        match skin {
            SkinKind::CompactBar => {
                let mut w = PAD_X_DIP * 2.0 + ind_w + net_w + 10.0 + ind_w + net_w;
                if show_cpu {
                    w += SECTION_GAP_DIP + 1.0 + SECTION_GAP_DIP + STAT_COL_W_DIP;
                }
                if show_ram {
                    w += SECTION_GAP_DIP + 1.0 + SECTION_GAP_DIP + STAT_COL_W_DIP;
                }
                let h = (cfg.font_size + 16.5).max(BAR_HEIGHT_DIP).ceil();
                (w.ceil(), h)
            }
            SkinKind::MinimalNet => {
                let w = 9.0 * 2.0 + ind_w + net_w + 10.0 + ind_w + net_w;
                let h = (cfg.font_size + 12.5).max(24.0).ceil();
                (w.ceil(), h)
            }
            SkinKind::DualRow => {
                let has_stats = show_cpu || show_ram;
                let w = if has_stats {
                    10.0 + ind_w + net_w + 9.0 + 1.0 + 9.0 + STAT_COL_W_DIP + 10.0
                } else {
                    10.0 + ind_w + net_w + 10.0
                };
                let h = (cfg.font_size * 2.0 + 19.0).max(42.0).ceil();
                (w.ceil(), h)
            }
            other => logical_size_for(other, show_cpu, show_ram),
        }
    }

    pub fn set_dpi(&mut self, dpi: u32) {
        if self.dpi != dpi {
            self.dpi = dpi;
            unsafe {
                self.dc_target.SetDpi(dpi as f32, dpi as f32);
            }
            self.dib = None;
            self.invalidate_cache();
        }
    }

    fn ensure_dib(&mut self, width: i32, height: i32) -> Result<&DibSurface> {
        let needs_new = match &self.dib {
            Some(d) => d.width != width || d.height != height,
            None => true,
        };
        if needs_new {
            self.dib = Some(DibSurface::new(width, height)?);
        }
        Ok(self.dib.as_ref().unwrap())
    }

    pub fn render_and_present(
        &mut self,
        hwnd: HWND,
        pos_x: i32,
        pos_y: i32,
        cfg: &Config,
        snapshot: &Snapshot,
        hovered: bool,
    ) -> Result<()> {
        self.sync_typography(cfg);
        let key = if cfg.skin == SkinKind::TelemetryGraph {
            None
        } else {
            Some(compute_widget_key(pos_x, pos_y, cfg, snapshot, hovered, self.dpi))
        };
        if key.is_some() && self.last_widget_key == key {
            return Ok(());
        }
        let (px_w, px_h) = pixel_size(cfg, self.dpi);
        let (log_w, log_h) = logical_size(cfg);
        let palette = Palette::resolve(cfg.theme, cfg.color_style, cfg.opacity);

        let dib_hdc = self.ensure_dib(px_w, px_h)?.hdc;
        let bind_rect = RECT {
            left: 0,
            top: 0,
            right: px_w,
            bottom: px_h,
        };
        let brush = self.brush.clone();

        unsafe {
            self.dc_target.BindDC(dib_hdc, &bind_rect)?;
            self.dc_target.BeginDraw();
            self.dc_target.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));

            let bg_color = if hovered {
                palette.surface_hover
            } else {
                palette.surface
            };
            let border_color = if hovered {
                palette.border_hover
            } else {
                palette.border
            };

            self.draw_skin_at(&brush, cfg.skin, log_w, log_h, cfg, snapshot, &palette, bg_color, border_color)?;

            let end_res = self.dc_target.EndDraw(None, None);
            if end_res.is_err() {
                return end_res;
            }

            let pt_dst = POINT { x: pos_x, y: pos_y };
            let size = SIZE {
                cx: px_w,
                cy: px_h,
            };
            let pt_src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            UpdateLayeredWindow(
                hwnd,
                None,
                Some(&pt_dst),
                Some(&size),
                Some(dib_hdc),
                Some(&pt_src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )?;
        }
        self.last_widget_key = key;

        Ok(())
    }

    /// Draws a single skin in local coordinates `(0, 0) .. (log_w, log_h)`.
    /// Used both for the live floating widget and for scaled thumbnails inside the Skin Gallery.
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn draw_skin_at(
        &self,
        brush: &ID2D1SolidColorBrush,
        skin: SkinKind,
        log_w: f32,
        log_h: f32,
        cfg: &Config,
        snapshot: &Snapshot,
        palette: &Palette,
        bg_color: D2D1_COLOR_F,
        border_color: D2D1_COLOR_F,
    ) -> Result<()> {
        unsafe {
            let half = 0.5_f32;
            let card_rect = D2D1_ROUNDED_RECT {
                rect: rect(half, half, log_w - half, log_h - half),
                radiusX: RADIUS_DIP,
                radiusY: RADIUS_DIP,
            };

            let custom_border;
            // Decouple standard flat skins from the Neumorphic Settings surface theme!
            // Compact Bar, Minimal Net, Dual-Row, Radial Gauges, etc. stay crisp & flat.
            let flat_p = if palette.is_neu {
                if palette.is_dark {
                    Palette::dark(palette.surface.a)
                } else {
                    Palette::light(palette.surface.a)
                }
            } else {
                *palette
            };
            let flat_bg = if palette.is_neu { flat_p.surface } else { bg_color };
            let flat_border = if palette.is_neu { flat_p.border } else { border_color };

            match skin {
                SkinKind::NeumorphCard => {
                    self.draw_neu_card(brush, half, half, log_w - 1.0, log_h - 1.0, 12.0, palette);
                    self.render_neumorph_card(brush, log_w, log_h, cfg, snapshot, palette)?;
                    return Ok(());
                }
                SkinKind::ClayCard => {
                    self.render_clay_card(brush, log_w, log_h, cfg, snapshot, palette)?;
                    return Ok(());
                }
                SkinKind::GlassCard => {
                    self.render_glass_card(brush, log_w, log_h, cfg, snapshot, palette)?;
                    return Ok(());
                }
                SkinKind::SoftMint => {
                    let g = self.make_linear_gradient(0.0, 0.0, log_w, log_h, rgba(0xF8FEF4, palette.surface.a.max(0.95)), rgba(0xE8F9DF, palette.surface.a.max(0.95)))?;
                    self.dc_target.FillRoundedRectangle(&card_rect, &g);
                    self.render_themed_banner(brush, log_w, log_h, cfg, snapshot, BannerTheme::SoftMint)?;
                    custom_border = rgba(0x52B757, 0.85);
                }
                SkinKind::BlossomRose => {
                    let g = self.make_linear_gradient(0.0, 0.0, log_w, log_h, rgba(0xFFF8FB, palette.surface.a.max(0.95)), rgba(0xFDE7F0, palette.surface.a.max(0.95)))?;
                    self.dc_target.FillRoundedRectangle(&card_rect, &g);
                    self.render_themed_banner(brush, log_w, log_h, cfg, snapshot, BannerTheme::BlossomRose)?;
                    custom_border = rgba(0xF472B6, 0.85);
                }
                SkinKind::WarmSand => {
                    let g = self.make_linear_gradient(0.0, 0.0, log_w, log_h, rgba(0xFEF7EE, palette.surface.a.max(0.95)), rgba(0xF4DDC5, palette.surface.a.max(0.95)))?;
                    self.dc_target.FillRoundedRectangle(&card_rect, &g);
                    self.render_themed_banner(brush, log_w, log_h, cfg, snapshot, BannerTheme::WarmSand)?;
                    custom_border = rgba(0xD4A373, 0.72);
                }
                SkinKind::Starlight => {
                    let g = self.make_linear_gradient(0.0, 0.0, log_w, log_h, rgba(0x2B3149, palette.surface.a.max(0.95)), rgba(0x1D2133, palette.surface.a.max(0.95)))?;
                    self.dc_target.FillRoundedRectangle(&card_rect, &g);
                    self.render_themed_banner(brush, log_w, log_h, cfg, snapshot, BannerTheme::Starlight)?;
                    custom_border = rgba(0x94A3B8, 0.35);
                }
                SkinKind::MetroTiles => {
                    brush.SetColor(&rgba(0x1E293B, palette.surface.a.max(0.88)));
                    self.dc_target.FillRoundedRectangle(&card_rect, brush);
                    self.render_metro_tiles(brush, log_w, log_h, cfg, snapshot, &flat_p)?;
                    custom_border = rgba(0xFFFFFF, 0.14);
                }
                SkinKind::BlueprintHud => {
                    let g = self.make_linear_gradient(
                        0.0, 0.0, log_w, log_h,
                        rgba(0x0D1B26, palette.surface.a.max(0.90)),
                        rgba(0x142938, palette.surface.a.max(0.90)),
                    )?;
                    self.dc_target.FillRoundedRectangle(&card_rect, &g);
                    self.render_blueprint_hud(brush, log_w, log_h, cfg, snapshot, &flat_p)?;
                    custom_border = rgba(0x22D3EE, 0.30);
                }
                SkinKind::FluentBlue => {
                    let g = self.make_linear_gradient(
                        0.0, 0.0, log_w, log_h,
                        rgba(0x0A2540, palette.surface.a.max(0.92)),
                        rgba(0x0E4E8A, palette.surface.a.max(0.92)),
                    )?;
                    self.dc_target.FillRoundedRectangle(&card_rect, &g);
                    self.render_fluent_blue(brush, log_w, log_h, cfg, snapshot, &flat_p)?;
                    custom_border = rgba(0x60A5FA, 0.32);
                }
                _ => {
                    brush.SetColor(&flat_bg);
                    self.dc_target.FillRoundedRectangle(&card_rect, brush);
                    custom_border = flat_border;
                    match skin {
                        SkinKind::CompactBar => self.render_compact_bar(brush, log_h, cfg, snapshot, &flat_p)?,
                        SkinKind::MinimalNet => self.render_minimal_net(brush, log_h, cfg, snapshot, &flat_p)?,
                        SkinKind::DualRow => self.render_dual_row(brush, log_h, cfg, snapshot, &flat_p)?,
                        SkinKind::VerticalCard => self.render_vertical_card(brush, log_w, log_h, cfg, snapshot, &flat_p)?,
                        SkinKind::TelemetryGraph => self.render_telemetry_graph(brush, log_w, log_h, cfg, snapshot, &flat_p)?,
                        SkinKind::ClassicGrid => self.render_classic_grid(brush, log_w, log_h, cfg, snapshot, &flat_p)?,
                        SkinKind::RadialGauges => self.render_radial_gauges(brush, log_w, log_h, cfg, snapshot, &flat_p)?,
                        _ => {}
                    }
                }
            }

            brush.SetColor(&custom_border);
            self.dc_target
                .DrawRoundedRectangle(&card_rect, brush, if matches!(skin, SkinKind::SoftMint | SkinKind::BlossomRose) { 1.5 } else { 1.0 }, None);
        }
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Skin 1: Compact Bar (default horizontal taskbar companion)
    // -------------------------------------------------------------------------
    unsafe fn render_compact_bar(
        &self,
        brush: &ID2D1SolidColorBrush,
        log_h: f32,
        cfg: &Config,
        s: &Snapshot,
        p: &Palette,
    ) -> Result<()> {
        let mut x = PAD_X_DIP;
        let net_w = net_col_width(cfg);
        let ind_w = dir_width(cfg);
        let ((s1, d1, c1), (s2, d2, c2)) = net_pair(s, cfg, p);

        unsafe {
            self.draw_dir_mark(brush, x, 0.0, log_h, d1, c1, cfg, &self.fmt_micro)?;
            x += ind_w;
            self.draw_tabular_text(
                &s1,
                &self.fmt_val_right,
                rect(x, 0.0, x + net_w, log_h),
                brush,
                p.text_primary,
            )?;
            x += net_w + 10.0;

            self.draw_dir_mark(brush, x, 0.0, log_h, d2, c2, cfg, &self.fmt_micro)?;
            x += ind_w;
            self.draw_tabular_text(
                &s2,
                &self.fmt_val_right,
                rect(x, 0.0, x + net_w, log_h),
                brush,
                p.text_primary,
            )?;
            x += net_w;

            if cfg.show_cpu {
                x += SECTION_GAP_DIP;
                self.draw_v_divider(brush, x, 7.0, log_h - 7.0, p.divider);
                x += 1.0 + SECTION_GAP_DIP;
                self.draw_inline_stat(brush, x, log_h, "CPU", s.cpu_pct, p)?;
                x += STAT_COL_W_DIP;
            }
            if cfg.show_ram {
                x += SECTION_GAP_DIP;
                self.draw_v_divider(brush, x, 7.0, log_h - 7.0, p.divider);
                x += 1.0 + SECTION_GAP_DIP;
                self.draw_inline_stat(brush, x, log_h, "RAM", s.ram_pct, p)?;
            }
        }
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Skin 2: Minimal Net (ultra-slim network-only strip)
    // -------------------------------------------------------------------------
    unsafe fn render_minimal_net(
        &self,
        brush: &ID2D1SolidColorBrush,
        log_h: f32,
        cfg: &Config,
        s: &Snapshot,
        p: &Palette,
    ) -> Result<()> {
        let mut x = 9.0;
        let net_w = net_col_width(cfg);
        let ind_w = dir_width(cfg);
        let ((s1, d1, c1), (s2, d2, c2)) = net_pair(s, cfg, p);
        unsafe {
            self.draw_dir_mark(brush, x, 0.0, log_h, d1, c1, cfg, &self.fmt_micro)?;
            x += ind_w;
            self.draw_tabular_text(
                &s1,
                &self.fmt_val_right,
                rect(x, 0.0, x + net_w, log_h),
                brush,
                p.text_primary,
            )?;
            x += net_w + 10.0;

            self.draw_dir_mark(brush, x, 0.0, log_h, d2, c2, cfg, &self.fmt_micro)?;
            x += ind_w;
            self.draw_tabular_text(
                &s2,
                &self.fmt_val_right,
                rect(x, 0.0, x + net_w, log_h),
                brush,
                p.text_primary,
            )?;
        }
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Skin 3: Classic Dual-Row (TrafficMonitor 2-line corner widget)
    // -------------------------------------------------------------------------
    unsafe fn render_dual_row(
        &self,
        brush: &ID2D1SolidColorBrush,
        log_h: f32,
        cfg: &Config,
        s: &Snapshot,
        p: &Palette,
    ) -> Result<()> {
        let x0 = 10.0;
        let top_y = 3.0;
        let row_h = (log_h - 6.0) * 0.5;
        let bot_y = top_y + row_h;
        let net_w = net_col_width(cfg);
        let ind_w = dir_width(cfg);
        let ((s1, d1, c1), (s2, d2, c2)) = net_pair(s, cfg, p);

        unsafe {
            self.draw_dir_mark(brush, x0, top_y, top_y + row_h, d1, c1, cfg, &self.fmt_micro)?;
            self.draw_tabular_text(
                &s1,
                &self.fmt_val_right,
                rect(x0 + ind_w, top_y, x0 + ind_w + net_w, top_y + row_h),
                brush,
                p.text_primary,
            )?;

            self.draw_dir_mark(brush, x0, bot_y, bot_y + row_h, d2, c2, cfg, &self.fmt_micro)?;
            self.draw_tabular_text(
                &s2,
                &self.fmt_val_right,
                rect(x0 + ind_w, bot_y, x0 + ind_w + net_w, bot_y + row_h),
                brush,
                p.text_primary,
            )?;

            if cfg.show_cpu || cfg.show_ram {
                let div_x = x0 + ind_w + net_w + 9.0;
                self.draw_v_divider(brush, div_x, 8.0, log_h - 8.0, p.divider);
                let sx = div_x + 1.0 + 9.0;

                if cfg.show_cpu && cfg.show_ram {
                    self.draw_compact_row_stat(brush, sx, top_y, row_h, "CPU", s.cpu_pct, p)?;
                    self.draw_compact_row_stat(brush, sx, bot_y, row_h, "RAM", s.ram_pct, p)?;
                } else if cfg.show_cpu {
                    self.draw_compact_row_stat(brush, sx, (log_h - row_h) * 0.5, row_h, "CPU", s.cpu_pct, p)?;
                } else {
                    self.draw_compact_row_stat(brush, sx, (log_h - row_h) * 0.5, row_h, "RAM", s.ram_pct, p)?;
                }
            }
        }
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Skin 4: Vertical Card (stacked meter panel with session totals)
    // -------------------------------------------------------------------------
    unsafe fn render_vertical_card(
        &self,
        brush: &ID2D1SolidColorBrush,
        log_w: f32,
        log_h: f32,
        cfg: &Config,
        s: &Snapshot,
        p: &Palette,
    ) -> Result<()> {
        let pad = 11.0;
        let inner_w = log_w - pad * 2.0;

        unsafe {
            // Header row
            self.draw_tabular_text(
                &truncate_chars(&s.active_adapter, 18),
                &self.fmt_micro,
                rect(pad, 2.0, log_w - 28.0, 22.0),
                brush,
                p.text_muted,
            )?;
            // Subtle status dot (emerald when connected, muted otherwise)
            let dot_color = if s.active_adapter == "No Connection" || s.active_adapter == "Disconnected" {
                p.text_muted
            } else {
                p.up_accent
            };
            brush.SetColor(&dot_color);
            self.dc_target.FillEllipse(
                &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                    point: D2D_POINT_2F {
                        x: log_w - pad - 3.0,
                        y: 12.0,
                    },
                    radiusX: 2.5,
                    radiusY: 2.5,
                },
                brush,
            );
            self.draw_h_divider(brush, 1.0, log_w - 1.0, 23.0, p.divider);

            let mut y = 27.0;
            // Download row
            self.draw_arrow(brush, pad + 4.0, y + 8.5, true, p.down_accent);
            self.draw_tabular_text(
                "Download",
                &self.fmt_label,
                rect(pad + 13.0, y, pad + 72.0, y + 17.0),
                brush,
                p.text_muted,
            )?;
            self.draw_tabular_text(
                &format_speed_cfg(s.down_bps, cfg),
                &self.fmt_val_right,
                rect(pad + 70.0, y, log_w - pad, y + 17.0),
                brush,
                p.text_primary,
            )?;
            y += 18.0;

            // Upload row
            self.draw_arrow(brush, pad + 4.0, y + 8.5, false, p.up_accent);
            self.draw_tabular_text(
                "Upload",
                &self.fmt_label,
                rect(pad + 13.0, y, pad + 72.0, y + 17.0),
                brush,
                p.text_muted,
            )?;
            self.draw_tabular_text(
                &format_speed_cfg(s.up_bps, cfg),
                &self.fmt_val_right,
                rect(pad + 70.0, y, log_w - pad, y + 17.0),
                brush,
                p.text_primary,
            )?;
            y += 20.0;

            if cfg.show_cpu || cfg.show_ram {
                self.draw_h_divider(brush, pad, log_w - pad, y, p.divider);
                y += 6.0;
            }

            if cfg.show_cpu {
                self.draw_meter_row(brush, pad, y, inner_w, "CPU", s.cpu_pct, p)?;
                y += 22.0;
            }
            if cfg.show_ram {
                self.draw_meter_row(brush, pad, y, inner_w, "RAM", s.ram_pct, p)?;
            }

            // Footer: session totals
            let foot_y = log_h - 21.0;
            self.draw_h_divider(brush, 1.0, log_w - 1.0, foot_y, p.divider);
            let sess = format!(
                "↓ {}   ↑ {}",
                format_bytes(s.session_rx),
                format_bytes(s.session_tx)
            );
            self.draw_tabular_text(
                "Session",
                &self.fmt_micro,
                rect(pad, foot_y + 1.0, pad + 42.0, log_h - 1.0),
                brush,
                p.text_muted,
            )?;
            self.draw_tabular_text(
                &sess,
                &self.fmt_micro_right,
                rect(pad + 42.0, foot_y + 1.0, log_w - pad, log_h - 1.0),
                brush,
                p.text_muted,
            )?;
        }
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Skin 5: Telemetry Graph (live dual-series Direct2D sparkline)
    // -------------------------------------------------------------------------
    unsafe fn render_telemetry_graph(
        &self,
        brush: &ID2D1SolidColorBrush,
        log_w: f32,
        log_h: f32,
        cfg: &Config,
        s: &Snapshot,
        p: &Palette,
    ) -> Result<()> {
        let pad = 10.0;
        let peak = s.peak_bps();

        unsafe {
            // Top speed readout row (peak label tucked cleanly inside graph top-right)
            if cfg.use_text_labels {
                self.draw_tabular_text("DN", &self.fmt_micro, rect(pad, 3.0, pad + 22.0, 22.0), brush, p.down_accent)?;
                self.draw_tabular_text(&format_speed_cfg(s.down_bps, cfg), &self.fmt_val_left, rect(pad + 20.0, 3.0, log_w * 0.5, 22.0), brush, p.text_primary)?;
                self.draw_tabular_text("UP", &self.fmt_micro, rect(log_w * 0.5 + 2.0, 3.0, log_w * 0.5 + 24.0, 22.0), brush, p.up_accent)?;
                self.draw_tabular_text(&format_speed_cfg(s.up_bps, cfg), &self.fmt_val_left, rect(log_w * 0.5 + 22.0, 3.0, log_w - pad, 22.0), brush, p.text_primary)?;
            } else {
                self.draw_arrow(brush, pad + 4.0, 12.5, true, p.down_accent);
                self.draw_tabular_text(&format_speed_cfg(s.down_bps, cfg), &self.fmt_val_left, rect(pad + 12.0, 3.0, log_w * 0.5, 22.0), brush, p.text_primary)?;
                self.draw_arrow(brush, log_w * 0.5 + 6.0, 12.5, false, p.up_accent);
                self.draw_tabular_text(&format_speed_cfg(s.up_bps, cfg), &self.fmt_val_left, rect(log_w * 0.5 + 14.0, 3.0, log_w - pad, 22.0), brush, p.text_primary)?;
            }

            // Graph area
            let g_left = pad;
            let g_right = log_w - pad;
            let g_top = 26.0;
            let has_footer = cfg.show_cpu || cfg.show_ram;
            let g_bot = if has_footer { log_h - 24.0 } else { log_h - 8.0 };

            // Subtle chart horizontal reference lines
            self.draw_h_divider(brush, g_left, g_right, g_top, p.grid_line);
            self.draw_h_divider(brush, g_left, g_right, (g_top + g_bot) * 0.5, p.grid_line);
            self.draw_h_divider(brush, g_left, g_right, g_bot, p.divider);

            self.draw_sparkline(brush, s, peak, g_left, g_top + 1.0, g_right, g_bot, true, p)?;
            self.draw_sparkline(brush, s, peak, g_left, g_top + 1.0, g_right, g_bot, false, p)?;
            self.draw_tabular_text(
                &format_speed_cfg(peak, cfg),
                &self.fmt_micro_right,
                rect(g_right - 72.0, g_top + 1.0, g_right - 2.0, g_top + 13.0),
                brush,
                p.text_muted,
            )?;

            // Bottom stats strip
            if has_footer {
                let foot_top = log_h - 20.0;
                let mut text = String::new();
                if cfg.show_cpu {
                    text.push_str(&format!("CPU {:.0}%", s.cpu_pct));
                }
                if cfg.show_cpu && cfg.show_ram {
                    text.push_str("  ·  ");
                }
                if cfg.show_ram {
                    text.push_str(&format!(
                        "RAM {:.0}% ({:.1}/{:.0} GB)",
                        s.ram_pct, s.ram_used_gb, s.ram_total_gb
                    ));
                }
                self.draw_tabular_text(
                    &text,
                    &self.fmt_micro,
                    rect(pad, foot_top, log_w - pad, log_h - 1.0),
                    brush,
                    p.text_muted,
                )?;
            }
        }
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Skin 6: Classic Grid (2x2 bordered table panel with header strip)
    // -------------------------------------------------------------------------
    unsafe fn render_classic_grid(
        &self,
        brush: &ID2D1SolidColorBrush,
        log_w: f32,
        log_h: f32,
        cfg: &Config,
        s: &Snapshot,
        p: &Palette,
    ) -> Result<()> {
        let header_h = 20.0;
        let mid_x = (log_w * 0.5).floor();
        let net_top = header_h;
        let cell_h = 30.0;

        unsafe {
            // Subtle header strip fill (clipped inside outer border radius)
            let hdr_rect = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: 0.5,
                    top: 0.5,
                    right: log_w - 0.5,
                    bottom: header_h,
                },
                radiusX: RADIUS_DIP,
                radiusY: RADIUS_DIP,
            };
            brush.SetColor(&p.surface_alt);
            self.dc_target.FillRoundedRectangle(&hdr_rect, brush);
            self.dc_target.FillRectangle(
                &rect(0.5, header_h - RADIUS_DIP, log_w - 0.5, header_h),
                brush,
            );

            self.draw_tabular_text(
                &truncate_chars(&s.active_adapter, 22),
                &self.fmt_micro,
                rect(9.0, 0.0, log_w - 44.0, header_h),
                brush,
                p.text_muted,
            )?;
            let sess_label = format_bytes(s.session_rx.saturating_add(s.session_tx));
            self.draw_tabular_text(
                &sess_label,
                &self.fmt_micro_right,
                rect(log_w - 58.0, 0.0, log_w - 9.0, header_h),
                brush,
                p.text_muted,
            )?;

            self.draw_h_divider(brush, 1.0, log_w - 1.0, header_h, p.divider);
            self.draw_v_divider(brush, mid_x, header_h, log_h - 1.0, p.divider);

            // Row 1: DOWN | UP
            self.draw_grid_cell_net(
                brush,
                9.0,
                net_top + 2.0,
                mid_x - 8.0,
                "DOWN",
                &format_speed_cfg(s.down_bps, cfg),
                p.down_accent,
                true,
                p,
            )?;
            self.draw_grid_cell_net(
                brush,
                mid_x + 9.0,
                net_top + 2.0,
                log_w - 9.0,
                "UP",
                &format_speed_cfg(s.up_bps, cfg),
                p.up_accent,
                false,
                p,
            )?;

            // Row 2: CPU | RAM
            if cfg.show_cpu || cfg.show_ram {
                let row2_top = net_top + cell_h;
                self.draw_h_divider(brush, 1.0, log_w - 1.0, row2_top, p.divider);

                if cfg.show_cpu {
                    let cx1 = if cfg.show_ram { mid_x - 9.0 } else { log_w - 9.0 };
                    self.draw_grid_cell_stat(
                        brush,
                        9.0,
                        row2_top + 2.0,
                        cx1,
                        "CPU",
                        s.cpu_pct,
                        p,
                    )?;
                }
                if cfg.show_ram {
                    let rx0 = if cfg.show_cpu { mid_x + 9.0 } else { 9.0 };
                    let rx1 = log_w - 9.0;
                    self.draw_grid_cell_stat(brush, rx0, row2_top + 2.0, rx1, "RAM", s.ram_pct, p)?;
                }
            }
        }
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Skin 7: Metro Blocks (inspired by TrafficMonitor skin 11 color blocks)
    // -------------------------------------------------------------------------
    unsafe fn render_metro_tiles(
        &self,
        brush: &ID2D1SolidColorBrush,
        log_w: f32,
        log_h: f32,
        cfg: &Config,
        s: &Snapshot,
        p: &Palette,
    ) -> Result<()> {
        let white = rgba(0xF8FAFC, 1.0);
        let white_muted = rgba(0xCBD5E1, 0.85);
        let net_w = 132.0;

        unsafe {
            let ind_w = dir_width(cfg);
            // Left slate network block: Download & Upload stacked with bold white numerals
            let rx0 = 12.0;
            self.draw_dir_mark(brush, rx0, 7.0, 31.0, false, rgba(0x34D399, 1.0), cfg, &self.fmt_micro)?;
            self.draw_tabular_text(
                &format_speed_cfg(s.up_bps, cfg),
                &self.fmt_val_right,
                rect(rx0 + ind_w, 7.0, net_w - 10.0, 31.0),
                brush,
                white,
            )?;

            self.draw_dir_mark(brush, rx0, 29.0, 53.0, true, rgba(0x60A5FA, 1.0), cfg, &self.fmt_micro)?;
            self.draw_tabular_text(
                &format_speed_cfg(s.down_bps, cfg),
                &self.fmt_val_right,
                rect(rx0 + ind_w, 29.0, net_w - 10.0, 53.0),
                brush,
                white,
            )?;

            let mut tx = net_w;
            // Middle solid color block: CPU
            if cfg.show_cpu {
                let tw = 78.0;
                let is_last = !cfg.show_ram;
                let tile_color = if s.cpu_pct >= 90.0 {
                    rgba(0xE11D48, p.surface.a.max(0.92))
                } else if s.cpu_pct >= 75.0 {
                    rgba(0xD97706, p.surface.a.max(0.92))
                } else {
                    rgba(0x2563EB, p.surface.a.max(0.92))
                };
                brush.SetColor(&tile_color);
                if is_last {
                    self.fill_right_rounded_block(brush, tx, 0.5, log_w - 0.5, log_h - 0.5);
                } else {
                    self.dc_target.FillRectangle(&rect(tx, 0.5, tx + tw, log_h - 0.5), brush);
                }
                self.draw_tabular_text(
                    "CPU",
                    &self.fmt_micro_center,
                    rect(tx, 9.0, tx + tw, 24.0),
                    brush,
                    white_muted,
                )?;
                self.draw_tabular_text(
                    &format!("{:.0}%", s.cpu_pct),
                    &self.fmt_val_xl_center,
                    rect(tx, 21.0, tx + tw, 50.0),
                    brush,
                    white,
                )?;
                tx += tw;
            }

            // Right solid color block: RAM
            if cfg.show_ram {
                let tw = 78.0;
                let tile_color = if s.ram_pct >= 90.0 {
                    rgba(0xE11D48, p.surface.a.max(0.92))
                } else if s.ram_pct >= 75.0 {
                    rgba(0xD97706, p.surface.a.max(0.92))
                } else {
                    rgba(0x16A34A, p.surface.a.max(0.92))
                };
                brush.SetColor(&tile_color);
                self.fill_right_rounded_block(brush, tx, 0.5, log_w - 0.5, log_h - 0.5);
                self.draw_tabular_text(
                    "RAM",
                    &self.fmt_micro_center,
                    rect(tx, 9.0, tx + tw, 24.0),
                    brush,
                    white_muted,
                )?;
                self.draw_tabular_text(
                    &format!("{:.0}%", s.ram_pct),
                    &self.fmt_val_xl_center,
                    rect(tx, 21.0, tx + tw, 50.0),
                    brush,
                    white,
                )?;
            }
        }
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Skin 8: Blueprint HUD (inspired by TrafficMonitor skin 12 dark tech card)
    // -------------------------------------------------------------------------
    unsafe fn render_blueprint_hud(
        &self,
        brush: &ID2D1SolidColorBrush,
        log_w: f32,
        log_h: f32,
        cfg: &Config,
        s: &Snapshot,
        _p: &Palette,
    ) -> Result<()> {
        let cyan = rgba(0x22D3EE, 0.85);
        let cyan_line = rgba(0x22D3EE, 0.28);
        let white = rgba(0xF1F5F9, 1.0);
        let muted = rgba(0x94A3B8, 0.90);
        let mid_x = log_w * 0.5;

        unsafe {
            // Subtle L-corner HUD ticks
            brush.SetColor(&cyan);
            let t = 6.0;
            let o = 3.5;
            for (cx, cy, dx, dy) in [
                (o, o, 1.0_f32, 1.0_f32),
                (log_w - o, o, -1.0, 1.0),
                (o, log_h - o, 1.0, -1.0),
                (log_w - o, log_h - o, -1.0, -1.0),
            ] {
                self.dc_target.DrawLine(
                    D2D_POINT_2F { x: cx, y: cy },
                    D2D_POINT_2F { x: cx + dx * t, y: cy },
                    brush,
                    1.1,
                    None,
                );
                self.dc_target.DrawLine(
                    D2D_POINT_2F { x: cx, y: cy },
                    D2D_POINT_2F { x: cx, y: cy + dy * t },
                    brush,
                    1.1,
                    None,
                );
            }

            // Header adapter micro-line
            self.draw_tabular_text(
                &truncate_chars(&s.active_adapter, 22),
                &self.fmt_micro,
                rect(11.0, 4.0, log_w - 64.0, 19.0),
                brush,
                muted,
            )?;
            self.draw_tabular_text(
                &format_bytes(s.session_rx.saturating_add(s.session_tx)),
                &self.fmt_micro_right,
                rect(log_w - 64.0, 4.0, log_w - 11.0, 19.0),
                brush,
                cyan,
            )?;
            self.draw_h_divider(brush, 10.0, log_w - 10.0, 20.0, cyan_line);

            // Top split: Download | Upload
            let ind_w = dir_width(cfg);
            self.draw_dir_mark(brush, 11.0, 23.0, 46.0, true, rgba(0x38BDF8, 1.0), cfg, &self.fmt_micro)?;
            self.draw_tabular_text(
                &format_speed_cfg(s.down_bps, cfg),
                &self.fmt_val_left,
                rect(12.0 + ind_w, 23.0, mid_x - 6.0, 46.0),
                brush,
                white,
            )?;
            self.draw_v_divider(brush, mid_x, 26.0, 43.0, cyan_line);
            self.draw_dir_mark(brush, mid_x + 8.0, 23.0, 46.0, false, rgba(0x34D399, 1.0), cfg, &self.fmt_micro)?;
            self.draw_tabular_text(
                &format_speed_cfg(s.up_bps, cfg),
                &self.fmt_val_left,
                rect(mid_x + 9.0 + ind_w, 23.0, log_w - 10.0, 46.0),
                brush,
                white,
            )?;

            if cfg.show_cpu || cfg.show_ram {
                self.draw_h_divider(brush, 10.0, log_w - 10.0, 48.0, cyan_line);
                let ry = 55.0;
                if cfg.show_cpu {
                    let cx1 = if cfg.show_ram { mid_x - 8.0 } else { log_w - 11.0 };
                    let color = if s.cpu_pct >= 90.0 {
                        rgba(0xF43F5E, 1.0)
                    } else if s.cpu_pct >= 75.0 {
                        rgba(0xF59E0B, 1.0)
                    } else {
                        cyan
                    };
                    self.draw_cpu_icon(brush, 11.0, ry + 2.0, 14.0, color);
                    self.draw_tabular_text(
                        "CPU",
                        &self.fmt_micro,
                        rect(30.0, ry - 1.0, 62.0, ry + 11.0),
                        brush,
                        muted,
                    )?;
                    self.draw_tabular_text(
                        &format!("{:.0}%", s.cpu_pct),
                        &self.fmt_val_right,
                        rect(60.0, ry - 1.0, cx1, ry + 13.0),
                        brush,
                        white,
                    )?;
                    self.draw_segmented_bar(brush, 30.0, ry + 16.0, cx1 - 30.0, 4.0, s.cpu_pct, color);
                }

                if cfg.show_ram {
                    let rx0 = if cfg.show_cpu { mid_x + 9.0 } else { 11.0 };
                    let rx1 = log_w - 11.0;
                    let color = if s.ram_pct >= 90.0 {
                        rgba(0xF43F5E, 1.0)
                    } else if s.ram_pct >= 75.0 {
                        rgba(0xF59E0B, 1.0)
                    } else {
                        rgba(0x34D399, 0.90)
                    };
                    self.draw_ram_icon(brush, rx0, ry + 2.0, 14.0, color);
                    self.draw_tabular_text(
                        "RAM",
                        &self.fmt_micro,
                        rect(rx0 + 19.0, ry - 1.0, rx0 + 51.0, ry + 11.0),
                        brush,
                        muted,
                    )?;
                    self.draw_tabular_text(
                        &format!("{:.0}%", s.ram_pct),
                        &self.fmt_val_right,
                        rect(rx0 + 48.0, ry - 1.0, rx1, ry + 13.0),
                        brush,
                        white,
                    )?;
                    self.draw_segmented_bar(brush, rx0 + 19.0, ry + 16.0, (rx1 - rx0) - 19.0, 4.0, s.ram_pct, color);
                }
            }
        }
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Skin 9: Fluent Blue (inspired by TrafficMonitor skin 04 Windows banner)
    // -------------------------------------------------------------------------
    unsafe fn render_fluent_blue(
        &self,
        brush: &ID2D1SolidColorBrush,
        log_w: f32,
        log_h: f32,
        cfg: &Config,
        s: &Snapshot,
        _p: &Palette,
    ) -> Result<()> {
        let white = rgba(0xFFFFFF, 0.97);
        let white_dim = rgba(0xBFDBFE, 0.85);
        unsafe {
            // Crisp translucent angled geometric light planes clipped cleanly inside card bounds.
            let clip_geo = self.d2d_factory.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT {
                rect: rect(0.5, 0.5, log_w - 0.5, log_h - 0.5),
                radiusX: RADIUS_DIP,
                radiusY: RADIUS_DIP,
            })?;
            let layer = self.dc_target.CreateLayer(None)?;
            let mut params = windows::Win32::Graphics::Direct2D::D2D1_LAYER_PARAMETERS {
                contentBounds: rect(0.0, 0.0, log_w, log_h),
                geometricMask: core::mem::ManuallyDrop::new(Some(clip_geo.into())),
                maskAntialiasMode: windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: windows_numerics::Matrix3x2::identity(),
                opacity: 1.0,
                opacityBrush: core::mem::ManuallyDrop::new(None),
                layerOptions: windows::Win32::Graphics::Direct2D::D2D1_LAYER_OPTIONS_NONE,
            };
            self.dc_target.PushLayer(&params, &layer);

            let poly = self.d2d_factory.CreatePathGeometry()?;
            let sink = poly.Open()?;
            sink.BeginFigure(D2D_POINT_2F { x: log_w * 0.62, y: log_h }, D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(D2D_POINT_2F { x: log_w * 0.79, y: 0.0 });
            sink.AddLine(D2D_POINT_2F { x: log_w, y: 0.0 });
            sink.AddLine(D2D_POINT_2F { x: log_w, y: log_h });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            brush.SetColor(&rgba(0x38BDF8, 0.14));
            self.dc_target.FillGeometry(&poly, brush, None);

            let poly2 = self.d2d_factory.CreatePathGeometry()?;
            let sink2 = poly2.Open()?;
            sink2.BeginFigure(D2D_POINT_2F { x: log_w * 0.76, y: log_h }, D2D1_FIGURE_BEGIN_FILLED);
            sink2.AddLine(D2D_POINT_2F { x: log_w * 0.91, y: 0.0 });
            sink2.AddLine(D2D_POINT_2F { x: log_w, y: 0.0 });
            sink2.AddLine(D2D_POINT_2F { x: log_w, y: log_h });
            sink2.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink2.Close()?;
            brush.SetColor(&rgba(0xBAE6FD, 0.12));
            self.dc_target.FillGeometry(&poly2, brush, None);

            self.dc_target.PopLayer();
            core::mem::ManuallyDrop::drop(&mut params.geometricMask);

            // Left stacked network speeds
            let lx = 12.0;
            let ind_w = dir_width(cfg);
            self.draw_dir_mark(brush, lx, 6.0, 29.0, false, rgba(0x6EE7B7, 1.0), cfg, &self.fmt_micro)?;
            self.draw_tabular_text(
                &format_speed_cfg(s.up_bps, cfg),
                &self.fmt_val_right,
                rect(lx + ind_w, 6.0, lx + 92.0, 29.0),
                brush,
                white,
            )?;
            self.draw_dir_mark(brush, lx, 25.0, 48.0, true, rgba(0x93C5FD, 1.0), cfg, &self.fmt_micro)?;
            self.draw_tabular_text(
                &format_speed_cfg(s.down_bps, cfg),
                &self.fmt_val_right,
                rect(lx + ind_w, 25.0, lx + 92.0, 48.0),
                brush,
                white,
            )?;

            if cfg.show_cpu || cfg.show_ram {
                let div_x = 148.0;
                self.draw_v_divider(brush, div_x, 9.0, log_h - 9.0, rgba(0xFFFFFF, 0.20));
                let sx = div_x + 12.0;
                if cfg.show_cpu && cfg.show_ram {
                    self.draw_cpu_icon(brush, sx, 11.5, 11.5, white_dim);
                    self.draw_tabular_text("CPU", &self.fmt_micro, rect(sx + 16.0, 7.0, sx + 48.0, 27.0), brush, white_dim)?;
                    self.draw_tabular_text(
                        &format!("{:.0}%", s.cpu_pct),
                        &self.fmt_val_right,
                        rect(sx + 48.0, 6.0, log_w - 12.0, 28.0),
                        brush,
                        if s.cpu_pct >= 90.0 { rgba(0xFDA4AF, 1.0) } else if s.cpu_pct >= 75.0 { rgba(0xFCD34D, 1.0) } else { white },
                    )?;

                    self.draw_ram_icon(brush, sx, 31.0, 11.5, white_dim);
                    self.draw_tabular_text("RAM", &self.fmt_micro, rect(sx + 16.0, 26.0, sx + 48.0, 46.0), brush, white_dim)?;
                    self.draw_tabular_text(
                        &format!("{:.0}%", s.ram_pct),
                        &self.fmt_val_right,
                        rect(sx + 48.0, 25.0, log_w - 12.0, 47.0),
                        brush,
                        if s.ram_pct >= 90.0 { rgba(0xFDA4AF, 1.0) } else if s.ram_pct >= 75.0 { rgba(0xFCD34D, 1.0) } else { white },
                    )?;
                } else if cfg.show_cpu {
                    self.draw_cpu_icon(brush, sx, 21.0, 12.0, white_dim);
                    self.draw_tabular_text("CPU", &self.fmt_label, rect(sx + 18.0, 12.0, sx + 54.0, 42.0), brush, white_dim)?;
                    self.draw_tabular_text(&format!("{:.0}%", s.cpu_pct), &self.fmt_val_right, rect(sx + 48.0, 12.0, log_w - 12.0, 42.0), brush, white)?;
                } else {
                    self.draw_ram_icon(brush, sx, 21.0, 12.0, white_dim);
                    self.draw_tabular_text("RAM", &self.fmt_label, rect(sx + 18.0, 12.0, sx + 54.0, 42.0), brush, white_dim)?;
                    self.draw_tabular_text(&format!("{:.0}%", s.ram_pct), &self.fmt_val_right, rect(sx + 48.0, 12.0, log_w - 12.0, 42.0), brush, white)?;
                }
            }
        }
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Skin 10: Radial Ring Gauges (modern arc dashboard card)
    // -------------------------------------------------------------------------
    unsafe fn render_radial_gauges(
        &self,
        brush: &ID2D1SolidColorBrush,
        _log_w: f32,
        log_h: f32,
        cfg: &Config,
        s: &Snapshot,
        p: &Palette,
    ) -> Result<()> {
        let mut gx = 12.0;
        let cy = log_h * 0.5 - 3.0;
        unsafe {
            if cfg.show_cpu {
                self.draw_radial_gauge(brush, gx + 25.0, cy, 22.0, s.cpu_pct, "CPU", p.down_accent, p)?;
                gx += 62.0;
            }
            if cfg.show_ram {
                self.draw_radial_gauge(brush, gx + 25.0, cy, 22.0, s.ram_pct, "RAM", p.up_accent, p)?;
                gx += 62.0;
            }
            if cfg.show_cpu || cfg.show_ram {
                self.draw_v_divider(brush, gx - 5.0, 12.0, log_h - 12.0, p.divider);
            }

            let nx = gx + 3.0;
            let ind_w = dir_width(cfg);
            self.draw_dir_mark(brush, nx, 9.0, 33.0, true, p.down_accent, cfg, &self.fmt_micro)?;
            self.draw_tabular_text(
                &format_speed_cfg(s.down_bps, cfg),
                &self.fmt_val_left,
                rect(nx + ind_w, 9.0, nx + 98.0, 33.0),
                brush,
                p.text_primary,
            )?;

            self.draw_dir_mark(brush, nx, 29.0, 53.0, false, p.up_accent, cfg, &self.fmt_micro)?;
            self.draw_tabular_text(
                &format_speed_cfg(s.up_bps, cfg),
                &self.fmt_val_left,
                rect(nx + ind_w, 29.0, nx + 98.0, 53.0),
                brush,
                p.text_primary,
            )?;

            self.draw_tabular_text(
                &format!("Σ {}", format_bytes(s.session_rx.saturating_add(s.session_tx))),
                &self.fmt_micro,
                rect(nx, 54.0, nx + 98.0, 72.0),
                brush,
                p.text_muted,
            )?;
        }
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Skin 11: Neumorphic Card (sculpted dual-bevel soft-UI with arrow medallions)
    // -------------------------------------------------------------------------
    unsafe fn render_neumorph_card(
        &self,
        brush: &ID2D1SolidColorBrush,
        log_w: f32,
        log_h: f32,
        cfg: &Config,
        s: &Snapshot,
        p: &Palette,
    ) -> Result<()> {
        let base_p = if p.is_dark {
            Palette::neu_dark(p.surface.a.max(0.95))
        } else {
            Palette::neu_light(p.surface.a.max(0.95))
        };
        let ((s1, d1, c1), (s2, d2, c2)) = net_pair(s, cfg, &base_p);
        let mid = log_w * 0.5;
        unsafe {
            let has_stats = cfg.show_cpu || cfg.show_ram;
            let row_cy = if has_stats { 20.5 } else { log_h * 0.5 };
            // Two sculpted circular extruded medallions for Down & Up arrows
            for (cx, is_down, col, txt, tx0, tx1) in [
                (23.0_f32, d1, c1, &s1, 38.0_f32, mid - 6.0),
                (mid + 16.0, d2, c2, &s2, mid + 31.0, log_w - 11.0),
            ] {
                let cy = row_cy;
                brush.SetColor(&with_alpha(base_p.neu_hi, 0.80));
                self.dc_target.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx - 1.2, y: cy - 1.2 }, radiusX: 10.5, radiusY: 10.5 }, brush);
                brush.SetColor(&with_alpha(base_p.neu_lo, 0.72));
                self.dc_target.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx + 1.5, y: cy + 1.5 }, radiusX: 10.5, radiusY: 10.5 }, brush);
                brush.SetColor(&base_p.surface);
                self.dc_target.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: 10.5, radiusY: 10.5 }, brush);
                self.draw_arrow(brush, cx, cy, is_down, col);
                self.draw_tabular_text(txt, &self.fmt_val_left, rect(tx0, cy - 12.5, tx1, cy + 12.5), brush, base_p.text_primary)?;
            }

            // Deep recessed inset meter troughs for CPU & RAM
            if cfg.show_cpu || cfg.show_ram {
                let wy = 39.0;
                let wh = 20.0;
                if cfg.show_cpu {
                    let ww = if cfg.show_ram { mid - 16.0 } else { log_w - 22.0 };
                    self.draw_neu_inset(brush, 11.0, wy, ww, wh, 10.0, &base_p);
                    self.draw_tabular_text("CPU", &self.fmt_micro, rect(20.0, wy, 48.0, wy + wh), brush, base_p.text_muted)?;
                    self.draw_tabular_text(&format!("{:.0}%", s.cpu_pct), &self.fmt_micro_right, rect(11.0 + ww - 36.0, wy, 11.0 + ww - 9.0, wy + wh), brush, base_p.metric_color(s.cpu_pct))?;
                    self.draw_meter_bar(brush, 46.0, wy + 8.0, (ww - 72.0).max(12.0), 4.0, s.cpu_pct, &base_p);
                }
                if cfg.show_ram {
                    let wx = if cfg.show_cpu { mid + 5.0 } else { 11.0 };
                    let ww = if cfg.show_cpu { mid - 16.0 } else { log_w - 22.0 };
                    self.draw_neu_inset(brush, wx, wy, ww, wh, 10.0, &base_p);
                    self.draw_tabular_text("RAM", &self.fmt_micro, rect(wx + 9.0, wy, wx + 37.0, wy + wh), brush, base_p.text_muted)?;
                    self.draw_tabular_text(&format!("{:.0}%", s.ram_pct), &self.fmt_micro_right, rect(wx + ww - 36.0, wy, wx + ww - 9.0, wy + wh), brush, base_p.metric_color(s.ram_pct))?;
                    self.draw_meter_bar(brush, wx + 35.0, wy + 8.0, (ww - 72.0).max(12.0), 4.0, s.ram_pct, &base_p);
                }
            }
            let _ = log_h;
        }
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Skin 12: Claymorphic Card (puffy 3D soft clay pillow + cushion pills)
    // -------------------------------------------------------------------------
    unsafe fn render_clay_card(
        &self,
        brush: &ID2D1SolidColorBrush,
        log_w: f32,
        log_h: f32,
        cfg: &Config,
        s: &Snapshot,
        p: &Palette,
    ) -> Result<()> {
        let is_dark = p.is_dark;
        let (c_top, c_bot, rim_hi, rim_lo, ink, muted, pill_bg_cpu, pill_bg_ram) = if is_dark {
            (
                rgba(0x28384A, p.surface.a.max(0.95)),
                rgba(0x1B2634, p.surface.a.max(0.95)),
                rgba(0x5B7B9D, 0.42),
                rgba(0x0B1118, 0.68),
                rgba(0xF1F5F9, 1.0),
                rgba(0x94A3B8, 0.92),
                rgba(0x224368, 0.88),
                rgba(0x18483D, 0.88),
            )
        } else {
            (
                rgba(0xF7FBFF, p.surface.a.max(0.97)),
                rgba(0xDFEBF8, p.surface.a.max(0.97)),
                rgba(0xFFFFFF, 0.96),
                rgba(0x8FAAD0, 0.42),
                rgba(0x142238, 1.0),
                rgba(0x536A89, 0.92),
                rgba(0xD8EAFF, 0.95),
                rgba(0xD2F5E8, 0.95),
            )
        };
        let r = 16.0_f32;
        let ((s1, d1, c1), (s2, d2, c2)) = net_pair(s, cfg, p);
        let mid = log_w * 0.5;
        unsafe {
            // Soft outer clay ground shadow
            brush.SetColor(&with_alpha(rim_lo, if is_dark { 0.50 } else { 0.25 }));
            self.dc_target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(2.0, 3.0, log_w, log_h), radiusX: r, radiusY: r }, brush);

            // Puffy gradient clay pillow body
            let body = D2D1_ROUNDED_RECT { rect: rect(0.5, 0.5, log_w - 1.5, log_h - 2.0), radiusX: r, radiusY: r };
            let g = self.make_linear_gradient(0.0, 0.0, log_w, log_h, c_top, c_bot)?;
            self.dc_target.FillRoundedRectangle(&body, &g);

            // Thick inner specular cushion highlight (top-left) & inner bottom shade (bottom-right)
            brush.SetColor(&rim_hi);
            self.dc_target.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(2.0, 2.0, log_w - 3.0, log_h - 3.5), radiusX: r - 1.5, radiusY: r - 1.5 }, brush, 2.2, None);
            brush.SetColor(&with_alpha(rim_lo, if is_dark { 0.65 } else { 0.30 }));
            self.dc_target.DrawRoundedRectangle(&body, brush, 1.2, None);

            // Plump top-row speed readout
            let has_stats = cfg.show_cpu || cfg.show_ram;
            let row_cy = if has_stats { 21.0 } else { (log_h - 1.5) * 0.5 };
            let ind_w = dir_width(cfg);
            self.draw_dir_mark(brush, 13.0, row_cy - 12.0, row_cy + 12.0, d1, c1, cfg, &self.fmt_micro)?;
            self.draw_tabular_text(&s1, &self.fmt_val_left, rect(14.0 + ind_w, row_cy - 12.0, mid - 2.0, row_cy + 12.0), brush, ink)?;
            self.draw_dir_mark(brush, mid + 6.0, row_cy - 12.0, row_cy + 12.0, d2, c2, cfg, &self.fmt_micro)?;
            self.draw_tabular_text(&s2, &self.fmt_val_left, rect(mid + 7.0 + ind_w, row_cy - 12.0, log_w - 13.0, row_cy + 12.0), brush, ink)?;

            // Puffy 3D cushion pills for CPU & RAM
            if cfg.show_cpu || cfg.show_ram {
                let py = 38.0;
                let ph = 22.0;
                let pr = 11.0;
                let draw_clay_pill = |x: f32, w: f32, lbl: &str, pct: f32, bg: D2D1_COLOR_F| -> Result<()> {
                    let rr = D2D1_ROUNDED_RECT { rect: rect(x, py, x + w, py + ph), radiusX: pr, radiusY: pr };
                    brush.SetColor(&with_alpha(rim_lo, if is_dark { 0.55 } else { 0.24 }));
                    self.dc_target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(x + 1.0, py + 2.0, x + w + 1.0, py + ph + 1.5), radiusX: pr, radiusY: pr }, brush);
                    brush.SetColor(&bg);
                    self.dc_target.FillRoundedRectangle(&rr, brush);
                    brush.SetColor(&with_alpha(rgba(0xFFFFFF, 1.0), if is_dark { 0.16 } else { 0.85 }));
                    self.dc_target.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(x + 1.2, py + 1.2, x + w - 1.2, py + ph - 1.2), radiusX: pr - 1.0, radiusY: pr - 1.0 }, brush, 1.4, None);
                    self.draw_tabular_text(lbl, &self.fmt_micro, rect(x + 11.0, py, x + 40.0, py + ph), brush, muted)?;
                    self.draw_tabular_text(&format!("{pct:.0}%"), &self.fmt_val_right, rect(x + w - 42.0, py, x + w - 10.0, py + ph), brush, if pct >= 90.0 { p.critical } else if pct >= 75.0 { p.warn } else { ink })?;
                    Ok(())
                };
                if cfg.show_cpu {
                    let w = if cfg.show_ram { mid - 16.0 } else { log_w - 24.0 };
                    draw_clay_pill(11.0, w, "CPU", s.cpu_pct, pill_bg_cpu)?;
                }
                if cfg.show_ram {
                    let x = if cfg.show_cpu { mid + 4.0 } else { 11.0 };
                    let w = if cfg.show_cpu { mid - 17.0 } else { log_w - 24.0 };
                    draw_clay_pill(x, w, "RAM", s.ram_pct, pill_bg_ram)?;
                }
            }
        }
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Skin 13: Glassmorphic Card (crystal frosted sheen + double refraction rim)
    // -------------------------------------------------------------------------
    unsafe fn render_glass_card(
        &self,
        brush: &ID2D1SolidColorBrush,
        log_w: f32,
        log_h: f32,
        cfg: &Config,
        s: &Snapshot,
        p: &Palette,
    ) -> Result<()> {
        let is_dark = p.is_dark;
        let (glass_a, glass_b, sheen_hi, rim_outer, rim_inner, ink, muted) = if is_dark {
            (
                rgba(0x162030, 0.72),
                rgba(0x0B121D, 0.62),
                rgba(0xFFFFFF, 0.13),
                rgba(0xFFFFFF, 0.34),
                rgba(0x93C5FD, 0.16),
                rgba(0xF8FAFC, 1.0),
                rgba(0xCBD5E1, 0.80),
            )
        } else {
            (
                rgba(0xFFFFFF, 0.74),
                rgba(0xE8F1FA, 0.56),
                rgba(0xFFFFFF, 0.52),
                rgba(0xFFFFFF, 0.92),
                rgba(0x64748B, 0.22),
                rgba(0x0F172A, 1.0),
                rgba(0x475569, 0.85),
            )
        };
        let r = 12.0_f32;
        let ((s1, d1, c1), (s2, d2, c2)) = net_pair(s, cfg, p);
        let mid = log_w * 0.5;
        unsafe {
            let body = D2D1_ROUNDED_RECT { rect: rect(0.5, 0.5, log_w - 0.5, log_h - 0.5), radiusX: r, radiusY: r };
            let g = self.make_linear_gradient(0.0, 0.0, log_w, log_h, glass_a, glass_b)?;
            self.dc_target.FillRoundedRectangle(&body, &g);

            // Clipped diagonal specular sheen + upper glass lens band
            let clip_geo = self.d2d_factory.CreateRoundedRectangleGeometry(&body)?;
            let layer = self.dc_target.CreateLayer(None)?;
            let mut params = windows::Win32::Graphics::Direct2D::D2D1_LAYER_PARAMETERS {
                contentBounds: rect(0.0, 0.0, log_w, log_h),
                geometricMask: core::mem::ManuallyDrop::new(Some(clip_geo.into())),
                maskAntialiasMode: windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: windows_numerics::Matrix3x2::identity(),
                opacity: 1.0,
                opacityBrush: core::mem::ManuallyDrop::new(None),
                layerOptions: windows::Win32::Graphics::Direct2D::D2D1_LAYER_OPTIONS_NONE,
            };
            self.dc_target.PushLayer(&params, &layer);
            // Soft diagonal sheen beam
            let sheen = self.d2d_factory.CreatePathGeometry()?;
            let sink = sheen.Open()?;
            sink.BeginFigure(D2D_POINT_2F { x: log_w * 0.14, y: 0.0 }, D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(D2D_POINT_2F { x: log_w * 0.42, y: 0.0 });
            sink.AddLine(D2D_POINT_2F { x: log_w * 0.18, y: log_h });
            sink.AddLine(D2D_POINT_2F { x: -12.0, y: log_h });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            brush.SetColor(&sheen_hi);
            self.dc_target.FillGeometry(&sheen, brush, None);
            // Subtle top specular lens bar
            let lens_g = self.make_linear_gradient(0.0, 0.0, 0.0, log_h * 0.42, with_alpha(rgba(0xFFFFFF, 1.0), if is_dark { 0.10 } else { 0.38 }), rgba(0xFFFFFF, 0.0))?;
            self.dc_target.FillRectangle(&rect(0.0, 0.0, log_w, log_h * 0.42), &lens_g);
            self.dc_target.PopLayer();
            core::mem::ManuallyDrop::drop(&mut params.geometricMask);

            // Double-rimmed luminous crystal border
            let border_g = self.make_linear_gradient(0.0, 0.0, log_w, log_h, rim_outer, rim_inner)?;
            self.dc_target.DrawRoundedRectangle(&body, &border_g, 1.25, None);

            // Crisp top readout
            let has_stats = cfg.show_cpu || cfg.show_ram;
            let row_cy = if has_stats { 20.0 } else { log_h * 0.5 };
            let ind_w = dir_width(cfg);
            self.draw_dir_mark(brush, 12.0, row_cy - 12.0, row_cy + 12.0, d1, c1, cfg, &self.fmt_micro)?;
            self.draw_tabular_text(&s1, &self.fmt_val_left, rect(13.0 + ind_w, row_cy - 12.0, mid - 4.0, row_cy + 12.0), brush, ink)?;
            self.draw_v_divider(brush, mid, row_cy - 9.0, row_cy + 9.0, with_alpha(rim_outer, 0.25));
            self.draw_dir_mark(brush, mid + 6.0, row_cy - 12.0, row_cy + 12.0, d2, c2, cfg, &self.fmt_micro)?;
            self.draw_tabular_text(&s2, &self.fmt_val_left, rect(mid + 7.0 + ind_w, row_cy - 12.0, log_w - 11.0, row_cy + 12.0), brush, ink)?;

            // Frosted sub-pills for CPU & RAM
            if cfg.show_cpu || cfg.show_ram {
                let py = 37.0;
                let ph = 20.0;
                let draw_sub = |x: f32, w: f32, lbl: &str, pct: f32| -> Result<()> {
                    let sr = D2D1_ROUNDED_RECT { rect: rect(x, py, x + w, py + ph), radiusX: 6.0, radiusY: 6.0 };
                    brush.SetColor(&if is_dark { rgba(0xFFFFFF, 0.07) } else { rgba(0xFFFFFF, 0.45) });
                    self.dc_target.FillRoundedRectangle(&sr, brush);
                    brush.SetColor(&if is_dark { rgba(0xFFFFFF, 0.14) } else { rgba(0xFFFFFF, 0.72) });
                    self.dc_target.DrawRoundedRectangle(&sr, brush, 0.8, None);
                    self.draw_tabular_text(lbl, &self.fmt_micro, rect(x + 8.0, py, x + 36.0, py + ph - 2.0), brush, muted)?;
                    self.draw_tabular_text(&format!("{pct:.0}%"), &self.fmt_micro_right, rect(x + w - 34.0, py, x + w - 7.0, py + ph - 2.0), brush, if pct >= 90.0 { p.critical } else if pct >= 75.0 { p.warn } else { ink })?;
                    self.draw_meter_bar(brush, x + 8.0, py + ph - 3.5, w - 16.0, 2.0, pct, p);
                    Ok(())
                };
                if cfg.show_cpu {
                    let w = if cfg.show_ram { mid - 15.0 } else { log_w - 22.0 };
                    draw_sub(11.0, w, "CPU", s.cpu_pct)?;
                }
                if cfg.show_ram {
                    let x = if cfg.show_cpu { mid + 4.0 } else { 11.0 };
                    let w = if cfg.show_cpu { mid - 15.0 } else { log_w - 22.0 };
                    draw_sub(x, w, "RAM", s.ram_pct)?;
                }
            }
        }
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Skin 12-15: Lightweight Themed Banners (TrafficMonitor Image-2 inspired)
    // -------------------------------------------------------------------------
    unsafe fn render_themed_banner(
        &self,
        brush: &ID2D1SolidColorBrush,
        log_w: f32,
        log_h: f32,
        cfg: &Config,
        s: &Snapshot,
        theme: BannerTheme,
    ) -> Result<()> {
        let (ink, muted, _accent, inner_rim) = match theme {
            BannerTheme::SoftMint => (rgba(0x14532D, 1.0), rgba(0x15803D, 0.78), rgba(0x22C55E, 0.85), rgba(0x86EFAC, 0.55)),
            BannerTheme::BlossomRose => (rgba(0x831843, 1.0), rgba(0xBE185D, 0.75), rgba(0xEC4899, 0.82), rgba(0xF9A8D4, 0.55)),
            BannerTheme::WarmSand => (rgba(0x5C3A21, 1.0), rgba(0x9A6B4C, 0.85), rgba(0xC2410C, 0.75), rgba(0xE6CCB2, 0.45)),
            BannerTheme::Starlight => (rgba(0xF1F5F9, 1.0), rgba(0xCBD5E1, 0.80), rgba(0xFDE047, 0.92), rgba(0x94A3B8, 0.18)),
        };

        unsafe {
            // Soft inner border glow for Soft Mint / Blossom Rose
            if matches!(theme, BannerTheme::SoftMint | BannerTheme::BlossomRose) {
                brush.SetColor(&inner_rim);
                self.dc_target.DrawRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: rect(2.2, 2.2, log_w - 2.2, log_h - 2.2),
                        radiusX: RADIUS_DIP - 1.0,
                        radiusY: RADIUS_DIP - 1.0,
                    },
                    brush,
                    2.0,
                    None,
                );
            }

            // Lightweight clipped procedural illustration on the right side
            let clip_geo = self.d2d_factory.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT {
                rect: rect(1.0, 1.0, log_w - 1.0, log_h - 1.0),
                radiusX: RADIUS_DIP,
                radiusY: RADIUS_DIP,
            })?;
            let layer = self.dc_target.CreateLayer(None)?;
            let mut params = windows::Win32::Graphics::Direct2D::D2D1_LAYER_PARAMETERS {
                contentBounds: rect(0.0, 0.0, log_w, log_h),
                geometricMask: core::mem::ManuallyDrop::new(Some(clip_geo.into())),
                maskAntialiasMode: windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: windows_numerics::Matrix3x2::identity(),
                opacity: 1.0,
                opacityBrush: core::mem::ManuallyDrop::new(None),
                layerOptions: windows::Win32::Graphics::Direct2D::D2D1_LAYER_OPTIONS_NONE,
            };
            self.dc_target.PushLayer(&params, &layer);
            let has_stats = cfg.show_cpu || cfg.show_ram;
            let ay = if has_stats { 1.0 } else { log_h / 54.0 };
            match theme {
                BannerTheme::SoftMint => {
                    // Botanical leaves & soft arc tucked cleanly right
                    brush.SetColor(&rgba(0x4ADE80, 0.25));
                    self.dc_target.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: log_w - 18.0, y: 18.0 * ay }, radiusX: 28.0, radiusY: 22.0 * ay.max(0.72) }, brush);
                    brush.SetColor(&rgba(0x22C55E, 0.42));
                    self.draw_leaf(brush, log_w - 28.0, 32.0 * ay, 18.0 * ay.max(0.75), 8.5 * ay.max(0.75), -0.65);
                    brush.SetColor(&rgba(0x16A34A, 0.35));
                    self.draw_leaf(brush, log_w - 12.0, 22.0 * ay, 15.0 * ay.max(0.75), 7.0 * ay.max(0.75), -1.25);
                    if has_stats {
                        brush.SetColor(&rgba(0x86EFAC, 0.55));
                        self.draw_leaf(brush, log_w - 15.0, 40.0, 14.0, 6.0, -0.2);
                    }
                }
                BannerTheme::BlossomRose => {
                    // Soft pink cherry blossoms on right
                    self.draw_blossom(brush, log_w - 18.0, if has_stats { 18.0 } else { log_h * 0.5 }, if has_stats { 11.0 } else { 8.5 }, rgba(0xF472B6, 0.52), rgba(0xFDF2F8, 0.90));
                    if has_stats {
                        self.draw_blossom(brush, log_w - 34.0, 38.0, 8.0, rgba(0xFB7185, 0.40), rgba(0xFFF1F2, 0.85));
                        self.draw_blossom(brush, log_w - 8.0, 42.0, 6.0, rgba(0xEC4899, 0.38), rgba(0xFDF2F8, 0.85));
                    } else {
                        self.draw_blossom(brush, log_w - 35.0, log_h * 0.62, 5.5, rgba(0xFB7185, 0.40), rgba(0xFFF1F2, 0.85));
                    }
                }
                BannerTheme::WarmSand => {
                    // Warm cream sakura branch & falling petals
                    brush.SetColor(&rgba(0xB07D62, 0.35));
                    self.dc_target.DrawLine(D2D_POINT_2F { x: log_w - 58.0, y: 0.0 }, D2D_POINT_2F { x: log_w - 6.0, y: 26.0 * ay.max(0.75) }, brush, 1.8, Some(&self.stroke_style));
                    self.draw_blossom(brush, log_w - 28.0, 14.0 * ay.max(0.85), if has_stats { 8.5 } else { 7.0 }, rgba(0xF4A28C, 0.65), rgba(0xFFF8F0, 0.90));
                    self.draw_blossom(brush, log_w - 12.0, 24.0 * ay.max(0.82), if has_stats { 6.5 } else { 5.2 }, rgba(0xE88D72, 0.55), rgba(0xFFF8F0, 0.90));
                    if has_stats {
                        self.draw_leaf(brush, log_w - 42.0, 38.0, 5.5, 2.5, 0.5);
                        self.draw_leaf(brush, log_w - 18.0, 44.0, 4.5, 2.0, -0.4);
                    } else {
                        self.draw_leaf(brush, log_w - 42.0, 24.0, 4.5, 2.0, 0.5);
                    }
                }
                BannerTheme::Starlight => {
                    // Crescent moon + tiny ringed planet + twinkling stars
                    let moon_y = if has_stats { 18.0 } else { log_h * 0.5 };
                    let moon_r = if has_stats { 9.0 } else { 7.2 };
                    brush.SetColor(&rgba(0xFDE047, 0.88));
                    self.dc_target.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: log_w - 22.0, y: moon_y }, radiusX: moon_r, radiusY: moon_r }, brush);
                    brush.SetColor(&rgba(0x23283D, 1.0));
                    self.dc_target.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: log_w - 18.0 - (1.0 - moon_r / 9.0) * 1.5, y: moon_y - 2.2 }, radiusX: moon_r * 0.91, radiusY: moon_r * 0.91 }, brush);
                    if has_stats {
                        // Ringed planet
                        brush.SetColor(&rgba(0xF59E0B, 0.65));
                        self.dc_target.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: log_w - 36.0, y: 39.0 }, radiusX: 6.0, radiusY: 6.0 }, brush);
                        brush.SetColor(&rgba(0xFDE68A, 0.55));
                        self.dc_target.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: log_w - 36.0, y: 39.0 }, radiusX: 11.0, radiusY: 2.8 }, brush, 1.1, None);
                        for (sx, sy, sr) in [(log_w - 48.0, 12.0, 1.4_f32), (log_w - 12.0, 38.0, 1.3), (log_w - 64.0, 42.0, 1.1), (log_w - 88.0, 10.0, 1.1), (log_w - 14.0, 28.0, 0.9)] {
                            brush.SetColor(&rgba(0xFEF08A, 0.78));
                            self.dc_target.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: sx, y: sy }, radiusX: sr, radiusY: sr }, brush);
                        }
                    } else {
                        for (sx, sy, sr) in [(log_w - 42.0, 11.0, 1.3_f32), (log_w - 52.0, 22.0, 1.0), (log_w - 8.0, 25.0, 0.9)] {
                            brush.SetColor(&rgba(0xFEF08A, 0.78));
                            self.dc_target.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: sx, y: sy }, radiusX: sr, radiusY: sr }, brush);
                        }
                    }
                }
            }
            self.dc_target.PopLayer();
            core::mem::ManuallyDrop::drop(&mut params.geometricMask);

            // Clean 2×2 text readout (or crisp vertically centered 1×2 row when CPU & RAM are off)
            let (l1, top_v1, l2, top_v2) = match (cfg.swap_up_down, cfg.use_text_labels) {
                (true, true) => ("UP", format_speed_cfg(s.up_bps, cfg), "DN", format_speed_cfg(s.down_bps, cfg)),
                (false, true) => ("DN", format_speed_cfg(s.down_bps, cfg), "UP", format_speed_cfg(s.up_bps, cfg)),
                (true, false) => ("↑", format_speed_cfg(s.up_bps, cfg), "↓", format_speed_cfg(s.down_bps, cfg)),
                (false, false) => ("↓", format_speed_cfg(s.down_bps, cfg), "↑", format_speed_cfg(s.up_bps, cfg)),
            };
            let lbl_w = if cfg.use_text_labels { 22.0 } else { 11.0 };
            let text_w = log_w - 46.0;
            let col_w = text_w * 0.5;
            let top_y = if has_stats { 7.0 } else { (log_h - 20.0) * 0.5 };
            let bot_y = top_y + 20.0;
            // Top row: Speeds
            self.draw_tabular_text(l1, &self.fmt_micro, rect(11.0, top_y, 11.0 + lbl_w, bot_y), brush, muted)?;
            self.draw_tabular_text(&top_v1, &self.fmt_val_left, rect(10.0 + lbl_w, top_y, 11.0 + col_w, bot_y), brush, ink)?;
            self.draw_tabular_text(l2, &self.fmt_micro, rect(14.0 + col_w, top_y, 14.0 + col_w + lbl_w, bot_y), brush, muted)?;
            self.draw_tabular_text(&top_v2, &self.fmt_val_left, rect(13.0 + col_w + lbl_w, top_y, log_w - 30.0, bot_y), brush, ink)?;

            // Bottom row: CPU & RAM
            if cfg.show_cpu {
                self.draw_tabular_text("CPU", &self.fmt_micro, rect(11.0, 27.0, 38.0, 47.0), brush, muted)?;
                self.draw_tabular_text(&format!("{:.0}%", s.cpu_pct), &self.fmt_val_left, rect(36.0, 27.0, 11.0 + col_w, 47.0), brush, ink)?;
            }
            if cfg.show_ram {
                let rx = if cfg.show_cpu { 14.0 + col_w } else { 11.0 };
                self.draw_tabular_text("RAM", &self.fmt_micro, rect(rx, 27.0, rx + 27.0, 47.0), brush, muted)?;
                self.draw_tabular_text(&format!("{:.0}%", s.ram_pct), &self.fmt_val_left, rect(rx + 25.0, 27.0, log_w - 30.0, 47.0), brush, ink)?;
            }
        }
        Ok(())
    }

    unsafe fn draw_leaf(&self, brush: &ID2D1SolidColorBrush, cx: f32, cy: f32, rx: f32, ry: f32, angle: f32) {
        unsafe {
            let mut prev = windows_numerics::Matrix3x2::identity();
            self.dc_target.GetTransform(&mut prev);
            let c = angle.cos();
            let s = angle.sin();
            let rot = windows_numerics::Matrix3x2 {
                m11: c, m12: s, m21: -s, m22: c,
                m31: cx - (cx * c - cy * s),
                m32: cy - (cx * s + cy * c),
            };
            self.dc_target.SetTransform(&(rot * prev));
            self.dc_target.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: rx, radiusY: ry }, brush);
            self.dc_target.SetTransform(&prev);
        }
    }

    unsafe fn draw_blossom(&self, brush: &ID2D1SolidColorBrush, cx: f32, cy: f32, r: f32, petal: D2D1_COLOR_F, center: D2D1_COLOR_F) {
        unsafe {
            brush.SetColor(&petal);
            for i in 0..5 {
                let a = i as f32 * (std::f32::consts::TAU / 5.0) - 0.3;
                let px = cx + a.cos() * r * 0.62;
                let py = cy + a.sin() * r * 0.62;
                self.dc_target.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: px, y: py }, radiusX: r * 0.44, radiusY: r * 0.44 }, brush);
            }
            brush.SetColor(&center);
            self.dc_target.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: r * 0.28, radiusY: r * 0.28 }, brush);
        }
    }

    /// Dual-bevel soft-UI extruded Neumorphic card.
    unsafe fn draw_neu_card(&self, brush: &ID2D1SolidColorBrush, x: f32, y: f32, w: f32, h: f32, r: f32, p: &Palette) {
        unsafe {
            // Subtle top-left highlight offset
            brush.SetColor(&p.neu_hi);
            self.dc_target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(x - 1.5, y - 1.5, x + w - 1.5, y + h - 1.5), radiusX: r, radiusY: r }, brush);
            // Subtle bottom-right shadow offset
            brush.SetColor(&p.neu_lo);
            self.dc_target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(x + 2.0, y + 2.0, x + w + 2.0, y + h + 2.0), radiusX: r, radiusY: r }, brush);
            // Main soft surface
            brush.SetColor(&p.surface);
            self.dc_target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(x, y, x + w, y + h), radiusX: r, radiusY: r }, brush);
            // Fine top-left crisp rim
            brush.SetColor(&with_alpha(p.neu_hi, if p.is_dark { 0.45 } else { 0.75 }));
            self.dc_target.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(x + 0.5, y + 0.5, x + w - 0.5, y + h - 0.5), radiusX: r, radiusY: r }, brush, 1.0, None);
        }
    }

    /// Recessed inset Neumorphic well (used for meter tracks, tabs, switches).
    unsafe fn draw_neu_inset(&self, brush: &ID2D1SolidColorBrush, x: f32, y: f32, w: f32, h: f32, r: f32, p: &Palette) {
        unsafe {
            brush.SetColor(&p.surface_alt);
            self.dc_target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(x, y, x + w, y + h), radiusX: r, radiusY: r }, brush);
            // Top-left inner shadow
            brush.SetColor(&with_alpha(p.neu_lo, if p.is_dark { 0.70 } else { 0.48 }));
            self.dc_target.DrawLine(D2D_POINT_2F { x: x + r, y: y + 0.8 }, D2D_POINT_2F { x: x + w - r, y: y + 0.8 }, brush, 1.2, None);
            // Bottom-right inner rim highlight
            brush.SetColor(&with_alpha(p.neu_hi, if p.is_dark { 0.35 } else { 0.80 }));
            self.dc_target.DrawLine(D2D_POINT_2F { x: x + r, y: y + h - 0.8 }, D2D_POINT_2F { x: x + w - r, y: y + h - 0.8 }, brush, 1.1, None);
        }
    }

    /// Crisp vector logo matching the transparent floating dual-arc app.ico.
    unsafe fn draw_brand_icon(&self, brush: &ID2D1SolidColorBrush, cx: f32, cy: f32, radius: f32) {
        unsafe {
            brush.SetColor(&rgba(0x94A3B8, 0.32));
            self.dc_target.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: radius, radiusY: radius }, brush, 1.6, None);
            // Blue down arrow
            let lx = cx - radius * 0.28;
            brush.SetColor(&rgba(0x3B82F6, 1.0));
            self.dc_target.DrawLine(D2D_POINT_2F { x: lx, y: cy - radius * 0.48 }, D2D_POINT_2F { x: lx, y: cy + radius * 0.44 }, brush, 1.9, Some(&self.stroke_style));
            self.dc_target.DrawLine(D2D_POINT_2F { x: lx - radius * 0.24, y: cy + radius * 0.20 }, D2D_POINT_2F { x: lx, y: cy + radius * 0.46 }, brush, 1.9, Some(&self.stroke_style));
            self.dc_target.DrawLine(D2D_POINT_2F { x: lx + radius * 0.24, y: cy + radius * 0.20 }, D2D_POINT_2F { x: lx, y: cy + radius * 0.46 }, brush, 1.9, Some(&self.stroke_style));
            // Emerald up arrow
            let rx = cx + radius * 0.28;
            brush.SetColor(&rgba(0x10B981, 1.0));
            self.dc_target.DrawLine(D2D_POINT_2F { x: rx, y: cy + radius * 0.48 }, D2D_POINT_2F { x: rx, y: cy - radius * 0.44 }, brush, 1.9, Some(&self.stroke_style));
            self.dc_target.DrawLine(D2D_POINT_2F { x: rx - radius * 0.24, y: cy - radius * 0.20 }, D2D_POINT_2F { x: rx, y: cy - radius * 0.46 }, brush, 1.9, Some(&self.stroke_style));
            self.dc_target.DrawLine(D2D_POINT_2F { x: rx + radius * 0.24, y: cy - radius * 0.20 }, D2D_POINT_2F { x: rx, y: cy - radius * 0.46 }, brush, 1.9, Some(&self.stroke_style));
        }
    }

    // -------------------------------------------------------------------------
    // Drawing primitives
    // -------------------------------------------------------------------------
    unsafe fn draw_radial_gauge(
        &self,
        brush: &ID2D1SolidColorBrush,
        cx: f32,
        cy: f32,
        radius: f32,
        pct: f32,
        label: &str,
        base_color: D2D1_COLOR_F,
        p: &Palette,
    ) -> Result<()> {
        let color = if pct >= 90.0 {
            p.critical
        } else if pct >= 75.0 {
            p.warn
        } else {
            base_color
        };
        unsafe {
            brush.SetColor(&p.bar_track);
            self.dc_target.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy },
                    radiusX: radius,
                    radiusY: radius,
                },
                brush,
                3.5,
                None,
            );

            let clamped = (pct / 100.0).clamp(0.0, 0.999);
            if clamped > 0.01 {
                let start_angle = -std::f32::consts::FRAC_PI_2;
                let end_angle = start_angle + clamped * std::f32::consts::TAU;
                let sx = cx + radius * start_angle.cos();
                let sy = cy + radius * start_angle.sin();
                let ex = cx + radius * end_angle.cos();
                let ey = cy + radius * end_angle.sin();

                let geo = self.d2d_factory.CreatePathGeometry()?;
                let sink = geo.Open()?;
                sink.BeginFigure(D2D_POINT_2F { x: sx, y: sy }, D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: D2D_POINT_2F { x: ex, y: ey },
                    size: windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_F {
                        width: radius,
                        height: radius,
                    },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: if clamped > 0.5 {
                        D2D1_ARC_SIZE_LARGE
                    } else {
                        D2D1_ARC_SIZE_SMALL
                    },
                });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                sink.Close()?;
                brush.SetColor(&color);
                self.dc_target.DrawGeometry(&geo, brush, 3.5, Some(&self.stroke_style));
            }

            self.draw_tabular_text(
                &format!("{pct:.0}%"),
                &self.fmt_micro_center,
                rect(cx - radius, cy - 8.0, cx + radius, cy + 8.0),
                brush,
                p.text_primary,
            )?;
            self.draw_tabular_text(
                label,
                &self.fmt_micro_center,
                rect(cx - 24.0, cy + radius + 3.0, cx + 24.0, cy + radius + 16.0),
                brush,
                p.text_muted,
            )?;
        }
        Ok(())
    }

    unsafe fn draw_segmented_bar(
        &self,
        brush: &ID2D1SolidColorBrush,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        pct: f32,
        color: D2D1_COLOR_F,
    ) {
        let segs = 10usize;
        let gap = 2.0_f32;
        let sw = ((w - gap * (segs as f32 - 1.0)) / segs as f32).max(2.0);
        let filled = ((pct / 100.0) * segs as f32).round() as usize;
        unsafe {
            for i in 0..segs {
                let sx = x + i as f32 * (sw + gap);
                brush.SetColor(if i < filled { &color } else { &with_alpha(color, 0.14) });
                self.dc_target.FillRectangle(&rect(sx, y, sx + sw, y + h), brush);
            }
        }
    }

    unsafe fn draw_cpu_icon(&self, brush: &ID2D1SolidColorBrush, x: f32, y: f32, sz: f32, color: D2D1_COLOR_F) {
        unsafe {
            brush.SetColor(&color);
            let pad = sz * 0.22;
            let die = rect(x + pad, y + pad, x + sz - pad, y + sz - pad);
            self.dc_target.DrawRectangle(&die, brush, 1.05, None);
            let inner = rect(x + sz * 0.38, y + sz * 0.38, x + sz * 0.62, y + sz * 0.62);
            self.dc_target.FillRectangle(&inner, brush);
            for f in [0.36_f32, 0.64_f32] {
                let px = x + sz * f;
                let py = y + sz * f;
                self.dc_target.DrawLine(D2D_POINT_2F { x: px, y }, D2D_POINT_2F { x: px, y: y + pad }, brush, 1.0, None);
                self.dc_target.DrawLine(D2D_POINT_2F { x: px, y: y + sz - pad }, D2D_POINT_2F { x: px, y: y + sz }, brush, 1.0, None);
                self.dc_target.DrawLine(D2D_POINT_2F { x, y: py }, D2D_POINT_2F { x: x + pad, y: py }, brush, 1.0, None);
                self.dc_target.DrawLine(D2D_POINT_2F { x: x + sz - pad, y: py }, D2D_POINT_2F { x: x + sz, y: py }, brush, 1.0, None);
            }
        }
    }

    unsafe fn draw_ram_icon(&self, brush: &ID2D1SolidColorBrush, x: f32, y: f32, sz: f32, color: D2D1_COLOR_F) {
        unsafe {
            brush.SetColor(&color);
            let top = y + sz * 0.22;
            let bot = y + sz * 0.72;
            self.dc_target.DrawRectangle(&rect(x + 0.5, top, x + sz - 0.5, bot), brush, 1.05, None);
            // Tiny memory chips
            for f in [0.20_f32, 0.45_f32, 0.70_f32] {
                let cx = x + sz * f;
                self.dc_target.FillRectangle(&rect(cx, top + 2.0, cx + sz * 0.14, bot - 2.0), brush);
            }
            // Gold-style contact pins
            for f in [0.20_f32, 0.40_f32, 0.60_f32, 0.80_f32] {
                let px = x + sz * f;
                self.dc_target.DrawLine(
                    D2D_POINT_2F { x: px, y: bot },
                    D2D_POINT_2F { x: px, y: y + sz * 0.88 },
                    brush,
                    1.0,
                    None,
                );
            }
        }
    }

    unsafe fn fill_right_rounded_block(
        &self,
        brush: &ID2D1SolidColorBrush,
        left: f32,
        top: f32,
        right: f32,
        bottom: f32,
    ) {
        unsafe {
            self.dc_target.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: rect(left, top, right, bottom),
                    radiusX: RADIUS_DIP,
                    radiusY: RADIUS_DIP,
                },
                brush,
            );
            // Square off the left edge where it meets the adjacent tile
            self.dc_target.FillRectangle(&rect(left, top, left + RADIUS_DIP, bottom), brush);
        }
    }

    unsafe fn make_linear_gradient(
        &self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        c0: D2D1_COLOR_F,
        c1: D2D1_COLOR_F,
    ) -> Result<ID2D1LinearGradientBrush> {
        let stops = [
            D2D1_GRADIENT_STOP { position: 0.0, color: c0 },
            D2D1_GRADIENT_STOP { position: 1.0, color: c1 },
        ];
        unsafe {
            let col = self.dc_target.CreateGradientStopCollection(
                &stops,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            self.dc_target.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: D2D_POINT_2F { x: x0, y: y0 },
                    endPoint: D2D_POINT_2F { x: x1, y: y1 },
                },
                None,
                &col,
            )
        }
    }

    /// 8-tab Settings & Skins window with persistent left sidebar (navigation + Theme/Accent dock).
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn render_settings_window(
        &mut self,
        hwnd: HWND,
        win_w_dip: f32,
        win_h_dip: f32,
        tab: usize,
        cfg: &Config,
        snapshot: &Snapshot,
        update_status: &crate::updater::UpdateStatus,
        hist: &crate::gallery::HistoryUiState,
        buttons: &[UiButton],
        hover_btn: Option<usize>,
        hover_skin: Option<usize>,
        hover_color: Option<usize>,
        hover_engine: Option<usize>,
    ) -> Result<()> {
        self.sync_typography(cfg);
        let scale = self.dpi as f32 / 96.0;
        let px_w = (win_w_dip * scale).ceil() as i32;
        let px_h = (win_h_dip * scale).ceil() as i32;
        let dib_hdc = self.ensure_dib(px_w, px_h)?.hdc;
        let bind_rect = RECT { left: 0, top: 0, right: px_w, bottom: px_h };
        let p = Palette::resolve(cfg.theme, cfg.color_style, 100);
        let bg = p.app_bg;
        let sidebar_bg = if p.is_neu { p.surface_alt } else if p.is_dark { rgba(0x111419, 1.0) } else { rgba(0xF8FAFC, 1.0) };
        let card_bg = p.surface;
        let card_hover = p.surface_hover;
        let border = p.border;
        let text_hi = p.text_primary;
        let text_lo = p.text_muted;
        let accent = p.ui_accent;
        let preview_palette = Palette::resolve(cfg.theme, cfg.color_style, 96);

        let sb_w = crate::gallery::SIDEBAR_W_DIP;
        let x0 = sb_w + 22.0;
        let w = win_w_dip - x0 - 22.0;
        let right = x0 + w;

        let draw_panel = |tgt: &ID2D1DCRenderTarget, brush: &ID2D1SolidColorBrush, x: f32, y: f32, pw: f32, ph: f32, r: f32| {
            unsafe {
                if p.is_neu {
                    brush.SetColor(&p.neu_hi);
                    tgt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(x - 2.0, y - 2.0, x + pw - 2.0, y + ph - 2.0), radiusX: r, radiusY: r }, brush);
                    brush.SetColor(&p.neu_lo);
                    tgt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(x + 2.5, y + 2.5, x + pw + 2.5, y + ph + 2.5), radiusX: r, radiusY: r }, brush);
                    brush.SetColor(&p.surface);
                    tgt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(x, y, x + pw, y + ph), radiusX: r, radiusY: r }, brush);
                } else {
                    brush.SetColor(&card_bg);
                    let rr = D2D1_ROUNDED_RECT { rect: rect(x, y, x + pw, y + ph), radiusX: r, radiusY: r };
                    tgt.FillRoundedRectangle(&rr, brush);
                    brush.SetColor(&border);
                    tgt.DrawRoundedRectangle(&rr, brush, 1.0, None);
                }
            }
        };

        let brush = self.brush.clone();
        unsafe {
            self.dc_target.BindDC(dib_hdc, &bind_rect)?;
            self.dc_target.BeginDraw();
            self.dc_target.Clear(Some(&bg));

            // Persistent Left Sidebar background & vertical hairline divider
            brush.SetColor(&sidebar_bg);
            self.dc_target.FillRectangle(&rect(0.0, 0.0, sb_w, win_h_dip), &brush);
            self.draw_v_divider(&brush, sb_w, 0.0, win_h_dip, p.divider);

            // Brand Header inside sidebar
            self.draw_brand_icon(&brush, 28.0, 32.0, 11.5);
            self.draw_tabular_text("TrafficMonitor", &self.ui_title, rect(48.0, 15.0, sb_w - 8.0, 33.0), &brush, text_hi)?;
            self.draw_tabular_text(
                &format!("by webnex labs · v{}", crate::gallery::installed_version()),
                &self.ui_micro,
                rect(48.0, 32.0, sb_w - 8.0, 47.0),
                &brush,
                text_lo,
            )?;
            self.draw_h_divider(&brush, 14.0, sb_w - 14.0, 62.0, p.divider);

            // Sidebar section eyebrow
            self.draw_tabular_text("SETTINGS", &self.fmt_micro, rect(18.0, 69.0, sb_w - 14.0, 84.0), &brush, text_lo)?;

            // Bottom-pinned Appearance dock inside sidebar (visible on every tab)
            self.draw_h_divider(&brush, 14.0, sb_w - 14.0, 358.0, p.divider);
            self.draw_tabular_text("THEME", &self.fmt_micro, rect(18.0, 368.0, sb_w - 14.0, 383.0), &brush, text_lo)?;

            self.draw_h_divider(&brush, 14.0, sb_w - 14.0, 510.0, p.divider);
            self.draw_tabular_text("ACCENT", &self.fmt_micro, rect(18.0, 519.0, 96.0, 534.0), &brush, text_lo)?;
            self.draw_tabular_text(cfg.color_style.label(), &self.fmt_micro_right, rect(96.0, 519.0, sb_w - 18.0, 534.0), &brush, text_lo)?;

            for (i, &style) in crate::config::ColorStyle::ALL.iter().enumerate() {
                let cx = 26.0 + i as f32 * 28.5;
                let cy = 552.0;
                let active = cfg.color_style == style;
                let hov = hover_color == Some(i);
                let dot = rgba(style.swatch_hex(), 1.0);
                if active || hov {
                    brush.SetColor(&if active { dot } else { with_alpha(dot, 0.45) });
                    self.dc_target.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: 11.0, radiusY: 11.0 }, &brush, 1.6, None);
                }
                brush.SetColor(&dot);
                self.dc_target.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: 7.2, radiusY: 7.2 }, &brush);
            }

            // Right Content Header
            let (page_title, page_sub) = match tab {
                0 => ("Skins", "Choose a layout for the floating desktop widget"),
                1 => ("Display & Units", "Format network speeds, decimals, metrics, and window behavior"),
                2 => ("Taskbar Strip", "Customize the compact strip docked beside the Windows system tray"),
                3 => ("Typography", "Choose font family, size, weight, and style for the main widget"),
                4 => ("Rendering Engine", "Choose how the widget and taskbar strip are displayed"),
                5 => ("Traffic History", "View daily, weekly, monthly, and yearly network usage"),
                6 => ("Updates", "Check for new versions and keep the app up to date"),
                _ => ("About & Help", "Version details, project links, and frequently asked questions"),
            };
            self.draw_tabular_text(page_title, &self.ui_title, rect(x0, 14.0, right, 34.0), &brush, text_hi)?;
            self.draw_tabular_text(page_sub, &self.ui_micro, rect(x0, 34.0, right, 50.0), &brush, text_lo)?;
            self.draw_h_divider(&brush, x0, right, 58.0, p.divider);

            match tab {
                0 => {
                    // Static sample snapshot so opening Skins never flickers or live-updates every second.
                    let mut preview_cfg = cfg.clone();
                    preview_cfg.show_cpu = true;
                    preview_cfg.show_ram = true;
                    preview_cfg.units = crate::config::UnitMode::Auto;
                    let preview_snap = static_preview_snapshot();

                    // 3 × 5 Skin Gallery Grid (15 crisp static previews)
                    let gap = 10.0_f32;
                    let card_w = (w - gap * 2.0) / 3.0;
                    let card_h = 92.0_f32;
                    let grid_top = 72.0_f32;

                    for (idx, &skin) in SkinKind::ALL.iter().enumerate() {
                        let col = (idx % 3) as f32;
                        let row = (idx / 3) as f32;
                        let x = x0 + col * (card_w + gap);
                        let y = grid_top + row * (card_h + gap);
                        let active = cfg.skin == skin;
                        let hov = hover_skin == Some(idx);

                        draw_panel(&self.dc_target, &brush, x, y, card_w, card_h, 9.0);
                        if hov && !active {
                            brush.SetColor(&with_alpha(accent, 0.05));
                            self.dc_target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(x, y, x + card_w, y + card_h), radiusX: 9.0, radiusY: 9.0 }, &brush);
                        }
                        if active {
                            brush.SetColor(&accent);
                            self.dc_target.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(x, y, x + card_w, y + card_h), radiusX: 9.0, radiusY: 9.0 }, &brush, 1.8, None);
                        }

                        // Scaled static preview inside card
                        let (sw, sh) = Self::logical_size_with_cfg(skin, &preview_cfg);
                        let fit = ((card_w - 20.0) / sw).min(52.0 / sh).min(0.92);
                        let ox = x + (card_w - sw * fit) * 0.5;
                        let oy = y + 8.0 + (52.0 - sh * fit) * 0.5;

                        let mut prev_xform = windows_numerics::Matrix3x2::identity();
                        self.dc_target.GetTransform(&mut prev_xform);
                        self.dc_target.SetTransform(&windows_numerics::Matrix3x2 { m11: fit, m12: 0.0, m21: 0.0, m22: fit, m31: ox, m32: oy });
                        self.draw_skin_at(&brush, skin, sw, sh, &preview_cfg, &preview_snap, &preview_palette, preview_palette.surface, preview_palette.border)?;
                        self.dc_target.SetTransform(&prev_xform);

                        self.draw_tabular_text(skin.label(), &self.ui_micro, rect(x + 11.0, y + card_h - 23.0, x + card_w - 10.0, y + card_h - 9.0), &brush, if active { accent } else { text_hi })?;
                        self.draw_tabular_text(skin.subtitle(), &self.fmt_micro_right, rect(x + 88.0, y + card_h - 23.0, x + card_w - 11.0, y + card_h - 9.0), &brush, text_lo)?;
                    }
                }
                1 => {
                    // Display & Units Tab
                    draw_panel(&self.dc_target, &brush, x0, 68.0, w, 44.0, 9.0);
                    self.draw_tabular_text("FORMAT PREVIEW", &self.fmt_micro, rect(x0 + 16.0, 68.0, x0 + 132.0, 112.0), &brush, text_lo)?;
                    let ex_down = format_speed_cfg(12_845_000.0, cfg);
                    let ex_up = format_speed_cfg(842_300.0, cfg);
                    let (ld, lu) = if cfg.use_text_labels { ("DN", "UP") } else { ("↓", "↑") };
                    let sample_line = if cfg.swap_up_down {
                        format!("{lu} {ex_up}    {ld} {ex_down}    ·    CPU {:.0}%    RAM {:.0}%", snapshot.cpu_pct, snapshot.ram_pct)
                    } else {
                        format!("{ld} {ex_down}    {lu} {ex_up}    ·    CPU {:.0}%    RAM {:.0}%", snapshot.cpu_pct, snapshot.ram_pct)
                    };
                    self.draw_tabular_text(&sample_line, &self.ui_title, rect(x0 + 128.0, 68.0, right - 16.0, 112.0), &brush, text_hi)?;

                    let c1_y = 122.0;
                    draw_panel(&self.dc_target, &brush, x0, c1_y, w, 58.0, 9.0);
                    self.draw_tabular_text("Main Window", &self.ui_body, rect(x0 + 16.0, c1_y + 8.0, right - 76.0, c1_y + 30.0), &brush, text_hi)?;
                    self.draw_tabular_text("Show the floating desktop monitor widget", &self.ui_micro, rect(x0 + 16.0, c1_y + 29.0, right - 76.0, c1_y + 48.0), &brush, text_lo)?;

                    let c2_y = 190.0;
                    draw_panel(&self.dc_target, &brush, x0, c2_y, w, 222.0, 9.0);
                    self.draw_tabular_text("Unit Scale", &self.ui_body, rect(x0 + 16.0, c2_y + 8.0, x0 + 96.0, c2_y + 40.0), &brush, text_hi)?;
                    self.draw_tabular_text("Bytes / Bits", &self.ui_body, rect(right - 294.0, c2_y + 8.0, right - 212.0, c2_y + 40.0), &brush, text_hi)?;
                    self.draw_h_divider(&brush, x0 + 16.0, right - 16.0, c2_y + 46.0, p.divider);
                    self.draw_tabular_text("Decimal Places (after .)", &self.ui_body, rect(x0 + 16.0, c2_y + 54.0, x0 + 190.0, c2_y + 86.0), &brush, text_hi)?;
                    self.draw_h_divider(&brush, x0 + 16.0, right - 16.0, c2_y + 92.0, p.divider);
                    self.draw_tabular_text("Show Unit Label", &self.ui_body, rect(x0 + 16.0, c2_y + 100.0, x0 + 220.0, c2_y + 130.0), &brush, text_hi)?;
                    self.draw_tabular_text("Short Unit (K/M/G)", &self.ui_body, rect(x0 + 320.0, c2_y + 100.0, right - 66.0, c2_y + 130.0), &brush, text_hi)?;
                    self.draw_tabular_text("Space Before Unit", &self.ui_body, rect(x0 + 16.0, c2_y + 134.0, x0 + 220.0, c2_y + 164.0), &brush, text_hi)?;
                    self.draw_tabular_text("Swap ↑ / ↓ (Main)", &self.ui_body, rect(x0 + 320.0, c2_y + 134.0, right - 66.0, c2_y + 164.0), &brush, text_hi)?;
                    self.draw_h_divider(&brush, x0 + 16.0, right - 16.0, c2_y + 172.0, p.divider);
                    self.draw_tabular_text("Speed Labels (Main)", &self.ui_body, rect(x0 + 16.0, c2_y + 180.0, x0 + 132.0, c2_y + 212.0), &brush, text_hi)?;

                    let c3_y = 422.0;
                    draw_panel(&self.dc_target, &brush, x0, c3_y, w, 156.0, 9.0);
                    self.draw_tabular_text("Main Metrics", &self.ui_body, rect(x0 + 16.0, c3_y + 8.0, x0 + 130.0, c3_y + 40.0), &brush, text_hi)?;
                    self.draw_tabular_text("Lock Floating Position", &self.ui_body, rect(x0 + 320.0, c3_y + 8.0, right - 66.0, c3_y + 40.0), &brush, text_hi)?;
                    self.draw_tabular_text("Launch at Startup", &self.ui_body, rect(x0 + 16.0, c3_y + 43.0, x0 + 220.0, c3_y + 73.0), &brush, text_hi)?;
                    self.draw_tabular_text("Auto-hide on Fullscreen", &self.ui_body, rect(x0 + 320.0, c3_y + 43.0, right - 66.0, c3_y + 73.0), &brush, text_hi)?;
                    self.draw_h_divider(&brush, x0 + 16.0, right - 16.0, c3_y + 78.0, p.divider);
                    self.draw_tabular_text("Refresh Rate", &self.ui_body, rect(x0 + 16.0, c3_y + 86.0, x0 + 130.0, c3_y + 114.0), &brush, text_hi)?;
                    self.draw_tabular_text("Opacity", &self.ui_body, rect(x0 + 16.0, c3_y + 118.0, x0 + 130.0, c3_y + 146.0), &brush, text_hi)?;
                }
                2 => {
                    // Taskbar Strip Customization Tab
                    let dark_tb = crate::theme::system_uses_dark_theme();
                    draw_panel(&self.dc_target, &brush, x0, 72.0, w, 86.0, 9.0);
                    self.draw_tabular_text("LIVE TASKBAR PREVIEW (LEFT OF SYSTEM TRAY)", &self.fmt_micro, rect(x0 + 16.0, 80.0, right - 16.0, 96.0), &brush, text_lo)?;
                    let tb_bg = if dark_tb { rgba(0x1C1F26, 0.96) } else { rgba(0xE8EEF6, 0.96) };
                    let tb_x = x0 + 16.0;
                    let tb_y = 100.0;
                    let tb_w = w - 32.0;
                    let tb_h = 46.0;
                    brush.SetColor(&tb_bg);
                    self.dc_target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(tb_x, tb_y, tb_x + tb_w, tb_y + tb_h), radiusX: 6.0, radiusY: 6.0 }, &brush);
                    let tb_ink = if dark_tb { rgba(0xE2E8F0, 0.85) } else { rgba(0x1E293B, 0.85) };
                    self.draw_tabular_text("^   Wi-Fi   12:30 PM", &self.ui_micro, rect(tb_x + tb_w - 130.0, tb_y, tb_x + tb_w - 12.0, tb_y + tb_h), &brush, tb_ink)?;
                    let (sw, sh) = Self::taskbar_logical_size(cfg);
                    let sx = (tb_x + tb_w - 138.0 - sw).max(tb_x + 10.0);
                    let sy = tb_y + (tb_h - sh) * 0.5;
                    self.draw_taskbar_body(&brush, sx, sy, sw, sh, cfg, snapshot, false, dark_tb)?;

                    let c1_y = 172.0;
                    draw_panel(&self.dc_target, &brush, x0, c1_y, w, 148.0, 9.0);
                    self.draw_tabular_text("Enable Taskbar Strip", &self.ui_body, rect(x0 + 16.0, c1_y + 10.0, x0 + 300.0, c1_y + 34.0), &brush, text_hi)?;
                    self.draw_tabular_text("Docked alongside the Windows system tray", &self.ui_micro, rect(x0 + 16.0, c1_y + 32.0, x0 + 340.0, c1_y + 50.0), &brush, text_lo)?;
                    self.draw_h_divider(&brush, x0 + 16.0, right - 16.0, c1_y + 54.0, p.divider);
                    self.draw_tabular_text("Layout", &self.ui_body, rect(x0 + 16.0, c1_y + 64.0, x0 + 88.0, c1_y + 96.0), &brush, text_hi)?;
                    self.draw_tabular_text("Metrics in Taskbar", &self.ui_body, rect(right - 294.0, c1_y + 64.0, right - 172.0, c1_y + 96.0), &brush, text_hi)?;
                    self.draw_h_divider(&brush, x0 + 16.0, right - 16.0, c1_y + 102.0, p.divider);
                    self.draw_tabular_text("Show Border", &self.ui_body, rect(x0 + 16.0, c1_y + 110.0, x0 + 220.0, c1_y + 140.0), &brush, text_hi)?;
                    self.draw_tabular_text("Mini CPU / RAM Meters", &self.ui_body, rect(x0 + 320.0, c1_y + 110.0, right - 66.0, c1_y + 140.0), &brush, text_hi)?;

                    let c2_y = 334.0;
                    draw_panel(&self.dc_target, &brush, x0, c2_y, w, 234.0, 9.0);
                    self.draw_tabular_text("Background", &self.ui_body, rect(x0 + 16.0, c2_y + 12.0, x0 + 126.0, c2_y + 44.0), &brush, text_hi)?;
                    self.draw_tabular_text("None = 100% transparent, no box behind speeds", &self.ui_micro, rect(x0 + 16.0, c2_y + 40.0, x0 + 380.0, c2_y + 56.0), &brush, text_lo)?;
                    self.draw_h_divider(&brush, x0 + 16.0, right - 16.0, c2_y + 62.0, p.divider);
                    self.draw_tabular_text("Color Mode", &self.ui_body, rect(x0 + 16.0, c2_y + 72.0, x0 + 126.0, c2_y + 104.0), &brush, text_hi)?;
                    self.draw_h_divider(&brush, x0 + 16.0, right - 16.0, c2_y + 110.0, p.divider);
                    self.draw_tabular_text("Gap From Tray", &self.ui_body, rect(x0 + 16.0, c2_y + 118.0, x0 + 126.0, c2_y + 148.0), &brush, text_hi)?;
                    self.draw_h_divider(&brush, x0 + 16.0, right - 16.0, c2_y + 154.0, p.divider);
                    self.draw_tabular_text("Taskbar Font Size", &self.ui_body, rect(x0 + 16.0, c2_y + 158.0, x0 + 126.0, c2_y + 186.0), &brush, text_hi)?;
                    self.draw_tabular_text(&format!("{:.1} pt", cfg.taskbar_font_size), &self.ui_title, rect(x0 + 174.0, c2_y + 158.0, x0 + 244.0, c2_y + 186.0), &brush, text_hi)?;
                    self.draw_h_divider(&brush, x0 + 16.0, right - 16.0, c2_y + 192.0, p.divider);
                    self.draw_tabular_text("Speed Labels", &self.ui_body, rect(x0 + 16.0, c2_y + 196.0, x0 + 126.0, c2_y + 228.0), &brush, text_hi)?;
                    self.draw_tabular_text("Swap ↑ / ↓ Order", &self.ui_body, rect(x0 + 402.0, c2_y + 196.0, right - 66.0, c2_y + 228.0), &brush, text_hi)?;
                }
                3 => {
                    // Typography Tab
                    draw_panel(&self.dc_target, &brush, x0, 72.0, w, 92.0, 9.0);
                    self.draw_tabular_text(
                        &format!("LIVE PREVIEW  ·  {}  ·  {:.1} pt  ·  {}{}", cfg.font_family, cfg.font_size, cfg.font_weight.label(), if cfg.font_italic { " Italic" } else { "" }),
                        &self.fmt_micro,
                        rect(x0 + 16.0, 80.0, right - 16.0, 96.0),
                        &brush,
                        text_lo,
                    )?;
                    let (sw, sh) = Self::logical_size_with_cfg(cfg.skin, cfg);
                    let fit = ((w - 40.0) / sw).min(52.0 / sh).min(1.12);
                    let ox = x0 + (w - sw * fit) * 0.5;
                    let oy = 100.0 + (54.0 - sh * fit) * 0.5;
                    let mut prev_xform = windows_numerics::Matrix3x2::identity();
                    self.dc_target.GetTransform(&mut prev_xform);
                    self.dc_target.SetTransform(&windows_numerics::Matrix3x2 { m11: fit, m12: 0.0, m21: 0.0, m22: fit, m31: ox, m32: oy });
                    self.draw_skin_at(&brush, cfg.skin, sw, sh, cfg, snapshot, &preview_palette, preview_palette.surface, preview_palette.border)?;
                    self.dc_target.SetTransform(&prev_xform);

                    draw_panel(&self.dc_target, &brush, x0, 178.0, w, 94.0, 9.0);
                    self.draw_tabular_text("Font Size", &self.ui_body, rect(x0 + 16.0, 186.0, x0 + 96.0, 220.0), &brush, text_hi)?;
                    self.draw_tabular_text(&format!("{:.1} pt", cfg.font_size), &self.ui_title, rect(x0 + 142.0, 186.0, x0 + 210.0, 220.0), &brush, text_hi)?;
                    self.draw_tabular_text("Italic", &self.ui_body, rect(right - 122.0, 186.0, right - 64.0, 220.0), &brush, text_hi)?;
                    self.draw_h_divider(&brush, x0 + 16.0, right - 16.0, 226.0, p.divider);
                    self.draw_tabular_text("Weight", &self.ui_body, rect(x0 + 16.0, 234.0, x0 + 96.0, 266.0), &brush, text_hi)?;

                    draw_panel(&self.dc_target, &brush, x0, 286.0, w, 286.0, 9.0);
                    self.draw_tabular_text("INSTALLED FONT FAMILIES", &self.fmt_micro, rect(x0 + 16.0, 294.0, x0 + 320.0, 312.0), &brush, text_lo)?;
                }
                4 => {
                    // Rendering Engine Tab
                    use crate::config::RenderMode;
                    let gap = 12.0_f32;
                    let cw = (w - gap) * 0.5;
                    let cy = 72.0_f32;
                    let ch = 152.0_f32;

                    let engines: [(RenderMode, &str, &str, &str, &str, &str); 2] = [
                        (
                            RenderMode::Gdi,
                            "GDI (Lite)",
                            "Default",
                            "Lowest memory usage",
                            "Clean, lightweight rendering for everyday monitoring.",
                            "Recommended for laptops and always-on use.",
                        ),
                        (
                            RenderMode::Direct2d,
                            "Direct2D",
                            "Smooth",
                            "Smoother vector rendering",
                            "Extra-sharp gradients, curves, and text anti-aliasing.",
                            "Ideal if smoothness matters more than memory.",
                        ),
                    ];
                    for (idx, (mode, title, badge, spec, desc1, desc2)) in engines.iter().enumerate() {
                        let ex = x0 + idx as f32 * (cw + gap);
                        let active = cfg.render_mode == *mode;
                        let hov = hover_engine == Some(idx);

                        draw_panel(&self.dc_target, &brush, ex, cy, cw, ch, 9.0);
                        let rr = D2D1_ROUNDED_RECT { rect: rect(ex, cy, ex + cw, cy + ch), radiusX: 9.0, radiusY: 9.0 };
                        if hov && !active {
                            brush.SetColor(&with_alpha(accent, 0.05));
                            self.dc_target.FillRoundedRectangle(&rr, &brush);
                        }
                        if active {
                            brush.SetColor(&accent);
                            self.dc_target.DrawRoundedRectangle(&rr, &brush, 1.8, None);
                        }

                        // Radio indicator dot
                        let rx = ex + 22.0;
                        let ry = cy + 28.0;
                        brush.SetColor(&if active { accent } else { with_alpha(text_lo, 0.45) });
                        self.dc_target.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: rx, y: ry }, radiusX: 7.0, radiusY: 7.0 }, &brush, 1.6, None);
                        if active {
                            brush.SetColor(&accent);
                            self.dc_target.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: rx, y: ry }, radiusX: 3.6, radiusY: 3.6 }, &brush);
                        }

                        self.draw_tabular_text(title, &self.ui_title, rect(ex + 36.0, cy + 16.0, ex + cw - 82.0, cy + 40.0), &brush, text_hi)?;

                        let badge_rr = D2D1_ROUNDED_RECT {
                            rect: rect(ex + cw - 78.0, cy + 18.0, ex + cw - 14.0, cy + 38.0),
                            radiusX: 5.0,
                            radiusY: 5.0,
                        };
                        brush.SetColor(&if active { with_alpha(accent, if p.is_dark { 0.22 } else { 0.12 }) } else { p.surface_alt });
                        self.dc_target.FillRoundedRectangle(&badge_rr, &brush);
                        self.draw_tabular_text(badge, &self.ui_center, badge_rr.rect, &brush, if active { if p.is_dark { text_hi } else { accent } } else { text_lo })?;

                        self.draw_h_divider(&brush, ex + 14.0, ex + cw - 14.0, cy + 50.0, p.divider);
                        self.draw_tabular_text(spec, &self.ui_body, rect(ex + 16.0, cy + 62.0, ex + cw - 16.0, cy + 84.0), &brush, if active { accent } else { text_hi })?;
                        self.draw_tabular_text(desc1, &self.ui_micro, rect(ex + 16.0, cy + 88.0, ex + cw - 16.0, cy + 110.0), &brush, text_lo)?;
                        self.draw_tabular_text(desc2, &self.ui_micro, rect(ex + 16.0, cy + 110.0, ex + cw - 16.0, cy + 132.0), &brush, text_lo)?;
                    }

                    // Engine Comparison Card
                    let tbl_y = 240.0_f32;
                    let tbl_h = 168.0_f32;
                    draw_panel(&self.dc_target, &brush, x0, tbl_y, w, tbl_h, 9.0);
                    brush.SetColor(&p.surface_alt);
                    self.dc_target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(x0 + 1.0, tbl_y + 1.0, right - 1.0, tbl_y + 32.0), radiusX: 8.0, radiusY: 8.0 }, &brush);
                    self.dc_target.FillRectangle(&rect(x0 + 1.0, tbl_y + 18.0, right - 1.0, tbl_y + 32.0), &brush);
                    self.draw_h_divider(&brush, x0, right, tbl_y + 32.0, p.divider);

                    self.draw_tabular_text("ENGINE COMPARISON", &self.fmt_micro, rect(x0 + 16.0, tbl_y, x0 + 280.0, tbl_y + 32.0), &brush, text_lo)?;
                    self.draw_tabular_text("GDI (LITE)", &self.fmt_micro_right, rect(x0 + 290.0, tbl_y, x0 + 448.0, tbl_y + 32.0), &brush, if cfg.render_mode == RenderMode::Gdi { accent } else { text_lo })?;
                    self.draw_tabular_text("DIRECT2D", &self.fmt_micro_right, rect(x0 + 460.0, tbl_y, right - 16.0, tbl_y + 32.0), &brush, if cfg.render_mode == RenderMode::Direct2d { accent } else { text_lo })?;

                    let rows: [(&str, &str, &str); 4] = [
                        ("Memory Usage", "Very low", "Moderate"),
                        ("Skin Support", "All 15 skins", "All 15 skins"),
                        ("CPU Usage", "Minimal", "Minimal"),
                        ("Visual Quality", "Crisp", "Extra smooth"),
                    ];
                    for (idx, (feat, gdi_v, d2d_v)) in rows.iter().enumerate() {
                        let ry = tbl_y + 32.0 + idx as f32 * 34.0;
                        self.draw_tabular_text(feat, &self.ui_body, rect(x0 + 16.0, ry, x0 + 284.0, ry + 34.0), &brush, text_hi)?;
                        self.draw_tabular_text(gdi_v, &self.fmt_micro_right, rect(x0 + 290.0, ry, x0 + 448.0, ry + 34.0), &brush, text_hi)?;
                        self.draw_tabular_text(d2d_v, &self.fmt_micro_right, rect(x0 + 460.0, ry, right - 16.0, ry + 34.0), &brush, text_lo)?;
                        if idx + 1 < rows.len() {
                            self.draw_h_divider(&brush, x0 + 16.0, right - 16.0, ry + 34.0, p.divider);
                        }
                    }

                    self.draw_tabular_text(
                        "Switch anytime — changes apply immediately without restarting.",
                        &self.ui_micro,
                        rect(x0 + 4.0, 424.0, right - 4.0, 444.0),
                        &brush,
                        text_lo,
                    )?;
                }
                5 => {
                    // Historical Traffic Statistics Tab
                    use crate::history::{
                        HistoryView, LocalDate, days_in_month, first_weekday_mon0,
                        format_bytes_compact, format_duration, month_name, scale_ratio,
                    };

                    let sum = hist.store.summary();
                    let today_tot = sum.today_rx.saturating_add(sum.today_tx);
                    let avg_week = if sum.week_days > 0 { sum.week_total / sum.week_days as u64 } else { 0 };

                    // Top KPI Summary Strip (4 compact metrics inside 1 flat bordered card)
                    let kpi_y = 68.0_f32;
                    let kpi_h = 64.0_f32;
                    draw_panel(&self.dc_target, &brush, x0, kpi_y, w, kpi_h, 9.0);
                    let kw = w * 0.25;
                    let td_s = format_bytes_compact(sum.today_rx);
                    let tu_s = format_bytes_compact(sum.today_tx);
                    let kpis: [(&str, String, String); 4] = [
                        (
                            "TODAY",
                            format_bytes(today_tot),
                            format!("↓ {}  ↑ {}", if td_s.is_empty() { "0B" } else { &td_s }, if tu_s.is_empty() { "0B" } else { &tu_s }),
                        ),
                        (
                            "LAST 7 DAYS",
                            format_bytes(sum.week_total),
                            if sum.week_days > 0 { format!("avg {}/day", format_bytes(avg_week)) } else { "No data yet".to_string() },
                        ),
                        (
                            "THIS MONTH",
                            format_bytes(sum.month_total),
                            if sum.month_days == 1 { "1 day tracked".to_string() } else { format!("{} days tracked", sum.month_days) },
                        ),
                        (
                            "ALL TIME",
                            format_bytes(sum.all_total),
                            if sum.peak_day_total > 0 { format!("peak {}", format_bytes(sum.peak_day_total)) } else { "peak —".to_string() },
                        ),
                    ];
                    for (i, (eyebrow, val, sub)) in kpis.iter().enumerate() {
                        let kx = x0 + i as f32 * kw;
                        if i > 0 {
                            self.draw_v_divider(&brush, kx, kpi_y + 12.0, kpi_y + kpi_h - 12.0, p.divider);
                        }
                        self.draw_tabular_text(eyebrow, &self.fmt_micro, rect(kx + 14.0, kpi_y + 9.0, kx + kw - 8.0, kpi_y + 22.0), &brush, text_lo)?;
                        self.draw_tabular_text(val, &self.ui_title, rect(kx + 14.0, kpi_y + 22.0, kx + kw - 8.0, kpi_y + 42.0), &brush, if i == 0 { accent } else { text_hi })?;
                        self.draw_tabular_text(sub, &self.fmt_micro, rect(kx + 14.0, kpi_y + 42.0, kx + kw - 8.0, kpi_y + 56.0), &brush, text_lo)?;
                    }

                    // Calendar month label centered between ‹ and › toolbar buttons
                    if hist.view == HistoryView::Calendar {
                        let ml = format!("{} {:04}", month_name(hist.cal_month), hist.cal_year);
                        self.draw_tabular_text(&ml, &self.ui_center, rect(x0 + 162.0, 144.0, x0 + 278.0, 170.0), &brush, text_hi)?;
                    }

                    // Main History Card (List or Calendar Heatmap)
                    let cy = 184.0_f32;
                    let ch = 384.0_f32;
                    draw_panel(&self.dc_target, &brush, x0, cy, w, ch, 9.0);

                    if hist.view == HistoryView::List {
                        // Fixed Table Header Bar
                        brush.SetColor(&p.surface_alt);
                        self.dc_target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(x0 + 1.0, cy + 1.0, right - 1.0, cy + 32.0), radiusX: 8.0, radiusY: 8.0 }, &brush);
                        self.dc_target.FillRectangle(&rect(x0 + 1.0, cy + 18.0, right - 1.0, cy + 32.0), &brush);
                        self.draw_h_divider(&brush, x0, right, cy + 32.0, p.divider);

                        self.draw_tabular_text("DATE", &self.fmt_micro, rect(x0 + 14.0, cy, x0 + 150.0, cy + 32.0), &brush, text_lo)?;
                        self.draw_tabular_text("DOWNLOAD", &self.fmt_micro_right, rect(x0 + 154.0, cy, x0 + 236.0, cy + 32.0), &brush, text_lo)?;
                        self.draw_tabular_text("UPLOAD", &self.fmt_micro_right, rect(x0 + 242.0, cy, x0 + 320.0, cy + 32.0), &brush, text_lo)?;
                        self.draw_tabular_text("TOTAL", &self.fmt_micro_right, rect(x0 + 326.0, cy, x0 + 408.0, cy + 32.0), &brush, text_lo)?;
                        self.draw_tabular_text("PEAK ↓", &self.fmt_micro_right, rect(x0 + 414.0, cy, x0 + 492.0, cy + 32.0), &brush, text_lo)?;
                        self.draw_tabular_text("USAGE", &self.fmt_micro, rect(x0 + 506.0, cy, right - 14.0, cy + 32.0), &brush, text_lo)?;

                        let rows = hist.store.grouped_rows(hist.group);
                        let period_total: u64 = rows.iter().map(|r| r.total).sum();
                        let max_total = rows.iter().map(|r| r.total).max().unwrap_or(0);
                        let per_page = crate::gallery::HIST_ROWS_PER_PAGE;
                        let pages = rows.len().div_ceil(per_page).max(1);
                        let start = (hist.page.min(pages - 1)) * per_page;

                        if rows.is_empty() {
                            self.draw_tabular_text("No traffic history recorded yet", &self.ui_center, rect(x0 + 20.0, cy + 128.0, right - 20.0, cy + 152.0), &brush, text_hi)?;
                            self.draw_tabular_text(
                                "Daily upload, download, and peak speeds are saved automatically as you browse.",
                                &self.ui_center,
                                rect(x0 + 40.0, cy + 152.0, right - 40.0, cy + 174.0),
                                &brush,
                                text_lo,
                            )?;
                        } else {
                            let down_col = p.down_accent;
                            let up_col = p.up_accent;
                            for (ri, r) in rows.iter().skip(start).take(per_page).enumerate() {
                                let ry = cy + 32.0 + ri as f32 * 38.0;
                                if hist.hover_row == Some(ri) {
                                    brush.SetColor(&with_alpha(accent, if p.is_dark { 0.10 } else { 0.06 }));
                                    self.dc_target.FillRectangle(&rect(x0 + 1.0, ry, right - 1.0, ry + 38.0), &brush);
                                } else if ri % 2 == 1 {
                                    brush.SetColor(&with_alpha(text_hi, if p.is_dark { 0.025 } else { 0.02 }));
                                    self.dc_target.FillRectangle(&rect(x0 + 1.0, ry, right - 1.0, ry + 38.0), &brush);
                                }

                                self.draw_tabular_text(&r.label, &self.ui_body, rect(x0 + 14.0, ry, x0 + 150.0, ry + 38.0), &brush, text_hi)?;
                                self.draw_tabular_text(&format_bytes(r.rx), &self.fmt_micro_right, rect(x0 + 154.0, ry, x0 + 236.0, ry + 38.0), &brush, text_lo)?;
                                self.draw_tabular_text(&format_bytes(r.tx), &self.fmt_micro_right, rect(x0 + 242.0, ry, x0 + 320.0, ry + 38.0), &brush, text_lo)?;
                                self.draw_tabular_text(&format_bytes(r.total), &self.fmt_micro_right, rect(x0 + 326.0, ry, x0 + 408.0, ry + 38.0), &brush, text_hi)?;
                                let pk = if r.peak_down > 0.0 { format_speed_cfg(r.peak_down, cfg) } else { "—".to_string() };
                                self.draw_tabular_text(&pk, &self.fmt_micro_right, rect(x0 + 414.0, ry, x0 + 492.0, ry + 38.0), &brush, text_lo)?;

                                // Split Download + Upload bar inside subtle rounded track
                                let bx = x0 + 506.0;
                                let bw = (right - 14.0 - bx).max(40.0);
                                let by = ry + 14.0;
                                let bh = 9.0;
                                brush.SetColor(&p.bar_track);
                                self.dc_target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(bx, by, bx + bw, by + bh), radiusX: 3.0, radiusY: 3.0 }, &brush);
                                let fill_frac = scale_ratio(r.total, max_total, hist.scale);
                                let fw = (bw * fill_frac).max(if r.total > 0 { 4.0 } else { 0.0 });
                                if fw > 0.0 {
                                    let rx_frac = if r.total > 0 { r.rx as f32 / r.total as f32 } else { 0.0 };
                                    let dw = fw * rx_frac;
                                    let uw = fw - dw;
                                    if dw > 0.5 {
                                        brush.SetColor(&down_col);
                                        self.dc_target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(bx, by, bx + dw, by + bh), radiusX: 3.0, radiusY: 3.0 }, &brush);
                                    }
                                    if uw > 0.5 {
                                        brush.SetColor(&up_col);
                                        self.dc_target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(bx + dw, by, bx + dw + uw, by + bh), radiusX: 3.0, radiusY: 3.0 }, &brush);
                                    }
                                }
                                if ri + 1 < per_page {
                                    self.draw_h_divider(&brush, x0 + 14.0, right - 14.0, ry + 38.0, p.divider);
                                }
                            }
                        }

                        // Footer bar
                        self.draw_h_divider(&brush, x0, right, cy + 340.0, p.divider);
                        if let Some(note) = &hist.notice {
                            self.draw_tabular_text(&truncate_chars(note, 62), &self.ui_micro, rect(x0 + 14.0, cy + 342.0, right - 180.0, cy + ch), &brush, accent)?;
                        } else {
                            brush.SetColor(&p.down_accent);
                            self.dc_target.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: x0 + 20.0, y: cy + 362.0 }, radiusX: 3.5, radiusY: 3.5 }, &brush);
                            self.draw_tabular_text("Download", &self.fmt_micro, rect(x0 + 28.0, cy + 342.0, x0 + 88.0, cy + ch), &brush, text_lo)?;
                            brush.SetColor(&p.up_accent);
                            self.dc_target.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: x0 + 96.0, y: cy + 362.0 }, radiusX: 3.5, radiusY: 3.5 }, &brush);
                            self.draw_tabular_text("Upload", &self.fmt_micro, rect(x0 + 104.0, cy + 342.0, x0 + 162.0, cy + ch), &brush, text_lo)?;
                            if pages > 1 {
                                self.draw_tabular_text(&format!("{} / {}", hist.page.min(pages - 1) + 1, pages), &self.ui_center, rect(x0 + 204.0, cy + 342.0, x0 + 250.0, cy + ch), &brush, text_hi)?;
                            } else {
                                let cnt_lbl = if rows.len() == 1 { "1 entry".to_string() } else { format!("{} entries", rows.len()) };
                                self.draw_tabular_text(&cnt_lbl, &self.fmt_micro, rect(x0 + 168.0, cy + 342.0, x0 + 260.0, cy + ch), &brush, text_lo)?;
                            }
                        }
                        self.draw_tabular_text(&format!("Total: {}", format_bytes(period_total)), &self.fmt_micro_right, rect(right - 170.0, cy + 342.0, right - 14.0, cy + ch), &brush, text_hi)?;
                    } else {
                        // Calendar Heatmap View
                        let gap = 6.0_f32;
                        let pad = 14.0_f32;
                        let cell_w = (w - pad * 2.0 - gap * 6.0) / 7.0;
                        let cell_h = 45.0_f32;
                        let gx0 = x0 + pad;
                        let gy0 = 214.0_f32;

                        // Weekday headers (Mon..Sun)
                        let dows = ["MON", "TUE", "WED", "THU", "FRI", "SAT", "SUN"];
                        for (c, lbl) in dows.iter().enumerate() {
                            let cx = gx0 + c as f32 * (cell_w + gap);
                            self.draw_tabular_text(lbl, &self.fmt_micro_center, rect(cx, cy + 8.0, cx + cell_w, cy + 24.0), &brush, text_lo)?;
                        }

                        let first = first_weekday_mon0(hist.cal_year, hist.cal_month);
                        let dim = days_in_month(hist.cal_year, hist.cal_month);
                        let today_key = LocalDate::today().key();
                        let month_prefix = format!("{:04}-{:02}-", hist.cal_year, hist.cal_month);
                        let month_max = hist.store.days.iter()
                            .filter(|(k, _)| k.starts_with(&month_prefix))
                            .map(|(_, d)| d.total())
                            .max()
                            .unwrap_or(0);

                        for d in 1..=dim {
                            let idx = first + (d - 1) as usize;
                            let col = (idx % 7) as f32;
                            let row = (idx / 7) as f32;
                            let cx = gx0 + col * (cell_w + gap);
                            let cyc = gy0 + row * (cell_h + gap);
                            let key = format!("{:04}-{:02}-{:02}", hist.cal_year, hist.cal_month, d);
                            let total = hist.store.days.get(&key).map(|e| e.total()).unwrap_or(0);
                            let intensity = scale_ratio(total, month_max, hist.scale);
                            let is_sel = hist.selected_day == key;
                            let is_today = today_key == key;
                            let is_hov = hist.hover_cal_day == Some(d);

                            let rr = D2D1_ROUNDED_RECT { rect: rect(cx, cyc, cx + cell_w, cyc + cell_h), radiusX: 6.0, radiusY: 6.0 };
                            let fill = if total > 0 {
                                let a = 0.08 + intensity * if p.is_dark { 0.42 } else { 0.30 };
                                with_alpha(accent, a)
                            } else if is_hov {
                                p.surface_hover
                            } else {
                                p.surface_alt
                            };
                            brush.SetColor(&fill);
                            self.dc_target.FillRoundedRectangle(&rr, &brush);
                            if is_sel {
                                brush.SetColor(&accent);
                                self.dc_target.DrawRoundedRectangle(&rr, &brush, 1.7, None);
                            } else if is_today {
                                brush.SetColor(&with_alpha(accent, 0.55));
                                self.dc_target.DrawRoundedRectangle(&rr, &brush, 1.1, None);
                            } else {
                                brush.SetColor(&p.border);
                                self.dc_target.DrawRoundedRectangle(&rr, &brush, 0.8, None);
                            }

                            let day_col = if is_today || is_sel { if p.is_dark { text_hi } else { accent } } else { text_lo };
                            self.draw_tabular_text(&d.to_string(), &self.fmt_micro, rect(cx + 6.0, cyc + 3.0, cx + 28.0, cyc + 17.0), &brush, day_col)?;
                            if total > 0 {
                                let txt = format_bytes_compact(total);
                                self.draw_tabular_text(&txt, &self.ui_center, rect(cx + 2.0, cyc + 18.0, cx + cell_w - 2.0, cyc + cell_h - 4.0), &brush, text_hi)?;
                            }
                        }

                        // Selected Day Detail Footer
                        self.draw_h_divider(&brush, x0, right, cy + 340.0, p.divider);
                        if let Some(note) = &hist.notice {
                            self.draw_tabular_text(&truncate_chars(note, 72), &self.ui_micro, rect(x0 + 14.0, cy + 342.0, right - 14.0, cy + ch), &brush, accent)?;
                        } else if let Some(entry) = hist.store.days.get(&hist.selected_day) {
                            let wd = LocalDate::parse_key(&hist.selected_day).map(|dt| dt.weekday_short()).unwrap_or("");
                            let detail = format!(
                                "{} ({})   ·   ↓ {}   ↑ {}   Total {}   Peak ↓ {}   Tracked {}",
                                hist.selected_day,
                                wd,
                                format_bytes(entry.rx),
                                format_bytes(entry.tx),
                                format_bytes(entry.total()),
                                if entry.peak_down > 0.0 { format_speed_cfg(entry.peak_down, cfg) } else { "—".to_string() },
                                format_duration(entry.active_secs),
                            );
                            self.draw_tabular_text(&detail, &self.ui_micro, rect(x0 + 14.0, cy + 342.0, right - 14.0, cy + ch), &brush, text_hi)?;
                        } else {
                            let m_tot = hist.store.month_total(hist.cal_year, hist.cal_month);
                            let line = format!(
                                "{} — no traffic recorded   ·   {} {:04} Total: {}",
                                hist.selected_day,
                                month_name(hist.cal_month),
                                hist.cal_year,
                                format_bytes(m_tot)
                            );
                            self.draw_tabular_text(&line, &self.ui_micro, rect(x0 + 14.0, cy + 342.0, right - 14.0, cy + ch), &brush, text_lo)?;
                        }
                    }
                }
                6 => {
                    // Updates Tab
                    use crate::updater::UpdateStatus;
                    draw_panel(&self.dc_target, &brush, x0, 72.0, w, 114.0, 9.0);
                    self.draw_brand_icon(&brush, x0 + 34.0, 110.0, 15.0);
                    self.draw_tabular_text("TrafficMonitor by webnex labs", &self.ui_title, rect(x0 + 62.0, 90.0, right - 210.0, 112.0), &brush, text_hi)?;
                    self.draw_tabular_text(
                        &format!("Installed version: v{}", crate::gallery::installed_version()),
                        &self.ui_micro,
                        rect(x0 + 62.0, 111.0, right - 210.0, 128.0),
                        &brush,
                        text_lo,
                    )?;
                    self.draw_h_divider(&brush, x0 + 16.0, right - 16.0, 146.0, p.divider);
                    let (status_line, status_col) = match update_status {
                        UpdateStatus::Idle => ("Ready — click Check for Updates to check for a newer version.".to_string(), text_lo),
                        UpdateStatus::Checking => ("Checking for updates…".to_string(), accent),
                        UpdateStatus::UpToDate => (
                            format!("You're up to date (v{} is the latest version).", crate::gallery::installed_version()),
                            if p.is_dark { rgba(0x34D399, 1.0) } else { rgba(0x059669, 1.0) },
                        ),
                        UpdateStatus::Available(info) => (format!("New version {} is available and ready to install.", info.version), accent),
                        UpdateStatus::Downloading => ("Downloading and verifying update…".to_string(), accent),
                        UpdateStatus::Failed(msg) => (truncate_chars(msg, 68), p.critical),
                    };
                    self.draw_tabular_text(&status_line, &self.ui_micro, rect(x0 + 16.0, 154.0, right - 16.0, 178.0), &brush, status_col)?;

                    // Preferences Card
                    draw_panel(&self.dc_target, &brush, x0, 200.0, w, 64.0, 9.0);
                    self.draw_tabular_text("Check for updates on startup", &self.ui_body, rect(x0 + 16.0, 212.0, right - 72.0, 234.0), &brush, text_hi)?;
                    self.draw_tabular_text("Checks automatically on launch and asks before downloading or installing", &self.ui_micro, rect(x0 + 16.0, 233.0, right - 72.0, 252.0), &brush, text_lo)?;

                    // Security & Release Transparency Card
                    draw_panel(&self.dc_target, &brush, x0, 278.0, w, 142.0, 9.0);
                    self.draw_tabular_text("PRIVACY & UPDATES", &self.fmt_micro, rect(x0 + 16.0, 288.0, right - 16.0, 304.0), &brush, text_lo)?;
                    self.draw_h_divider(&brush, x0 + 16.0, right - 16.0, 310.0, p.divider);

                    self.draw_tabular_text("Source", &self.ui_body, rect(x0 + 16.0, 318.0, x0 + 160.0, 344.0), &brush, text_hi)?;
                    self.draw_tabular_text("github.com/kumarjaikishan/TrafficMonitor", &self.ui_micro, rect(x0 + 168.0, 318.0, right - 16.0, 344.0), &brush, text_lo)?;
                    self.draw_h_divider(&brush, x0 + 16.0, right - 16.0, 348.0, p.divider);

                    self.draw_tabular_text("Security", &self.ui_body, rect(x0 + 16.0, 355.0, x0 + 160.0, 381.0), &brush, text_hi)?;
                    self.draw_tabular_text("Verified automatically before installing", &self.ui_micro, rect(x0 + 168.0, 355.0, right - 16.0, 381.0), &brush, text_lo)?;
                    self.draw_h_divider(&brush, x0 + 16.0, right - 16.0, 385.0, p.divider);

                    self.draw_tabular_text("Privacy", &self.ui_body, rect(x0 + 16.0, 391.0, x0 + 160.0, 415.0), &brush, text_hi)?;
                    self.draw_tabular_text("No analytics or personal data collection", &self.ui_micro, rect(x0 + 168.0, 391.0, right - 16.0, 415.0), &brush, text_lo)?;

                    self.draw_tabular_text(
                        "Updates install automatically and restart the app cleanly.",
                        &self.ui_micro,
                        rect(x0 + 4.0, 434.0, right - 4.0, 456.0),
                        &brush,
                        text_lo,
                    )?;
                }
                _ => {
                    // About & Help Tab
                    let ver_label = format!("v{}", crate::gallery::installed_version());
                    draw_panel(&self.dc_target, &brush, x0, 72.0, w, 108.0, 9.0);
                    self.draw_brand_icon(&brush, x0 + 34.0, 100.0, 14.5);
                    self.draw_tabular_text("TrafficMonitor by webnex labs", &self.ui_title, rect(x0 + 60.0, 82.0, right - 88.0, 102.0), &brush, text_hi)?;
                    self.draw_tabular_text(
                        "Lightweight network, CPU, and RAM monitor for Windows",
                        &self.ui_micro,
                        rect(x0 + 60.0, 102.0, right - 88.0, 118.0),
                        &brush,
                        text_lo,
                    )?;
                    // Version badge pill (single accent tint, flat 1px border)
                    let pill_r = D2D1_ROUNDED_RECT {
                        rect: rect(right - 74.0, 88.0, right - 16.0, 112.0),
                        radiusX: 6.0,
                        radiusY: 6.0,
                    };
                    brush.SetColor(&with_alpha(accent, if p.is_dark { 0.18 } else { 0.11 }));
                    self.dc_target.FillRoundedRectangle(&pill_r, &brush);
                    brush.SetColor(&with_alpha(accent, 0.55));
                    self.dc_target.DrawRoundedRectangle(&pill_r, &brush, 1.0, None);
                    self.draw_tabular_text(&ver_label, &self.ui_center, pill_r.rect, &brush, if p.is_dark { text_hi } else { accent })?;
                    self.draw_h_divider(&brush, x0 + 16.0, right - 16.0, 128.0, p.divider);

                    // FAQs Card
                    draw_panel(&self.dc_target, &brush, x0, 194.0, w, 342.0, 9.0);
                    self.draw_tabular_text("FREQUENTLY ASKED QUESTIONS", &self.fmt_micro, rect(x0 + 16.0, 203.0, right - 16.0, 219.0), &brush, text_lo)?;
                    self.draw_h_divider(&brush, x0 + 16.0, right - 16.0, 224.0, p.divider);

                    let faqs: [(&str, &str); 5] = [
                        (
                            "Why is memory usage so low?",
                            "TrafficMonitor is built natively for Windows with no heavy browser or runtime engines.",
                        ),
                        (
                            "Do all skins stay lightweight?",
                            "Yes. Every skin works smoothly in both GDI (Lite) and Direct2D modes.",
                        ),
                        (
                            "What is the difference between Standard and UltraLite?",
                            "Standard includes skins, Settings, History, and updates. UltraLite is minimal and offline.",
                        ),
                        (
                            "Does TrafficMonitor collect any data?",
                            "No. The only optional network request checks for updates on startup.",
                        ),
                        (
                            "How do I reset my settings?",
                            "Click Config Folder above and delete config.json to restore defaults.",
                        ),
                    ];
                    for (idx, (q, a)) in faqs.iter().enumerate() {
                        let ry = 224.0 + idx as f32 * 61.0;
                        self.draw_tabular_text(q, &self.ui_body, rect(x0 + 16.0, ry + 10.0, right - 16.0, ry + 29.0), &brush, text_hi)?;
                        self.draw_tabular_text(a, &self.ui_micro, rect(x0 + 16.0, ry + 30.0, right - 16.0, ry + 49.0), &brush, text_lo)?;
                        if idx + 1 < faqs.len() {
                            self.draw_h_divider(&brush, x0 + 16.0, right - 16.0, ry + 61.0, p.divider);
                        }
                    }

                    self.draw_tabular_text(
                        "Like TrafficMonitor? A star on GitHub helps others find it  ·  webnex.battlefiesta.in  ·  MIT License",
                        &self.ui_micro,
                        rect(x0 + 4.0, 548.0, right - 4.0, 570.0),
                        &brush,
                        text_lo,
                    )?;
                }
            }

            let update_avail = matches!(update_status, crate::updater::UpdateStatus::Available(_));

            // Render every interactive button using its authentic control kind!
            for (i, b) in buttons.iter().enumerate() {
                let hov = hover_btn == Some(i);
                match b.kind {
                    UiBtnKind::NavItem => {
                        let r = D2D1_ROUNDED_RECT { rect: rect(b.x, b.y, b.x + b.w, b.y + b.h), radiusX: 6.0, radiusY: 6.0 };
                        if b.active {
                            if p.is_neu {
                                self.draw_neu_card(&brush, b.x, b.y, b.w, b.h, 6.0, &p);
                            } else {
                                brush.SetColor(&with_alpha(accent, if p.is_dark { 0.16 } else { 0.11 }));
                                self.dc_target.FillRoundedRectangle(&r, &brush);
                            }
                            brush.SetColor(&accent);
                            self.dc_target.FillRoundedRectangle(
                                &D2D1_ROUNDED_RECT {
                                    rect: rect(b.x + 2.0, b.y + 7.0, b.x + 5.0, b.y + b.h - 7.0),
                                    radiusX: 1.5,
                                    radiusY: 1.5,
                                },
                                &brush,
                            );
                        } else if hov {
                            brush.SetColor(&with_alpha(text_hi, 0.05));
                            self.dc_target.FillRoundedRectangle(&r, &brush);
                        }
                        self.draw_tabular_text(
                            &b.label,
                            &self.ui_body,
                            rect(b.x + 14.0, b.y, b.x + b.w - 18.0, b.y + b.h),
                            &brush,
                            if b.active { if p.is_dark { text_hi } else { accent } } else { text_lo },
                        )?;
                        if b.label == "Updates" && update_avail {
                            brush.SetColor(&accent);
                            self.dc_target.FillEllipse(
                                &D2D1_ELLIPSE {
                                    point: D2D_POINT_2F { x: b.x + b.w - 12.0, y: b.y + b.h * 0.5 },
                                    radiusX: 3.5,
                                    radiusY: 3.5,
                                },
                                &brush,
                            );
                        }
                    }
                    UiBtnKind::Primary => {
                        let r = D2D1_ROUNDED_RECT { rect: rect(b.x, b.y, b.x + b.w, b.y + b.h), radiusX: 6.0, radiusY: 6.0 };
                        let fill = if hov { with_alpha(accent, 0.88) } else { accent };
                        brush.SetColor(&fill);
                        self.dc_target.FillRoundedRectangle(&r, &brush);
                        self.draw_tabular_text(&b.label, &self.ui_center, rect(b.x + 6.0, b.y, b.x + b.w - 6.0, b.y + b.h), &brush, rgba(0xFFFFFF, 1.0))?;
                    }
                    UiBtnKind::Switch => {
                        let track_r = b.h * 0.5;
                        let track_rect = D2D1_ROUNDED_RECT { rect: rect(b.x, b.y, b.x + b.w, b.y + b.h), radiusX: track_r, radiusY: track_r };
                        if b.active {
                            brush.SetColor(&accent);
                            self.dc_target.FillRoundedRectangle(&track_rect, &brush);
                        } else if p.is_neu {
                            self.draw_neu_inset(&brush, b.x, b.y, b.w, b.h, track_r, &p);
                        } else {
                            brush.SetColor(&if p.is_dark { rgba(0xFFFFFF, if hov { 0.18 } else { 0.12 }) } else { rgba(0x0F172A, if hov { 0.18 } else { 0.12 }) });
                            self.dc_target.FillRoundedRectangle(&track_rect, &brush);
                        }
                        let thumb_r = (b.h - 6.0) * 0.5;
                        let tx = if b.active { b.x + b.w - thumb_r - 3.0 } else { b.x + thumb_r + 3.0 };
                        brush.SetColor(&rgba(0xFFFFFF, 1.0));
                        self.dc_target.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: tx, y: b.y + b.h * 0.5 }, radiusX: thumb_r, radiusY: thumb_r }, &brush);
                    }
                    UiBtnKind::Segment => {
                        let r = D2D1_ROUNDED_RECT { rect: rect(b.x, b.y, b.x + b.w, b.y + b.h), radiusX: 6.0, radiusY: 6.0 };
                        if b.active {
                            brush.SetColor(&with_alpha(accent, if p.is_dark { 0.22 } else { 0.13 }));
                            self.dc_target.FillRoundedRectangle(&r, &brush);
                            brush.SetColor(&with_alpha(accent, 0.65));
                            self.dc_target.DrawRoundedRectangle(&r, &brush, 1.0, None);
                        } else if p.is_neu {
                            self.draw_neu_inset(&brush, b.x, b.y, b.w, b.h, 6.0, &p);
                        } else {
                            brush.SetColor(&if hov { card_hover } else { with_alpha(text_hi, 0.04) });
                            self.dc_target.FillRoundedRectangle(&r, &brush);
                        }
                        self.draw_tabular_text(&b.label, &self.ui_center, rect(b.x + 2.0, b.y, b.x + b.w - 2.0, b.y + b.h), &brush, if b.active { if p.is_dark { text_hi } else { accent } } else { text_lo })?;
                    }
                    UiBtnKind::Stepper => {
                        let r = D2D1_ROUNDED_RECT { rect: rect(b.x, b.y, b.x + b.w, b.y + b.h), radiusX: 6.0, radiusY: 6.0 };
                        if p.is_neu {
                            self.draw_neu_card(&brush, b.x, b.y, b.w, b.h, 6.0, &p);
                        } else {
                            brush.SetColor(&if hov { card_hover } else { p.surface_alt });
                            self.dc_target.FillRoundedRectangle(&r, &brush);
                            brush.SetColor(&border);
                            self.dc_target.DrawRoundedRectangle(&r, &brush, 1.0, None);
                        }
                        self.draw_tabular_text(&b.label, &self.ui_center, rect(b.x, b.y, b.x + b.w, b.y + b.h), &brush, text_hi)?;
                    }
                    UiBtnKind::FontItem => {
                        let r = D2D1_ROUNDED_RECT { rect: rect(b.x, b.y, b.x + b.w, b.y + b.h), radiusX: 7.0, radiusY: 7.0 };
                        if b.active {
                            brush.SetColor(&with_alpha(accent, if p.is_dark { 0.16 } else { 0.10 }));
                            self.dc_target.FillRoundedRectangle(&r, &brush);
                            brush.SetColor(&with_alpha(accent, 0.55));
                            self.dc_target.DrawRoundedRectangle(&r, &brush, 1.0, None);
                        } else if hov {
                            brush.SetColor(&with_alpha(text_hi, 0.04));
                            self.dc_target.FillRoundedRectangle(&r, &brush);
                        }
                        let dot_x = b.x + 14.0;
                        let dot_y = b.y + b.h * 0.5;
                        brush.SetColor(if b.active { &accent } else { &with_alpha(text_lo, 0.35) });
                        self.dc_target.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: dot_x, y: dot_y }, radiusX: 3.5, radiusY: 3.5 }, &brush);
                        self.draw_tabular_text(&b.label, &self.ui_body, rect(b.x + 26.0, b.y, b.x + b.w - 8.0, b.y + b.h), &brush, if b.active { text_hi } else { text_lo })?;
                    }
                }
            }

            let end_res = self.dc_target.EndDraw(None, None);
            if end_res.is_err() {
                return end_res;
            }
            let hdc_win = windows::Win32::Graphics::Gdi::GetDC(Some(hwnd));
            let _ = windows::Win32::Graphics::Gdi::BitBlt(hdc_win, 0, 0, px_w, px_h, Some(dib_hdc), 0, 0, windows::Win32::Graphics::Gdi::SRCCOPY);
            let _ = windows::Win32::Graphics::Gdi::ReleaseDC(Some(hwnd), hdc_win);
        }
        Ok(())
    }

    /// Custom themed Update Available dialog matching the app's Theme & Accent palette.
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn render_update_dialog(
        &mut self,
        hwnd: HWND,
        win_w_dip: f32,
        win_h_dip: f32,
        p: &Palette,
        current_ver: &str,
        new_ver: &str,
        status_msg: &str,
        status_color: D2D1_COLOR_F,
        later_rect: (f32, f32, f32, f32),
        upd_rect: (f32, f32, f32, f32),
        primary_lbl: &str,
        hover: Option<usize>,
        busy: bool,
    ) -> Result<()> {
        let scale = self.dpi as f32 / 96.0;
        let px_w = (win_w_dip * scale).ceil() as i32;
        let px_h = (win_h_dip * scale).ceil() as i32;
        let dib_hdc = self.ensure_dib(px_w, px_h)?.hdc;
        let bind_rect = RECT { left: 0, top: 0, right: px_w, bottom: px_h };
        let accent = p.ui_accent;
        let text_hi = p.text_primary;
        let text_lo = p.text_muted;
        let pad = 22.0_f32;
        let inner_w = win_w_dip - pad * 2.0;
        let brush = self.brush.clone();

        unsafe {
            self.dc_target.BindDC(dib_hdc, &bind_rect)?;
            self.dc_target.BeginDraw();
            self.dc_target.Clear(Some(&p.app_bg));

            // Header: Brand icon + title + brand subtitle
            self.draw_brand_icon(&brush, pad + 18.0, 42.0, 15.0);
            self.draw_tabular_text("Update Available", &self.ui_title, rect(pad + 46.0, 22.0, win_w_dip - pad, 44.0), &brush, text_hi)?;
            self.draw_tabular_text("TrafficMonitor by webnex labs", &self.ui_micro, rect(pad + 46.0, 43.0, win_w_dip - pad, 60.0), &brush, text_lo)?;

            // Version transition card
            let card_y = 76.0_f32;
            let card_h = 68.0_f32;
            let card_rr = D2D1_ROUNDED_RECT {
                rect: rect(pad, card_y, pad + inner_w, card_y + card_h),
                radiusX: 8.0,
                radiusY: 8.0,
            };
            brush.SetColor(&p.surface);
            self.dc_target.FillRoundedRectangle(&card_rr, &brush);
            brush.SetColor(&p.border);
            self.dc_target.DrawRoundedRectangle(&card_rr, &brush, 1.0, None);

            self.draw_tabular_text("INSTALLED", &self.fmt_micro, rect(pad + 16.0, card_y + 12.0, pad + 130.0, card_y + 26.0), &brush, text_lo)?;
            self.draw_tabular_text(&format!("v{current_ver}"), &self.ui_title, rect(pad + 16.0, card_y + 28.0, pad + 130.0, card_y + 52.0), &brush, text_hi)?;

            // Arrow between current & new version
            self.draw_tabular_text("→", &self.ui_center, rect(pad + 106.0, card_y + 28.0, pad + 152.0, card_y + 52.0), &brush, text_lo)?;

            self.draw_tabular_text("LATEST RELEASE", &self.fmt_micro, rect(pad + 166.0, card_y + 12.0, pad + 310.0, card_y + 26.0), &brush, text_lo)?;
            let new_ver_txt = if new_ver.starts_with('v') { new_ver.to_string() } else { format!("v{new_ver}") };
            let badge_rr = D2D1_ROUNDED_RECT {
                rect: rect(pad + 166.0, card_y + 28.0, pad + 244.0, card_y + 52.0),
                radiusX: 6.0,
                radiusY: 6.0,
            };
            brush.SetColor(&with_alpha(accent, if p.is_dark { 0.20 } else { 0.12 }));
            self.dc_target.FillRoundedRectangle(&badge_rr, &brush);
            brush.SetColor(&with_alpha(accent, 0.60));
            self.dc_target.DrawRoundedRectangle(&badge_rr, &brush, 1.0, None);
            self.draw_tabular_text(&new_ver_txt, &self.ui_center, badge_rr.rect, &brush, if p.is_dark { text_hi } else { accent })?;

            self.draw_tabular_text("GitHub Releases", &self.fmt_micro_right, rect(pad + 260.0, card_y + 28.0, pad + inner_w - 16.0, card_y + 52.0), &brush, text_lo)?;

            // Security trust strip (3 compact flat pills separated by subtle borders)
            let strip_y = 156.0_f32;
            let strip_h = 26.0_f32;
            let gap = 8.0_f32;
            let chip_w = (inner_w - gap * 2.0) / 3.0;
            for (idx, lbl) in ["Secure HTTPS", "Verified Download", "Quick Restart"].iter().enumerate() {
                let cx = pad + idx as f32 * (chip_w + gap);
                let rr = D2D1_ROUNDED_RECT {
                    rect: rect(cx, strip_y, cx + chip_w, strip_y + strip_h),
                    radiusX: 6.0,
                    radiusY: 6.0,
                };
                brush.SetColor(&p.surface_alt);
                self.dc_target.FillRoundedRectangle(&rr, &brush);
                brush.SetColor(&p.border);
                self.dc_target.DrawRoundedRectangle(&rr, &brush, 1.0, None);
                self.draw_tabular_text(lbl, &self.ui_center, rr.rect, &brush, text_lo)?;
            }

            // Status line
            self.draw_tabular_text(
                &truncate_chars(status_msg, 72),
                &self.ui_micro,
                rect(pad, 192.0, win_w_dip - pad, 212.0),
                &brush,
                status_color,
            )?;

            // Footer divider
            self.draw_h_divider(&brush, 0.0, win_w_dip, win_h_dip - 62.0, p.divider);

            // Later button
            let (lx, ly, lw, lh) = later_rect;
            let later_rr = D2D1_ROUNDED_RECT { rect: rect(lx, ly, lx + lw, ly + lh), radiusX: 6.0, radiusY: 6.0 };
            brush.SetColor(&if hover == Some(0) && !busy { p.surface_hover } else { p.surface });
            self.dc_target.FillRoundedRectangle(&later_rr, &brush);
            brush.SetColor(&p.border);
            self.dc_target.DrawRoundedRectangle(&later_rr, &brush, 1.0, None);
            let later_col = if busy { with_alpha(text_lo, 0.5) } else { text_hi };
            self.draw_tabular_text("Later", &self.ui_center, later_rr.rect, &brush, later_col)?;

            // Primary Update Now / Retry / Updating button
            let (ux, uy, uw, uh) = upd_rect;
            let upd_rr = D2D1_ROUNDED_RECT { rect: rect(ux, uy, ux + uw, uy + uh), radiusX: 6.0, radiusY: 6.0 };
            let fill = if busy {
                with_alpha(accent, 0.55)
            } else if hover == Some(1) {
                with_alpha(accent, 0.88)
            } else {
                accent
            };
            brush.SetColor(&fill);
            self.dc_target.FillRoundedRectangle(&upd_rr, &brush);
            self.draw_tabular_text(primary_lbl, &self.ui_center, upd_rr.rect, &brush, rgba(0xFFFFFF, if busy { 0.85 } else { 1.0 }))?;

            let end_res = self.dc_target.EndDraw(None, None);
            if end_res.is_err() {
                return end_res;
            }
            let hdc_win = windows::Win32::Graphics::Gdi::GetDC(Some(hwnd));
            let _ = windows::Win32::Graphics::Gdi::BitBlt(hdc_win, 0, 0, px_w, px_h, Some(dib_hdc), 0, 0, windows::Win32::Graphics::Gdi::SRCCOPY);
            let _ = windows::Win32::Graphics::Gdi::ReleaseDC(Some(hwnd), hdc_win);
        }
        Ok(())
    }

    unsafe fn draw_sparkline(
        &self,
        brush: &ID2D1SolidColorBrush,
        s: &Snapshot,
        peak: f64,
        left: f32,
        top: f32,
        right: f32,
        bottom: f32,
        is_down: bool,
        p: &Palette,
    ) -> Result<()> {
        let w = (right - left).max(1.0);
        let h = (bottom - top).max(1.0);
        let step = w / (HISTORY_LEN.saturating_sub(1) as f32);

        let pt_at = |idx: usize| -> D2D_POINT_2F {
            let (d, u) = s.history_at(idx);
            let val = if is_down { d } else { u };
            let norm = (val / peak).clamp(0.0, 1.0) as f32;
            D2D_POINT_2F {
                x: left + idx as f32 * step,
                y: bottom - norm * h,
            }
        };

        unsafe {
            // Subtle area fill for download series only (keeps chart clean, never muddy).
            if is_down {
                let area_geo = self.d2d_factory.CreatePathGeometry()?;
                let sink = area_geo.Open()?;
                sink.BeginFigure(
                    D2D_POINT_2F { x: left, y: bottom },
                    D2D1_FIGURE_BEGIN_FILLED,
                );
                for i in 0..HISTORY_LEN {
                    sink.AddLine(pt_at(i));
                }
                sink.AddLine(D2D_POINT_2F {
                    x: right,
                    y: bottom,
                });
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                sink.Close()?;
                brush.SetColor(&p.down_fill);
                self.dc_target.FillGeometry(&area_geo, brush, None);
            }

            let line_geo = self.d2d_factory.CreatePathGeometry()?;
            let sink = line_geo.Open()?;
            sink.BeginFigure(pt_at(0), D2D1_FIGURE_BEGIN_HOLLOW);
            for i in 1..HISTORY_LEN {
                sink.AddLine(pt_at(i));
            }
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
            brush.SetColor(if is_down { &p.down_accent } else { &p.up_accent });
            self.dc_target.DrawGeometry(
                &line_geo,
                brush,
                if is_down { 1.35 } else { 1.05 },
                Some(&self.stroke_style),
            );
        }
        Ok(())
    }

    unsafe fn draw_grid_cell_net(
        &self,
        brush: &ID2D1SolidColorBrush,
        x0: f32,
        y0: f32,
        x1: f32,
        label: &str,
        value: &str,
        accent: D2D1_COLOR_F,
        down: bool,
        p: &Palette,
    ) -> Result<()> {
        unsafe {
            self.draw_arrow(brush, x0 + 3.5, y0 + 6.5, down, accent);
            self.draw_tabular_text(
                label,
                &self.fmt_micro,
                rect(x0 + 11.0, y0, x1, y0 + 12.0),
                brush,
                p.text_muted,
            )?;
            self.draw_tabular_text(
                value,
                &self.fmt_val_lg_left,
                rect(x0, y0 + 10.0, x1, y0 + 27.0),
                brush,
                p.text_primary,
            )?;
        }
        Ok(())
    }

    unsafe fn draw_grid_cell_stat(
        &self,
        brush: &ID2D1SolidColorBrush,
        x0: f32,
        y0: f32,
        x1: f32,
        label: &str,
        pct: f32,
        p: &Palette,
    ) -> Result<()> {
        unsafe {
            self.draw_tabular_text(
                label,
                &self.fmt_micro,
                rect(x0, y0, x0 + 36.0, y0 + 13.0),
                brush,
                p.text_muted,
            )?;
            self.draw_tabular_text(
                &format!("{pct:.0}%"),
                &self.fmt_val_right,
                rect(x0 + 34.0, y0, x1, y0 + 14.0),
                brush,
                p.metric_color(pct),
            )?;
            self.draw_meter_bar(brush, x0, y0 + 19.0, x1 - x0, 2.5, pct, p);
        }
        Ok(())
    }

    unsafe fn draw_meter_row(
        &self,
        brush: &ID2D1SolidColorBrush,
        x: f32,
        y: f32,
        w: f32,
        label: &str,
        pct: f32,
        p: &Palette,
    ) -> Result<()> {
        unsafe {
            self.draw_tabular_text(
                label,
                &self.fmt_label,
                rect(x, y, x + 50.0, y + 14.0),
                brush,
                p.text_muted,
            )?;
            self.draw_tabular_text(
                &format!("{pct:.0}%"),
                &self.fmt_val_right,
                rect(x + 50.0, y, x + w, y + 14.0),
                brush,
                p.metric_color(pct),
            )?;
            self.draw_meter_bar(brush, x, y + 16.0, w, 2.5, pct, p);
        }
        Ok(())
    }

    unsafe fn draw_inline_stat(
        &self,
        brush: &ID2D1SolidColorBrush,
        x: f32,
        log_h: f32,
        label: &str,
        pct: f32,
        p: &Palette,
    ) -> Result<()> {
        unsafe {
            self.draw_tabular_text(
                label,
                &self.fmt_label,
                rect(x, 0.0, x + STAT_LABEL_W_DIP, log_h - 3.0),
                brush,
                p.text_muted,
            )?;
            self.draw_tabular_text(
                &format!("{pct:.0}%"),
                &self.fmt_val_right,
                rect(x + STAT_LABEL_W_DIP - 2.0, 0.0, x + STAT_COL_W_DIP, log_h - 3.0),
                brush,
                p.metric_color(pct),
            )?;
            self.draw_meter_bar(brush, x, log_h - 5.5, STAT_COL_W_DIP, 2.0, pct, p);
        }
        Ok(())
    }

    unsafe fn draw_compact_row_stat(
        &self,
        brush: &ID2D1SolidColorBrush,
        x: f32,
        y: f32,
        row_h: f32,
        label: &str,
        pct: f32,
        p: &Palette,
    ) -> Result<()> {
        unsafe {
            self.draw_tabular_text(
                label,
                &self.fmt_label,
                rect(x, y, x + STAT_LABEL_W_DIP, y + row_h - 2.0),
                brush,
                p.text_muted,
            )?;
            self.draw_tabular_text(
                &format!("{pct:.0}%"),
                &self.fmt_val_right,
                rect(x + STAT_LABEL_W_DIP - 2.0, y, x + STAT_COL_W_DIP, y + row_h - 2.0),
                brush,
                p.metric_color(pct),
            )?;
            self.draw_meter_bar(brush, x, y + row_h - 3.0, STAT_COL_W_DIP, 1.8, pct, p);
        }
        Ok(())
    }

    unsafe fn draw_meter_bar(
        &self,
        brush: &ID2D1SolidColorBrush,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        pct: f32,
        p: &Palette,
    ) {
        let r = h * 0.5;
        unsafe {
            brush.SetColor(&p.bar_track);
            self.dc_target.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: rect(x, y, x + w, y + h),
                    radiusX: r,
                    radiusY: r,
                },
                brush,
            );
            let clamped = (pct / 100.0).clamp(0.0, 1.0);
            if clamped > 0.01 {
                let fw = (w * clamped).max(h);
                brush.SetColor(&p.bar_fill_color(pct));
                self.dc_target.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: rect(x, y, x + fw, y + h),
                        radiusX: r,
                        radiusY: r,
                    },
                    brush,
                );
            }
        }
    }

    unsafe fn draw_v_divider(
        &self,
        brush: &ID2D1SolidColorBrush,
        x: f32,
        y0: f32,
        y1: f32,
        color: D2D1_COLOR_F,
    ) {
        unsafe {
            brush.SetColor(&color);
            let px = x + 0.5;
            self.dc_target.DrawLine(
                D2D_POINT_2F { x: px, y: y0 },
                D2D_POINT_2F { x: px, y: y1 },
                brush,
                1.0,
                None,
            );
        }
    }

    unsafe fn draw_h_divider(
        &self,
        brush: &ID2D1SolidColorBrush,
        x0: f32,
        x1: f32,
        y: f32,
        color: D2D1_COLOR_F,
    ) {
        unsafe {
            brush.SetColor(&color);
            let py = y + 0.5;
            self.dc_target.DrawLine(
                D2D_POINT_2F { x: x0, y: py },
                D2D_POINT_2F { x: x1, y: py },
                brush,
                1.0,
                None,
            );
        }
    }

    unsafe fn draw_dir_mark(
        &self,
        brush: &ID2D1SolidColorBrush,
        x: f32,
        y0: f32,
        y1: f32,
        down: bool,
        color: D2D1_COLOR_F,
        cfg: &Config,
        fmt: &IDWriteTextFormat,
    ) -> Result<()> {
        unsafe { self.draw_dir_mark_mode(brush, x, y0, y1, down, color, cfg.use_text_labels, fmt) }
    }

    unsafe fn draw_dir_mark_mode(
        &self,
        brush: &ID2D1SolidColorBrush,
        x: f32,
        y0: f32,
        y1: f32,
        down: bool,
        color: D2D1_COLOR_F,
        use_text: bool,
        fmt: &IDWriteTextFormat,
    ) -> Result<()> {
        if use_text {
            let lbl = if down { "DN" } else { "UP" };
            unsafe { self.draw_tabular_text(lbl, fmt, rect(x, y0, x + 22.0, y1), brush, color) }
        } else {
            unsafe { self.draw_arrow(brush, x + 4.0, (y0 + y1) * 0.5, down, color) };
            Ok(())
        }
    }

    unsafe fn draw_arrow(
        &self,
        brush: &ID2D1SolidColorBrush,
        cx: f32,
        cy: f32,
        down: bool,
        color: D2D1_COLOR_F,
    ) {
        unsafe {
            brush.SetColor(&color);
            let half_h = 3.8_f32;
            let wing = 2.5_f32;
            let top = cy - half_h;
            let bot = cy + half_h;
            self.dc_target.DrawLine(
                D2D_POINT_2F { x: cx, y: top },
                D2D_POINT_2F { x: cx, y: bot },
                brush,
                1.35,
                Some(&self.stroke_style),
            );
            if down {
                self.dc_target.DrawLine(
                    D2D_POINT_2F { x: cx - wing, y: bot - wing },
                    D2D_POINT_2F { x: cx, y: bot },
                    brush,
                    1.35,
                    Some(&self.stroke_style),
                );
                self.dc_target.DrawLine(
                    D2D_POINT_2F { x: cx + wing, y: bot - wing },
                    D2D_POINT_2F { x: cx, y: bot },
                    brush,
                    1.35,
                    Some(&self.stroke_style),
                );
            } else {
                self.dc_target.DrawLine(
                    D2D_POINT_2F { x: cx - wing, y: top + wing },
                    D2D_POINT_2F { x: cx, y: top },
                    brush,
                    1.35,
                    Some(&self.stroke_style),
                );
                self.dc_target.DrawLine(
                    D2D_POINT_2F { x: cx + wing, y: top + wing },
                    D2D_POINT_2F { x: cx, y: top },
                    brush,
                    1.35,
                    Some(&self.stroke_style),
                );
            }
        }
    }

    unsafe fn draw_tabular_text(
        &self,
        text: &str,
        format: &IDWriteTextFormat,
        r: D2D_RECT_F,
        brush: &ID2D1SolidColorBrush,
        color: D2D1_COLOR_F,
    ) -> Result<()> {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let w = (r.right - r.left).max(1.0);
        let h = (r.bottom - r.top).max(1.0);
        unsafe {
            let layout = self.dwrite_factory.CreateTextLayout(&wide, format, w, h)?;
            layout.SetTypography(
                &self.typography,
                DWRITE_TEXT_RANGE {
                    startPosition: 0,
                    length: wide.len() as u32,
                },
            )?;
            brush.SetColor(&color);
            self.dc_target.DrawTextLayout(
                D2D_POINT_2F { x: r.left, y: r.top },
                &layout,
                brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
        }
        Ok(())
    }
}

#[inline]
const fn rect(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left,
        top,
        right,
        bottom,
    }
}

#[inline]
const fn dir_width(cfg: &Config) -> f32 {
    if cfg.use_text_labels { 22.0 } else { ARROW_BOX_W_DIP }
}

#[inline]
const fn tb_dir_width(cfg: &Config) -> f32 {
    if cfg.taskbar_use_text_labels { 22.0 } else { ARROW_BOX_W_DIP }
}

/// Fast FNV-1a dirty-check key so idle ticks with identical displayed values
/// skip Direct2D rasterization & `UpdateLayeredWindow` completely.
struct KeyHasher(u64);
impl KeyHasher {
    const fn new() -> Self {
        Self(0xcbf29ce484222325)
    }
    #[inline]
    fn write_u64(&mut self, v: u64) {
        self.0 ^= v;
        self.0 = self.0.wrapping_mul(0x100000001b3);
    }
    #[inline]
    fn write_str(&mut self, s: &str) {
        for &b in s.as_bytes() {
            self.0 ^= b as u64;
            self.0 = self.0.wrapping_mul(0x100000001b3);
        }
        self.write_u64(0xFF);
    }
    #[inline]
    fn finish(self) -> u64 {
        self.0
    }
}

fn hash_common_cfg(h: &mut KeyHasher, cfg: &Config) {
    h.write_u64(cfg.skin as u64);
    h.write_u64(cfg.theme as u64);
    h.write_u64(cfg.color_style as u64);
    h.write_u64(cfg.units as u64);
    h.write_u64(cfg.unit_bytes as u64);
    h.write_u64(cfg.decimal_places as u64);
    h.write_u64(cfg.show_unit as u64);
    h.write_u64(cfg.short_unit as u64);
    h.write_u64(cfg.space_before_unit as u64);
    h.write_u64(cfg.swap_up_down as u64);
    h.write_u64(cfg.use_text_labels as u64);
    h.write_u64(cfg.font_weight as u64);
    h.write_u64(cfg.font_italic as u64);
    h.write_u64((cfg.font_size * 10.0).round() as i32 as u64);
    h.write_str(&cfg.font_family);
    h.write_u64(cfg.opacity as u64);
}

fn compute_widget_key(
    pos_x: i32,
    pos_y: i32,
    cfg: &Config,
    s: &Snapshot,
    hovered: bool,
    dpi: u32,
) -> u64 {
    let mut h = KeyHasher::new();
    h.write_u64(pos_x as u64);
    h.write_u64(pos_y as u64);
    h.write_u64(dpi as u64);
    h.write_u64(hovered as u64);
    h.write_u64(cfg.show_cpu as u64);
    h.write_u64(cfg.show_ram as u64);
    hash_common_cfg(&mut h, cfg);
    h.write_str(&format_speed_cfg(s.down_bps, cfg));
    h.write_str(&format_speed_cfg(s.up_bps, cfg));
    if cfg.show_cpu {
        h.write_u64(s.cpu_pct.round() as i32 as u64);
    }
    if cfg.show_ram {
        h.write_u64(s.ram_pct.round() as i32 as u64);
    }
    if matches!(cfg.skin, SkinKind::VerticalCard | SkinKind::ClassicGrid | SkinKind::BlueprintHud | SkinKind::RadialGauges) {
        h.write_str(&s.active_adapter);
        h.write_str(&format_bytes(s.session_rx));
        h.write_str(&format_bytes(s.session_tx));
    }
    h.finish()
}

fn compute_tb_key(
    pos_x: i32,
    pos_y: i32,
    cfg: &Config,
    s: &Snapshot,
    hovered: bool,
    dark_taskbar: bool,
    dpi: u32,
) -> u64 {
    let mut h = KeyHasher::new();
    h.write_u64(pos_x as u64);
    h.write_u64(pos_y as u64);
    h.write_u64(dpi as u64);
    h.write_u64(hovered as u64);
    h.write_u64(dark_taskbar as u64);
    h.write_u64(cfg.taskbar_layout as u64);
    h.write_u64(cfg.taskbar_bg_mode as u64);
    h.write_u64(cfg.taskbar_color_mode as u64);
    h.write_u64(cfg.taskbar_show_border as u64);
    h.write_u64(cfg.taskbar_show_meters as u64);
    h.write_u64(cfg.taskbar_show_cpu as u64);
    h.write_u64(cfg.taskbar_show_ram as u64);
    h.write_u64(cfg.taskbar_use_text_labels as u64);
    h.write_u64(cfg.taskbar_swap_up_down as u64);
    h.write_u64((cfg.taskbar_font_size * 10.0).round() as i32 as u64);
    hash_common_cfg(&mut h, cfg);
    h.write_str(&format_speed_cfg(s.down_bps, cfg));
    h.write_str(&format_speed_cfg(s.up_bps, cfg));
    if cfg.taskbar_show_cpu {
        h.write_u64(s.cpu_pct.round() as i32 as u64);
    }
    if cfg.taskbar_show_ram {
        h.write_u64(s.ram_pct.round() as i32 as u64);
    }
    h.finish()
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Realistic static sample snapshot for the Skins gallery so previews remain calm,
/// crisp, and identical without live-updating or burning CPU every second.
fn static_preview_snapshot() -> Snapshot {
    let mut down_history = [0.0_f64; HISTORY_LEN];
    let mut up_history = [0.0_f64; HISTORY_LEN];
    for i in 0..HISTORY_LEN {
        let t = i as f64 / (HISTORY_LEN - 1) as f64;
        // Peak naturally in the left/mid third and taper down on the right so the
        // right-aligned peak label always sits in clear whitespace above the curve.
        let envelope = 1.0 - 0.58 * t * t;
        let wave = (0.36
            + 0.34 * (t * std::f64::consts::TAU * 1.15 - 0.4).sin().max(-0.2)
            + 0.14 * (t * std::f64::consts::TAU * 2.6 + 0.3).cos())
            * envelope;
        let up_wave = (0.14 + 0.08 * (t * std::f64::consts::TAU * 1.8 + 0.9).sin()) * envelope;
        down_history[i] = (wave * 10_000_000.0).max(380_000.0);
        up_history[i] = (up_wave * 4_200_000.0).max(120_000.0);
    }
    Snapshot {
        down_bps: 12_845_000.0,
        up_bps: 860_000.0,
        cpu_pct: 28.0,
        ram_pct: 62.0,
        ram_used_gb: 9.9,
        ram_total_gb: 16.0,
        session_rx: 284_000_000,
        session_tx: 48_000_000,
        active_adapter: "Wi-Fi".to_string(),
        adapters: Vec::new(),
        down_history,
        up_history,
        history_head: 0,
        history_count: HISTORY_LEN,
    }
}

fn create_text_format(
    dwrite: &IDWriteFactory,
    size: f32,
    weight: DWRITE_FONT_WEIGHT,
    align: DWRITE_TEXT_ALIGNMENT,
) -> Result<IDWriteTextFormat> {
    create_text_format_styled(dwrite, "Segoe UI Variable Text", size, weight, false, align)
}

fn create_text_format_styled(
    dwrite: &IDWriteFactory,
    family: &str,
    size: f32,
    weight: DWRITE_FONT_WEIGHT,
    italic: bool,
    align: DWRITE_TEXT_ALIGNMENT,
) -> Result<IDWriteTextFormat> {
    let style = if italic {
        DWRITE_FONT_STYLE_ITALIC
    } else {
        DWRITE_FONT_STYLE_NORMAL
    };
    let wide_fam: Vec<u16> = family.encode_utf16().chain(std::iter::once(0)).collect();
    let fmt = unsafe {
        dwrite.CreateTextFormat(
            windows::core::PCWSTR(wide_fam.as_ptr()),
            None,
            weight,
            style,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!(""),
        )
    }
    .or_else(|_| unsafe {
        dwrite.CreateTextFormat(
            w!("Segoe UI"),
            None,
            weight,
            style,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!(""),
        )
    })?;
    unsafe {
        fmt.SetTextAlignment(align)?;
        fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
    }
    Ok(fmt)
}

/// Generates a minimal, crisp anti-aliased opposing-arrows tray icon matching the
/// Windows taskbar theme (light glyph for dark taskbar, dark glyph for light taskbar).
pub fn create_tray_icon(dark_taskbar: bool) -> Result<HICON> {
    let size: i32 = 32;
    let d2d_factory: ID2D1Factory =
        unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
    let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
        r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        ..Default::default()
    };
    let dc_target = unsafe { d2d_factory.CreateDCRenderTarget(&rt_props)? };
    let dib = DibSurface::new(size, size)?;
    let mask_dib = DibSurface::new(size, size)?;
    let r = RECT {
        left: 0,
        top: 0,
        right: size,
        bottom: size,
    };

    let fg = if dark_taskbar {
        D2D1_COLOR_F { r: 0.96, g: 0.96, b: 0.97, a: 1.0 }
    } else {
        D2D1_COLOR_F { r: 0.10, g: 0.10, b: 0.12, a: 1.0 }
    };
    let accent = if dark_taskbar {
        D2D1_COLOR_F { r: 0.38, g: 0.65, b: 0.98, a: 1.0 }
    } else {
        D2D1_COLOR_F { r: 0.15, g: 0.39, b: 0.92, a: 1.0 }
    };

    unsafe {
        let stroke_props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            ..Default::default()
        };
        let stroke = d2d_factory.CreateStrokeStyle(&stroke_props, None)?;
        dc_target.BindDC(dib.hdc, &r)?;
        dc_target.BeginDraw();
        dc_target.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
        let brush = dc_target.CreateSolidColorBrush(&accent, None)?;

        let lx = 10.5_f32;
        dc_target.DrawLine(D2D_POINT_2F { x: lx, y: 6.0 }, D2D_POINT_2F { x: lx, y: 26.0 }, &brush, 3.0, Some(&stroke));
        dc_target.DrawLine(D2D_POINT_2F { x: lx - 5.0, y: 20.5 }, D2D_POINT_2F { x: lx, y: 26.0 }, &brush, 3.0, Some(&stroke));
        dc_target.DrawLine(D2D_POINT_2F { x: lx + 5.0, y: 20.5 }, D2D_POINT_2F { x: lx, y: 26.0 }, &brush, 3.0, Some(&stroke));

        brush.SetColor(&fg);
        let rx = 21.5_f32;
        dc_target.DrawLine(D2D_POINT_2F { x: rx, y: 6.0 }, D2D_POINT_2F { x: rx, y: 26.0 }, &brush, 3.0, Some(&stroke));
        dc_target.DrawLine(D2D_POINT_2F { x: rx - 5.0, y: 11.5 }, D2D_POINT_2F { x: rx, y: 6.0 }, &brush, 3.0, Some(&stroke));
        dc_target.DrawLine(D2D_POINT_2F { x: rx + 5.0, y: 11.5 }, D2D_POINT_2F { x: rx, y: 6.0 }, &brush, 3.0, Some(&stroke));

        dc_target.EndDraw(None, None)?;

        let icon_info = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask_dib.hbmp,
            hbmColor: dib.hbmp,
        };
        CreateIconIndirect(&icon_info)
    }
}
