use crate::config::Config;
use crate::fullscreen::is_fullscreen_on_widget_monitor;
use crate::metrics::Snapshot;
use crate::renderer::Renderer;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GW_HWNDPREV, GWLP_HWNDPARENT, GetWindow, GetWindowLongPtrW,
    GetWindowRect, HWND_TOPMOST, IsWindowVisible, SW_HIDE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_SHOWWINDOW, SetWindowLongPtrW, SetWindowPos, ShowWindow,
};
use windows::core::w;

/// Returns `true` if `other` is currently stacked higher (closer to the user) than `hwnd`.
pub fn is_window_behind(hwnd: HWND, other: HWND) -> bool {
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

/// Keeps the taskbar companion window owned by `Shell_TrayWnd` so clicking anywhere
/// on the Windows taskbar raises both together instead of hiding the strip underneath.
/// Also re-asserts `HWND_TOPMOST` whenever `Shell_TrayWnd` is stacked above `hwnd` or
/// `hwnd` is hidden/moved.
pub fn sync_taskbar_placement(hwnd: HWND, taskbar: HWND, x: i32, y: i32, last_pos: &mut Option<(i32, i32)>) {
    unsafe {
        let cur_owner = GetWindowLongPtrW(hwnd, GWLP_HWNDPARENT);
        let want_owner = taskbar.0 as isize;
        if cur_owner != want_owner {
            let _ = SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, want_owner);
        }

        let moved = *last_pos != Some((x, y));
        let hidden = !IsWindowVisible(hwnd).as_bool();
        let occluded = !hidden && is_window_behind(hwnd, taskbar);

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

pub fn hide_taskbar_window(hwnd: HWND, last_pos: &mut Option<(i32, i32)>) {
    if last_pos.take().is_some() {
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
            if GetWindowLongPtrW(hwnd, GWLP_HWNDPARENT) != 0 {
                let _ = SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, 0);
            }
        }
    }
}

/// Computes the exact position for the taskbar speed strip directly inside the
/// Windows taskbar band, immediately left of the system tray chevron / Wi-Fi / clock.
/// Returns `None` if the taskbar is hidden (e.g. auto-hide or fullscreen).
fn compute_taskbar_target(
    hwnd: HWND,
    cfg: &Config,
    dpi: u32,
    lw: f32,
    lh: f32,
) -> Option<(HWND, i32, i32)> {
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
    Some((taskbar, x, y))
}

#[allow(dead_code)]
pub fn compute_taskbar_position_for(
    hwnd: HWND,
    cfg: &Config,
    dpi: u32,
    lw: f32,
    lh: f32,
) -> Option<(i32, i32)> {
    compute_taskbar_target(hwnd, cfg, dpi, lw, lh).map(|(_, x, y)| (x, y))
}

#[allow(dead_code)]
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
        hide_taskbar_window(hwnd, last_pos);
        return;
    }
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    renderer.set_dpi(dpi);
    let (lw, lh) = crate::lite_renderer::LiteRenderer::taskbar_logical_size(cfg);
    let Some((taskbar, x, y)) = compute_taskbar_target(hwnd, cfg, dpi, lw, lh) else {
        hide_taskbar_window(hwnd, last_pos);
        return;
    };
    renderer.render_taskbar(hwnd, x, y, cfg, snapshot, hovered, dark_taskbar);
    sync_taskbar_placement(hwnd, taskbar, x, y, last_pos);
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
        hide_taskbar_window(hwnd, last_pos);
        return;
    }

    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    renderer.set_dpi(dpi);

    let (lw, lh) = Renderer::taskbar_logical_size(cfg);
    let Some((taskbar, x, y)) = compute_taskbar_target(hwnd, cfg, dpi, lw, lh) else {
        hide_taskbar_window(hwnd, last_pos);
        return;
    };

    let _ = renderer.render_taskbar_and_present(hwnd, x, y, cfg, snapshot, hovered, dark_taskbar);
    sync_taskbar_placement(hwnd, taskbar, x, y, last_pos);
}
