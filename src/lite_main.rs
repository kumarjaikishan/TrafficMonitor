#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod autostart;
mod config;
mod fullscreen;
mod lite_renderer;
mod metrics;

use config::{Config, DockCorner, SkinKind, TaskbarBgMode, TaskbarLayout, ThemeMode, UnitMode};
use fullscreen::is_fullscreen_on_widget_monitor;
use lite_renderer::{LiteLayout, LiteRenderer, create_lite_tray_icon, system_uses_dark};
use metrics::{MetricsCollector, format_bytes, format_speed_cfg};
use std::cell::RefCell;
use std::ptr;
use std::sync::atomic::{AtomicU32, Ordering};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    Shell_NotifyIconW, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CS_DBLCLKS, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyMenu, DispatchMessageW, FindWindowExW, FindWindowW, GW_HWNDPREV, GWLP_HWNDPARENT,
    GetCursorPos, GetMessageW, GetWindow, GetWindowLongPtrW, GetWindowRect, HICON, HMENU,
    HWND_TOPMOST, IsWindowVisible, KillTimer, LoadCursorW, MENU_ITEM_FLAGS, MF_CHECKED, MF_GRAYED,
    MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, PostMessageW, PostQuitMessage,
    RegisterClassExW, RegisterWindowMessageW, SW_HIDE, SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetForegroundWindow, SetTimer, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    TrackPopupMenuEx, TranslateMessage, WM_APP, WM_CONTEXTMENU, WM_DESTROY, WM_DISPLAYCHANGE,
    WM_DPICHANGED, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NULL,
    WM_RBUTTONUP, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCWSTR, w};

const CLASS_NAME: PCWSTR = w!("TrafficMonitorRsLiteClass");
const TB_CLASS_NAME: PCWSTR = w!("TrafficMonitorRsLiteTaskbarClass");
const TIMER_ID: usize = 1;
const WM_TRAY: u32 = WM_APP + 1;
const WM_MOUSELEAVE_CODE: u32 = 0x02A3;
const TRAY_ID: u32 = 1;

const IDM_SHOW_MAIN: u32 = 1;
const IDM_SHOW_TB: u32 = 2;

const IDM_COMPACT: u32 = 10;
const IDM_DUALROW: u32 = 11;
const IDM_CPU: u32 = 12;
const IDM_RAM: u32 = 13;
const IDM_TEXT_LABELS: u32 = 14;
const IDM_SWAP_UD: u32 = 15;

const IDM_TB_DUAL: u32 = 16;
const IDM_TB_SINGLE: u32 = 17;
const IDM_TB_CPU: u32 = 18;
const IDM_TB_RAM: u32 = 19;
const IDM_TB_TEXT_LABELS: u32 = 74;
const IDM_TB_SWAP_UD: u32 = 75;
const IDM_TB_BG_NONE: u32 = 70;
const IDM_TB_BG_HOVER: u32 = 71;
const IDM_TB_BG_FROSTED: u32 = 72;
const IDM_TB_BG_SOLID: u32 = 73;

const IDM_THEME_SYS: u32 = 20;
const IDM_THEME_DARK: u32 = 21;
const IDM_THEME_LIGHT: u32 = 22;
const IDM_THEME_SAKURA: u32 = 23;
const IDM_THEME_MINT: u32 = 24;

const IDM_UNIT_AUTO: u32 = 30;
const IDM_UNIT_KB: u32 = 31;
const IDM_UNIT_MB: u32 = 32;
const IDM_UNIT_BYTES: u32 = 33;
const IDM_UNIT_BITS: u32 = 34;
const IDM_DEC_BASE: u32 = 40; // 40..=43

const IDM_POS_BR: u32 = 50;
const IDM_POS_BL: u32 = 51;
const IDM_POS_TR: u32 = 52;
const IDM_LOCK: u32 = 53;
const IDM_AUTOHIDE: u32 = 54;

const IDM_TASKMGR: u32 = 60;
const IDM_AUTOSTART: u32 = 61;
const IDM_RESET: u32 = 62;
const IDM_EXIT: u32 = 69;

const IDM_IFACE_ALL: u32 = 100;
const IDM_IFACE_BASE: u32 = 101;

const DOCK_MARGIN_DIP: f32 = 8.0;
const SNAP_PX: i32 = 12;

static TB_CREATED_MSG: AtomicU32 = AtomicU32::new(0);

