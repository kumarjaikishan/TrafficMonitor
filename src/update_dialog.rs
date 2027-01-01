use crate::config::Config;
use crate::renderer::Renderer;
use crate::theme::Palette;
use crate::updater::{CURRENT_VERSION, ReleaseInfo, download_and_install};
use std::cell::RefCell;
use std::sync::Mutex;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    FindWindowW, GetMessageW, GetSystemMetrics, HWND_TOP, ICON_BIG, ICON_SMALL, IDC_ARROW,
    LoadCursorW, LoadIconW, MSG, PostMessageW, PostQuitMessage, RegisterClassExW,
    RegisterWindowMessageW, SM_CXSCREEN, SM_CYSCREEN, SW_SHOW, SWP_NOZORDER, SendMessageW,
    SetForegroundWindow, SetWindowPos, ShowWindow, TranslateMessage, WM_APP, WM_CLOSE, WM_DESTROY,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_PAINT, WM_SETICON, WNDCLASSEXW, WS_CAPTION,
    WS_SYSMENU,
};
use windows::core::{PCWSTR, w};

const CLASS_NAME: PCWSTR = w!("TrafficMonitorRsUpdateDialogClass");
const WM_MOUSELEAVE_CODE: u32 = 0x02A3;
const WM_DL_DONE: u32 = WM_APP + 10;
const VK_ESCAPE_CODE: usize = 0x1B;

pub const DLG_W_DIP: f32 = 456.0;
pub const DLG_H_DIP: f32 = 278.0;

#[derive(Clone)]
enum DlgMode {
    Ready,
    Downloading,
    Failed(String),
}

struct DlgState {
    hwnd: HWND,
    renderer: Renderer,
    cfg: Config,
    info: ReleaseInfo,
    mode: DlgMode,
    hover: Option<usize>, // 0 = Later, 1 = Update Now
    tracking: bool,
    preview_only: bool,
}

static PENDING_RES: Mutex<Option<Result<(), String>>> = Mutex::new(None);

thread_local! {
    static DLG: RefCell<Option<DlgState>> = const { RefCell::new(None) };
}

fn btn_rects() -> ((f32, f32, f32, f32), (f32, f32, f32, f32)) {
    let by = DLG_H_DIP - 52.0;
    let bh = 32.0;
    let update = (DLG_W_DIP - 22.0 - 132.0, by, 132.0, bh);
    let later = (DLG_W_DIP - 22.0 - 132.0 - 10.0 - 88.0, by, 88.0, bh);
    (later, update)
}

fn hit_btn(dx: f32, dy: f32) -> Option<usize> {
    let (later, upd) = btn_rects();
    if dx >= later.0 && dx <= later.0 + later.2 && dy >= later.1 && dy <= later.1 + later.3 {
        return Some(0);
    }
    if dx >= upd.0 && dx <= upd.0 + upd.2 && dy >= upd.1 && dy <= upd.1 + upd.3 {
        return Some(1);
    }
    None
}

