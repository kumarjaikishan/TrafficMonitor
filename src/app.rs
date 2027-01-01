use crate::autostart;
use crate::config::{ColorStyle, Config, DockCorner, SkinKind, ThemeMode, UnitMode};
use crate::fullscreen::is_fullscreen_on_widget_monitor;
use crate::gallery::{self, GalleryAction};
use crate::metrics::{MetricsCollector, format_bytes, format_speed_cfg};
use crate::renderer::{Renderer, create_tray_icon, pixel_size};
use crate::taskbar;
use crate::theme::system_uses_dark_theme;
use std::cell::RefCell;
use std::ptr;
use std::sync::atomic::{AtomicU32, Ordering};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    Shell_NotifyIconW, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
    DispatchMessageW, GetCursorPos, GetMessageW, GetWindowRect, HICON, HWND_TOPMOST, KillTimer,
    LoadCursorW, MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG,
    PostMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SW_HIDE,
    SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetForegroundWindow, SetTimer,
    SetWindowPos, ShowWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    TrackPopupMenuEx, TranslateMessage, WM_APP, WM_CONTEXTMENU, WM_DESTROY, WM_DISPLAYCHANGE,
    WM_DPICHANGED, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NULL,
    WM_RBUTTONUP, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, CS_DBLCLKS,
};
use windows::core::{PCWSTR, w};

const CLASS_NAME: PCWSTR = w!("TrafficMonitorRsClass");
const TASKBAR_CLASS_NAME: PCWSTR = w!("TrafficMonitorRsTaskbarClass");
const TIMER_TICK_ID: usize = 1;
const WM_TRAYICON: u32 = WM_APP + 1;
const TRAY_ICON_ID: u32 = 1;

// Menu command IDs
const IDM_DOCK_BOTTOM_RIGHT: u32 = 101;
const IDM_DOCK_BOTTOM_LEFT: u32 = 102;
const IDM_DOCK_TOP_RIGHT: u32 = 103;
const IDM_RESET_POS: u32 = 104;
const IDM_LOCK: u32 = 110;
const IDM_AUTO_HIDE_FS: u32 = 111;

const IDM_THEME_SYSTEM: u32 = 201;
const IDM_THEME_DARK: u32 = 202;
const IDM_THEME_LIGHT: u32 = 203;
const IDM_THEME_NEU_LIGHT: u32 = 204;
const IDM_THEME_NEU_DARK: u32 = 205;
const IDM_THEME_WARM_SAKURA: u32 = 206;
const IDM_THEME_SOFT_MINT: u32 = 207;

const IDM_SKIN_COMPACT_BAR: u32 = 251;
const IDM_SKIN_DUAL_ROW: u32 = 252;
const IDM_SKIN_MINIMAL_NET: u32 = 253;
const IDM_SKIN_VERTICAL_CARD: u32 = 254;
const IDM_SKIN_TELEMETRY_GRAPH: u32 = 255;
const IDM_SKIN_CLASSIC_GRID: u32 = 256;
const IDM_SKIN_METRO_TILES: u32 = 257;
const IDM_SKIN_BLUEPRINT_HUD: u32 = 258;
const IDM_SKIN_FLUENT_BLUE: u32 = 259;
const IDM_SKIN_RADIAL_GAUGES: u32 = 260;

const IDM_STYLE_SLATE: u32 = 261;
const IDM_STYLE_MONO: u32 = 262;
const IDM_STYLE_EMERALD: u32 = 263;
const IDM_STYLE_AMBER: u32 = 264;
const IDM_STYLE_OCEAN: u32 = 265;
const IDM_STYLE_SUNSET: u32 = 266;
const IDM_BROWSE_SKINS: u32 = 270;

const IDM_UNIT_AUTO: u32 = 211;
const IDM_UNIT_KB: u32 = 212;
const IDM_UNIT_MB: u32 = 213;

const IDM_OPACITY_100: u32 = 221;
const IDM_OPACITY_90: u32 = 222;
const IDM_OPACITY_80: u32 = 223;
const IDM_OPACITY_65: u32 = 224;

const IDM_RATE_500: u32 = 231;
const IDM_RATE_1000: u32 = 232;
const IDM_RATE_2000: u32 = 233;

const IDM_SHOW_CPU: u32 = 241;
const IDM_SHOW_RAM: u32 = 242;

const IDM_OPEN_TASKMGR: u32 = 301;
const IDM_AUTOSTART: u32 = 302;
const IDM_RESET_SESSION: u32 = 303;
const IDM_TOGGLE_VISIBLE: u32 = 304;
const IDM_TOGGLE_TASKBAR: u32 = 305;
const IDM_OPEN_DISPLAY_SETTINGS: u32 = 271;
const IDM_OPEN_TASKBAR_SETTINGS: u32 = 272;
const IDM_OPEN_FONT_SETTINGS: u32 = 273;
const IDM_EXIT: u32 = 399;

const IDM_IFACE_ALL: u32 = 400;
const IDM_IFACE_BASE: u32 = 401;

const DOCK_MARGIN_DIP: f32 = 8.0;
const SNAP_THRESHOLD_PX: i32 = 12;

struct AppState {
    hwnd: HWND,
    tb_hwnd: HWND,
    cfg: Config,
    metrics: MetricsCollector,
    renderer: Renderer,
    tb_renderer: Renderer,
    tray_icon: Option<HICON>,
    tray_dark_theme: bool,
    dpi: u32,
    pos_x: i32,
    pos_y: i32,
    hovered: bool,
    tb_hovered: bool,
    tb_tracking: bool,
    tracking_mouse: bool,
    dragging: bool,
    drag_offset_x: i32,
    drag_offset_y: i32,
    hidden_by_fullscreen: bool,
    iface_luids: Vec<u64>,
}

static TASKBAR_CREATED_MSG: AtomicU32 = AtomicU32::new(0);
static SHOW_WIDGET_MSG: AtomicU32 = AtomicU32::new(0);
static OPEN_GALLERY_MSG: AtomicU32 = AtomicU32::new(0);

