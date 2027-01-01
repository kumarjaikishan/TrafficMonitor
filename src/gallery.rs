use crate::config::{
    ColorStyle, Config, FontWeightKind, SkinKind, TaskbarBgMode, TaskbarColorMode, TaskbarLayout,
    ThemeMode, UnitMode,
};
use crate::metrics::Snapshot;
use crate::renderer::{Renderer, UiBtnKind, UiButton, available_fonts};
use std::cell::RefCell;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics,
    HWND_TOP, ICON_BIG, ICON_SMALL, IDC_ARROW, LoadCursorW, LoadIconW, RegisterClassExW,
    SM_CXSCREEN, SM_CYSCREEN, SW_SHOW, SWP_NOZORDER, SendMessageW, SetForegroundWindow,
    SetWindowPos, ShowWindow, WM_CLOSE, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE,
    WM_PAINT, WM_SETICON, WNDCLASSEXW, WS_CAPTION, WS_SYSMENU,
};
use windows::core::{PCWSTR, w};

const GALLERY_CLASS: PCWSTR = w!("TrafficMonitorRsGalleryClass");
const WM_MOUSELEAVE_CODE: u32 = 0x02A3;
const VK_ESCAPE_CODE: usize = 0x1B;

pub const GALLERY_W_DIP: f32 = 720.0;
pub const GALLERY_H_DIP: f32 = 678.0;

#[derive(Clone)]
pub enum GalleryAction {
    SwitchTab(usize),
    SelectSkin(SkinKind),
    SelectColor(ColorStyle),
    SelectTheme(ThemeMode),
    ToggleMainWindow,
    ToggleTaskbarWindow,
    SetTaskbarLayout(TaskbarLayout),
    SetTaskbarBg(TaskbarBgMode),
    SetTaskbarColor(TaskbarColorMode),
    ToggleTaskbarBorder,
    ToggleTaskbarMeters,
    SetTaskbarGap(i32),
    StepTaskbarFontSize(f32),
    ToggleTaskbarCpu,
    ToggleTaskbarRam,
    SetUnitMode(UnitMode),
    SetUnitBytes(bool),
    SetDecimals(u8),
    ToggleShowUnit,
    ToggleShortUnit,
    ToggleSpaceUnit,
    ToggleSwapUpDown,
    ToggleCpu,
    ToggleRam,
    ToggleLock,
    ToggleAutoHideFs,
    ToggleAutostart,
    SetRefreshMs(u32),
    SetOpacity(u8),
    StepFontSize(f32),
    SetFontWeight(FontWeightKind),
    ToggleFontItalic,
    SetFontFamily(String),
}

struct GalleryState {
    hwnd: HWND,
    renderer: Renderer,
    tab: usize,
    cfg: Config,
    snapshot: Snapshot,
    fonts: Vec<String>,
    hover_btn: Option<usize>,
    hover_skin: Option<usize>,
    hover_color: Option<usize>,
    tracking: bool,
    on_action: fn(GalleryAction),
}

thread_local! {
    static GALLERY: RefCell<Option<GalleryState>> = const { RefCell::new(None) };
    static REGISTERED: RefCell<bool> = const { RefCell::new(false) };
}

