#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod autostart;
mod config;
mod fullscreen;
mod gallery;
mod lite_renderer;
mod lite_skins;
mod metrics;
mod renderer;
mod settings_proc;
mod taskbar;
mod theme;
mod updater;

use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, MB_ICONERROR, MB_OK, MessageBoxW, PostMessageW, RegisterWindowMessageW,
};
use windows::core::{PCWSTR, w};

fn show_error(msg: &str) {
    let wide: Vec<u16> = msg.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let _ = MessageBoxW(
            None,
            PCWSTR(wide.as_ptr()),
            w!("TrafficMonitor by webnex labs — Startup Error"),
            MB_OK | MB_ICONERROR,
        );
    }
}

fn main() {
    updater::cleanup_old_exe();
    if std::env::args().any(|a| a == "--settings-ui") {
        // Standalone out-of-process Settings & Skins UI: exits cleanly on close so Windows
        // reclaims 100% of Direct2D/DirectWrite/WARP/WinHTTP RAM!
        settings_proc::run_settings_ui(0);
        return;
    }
    if std::env::args().any(|a| a == "--check-update") {
        // Short-lived helper process keeps WinHTTP/TLS/Schannel DLLs out of the main widget RAM!
        if let Ok(Some(info)) = updater::check_latest_release() {
            let text = format!(
                "Version {} is available (you have v{}).\n\nDownload, verify SHA-256, and install now?",
                info.version,
                updater::CURRENT_VERSION
            );
            let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
            let res = unsafe {
                MessageBoxW(
                    None,
                    PCWSTR(wide.as_ptr()),
                    w!("TrafficMonitor by webnex labs — Update Available"),
                    windows::Win32::UI::WindowsAndMessaging::MB_YESNO
                        | windows::Win32::UI::WindowsAndMessaging::MB_ICONINFORMATION,
                )
            };
            if res == windows::Win32::UI::WindowsAndMessaging::IDYES {
                let close_msg = unsafe { RegisterWindowMessageW(w!("TrafficMonitorRs.CloseForUpdate")) };
                if let Ok(existing) = unsafe { FindWindowW(w!("TrafficMonitorRsClass"), None) }
                    && !existing.is_invalid()
                    && close_msg != 0
                {
                    unsafe {
                        let _ = PostMessageW(
                            Some(existing),
                            close_msg,
                            windows::Win32::Foundation::WPARAM(0),
                            windows::Win32::Foundation::LPARAM(0),
                        );
                    }
                    std::thread::sleep(std::time::Duration::from_millis(250));
                }
                if let Err(err) = updater::download_and_install(&info) {
                    show_error(&format!("Update failed:\n\n{err}"));
                }
            }
        }
        return;
    }
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    // Ensure single running instance. If already running, wake and show the existing widget.
    let open_gallery = std::env::args().any(|a| a == "--gallery");
    let mutex = unsafe { CreateMutexW(None, true, w!("Local\\TrafficMonitorRs.SingleInstance")) };
    match mutex {
        Ok(handle) => {
            if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
                let msg_name = if open_gallery {
                    w!("TrafficMonitorRs.OpenGallery")
                } else {
                    w!("TrafficMonitorRs.ShowWidget")
                };
                let wake_msg = unsafe { RegisterWindowMessageW(msg_name) };
                if let Ok(existing) = unsafe { FindWindowW(w!("TrafficMonitorRsClass"), None) }
                    && !existing.is_invalid()
                    && wake_msg != 0
                {
                    unsafe {
                        let _ = PostMessageW(
                            Some(existing),
                            wake_msg,
                            windows::Win32::Foundation::WPARAM(0),
                            windows::Win32::Foundation::LPARAM(0),
                        );
                    }
                }
                unsafe {
                    let _ = CloseHandle(handle);
                }
                return;
            }
            let com_ok = if open_gallery {
                // Only initialize COM when launching Settings immediately (GDI daemon skips COM!).
                unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() }
            } else {
                false
            };
            if let Err(err) = app::run(open_gallery) {
                show_error(&format!(
                    "Traffic Monitor failed to start:\n\n{err}\n\nCode: {:?}",
                    err.code()
                ));
            }
            if com_ok {
                unsafe {
                    CoUninitialize();
                }
            }
            unsafe {
                let _ = CloseHandle(handle);
            }
        }
        Err(err) => {
            show_error(&format!("Failed to initialize single-instance lock:\n\n{err}"));
        }
    }
}