struct LiteState {
    hwnd: HWND,
    tb_hwnd: HWND,
    cfg: Config,
    layout: LiteLayout,
    metrics: MetricsCollector,
    renderer: LiteRenderer,
    tb_renderer: Option<LiteRenderer>,
    tray_icon: Option<HICON>,
    sys_dark: bool,
    last_tip: String,
    last_tb_pos: Option<(i32, i32)>,
    dpi: u32,
    pos_x: i32,
    pos_y: i32,
    hovered: bool,
    tb_hovered: bool,
    tb_tracking: bool,
    tracking: bool,
    dragging: bool,
    drag_ox: i32,
    drag_oy: i32,
    hidden_fs: bool,
    iface_luids: Vec<u64>,
}

thread_local! {
    static STATE: RefCell<Option<LiteState>> = const { RefCell::new(None) };
}

fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let Ok(handle) = (unsafe { CreateMutexW(None, true, w!("Local\\TrafficMonitorRs.UltraLite.SingleInstance")) }) else {
        return;
    };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe { let _ = CloseHandle(handle); }
        return;
    }

    let _ = run();

    unsafe { let _ = CloseHandle(handle); }
}

fn run() -> windows::core::Result<()> {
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
    let tb_wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_DBLCLKS,
        lpfnWndProc: Some(tb_wnd_proc),
        hInstance: instance.into(),
        hCursor: cursor,
        lpszClassName: TB_CLASS_NAME,
        ..Default::default()
    };
    unsafe {
        RegisterClassExW(&wc);
        RegisterClassExW(&tb_wc);
    }
    TB_CREATED_MSG.store(unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) }, Ordering::Relaxed);

    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            CLASS_NAME,
            w!("TrafficMonitor UltraLite"),
            WS_POPUP,
            0, 0, 100, 30,
            None, None, Some(instance.into()), None,
        )?
    };
    let tb_hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            TB_CLASS_NAME,
            w!("TrafficMonitor UltraLite — Taskbar"),
            WS_POPUP,
            0, 0, 100, 30,
            None, None, Some(instance.into()), None,
        )?
    };

    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    let cfg = Config::load();
    let layout = if cfg.skin == SkinKind::DualRow { LiteLayout::DualRow } else { LiteLayout::CompactBar };
    let sys_dark = system_uses_dark();
    let tray_icon = create_lite_tray_icon(sys_dark);
    let renderer = LiteRenderer::new(dpi);
    let (pos_x, pos_y) = compute_pos(hwnd, &cfg, layout, &renderer);
    let refresh_ms = cfg.refresh_ms;
    let init_visible = cfg.widget_visible;

    STATE.with(|c| {
        *c.borrow_mut() = Some(LiteState {
            hwnd,
            tb_hwnd,
            cfg,
            layout,
            metrics: MetricsCollector::new(),
            renderer,
            tb_renderer: None,
            tray_icon,
            sys_dark,
            last_tip: String::new(),
            last_tb_pos: None,
            dpi,
            pos_x,
            pos_y,
            hovered: false,
            tb_hovered: false,
            tb_tracking: false,
            tracking: false,
            dragging: false,
            drag_ox: 0,
            drag_oy: 0,
            hidden_fs: false,
            iface_luids: Vec::new(),
        });
    });

    STATE.with(|c| {
        if let Some(st) = c.borrow_mut().as_mut() {
            st.add_tray();
            st.render();
        }
    });

    if init_visible {
        unsafe {
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), pos_x, pos_y, 0, 0, SWP_NOACTIVATE | SWP_NOSIZE | SWP_SHOWWINDOW);
        }
    }
    unsafe {
        let _ = SetTimer(Some(hwnd), TIMER_ID, refresh_ms, None);
    }

    STATE.with(|c| {
        if let Ok(mut g) = c.try_borrow_mut() && let Some(st) = g.as_mut() {
            st.update_taskbar();
        }
    });

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