fn build_buttons(tab: usize, cfg: &Config, fonts: &[String]) -> Vec<(UiButton, GalleryAction)> {
    let mut out = Vec::new();
    let push = |out: &mut Vec<(UiButton, GalleryAction)>,
                x: f32,
                y: f32,
                w: f32,
                h: f32,
                label: &str,
                active: bool,
                kind: UiBtnKind,
                action: GalleryAction| {
        out.push((
            UiButton {
                x,
                y,
                w,
                h,
                label: label.to_string(),
                active,
                kind,
            },
            action,
        ));
    };

    // Segmented 4-Tab header bar (track at x = GALLERY_W_DIP - 324, y = 14, w = 304, h = 30)
    let tab_x0 = GALLERY_W_DIP - 321.0;
    let tab_defs = [("Skins", 68.0_f32), ("Display", 76.0_f32), ("Taskbar", 76.0_f32), ("Fonts", 72.0_f32)];
    let mut tx = tab_x0;
    for (i, (lbl, tw)) in tab_defs.iter().enumerate() {
        push(&mut out, tx, 17.0, *tw, 24.0, lbl, tab == i, UiBtnKind::Tab, GalleryAction::SwitchTab(i));
        tx += tw + 2.0;
    }

    let pad = 20.0_f32;
    match tab {
        0 => {
            // 7 Surface Themes inside bottom dock card (dock_y = 60 + 5*(92+10) + 4 = 574)
            let dock_y = 60.0 + 5.0 * (92.0 + 10.0) + 4.0;
            let mut bx = pad + 88.0;
            for &mode in &ThemeMode::ALL {
                let w = match mode {
                    ThemeMode::System => 62.0,
                    ThemeMode::Dark => 52.0,
                    ThemeMode::Light => 52.0,
                    ThemeMode::NeumorphLight => 78.0,
                    ThemeMode::NeumorphDark => 78.0,
                    ThemeMode::WarmSakura => 94.0,
                    ThemeMode::SoftMint => 76.0,
                };
                push(&mut out, bx, dock_y + 12.0, w, 25.0, mode.label(), cfg.theme == mode, UiBtnKind::Segment, GalleryAction::SelectTheme(mode));
                bx += w + 6.0;
            }
        }
        1 => {
            // Display & Units Tab
            let c1_y = 122.0;
            push(&mut out, pad + 264.0, c1_y + 20.0, 42.0, 22.0, "", cfg.widget_visible, UiBtnKind::Switch, GalleryAction::ToggleMainWindow);
            push(&mut out, pad + 440.0, c1_y + 19.0, 74.0, 24.0, "CPU", cfg.show_cpu, UiBtnKind::Segment, GalleryAction::ToggleCpu);
            push(&mut out, pad + 522.0, c1_y + 19.0, 74.0, 24.0, "RAM", cfg.show_ram, UiBtnKind::Segment, GalleryAction::ToggleRam);

            let c2_y = 198.0;
            push(&mut out, pad + 112.0, c2_y + 14.0, 58.0, 24.0, "Auto", cfg.units == UnitMode::Auto, UiBtnKind::Segment, GalleryAction::SetUnitMode(UnitMode::Auto));
            push(&mut out, pad + 176.0, c2_y + 14.0, 50.0, 24.0, "KB", cfg.units == UnitMode::Kb, UiBtnKind::Segment, GalleryAction::SetUnitMode(UnitMode::Kb));
            push(&mut out, pad + 232.0, c2_y + 14.0, 50.0, 24.0, "MB", cfg.units == UnitMode::Mb, UiBtnKind::Segment, GalleryAction::SetUnitMode(UnitMode::Mb));

            push(&mut out, 464.0, c2_y + 14.0, 102.0, 24.0, "Bytes (B/s)", cfg.unit_bytes, UiBtnKind::Segment, GalleryAction::SetUnitBytes(true));
            push(&mut out, 574.0, c2_y + 14.0, 102.0, 24.0, "Bits (bps)", !cfg.unit_bytes, UiBtnKind::Segment, GalleryAction::SetUnitBytes(false));

            for d in 0u8..=3 {
                let lbl = match d { 0 => "0  (7)", 1 => "1  (7.4)", 2 => "2  (7.42)", _ => "3  (7.421)" };
                push(&mut out, 224.0 + d as f32 * 114.0, c2_y + 62.0, 106.0, 24.0, lbl, cfg.decimal_places == d, UiBtnKind::Segment, GalleryAction::SetDecimals(d));
            }

            push(&mut out, 256.0, c2_y + 112.0, 42.0, 22.0, "", cfg.show_unit, UiBtnKind::Switch, GalleryAction::ToggleShowUnit);
            push(&mut out, 634.0, c2_y + 112.0, 42.0, 22.0, "", cfg.short_unit, UiBtnKind::Switch, GalleryAction::ToggleShortUnit);
            push(&mut out, 256.0, c2_y + 148.0, 42.0, 22.0, "", cfg.space_before_unit, UiBtnKind::Switch, GalleryAction::ToggleSpaceUnit);
            push(&mut out, 634.0, c2_y + 148.0, 42.0, 22.0, "", cfg.swap_up_down, UiBtnKind::Switch, GalleryAction::ToggleSwapUpDown);

            let c3_y = 398.0;
            push(&mut out, 256.0, c3_y + 14.0, 42.0, 22.0, "", cfg.locked, UiBtnKind::Switch, GalleryAction::ToggleLock);
            push(&mut out, 634.0, c3_y + 14.0, 42.0, 22.0, "", cfg.auto_hide_fullscreen, UiBtnKind::Switch, GalleryAction::ToggleAutoHideFs);
            push(&mut out, 256.0, c3_y + 50.0, 42.0, 22.0, "", crate::autostart::is_enabled(), UiBtnKind::Switch, GalleryAction::ToggleAutostart);

            push(&mut out, 164.0, c3_y + 94.0, 82.0, 24.0, "0.5 sec", cfg.refresh_ms == 500, UiBtnKind::Segment, GalleryAction::SetRefreshMs(500));
            push(&mut out, 254.0, c3_y + 94.0, 82.0, 24.0, "1 sec", cfg.refresh_ms == 1000, UiBtnKind::Segment, GalleryAction::SetRefreshMs(1000));
            push(&mut out, 344.0, c3_y + 94.0, 82.0, 24.0, "2 sec", cfg.refresh_ms == 2000, UiBtnKind::Segment, GalleryAction::SetRefreshMs(2000));

            for (i, &op) in [65u8, 80, 92, 100].iter().enumerate() {
                push(&mut out, 164.0 + i as f32 * 90.0, c3_y + 126.0, 82.0, 24.0, &format!("{op}%"), cfg.opacity == op, UiBtnKind::Segment, GalleryAction::SetOpacity(op));
            }
        }
        2 => {
            // Dedicated Taskbar Strip Tab
            let c1_y = 162.0;
            push(&mut out, pad + 264.0, c1_y + 18.0, 42.0, 22.0, "", cfg.show_taskbar_wnd, UiBtnKind::Switch, GalleryAction::ToggleTaskbarWindow);
            push(&mut out, 128.0, c1_y + 68.0, 92.0, 24.0, "2-Row", cfg.taskbar_layout == TaskbarLayout::DualRow, UiBtnKind::Segment, GalleryAction::SetTaskbarLayout(TaskbarLayout::DualRow));
            push(&mut out, 228.0, c1_y + 68.0, 92.0, 24.0, "Single Row", cfg.taskbar_layout == TaskbarLayout::SingleRow, UiBtnKind::Segment, GalleryAction::SetTaskbarLayout(TaskbarLayout::SingleRow));
            push(&mut out, 504.0, c1_y + 68.0, 78.0, 24.0, "CPU", cfg.taskbar_show_cpu, UiBtnKind::Segment, GalleryAction::ToggleTaskbarCpu);
            push(&mut out, 590.0, c1_y + 68.0, 78.0, 24.0, "RAM", cfg.taskbar_show_ram, UiBtnKind::Segment, GalleryAction::ToggleTaskbarRam);

            push(&mut out, 256.0, c1_y + 114.0, 42.0, 22.0, "", cfg.taskbar_show_border, UiBtnKind::Switch, GalleryAction::ToggleTaskbarBorder);
            push(&mut out, 634.0, c1_y + 114.0, 42.0, 22.0, "", cfg.taskbar_show_meters, UiBtnKind::Switch, GalleryAction::ToggleTaskbarMeters);

            let c2_y = 324.0;
            for (i, &bm) in TaskbarBgMode::ALL.iter().enumerate() {
                push(&mut out, 160.0 + i as f32 * 124.0, c2_y + 16.0, 114.0, 24.0, bm.label(), cfg.taskbar_bg_mode == bm, UiBtnKind::Segment, GalleryAction::SetTaskbarBg(bm));
            }
            for (i, &cm) in TaskbarColorMode::ALL.iter().enumerate() {
                push(&mut out, 160.0 + i as f32 * 124.0, c2_y + 76.0, 114.0, 24.0, cm.label(), cfg.taskbar_color_mode == cm, UiBtnKind::Segment, GalleryAction::SetTaskbarColor(cm));
            }
            for (i, (lbl, gap)) in [("Compact (3px)", 3), ("Normal (8px)", 8), ("Wide (16px)", 16)].iter().enumerate() {
                push(&mut out, 160.0 + i as f32 * 124.0, c2_y + 122.0, 114.0, 24.0, lbl, cfg.taskbar_gap_px == *gap, UiBtnKind::Segment, GalleryAction::SetTaskbarGap(*gap));
            }
            push(&mut out, pad + 148.0, c2_y + 162.0, 34.0, 26.0, "−", false, UiBtnKind::Stepper, GalleryAction::StepTaskbarFontSize(-0.5));
            push(&mut out, pad + 266.0, c2_y + 162.0, 34.0, 26.0, "+", false, UiBtnKind::Stepper, GalleryAction::StepTaskbarFontSize(0.5));
        }
        _ => {
            // Typography Tab (Main floating widget)
            push(&mut out, pad + 106.0, 180.0, 34.0, 26.0, "−", false, UiBtnKind::Stepper, GalleryAction::StepFontSize(-0.5));
            push(&mut out, pad + 220.0, 180.0, 34.0, 26.0, "+", false, UiBtnKind::Stepper, GalleryAction::StepFontSize(0.5));
            push(&mut out, 634.0, 182.0, 42.0, 22.0, "", cfg.font_italic, UiBtnKind::Switch, GalleryAction::ToggleFontItalic);

            for (i, &wt) in FontWeightKind::ALL.iter().enumerate() {
                push(&mut out, pad + 106.0 + i as f32 * 102.0, 227.0, 94.0, 26.0, wt.label(), cfg.font_weight == wt, UiBtnKind::Segment, GalleryAction::SetFontWeight(wt));
            }

            let col_w = (GALLERY_W_DIP - pad * 2.0 - 44.0) * 0.5;
            for (i, fam) in fonts.iter().take(10).enumerate() {
                let col = (i % 2) as f32;
                let row = (i / 2) as f32;
                let fx = pad + 14.0 + col * (col_w + 16.0);
                let fy = 310.0 + row * 48.0;
                push(&mut out, fx, fy, col_w, 38.0, fam, cfg.font_family.eq_ignore_ascii_case(fam), UiBtnKind::FontItem, GalleryAction::SetFontFamily(fam.clone()));
            }
        }
    }

    out
}

