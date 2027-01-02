use crate::autostart;
use crate::config::{Config, DockCorner, RenderMode};
use crate::fullscreen::is_fullscreen_on_widget_monitor;
use crate::history::HistoryTracker;
use crate::lite_renderer::{LiteRenderer, create_lite_tray_icon};
use crate::lite_skins;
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
    AppendMenuW, CS_DBLCLKS, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyMenu, DispatchMessageW, GetCursorPos, GetMessageW, GetWindowRect, HICON, HWND_TOPMOST,
    KillTimer, LoadCursorW, MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED,
    MSG, PostMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SW_HIDE,
    SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetForegroundWindow,
    SetTimer, SetWindowPos, ShowWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenuEx, TranslateMessage, WM_APP, WM_CONTEXTMENU, WM_DESTROY,
    WM_DISPLAYCHANGE, WM_DPICHANGED, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_NULL, WM_RBUTTONUP, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCWSTR, w};

const CLASS_NAME: PCWSTR = w!("TrafficMonitorRsClass");
const TASKBAR_CLASS_NAME: PCWSTR = w!("TrafficMonitorRsTaskbarClass");
const TIMER_TICK_ID: usize = 1;
const WM_TRAYICON: u32 = WM_APP + 1;
const TRAY_ICON_ID: u32 = 1;
const WM_MOUSELEAVE_CODE: u32 = 0x02A3;
const WM_QUERYENDSESSION_CODE: u32 = 0x0011;
const WM_ENDSESSION_CODE: u32 = 0x0016;

// Menu command IDs
const IDM_DOCK_BOTTOM_RIGHT: u32 = 101;
const IDM_DOCK_BOTTOM_LEFT: u32 = 102;
const IDM_DOCK_TOP_RIGHT: u32 = 103;
const IDM_RESET_POS: u32 = 104;
const IDM_LOCK: u32 = 110;
const IDM_AUTO_HIDE_FS: u32 = 111;

const IDM_OPEN_SETTINGS: u32 = 270;
const IDM_OPEN_HISTORY: u32 = 271;

const IDM_OPEN_TASKMGR: u32 = 301;
const IDM_AUTOSTART: u32 = 302;
const IDM_RESET_SESSION: u32 = 303;
const IDM_TOGGLE_VISIBLE: u32 = 304;
const IDM_TOGGLE_TASKBAR: u32 = 305;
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
    history: HistoryTracker,
    // Lazy Direct2D renderers (only allocated when RenderMode::Direct2d is active)
    d2d_renderer: Option<Renderer>,
    d2d_tb_renderer: Option<Renderer>,
    // Pure Win32 GDI renderers (default — zero Direct2D/DirectWrite/WARP overhead!)
    gdi_renderer: Option<LiteRenderer>,
    gdi_tb_renderer: Option<LiteRenderer>,
    tray_icon: Option<HICON>,
    system_dark: bool,
    last_tray_tip: String,
    last_tb_pos: Option<(i32, i32)>,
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
static CLOSE_FOR_UPDATE_MSG: AtomicU32 = AtomicU32::new(0);
static CONFIG_CHANGED_MSG: AtomicU32 = AtomicU32::new(0);
static DAEMON_CONFIG_CHANGED_MSG: AtomicU32 = AtomicU32::new(0);
static FLUSH_HISTORY_MSG: AtomicU32 = AtomicU32::new(0);

thread_local! {
    static APP: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

fn notify_settings_ui() {
    let msg_id = DAEMON_CONFIG_CHANGED_MSG.load(Ordering::Relaxed);
    if msg_id == 0 {
        return;
    }
    if let Ok(h) = unsafe { windows::Win32::UI::WindowsAndMessaging::FindWindowW(w!("TrafficMonitorRsGalleryClass"), None) }
        && !h.is_invalid()
    {
        unsafe {
            let _ = PostMessageW(Some(h), msg_id, WPARAM(0), LPARAM(0));
        }
    }
}

fn spawn_settings_ui() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).arg("--settings-ui").spawn();
    }
}

fn spawn_history_ui() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe)
            .args(["--settings-ui", "--history"])
            .spawn();
    }
}