pub fn show_update_dialog(info: ReleaseInfo, preview_only: bool) {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let com_ok = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };
    let Ok(instance) = (unsafe { GetModuleHandleW(None) }) else {
        return;
    };
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW).ok() }.unwrap_or_default();
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(dlg_wnd_proc),
        hInstance: instance.into(),
        hCursor: cursor,
        lpszClassName: CLASS_NAME,
        ..Default::default()
    };
    unsafe {
        RegisterClassExW(&wc);
    }

    let style = WS_CAPTION | WS_SYSMENU;
    let Ok(hwnd) = (unsafe {
        CreateWindowExW(
            Default::default(),
            CLASS_NAME,
            w!("TrafficMonitor by webnex labs — Update Available"),
            style,
            100,
            100,
            460,
            280,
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
    let mut r = RECT {
        left: 0,
        top: 0,
        right: (DLG_W_DIP * scale).ceil() as i32,
        bottom: (DLG_H_DIP * scale).ceil() as i32,
    };
    unsafe {
        let _ = AdjustWindowRectExForDpi(&mut r, style, false, Default::default(), dpi);
        let ww = r.right - r.left;
        let wh = r.bottom - r.top;
        let x = ((GetSystemMetrics(SM_CXSCREEN) - ww) / 2).max(20);
        let y = ((GetSystemMetrics(SM_CYSCREEN) - wh) / 2).max(20);
        let _ = SetWindowPos(hwnd, Some(HWND_TOP), x, y, ww, wh, SWP_NOZORDER);
    }

    let Ok(renderer) = Renderer::new(dpi) else {
        unsafe { let _ = DestroyWindow(hwnd); }
        return;
    };
    let cfg = Config::load();
    DLG.with(|c| {
        *c.borrow_mut() = Some(DlgState {
            hwnd,
            renderer,
            cfg,
            info,
            mode: DlgMode::Ready,
            hover: None,
            tracking: false,
            preview_only,
        });
    });

    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = InvalidateRect(Some(hwnd), None, false);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    DLG.with(|c| {
        *c.borrow_mut() = None;
    });
    if com_ok {
        unsafe { CoUninitialize(); }
    }
}

fn mouse_dip(hwnd: HWND, lparam: LPARAM) -> (f32, f32) {
    let px = (lparam.0 & 0xFFFF) as i16 as f32;
    let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
    let s = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32 / 96.0;
    (px / s, py / s)
}

fn start_install(hwnd: HWND, info: ReleaseInfo) {
    let close_msg = unsafe { RegisterWindowMessageW(w!("TrafficMonitorRs.CloseForUpdate")) };
    if let Ok(existing) = unsafe { FindWindowW(w!("TrafficMonitorRsClass"), None) }
        && !existing.is_invalid()
        && close_msg != 0
    {
        unsafe {
            let _ = PostMessageW(Some(existing), close_msg, WPARAM(0), LPARAM(0));
        }
        std::thread::sleep(std::time::Duration::from_millis(220));
    }
    let hwnd_raw = hwnd.0 as usize;
    std::thread::spawn(move || {
        let res = download_and_install(&info);
        if let Ok(mut slot) = PENDING_RES.lock() {
            *slot = Some(res);
        }
        unsafe {
            let _ = PostMessageW(Some(HWND(hwnd_raw as *mut _)), WM_DL_DONE, WPARAM(0), LPARAM(0));
        }
    });
}

fn paint(st: &mut DlgState) {
    let p = Palette::resolve(st.cfg.theme, st.cfg.color_style, 100);
    let accent = p.ui_accent;
    let status = match &st.mode {
        DlgMode::Ready => ("A new version is ready to download and install.".to_string(), p.text_muted),
        DlgMode::Downloading => ("Downloading and verifying update…".to_string(), accent),
        DlgMode::Failed(e) => (e.clone(), p.critical),
    };
    let primary_lbl = match st.mode {
        DlgMode::Ready => "Update Now",
        DlgMode::Downloading => "Updating…",
        DlgMode::Failed(_) => "Retry",
    };
    let (later_r, upd_r) = btn_rects();
    let busy = matches!(st.mode, DlgMode::Downloading);
    let _ = unsafe {
        st.renderer.render_update_dialog(
            st.hwnd,
            DLG_W_DIP,
            DLG_H_DIP,
            &p,
            CURRENT_VERSION,
            &st.info.version,
            &status.0,
            status.1,
            later_r,
            upd_r,
            primary_lbl,
            st.hover,
            busy,
        )
    };
}

extern "system" fn dlg_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            unsafe { let _ = BeginPaint(hwnd, &mut ps); }
            DLG.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() && let Some(st) = g.as_mut() {
                    paint(st);
                }
            });
            unsafe { let _ = EndPaint(hwnd, &ps); }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (dx, dy) = mouse_dip(hwnd, lparam);
            DLG.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() && let Some(st) = g.as_mut() {
                    let h = hit_btn(dx, dy);
                    if st.hover != h {
                        st.hover = h;
                        unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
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
            DLG.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() && let Some(st) = g.as_mut() {
                    st.tracking = false;
                    if st.hover.take().is_some() {
                        unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (dx, dy) = mouse_dip(hwnd, lparam);
            let mut do_start: Option<ReleaseInfo> = None;
            let mut do_close = false;
            DLG.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() && let Some(st) = g.as_mut() {
                    match hit_btn(dx, dy) {
                        Some(0) => {
                            if !matches!(st.mode, DlgMode::Downloading) {
                                do_close = true;
                            }
                        }
                        Some(1) => {
                            if st.preview_only {
                                do_close = true;
                            } else if !matches!(st.mode, DlgMode::Downloading) {
                                st.mode = DlgMode::Downloading;
                                do_start = Some(st.info.clone());
                                unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
                            }
                        }
                        _ => {}
                    }
                }
            });
            if do_close {
                unsafe { let _ = DestroyWindow(hwnd); }
            } else if let Some(info) = do_start {
                start_install(hwnd, info);
            }
            LRESULT(0)
        }
        WM_DL_DONE => {
            let res = PENDING_RES.lock().ok().and_then(|mut s| s.take());
            match res {
                Some(Ok(())) => unsafe { let _ = DestroyWindow(hwnd); },
                Some(Err(err)) => {
                    DLG.with(|c| {
                        if let Ok(mut g) = c.try_borrow_mut() && let Some(st) = g.as_mut() {
                            st.mode = DlgMode::Failed(err);
                            unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
                        }
                    });
                }
                None => {}
            }
            LRESULT(0)
        }
        WM_KEYDOWN if wparam.0 == VK_ESCAPE_CODE => {
            unsafe { let _ = DestroyWindow(hwnd); }
            LRESULT(0)
        }
        WM_CLOSE => {
            unsafe { let _ = DestroyWindow(hwnd); }
            LRESULT(0)
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0); }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
