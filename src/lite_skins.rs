use crate::config::{Config, SkinKind};
use crate::lite_renderer::{
    LitePalette, LiteRenderer, Rgb, blend_over, composite_text_mask, draw_arrow, draw_bar,
    draw_line_aa, draw_vline, premul,
};
use crate::metrics::{HISTORY_LEN, Snapshot, format_bytes, format_speed_cfg};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION, DT_CENTER, DT_LEFT, DT_NOPREFIX, DT_RIGHT,
    DT_SINGLELINE, DT_VCENTER, DrawTextW, SelectObject, SetTextColor,
};
use windows::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow};

/// Exact logical size `(width_dip, height_dip)` matching `renderer.rs` for every skin.
pub fn skin_logical_size(cfg: &Config) -> (f32, f32) {
    let size_scale = (cfg.font_size / 11.5).clamp(0.85, 1.55);
    let dec_extra = if cfg.show_unit {
        match cfg.decimal_places { 0 => -4.0, 1 => 0.0, 2 => 7.0, _ => 14.0 }
    } else { -16.0 };
    let short_extra = if cfg.show_unit && cfg.short_unit { -14.0 } else { 0.0 };
    let net_w = ((60.0 + dec_extra + short_extra) * size_scale).max(40.0).ceil();
    let ind_w = if cfg.use_text_labels { 22.0 } else { 10.0 };
    let cpu = cfg.show_cpu;
    let ram = cfg.show_ram;

    match cfg.skin {
        SkinKind::CompactBar => {
            let mut w = 20.0 + ind_w + net_w + 10.0 + ind_w + net_w;
            if cpu { w += 17.0 + 56.0; }
            if ram { w += 17.0 + 56.0; }
            (w.ceil(), (cfg.font_size + 16.5).max(28.0).ceil())
        }
        SkinKind::MinimalNet => {
            let w = 18.0 + ind_w + net_w + 10.0 + ind_w + net_w;
            (w.ceil(), (cfg.font_size + 12.5).max(24.0).ceil())
        }
        SkinKind::DualRow => {
            let w = if cpu || ram {
                10.0 + ind_w + net_w + 19.0 + 56.0 + 10.0
            } else {
                10.0 + ind_w + net_w + 10.0
            };
            (w.ceil(), (cfg.font_size * 2.0 + 19.0).max(42.0).ceil())
        }
        SkinKind::NeumorphCard => (242.0, if cpu || ram { 68.0 } else { 44.0 }),
        SkinKind::ClayCard => (244.0, if cpu || ram { 70.0 } else { 46.0 }),
        SkinKind::GlassCard => (244.0, if cpu || ram { 66.0 } else { 44.0 }),
        SkinKind::SoftMint | SkinKind::BlossomRose | SkinKind::WarmSand | SkinKind::Starlight => {
            (248.0, if cpu || ram { 54.0 } else { 34.0 })
        }
        SkinKind::FluentBlue => (if cpu || ram { 268.0 } else { 150.0 }, 54.0),
        SkinKind::MetroTiles => {
            let mut w = 132.0;
            if cpu { w += 78.0; }
            if ram { w += 78.0; }
            (w, 60.0)
        }
        SkinKind::BlueprintHud => (226.0, if cpu || ram { 92.0 } else { 50.0 }),
        SkinKind::RadialGauges => {
            let mut w = 12.0 + 94.0 + 12.0;
            if cpu { w += 62.0; }
            if ram { w += 62.0; }
            (w, 82.0)
        }
        SkinKind::TelemetryGraph => (236.0, if cpu || ram { 92.0 } else { 72.0 }),
        SkinKind::VerticalCard => {
            let mut h = 24.0 + 41.0 + 24.0;
            if cpu { h += 22.0; }
            if ram { h += 22.0; }
            if cpu || ram { h += 8.0; }
            (184.0, h)
        }
        SkinKind::ClassicGrid => (218.0, if cpu || ram { 80.0 } else { 50.0 }),
    }
}

/// Alignment tags: 0 = left, 1 = center, 2 = right.
/// Font tags: 0 = regular value, 1 = micro label.
struct TextCmd {
    text: String,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    color: Rgb,
    align: u8,
    is_lbl: bool,
}