thread_local! {
    static APP: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

pub fn run(open_gallery_on_start: bool) -> windows::core::Result<()> {
    let instance = unsafe { GetModuleHandleW(None)? };
    let cursor = unsafe { LoadCursorW(None, windows::Win32::UI::WindowsAndMessaging::IDC_ARROW)? };

    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_DBLCLKS,
        lpfnWndProc: Some(wnd_proc),
        hInstance: instance.into(),
        hCursor: cursor,
        lpszClassName: CLASS_NAME,
        ..Default::default()
    };
    unsafe { RegisterClassExW(&wc) };

    let tb_wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_DBLCLKS,
        lpfnWndProc: Some(taskbar_wnd_proc),
        hInstance: instance.into(),
        hCursor: cursor,
        lpszClassName: TASKBAR_CLASS_NAME,
        ..Default::default()
    };
    unsafe { RegisterClassExW(&tb_wc) };

    let taskbar_created_msg = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    let show_widget_msg = unsafe { RegisterWindowMessageW(w!("TrafficMonitorRs.ShowWidget")) };
    let open_gallery_msg = unsafe { RegisterWindowMessageW(w!("TrafficMonitorRs.OpenGallery")) };
    TASKBAR_CREATED_MSG.store(taskbar_created_msg, Ordering::Relaxed);
    SHOW_WIDGET_MSG.store(show_widget_msg, Ordering::Relaxed);
    OPEN_GALLERY_MSG.store(open_gallery_msg, Ordering::Relaxed);

    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            CLASS_NAME,
            w!("Traffic Monitor by Jai"),
            WS_POPUP,
            0,
            0,
            100,
            30,
            None,
            None,
            Some(instance.into()),
            None,
        )?
    };

    let tb_hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            TASKBAR_CLASS_NAME,
            w!("Traffic Monitor by Jai — Taskbar"),
            WS_POPUP,
            0,
            0,
            100,
            30,
            None,
            None,
            Some(instance.into()),
            None,
        )?
    };

    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    let cfg = Config::load();
    let metrics = MetricsCollector::new();
    let renderer = Renderer::new(dpi)?;
    let tb_renderer = Renderer::new(dpi)?;
    let tray_dark = system_uses_dark_theme();
    let tray_icon = create_tray_icon(tray_dark).ok();

    let (pos_x, pos_y) = compute_position(hwnd, &cfg, dpi);

    let state = AppState {
        hwnd,
        tb_hwnd,
        cfg,
        metrics,
        renderer,
        tb_renderer,
        tray_icon,
        tray_dark_theme: tray_dark,
        dpi,
        pos_x,
        pos_y,
        hovered: false,
        tb_hovered: false,
        tb_tracking: false,
        tracking_mouse: false,
        dragging: false,
        drag_offset_x: 0,
        drag_offset_y: 0,
        hidden_by_fullscreen: false,
        iface_luids: Vec::new(),
    };

    APP.with(|cell| {
        *cell.borrow_mut() = Some(state);
    });

    let mut startup_err: Option<windows::core::Error> = None;
    let mut initial_visible = false;
    let mut initial_pos = (0, 0);
    let mut initial_refresh = 1000u32;
    APP.with(|cell| {
        if let Some(st) = cell.borrow_mut().as_mut() {
            st.add_tray_icon();
            if let Err(err) = st.update_position_and_render_checked() {
                startup_err = Some(err);
                return;
            }
            initial_visible = st.cfg.widget_visible;
            initial_pos = (st.pos_x, st.pos_y);
            initial_refresh = st.cfg.refresh_ms;
        }
    });

    if let Some(err) = startup_err {
        return Err(err);
    }

    // Call SetWindowPos(SWP_SHOWWINDOW) OUTSIDE any RefCell borrow, and use
    // SWP_SHOWWINDOW rather than the first ShowWindow call (Windows overrides the
    // very first ShowWindow with STARTUPINFO.wShowWindow, which may be SW_HIDE).
    if initial_visible {
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                initial_pos.0,
                initial_pos.1,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
        }
    }
    unsafe {
        let _ = SetTimer(Some(hwnd), TIMER_TICK_ID, initial_refresh, None);
    }

    APP.with(|cell| {
        if let Ok(mut guard) = cell.try_borrow_mut()
            && let Some(st) = guard.as_mut()
        {
            st.update_taskbar();
        }
    });

    if open_gallery_on_start {
        let snapshot = APP.with(|cell| {
            cell.try_borrow()
                .ok()
                .and_then(|g| g.as_ref().map(|s| (s.cfg.clone(), s.metrics.snapshot.clone())))
        });
        if let Some((cfg, snap)) = snapshot {
            gallery::open_or_focus(cfg, snap, 0, on_gallery_action);
        }
    }

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    Ok(())
}

impl AppState {
    fn add_tray_icon(&self) {
        let mut nid = self.base_nid();
        nid.uFlags = NIF_MESSAGE | NIF_TIP | if self.tray_icon.is_some() { NIF_ICON } else { Default::default() };
        nid.uCallbackMessage = WM_TRAYICON;
        if let Some(h) = self.tray_icon {
            nid.hIcon = h;
        }
        write_wide_buf(&mut nid.szTip, &self.tray_tooltip());
        unsafe {
            let _ = Shell_NotifyIconW(NIM_ADD, &nid);
        }
    }

    fn update_tray_icon(&mut self) {
        let dark = system_uses_dark_theme();
        if dark != self.tray_dark_theme {
            self.tray_dark_theme = dark;
            if let Some(old) = self.tray_icon.take() {
                unsafe {
                    let _ = DestroyIcon(old);
                }
            }
            self.tray_icon = create_tray_icon(dark).ok();
        }
        let mut nid = self.base_nid();
        nid.uFlags = NIF_TIP | if self.tray_icon.is_some() { NIF_ICON } else { Default::default() };
        if let Some(h) = self.tray_icon {
            nid.hIcon = h;
        }
        write_wide_buf(&mut nid.szTip, &self.tray_tooltip());
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    fn remove_tray_icon(&mut self) {
        let nid = self.base_nid();
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        }
        if let Some(icon) = self.tray_icon.take() {
            unsafe {
                let _ = DestroyIcon(icon);
            }
        }
    }