fn current_pixel_size(cfg: &Config, dpi: u32) -> (i32, i32) {
    match cfg.render_mode {
        RenderMode::Gdi => {
            let s = dpi as f32 / 96.0;
            let (lw, lh) = lite_skins::skin_logical_size(cfg);
            ((lw * s).ceil().max(1.0) as i32, (lh * s).ceil().max(1.0) as i32)
        }
        RenderMode::Direct2d => pixel_size(cfg, dpi),
    }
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

    TASKBAR_CREATED_MSG.store(unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) }, Ordering::Relaxed);
    SHOW_WIDGET_MSG.store(unsafe { RegisterWindowMessageW(w!("TrafficMonitorRs.ShowWidget")) }, Ordering::Relaxed);
    OPEN_GALLERY_MSG.store(unsafe { RegisterWindowMessageW(w!("TrafficMonitorRs.OpenGallery")) }, Ordering::Relaxed);
    CLOSE_FOR_UPDATE_MSG.store(unsafe { RegisterWindowMessageW(w!("TrafficMonitorRs.CloseForUpdate")) }, Ordering::Relaxed);
    CONFIG_CHANGED_MSG.store(unsafe { RegisterWindowMessageW(w!("TrafficMonitorRs.ConfigChanged")) }, Ordering::Relaxed);
    DAEMON_CONFIG_CHANGED_MSG.store(unsafe { RegisterWindowMessageW(w!("TrafficMonitorRs.DaemonConfigChanged")) }, Ordering::Relaxed);
    FLUSH_HISTORY_MSG.store(unsafe { RegisterWindowMessageW(w!("TrafficMonitorRs.FlushHistory")) }, Ordering::Relaxed);

    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            CLASS_NAME,
            w!("TrafficMonitor by webnex labs"),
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
            w!("TrafficMonitor by webnex labs — Taskbar"),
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
    let system_dark = system_uses_dark_theme();

    let (d2d_renderer, gdi_renderer, tray_icon) = match cfg.render_mode {
        RenderMode::Gdi => (
            None,
            if cfg.widget_visible { Some(LiteRenderer::new(dpi)) } else { None },
            create_lite_tray_icon(system_dark),
        ),
        RenderMode::Direct2d => {
            unsafe {
                let _ = windows::Win32::System::Com::CoInitializeEx(
                    None,
                    windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
                );
            }
            (
                if cfg.widget_visible { Renderer::new(dpi).ok() } else { None },
                None,
                create_tray_icon(system_dark).ok(),
            )
        }
    };

    let (pos_x, pos_y) = compute_position(hwnd, &cfg, dpi);

    let state = AppState {
        hwnd,
        tb_hwnd,
        cfg,
        metrics,
        history: HistoryTracker::new(),
        d2d_renderer,
        d2d_tb_renderer: None,
        gdi_renderer,
        gdi_tb_renderer: None,
        tray_icon,
        system_dark,
        last_tray_tip: String::new(),
        last_tb_pos: None,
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

    let mut initial_visible = false;
    let mut initial_pos = (0, 0);
    let mut initial_refresh = 1000u32;
    let mut check_on_start = false;
    APP.with(|cell| {
        if let Some(st) = cell.borrow_mut().as_mut() {
            st.add_tray_icon();
            st.update_position_and_render();
            initial_visible = st.cfg.widget_visible;
            initial_pos = (st.pos_x, st.pos_y);
            initial_refresh = st.cfg.refresh_ms;
            check_on_start = st.cfg.check_updates_on_start;
        }
    });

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

    if check_on_start {
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).arg("--check-update").spawn();
        }
    }

    if open_gallery_on_start {
        spawn_settings_ui();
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
    fn sync_backend(&mut self) {
        if !self.cfg.widget_visible {
            // Drop main-widget renderer when only the Taskbar Strip / Tray icon is active.
            self.d2d_renderer = None;
            self.gdi_renderer = None;
            if self.cfg.render_mode == RenderMode::Gdi {
                self.d2d_tb_renderer = None;
            } else {
                self.gdi_tb_renderer = None;
            }
            return;
        }
        match self.cfg.render_mode {
            RenderMode::Gdi => {
                // Drop Direct2D renderers immediately when switching to GDI.
                self.d2d_renderer = None;
                self.d2d_tb_renderer = None;
                if self.gdi_renderer.is_none() {
                    self.gdi_renderer = Some(LiteRenderer::new(self.dpi));
                }
            }
            RenderMode::Direct2d => {
                self.gdi_renderer = None;
                self.gdi_tb_renderer = None;
                if self.d2d_renderer.is_none() {
                    unsafe {
                        let _ = windows::Win32::System::Com::CoInitializeEx(
                            None,
                            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
                        );
                    }
                    self.d2d_renderer = Renderer::new(self.dpi).ok();
                }
            }
        }
    }

    fn reload_config(&mut self) {
        let prev_refresh = self.cfg.refresh_ms;
        let prev_mode = self.cfg.render_mode;
        self.cfg = Config::load();
        if self.cfg.render_mode != prev_mode {
            self.last_tb_pos = None;
        }
        self.sync_backend();
        if self.cfg.refresh_ms != prev_refresh {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_TICK_ID);
                let _ = SetTimer(Some(self.hwnd), TIMER_TICK_ID, self.cfg.refresh_ms, None);
            }
        }
        if !self.cfg.auto_hide_fullscreen {
            self.hidden_by_fullscreen = false;
        }
        self.invalidate_render_caches();
        self.update_position_and_render();
        self.apply_visibility();
        self.update_taskbar();
    }

    fn invalidate_render_caches(&mut self) {
        if let Some(r) = self.d2d_renderer.as_mut() {
            r.invalidate_cache();
        }
        if let Some(r) = self.d2d_tb_renderer.as_mut() {
            r.invalidate_cache();
        }
        if let Some(r) = self.gdi_renderer.as_mut() {
            r.invalidate();
        }
        if let Some(r) = self.gdi_tb_renderer.as_mut() {
            r.invalidate();
        }
    }

    fn add_tray_icon(&mut self) {
        let tip = self.tray_tooltip();
        let mut nid = self.base_nid();
        nid.uFlags = NIF_MESSAGE | NIF_TIP | if self.tray_icon.is_some() { NIF_ICON } else { Default::default() };
        nid.uCallbackMessage = WM_TRAYICON;
        if let Some(h) = self.tray_icon {
            nid.hIcon = h;
        }
        write_wide_buf(&mut nid.szTip, &tip);
        self.last_tray_tip = tip;
        unsafe {
            let _ = Shell_NotifyIconW(NIM_ADD, &nid);
        }
    }

    fn update_tray_icon(&mut self, theme_changed: bool) {
        let mut icon_changed = false;
        if theme_changed {
            let dark = system_uses_dark_theme();
            if dark != self.system_dark {
                self.system_dark = dark;
                if let Some(old) = self.tray_icon.take() {
                    unsafe {
                        let _ = DestroyIcon(old);
                    }
                }
                self.tray_icon = match self.cfg.render_mode {
                    RenderMode::Gdi => create_lite_tray_icon(dark),
                    RenderMode::Direct2d => create_tray_icon(dark).ok(),
                };
                icon_changed = true;
            }
        }
        let tip = self.tray_tooltip();
        if !icon_changed && tip == self.last_tray_tip {
            return;
        }
        let mut nid = self.base_nid();
        nid.uFlags = NIF_TIP | if icon_changed && self.tray_icon.is_some() { NIF_ICON } else { Default::default() };
        if icon_changed && let Some(h) = self.tray_icon {
            nid.hIcon = h;
        }
        write_wide_buf(&mut nid.szTip, &tip);
        self.last_tray_tip = tip;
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
            "TrafficMonitor by webnex labs\n↓ {down}  ↑ {up}\nCPU {:.0}%  RAM {:.0}% ({:.1}/{:.1} GB)",
            s.cpu_pct, s.ram_pct, s.ram_used_gb, s.ram_total_gb
        )
    }

    fn update_taskbar(&mut self) {
        if !self.cfg.show_taskbar_wnd {
            self.d2d_tb_renderer = None;
            self.gdi_tb_renderer = None;
            taskbar::hide_taskbar_window(self.tb_hwnd, &mut self.last_tb_pos);
            return;
        }
        match self.cfg.render_mode {
            RenderMode::Gdi => {
                self.d2d_tb_renderer = None;
                if self.gdi_tb_renderer.is_none() {
                    let dpi = unsafe { GetDpiForWindow(self.tb_hwnd) }.max(96);
                    self.gdi_tb_renderer = Some(LiteRenderer::new(dpi));
                }
                if let Some(r) = self.gdi_tb_renderer.as_mut() {
                    taskbar::update_taskbar_window_gdi(
                        self.tb_hwnd,
                        r,
                        &self.cfg,
                        &self.metrics.snapshot,
                        self.tb_hovered,
                        self.system_dark,
                        &mut self.last_tb_pos,
                    );
                }
            }
            RenderMode::Direct2d => {
                self.gdi_tb_renderer = None;
                if self.d2d_tb_renderer.is_none() {
                    let dpi = unsafe { GetDpiForWindow(self.tb_hwnd) }.max(96);
                    self.d2d_tb_renderer = Renderer::new(dpi).ok();
                }
                if let Some(r) = self.d2d_tb_renderer.as_mut() {
                    taskbar::update_taskbar_window(
                        self.tb_hwnd,
                        r,
                        &self.cfg,
                        &self.metrics.snapshot,
                        self.tb_hovered,
                        self.system_dark,
                        &mut self.last_tb_pos,
                    );
                }
            }
        }
    }

    fn render(&mut self) {
        match self.cfg.render_mode {
            RenderMode::Gdi => {
                if let Some(r) = self.gdi_renderer.as_mut() {
                    lite_skins::render_gdi_skin(
                        r,
                        self.hwnd,
                        self.pos_x,
                        self.pos_y,
                        &self.cfg,
                        &self.metrics.snapshot,
                        self.hovered,
                        self.system_dark,
                    );
                }
            }
            RenderMode::Direct2d => {
                if let Some(r) = self.d2d_renderer.as_mut() {
                    let _ = r.render_and_present(
                        self.hwnd,
                        self.pos_x,
                        self.pos_y,
                        &self.cfg,
                        &self.metrics.snapshot,
                        self.hovered,
                    );
                }
            }
        }
    }

    fn update_position_and_render(&mut self) {
        let (px, py) = compute_position(self.hwnd, &self.cfg, self.dpi);
        self.pos_x = px;
        self.pos_y = py;
        if self.cfg.widget_visible && !self.hidden_by_fullscreen {
            self.render();
        }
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
        self.sync_backend();
        self.cfg.save();
        notify_settings_ui();
        self.update_position_and_render();
        self.apply_visibility();
    }

    fn on_tick(&mut self) {
        self.metrics.sample(self.cfg.selected_interface_luid);
        let s = &self.metrics.snapshot;
        self.history
            .record_sample(s.session_rx, s.session_tx, s.down_bps, s.up_bps);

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
        self.update_tray_icon(false);
    }

    fn show_context_menu(&mut self) {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return;
            };

            let s = &self.metrics.snapshot;
            let header = format!(
                "TrafficMonitor by webnex labs  ·  ↓ {}  ↑ {}",
                format_bytes(s.session_rx),
                format_bytes(s.session_tx)
            );
            append_item(menu, 0, &header, MF_GRAYED);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR(ptr::null()));

            append_check(menu, IDM_TOGGLE_VISIBLE, "Show Main Window", self.cfg.widget_visible);
            append_check(menu, IDM_TOGGLE_TASKBAR, "Show Taskbar Window", self.cfg.show_taskbar_wnd);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR(ptr::null()));

            if let Ok(sub) = CreatePopupMenu() {
                append_check(sub, IDM_DOCK_BOTTOM_RIGHT, "Bottom Right", self.cfg.dock == DockCorner::BottomRight);
                append_check(sub, IDM_DOCK_BOTTOM_LEFT, "Bottom Left", self.cfg.dock == DockCorner::BottomLeft);
                append_check(sub, IDM_DOCK_TOP_RIGHT, "Top Right", self.cfg.dock == DockCorner::TopRight);
                let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR(ptr::null()));
                append_item(sub, IDM_RESET_POS, "Reset Position", MF_STRING);
                append_submenu(menu, sub, "Position");
            }
            append_check(menu, IDM_LOCK, "Lock Position", self.cfg.locked);
            append_check(menu, IDM_AUTO_HIDE_FS, "Auto-hide on Fullscreen", self.cfg.auto_hide_fullscreen);

            self.iface_luids.clear();
            if let Ok(sub) = CreatePopupMenu() {
                append_check(sub, IDM_IFACE_ALL, "All Active Adapters", self.cfg.selected_interface_luid.is_none());
                if !s.adapters.is_empty() {
                    let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR(ptr::null()));
                }
                for (i, a) in s.adapters.iter().enumerate().take(24) {
                    let id = IDM_IFACE_BASE + i as u32;
                    append_check(sub, id, &a.name, self.cfg.selected_interface_luid == Some(a.luid));
                    self.iface_luids.push(a.luid);
                }
                append_submenu(menu, sub, "Network Adapter");
            }

            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR(ptr::null()));
            append_item(menu, IDM_OPEN_HISTORY, "Traffic History…", MF_STRING);
            append_item(menu, IDM_OPEN_TASKMGR, "Open Task Manager", MF_STRING);
            append_check(menu, IDM_AUTOSTART, "Launch at Startup", autostart::is_enabled());
            append_item(menu, IDM_RESET_SESSION, "Reset Session Totals", MF_STRING);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR(ptr::null()));
            append_item(menu, IDM_OPEN_SETTINGS, "Settings…", MF_STRING);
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
                notify_settings_ui();
                self.update_position_and_render();
            }
            IDM_DOCK_BOTTOM_LEFT => {
                self.cfg.dock = DockCorner::BottomLeft;
                self.cfg.save();
                notify_settings_ui();
                self.update_position_and_render();
            }
            IDM_DOCK_TOP_RIGHT => {
                self.cfg.dock = DockCorner::TopRight;
                self.cfg.save();
                notify_settings_ui();
                self.update_position_and_render();
            }
            IDM_LOCK => {
                self.cfg.locked = !self.cfg.locked;
                self.cfg.save();
                notify_settings_ui();
            }
            IDM_AUTO_HIDE_FS => {
                self.cfg.auto_hide_fullscreen = !self.cfg.auto_hide_fullscreen;
                self.cfg.save();
                notify_settings_ui();
                if !self.cfg.auto_hide_fullscreen {
                    self.hidden_by_fullscreen = false;
                    self.apply_visibility();
                    if self.cfg.widget_visible {
                        self.render();
                    }
                }
            }
            IDM_OPEN_SETTINGS => spawn_settings_ui(),
            IDM_OPEN_HISTORY => spawn_history_ui(),
            IDM_TOGGLE_TASKBAR => {
                self.cfg.show_taskbar_wnd = !self.cfg.show_taskbar_wnd;
                self.cfg.save();
                notify_settings_ui();
                self.update_taskbar();
            }
            IDM_IFACE_ALL => {
                self.cfg.selected_interface_luid = None;
                self.cfg.save();
                notify_settings_ui();
                self.metrics.sample(None);
                if self.cfg.widget_visible && !self.hidden_by_fullscreen {
                    self.render();
                }
                self.update_taskbar();
            }
            id if (IDM_IFACE_BASE..IDM_IFACE_BASE + 24).contains(&id) => {
                let idx = (id - IDM_IFACE_BASE) as usize;
                if let Some(&luid) = self.iface_luids.get(idx) {
                    self.cfg.selected_interface_luid = Some(luid);
                    self.cfg.save();
                    notify_settings_ui();
                    self.metrics.sample(Some(luid));
                    if self.cfg.widget_visible && !self.hidden_by_fullscreen {
                        self.render();
                    }
                    self.update_taskbar();
                }
            }
            IDM_OPEN_TASKMGR => open_task_manager(),
            IDM_AUTOSTART => {
                let _ = autostart::set_enabled(!autostart::is_enabled());
                notify_settings_ui();
            }
            IDM_RESET_SESSION => self.metrics.reset_session(),
            IDM_TOGGLE_VISIBLE => {
                self.cfg.widget_visible = !self.cfg.widget_visible;
                self.hidden_by_fullscreen = false;
                self.sync_backend();
                self.cfg.save();
                notify_settings_ui();
                self.apply_visibility();
                if self.cfg.widget_visible {
                    self.update_position_and_render();
                }
            }
            IDM_EXIT => unsafe { PostQuitMessage(0) },
            _ => {}
        }
    }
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
    let (w, h) = current_pixel_size(cfg, dpi);
    let margin = (DOCK_MARGIN_DIP * (dpi as f32 / 96.0)).round() as i32;

    if cfg.dock == DockCorner::Custom {
        let pt = POINT { x: cfg.custom_x + w / 2, y: cfg.custom_y + h / 2 };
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
    let pt = POINT { x: x + w / 2, y: y + h / 2 };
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
        RECT { left: 0, top: 0, right: 1920, bottom: 1040 }
    }
}

