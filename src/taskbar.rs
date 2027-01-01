use crate::config::Config;
use crate::fullscreen::is_fullscreen_on_widget_monitor;
use crate::metrics::Snapshot;
use crate::renderer::Renderer;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GetWindowRect, HWND_TOPMOST, IsWindowVisible, SW_HIDE,
    SWP_NOACTIVATE, SWP_NOSIZE, SWP_SHOWWINDOW, SetWindowPos, ShowWindow,
};
use windows::core::w;

/// Computes the exact position for the taskbar speed strip directly inside the
/// Windows taskbar band, immediately left of the system tray chevron / Wi-Fi / clock.
/// Returns `None` if the taskbar is hidden (e.g. auto-hide or fullscreen).
pub fn compute_taskbar_position_for(
    hwnd: HWND,
    cfg: &Config,
    dpi: u32,
    lw: f32,
    lh: f32,
) -> Option<(i32, i32)> {
    let taskbar = unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.ok()?;
    if taskbar.is_invalid() || !unsafe { IsWindowVisible(taskbar) }.as_bool() {
        return None;
    }

    let mut tb_rect = RECT::default();
    if unsafe { GetWindowRect(taskbar, &mut tb_rect) }.is_err() {
        return None;
    }
    let tb_w = tb_rect.right - tb_rect.left;
    let tb_h = tb_rect.bottom - tb_rect.top;
    if tb_w <= 0 || tb_h <= 0 {
        return None;
    }

    // If taskbar is pushed off-screen (auto-hide), skip showing.
    let mon = unsafe { MonitorFromWindow(taskbar, MONITOR_DEFAULTTONEAREST) };
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetMonitorInfoW(mon, &mut mi) }.as_bool() {
        if tb_rect.top >= mi.rcMonitor.bottom - 4 || tb_rect.bottom <= mi.rcMonitor.top + 4 {
            return None;
        }
    }

    if cfg.auto_hide_fullscreen && is_fullscreen_on_widget_monitor(hwnd) {
        return None;
    }

    let scale = dpi as f32 / 96.0;
    let win_w = (lw * scale).ceil() as i32;
    let win_h = (lh * scale).ceil() as i32;
    let gap = (cfg.taskbar_gap_px.clamp(2, 24) as f32 * scale).round() as i32;

    // Anchor left of TrayNotifyWnd (contains ^, Wi-Fi, Volume, Battery, Clock).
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

    let x = (right_edge - win_w).max(tb_rect.left + gap);
    let y = tb_rect.top + (tb_h - win_h) / 2;
    Some((x, y))
}

pub fn compute_taskbar_position(
    hwnd: HWND,
    cfg: &Config,
    dpi: u32,
) -> Option<(i32, i32)> {
    let (lw, lh) = Renderer::taskbar_logical_size(cfg);
    compute_taskbar_position_for(hwnd, cfg, dpi, lw, lh)
}

pub fn update_taskbar_window_gdi(
    hwnd: HWND,
    renderer: &mut crate::lite_renderer::LiteRenderer,
    cfg: &Config,
    snapshot: &Snapshot,
    hovered: bool,
    dark_taskbar: bool,
    last_pos: &mut Option<(i32, i32)>,
) {
    if !cfg.show_taskbar_wnd {
        if last_pos.take().is_some() {
            unsafe { let _ = ShowWindow(hwnd, SW_HIDE); }
        }
        return;
    }
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    renderer.set_dpi(dpi);
    let (lw, lh) = crate::lite_renderer::LiteRenderer::taskbar_logical_size(cfg);
    let Some((x, y)) = compute_taskbar_position_for(hwnd, cfg, dpi, lw, lh) else {
        if last_pos.take().is_some() {
            unsafe { let _ = ShowWindow(hwnd, SW_HIDE); }
        }
        return;
    };
    renderer.render_taskbar(hwnd, x, y, cfg, snapshot, hovered, dark_taskbar);
    if *last_pos != Some((x, y)) {
        *last_pos = Some((x, y));
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                x,
                y,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
        }
    }
}

pub fn update_taskbar_window(
    hwnd: HWND,
    renderer: &mut Renderer,
    cfg: &Config,
    snapshot: &Snapshot,
    hovered: bool,
    dark_taskbar: bool,
    last_pos: &mut Option<(i32, i32)>,
) {
    if !cfg.show_taskbar_wnd {
        if last_pos.take().is_some() {
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
        return;
    }

    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    renderer.set_dpi(dpi);

    let Some((x, y)) = compute_taskbar_position(hwnd, cfg, dpi) else {
        if last_pos.take().is_some() {
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
        return;
    };

    let _ = renderer.render_taskbar_and_present(hwnd, x, y, cfg, snapshot, hovered, dark_taskbar);
    if *last_pos != Some((x, y)) {
        *last_pos = Some((x, y));
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                x,
                y,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
        }
    }
}