    fn base_nid(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: TRAY_ICON_ID,
            ..Default::default()
        }
    }

    fn tray_tooltip(&self) -> String {
        let s = &self.metrics.snapshot;
        let down = format_speed_cfg(s.down_bps, &self.cfg);
        let up = format_speed_cfg(s.up_bps, &self.cfg);
        format!(
            "Traffic Monitor by Jai\n↓ {down}  ↑ {up}\nCPU {:.0}%  RAM {:.0}% ({:.1}/{:.1} GB)",
            s.cpu_pct, s.ram_pct, s.ram_used_gb, s.ram_total_gb
        )
    }

    fn update_taskbar(&mut self) {
        taskbar::update_taskbar_window(
            self.tb_hwnd,
            &mut self.tb_renderer,
            &self.cfg,
            &self.metrics.snapshot,
            self.tb_hovered,
        );
    }

    fn render(&mut self) {
        let _ = self.renderer.render_and_present(
            self.hwnd,
            self.pos_x,
            self.pos_y,
            &self.cfg,
            &self.metrics.snapshot,
            self.hovered,
        );
    }

    fn update_position_and_render(&mut self) {
        let _ = self.update_position_and_render_checked();
    }

    fn update_position_and_render_checked(&mut self) -> windows::core::Result<()> {
        let (px, py) = compute_position(self.hwnd, &self.cfg, self.dpi);
        self.pos_x = px;
        self.pos_y = py;
        self.renderer.render_and_present(
            self.hwnd,
            self.pos_x,
            self.pos_y,
            &self.cfg,
            &self.metrics.snapshot,
            self.hovered,
        )
    }

    fn apply_visibility(&mut self) {
        let should_show = self.cfg.widget_visible && !self.hidden_by_fullscreen;
        unsafe {
            if should_show {
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    self.pos_x,
                    self.pos_y,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOSIZE | SWP_SHOWWINDOW,
                );
            } else {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }

    fn reveal_widget(&mut self) {
        self.cfg.widget_visible = true;
        self.hidden_by_fullscreen = false;
        self.cfg.save();
        self.update_position_and_render();
        self.apply_visibility();
    }

    fn on_tick(&mut self) {
        self.metrics.sample(self.cfg.selected_interface_luid);

        if self.cfg.auto_hide_fullscreen && self.cfg.widget_visible {
            let fs = is_fullscreen_on_widget_monitor(self.hwnd);
            if fs != self.hidden_by_fullscreen {
                self.hidden_by_fullscreen = fs;
                self.apply_visibility();
            }
        } else if self.hidden_by_fullscreen {
            self.hidden_by_fullscreen = false;
            self.apply_visibility();
        }

        if self.cfg.widget_visible && !self.hidden_by_fullscreen {
            self.render();
        }
        self.update_taskbar();
        gallery::sync_state(self.cfg.clone(), self.metrics.snapshot.clone());
        self.update_tray_icon();
    }

    fn set_refresh_rate(&mut self, ms: u32) {
        self.cfg.refresh_ms = ms;
        self.cfg.save();
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_TICK_ID);
            let _ = SetTimer(Some(self.hwnd), TIMER_TICK_ID, ms, None);
        }
    }

    fn show_context_menu(&mut self) {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return;
            };

            // Read-only session header
            let s = &self.metrics.snapshot;
            let header = format!(
                "Traffic Monitor by Jai  ·  ↓ {}  ↑ {}",
                format_bytes(s.session_rx),
                format_bytes(s.session_tx)
            );
            append_item(menu, 0, &header, MF_GRAYED);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR(ptr::null()));

            // Quick window mode toggles (keep one, the other, or BOTH!)
            append_check(
                menu,
                IDM_TOGGLE_VISIBLE,
                "Show Main Floating Window",
                self.cfg.widget_visible,
            );
            append_check(
                menu,
                IDM_TOGGLE_TASKBAR,
                "Show Taskbar Window (near clock/Wi-Fi)",
                self.cfg.show_taskbar_wnd,
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR(ptr::null()));

            // Settings shortcuts (4-tab native Direct2D window)
            append_item(menu, IDM_BROWSE_SKINS, "Skins & Appearance Gallery…", MF_STRING);
            append_item(menu, IDM_OPEN_DISPLAY_SETTINGS, "Display & Unit Settings…", MF_STRING);
            append_item(menu, IDM_OPEN_TASKBAR_SETTINGS, "Taskbar Strip Settings…", MF_STRING);
            append_item(menu, IDM_OPEN_FONT_SETTINGS, "Font & Typography Settings…", MF_STRING);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR(ptr::null()));

            // Dock Position submenu
            if let Ok(sub) = CreatePopupMenu() {
                append_check(
                    sub,
                    IDM_DOCK_BOTTOM_RIGHT,
                    "Bottom Right (above taskbar)",
                    self.cfg.dock == DockCorner::BottomRight,
                );
                append_check(
                    sub,
                    IDM_DOCK_BOTTOM_LEFT,
                    "Bottom Left (above taskbar)",
                    self.cfg.dock == DockCorner::BottomLeft,
                );
                append_check(
                    sub,
                    IDM_DOCK_TOP_RIGHT,
                    "Top Right",
                    self.cfg.dock == DockCorner::TopRight,
                );
                let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR(ptr::null()));
                append_item(sub, IDM_RESET_POS, "Reset Position", MF_STRING);
                append_submenu(menu, sub, "Position");
            }
            append_check(menu, IDM_LOCK, "Lock Position", self.cfg.locked);
            append_check(
                menu,
                IDM_AUTO_HIDE_FS,
                "Auto-hide on Fullscreen",
                self.cfg.auto_hide_fullscreen,
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR(ptr::null()));

            // Skin submenu
            if let Ok(sub) = CreatePopupMenu() {
                append_check(
                    sub,
                    IDM_SKIN_COMPACT_BAR,
                    "Compact Bar (Taskbar)",
                    self.cfg.skin == SkinKind::CompactBar,
                );
                append_check(
                    sub,
                    IDM_SKIN_MINIMAL_NET,
                    "Minimal Net Strip",
                    self.cfg.skin == SkinKind::MinimalNet,
                );
                append_check(
                    sub,
                    IDM_SKIN_DUAL_ROW,
                    "Classic Dual-Row",
                    self.cfg.skin == SkinKind::DualRow,
                );
                let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR(ptr::null()));
                append_check(
                    sub,
                    IDM_SKIN_METRO_TILES,
                    "Metro Blocks (Color Tiles)",
                    self.cfg.skin == SkinKind::MetroTiles,
                );
                append_check(
                    sub,
                    IDM_SKIN_BLUEPRINT_HUD,
                    "Blueprint HUD (Chip Icons)",
                    self.cfg.skin == SkinKind::BlueprintHud,
                );
                append_check(
                    sub,
                    IDM_SKIN_FLUENT_BLUE,
                    "Fluent Blue (Gradient)",
                    self.cfg.skin == SkinKind::FluentBlue,
                );
                append_check(
                    sub,
                    IDM_SKIN_RADIAL_GAUGES,
                    "Radial Gauges (Arc Rings)",
                    self.cfg.skin == SkinKind::RadialGauges,
                );
                let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR(ptr::null()));
                append_check(
                    sub,
                    IDM_SKIN_TELEMETRY_GRAPH,
                    "Telemetry Graph (Sparkline)",
                    self.cfg.skin == SkinKind::TelemetryGraph,
                );
                append_check(
                    sub,
                    IDM_SKIN_VERTICAL_CARD,
                    "Vertical Card (Meters)",
                    self.cfg.skin == SkinKind::VerticalCard,
                );
                append_check(
                    sub,
                    IDM_SKIN_CLASSIC_GRID,
                    "Classic Grid (2×2 Panel)",
                    self.cfg.skin == SkinKind::ClassicGrid,
                );
                append_submenu(menu, sub, "Skin");
            }

            // Color Style submenu
            if let Ok(sub) = CreatePopupMenu() {
                append_check(
                    sub,
                    IDM_STYLE_SLATE,
                    "Slate (Blue / Emerald)",
                    self.cfg.color_style == ColorStyle::Slate,
                );
                append_check(
                    sub,
                    IDM_STYLE_MONO,
                    "Monochrome",
                    self.cfg.color_style == ColorStyle::Monochrome,
                );
                append_check(
                    sub,
                    IDM_STYLE_EMERALD,
                    "Emerald",
                    self.cfg.color_style == ColorStyle::Emerald,
                );
                append_check(
                    sub,
                    IDM_STYLE_AMBER,
                    "Amber",
                    self.cfg.color_style == ColorStyle::Amber,
                );
                append_check(
                    sub,
                    IDM_STYLE_OCEAN,
                    "Ocean",
                    self.cfg.color_style == ColorStyle::Ocean,
                );
                append_check(
                    sub,
                    IDM_STYLE_SUNSET,
                    "Sunset",
                    self.cfg.color_style == ColorStyle::Sunset,
                );
                append_submenu(menu, sub, "Color Style");
            }

            // Theme submenu
            if let Ok(sub) = CreatePopupMenu() {
                append_check(
                    sub,
                    IDM_THEME_SYSTEM,
                    "Follow System",
                    self.cfg.theme == ThemeMode::System,
                );
                append_check(
                    sub,
                    IDM_THEME_DARK,
                    "Dark",
                    self.cfg.theme == ThemeMode::Dark,
                );
                append_check(
                    sub,
                    IDM_THEME_LIGHT,
                    "Light",
                    self.cfg.theme == ThemeMode::Light,
                );
                append_check(
                    sub,
                    IDM_THEME_NEU_LIGHT,
                    "Neumorphic Light (Soft UI)",
                    self.cfg.theme == ThemeMode::NeumorphLight,
                );
                append_check(
                    sub,
                    IDM_THEME_NEU_DARK,
                    "Neumorphic Dark (Soft UI)",
                    self.cfg.theme == ThemeMode::NeumorphDark,
                );
                append_check(
                    sub,
                    IDM_THEME_WARM_SAKURA,
                    "Warm Sakura",
                    self.cfg.theme == ThemeMode::WarmSakura,
                );
                append_check(
                    sub,
                    IDM_THEME_SOFT_MINT,
                    "Soft Mint",
                    self.cfg.theme == ThemeMode::SoftMint,
                );
                append_submenu(menu, sub, "Theme");
            }

            // Units submenu
            if let Ok(sub) = CreatePopupMenu() {
                append_check(
                    sub,
                    IDM_UNIT_AUTO,
                    "Auto (B / KB / MB / GB)",
                    self.cfg.units == UnitMode::Auto,
                );
                append_check(
                    sub,
                    IDM_UNIT_KB,
                    "Always KB/s",
                    self.cfg.units == UnitMode::Kb,
                );
                append_check(
                    sub,
                    IDM_UNIT_MB,
                    "Always MB/s",
                    self.cfg.units == UnitMode::Mb,
                );
                append_submenu(menu, sub, "Units");
            }

            // Opacity submenu
            if let Ok(sub) = CreatePopupMenu() {
                append_check(sub, IDM_OPACITY_100, "100%", self.cfg.opacity == 100);
                append_check(sub, IDM_OPACITY_90, "92% (Default)", self.cfg.opacity == 92);
                append_check(sub, IDM_OPACITY_80, "80%", self.cfg.opacity == 80);
                append_check(sub, IDM_OPACITY_65, "65%", self.cfg.opacity == 65);
                append_submenu(menu, sub, "Opacity");
            }

            // Refresh Rate submenu
            if let Ok(sub) = CreatePopupMenu() {
                append_check(sub, IDM_RATE_500, "0.5 seconds", self.cfg.refresh_ms == 500);
                append_check(sub, IDM_RATE_1000, "1 second", self.cfg.refresh_ms == 1000);
                append_check(sub, IDM_RATE_2000, "2 seconds", self.cfg.refresh_ms == 2000);
                append_submenu(menu, sub, "Refresh Rate");
            }

            // Display submenu
            if let Ok(sub) = CreatePopupMenu() {
                append_check(sub, IDM_SHOW_CPU, "Show CPU", self.cfg.show_cpu);
                append_check(sub, IDM_SHOW_RAM, "Show RAM", self.cfg.show_ram);
                append_submenu(menu, sub, "Display");
            }

            // Network Interface submenu
            self.iface_luids.clear();
            if let Ok(sub) = CreatePopupMenu() {
                append_check(
                    sub,
                    IDM_IFACE_ALL,
                    "All Active Adapters",
                    self.cfg.selected_interface_luid.is_none(),
                );
                if !s.adapters.is_empty() {
                    let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR(ptr::null()));
                }
                for (i, a) in s.adapters.iter().enumerate() {
                    if i >= 24 {
                        break;
                    }
                    let id = IDM_IFACE_BASE + i as u32;
                    let checked = self.cfg.selected_interface_luid == Some(a.luid);
                    append_check(sub, id, &a.name, checked);
                    self.iface_luids.push(a.luid);
                }
                append_submenu(menu, sub, "Network Adapter");
            }

            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR(ptr::null()));
            append_item(menu, IDM_OPEN_TASKMGR, "Open Task Manager", MF_STRING);
            append_check(
                menu,
                IDM_AUTOSTART,
                "Launch at Startup",
                autostart::is_enabled(),
            );
            append_item(menu, IDM_RESET_SESSION, "Reset Session Totals", MF_STRING);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR(ptr::null()));
            append_item(menu, IDM_EXIT, "Exit", MF_STRING);

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let cmd = TrackPopupMenuEx(
                menu,
                (TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON | TPM_RETURNCMD).0,
                pt.x,
                pt.y,
                self.hwnd,
                None,
            );
            let _ = PostMessageW(Some(self.hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);

            if cmd.0 > 0 {
                self.handle_command(cmd.0 as u32);
            }
        }
    }

    fn handle_command(&mut self, id: u32) {
        match id {
            IDM_DOCK_BOTTOM_RIGHT | IDM_RESET_POS => {
                self.cfg.dock = DockCorner::BottomRight;
                self.cfg.save();
                self.update_position_and_render();
            }
            IDM_DOCK_BOTTOM_LEFT => {
                self.cfg.dock = DockCorner::BottomLeft;
                self.cfg.save();
                self.update_position_and_render();
            }
            IDM_DOCK_TOP_RIGHT => {
                self.cfg.dock = DockCorner::TopRight;
                self.cfg.save();
                self.update_position_and_render();
            }
            IDM_LOCK => {
                self.cfg.locked = !self.cfg.locked;
                self.cfg.save();
            }
            IDM_AUTO_HIDE_FS => {
                self.cfg.auto_hide_fullscreen = !self.cfg.auto_hide_fullscreen;
                self.cfg.save();
                if !self.cfg.auto_hide_fullscreen {
                    self.hidden_by_fullscreen = false;
                    self.apply_visibility();
                }
            }
            IDM_BROWSE_SKINS => {
                gallery::open_or_focus(
                    self.cfg.clone(),
                    self.metrics.snapshot.clone(),
                    0,
                    on_gallery_action,
                );
            }
            IDM_OPEN_DISPLAY_SETTINGS => {
                gallery::open_or_focus(
                    self.cfg.clone(),
                    self.metrics.snapshot.clone(),
                    1,
                    on_gallery_action,
                );
            }
            IDM_OPEN_TASKBAR_SETTINGS => {
                gallery::open_or_focus(
                    self.cfg.clone(),
                    self.metrics.snapshot.clone(),
                    2,
                    on_gallery_action,
                );
            }
            IDM_OPEN_FONT_SETTINGS => {
                gallery::open_or_focus(
                    self.cfg.clone(),
                    self.metrics.snapshot.clone(),
                    3,
                    on_gallery_action,
                );
            }
            IDM_TOGGLE_TASKBAR => {
                self.cfg.show_taskbar_wnd = !self.cfg.show_taskbar_wnd;
                self.cfg.save();
                self.update_taskbar();
                gallery::sync_state(self.cfg.clone(), self.metrics.snapshot.clone());
            }
            IDM_SKIN_COMPACT_BAR => {
                self.cfg.skin = SkinKind::CompactBar;
                self.cfg.save();
                self.update_position_and_render();
            }
            IDM_SKIN_DUAL_ROW => {
                self.cfg.skin = SkinKind::DualRow;
                self.cfg.save();
                self.update_position_and_render();
            }
            IDM_SKIN_MINIMAL_NET => {
                self.cfg.skin = SkinKind::MinimalNet;
                self.cfg.save();
                self.update_position_and_render();
            }
            IDM_SKIN_VERTICAL_CARD => {
                self.cfg.skin = SkinKind::VerticalCard;
                self.cfg.save();
                self.update_position_and_render();
            }
            IDM_SKIN_TELEMETRY_GRAPH => {
                self.cfg.skin = SkinKind::TelemetryGraph;
                self.cfg.save();
                self.update_position_and_render();
            }
            IDM_SKIN_CLASSIC_GRID => {
                self.cfg.skin = SkinKind::ClassicGrid;
                self.cfg.save();
                self.update_position_and_render();
            }
            IDM_SKIN_METRO_TILES => {
                self.cfg.skin = SkinKind::MetroTiles;
                self.cfg.save();
                self.update_position_and_render();
            }
            IDM_SKIN_BLUEPRINT_HUD => {
                self.cfg.skin = SkinKind::BlueprintHud;
                self.cfg.save();
                self.update_position_and_render();
            }
            IDM_SKIN_FLUENT_BLUE => {
                self.cfg.skin = SkinKind::FluentBlue;
                self.cfg.save();
                self.update_position_and_render();
            }
            IDM_SKIN_RADIAL_GAUGES => {
                self.cfg.skin = SkinKind::RadialGauges;
                self.cfg.save();
                self.update_position_and_render();
            }
            IDM_STYLE_SLATE => {
                self.cfg.color_style = ColorStyle::Slate;
                self.cfg.save();
                self.render();
            }
            IDM_STYLE_MONO => {
                self.cfg.color_style = ColorStyle::Monochrome;
                self.cfg.save();
                self.render();
            }
            IDM_STYLE_EMERALD => {
                self.cfg.color_style = ColorStyle::Emerald;
                self.cfg.save();
                self.render();
            }
            IDM_STYLE_AMBER => {
                self.cfg.color_style = ColorStyle::Amber;
                self.cfg.save();
                self.render();
            }
            IDM_STYLE_OCEAN => {
                self.cfg.color_style = ColorStyle::Ocean;
                self.cfg.save();
                self.render();
            }
            IDM_STYLE_SUNSET => {
                self.cfg.color_style = ColorStyle::Sunset;
                self.cfg.save();
                self.render();
            }
            IDM_THEME_SYSTEM => {
                self.cfg.theme = ThemeMode::System;
                self.cfg.save();
                self.render();
            }
            IDM_THEME_DARK => {
                self.cfg.theme = ThemeMode::Dark;
                self.cfg.save();
                self.render();
            }
            IDM_THEME_LIGHT => {
                self.cfg.theme = ThemeMode::Light;
                self.cfg.save();
                self.render();
            }
            IDM_THEME_NEU_LIGHT => {
                self.cfg.theme = ThemeMode::NeumorphLight;
                self.cfg.save();
                self.render();
            }
            IDM_THEME_NEU_DARK => {
                self.cfg.theme = ThemeMode::NeumorphDark;
                self.cfg.save();
                self.render();
            }
            IDM_THEME_WARM_SAKURA => {
                self.cfg.theme = ThemeMode::WarmSakura;
                self.cfg.save();
                self.render();
            }
            IDM_THEME_SOFT_MINT => {
                self.cfg.theme = ThemeMode::SoftMint;
                self.cfg.save();
                self.render();
            }
            IDM_UNIT_AUTO => {
                self.cfg.units = UnitMode::Auto;
                self.cfg.save();
                self.render();
            }
            IDM_UNIT_KB => {
                self.cfg.units = UnitMode::Kb;
                self.cfg.save();
                self.render();
            }
            IDM_UNIT_MB => {
                self.cfg.units = UnitMode::Mb;
                self.cfg.save();
                self.render();
            }
            IDM_OPACITY_100 => {
                self.cfg.opacity = 100;
                self.cfg.save();
                self.render();
            }
            IDM_OPACITY_90 => {
                self.cfg.opacity = 92;
                self.cfg.save();
                self.render();
            }
            IDM_OPACITY_80 => {
                self.cfg.opacity = 80;
                self.cfg.save();
                self.render();
            }
            IDM_OPACITY_65 => {
                self.cfg.opacity = 65;
                self.cfg.save();
                self.render();
            }
            IDM_RATE_500 => self.set_refresh_rate(500),
            IDM_RATE_1000 => self.set_refresh_rate(1000),
            IDM_RATE_2000 => self.set_refresh_rate(2000),
            IDM_SHOW_CPU => {
                self.cfg.show_cpu = !self.cfg.show_cpu;
                self.cfg.save();
                self.update_position_and_render();
            }
            IDM_SHOW_RAM => {
                self.cfg.show_ram = !self.cfg.show_ram;
                self.cfg.save();
                self.update_position_and_render();
            }
            IDM_IFACE_ALL => {
                self.cfg.selected_interface_luid = None;
                self.cfg.save();
                self.metrics.sample(None);
                self.render();
            }
            id if id >= IDM_IFACE_BASE && id < IDM_IFACE_BASE + 24 => {
                let idx = (id - IDM_IFACE_BASE) as usize;
                if let Some(&luid) = self.iface_luids.get(idx) {
                    self.cfg.selected_interface_luid = Some(luid);
                    self.cfg.save();
                    self.metrics.sample(Some(luid));
                    self.render();
                }
            }
            IDM_OPEN_TASKMGR => open_task_manager(),
            IDM_AUTOSTART => {
                let next = !autostart::is_enabled();
                autostart::set_enabled(next);
            }
            IDM_RESET_SESSION => {
                self.metrics.reset_session();
            }
            IDM_TOGGLE_VISIBLE => {
                self.cfg.widget_visible = !self.cfg.widget_visible;
                self.cfg.save();
                self.hidden_by_fullscreen = false;
                self.apply_visibility();
                if self.cfg.widget_visible {
                    self.render();
                }
            }
            IDM_EXIT => unsafe {
                PostQuitMessage(0);
            },
            _ => {}
        }
    }
}