impl LiteState {
    fn base_nid(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: TRAY_ID,
            ..Default::default()
        }
    }

    fn tooltip(&self) -> String {
        let s = &self.metrics.snapshot;
        format!(
            "TrafficMonitor UltraLite (GDI)\n↓ {}  ↑ {}\nCPU {:.0}%  RAM {:.0}%",
            format_speed_cfg(s.down_bps, &self.cfg),
            format_speed_cfg(s.up_bps, &self.cfg),
            s.cpu_pct,
            s.ram_pct
        )
    }

    fn add_tray(&mut self) {
        let tip = self.tooltip();
        let mut nid = self.base_nid();
        nid.uFlags = NIF_MESSAGE | NIF_TIP | if self.tray_icon.is_some() { NIF_ICON } else { Default::default() };
        nid.uCallbackMessage = WM_TRAY;
        if let Some(h) = self.tray_icon { nid.hIcon = h; }
        write_wide(&mut nid.szTip, &tip);
        self.last_tip = tip;
        unsafe { let _ = Shell_NotifyIconW(NIM_ADD, &nid); }
    }

    fn update_tray(&mut self, theme_changed: bool) {
        let mut icon_chg = false;
        if theme_changed {
            let d = system_uses_dark();
            if d != self.sys_dark {
                self.sys_dark = d;
                if let Some(old) = self.tray_icon.take() {
                    unsafe { let _ = DestroyIcon(old); }
                }
                self.tray_icon = create_lite_tray_icon(d);
                icon_chg = true;
            }
        }
        let tip = self.tooltip();
        if !icon_chg && tip == self.last_tip { return; }
        let mut nid = self.base_nid();
        nid.uFlags = NIF_TIP | if icon_chg && self.tray_icon.is_some() { NIF_ICON } else { Default::default() };
        if icon_chg && let Some(h) = self.tray_icon { nid.hIcon = h; }
        write_wide(&mut nid.szTip, &tip);
        self.last_tip = tip;
        unsafe { let _ = Shell_NotifyIconW(NIM_MODIFY, &nid); }
    }

    fn remove_tray(&mut self) {
        let nid = self.base_nid();
        unsafe { let _ = Shell_NotifyIconW(NIM_DELETE, &nid); }
        if let Some(h) = self.tray_icon.take() {
            unsafe { let _ = DestroyIcon(h); }
        }
    }

    fn update_taskbar(&mut self) {
        if !self.cfg.show_taskbar_wnd {
            self.tb_renderer = None;
            hide_tb(self.tb_hwnd, &mut self.last_tb_pos);
            return;
        }
        let dpi = unsafe { GetDpiForWindow(self.tb_hwnd) }.max(96);
        if self.tb_renderer.is_none() {
            self.tb_renderer = Some(LiteRenderer::new(dpi));
        }
        let Some((taskbar, x, y)) = compute_taskbar_pos(self.tb_hwnd, &self.cfg, dpi) else {
            hide_tb(self.tb_hwnd, &mut self.last_tb_pos);
            return;
        };
        if let Some(r) = self.tb_renderer.as_mut() {
            r.set_dpi(dpi);
            r.render_taskbar(self.tb_hwnd, x, y, &self.cfg, &self.metrics.snapshot, self.tb_hovered, self.sys_dark);
        }
        sync_tb_placement(self.tb_hwnd, taskbar, x, y, &mut self.last_tb_pos);
    }

    fn render(&mut self) {
        self.renderer.render(self.hwnd, self.pos_x, self.pos_y, &self.cfg, self.layout, &self.metrics.snapshot, self.hovered, self.sys_dark);
    }

    fn reposition_and_render(&mut self) {
        let (x, y) = compute_pos(self.hwnd, &self.cfg, self.layout, &self.renderer);
        self.pos_x = x;
        self.pos_y = y;
        self.renderer.invalidate();
        if self.cfg.widget_visible && !self.hidden_fs {
            self.render();
        }
    }

    fn apply_visibility(&mut self) {
        unsafe {
            if self.cfg.widget_visible && !self.hidden_fs {
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), self.pos_x, self.pos_y, 0, 0, SWP_NOACTIVATE | SWP_NOSIZE | SWP_SHOWWINDOW);
            } else {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }

    fn on_tick(&mut self) {
        self.metrics.sample(self.cfg.selected_interface_luid);
        if self.cfg.auto_hide_fullscreen && self.cfg.widget_visible {
            let fs = is_fullscreen_on_widget_monitor(self.hwnd);
            if fs != self.hidden_fs {
                self.hidden_fs = fs;
                self.apply_visibility();
            }
        } else if self.hidden_fs {
            self.hidden_fs = false;
            self.apply_visibility();
        }
        if self.cfg.widget_visible && !self.hidden_fs {
            self.render();
        }
        self.update_taskbar();
        self.update_tray(false);
    }

    fn show_menu(&mut self) {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else { return; };
            let s = &self.metrics.snapshot;
            let hdr = format!(
                "TrafficMonitor UltraLite  ·  ↓ {}  ↑ {}",
                format_bytes(s.session_rx),
                format_bytes(s.session_tx)
            );
            add_item(menu, 0, &hdr, MF_GRAYED);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR(ptr::null()));

            add_check(menu, IDM_SHOW_MAIN, "Show Main Window", self.cfg.widget_visible);
            add_check(menu, IDM_SHOW_TB, "Show Taskbar Window", self.cfg.show_taskbar_wnd);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR(ptr::null()));

            if let Ok(sub) = CreatePopupMenu() {
                add_check(sub, IDM_COMPACT, "Compact Bar", self.layout == LiteLayout::CompactBar);
                add_check(sub, IDM_DUALROW, "Dual-Row", self.layout == LiteLayout::DualRow);
                let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR(ptr::null()));
                add_check(sub, IDM_CPU, "Show CPU", self.cfg.show_cpu);
                add_check(sub, IDM_RAM, "Show RAM", self.cfg.show_ram);
                add_check(sub, IDM_TEXT_LABELS, "Use DN / UP Labels", self.cfg.use_text_labels);
                add_check(sub, IDM_SWAP_UD, "Swap ↑ / ↓ Order", self.cfg.swap_up_down);
                add_sub(menu, sub, "Main Window");
            }

            if let Ok(sub) = CreatePopupMenu() {
                add_check(sub, IDM_TB_DUAL, "2-Row Stacked", self.cfg.taskbar_layout == TaskbarLayout::DualRow);
                add_check(sub, IDM_TB_SINGLE, "Single Row", self.cfg.taskbar_layout == TaskbarLayout::SingleRow);
                let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR(ptr::null()));
                add_check(sub, IDM_TB_CPU, "Show CPU", self.cfg.taskbar_show_cpu);
                add_check(sub, IDM_TB_RAM, "Show RAM", self.cfg.taskbar_show_ram);
                add_check(sub, IDM_TB_TEXT_LABELS, "Use DN / UP Labels", self.cfg.taskbar_use_text_labels);
                add_check(sub, IDM_TB_SWAP_UD, "Swap ↑ / ↓ Order", self.cfg.taskbar_swap_up_down);
                let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR(ptr::null()));
                add_check(sub, IDM_TB_BG_NONE, "Background: None", self.cfg.taskbar_bg_mode == TaskbarBgMode::None);
                add_check(sub, IDM_TB_BG_HOVER, "Background: Hover Only", self.cfg.taskbar_bg_mode == TaskbarBgMode::Hover);
                add_check(sub, IDM_TB_BG_FROSTED, "Background: Frosted", self.cfg.taskbar_bg_mode == TaskbarBgMode::Frosted);
                add_check(sub, IDM_TB_BG_SOLID, "Background: Solid", self.cfg.taskbar_bg_mode == TaskbarBgMode::Solid);
                add_sub(menu, sub, "Taskbar Options");
            }

            if let Ok(sub) = CreatePopupMenu() {
                add_check(sub, IDM_THEME_SYS, "System", self.cfg.theme == ThemeMode::System);
                add_check(sub, IDM_THEME_DARK, "Dark", self.cfg.theme == ThemeMode::Dark);
                add_check(sub, IDM_THEME_LIGHT, "Light", self.cfg.theme == ThemeMode::Light);
                add_check(sub, IDM_THEME_SAKURA, "Warm Sakura", self.cfg.theme == ThemeMode::WarmSakura);
                add_check(sub, IDM_THEME_MINT, "Soft Mint", self.cfg.theme == ThemeMode::SoftMint);
                add_sub(menu, sub, "Theme");
            }

            if let Ok(sub) = CreatePopupMenu() {
                add_check(sub, IDM_UNIT_AUTO, "Auto", self.cfg.units == UnitMode::Auto);
                add_check(sub, IDM_UNIT_KB, "KB", self.cfg.units == UnitMode::Kb);
                add_check(sub, IDM_UNIT_MB, "MB", self.cfg.units == UnitMode::Mb);
                let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR(ptr::null()));
                add_check(sub, IDM_UNIT_BYTES, "Bytes (B/s)", self.cfg.unit_bytes);
                add_check(sub, IDM_UNIT_BITS, "Bits (bps)", !self.cfg.unit_bytes);
                let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR(ptr::null()));
                for d in 0u8..=3 {
                    add_check(sub, IDM_DEC_BASE + d as u32, &format!("{d} Decimals"), self.cfg.decimal_places == d);
                }
                add_sub(menu, sub, "Units");
            }

            if let Ok(sub) = CreatePopupMenu() {
                add_check(sub, IDM_POS_BR, "Bottom Right", self.cfg.dock == DockCorner::BottomRight);
                add_check(sub, IDM_POS_BL, "Bottom Left", self.cfg.dock == DockCorner::BottomLeft);
                add_check(sub, IDM_POS_TR, "Top Right", self.cfg.dock == DockCorner::TopRight);
                add_sub(menu, sub, "Position");
            }

            self.iface_luids.clear();
            if let Ok(sub) = CreatePopupMenu() {
                add_check(sub, IDM_IFACE_ALL, "All Active Adapters", self.cfg.selected_interface_luid.is_none());
                if !s.adapters.is_empty() {
                    let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR(ptr::null()));
                }
                for (i, a) in s.adapters.iter().enumerate().take(24) {
                    add_check(sub, IDM_IFACE_BASE + i as u32, &a.name, self.cfg.selected_interface_luid == Some(a.luid));
                    self.iface_luids.push(a.luid);
                }
                add_sub(menu, sub, "Network Adapter");
            }

            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR(ptr::null()));
            add_check(menu, IDM_LOCK, "Lock Position", self.cfg.locked);
            add_check(menu, IDM_AUTOHIDE, "Auto-hide on Fullscreen", self.cfg.auto_hide_fullscreen);
            add_check(menu, IDM_AUTOSTART, "Launch at Startup", autostart::is_enabled());
            add_item(menu, IDM_TASKMGR, "Open Task Manager", MF_STRING);
            add_item(menu, IDM_RESET, "Reset Session Totals", MF_STRING);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR(ptr::null()));
            add_item(menu, IDM_EXIT, "Exit", MF_STRING);

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let cmd = TrackPopupMenuEx(
                menu,
                (TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON | TPM_RETURNCMD).0,
                pt.x, pt.y, self.hwnd, None,
            );
            let _ = PostMessageW(Some(self.hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
            if cmd.0 > 0 { self.handle_cmd(cmd.0 as u32); }
        }
    }

    fn handle_cmd(&mut self, id: u32) {
        match id {
            IDM_SHOW_MAIN => { self.cfg.widget_visible = !self.cfg.widget_visible; self.hidden_fs = false; self.apply_visibility(); }
            IDM_SHOW_TB => self.cfg.show_taskbar_wnd = !self.cfg.show_taskbar_wnd,
            IDM_COMPACT => { self.layout = LiteLayout::CompactBar; self.cfg.skin = SkinKind::CompactBar; }
            IDM_DUALROW => { self.layout = LiteLayout::DualRow; self.cfg.skin = SkinKind::DualRow; }
            IDM_CPU => self.cfg.show_cpu = !self.cfg.show_cpu,
            IDM_RAM => self.cfg.show_ram = !self.cfg.show_ram,
            IDM_TEXT_LABELS => self.cfg.use_text_labels = !self.cfg.use_text_labels,
            IDM_SWAP_UD => self.cfg.swap_up_down = !self.cfg.swap_up_down,
            IDM_TB_DUAL => self.cfg.taskbar_layout = TaskbarLayout::DualRow,
            IDM_TB_SINGLE => self.cfg.taskbar_layout = TaskbarLayout::SingleRow,
            IDM_TB_CPU => self.cfg.taskbar_show_cpu = !self.cfg.taskbar_show_cpu,
            IDM_TB_RAM => self.cfg.taskbar_show_ram = !self.cfg.taskbar_show_ram,
            IDM_TB_TEXT_LABELS => self.cfg.taskbar_use_text_labels = !self.cfg.taskbar_use_text_labels,
            IDM_TB_SWAP_UD => self.cfg.taskbar_swap_up_down = !self.cfg.taskbar_swap_up_down,
            IDM_TB_BG_NONE => self.cfg.taskbar_bg_mode = TaskbarBgMode::None,
            IDM_TB_BG_HOVER => self.cfg.taskbar_bg_mode = TaskbarBgMode::Hover,
            IDM_TB_BG_FROSTED => self.cfg.taskbar_bg_mode = TaskbarBgMode::Frosted,
            IDM_TB_BG_SOLID => self.cfg.taskbar_bg_mode = TaskbarBgMode::Solid,
            IDM_THEME_SYS => self.cfg.theme = ThemeMode::System,
            IDM_THEME_DARK => self.cfg.theme = ThemeMode::Dark,
            IDM_THEME_LIGHT => self.cfg.theme = ThemeMode::Light,
            IDM_THEME_SAKURA => self.cfg.theme = ThemeMode::WarmSakura,
            IDM_THEME_MINT => self.cfg.theme = ThemeMode::SoftMint,
            IDM_UNIT_AUTO => self.cfg.units = UnitMode::Auto,
            IDM_UNIT_KB => self.cfg.units = UnitMode::Kb,
            IDM_UNIT_MB => self.cfg.units = UnitMode::Mb,
            IDM_UNIT_BYTES => self.cfg.unit_bytes = true,
            IDM_UNIT_BITS => self.cfg.unit_bytes = false,
            IDM_DEC_BASE..=43 => self.cfg.decimal_places = (id - IDM_DEC_BASE) as u8,
            IDM_POS_BR => self.cfg.dock = DockCorner::BottomRight,
            IDM_POS_BL => self.cfg.dock = DockCorner::BottomLeft,
            IDM_POS_TR => self.cfg.dock = DockCorner::TopRight,
            IDM_LOCK => self.cfg.locked = !self.cfg.locked,
            IDM_AUTOHIDE => self.cfg.auto_hide_fullscreen = !self.cfg.auto_hide_fullscreen,
            IDM_AUTOSTART => { let _ = autostart::set_enabled(!autostart::is_enabled()); }
            IDM_TASKMGR => open_taskmgr(),
            IDM_RESET => self.metrics.reset_session(),
            IDM_IFACE_ALL => { self.cfg.selected_interface_luid = None; self.metrics.sample(None); }
            id if (IDM_IFACE_BASE..IDM_IFACE_BASE + 24).contains(&id) => {
                if let Some(&luid) = self.iface_luids.get((id - IDM_IFACE_BASE) as usize) {
                    self.cfg.selected_interface_luid = Some(luid);
                    self.metrics.sample(Some(luid));
                }
            }
            IDM_EXIT => { unsafe { PostQuitMessage(0) }; return; }
            _ => return,
        }
        self.cfg.save();
        if let Some(r) = self.tb_renderer.as_mut() { r.invalidate(); }
        self.reposition_and_render();
        self.update_taskbar();
    }
}