fn open_task_manager() {
    unsafe {
        let _ = ShellExecuteW(None, w!("open"), w!("taskmgr.exe"), None, None, SW_SHOWNORMAL);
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

extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let tb_msg = TASKBAR_CREATED_MSG.load(Ordering::Relaxed);
    if tb_msg != 0 && msg == tb_msg {
        APP.with(|cell| {
            if let Ok(mut guard) = cell.try_borrow_mut()
                && let Some(st) = guard.as_mut()
            {
                st.add_tray_icon();
                st.last_tb_pos = None;
                st.update_taskbar();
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
    let close_upd_msg = CLOSE_FOR_UPDATE_MSG.load(Ordering::Relaxed);
    if close_upd_msg != 0 && msg == close_upd_msg {
        APP.with(|cell| {
            if let Ok(mut guard) = cell.try_borrow_mut()
                && let Some(st) = guard.as_mut()
            {
                st.history.flush();
            }
        });
        unsafe { PostQuitMessage(0) };
        return LRESULT(0);
    }
    let flush_msg = FLUSH_HISTORY_MSG.load(Ordering::Relaxed);
    if flush_msg != 0 && msg == flush_msg {
        APP.with(|cell| {
            if let Ok(mut guard) = cell.try_borrow_mut()
                && let Some(st) = guard.as_mut()
            {
                if wparam.0 == 1 {
                    st.history.reset_pending();
                } else {
                    st.history.flush();
                }
            }
        });
        return LRESULT(0);
    }
    let cfg_msg = CONFIG_CHANGED_MSG.load(Ordering::Relaxed);
    if cfg_msg != 0 && msg == cfg_msg {
        APP.with(|cell| {
            if let Ok(mut guard) = cell.try_borrow_mut()
                && let Some(st) = guard.as_mut()
            {
                st.reload_config();
            }
        });
        return LRESULT(0);
    }
    let gallery_msg = OPEN_GALLERY_MSG.load(Ordering::Relaxed);
    if gallery_msg != 0 && msg == gallery_msg {
        spawn_settings_ui();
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
                    st.update_tray_icon(true);
                    st.invalidate_render_caches();
                    if st.cfg.dock != DockCorner::Custom {
                        st.update_position_and_render();
                    } else if st.cfg.widget_visible && !st.hidden_by_fullscreen {
                        st.render();
                    }
                    st.update_taskbar();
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
                    if let Some(r) = st.d2d_renderer.as_mut() {
                        r.set_dpi(st.dpi);
                    }
                    if let Some(r) = st.gdi_renderer.as_mut() {
                        r.set_dpi(st.dpi);
                    }
                    st.update_position_and_render();
                    st.update_taskbar();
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
                        let (w, h) = current_pixel_size(&st.cfg, st.dpi);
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
                            let _ = SetWindowPos(hwnd, None, nx, ny, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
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
                    unsafe { SetCapture(hwnd) };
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
                    unsafe { let _ = ReleaseCapture(); }
                    st.cfg.dock = DockCorner::Custom;
                    st.cfg.custom_x = st.pos_x;
                    st.cfg.custom_y = st.pos_y;
                    st.cfg.save();
                    notify_settings_ui();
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
            match (lparam.0 & 0xFFFF) as u32 {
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
                WM_LBUTTONDBLCLK => open_task_manager(),
                _ => {}
            }
            LRESULT(0)
        }
        WM_QUERYENDSESSION_CODE => LRESULT(1),
        WM_ENDSESSION_CODE => {
            if wparam.0 != 0 {
                APP.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut()
                        && let Some(st) = guard.as_mut()
                    {
                        st.history.flush();
                    }
                });
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            APP.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut()
                    && let Some(st) = guard.as_mut()
                {
                    unsafe { let _ = KillTimer(Some(hwnd), TIMER_TICK_ID); }
                    st.history.flush();
                    st.remove_tray_icon();
                }
            });
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