fn on_gallery_action(action: GalleryAction) {
    APP.with(|cell| {
        if let Ok(mut guard) = cell.try_borrow_mut()
            && let Some(st) = guard.as_mut()
        {
            let mut need_reposition = false;
            match action {
                GalleryAction::SwitchTab(_) => return,
                GalleryAction::SelectSkin(skin) => {
                    st.cfg.skin = skin;
                    need_reposition = true;
                }
                GalleryAction::SelectColor(color) => {
                    st.cfg.color_style = color;
                }
                GalleryAction::SelectTheme(mode) => {
                    st.cfg.theme = mode;
                }
                GalleryAction::ToggleMainWindow => {
                    st.cfg.widget_visible = !st.cfg.widget_visible;
                    st.hidden_by_fullscreen = false;
                    st.apply_visibility();
                }
                GalleryAction::ToggleTaskbarWindow => {
                    st.cfg.show_taskbar_wnd = !st.cfg.show_taskbar_wnd;
                }
                GalleryAction::SetTaskbarLayout(layout) => {
                    st.cfg.taskbar_layout = layout;
                }
                GalleryAction::SetTaskbarBg(bg) => {
                    st.cfg.taskbar_bg_mode = bg;
                }
                GalleryAction::SetTaskbarColor(cm) => {
                    st.cfg.taskbar_color_mode = cm;
                }
                GalleryAction::ToggleTaskbarBorder => {
                    st.cfg.taskbar_show_border = !st.cfg.taskbar_show_border;
                }
                GalleryAction::ToggleTaskbarMeters => {
                    st.cfg.taskbar_show_meters = !st.cfg.taskbar_show_meters;
                }
                GalleryAction::SetTaskbarGap(g) => {
                    st.cfg.taskbar_gap_px = g.clamp(2, 24);
                }
                GalleryAction::StepTaskbarFontSize(delta) => {
                    st.cfg.taskbar_font_size = (st.cfg.taskbar_font_size + delta).clamp(8.5, 15.0);
                }
                GalleryAction::ToggleTaskbarCpu => {
                    st.cfg.taskbar_show_cpu = !st.cfg.taskbar_show_cpu;
                }
                GalleryAction::ToggleTaskbarRam => {
                    st.cfg.taskbar_show_ram = !st.cfg.taskbar_show_ram;
                }
                GalleryAction::SetUnitMode(u) => {
                    st.cfg.units = u;
                    need_reposition = true;
                }
                GalleryAction::SetUnitBytes(bytes) => {
                    st.cfg.unit_bytes = bytes;
                    need_reposition = true;
                }
                GalleryAction::SetDecimals(d) => {
                    st.cfg.decimal_places = d.min(3);
                    need_reposition = true;
                }
                GalleryAction::ToggleShowUnit => {
                    st.cfg.show_unit = !st.cfg.show_unit;
                    need_reposition = true;
                }
                GalleryAction::ToggleShortUnit => {
                    st.cfg.short_unit = !st.cfg.short_unit;
                    need_reposition = true;
                }
                GalleryAction::ToggleSpaceUnit => {
                    st.cfg.space_before_unit = !st.cfg.space_before_unit;
                    need_reposition = true;
                }
                GalleryAction::ToggleSwapUpDown => {
                    st.cfg.swap_up_down = !st.cfg.swap_up_down;
                }
                GalleryAction::ToggleCpu => {
                    st.cfg.show_cpu = !st.cfg.show_cpu;
                    need_reposition = true;
                }
                GalleryAction::ToggleRam => {
                    st.cfg.show_ram = !st.cfg.show_ram;
                    need_reposition = true;
                }
                GalleryAction::ToggleLock => {
                    st.cfg.locked = !st.cfg.locked;
                }
                GalleryAction::ToggleAutoHideFs => {
                    st.cfg.auto_hide_fullscreen = !st.cfg.auto_hide_fullscreen;
                    if !st.cfg.auto_hide_fullscreen {
                        st.hidden_by_fullscreen = false;
                        st.apply_visibility();
                    }
                }
                GalleryAction::ToggleAutostart => {
                    let next = !autostart::is_enabled();
                    autostart::set_enabled(next);
                }
                GalleryAction::SetRefreshMs(ms) => {
                    st.set_refresh_rate(ms);
                }
                GalleryAction::SetOpacity(op) => {
                    st.cfg.opacity = op;
                }
                GalleryAction::StepFontSize(delta) => {
                    st.cfg.font_size = (st.cfg.font_size + delta).clamp(8.5, 18.0);
                    need_reposition = true;
                }
                GalleryAction::SetFontWeight(w) => {
                    st.cfg.font_weight = w;
                    need_reposition = true;
                }
                GalleryAction::ToggleFontItalic => {
                    st.cfg.font_italic = !st.cfg.font_italic;
                }
                GalleryAction::SetFontFamily(fam) => {
                    st.cfg.font_family = fam;
                    need_reposition = true;
                }
            }
            st.cfg.save();
            if st.cfg.widget_visible && !st.hidden_by_fullscreen {
                if need_reposition {
                    st.update_position_and_render();
                } else {
                    st.render();
                }
            }
            st.update_taskbar();
            gallery::sync_state(st.cfg.clone(), st.metrics.snapshot.clone());
        }
    });
}