fn is_behind(hwnd: HWND, other: HWND) -> bool {
    let mut cur = hwnd;
    for _ in 0..128 {
        let Ok(prev) = (unsafe { GetWindow(cur, GW_HWNDPREV) }) else {
            return false;
        };
        if prev.is_invalid() {
            return false;
        }
        if prev == other {
            return true;
        }
        cur = prev;
    }
    false
}

fn sync_tb_placement(hwnd: HWND, taskbar: HWND, x: i32, y: i32, last_pos: &mut Option<(i32, i32)>) {
    unsafe {
        let want_owner = taskbar.0 as isize;
        if GetWindowLongPtrW(hwnd, GWLP_HWNDPARENT) != want_owner {
            let _ = SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, want_owner);
        }
        let moved = *last_pos != Some((x, y));
        let hidden = !IsWindowVisible(hwnd).as_bool();
        let occluded = !hidden && is_behind(hwnd, taskbar);
        if moved || hidden || occluded {
            *last_pos = Some((x, y));
            let flags = if moved {
                SWP_NOACTIVATE | SWP_NOSIZE | SWP_SHOWWINDOW
            } else {
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW
            };
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, 0, 0, flags);
        }
    }
}

fn hide_tb(hwnd: HWND, last_pos: &mut Option<(i32, i32)>) {
    if last_pos.take().is_some() {
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
            if GetWindowLongPtrW(hwnd, GWLP_HWNDPARENT) != 0 {
                let _ = SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, 0);
            }
        }
    }
}