pub fn open_or_focus(
    cfg: Config,
    snapshot: Snapshot,
    initial_tab: usize,
    on_action: fn(GalleryAction),
) {
    let existing = GALLERY.with(|c| c.try_borrow().ok().and_then(|g| g.as_ref().map(|s| s.hwnd)));
    if let Some(h) = existing {
        GALLERY.with(|c| {
            if let Ok(mut guard) = c.try_borrow_mut()
                && let Some(st) = guard.as_mut()
            {
                st.tab = initial_tab.min(3);
                st.cfg = cfg;
                st.snapshot = snapshot;
            }
        });
        unsafe {
            let _ = ShowWindow(h, SW_SHOW);
            let _ = SetForegroundWindow(h);
            let _ = InvalidateRect(Some(h), None, false);
        }
        return;
    }

    let Ok(instance) = (unsafe { GetModuleHandleW(None) }) else {
        return;
    };
    let already = REGISTERED.with(|r| *r.borrow());
    if !already {
        let cursor = unsafe { LoadCursorW(None, IDC_ARROW).ok() }.unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(gallery_wnd_proc),
            hInstance: instance.into(),
            hCursor: cursor,
            lpszClassName: GALLERY_CLASS,
            ..Default::default()
        };
        unsafe {
            RegisterClassExW(&wc);
        }
        REGISTERED.with(|r| *r.borrow_mut() = true);
    }

    let style = WS_CAPTION | WS_SYSMENU;
    let Ok(hwnd) = (unsafe {
        CreateWindowExW(
            Default::default(),
            GALLERY_CLASS,
            w!("TrafficMonitor by webnex labs — Settings & Skins"),
            style,
            100,
            100,
            720,
            680,
            None,
            None,
            Some(instance.into()),
            None,
        )
    }) else {
        return;
    };

    if let Ok(icon) = unsafe { LoadIconW(Some(instance.into()), PCWSTR(1 as *const u16)) } {
        unsafe {
            let _ = SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_BIG as usize)), Some(LPARAM(icon.0 as isize)));
            let _ = SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_SMALL as usize)), Some(LPARAM(icon.0 as isize)));
        }
    }

    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    let scale = dpi as f32 / 96.0;
    let mut r = windows::Win32::Foundation::RECT {
        left: 0,
        top: 0,
        right: (GALLERY_W_DIP * scale).ceil() as i32,
        bottom: (GALLERY_H_DIP * scale).ceil() as i32,
    };
    unsafe {
        let _ = AdjustWindowRectExForDpi(&mut r, style, false, Default::default(), dpi);
        let win_w = r.right - r.left;
        let win_h = r.bottom - r.top;
        let sx = GetSystemMetrics(SM_CXSCREEN);
        let sy = GetSystemMetrics(SM_CYSCREEN);
        let x = ((sx - win_w) / 2).max(20);
        let y = ((sy - win_h) / 2).max(20);
        let _ = SetWindowPos(hwnd, Some(HWND_TOP), x, y, win_w, win_h, SWP_NOZORDER);
    }

    let Ok(renderer) = Renderer::new(dpi) else {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        return;
    };

    let fonts = available_fonts();
    GALLERY.with(|c| {
        *c.borrow_mut() = Some(GalleryState {
            hwnd,
            renderer,
            tab: initial_tab.min(3),
            cfg,
            snapshot,
            fonts,
            hover_btn: None,
            hover_skin: None,
            hover_color: None,
            tracking: false,
            on_action,
        });
    });

    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