extern "system" fn taskbar_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => {
            APP.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut()
                    && let Some(st) = guard.as_mut()
                {
                    if !st.tb_hovered {
                        st.tb_hovered = true;
                        st.update_taskbar();
                    }
                    if !st.tb_tracking {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        if unsafe { TrackMouseEvent(&mut tme) }.is_ok() {
                            st.tb_tracking = true;
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE_CODE => {
            APP.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut()
                    && let Some(st) = guard.as_mut()
                {
                    st.tb_tracking = false;
                    if st.tb_hovered {
                        st.tb_hovered = false;
                        st.update_taskbar();
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            open_task_manager();
            LRESULT(0)
        }
        WM_RBUTTONUP | WM_CONTEXTMENU => {
            APP.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut()
                    && let Some(st) = guard.as_mut()
                {
                    st.show_context_menu();
                }
            });
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn compute_position(hwnd: HWND, cfg: &Config, dpi: u32) -> (i32, i32) {
    let (w, h) = pixel_size(cfg, dpi);
    let margin = (DOCK_MARGIN_DIP * (dpi as f32 / 96.0)).round() as i32;

    if cfg.dock == DockCorner::Custom {
        // Keep custom position clamped inside its nearest monitor's work area.
        let pt = POINT {
            x: cfg.custom_x + w / 2,
            y: cfg.custom_y + h / 2,
        };
        let mon = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
        let wa = monitor_work_area(mon);
        let x = cfg.custom_x.clamp(wa.left, (wa.right - w).max(wa.left));
        let y = cfg.custom_y.clamp(wa.top, (wa.bottom - h).max(wa.top));
        return (x, y);
    }

    let mon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let wa = monitor_work_area(mon);

    match cfg.dock {
        DockCorner::BottomRight | DockCorner::Custom => (wa.right - w - margin, wa.bottom - h - margin),
        DockCorner::BottomLeft => (wa.left + margin, wa.bottom - h - margin),
        DockCorner::TopRight => (wa.right - w - margin, wa.top + margin),
    }
}

fn snap_to_work_area(x: i32, y: i32, w: i32, h: i32, dpi: u32) -> (i32, i32) {
    let margin = (DOCK_MARGIN_DIP * (dpi as f32 / 96.0)).round() as i32;
    let pt = POINT {
        x: x + w / 2,
        y: y + h / 2,
    };
    let mon = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
    let wa = monitor_work_area(mon);

    let mut nx = x;
    let mut ny = y;

    if (nx - (wa.left + margin)).abs() <= SNAP_THRESHOLD_PX {
        nx = wa.left + margin;
    } else if (nx - (wa.right - w - margin)).abs() <= SNAP_THRESHOLD_PX {
        nx = wa.right - w - margin;
    }
    if (ny - (wa.top + margin)).abs() <= SNAP_THRESHOLD_PX {
        ny = wa.top + margin;
    } else if (ny - (wa.bottom - h - margin)).abs() <= SNAP_THRESHOLD_PX {
        ny = wa.bottom - h - margin;
    }

    (
        nx.clamp(wa.left, (wa.right - w).max(wa.left)),
        ny.clamp(wa.top, (wa.bottom - h).max(wa.top)),
    )
}

fn monitor_work_area(mon: windows::Win32::Graphics::Gdi::HMONITOR) -> RECT {
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetMonitorInfoW(mon, &mut mi) }.as_bool() {
        mi.rcWork
    } else {
        RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        }
    }
}

fn open_task_manager() {
    unsafe {
        let _ = ShellExecuteW(
            None,
            w!("open"),
            w!("taskmgr.exe"),
            None,
            None,
            windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
        );
    }
}

fn write_wide_buf(dst: &mut [u16], text: &str) {
    dst.fill(0);
    let max = dst.len().saturating_sub(1);
    for (i, ch) in text.encode_utf16().take(max).enumerate() {
        dst[i] = ch;
    }
}

unsafe fn append_item(
    menu: windows::Win32::UI::WindowsAndMessaging::HMENU,
    id: u32,
    text: &str,
    flags: windows::Win32::UI::WindowsAndMessaging::MENU_ITEM_FLAGS,
) {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let _ = AppendMenuW(menu, flags, id as usize, PCWSTR(wide.as_ptr()));
    }
}

unsafe fn append_check(
    menu: windows::Win32::UI::WindowsAndMessaging::HMENU,
    id: u32,
    text: &str,
    checked: bool,
) {
    let flag = MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED };
    unsafe { append_item(menu, id, text, flag) };
}

unsafe fn append_submenu(
    parent: windows::Win32::UI::WindowsAndMessaging::HMENU,
    sub: windows::Win32::UI::WindowsAndMessaging::HMENU,
    text: &str,
) {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let _ = AppendMenuW(parent, MF_POPUP, sub.0 as usize, PCWSTR(wide.as_ptr()));
    }
}