fn compute_taskbar_pos(hwnd: HWND, cfg: &Config, dpi: u32) -> Option<(HWND, i32, i32)> {
    let taskbar = unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.ok()?;
    if taskbar.is_invalid() || !unsafe { IsWindowVisible(taskbar) }.as_bool() { return None; }
    let mut tb_rect = RECT::default();
    if unsafe { GetWindowRect(taskbar, &mut tb_rect) }.is_err() { return None; }
    let tb_w = tb_rect.right - tb_rect.left;
    let tb_h = tb_rect.bottom - tb_rect.top;
    if tb_w <= 0 || tb_h <= 0 { return None; }
    let mon = unsafe { MonitorFromWindow(taskbar, MONITOR_DEFAULTTONEAREST) };
    let wa_check = {
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if unsafe { GetMonitorInfoW(mon, &mut mi) }.as_bool() { Some(mi.rcMonitor) } else { None }
    };
    if let Some(m) = wa_check && (tb_rect.top >= m.bottom - 4 || tb_rect.bottom <= m.top + 4) {
        return None;
    }
    if cfg.auto_hide_fullscreen && is_fullscreen_on_widget_monitor(hwnd) { return None; }
    let scale = dpi as f32 / 96.0;
    let (lw, lh) = LiteRenderer::taskbar_logical_size(cfg);
    let win_w = (lw * scale).ceil() as i32;
    let win_h = (lh * scale).ceil() as i32;
    let gap = (cfg.taskbar_gap_px.clamp(2, 24) as f32 * scale).round() as i32;
    let right_edge = match unsafe { FindWindowExW(Some(taskbar), None, w!("TrayNotifyWnd"), None) } {
        Ok(tray) if !tray.is_invalid() => {
            let mut tr = RECT::default();
            if unsafe { GetWindowRect(tray, &mut tr) }.is_ok() && tr.left > tb_rect.left {
                tr.left - gap
            } else {
                tb_rect.right - (180.0 * scale) as i32
            }
        }
        _ => tb_rect.right - (180.0 * scale) as i32,
    };
    Some((taskbar, (right_edge - win_w).max(tb_rect.left + gap), tb_rect.top + (tb_h - win_h) / 2))
}