pub fn render_gdi_skin(
    r: &mut LiteRenderer,
    hwnd: HWND,
    pos_x: i32,
    pos_y: i32,
    cfg: &Config,
    snap: &Snapshot,
    hovered: bool,
    sys_dark: bool,
) {
    let down_s = format_speed_cfg(snap.down_bps, cfg);
    let up_s = format_speed_cfg(snap.up_bps, cfg);
    let cpu_r = snap.cpu_pct.round() as i32;
    let ram_r = snap.ram_pct.round() as i32;
    let dpi = r.dpi();

    let key = if cfg.skin == SkinKind::TelemetryGraph {
        None
    } else {
        Some(compute_skin_key(pos_x, pos_y, cfg, &down_s, &up_s, cpu_r, ram_r, snap, hovered, sys_dark, dpi))
    };
    if key.is_some() && r.last_key() == key {
        return;
    }

    r.sync_fonts_public(cfg);
    let s = dpi as f32 / 96.0;
    let (lw, lh) = skin_logical_size(cfg);
    let pw = (lw * s).ceil().max(1.0) as i32;
    let ph = (lh * s).ceil().max(1.0) as i32;

    let bg_key = compute_bg_key(cfg, hovered, sys_dark, dpi, pw, ph);
    let is_dark = match cfg.theme {
        crate::config::ThemeMode::Dark | crate::config::ThemeMode::NeumorphDark => true,
        crate::config::ThemeMode::Light
        | crate::config::ThemeMode::NeumorphLight
        | crate::config::ThemeMode::WarmSakura
        | crate::config::ThemeMode::SoftMint => false,
        crate::config::ThemeMode::System => sys_dark,
    };
    let p = LitePalette::resolve(cfg.theme, cfg.color_style, cfg.opacity, sys_dark);

    r.ensure_surfaces(pw, ph);

    // Rebuild static background cache ONLY when skin/theme/opacity/hover/size/DPI changes.
    // On normal 1-second live ticks we just memcpy the cached DIB (microseconds, zero D2D!).
    if r.bg_key() != bg_key {
        if let Some(bg_dib) = r.bg_cache_mut() {
            draw_skin_background(bg_dib.pixels_mut(), pw, ph, lw, lh, s, cfg, &p, is_dark, hovered);
        }
        r.set_bg_key(bg_key);
    }

    let (Some(dib), Some(bg_cache), mask_opt, f_val, f_lbl) = r.surfaces_and_fonts() else {
        return;
    };
    dib.pixels_mut().copy_from_slice(bg_cache.pixels());

    let px = dib.pixels_mut();
    let mut texts: Vec<TextCmd> = Vec::with_capacity(12);
    let ((s1, d1, c1), (s2, d2, c2)) = if cfg.swap_up_down {
        ((up_s.as_str(), false, p.up), (down_s.as_str(), true, p.down))
    } else {
        ((down_s.as_str(), true, p.down), (up_s.as_str(), false, p.up))
    };

    let push_t = |out: &mut Vec<TextCmd>, text: &str, x0: f32, y0: f32, x1: f32, y1: f32, color: Rgb, align: u8, is_lbl: bool| {
        out.push(TextCmd {
            text: text.to_string(),
            x0: (x0 * s).round() as i32,
            y0: (y0 * s).round() as i32,
            x1: (x1 * s).round() as i32,
            y1: (y1 * s).round() as i32,
            color,
            align,
            is_lbl,
        });
    };

    let draw_mark = |px: &mut [u32], out: &mut Vec<TextCmd>, x: f32, y0: f32, y1: f32, down: bool, col: Rgb| {
        if cfg.use_text_labels {
            push_t(out, if down { "DN" } else { "UP" }, x, y0, x + 22.0, y1, col, 0, true);
        } else {
            draw_arrow(px, pw, ph, (x + 4.0) * s, ((y0 + y1) * 0.5) * s, down, col, s);
        }
    };

    let ind_w = if cfg.use_text_labels { 22.0 } else { 10.0 };
    let size_scale = (cfg.font_size / 11.5).clamp(0.85, 1.55);
    let dec_extra = if cfg.show_unit {
        match cfg.decimal_places { 0 => -4.0, 1 => 0.0, 2 => 7.0, _ => 14.0 }
    } else { -16.0 };
    let short_extra = if cfg.show_unit && cfg.short_unit { -14.0 } else { 0.0 };
    let net_w = ((60.0 + dec_extra + short_extra) * size_scale).max(40.0).ceil();

    match cfg.skin {
        SkinKind::CompactBar => {
            let mut x = 10.0_f32;
            draw_mark(px, &mut texts, x, 0.0, lh, d1, c1);
            x += ind_w;
            push_t(&mut texts, s1, x, 0.0, x + net_w, lh, p.text, 2, false);
            x += net_w + 10.0;
            draw_mark(px, &mut texts, x, 0.0, lh, d2, c2);
            x += ind_w;
            push_t(&mut texts, s2, x, 0.0, x + net_w, lh, p.text, 2, false);
            x += net_w;
            if cfg.show_cpu {
                x += 8.0;
                draw_vline(px, pw, ph, (x * s) as i32, (6.5 * s) as i32, ((lh - 6.5) * s) as i32, p.divider);
                x += 9.0;
                push_t(&mut texts, "CPU", x, 0.0, x + 26.0, lh - 3.0, p.muted, 0, true);
                push_t(&mut texts, &format!("{cpu_r}%"), x + 24.0, 0.0, x + 56.0, lh - 3.0, p.metric_color(snap.cpu_pct), 2, false);
                draw_rounded_bar(px, pw, ph, x * s, (lh - 5.2) * s, 56.0 * s, (2.2 * s).max(2.0), snap.cpu_pct, p.track, p.bar_color(snap.cpu_pct));
                x += 56.0;
            }
            if cfg.show_ram {
                x += 8.0;
                draw_vline(px, pw, ph, (x * s) as i32, (6.5 * s) as i32, ((lh - 6.5) * s) as i32, p.divider);
                x += 9.0;
                push_t(&mut texts, "RAM", x, 0.0, x + 26.0, lh - 3.0, p.muted, 0, true);
                push_t(&mut texts, &format!("{ram_r}%"), x + 24.0, 0.0, x + 56.0, lh - 3.0, p.metric_color(snap.ram_pct), 2, false);
                draw_rounded_bar(px, pw, ph, x * s, (lh - 5.2) * s, 56.0 * s, (2.2 * s).max(2.0), snap.ram_pct, p.track, p.bar_color(snap.ram_pct));
            }
        }
        SkinKind::MinimalNet => {
            let mut x = 9.0_f32;
            draw_mark(px, &mut texts, x, 0.0, lh, d1, c1);
            x += ind_w;
            push_t(&mut texts, s1, x, 0.0, x + net_w, lh, p.text, 2, false);
            x += net_w + 10.0;
            draw_mark(px, &mut texts, x, 0.0, lh, d2, c2);
            x += ind_w;
            push_t(&mut texts, s2, x, 0.0, x + net_w, lh, p.text, 2, false);
        }
        SkinKind::DualRow => {
            let top_y = 3.0;
            let row_h = (lh - 6.0) * 0.5;
            let bot_y = top_y + row_h;
            draw_mark(px, &mut texts, 10.0, top_y, top_y + row_h, d1, c1);
            push_t(&mut texts, s1, 10.0 + ind_w, top_y, 10.0 + ind_w + net_w, top_y + row_h, p.text, 2, false);
            draw_mark(px, &mut texts, 10.0, bot_y, bot_y + row_h, d2, c2);
            push_t(&mut texts, s2, 10.0 + ind_w, bot_y, 10.0 + ind_w + net_w, bot_y + row_h, p.text, 2, false);
            if cfg.show_cpu || cfg.show_ram {
                let dx = 10.0 + ind_w + net_w + 9.0;
                draw_vline(px, pw, ph, (dx * s) as i32, (7.0 * s) as i32, ((lh - 7.0) * s) as i32, p.divider);
                let sx = dx + 10.0;
                let emit = |px: &mut [u32], out: &mut Vec<TextCmd>, y: f32, lbl: &str, pct: f32, rp: i32| {
                    push_t(out, lbl, sx, y, sx + 26.0, y + row_h - 2.0, p.muted, 0, true);
                    push_t(out, &format!("{rp}%"), sx + 24.0, y, sx + 56.0, y + row_h - 2.0, p.metric_color(pct), 2, false);
                    draw_rounded_bar(px, pw, ph, sx * s, (y + row_h - 3.0) * s, 56.0 * s, (2.0 * s).max(2.0), pct, p.track, p.bar_color(pct));
                };
                if cfg.show_cpu && cfg.show_ram {
                    emit(px, &mut texts, top_y, "CPU", snap.cpu_pct, cpu_r);
                    emit(px, &mut texts, bot_y, "RAM", snap.ram_pct, ram_r);
                } else if cfg.show_cpu {
                    emit(px, &mut texts, (lh - row_h) * 0.5, "CPU", snap.cpu_pct, cpu_r);
                } else {
                    emit(px, &mut texts, (lh - row_h) * 0.5, "RAM", snap.ram_pct, ram_r);
                }
            }
        }
        SkinKind::SoftMint | SkinKind::BlossomRose | SkinKind::WarmSand | SkinKind::Starlight => {
            let (ink, muted) = match cfg.skin {
                SkinKind::SoftMint => (Rgb::hex(0x14532D, 255), Rgb::hex(0x15803D, 210)),
                SkinKind::BlossomRose => (Rgb::hex(0x831843, 255), Rgb::hex(0xBE185D, 200)),
                SkinKind::WarmSand => (Rgb::hex(0x5C3A21, 255), Rgb::hex(0x9A6B4C, 220)),
                _ => (Rgb::hex(0xF1F5F9, 255), Rgb::hex(0xCBD5E1, 210)),
            };
            let has_stats = cfg.show_cpu || cfg.show_ram;
            let (l1, l2) = match (cfg.swap_up_down, cfg.use_text_labels) {
                (true, true) => ("UP", "DN"),
                (false, true) => ("DN", "UP"),
                (true, false) => ("↑", "↓"),
                (false, false) => ("↓", "↑"),
            };
            let lbl_w = if cfg.use_text_labels { 22.0 } else { 11.0 };
            let col_w = (lw - 46.0) * 0.5;
            let top_y = if has_stats { 7.0 } else { (lh - 20.0) * 0.5 };
            let bot_y = top_y + 20.0;
            push_t(&mut texts, l1, 11.0, top_y, 11.0 + lbl_w, bot_y, muted, 0, true);
            push_t(&mut texts, s1, 10.0 + lbl_w, top_y, 11.0 + col_w, bot_y, ink, 0, false);
            push_t(&mut texts, l2, 14.0 + col_w, top_y, 14.0 + col_w + lbl_w, bot_y, muted, 0, true);
            push_t(&mut texts, s2, 13.0 + col_w + lbl_w, top_y, lw - 30.0, bot_y, ink, 0, false);
            if cfg.show_cpu {
                push_t(&mut texts, "CPU", 11.0, 27.0, 38.0, 47.0, muted, 0, true);
                push_t(&mut texts, &format!("{cpu_r}%"), 36.0, 27.0, 11.0 + col_w, 47.0, ink, 0, false);
            }
            if cfg.show_ram {
                let rx = if cfg.show_cpu { 14.0 + col_w } else { 11.0 };
                push_t(&mut texts, "RAM", rx, 27.0, rx + 27.0, 47.0, muted, 0, true);
                push_t(&mut texts, &format!("{ram_r}%"), rx + 25.0, 27.0, lw - 30.0, 47.0, ink, 0, false);
            }
        }
        SkinKind::NeumorphCard => {
            let has_stats = cfg.show_cpu || cfg.show_ram;
            let cy = if has_stats { 20.5 } else { lh * 0.5 };
            let mid = lw * 0.5;
            let ink = if is_dark { Rgb::hex(0xE2E8F0, 255) } else { Rgb::hex(0x1E293B, 255) };
            let muted = if is_dark { Rgb::hex(0x8A97AB, 255) } else { Rgb::hex(0x64748B, 255) };
            let track = if is_dark { Rgb::hex(0x0F1116, 150) } else { Rgb::hex(0xB8C2D1, 130) };
            draw_arrow(px, pw, ph, 23.0 * s, cy * s, d1, c1, s);
            push_t(&mut texts, s1, 38.0, cy - 12.5, mid - 6.0, cy + 12.5, ink, 0, false);
            draw_arrow(px, pw, ph, (mid + 16.0) * s, cy * s, d2, c2, s);
            push_t(&mut texts, s2, mid + 31.0, cy - 12.5, lw - 11.0, cy + 12.5, ink, 0, false);
            if cfg.show_cpu {
                let ww = if cfg.show_ram { mid - 16.0 } else { lw - 22.0 };
                push_t(&mut texts, "CPU", 20.0, 39.0, 48.0, 59.0, muted, 0, true);
                push_t(&mut texts, &format!("{cpu_r}%"), 11.0 + ww - 36.0, 39.0, 11.0 + ww - 9.0, 59.0, p.metric_color(snap.cpu_pct), 2, true);
                draw_rounded_bar(px, pw, ph, 46.0 * s, 47.0 * s, (ww - 72.0).max(12.0) * s, 4.0 * s, snap.cpu_pct, track, p.bar_color(snap.cpu_pct));
            }
            if cfg.show_ram {
                let wx = if cfg.show_cpu { mid + 5.0 } else { 11.0 };
                let ww = if cfg.show_cpu { mid - 16.0 } else { lw - 22.0 };
                push_t(&mut texts, "RAM", wx + 9.0, 39.0, wx + 37.0, 59.0, muted, 0, true);
                push_t(&mut texts, &format!("{ram_r}%"), wx + ww - 36.0, 39.0, wx + ww - 9.0, 59.0, p.metric_color(snap.ram_pct), 2, true);
                draw_rounded_bar(px, pw, ph, (wx + 35.0) * s, 47.0 * s, (ww - 72.0).max(12.0) * s, 4.0 * s, snap.ram_pct, track, p.bar_color(snap.ram_pct));
            }
        }
        SkinKind::ClayCard => {
            let has_stats = cfg.show_cpu || cfg.show_ram;
            let cy = if has_stats { 21.0 } else { (lh - 1.5) * 0.5 };
            let mid = lw * 0.5;
            let ink = if is_dark { Rgb::hex(0xF1F5F9, 255) } else { Rgb::hex(0x142238, 255) };
            let muted = if is_dark { Rgb::hex(0x94A3B8, 235) } else { Rgb::hex(0x536A89, 235) };
            draw_mark(px, &mut texts, 13.0, cy - 12.0, cy + 12.0, d1, c1);
            push_t(&mut texts, s1, 14.0 + ind_w, cy - 12.0, mid - 2.0, cy + 12.0, ink, 0, false);
            draw_mark(px, &mut texts, mid + 6.0, cy - 12.0, cy + 12.0, d2, c2);
            push_t(&mut texts, s2, mid + 7.0 + ind_w, cy - 12.0, lw - 13.0, cy + 12.0, ink, 0, false);
            if cfg.show_cpu {
                let w = if cfg.show_ram { mid - 16.0 } else { lw - 24.0 };
                push_t(&mut texts, "CPU", 22.0, 38.0, 51.0, 60.0, muted, 0, true);
                push_t(&mut texts, &format!("{cpu_r}%"), 11.0 + w - 42.0, 38.0, 11.0 + w - 10.0, 60.0, if snap.cpu_pct >= 90.0 { p.crit } else if snap.cpu_pct >= 75.0 { p.warn } else { ink }, 2, false);
            }
            if cfg.show_ram {
                let x = if cfg.show_cpu { mid + 4.0 } else { 11.0 };
                let w = if cfg.show_cpu { mid - 17.0 } else { lw - 24.0 };
                push_t(&mut texts, "RAM", x + 11.0, 38.0, x + 40.0, 60.0, muted, 0, true);
                push_t(&mut texts, &format!("{ram_r}%"), x + w - 42.0, 38.0, x + w - 10.0, 60.0, if snap.ram_pct >= 90.0 { p.crit } else if snap.ram_pct >= 75.0 { p.warn } else { ink }, 2, false);
            }
        }
        SkinKind::GlassCard => {
            let has_stats = cfg.show_cpu || cfg.show_ram;
            let cy = if has_stats { 20.0 } else { lh * 0.5 };
            let mid = lw * 0.5;
            let ink = if is_dark { Rgb::hex(0xF8FAFC, 255) } else { Rgb::hex(0x0F172A, 255) };
            let muted = if is_dark { Rgb::hex(0xCBD5E1, 210) } else { Rgb::hex(0x475569, 220) };
            draw_mark(px, &mut texts, 12.0, cy - 12.0, cy + 12.0, d1, c1);
            push_t(&mut texts, s1, 13.0 + ind_w, cy - 12.0, mid - 4.0, cy + 12.0, ink, 0, false);
            draw_mark(px, &mut texts, mid + 6.0, cy - 12.0, cy + 12.0, d2, c2);
            push_t(&mut texts, s2, mid + 7.0 + ind_w, cy - 12.0, lw - 11.0, cy + 12.0, ink, 0, false);
            if cfg.show_cpu {
                let w = if cfg.show_ram { mid - 15.0 } else { lw - 22.0 };
                push_t(&mut texts, "CPU", 19.0, 37.0, 47.0, 55.0, muted, 0, true);
                push_t(&mut texts, &format!("{cpu_r}%"), 11.0 + w - 34.0, 37.0, 11.0 + w - 7.0, 55.0, p.metric_color(snap.cpu_pct), 2, true);
                draw_rounded_bar(px, pw, ph, 19.0 * s, 53.5 * s, (w - 16.0) * s, (2.0 * s).max(2.0), snap.cpu_pct, p.track, p.bar_color(snap.cpu_pct));
            }
            if cfg.show_ram {
                let x = if cfg.show_cpu { mid + 4.0 } else { 11.0 };
                let w = if cfg.show_cpu { mid - 15.0 } else { lw - 22.0 };
                push_t(&mut texts, "RAM", x + 8.0, 37.0, x + 36.0, 55.0, muted, 0, true);
                push_t(&mut texts, &format!("{ram_r}%"), x + w - 34.0, 37.0, x + w - 7.0, 55.0, p.metric_color(snap.ram_pct), 2, true);
                draw_rounded_bar(px, pw, ph, (x + 8.0) * s, 53.5 * s, (w - 16.0) * s, (2.0 * s).max(2.0), snap.ram_pct, p.track, p.bar_color(snap.ram_pct));
            }
        }
        SkinKind::FluentBlue => {
            let white = Rgb::hex(0xFFFFFF, 248);
            let dim = Rgb::hex(0xBFDBFE, 220);
            draw_mark(px, &mut texts, 12.0, 6.0, 29.0, false, Rgb::hex(0x6EE7B7, 255));
            push_t(&mut texts, &up_s, 12.0 + ind_w, 6.0, 108.0, 29.0, white, 2, false);
            draw_mark(px, &mut texts, 12.0, 25.0, 48.0, true, Rgb::hex(0x93C5FD, 255));
            push_t(&mut texts, &down_s, 12.0 + ind_w, 25.0, 108.0, 48.0, white, 2, false);
            if cfg.show_cpu || cfg.show_ram {
                let sx = 160.0;
                if cfg.show_cpu && cfg.show_ram {
                    draw_cpu_icon(px, pw, ph, sx * s, 11.5 * s, 11.5 * s, dim);
                    push_t(&mut texts, "CPU", sx + 16.0, 7.0, sx + 48.0, 27.0, dim, 0, true);
                    push_t(&mut texts, &format!("{cpu_r}%"), sx + 48.0, 6.0, lw - 12.0, 28.0, white, 2, false);
                    draw_ram_icon(px, pw, ph, sx * s, 31.0 * s, 11.5 * s, dim);
                    push_t(&mut texts, "RAM", sx + 16.0, 26.0, sx + 48.0, 46.0, dim, 0, true);
                    push_t(&mut texts, &format!("{ram_r}%"), sx + 48.0, 25.0, lw - 12.0, 47.0, white, 2, false);
                } else {
                    let (lbl, rp) = if cfg.show_cpu { ("CPU", cpu_r) } else { ("RAM", ram_r) };
                    if cfg.show_cpu { draw_cpu_icon(px, pw, ph, sx * s, 21.0 * s, 12.0 * s, dim); }
                    else { draw_ram_icon(px, pw, ph, sx * s, 21.0 * s, 12.0 * s, dim); }
                    push_t(&mut texts, lbl, sx + 18.0, 12.0, sx + 54.0, 42.0, dim, 0, true);
                    push_t(&mut texts, &format!("{rp}%"), sx + 48.0, 12.0, lw - 12.0, 42.0, white, 2, false);
                }
            }
        }
        SkinKind::MetroTiles => {
            let white = Rgb::hex(0xF8FAFC, 255);
            let muted = Rgb::hex(0xCBD5E1, 220);
            let mut tx = 132.0;
            if cfg.show_cpu {
                let col = if snap.cpu_pct >= 90.0 { Rgb::hex(0xE11D48, 245) } else if snap.cpu_pct >= 75.0 { Rgb::hex(0xD97706, 245) } else { Rgb::hex(0x2563EB, 245) };
                let x1 = if !cfg.show_ram { lw - 0.5 } else { tx + 78.0 };
                fill_block_right_round(px, pw, ph, tx * s, 0.5 * s, x1 * s, (lh - 0.5) * s, if !cfg.show_ram { 6.0 * s } else { 0.0 }, col);
                push_t(&mut texts, "CPU", tx, 9.0, tx + 78.0, 24.0, muted, 1, true);
                push_t(&mut texts, &format!("{cpu_r}%"), tx, 22.0, tx + 78.0, 50.0, white, 1, false);
                tx += 78.0;
            }
            if cfg.show_ram {
                let col = if snap.ram_pct >= 90.0 { Rgb::hex(0xE11D48, 245) } else if snap.ram_pct >= 75.0 { Rgb::hex(0xD97706, 245) } else { Rgb::hex(0x16A34A, 245) };
                fill_block_right_round(px, pw, ph, tx * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, 6.0 * s, col);
                push_t(&mut texts, "RAM", tx, 9.0, tx + 78.0, 24.0, muted, 1, true);
                push_t(&mut texts, &format!("{ram_r}%"), tx, 22.0, tx + 78.0, 50.0, white, 1, false);
            }
            draw_mark(px, &mut texts, 12.0, 7.0, 31.0, false, Rgb::hex(0x34D399, 255));
            push_t(&mut texts, &up_s, 12.0 + ind_w, 7.0, 122.0, 31.0, white, 2, false);
            draw_mark(px, &mut texts, 12.0, 29.0, 53.0, true, Rgb::hex(0x60A5FA, 255));
            push_t(&mut texts, &down_s, 12.0 + ind_w, 29.0, 122.0, 53.0, white, 2, false);
        }
        SkinKind::BlueprintHud => {
            let cyan = Rgb::hex(0x22D3EE, 225);
            let white = Rgb::hex(0xF1F5F9, 255);
            let muted = Rgb::hex(0x94A3B8, 230);
            let mid = lw * 0.5;
            push_t(&mut texts, &truncate(&snap.active_adapter, 22), 11.0, 4.0, lw - 64.0, 19.0, muted, 0, true);
            push_t(&mut texts, &format_bytes(snap.session_rx.saturating_add(snap.session_tx)), lw - 64.0, 4.0, lw - 11.0, 19.0, cyan, 2, true);
            draw_mark(px, &mut texts, 11.0, 23.0, 46.0, true, Rgb::hex(0x38BDF8, 255));
            push_t(&mut texts, &down_s, 12.0 + ind_w, 23.0, mid - 6.0, 46.0, white, 0, false);
            draw_mark(px, &mut texts, mid + 8.0, 23.0, 46.0, false, Rgb::hex(0x34D399, 255));
            push_t(&mut texts, &up_s, mid + 9.0 + ind_w, 23.0, lw - 10.0, 46.0, white, 0, false);
            if cfg.show_cpu {
                let cx1 = if cfg.show_ram { mid - 8.0 } else { lw - 11.0 };
                let col = if snap.cpu_pct >= 90.0 { Rgb::hex(0xF43F5E, 255) } else if snap.cpu_pct >= 75.0 { Rgb::hex(0xF59E0B, 255) } else { cyan };
                draw_cpu_icon(px, pw, ph, 11.0 * s, 57.0 * s, 14.0 * s, col);
                push_t(&mut texts, "CPU", 30.0, 54.0, 62.0, 66.0, muted, 0, true);
                push_t(&mut texts, &format!("{cpu_r}%"), 60.0, 54.0, cx1, 68.0, white, 2, false);
                draw_seg_bar(px, pw, ph, 30.0 * s, 71.0 * s, (cx1 - 30.0) * s, 4.0 * s, snap.cpu_pct, col);
            }
            if cfg.show_ram {
                let rx0 = if cfg.show_cpu { mid + 9.0 } else { 11.0 };
                let rx1 = lw - 11.0;
                let col = if snap.ram_pct >= 90.0 { Rgb::hex(0xF43F5E, 255) } else if snap.ram_pct >= 75.0 { Rgb::hex(0xF59E0B, 255) } else { Rgb::hex(0x34D399, 235) };
                draw_ram_icon(px, pw, ph, rx0 * s, 57.0 * s, 14.0 * s, col);
                push_t(&mut texts, "RAM", rx0 + 19.0, 54.0, rx0 + 51.0, 66.0, muted, 0, true);
                push_t(&mut texts, &format!("{ram_r}%"), rx0 + 48.0, 54.0, rx1, 68.0, white, 2, false);
                draw_seg_bar(px, pw, ph, (rx0 + 19.0) * s, 71.0 * s, (rx1 - rx0 - 19.0) * s, 4.0 * s, snap.ram_pct, col);
            }
        }
        SkinKind::RadialGauges => {
            let mut gx = 12.0_f32;
            let cy = lh * 0.5 - 3.0;
            if cfg.show_cpu {
                let col = if snap.cpu_pct >= 90.0 { p.crit } else if snap.cpu_pct >= 75.0 { p.warn } else { p.down };
                stroke_ellipse_aa(px, pw, ph, (gx + 25.0) * s, cy * s, 22.0 * s, 22.0 * s, p.track, 3.2 * s);
                stroke_arc_aa(px, pw, ph, (gx + 25.0) * s, cy * s, 22.0 * s, -std::f32::consts::FRAC_PI_2, (snap.cpu_pct / 100.0).clamp(0.01, 0.999) * std::f32::consts::TAU, col, 3.2 * s);
                push_t(&mut texts, &format!("{cpu_r}%"), gx + 3.0, cy - 8.0, gx + 47.0, cy + 8.0, p.text, 1, true);
                push_t(&mut texts, "CPU", gx + 1.0, cy + 25.0, gx + 49.0, cy + 38.0, p.muted, 1, true);
                gx += 62.0;
            }
            if cfg.show_ram {
                let col = if snap.ram_pct >= 90.0 { p.crit } else if snap.ram_pct >= 75.0 { p.warn } else { p.up };
                stroke_ellipse_aa(px, pw, ph, (gx + 25.0) * s, cy * s, 22.0 * s, 22.0 * s, p.track, 3.2 * s);
                stroke_arc_aa(px, pw, ph, (gx + 25.0) * s, cy * s, 22.0 * s, -std::f32::consts::FRAC_PI_2, (snap.ram_pct / 100.0).clamp(0.01, 0.999) * std::f32::consts::TAU, col, 3.2 * s);
                push_t(&mut texts, &format!("{ram_r}%"), gx + 3.0, cy - 8.0, gx + 47.0, cy + 8.0, p.text, 1, true);
                push_t(&mut texts, "RAM", gx + 1.0, cy + 25.0, gx + 49.0, cy + 38.0, p.muted, 1, true);
                gx += 62.0;
            }
            let nx = gx + 3.0;
            draw_mark(px, &mut texts, nx, 9.0, 33.0, true, p.down);
            push_t(&mut texts, &down_s, nx + ind_w, 9.0, nx + 98.0, 33.0, p.text, 0, false);
            draw_mark(px, &mut texts, nx, 29.0, 53.0, false, p.up);
            push_t(&mut texts, &up_s, nx + ind_w, 29.0, nx + 98.0, 53.0, p.text, 0, false);
            push_t(&mut texts, &format!("Σ {}", format_bytes(snap.session_rx.saturating_add(snap.session_tx))), nx, 54.0, nx + 98.0, 72.0, p.muted, 0, true);
        }
        SkinKind::TelemetryGraph => {
            let pad = 10.0;
            let peak = snap.peak_bps();
            draw_mark(px, &mut texts, pad, 3.0, 22.0, true, p.down);
            push_t(&mut texts, &down_s, pad + ind_w, 3.0, lw * 0.5, 22.0, p.text, 0, false);
            draw_mark(px, &mut texts, lw * 0.5 + 2.0, 3.0, 22.0, false, p.up);
            push_t(&mut texts, &up_s, lw * 0.5 + 2.0 + ind_w, 3.0, lw - pad, 22.0, p.text, 0, false);

            let g_left = pad;
            let g_right = lw - pad;
            let g_top = 26.0;
            let has_footer = cfg.show_cpu || cfg.show_ram;
            let g_bot = if has_footer { lh - 24.0 } else { lh - 8.0 };
            draw_sparkline_px(px, pw, ph, snap, peak, g_left * s, (g_top + 1.0) * s, g_right * s, g_bot * s, true, p.down, Rgb { a: 40, ..p.down }, s);
            draw_sparkline_px(px, pw, ph, snap, peak, g_left * s, (g_top + 1.0) * s, g_right * s, g_bot * s, false, p.up, Rgb { a: 0, ..p.up }, s);
            push_t(&mut texts, &format_speed_cfg(peak, cfg), g_right - 72.0, g_top + 1.0, g_right - 2.0, g_top + 13.0, p.muted, 2, true);

            if has_footer {
                let mut f = String::new();
                if cfg.show_cpu { f.push_str(&format!("CPU {cpu_r}%")); }
                if cfg.show_cpu && cfg.show_ram { f.push_str("  ·  "); }
                if cfg.show_ram { f.push_str(&format!("RAM {ram_r}% ({:.1}/{:.0} GB)", snap.ram_used_gb, snap.ram_total_gb)); }
                push_t(&mut texts, &f, pad, lh - 20.0, lw - pad, lh - 1.0, p.muted, 0, true);
            }
        }
        SkinKind::VerticalCard | SkinKind::ClassicGrid => {
            // Clean card readout fallback
            push_t(&mut texts, &truncate(&snap.active_adapter, 18), 10.0, 2.0, lw - 10.0, 20.0, p.muted, 0, true);
            draw_mark(px, &mut texts, 10.0, 24.0, 42.0, true, p.down);
            push_t(&mut texts, &down_s, 10.0 + ind_w, 24.0, lw - 10.0, 42.0, p.text, 2, false);
            draw_mark(px, &mut texts, 10.0, 42.0, 60.0, false, p.up);
            push_t(&mut texts, &up_s, 10.0 + ind_w, 42.0, lw - 10.0, 60.0, p.text, 2, false);
        }
    }

    // Composite all crisp GDI ClearType text onto DIB using cached black-mask surface
    if let Some(mask) = mask_opt {
        mask.pixels_mut().fill(0);
        unsafe {
            let prev = SelectObject(mask.hdc, f_val.into());
            SetTextColor(mask.hdc, COLORREF(0x00FFFFFF));
            for tc in &texts {
                let _ = SelectObject(mask.hdc, if tc.is_lbl { f_lbl } else { f_val }.into());
                let mut wide: Vec<u16> = tc.text.encode_utf16().collect();
                let mut rc = RECT { left: tc.x0, top: tc.y0, right: tc.x1, bottom: tc.y1 };
                let align = match tc.align {
                    1 => DT_CENTER,
                    2 => DT_RIGHT,
                    _ => DT_LEFT,
                };
                DrawTextW(mask.hdc, &mut wide, &mut rc, DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | align);
                composite_text_mask(px, mask.pixels_mut(), pw, tc.x0, tc.y0, tc.x1, tc.y1, tc.color);
                for yy in tc.y0.max(0)..tc.y1.min(ph) {
                    let row = (yy * pw) as usize;
                    for xx in tc.x0.max(0)..tc.x1.min(pw) {
                        mask.pixels_mut()[row + xx as usize] = 0;
                    }
                }
            }
            let _ = SelectObject(mask.hdc, prev);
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
    r.set_last_key(key);
}

#[allow(clippy::too_many_arguments)]
fn draw_skin_background(
    px: &mut [u32],
    pw: i32,
    ph: i32,
    lw: f32,
    lh: f32,
    s: f32,
    cfg: &Config,
    p: &LitePalette,
    is_dark: bool,
    hovered: bool,
) {
    px.fill(0);
    let bg = if hovered { p.bg_hover } else { p.bg };
    let r6 = 6.0 * s;
    let has_stats = cfg.show_cpu || cfg.show_ram;
    let ay = if has_stats { 1.0 } else { lh / 54.0 };

    match cfg.skin {
        SkinKind::CompactBar | SkinKind::MinimalNet | SkinKind::DualRow | SkinKind::RadialGauges | SkinKind::VerticalCard | SkinKind::ClassicGrid => {
            fill_rr_grad(px, pw, ph, 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r6, bg, bg, false);
            stroke_rr(px, pw, ph, 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r6, p.border, 1.0 * s.max(1.0));
            if cfg.skin == SkinKind::RadialGauges && has_stats {
                let mut gx = 12.0;
                if cfg.show_cpu { gx += 62.0; }
                if cfg.show_ram { gx += 62.0; }
                draw_vline(px, pw, ph, ((gx - 5.0) * s) as i32, (12.0 * s) as i32, ((lh - 12.0) * s) as i32, p.divider);
            }
        }
        SkinKind::SoftMint => {
            fill_rr_grad(px, pw, ph, 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r6, Rgb::hex(0xF8FEF4, bg.a.max(242)), Rgb::hex(0xE8F9DF, bg.a.max(242)), true);
            stroke_rr(px, pw, ph, 2.2 * s, 2.2 * s, (lw - 2.2) * s, (lh - 2.2) * s, r6 - s, Rgb::hex(0x86EFAC, 140), 1.8 * s);
            fill_ellipse_aa(px, pw, ph, (lw - 18.0) * s, (18.0 * ay) * s, 28.0 * s, 22.0 * ay.max(0.72) * s, Rgb::hex(0x4ADE80, 62), 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r6);
            fill_ellipse_rot_aa(px, pw, ph, (lw - 28.0) * s, (32.0 * ay) * s, 18.0 * ay.max(0.75) * s, 8.5 * ay.max(0.75) * s, -0.65, Rgb::hex(0x22C55E, 108));
            fill_ellipse_rot_aa(px, pw, ph, (lw - 12.0) * s, (22.0 * ay) * s, 15.0 * ay.max(0.75) * s, 7.0 * ay.max(0.75) * s, -1.25, Rgb::hex(0x16A34A, 90));
            if has_stats {
                fill_ellipse_rot_aa(px, pw, ph, (lw - 15.0) * s, 40.0 * s, 14.0 * s, 6.0 * s, -0.2, Rgb::hex(0x86EFAC, 140));
            }
            stroke_rr(px, pw, ph, 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r6, Rgb::hex(0x52B757, 215), 1.4 * s);
        }
        SkinKind::BlossomRose => {
            fill_rr_grad(px, pw, ph, 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r6, Rgb::hex(0xFFF8FB, bg.a.max(242)), Rgb::hex(0xFDE7F0, bg.a.max(242)), true);
            stroke_rr(px, pw, ph, 2.2 * s, 2.2 * s, (lw - 2.2) * s, (lh - 2.2) * s, r6 - s, Rgb::hex(0xF9A8D4, 140), 1.8 * s);
            draw_blossom(px, pw, ph, (lw - 18.0) * s, (if has_stats { 18.0 } else { lh * 0.5 }) * s, (if has_stats { 11.0 } else { 8.5 }) * s, Rgb::hex(0xF472B6, 132), Rgb::hex(0xFDF2F8, 230));
            if has_stats {
                draw_blossom(px, pw, ph, (lw - 34.0) * s, 38.0 * s, 8.0 * s, Rgb::hex(0xFB7185, 102), Rgb::hex(0xFFF1F2, 220));
                draw_blossom(px, pw, ph, (lw - 8.0) * s, 42.0 * s, 6.0 * s, Rgb::hex(0xEC4899, 96), Rgb::hex(0xFDF2F8, 215));
            } else {
                draw_blossom(px, pw, ph, (lw - 35.0) * s, (lh * 0.62) * s, 5.5 * s, Rgb::hex(0xFB7185, 102), Rgb::hex(0xFFF1F2, 215));
            }
            stroke_rr(px, pw, ph, 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r6, Rgb::hex(0xF472B6, 215), 1.4 * s);
        }
        SkinKind::WarmSand => {
            fill_rr_grad(px, pw, ph, 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r6, Rgb::hex(0xFEF7EE, bg.a.max(242)), Rgb::hex(0xF4DDC5, bg.a.max(242)), true);
            draw_line_aa(px, pw, ph, (lw - 58.0) * s, 0.0, (lw - 6.0) * s, (26.0 * ay.max(0.75)) * s, 1.8 * s, Rgb::hex(0xB07D62, 90));
            draw_blossom(px, pw, ph, (lw - 28.0) * s, (14.0 * ay.max(0.85)) * s, (if has_stats { 8.5 } else { 7.0 }) * s, Rgb::hex(0xF4A28C, 165), Rgb::hex(0xFFF8F0, 232));
            draw_blossom(px, pw, ph, (lw - 12.0) * s, (24.0 * ay.max(0.82)) * s, (if has_stats { 6.5 } else { 5.2 }) * s, Rgb::hex(0xE88D72, 140), Rgb::hex(0xFFF8F0, 232));
            if has_stats {
                fill_ellipse_rot_aa(px, pw, ph, (lw - 42.0) * s, 38.0 * s, 5.5 * s, 2.5 * s, 0.5, Rgb::hex(0xFFF8F0, 225));
                fill_ellipse_rot_aa(px, pw, ph, (lw - 18.0) * s, 44.0 * s, 4.5 * s, 2.0 * s, -0.4, Rgb::hex(0xFFF8F0, 225));
            } else {
                fill_ellipse_rot_aa(px, pw, ph, (lw - 42.0) * s, 24.0 * s, 4.5 * s, 2.0 * s, 0.5, Rgb::hex(0xFFF8F0, 225));
            }
            stroke_rr(px, pw, ph, 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r6, Rgb::hex(0xD4A373, 185), 1.0 * s);
        }
        SkinKind::Starlight => {
            fill_rr_grad(px, pw, ph, 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r6, Rgb::hex(0x2B3149, bg.a.max(242)), Rgb::hex(0x1D2133, bg.a.max(242)), true);
            let moon_y = if has_stats { 18.0 } else { lh * 0.5 };
            let moon_r = if has_stats { 9.0 } else { 7.2 };
            fill_ellipse_aa(px, pw, ph, (lw - 22.0) * s, moon_y * s, moon_r * s, moon_r * s, Rgb::hex(0xFDE047, 225), 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r6);
            fill_ellipse_aa(px, pw, ph, (lw - 18.0 - (1.0 - moon_r / 9.0) * 1.5) * s, (moon_y - 2.2) * s, moon_r * 0.91 * s, moon_r * 0.91 * s, Rgb::hex(0x23283D, 255), 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r6);
            if has_stats {
                fill_ellipse_aa(px, pw, ph, (lw - 36.0) * s, 39.0 * s, 6.0 * s, 6.0 * s, Rgb::hex(0xF59E0B, 170), 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r6);
                stroke_ellipse_aa(px, pw, ph, (lw - 36.0) * s, 39.0 * s, 11.0 * s, 2.8 * s, Rgb::hex(0xFDE68A, 140), 1.1 * s);
                for (sx, sy, sr) in [(lw - 48.0, 12.0, 1.4), (lw - 12.0, 38.0, 1.3), (lw - 64.0, 42.0, 1.1), (lw - 88.0, 10.0, 1.1), (lw - 14.0, 28.0, 0.9)] {
                    fill_ellipse_aa(px, pw, ph, sx * s, sy * s, sr * s, sr * s, Rgb::hex(0xFEF08A, 200), 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r6);
                }
            } else {
                for (sx, sy, sr) in [(lw - 42.0, 11.0, 1.3), (lw - 52.0, 22.0, 1.0), (lw - 8.0, 25.0, 0.9)] {
                    fill_ellipse_aa(px, pw, ph, sx * s, sy * s, sr * s, sr * s, Rgb::hex(0xFEF08A, 200), 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r6);
                }
            }
            stroke_rr(px, pw, ph, 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r6, Rgb::hex(0x94A3B8, 92), 1.0 * s);
        }
        SkinKind::NeumorphCard => {
            let (surf, hi, lo, alt) = if is_dark {
                (Rgb::hex(0x1E222A, 245), Rgb::hex(0x2D333F, 240), Rgb::hex(0x0F1116, 225), Rgb::hex(0x171A21, 240))
            } else {
                (Rgb::hex(0xE6EBF2, 248), Rgb::hex(0xFFFFFF, 235), Rgb::hex(0xB8C2D1, 185), Rgb::hex(0xDDE3EC, 242))
            };
            let r = 12.0 * s;
            fill_rr_grad(px, pw, ph, 0.0, 0.0, (lw - 2.0) * s, (lh - 2.0) * s, r, hi, hi, false);
            fill_rr_grad(px, pw, ph, 2.0 * s, 2.0 * s, lw * s, lh * s, r, lo, lo, false);
            fill_rr_grad(px, pw, ph, 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r, surf, surf, false);
            stroke_rr(px, pw, ph, 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r, Rgb { a: if is_dark { 115 } else { 190 }, ..hi }, 1.0 * s);
            let cy = if has_stats { 20.5 } else { lh * 0.5 };
            let mid = lw * 0.5;
            for cx in [23.0_f32, mid + 16.0] {
                fill_ellipse_aa(px, pw, ph, (cx - 1.2) * s, (cy - 1.2) * s, 10.5 * s, 10.5 * s, Rgb { a: 200, ..hi }, 0.0, 0.0, lw * s, lh * s, r);
                fill_ellipse_aa(px, pw, ph, (cx + 1.4) * s, (cy + 1.4) * s, 10.5 * s, 10.5 * s, Rgb { a: 185, ..lo }, 0.0, 0.0, lw * s, lh * s, r);
                fill_ellipse_aa(px, pw, ph, cx * s, cy * s, 10.5 * s, 10.5 * s, surf, 0.0, 0.0, lw * s, lh * s, r);
            }
            if cfg.show_cpu {
                let ww = if cfg.show_ram { mid - 16.0 } else { lw - 22.0 };
                fill_rr_grad(px, pw, ph, 11.0 * s, 39.0 * s, (11.0 + ww) * s, 59.0 * s, 10.0 * s, alt, alt, false);
            }
            if cfg.show_ram {
                let wx = if cfg.show_cpu { mid + 5.0 } else { 11.0 };
                let ww = if cfg.show_cpu { mid - 16.0 } else { lw - 22.0 };
                fill_rr_grad(px, pw, ph, wx * s, 39.0 * s, (wx + ww) * s, 59.0 * s, 10.0 * s, alt, alt, false);
            }
        }
        SkinKind::ClayCard => {
            let (ct, cb, hi, lo, pcpu, pram) = if is_dark {
                (Rgb::hex(0x28384A, 245), Rgb::hex(0x1B2634, 245), Rgb::hex(0x5B7B9D, 108), Rgb::hex(0x0B1118, 175), Rgb::hex(0x224368, 225), Rgb::hex(0x18483D, 225))
            } else {
                (Rgb::hex(0xF7FBFF, 248), Rgb::hex(0xDFEBF8, 248), Rgb::hex(0xFFFFFF, 245), Rgb::hex(0x8FAAD0, 108), Rgb::hex(0xD8EAFF, 242), Rgb::hex(0xD2F5E8, 242))
            };
            let r = 16.0 * s;
            let mid = lw * 0.5;
            fill_rr_grad(px, pw, ph, 2.0 * s, 3.0 * s, lw * s, lh * s, r, Rgb { a: if is_dark { 125 } else { 64 }, ..lo }, Rgb { a: if is_dark { 125 } else { 64 }, ..lo }, false);
            fill_rr_grad(px, pw, ph, 0.5 * s, 0.5 * s, (lw - 1.5) * s, (lh - 2.0) * s, r, ct, cb, true);
            stroke_rr(px, pw, ph, 2.0 * s, 2.0 * s, (lw - 3.0) * s, (lh - 3.5) * s, r - 1.5 * s, hi, 2.0 * s);
            stroke_rr(px, pw, ph, 0.5 * s, 0.5 * s, (lw - 1.5) * s, (lh - 2.0) * s, r, Rgb { a: if is_dark { 165 } else { 78 }, ..lo }, 1.2 * s);
            if cfg.show_cpu {
                let w = if cfg.show_ram { mid - 16.0 } else { lw - 24.0 };
                fill_rr_grad(px, pw, ph, 11.0 * s, 38.0 * s, (11.0 + w) * s, 60.0 * s, 11.0 * s, pcpu, pcpu, false);
                stroke_rr(px, pw, ph, 12.0 * s, 39.0 * s, (10.0 + w) * s, 59.0 * s, 10.0 * s, Rgb::hex(0xFFFFFF, if is_dark { 42 } else { 215 }), 1.2 * s);
            }
            if cfg.show_ram {
                let x = if cfg.show_cpu { mid + 4.0 } else { 11.0 };
                let w = if cfg.show_cpu { mid - 17.0 } else { lw - 24.0 };
                fill_rr_grad(px, pw, ph, x * s, 38.0 * s, (x + w) * s, 60.0 * s, 11.0 * s, pram, pram, false);
                stroke_rr(px, pw, ph, (x + 1.0) * s, 39.0 * s, (x + w - 1.0) * s, 59.0 * s, 10.0 * s, Rgb::hex(0xFFFFFF, if is_dark { 42 } else { 215 }), 1.2 * s);
            }
        }
        SkinKind::GlassCard => {
            let (ga, gb, sheen, rim, sub_bg, sub_bdr) = if is_dark {
                (Rgb::hex(0x162030, 184), Rgb::hex(0x0B121D, 158), Rgb::hex(0xFFFFFF, 34), Rgb::hex(0xFFFFFF, 88), Rgb::hex(0xFFFFFF, 18), Rgb::hex(0xFFFFFF, 36))
            } else {
                (Rgb::hex(0xFFFFFF, 192), Rgb::hex(0xE8F1FA, 145), Rgb::hex(0xFFFFFF, 132), Rgb::hex(0xFFFFFF, 232), Rgb::hex(0xFFFFFF, 115), Rgb::hex(0xFFFFFF, 185))
            };
            let r = 12.0 * s;
            let mid = lw * 0.5;
            fill_rr_grad(px, pw, ph, 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r, ga, gb, true);
            draw_diag_band(px, pw, ph, 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r, lw * 0.14 * s, lw * 0.42 * s, -0.35, sheen);
            let cy = if has_stats { 20.0 } else { lh * 0.5 };
            draw_vline(px, pw, ph, (mid * s) as i32, ((cy - 9.0) * s) as i32, ((cy + 9.0) * s) as i32, Rgb { a: 64, ..rim });
            if cfg.show_cpu {
                let w = if cfg.show_ram { mid - 15.0 } else { lw - 22.0 };
                fill_rr_grad(px, pw, ph, 11.0 * s, 37.0 * s, (11.0 + w) * s, 57.0 * s, 6.0 * s, sub_bg, sub_bg, false);
                stroke_rr(px, pw, ph, 11.0 * s, 37.0 * s, (11.0 + w) * s, 57.0 * s, 6.0 * s, sub_bdr, 0.8 * s);
            }
            if cfg.show_ram {
                let x = if cfg.show_cpu { mid + 4.0 } else { 11.0 };
                let w = if cfg.show_cpu { mid - 15.0 } else { lw - 22.0 };
                fill_rr_grad(px, pw, ph, x * s, 37.0 * s, (x + w) * s, 57.0 * s, 6.0 * s, sub_bg, sub_bg, false);
                stroke_rr(px, pw, ph, x * s, 37.0 * s, (x + w) * s, 57.0 * s, 6.0 * s, sub_bdr, 0.8 * s);
            }
            stroke_rr(px, pw, ph, 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r, rim, 1.25 * s);
        }
        SkinKind::FluentBlue => {
            fill_rr_grad(px, pw, ph, 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r6, Rgb::hex(0x0A2540, 238), Rgb::hex(0x0E4E8A, 238), true);
            draw_diag_band(px, pw, ph, 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r6, lw * 0.79 * s, lw * s, 0.17, Rgb::hex(0x38BDF8, 36));
            draw_diag_band(px, pw, ph, 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r6, lw * 0.91 * s, lw * s, 0.15, Rgb::hex(0xBAE6FD, 30));
            if has_stats {
                draw_vline(px, pw, ph, (148.0 * s) as i32, (9.0 * s) as i32, ((lh - 9.0) * s) as i32, Rgb::hex(0xFFFFFF, 52));
            }
            stroke_rr(px, pw, ph, 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r6, Rgb::hex(0x60A5FA, 82), 1.0 * s);
        }
        SkinKind::MetroTiles => {
            fill_rr_grad(px, pw, ph, 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r6, Rgb::hex(0x1E293B, 238), Rgb::hex(0x1E293B, 238), false);
            stroke_rr(px, pw, ph, 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r6, Rgb::hex(0xFFFFFF, 36), 1.0 * s);
        }
        SkinKind::BlueprintHud => {
            fill_rr_grad(px, pw, ph, 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r6, Rgb::hex(0x0D1B26, 238), Rgb::hex(0x142938, 238), true);
            let cyan = Rgb::hex(0x22D3EE, 220);
            let cl = Rgb::hex(0x22D3EE, 72);
            let (t, o) = (6.0 * s, 3.5 * s);
            for (cx, cy, dx, dy) in [(o, o, 1.0, 1.0), (lw * s - o, o, -1.0, 1.0), (o, lh * s - o, 1.0, -1.0), (lw * s - o, lh * s - o, -1.0, -1.0)] {
                draw_line_aa(px, pw, ph, cx, cy, cx + dx * t, cy, 1.1 * s, cyan);
                draw_line_aa(px, pw, ph, cx, cy, cx, cy + dy * t, 1.1 * s, cyan);
            }
            draw_hline(px, pw, ph, (10.0 * s) as i32, ((lw - 10.0) * s) as i32, (20.0 * s) as i32, cl);
            draw_vline(px, pw, ph, ((lw * 0.5) * s) as i32, (26.0 * s) as i32, (43.0 * s) as i32, cl);
            if has_stats {
                draw_hline(px, pw, ph, (10.0 * s) as i32, ((lw - 10.0) * s) as i32, (48.0 * s) as i32, cl);
            }
            stroke_rr(px, pw, ph, 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r6, Rgb::hex(0x22D3EE, 78), 1.0 * s);
        }
        SkinKind::TelemetryGraph => {
            fill_rr_grad(px, pw, ph, 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r6, bg, bg, false);
            let gl = (10.0 * s) as i32;
            let gr = ((lw - 10.0) * s) as i32;
            let gt = 26.0;
            let gb = if has_stats { lh - 24.0 } else { lh - 8.0 };
            let grid = Rgb { a: 28, ..p.muted };
            draw_hline(px, pw, ph, gl, gr, (gt * s) as i32, grid);
            draw_hline(px, pw, ph, gl, gr, (((gt + gb) * 0.5) * s) as i32, grid);
            draw_hline(px, pw, ph, gl, gr, (gb * s) as i32, p.divider);
            stroke_rr(px, pw, ph, 0.5 * s, 0.5 * s, (lw - 0.5) * s, (lh - 0.5) * s, r6, p.border, 1.0 * s.max(1.0));
        }
    }
}

#[inline]
fn lerp_col(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    Rgb {
        r: (a.r as f32 + (b.r as f32 - a.r as f32) * t).round() as u8,
        g: (a.g as f32 + (b.g as f32 - a.g as f32) * t).round() as u8,
        b: (a.b as f32 + (b.b as f32 - a.b as f32) * t).round() as u8,
        a: (a.a as f32 + (b.a as f32 - a.a as f32) * t).round() as u8,
    }
}

#[inline]
fn rr_sdf(x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> f32 {
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let hw = ((x1 - x0) * 0.5).max(0.5);
    let hh = ((y1 - y0) * 0.5).max(0.5);
    let rad = r.min(hw).min(hh);
    let dx = (x - cx).abs() - (hw - rad);
    let dy = (y - cy).abs() - (hh - rad);
    (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - rad
}

#[allow(clippy::too_many_arguments)]
fn fill_rr_grad(px: &mut [u32], pw: i32, ph: i32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, c0: Rgb, c1: Rgb, diag: bool) {
    let min_x = x0.floor().max(0.0) as i32;
    let max_x = x1.ceil().min((pw - 1) as f32) as i32;
    let min_y = y0.floor().max(0.0) as i32;
    let max_y = y1.ceil().min((ph - 1) as f32) as i32;
    let span_x = (x1 - x0).max(1.0);
    let span_y = (y1 - y0).max(1.0);
    for y in min_y..=max_y {
        let py = y as f32 + 0.5;
        let row = (y * pw) as usize;
        for x in min_x..=max_x {
            let pxf = x as f32 + 0.5;
            let d = rr_sdf(pxf, py, x0, y0, x1, y1, r);
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov <= 0.002 { continue; }
            let t = if diag { ((pxf - x0) / span_x + (py - y0) / span_y) * 0.5 } else { (py - y0) / span_y };
            let col = lerp_col(c0, c1, t);
            let idx = row + x as usize;
            px[idx] = if px[idx] == 0 { premul(col, cov) } else { blend_over(px[idx], col, cov) };
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn stroke_rr(px: &mut [u32], pw: i32, ph: i32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, col: Rgb, thick: f32) {
    let half = thick * 0.5;
    let min_x = (x0 - half - 1.0).floor().max(0.0) as i32;
    let max_x = (x1 + half + 1.0).ceil().min((pw - 1) as f32) as i32;
    let min_y = (y0 - half - 1.0).floor().max(0.0) as i32;
    let max_y = (y1 + half + 1.0).ceil().min((ph - 1) as f32) as i32;
    for y in min_y..=max_y {
        let py = y as f32 + 0.5;
        let row = (y * pw) as usize;
        for x in min_x..=max_x {
            let pxf = x as f32 + 0.5;
            let d = rr_sdf(pxf, py, x0, y0, x1, y1, r).abs() - half;
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov > 0.01 {
                px[row + x as usize] = blend_over(px[row + x as usize], col, cov);
            }
        }
    }
}

fn draw_hline(px: &mut [u32], pw: i32, ph: i32, x0: i32, x1: i32, y: i32, col: Rgb) {
    if y < 0 || y >= ph { return; }
    let row = (y * pw) as usize;
    for x in x0.max(0)..x1.min(pw) {
        px[row + x as usize] = blend_over(px[row + x as usize], col, 1.0);
    }
}

#[allow(clippy::too_many_arguments)]
fn fill_ellipse_aa(px: &mut [u32], pw: i32, ph: i32, cx: f32, cy: f32, rx: f32, ry: f32, col: Rgb, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) {
    let min_x = (cx - rx - 1.0).floor().max(0.0) as i32;
    let max_x = (cx + rx + 1.0).ceil().min((pw - 1) as f32) as i32;
    let min_y = (cy - ry - 1.0).floor().max(0.0) as i32;
    let max_y = (cy + ry + 1.0).ceil().min((ph - 1) as f32) as i32;
    let inv_rx = 1.0 / rx.max(0.5);
    let inv_ry = 1.0 / ry.max(0.5);
    for y in min_y..=max_y {
        let py = y as f32 + 0.5;
        let row = (y * pw) as usize;
        for x in min_x..=max_x {
            let pxf = x as f32 + 0.5;
            let clip = (0.5 - rr_sdf(pxf, py, x0, y0, x1, y1, r)).clamp(0.0, 1.0);
            if clip <= 0.01 { continue; }
            let dx = (pxf - cx) * inv_rx;
            let dy = (py - cy) * inv_ry;
            let d = ((dx * dx + dy * dy).sqrt() - 1.0) * rx.min(ry);
            let cov = (0.5 - d).clamp(0.0, 1.0) * clip;
            if cov > 0.01 {
                px[row + x as usize] = blend_over(px[row + x as usize], col, cov);
            }
        }
    }
}

fn fill_ellipse_rot_aa(px: &mut [u32], pw: i32, ph: i32, cx: f32, cy: f32, rx: f32, ry: f32, angle: f32, col: Rgb) {
    let rad = rx.max(ry) + 1.5;
    let min_x = (cx - rad).floor().max(0.0) as i32;
    let max_x = (cx + rad).ceil().min((pw - 1) as f32) as i32;
    let min_y = (cy - rad).floor().max(0.0) as i32;
    let max_y = (cy + rad).ceil().min((ph - 1) as f32) as i32;
    let (ca, sa) = (angle.cos(), angle.sin());
    for y in min_y..=max_y {
        let py = y as f32 + 0.5 - cy;
        let row = (y * pw) as usize;
        for x in min_x..=max_x {
            let pxf = x as f32 + 0.5 - cx;
            let lx = pxf * ca + py * sa;
            let ly = -pxf * sa + py * ca;
            let nd = ((lx / rx.max(0.5)).powi(2) + (ly / ry.max(0.5)).powi(2)).sqrt();
            let d = (nd - 1.0) * rx.min(ry);
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov > 0.01 {
                px[row + x as usize] = blend_over(px[row + x as usize], col, cov);
            }
        }
    }
}

fn stroke_ellipse_aa(px: &mut [u32], pw: i32, ph: i32, cx: f32, cy: f32, rx: f32, ry: f32, col: Rgb, thick: f32) {
    let half = thick * 0.5;
    let min_x = (cx - rx - half - 1.0).floor().max(0.0) as i32;
    let max_x = (cx + rx + half + 1.0).ceil().min((pw - 1) as f32) as i32;
    let min_y = (cy - ry - half - 1.0).floor().max(0.0) as i32;
    let max_y = (cy + ry + half + 1.0).ceil().min((ph - 1) as f32) as i32;
    for y in min_y..=max_y {
        let py = y as f32 + 0.5 - cy;
        let row = (y * pw) as usize;
        for x in min_x..=max_x {
            let pxf = x as f32 + 0.5 - cx;
            let nd = ((pxf / rx.max(0.5)).powi(2) + (py / ry.max(0.5)).powi(2)).sqrt();
            let d = ((nd - 1.0) * rx.min(ry)).abs() - half;
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov > 0.01 {
                px[row + x as usize] = blend_over(px[row + x as usize], col, cov);
            }
        }
    }
}

fn stroke_arc_aa(px: &mut [u32], pw: i32, ph: i32, cx: f32, cy: f32, rad: f32, start: f32, sweep: f32, col: Rgb, thick: f32) {
    let half = thick * 0.5;
    let min_x = (cx - rad - half - 1.0).floor().max(0.0) as i32;
    let max_x = (cx + rad + half + 1.0).ceil().min((pw - 1) as f32) as i32;
    let min_y = (cy - rad - half - 1.0).floor().max(0.0) as i32;
    let max_y = (cy + rad + half + 1.0).ceil().min((ph - 1) as f32) as i32;
    for y in min_y..=max_y {
        let py = y as f32 + 0.5 - cy;
        let row = (y * pw) as usize;
        for x in min_x..=max_x {
            let pxf = x as f32 + 0.5 - cx;
            let dist = (pxf * pxf + py * py).sqrt();
            let ring_d = (dist - rad).abs() - half;
            if ring_d > 0.8 { continue; }
            let mut ang = py.atan2(pxf) - start;
            while ang < 0.0 { ang += std::f32::consts::TAU; }
            while ang >= std::f32::consts::TAU { ang -= std::f32::consts::TAU; }
            if ang <= sweep {
                let cov = (0.5 - ring_d).clamp(0.0, 1.0);
                if cov > 0.01 {
                    px[row + x as usize] = blend_over(px[row + x as usize], col, cov);
                }
            }
        }
    }
}

fn draw_blossom(px: &mut [u32], pw: i32, ph: i32, cx: f32, cy: f32, r: f32, petal: Rgb, center: Rgb) {
    for i in 0..5 {
        let a = i as f32 * (std::f32::consts::TAU / 5.0) - 0.3;
        fill_ellipse_aa(px, pw, ph, cx + a.cos() * r * 0.62, cy + a.sin() * r * 0.62, r * 0.44, r * 0.44, petal, 0.0, 0.0, pw as f32, ph as f32, 0.0);
    }
    fill_ellipse_aa(px, pw, ph, cx, cy, r * 0.28, r * 0.28, center, 0.0, 0.0, pw as f32, ph as f32, 0.0);
}

#[allow(clippy::too_many_arguments)]
fn draw_diag_band(px: &mut [u32], pw: i32, ph: i32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, bx0: f32, bx1: f32, slope: f32, col: Rgb) {
    let min_x = x0.floor().max(0.0) as i32;
    let max_x = x1.ceil().min((pw - 1) as f32) as i32;
    let min_y = y0.floor().max(0.0) as i32;
    let max_y = y1.ceil().min((ph - 1) as f32) as i32;
    for y in min_y..=max_y {
        let py = y as f32 + 0.5;
        let lx = bx0 + py * slope;
        let rx = bx1 + py * slope;
        let row = (y * pw) as usize;
        for x in min_x..=max_x {
            let pxf = x as f32 + 0.5;
            if pxf < lx || pxf > rx { continue; }
            let clip = (0.5 - rr_sdf(pxf, py, x0, y0, x1, y1, r)).clamp(0.0, 1.0);
            if clip > 0.01 {
                px[row + x as usize] = blend_over(px[row + x as usize], col, clip);
            }
        }
    }
}

fn fill_block_right_round(px: &mut [u32], pw: i32, ph: i32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, col: Rgb) {
    let min_x = x0.floor().max(0.0) as i32;
    let max_x = x1.ceil().min((pw - 1) as f32) as i32;
    let min_y = y0.floor().max(0.0) as i32;
    let max_y = y1.ceil().min((ph - 1) as f32) as i32;
    for y in min_y..=max_y {
        let py = y as f32 + 0.5;
        let row = (y * pw) as usize;
        for x in min_x..=max_x {
            let pxf = x as f32 + 0.5;
            let cov = if r > 0.5 && pxf > x1 - r {
                (0.5 - rr_sdf(pxf, py, x0 - r, y0, x1, y1, r)).clamp(0.0, 1.0)
            } else {
                1.0
            };
            if cov > 0.01 {
                px[row + x as usize] = blend_over(px[row + x as usize], col, cov);
            }
        }
    }
}

fn draw_rounded_bar(px: &mut [u32], pw: i32, ph: i32, x: f32, y: f32, w: f32, h: f32, pct: f32, track: Rgb, fill: Rgb) {
    let r = h * 0.5;
    fill_rr_grad(px, pw, ph, x, y, x + w, y + h, r, track, track, false);
    let cl = (pct / 100.0).clamp(0.0, 1.0);
    if cl > 0.01 {
        let fw = (w * cl).max(h);
        fill_rr_grad(px, pw, ph, x, y, x + fw, y + h, r, fill, fill, false);
    }
}

fn draw_seg_bar(px: &mut [u32], pw: i32, ph: i32, x: f32, y: f32, w: f32, h: f32, pct: f32, col: Rgb) {
    let segs = 10usize;
    let gap = 2.0_f32 * (h / 4.0).max(0.75);
    let sw = ((w - gap * (segs as f32 - 1.0)) / segs as f32).max(2.0);
    let filled = ((pct / 100.0) * segs as f32).round() as usize;
    for i in 0..segs {
        let sx = x + i as f32 * (sw + gap);
        let c = if i < filled { col } else { Rgb { a: 36, ..col } };
        draw_bar(px, pw, ph, sx.round() as i32, y.round() as i32, sw.round() as i32, h.round().max(1.0) as i32, 100.0, c, c);
    }
}

fn draw_cpu_icon(px: &mut [u32], pw: i32, ph: i32, x: f32, y: f32, sz: f32, col: Rgb) {
    let p = sz * 0.22;
    stroke_rr(px, pw, ph, x + p, y + p, x + sz - p, y + sz - p, 1.0, col, 1.1);
    fill_rr_grad(px, pw, ph, x + sz * 0.38, y + sz * 0.38, x + sz * 0.62, y + sz * 0.62, 0.5, col, col, false);
    for f in [0.36_f32, 0.64_f32] {
        draw_line_aa(px, pw, ph, x + sz * f, y, x + sz * f, y + p, 1.0, col);
        draw_line_aa(px, pw, ph, x + sz * f, y + sz - p, x + sz * f, y + sz, 1.0, col);
        draw_line_aa(px, pw, ph, x, y + sz * f, x + p, y + sz * f, 1.0, col);
        draw_line_aa(px, pw, ph, x + sz - p, y + sz * f, x + sz, y + sz * f, 1.0, col);
    }
}

fn draw_ram_icon(px: &mut [u32], pw: i32, ph: i32, x: f32, y: f32, sz: f32, col: Rgb) {
    stroke_rr(px, pw, ph, x + 0.5, y + sz * 0.24, x + sz - 0.5, y + sz * 0.72, 1.0, col, 1.1);
    for i in 0..3 {
        let bx = x + sz * (0.20 + i as f32 * 0.24);
        fill_rr_grad(px, pw, ph, bx, y + sz * 0.36, bx + sz * 0.14, y + sz * 0.60, 0.4, col, col, false);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_sparkline_px(px: &mut [u32], pw: i32, ph: i32, s: &Snapshot, peak: f64, left: f32, top: f32, right: f32, bottom: f32, is_down: bool, line_col: Rgb, fill_col: Rgb, scale: f32) {
    let w = (right - left).max(1.0);
    let h = (bottom - top).max(1.0);
    let step = w / (HISTORY_LEN.saturating_sub(1) as f32);
    let mut prev: Option<(f32, f32)> = None;
    for i in 0..HISTORY_LEN {
        let (d, u) = s.history_at(i);
        let val = if is_down { d } else { u };
        let norm = (val / peak).clamp(0.0, 1.0) as f32;
        let x = left + i as f32 * step;
        let y = bottom - norm * h;
        if let Some((px0, py0)) = prev {
            if is_down && fill_col.a > 0 {
                let x_start = px0.floor().max(0.0) as i32;
                let x_end = x.ceil().min((pw - 1) as f32) as i32;
                for xx in x_start..=x_end {
                    let frac = ((xx as f32 - px0) / (x - px0).max(0.001)).clamp(0.0, 1.0);
                    let sy = py0 + (y - py0) * frac;
                    for yy in sy.ceil().max(0.0) as i32..bottom.floor().min((ph - 1) as f32) as i32 {
                        let idx = (yy * pw + xx) as usize;
                        px[idx] = blend_over(px[idx], fill_col, 1.0);
                    }
                }
            }
            draw_line_aa(px, pw, ph, px0, py0, x, y, (if is_down { 1.35 } else { 1.05 }) * scale, line_col);
        }
        prev = Some((x, y));
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn compute_bg_key(cfg: &Config, hovered: bool, sys_dark: bool, dpi: u32, pw: i32, ph: i32) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let mut push = |v: u64| { h ^= v; h = h.wrapping_mul(0x100000001b3); };
    push(cfg.skin as u64);
    push(cfg.theme as u64);
    push(cfg.color_style as u64);
    push(cfg.opacity as u64);
    push(cfg.show_cpu as u64);
    push(cfg.show_ram as u64);
    push(hovered as u64);
    push(sys_dark as u64);
    push(dpi as u64);
    push(pw as u64);
    push(ph as u64);
    h
}

#[allow(clippy::too_many_arguments)]
fn compute_skin_key(pos_x: i32, pos_y: i32, cfg: &Config, down_s: &str, up_s: &str, cpu_r: i32, ram_r: i32, snap: &Snapshot, hovered: bool, sys_dark: bool, dpi: u32) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let mut push = |v: u64| { h ^= v; h = h.wrapping_mul(0x100000001b3); };
    push(pos_x as u64); push(pos_y as u64); push(dpi as u64);
    push(hovered as u64); push(sys_dark as u64);
    push(cfg.skin as u64); push(cfg.theme as u64); push(cfg.color_style as u64);
    push(cfg.show_cpu as u64); push(cfg.show_ram as u64);
    push(cfg.swap_up_down as u64); push(cfg.use_text_labels as u64);
    push(cfg.opacity as u64); push(cfg.font_weight as u64); push(cfg.font_italic as u64);
    push((cfg.font_size * 10.0).round() as i32 as u64);
    push(cpu_r as u64); push(ram_r as u64);
    if matches!(cfg.skin, SkinKind::BlueprintHud | SkinKind::RadialGauges | SkinKind::VerticalCard | SkinKind::ClassicGrid) {
        let rx_s = format_bytes(snap.session_rx);
        let tx_s = format_bytes(snap.session_tx);
        for b in rx_s.bytes().chain(std::iter::once(0xFC)).chain(tx_s.bytes()).chain(std::iter::once(0xFB)).chain(snap.active_adapter.bytes()) {
            push(b as u64);
        }
    }
    for b in down_s.bytes().chain(std::iter::once(0xFE)).chain(up_s.bytes()).chain(std::iter::once(0xFD)).chain(cfg.font_family.bytes()) {
        push(b as u64);
    }
    h
}