pub fn sync_state(cfg: Config, snapshot: Snapshot) {
    GALLERY.with(|c| {
        if let Ok(mut guard) = c.try_borrow_mut()
            && let Some(st) = guard.as_mut()
        {
            st.cfg = cfg;
            st.snapshot = snapshot;
            unsafe {
                let _ = InvalidateRect(Some(st.hwnd), None, false);
            }
        }
    });
}

fn hit_skin_or_color(tab: usize, dip_x: f32, dip_y: f32) -> (Option<usize>, Option<usize>) {
    if tab != 0 {
        return (None, None);
    }
    let pad = 20.0_f32;
    let gap = 10.0_f32;
    let card_w = (GALLERY_W_DIP - pad * 2.0 - gap * 2.0) / 3.0;
    let card_h = 92.0_f32;
    let grid_top = 60.0_f32;
    for idx in 0..SkinKind::ALL.len() {
        let col = (idx % 3) as f32;
        let row = (idx / 3) as f32;
        let x = pad + col * (card_w + gap);
        let y = grid_top + row * (card_h + gap);
        if dip_x >= x && dip_x <= x + card_w && dip_y >= y && dip_y <= y + card_h {
            return (Some(idx), None);
        }
    }
    let dock_y = grid_top + 5.0 * (card_h + gap) + 4.0;
    for i in 0..ColorStyle::ALL.len() {
        let cx = pad + 108.0 + i as f32 * 44.0;
        let cy = dock_y + 68.0;
        let dx = dip_x - cx;
        let dy = dip_y - cy;
        if dx * dx + dy * dy <= 15.0 * 15.0 {
            return (None, Some(i));
        }
    }
    (None, None)
}