fn compute_pos(hwnd: HWND, cfg: &Config, layout: LiteLayout, r: &LiteRenderer) -> (i32, i32) {
    let (w, h) = r.pixel_size(cfg, layout);
    let m = (DOCK_MARGIN_DIP * (unsafe { GetDpiForWindow(hwnd) }.max(96) as f32 / 96.0)).round() as i32;
    if cfg.dock == DockCorner::Custom {
        let mon = unsafe { MonitorFromPoint(POINT { x: cfg.custom_x + w / 2, y: cfg.custom_y + h / 2 }, MONITOR_DEFAULTTONEAREST) };
        let wa = work_area(mon);
        return (cfg.custom_x.clamp(wa.left, (wa.right - w).max(wa.left)), cfg.custom_y.clamp(wa.top, (wa.bottom - h).max(wa.top)));
    }
    let mon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let wa = work_area(mon);
    match cfg.dock {
        DockCorner::BottomLeft => (wa.left + m, wa.bottom - h - m),
        DockCorner::TopRight => (wa.right - w - m, wa.top + m),
        _ => (wa.right - w - m, wa.bottom - h - m),
    }
}

fn snap(x: i32, y: i32, w: i32, h: i32, dpi: u32) -> (i32, i32) {
    let m = (DOCK_MARGIN_DIP * (dpi as f32 / 96.0)).round() as i32;
    let mon = unsafe { MonitorFromPoint(POINT { x: x + w / 2, y: y + h / 2 }, MONITOR_DEFAULTTONEAREST) };
    let wa = work_area(mon);
    let mut nx = x;
    let mut ny = y;
    if (nx - (wa.left + m)).abs() <= SNAP_PX { nx = wa.left + m; }
    else if (nx - (wa.right - w - m)).abs() <= SNAP_PX { nx = wa.right - w - m; }
    if (ny - (wa.top + m)).abs() <= SNAP_PX { ny = wa.top + m; }
    else if (ny - (wa.bottom - h - m)).abs() <= SNAP_PX { ny = wa.bottom - h - m; }
    (nx.clamp(wa.left, (wa.right - w).max(wa.left)), ny.clamp(wa.top, (wa.bottom - h).max(wa.top)))
}