const WM_MOUSELEAVE_CODE: u32 = 0x02A3;

extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // Compare registered messages via atomics — never borrow RefCell on arbitrary Win32 messages!
    let tb_msg = TASKBAR_CREATED_MSG.load(Ordering::Relaxed);
    if tb_msg != 0 && msg == tb_msg {
        APP.with(|cell| {
            if let Ok(guard) = cell.try_borrow()
                && let Some(st) = guard.as_ref()
            {
                st.add_tray_icon();
            }
        });
        return LRESULT(0);
    }
    let show_msg = SHOW_WIDGET_MSG.load(Ordering::Relaxed);
    if show_msg != 0 && msg == show_msg {
        APP.with(|cell| {
            if let Ok(mut guard) = cell.try_borrow_mut()
                && let Some(st) = guard.as_mut()
            {
                st.reveal_widget();
            }
        });
        return LRESULT(0);
    }
    let gallery_msg = OPEN_GALLERY_MSG.load(Ordering::Relaxed);
    if gallery_msg != 0 && msg == gallery_msg {
        let snapshot = APP.with(|cell| {
            cell.try_borrow()
                .ok()
                .and_then(|g| g.as_ref().map(|s| (s.cfg.clone(), s.metrics.snapshot.clone())))
        });
        if let Some((cfg, snap)) = snapshot {
            gallery::open_or_focus(cfg, snap, 0, on_gallery_action);
        }
        return LRESULT(0);
    }

    match msg {
        WM_TIMER => {
            if wparam.0 == TIMER_TICK_ID {
                APP.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut()
                        && let Some(st) = guard.as_mut()
                    {
                        st.on_tick();
                    }
                });
            }
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            APP.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut()
                    && let Some(st) = guard.as_mut()
                {
                    st.update_tray_icon();
                    st.render();
                    if st.cfg.dock != DockCorner::Custom {
                        st.update_position_and_render();
                    }
                }
            });
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            APP.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut()
                    && let Some(st) = guard.as_mut()
                {
                    st.update_position_and_render();
                }
            });
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = (wparam.0 & 0xFFFF) as u32;
            APP.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut()
                    && let Some(st) = guard.as_mut()
                {
                    st.dpi = new_dpi.max(96);
                    st.renderer.set_dpi(st.dpi);
                    st.update_position_and_render();
                }
            });
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            APP.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut()
                    && let Some(st) = guard.as_mut()
                {
                    if st.dragging {
                        let mut pt = POINT::default();
                        let _ = unsafe { GetCursorPos(&mut pt) };
                        let (w, h) = pixel_size(&st.cfg, st.dpi);
                        let (nx, ny) = snap_to_work_area(
                            pt.x - st.drag_offset_x,
                            pt.y - st.drag_offset_y,
                            w,
                            h,
                            st.dpi,
                        );
                        st.pos_x = nx;
                        st.pos_y = ny;
                        unsafe {
                            let _ = SetWindowPos(
                                hwnd,
                                None,
                                nx,
                                ny,
                                0,
                                0,
                                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                            );
                        }
                    } else if !st.hovered {
                        st.hovered = true;
                        st.render();
                    }
                    if !st.tracking_mouse {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        if unsafe { TrackMouseEvent(&mut tme) }.is_ok() {
                            st.tracking_mouse = true;
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE_CODE => {
            APP.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut()
                    && let Some(st) = guard.as_mut()
                {
                    st.tracking_mouse = false;
                    if st.hovered && !st.dragging {
                        st.hovered = false;
                        st.render();
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            APP.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut()
                    && let Some(st) = guard.as_mut()
                    && !st.cfg.locked
                {
                    let mut pt = POINT::default();
                    let _ = unsafe { GetCursorPos(&mut pt) };
                    let mut wr = RECT::default();
                    let _ = unsafe { GetWindowRect(hwnd, &mut wr) };
                    st.dragging = true;
                    st.drag_offset_x = pt.x - wr.left;
                    st.drag_offset_y = pt.y - wr.top;
                    unsafe {
                        SetCapture(hwnd);
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            APP.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut()
                    && let Some(st) = guard.as_mut()
                    && st.dragging
                {
                    st.dragging = false;
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                    st.cfg.dock = DockCorner::Custom;
                    st.cfg.custom_x = st.pos_x;
                    st.cfg.custom_y = st.pos_y;
                    st.cfg.save();
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            open_task_manager();
            LRESULT(0)
        }
        WM_RBUTTONUP | WM_CONTEXTMENU => {
            APP.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut()
                    && let Some(st) = guard.as_mut()
                {
                    st.show_context_menu();
                }
            });
            LRESULT(0)
        }
        WM_TRAYICON => {
            let ev = (lparam.0 & 0xFFFF) as u32;
            match ev {
                WM_RBUTTONUP | WM_CONTEXTMENU => {
                    APP.with(|cell| {
                        if let Ok(mut guard) = cell.try_borrow_mut()
                            && let Some(st) = guard.as_mut()
                        {
                            st.show_context_menu();
                        }
                    });
                }
                WM_LBUTTONUP => {
                    APP.with(|cell| {
                        if let Ok(mut guard) = cell.try_borrow_mut()
                            && let Some(st) = guard.as_mut()
                        {
                            st.reveal_widget();
                        }
                    });
                }
                WM_LBUTTONDBLCLK => {
                    open_task_manager();
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            APP.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut()
                    && let Some(st) = guard.as_mut()
                {
                    unsafe {
                        let _ = KillTimer(Some(hwnd), TIMER_TICK_ID);
                    }
                    st.remove_tray_icon();
                }
            });
            unsafe {
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
