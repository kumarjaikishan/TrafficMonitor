use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::UI::Shell::{
    QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetWindowRect,
};

/// Returns `true` if a fullscreen application or presentation occupies the same
/// monitor as `widget_hwnd`.
pub fn is_fullscreen_on_widget_monitor(widget_hwnd: HWND) -> bool {
    let fg = unsafe { GetForegroundWindow() };
    if fg.is_invalid() || fg == widget_hwnd {
        return false;
    }

    // Ignore shell / desktop windows.
    let mut class_buf = [0u16; 64];
    let len = unsafe { GetClassNameW(fg, &mut class_buf) };
    if len > 0 {
        let cls = String::from_utf16_lossy(&class_buf[..len as usize]);
        if matches!(
            cls.as_str(),
            "Progman"
                | "WorkerW"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "Windows.UI.Core.CoreWindow"
                | "XamlExplorerHostIslandWindow"
        ) {
            return false;
        }
    }

    let widget_mon = unsafe { MonitorFromWindow(widget_hwnd, MONITOR_DEFAULTTONEAREST) };
    let fg_mon = unsafe { MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST) };
    if fg_mon != widget_mon {
        return false;
    }

    // Check explicit fullscreen notification states first (D3D games / PowerPoint).
    if let Ok(state) = unsafe { SHQueryUserNotificationState() }
        && (state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE)
    {
        return true;
    }

    // Fallback geometric check for borderless fullscreen (e.g., Chrome/YouTube F11).
    let mut win_rect = RECT::default();
    if unsafe { GetWindowRect(fg, &mut win_rect) }.is_err() {
        return false;
    }
    if win_rect.right <= win_rect.left || win_rect.bottom <= win_rect.top {
        return false;
    }

    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetMonitorInfoW(fg_mon, &mut mi) }.as_bool() {
        return false;
    }

    let mon = mi.rcMonitor;
    win_rect.left <= mon.left
        && win_rect.top <= mon.top
        && win_rect.right >= mon.right
        && win_rect.bottom >= mon.bottom
}