fn work_area(mon: windows::Win32::Graphics::Gdi::HMONITOR) -> RECT {
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    if unsafe { GetMonitorInfoW(mon, &mut mi) }.as_bool() { mi.rcWork } else { RECT { left: 0, top: 0, right: 1920, bottom: 1040 } }
}

fn open_taskmgr() {
    unsafe { let _ = ShellExecuteW(None, w!("open"), w!("taskmgr.exe"), None, None, SW_SHOWNORMAL); }
}

fn write_wide(dst: &mut [u16], s: &str) {
    dst.fill(0);
    for (i, c) in s.encode_utf16().take(dst.len().saturating_sub(1)).enumerate() { dst[i] = c; }
}

unsafe fn add_item(menu: HMENU, id: u32, txt: &str, flags: MENU_ITEM_FLAGS) {
    let w: Vec<u16> = txt.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe { let _ = AppendMenuW(menu, flags, id as usize, PCWSTR(w.as_ptr())); }
}

unsafe fn add_check(menu: HMENU, id: u32, txt: &str, checked: bool) {
    unsafe { add_item(menu, id, txt, MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED }); }
}

unsafe fn add_sub(parent: HMENU, sub: HMENU, txt: &str) {
    let w: Vec<u16> = txt.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe { let _ = AppendMenuW(parent, MF_POPUP, sub.0 as usize, PCWSTR(w.as_ptr())); }
}