fn mouse_dip(hwnd: HWND, lparam: LPARAM) -> (f32, f32) {
    let px = (lparam.0 & 0xFFFF) as i16 as f32;
    let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
    let scale = dpi / 96.0;
    (px / scale, py / scale)
}

extern "system" fn gallery_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            unsafe {
                let _ = BeginPaint(hwnd, &mut ps);
            }
            GALLERY.with(|c| {
                if let Ok(mut guard) = c.try_borrow_mut()
                    && let Some(st) = guard.as_mut()
                {
                    let pairs = build_buttons(st.tab, &st.cfg, &st.fonts);
                    let buttons: Vec<UiButton> = pairs.into_iter().map(|(b, _)| b).collect();
                    let _ = unsafe {
                        st.renderer.render_settings_window(
                            hwnd,
                            GALLERY_W_DIP,
                            GALLERY_H_DIP,
                            st.tab,
                            &st.cfg,
                            &st.snapshot,
                            &buttons,
                            st.hover_btn,
                            st.hover_skin,
                            st.hover_color,
                        )
                    };
                }
            });
            unsafe {
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (dx, dy) = mouse_dip(hwnd, lparam);
            GALLERY.with(|c| {
                if let Ok(mut guard) = c.try_borrow_mut()
                    && let Some(st) = guard.as_mut()
                {
                    let pairs = build_buttons(st.tab, &st.cfg, &st.fonts);
                    let hb = pairs.iter().position(|(b, _)| {
                        dx >= b.x && dx <= b.x + b.w && dy >= b.y && dy <= b.y + b.h
                    });
                    let (hs, hc) = if hb.is_none() {
                        hit_skin_or_color(st.tab, dx, dy)
                    } else {
                        (None, None)
                    };
                    if st.hover_btn != hb || st.hover_skin != hs || st.hover_color != hc {
                        st.hover_btn = hb;
                        st.hover_skin = hs;
                        st.hover_color = hc;
                        unsafe {
                            let _ = InvalidateRect(Some(hwnd), None, false);
                        }
                    }
                    if !st.tracking {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        if unsafe { TrackMouseEvent(&mut tme) }.is_ok() {
                            st.tracking = true;
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE_CODE => {
            GALLERY.with(|c| {
                if let Ok(mut guard) = c.try_borrow_mut()
                    && let Some(st) = guard.as_mut()
                {
                    st.tracking = false;
                    if st.hover_btn.is_some() || st.hover_skin.is_some() || st.hover_color.is_some() {
                        st.hover_btn = None;
                        st.hover_skin = None;
                        st.hover_color = None;
                        unsafe {
                            let _ = InvalidateRect(Some(hwnd), None, false);
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (dx, dy) = mouse_dip(hwnd, lparam);
            let clicked = GALLERY.with(|c| {
                let Ok(mut guard) = c.try_borrow_mut() else {
                    return None;
                };
                let st = guard.as_mut()?;
                let pairs = build_buttons(st.tab, &st.cfg, &st.fonts);
                if let Some((_, act)) = pairs.into_iter().find(|(b, _)| {
                    dx >= b.x && dx <= b.x + b.w && dy >= b.y && dy <= b.y + b.h
                }) {
                    if let GalleryAction::SwitchTab(t) = act {
                        st.tab = t;
                        st.hover_btn = None;
                        st.hover_skin = None;
                        st.hover_color = None;
                        unsafe {
                            let _ = InvalidateRect(Some(hwnd), None, false);
                        }
                        return None;
                    }
                    return Some((st.on_action, act));
                }
                let (hs, hc) = hit_skin_or_color(st.tab, dx, dy);
                if let Some(i) = hs {
                    return Some((st.on_action, GalleryAction::SelectSkin(SkinKind::ALL[i])));
                }
                if let Some(i) = hc {
                    return Some((st.on_action, GalleryAction::SelectColor(ColorStyle::ALL[i])));
                }
                None
            });
            if let Some((cb, act)) = clicked {
                cb(act);
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 == VK_ESCAPE_CODE {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            GALLERY.with(|c| {
                if let Ok(mut guard) = c.try_borrow_mut() {
                    *guard = None;
                }
            });
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