extern "system" fn tb_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => {
            STATE.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() && let Some(st) = g.as_mut() {
                    if !st.tb_hovered { st.tb_hovered = true; st.update_taskbar(); }
                    if !st.tb_tracking {
                        let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                        if unsafe { TrackMouseEvent(&mut tme) }.is_ok() { st.tb_tracking = true; }
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE_CODE => {
            STATE.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() && let Some(st) = g.as_mut() {
                    st.tb_tracking = false;
                    if st.tb_hovered { st.tb_hovered = false; st.update_taskbar(); }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => { open_taskmgr(); LRESULT(0) }
        WM_RBUTTONUP | WM_CONTEXTMENU => {
            STATE.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() && let Some(st) = g.as_mut() { st.show_menu(); }
            });
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let tb_msg = TB_CREATED_MSG.load(Ordering::Relaxed);
    if tb_msg != 0 && msg == tb_msg {
        STATE.with(|c| {
            if let Ok(mut g) = c.try_borrow_mut() && let Some(st) = g.as_mut() {
                st.add_tray();
                st.last_tb_pos = None;
                st.update_taskbar();
            }
        });
        return LRESULT(0);
    }
    match msg {
        WM_TIMER if wparam.0 == TIMER_ID => {
            STATE.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() && let Some(st) = g.as_mut() { st.on_tick(); }
            });
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            STATE.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() && let Some(st) = g.as_mut() {
                    st.update_tray(true);
                    st.renderer.invalidate();
                    if let Some(r) = st.tb_renderer.as_mut() { r.invalidate(); }
                    if st.cfg.dock != DockCorner::Custom {
                        st.reposition_and_render();
                    } else if st.cfg.widget_visible && !st.hidden_fs {
                        st.render();
                    }
                    st.update_taskbar();
                }
            });
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            STATE.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() && let Some(st) = g.as_mut() { st.reposition_and_render(); }
            });
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let ndpi = (wparam.0 & 0xFFFF) as u32;
            STATE.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() && let Some(st) = g.as_mut() {
                    st.dpi = ndpi.max(96);
                    st.renderer.set_dpi(st.dpi);
                    st.reposition_and_render();
                }
            });
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            STATE.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() && let Some(st) = g.as_mut() {
                    if st.dragging {
                        let mut pt = POINT::default();
                        let _ = unsafe { GetCursorPos(&mut pt) };
                        let (w, h) = st.renderer.pixel_size(&st.cfg, st.layout);
                        let (nx, ny) = snap(pt.x - st.drag_ox, pt.y - st.drag_oy, w, h, st.dpi);
                        st.pos_x = nx;
                        st.pos_y = ny;
                        unsafe { let _ = SetWindowPos(hwnd, None, nx, ny, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE); }
                    } else if !st.hovered {
                        st.hovered = true;
                        st.render();
                    }
                    if !st.tracking {
                        let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                        if unsafe { TrackMouseEvent(&mut tme) }.is_ok() { st.tracking = true; }
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE_CODE => {
            STATE.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() && let Some(st) = g.as_mut() {
                    st.tracking = false;
                    if st.hovered && !st.dragging { st.hovered = false; st.render(); }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            STATE.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() && let Some(st) = g.as_mut() && !st.cfg.locked {
                    let mut pt = POINT::default();
                    let _ = unsafe { GetCursorPos(&mut pt) };
                    let mut wr = RECT::default();
                    let _ = unsafe { GetWindowRect(hwnd, &mut wr) };
                    st.dragging = true;
                    st.drag_ox = pt.x - wr.left;
                    st.drag_oy = pt.y - wr.top;
                    unsafe { SetCapture(hwnd); }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            STATE.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() && let Some(st) = g.as_mut() && st.dragging {
                    st.dragging = false;
                    unsafe { let _ = ReleaseCapture(); }
                    st.cfg.dock = DockCorner::Custom;
                    st.cfg.custom_x = st.pos_x;
                    st.cfg.custom_y = st.pos_y;
                    st.cfg.save();
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => { open_taskmgr(); LRESULT(0) }
        WM_RBUTTONUP | WM_CONTEXTMENU => {
            STATE.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() && let Some(st) = g.as_mut() { st.show_menu(); }
            });
            LRESULT(0)
        }
        WM_TRAY => {
            match (lparam.0 & 0xFFFF) as u32 {
                WM_RBUTTONUP | WM_CONTEXTMENU => {
                    STATE.with(|c| {
                        if let Ok(mut g) = c.try_borrow_mut() && let Some(st) = g.as_mut() { st.show_menu(); }
                    });
                }
                WM_LBUTTONUP => {
                    STATE.with(|c| {
                        if let Ok(mut g) = c.try_borrow_mut() && let Some(st) = g.as_mut() {
                            st.cfg.widget_visible = true;
                            st.hidden_fs = false;
                            st.apply_visibility();
                            st.render();
                        }
                    });
                }
                WM_LBUTTONDBLCLK => open_taskmgr(),
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            STATE.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() && let Some(st) = g.as_mut() {
                    unsafe { let _ = KillTimer(Some(hwnd), TIMER_ID); }
                    st.remove_tray();
                }
            });
            unsafe { PostQuitMessage(0); }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
