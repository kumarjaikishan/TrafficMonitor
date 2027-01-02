use crate::autostart;
use crate::config::{Config, RenderMode};
use crate::gallery::{self, GalleryAction};
use crate::metrics::MetricsCollector;
use crate::updater::{self, ReleaseInfo, UpdateStatus};
use std::cell::RefCell;
use std::sync::Mutex;
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, FindWindowW, GetMessageW, MB_ICONERROR, MB_OK, MSG, MessageBoxW,
    PostMessageW, RegisterWindowMessageW, SW_SHOWNORMAL, SetForegroundWindow, SetTimer,
    TranslateMessage, WM_TIMER,
};
use windows::core::{PCWSTR, w};

struct SettingsHost {
    cfg: Config,
    metrics: MetricsCollector,
    update_status: UpdateStatus,
    cfg_changed_msg: u32,
}

static PENDING_UPD: Mutex<Option<UpdateStatus>> = Mutex::new(None);
static PENDING_DL: Mutex<Option<Result<(), String>>> = Mutex::new(None);

thread_local! {
    static HOST: RefCell<Option<SettingsHost>> = const { RefCell::new(None) };
}

pub fn run_settings_ui(initial_tab: usize) {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let Ok(mutex) = (unsafe { CreateMutexW(None, true, w!("Local\\TrafficMonitorRs.SettingsUI")) }) else {
        return;
    };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        if let Ok(h) = unsafe { FindWindowW(w!("TrafficMonitorRsGalleryClass"), None) }
            && !h.is_invalid()
        {
            unsafe {
                let _ = SetForegroundWindow(h);
            }
        }
        unsafe {
            let _ = CloseHandle(mutex);
        }
        return;
    }

    let com_ok = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };
    let cfg = Config::load();
    let metrics = MetricsCollector::new();
    let cfg_changed_msg = unsafe { RegisterWindowMessageW(w!("TrafficMonitorRs.ConfigChanged")) };

    let init_cfg = cfg.clone();
    let init_snap = metrics.snapshot.clone();
    HOST.with(|c| {
        *c.borrow_mut() = Some(SettingsHost {
            cfg,
            metrics,
            update_status: UpdateStatus::Idle,
            cfg_changed_msg,
        });
    });

    gallery::open_or_focus(init_cfg, init_snap, UpdateStatus::Idle, initial_tab, on_action);

    // 1-second timer to keep live skin previews & update polling responsive inside Settings.
    let timer_id = unsafe { SetTimer(None, 0, 1000, None) };

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_TIMER && msg.hwnd.is_invalid() {
                poll_background_and_tick();
            } else {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if !gallery::is_open() {
                break;
            }
        }
        if timer_id != 0 {
            let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(None, timer_id);
        }
    }

    HOST.with(|c| {
        *c.borrow_mut() = None;
    });
    if com_ok {
        unsafe {
            CoUninitialize();
        }
    }
    unsafe {
        let _ = CloseHandle(mutex);
    }
}

fn notify_daemon(msg_id: u32) {
    if msg_id == 0 {
        return;
    }
    if let Ok(main_hwnd) = unsafe { FindWindowW(w!("TrafficMonitorRsClass"), None) }
        && !main_hwnd.is_invalid()
    {
        unsafe {
            let _ = PostMessageW(Some(main_hwnd), msg_id, WPARAM(0), LPARAM(0));
        }
    }
}

fn poll_background_and_tick() {
    let upd = PENDING_UPD.lock().ok().and_then(|mut s| s.take());
    let dl = PENDING_DL.lock().ok().and_then(|mut s| s.take());

    if let Some(Ok(())) = dl {
        // Close daemon cleanly before quitting so the freshly swapped exe takes over.
        let close_msg = unsafe { RegisterWindowMessageW(w!("TrafficMonitorRs.CloseForUpdate")) };
        if let Ok(main_hwnd) = unsafe { FindWindowW(w!("TrafficMonitorRsClass"), None) }
            && !main_hwnd.is_invalid()
            && close_msg != 0
        {
            unsafe {
                let _ = PostMessageW(Some(main_hwnd), close_msg, WPARAM(0), LPARAM(0));
            }
        }
        unsafe {
            windows::Win32::UI::WindowsAndMessaging::PostQuitMessage(0);
        }
        return;
    }

    HOST.with(|c| {
        if let Ok(mut g) = c.try_borrow_mut()
            && let Some(h) = g.as_mut()
        {
            // Only poll live OS metrics on tabs that actually display live previews (Display, Taskbar, Typography).
            let t = gallery::active_tab();
            if t == 1 || t == 2 || t == 3 {
                h.metrics.sample(h.cfg.selected_interface_luid);
            }
            let mut status_changed = false;
            if let Some(next) = upd {
                h.update_status = next;
                status_changed = true;
            }
            if let Some(Err(err)) = dl {
                h.update_status = UpdateStatus::Failed(err.clone());
                status_changed = true;
                let wide: Vec<u16> = err.encode_utf16().chain(std::iter::once(0)).collect();
                unsafe {
                    let _ = MessageBoxW(
                        None,
                        PCWSTR(wide.as_ptr()),
                        w!("TrafficMonitor by webnex labs — Update Error"),
                        MB_OK | MB_ICONERROR,
                    );
                }
            }
            if t == 1 || t == 2 || t == 3 || status_changed {
                gallery::sync_state(h.cfg.clone(), h.metrics.snapshot.clone(), h.update_status.clone());
            }
        }
    });
}

fn on_action(action: GalleryAction) {
    let mut notify_id = 0u32;
    HOST.with(|c| {
        if let Ok(mut g) = c.try_borrow_mut()
            && let Some(h) = g.as_mut()
        {
            let mut save_and_notify = true;
            match action {
                GalleryAction::SwitchTab(_) => return,
                GalleryAction::SelectSkin(s) => {
                    h.cfg.skin = s;
                }
                GalleryAction::SelectColor(col) => h.cfg.color_style = col,
                GalleryAction::SelectTheme(t) => h.cfg.theme = t,
                GalleryAction::ToggleMainWindow => h.cfg.widget_visible = !h.cfg.widget_visible,
                GalleryAction::SetRenderMode(rm) => h.cfg.render_mode = rm,
                GalleryAction::ToggleTaskbarWindow => h.cfg.show_taskbar_wnd = !h.cfg.show_taskbar_wnd,
                GalleryAction::SetTaskbarLayout(l) => h.cfg.taskbar_layout = l,
                GalleryAction::SetTaskbarBg(b) => h.cfg.taskbar_bg_mode = b,
                GalleryAction::SetTaskbarColor(cm) => h.cfg.taskbar_color_mode = cm,
                GalleryAction::ToggleTaskbarBorder => h.cfg.taskbar_show_border = !h.cfg.taskbar_show_border,
                GalleryAction::ToggleTaskbarMeters => h.cfg.taskbar_show_meters = !h.cfg.taskbar_show_meters,
                GalleryAction::SetTaskbarGap(g) => h.cfg.taskbar_gap_px = g.clamp(2, 24),
                GalleryAction::StepTaskbarFontSize(d) => h.cfg.taskbar_font_size = (h.cfg.taskbar_font_size + d).clamp(8.5, 15.0),
                GalleryAction::ToggleTaskbarCpu => h.cfg.taskbar_show_cpu = !h.cfg.taskbar_show_cpu,
                GalleryAction::ToggleTaskbarRam => h.cfg.taskbar_show_ram = !h.cfg.taskbar_show_ram,
                GalleryAction::SetUnitMode(u) => h.cfg.units = u,
                GalleryAction::SetUnitBytes(b) => h.cfg.unit_bytes = b,
                GalleryAction::SetDecimals(d) => h.cfg.decimal_places = d.min(3),
                GalleryAction::ToggleShowUnit => h.cfg.show_unit = !h.cfg.show_unit,
                GalleryAction::ToggleShortUnit => h.cfg.short_unit = !h.cfg.short_unit,
                GalleryAction::ToggleSpaceUnit => h.cfg.space_before_unit = !h.cfg.space_before_unit,
                GalleryAction::ToggleSwapUpDown => h.cfg.swap_up_down = !h.cfg.swap_up_down,
                GalleryAction::ToggleTaskbarSwapUpDown => h.cfg.taskbar_swap_up_down = !h.cfg.taskbar_swap_up_down,
                GalleryAction::SetUseTextLabels(v) => h.cfg.use_text_labels = v,
                GalleryAction::SetTaskbarUseTextLabels(v) => h.cfg.taskbar_use_text_labels = v,
                GalleryAction::ToggleCpu => h.cfg.show_cpu = !h.cfg.show_cpu,
                GalleryAction::ToggleRam => h.cfg.show_ram = !h.cfg.show_ram,
                GalleryAction::ToggleLock => h.cfg.locked = !h.cfg.locked,
                GalleryAction::ToggleAutoHideFs => h.cfg.auto_hide_fullscreen = !h.cfg.auto_hide_fullscreen,
                GalleryAction::ToggleAutostart => {
                    save_and_notify = false;
                    let _ = autostart::set_enabled(!autostart::is_enabled());
                }
                GalleryAction::SetRefreshMs(ms) => h.cfg.refresh_ms = ms,
                GalleryAction::SetOpacity(op) => h.cfg.opacity = op,
                GalleryAction::StepFontSize(d) => h.cfg.font_size = (h.cfg.font_size + d).clamp(8.5, 18.0),
                GalleryAction::SetFontWeight(w) => h.cfg.font_weight = w,
                GalleryAction::ToggleFontItalic => h.cfg.font_italic = !h.cfg.font_italic,
                GalleryAction::SetFontFamily(fam) => h.cfg.font_family = fam,
                GalleryAction::ToggleAutoCheckUpdates => h.cfg.check_updates_on_start = !h.cfg.check_updates_on_start,
                GalleryAction::CheckUpdatesNow => {
                    save_and_notify = false;
                    if !matches!(h.update_status, UpdateStatus::Checking | UpdateStatus::Downloading) {
                        h.update_status = UpdateStatus::Checking;
                        std::thread::spawn(|| {
                            let status = match updater::check_latest_release() {
                                Ok(Some(info)) => UpdateStatus::Available(info),
                                Ok(None) => UpdateStatus::UpToDate,
                                Err(e) => UpdateStatus::Failed(e),
                            };
                            if let Ok(mut slot) = PENDING_UPD.lock() {
                                *slot = Some(status);
                            }
                        });
                    }
                }
                GalleryAction::InstallUpdateNow => {
                    save_and_notify = false;
                    if let UpdateStatus::Available(info) = h.update_status.clone() {
                        h.update_status = UpdateStatus::Downloading;
                        spawn_install(info);
                    }
                }
                GalleryAction::OpenGitHub => {
                    open_shell("https://github.com/kumarjaikishan/TrafficMonitor");
                    return;
                }
                GalleryAction::OpenReleases => {
                    open_shell("https://github.com/kumarjaikishan/TrafficMonitor/releases");
                    return;
                }
                GalleryAction::OpenWebnex => {
                    open_shell("https://webnex.battlefiesta.in");
                    return;
                }
                GalleryAction::OpenConfigFolder => {
                    if let Some(path) = Config::config_path()
                        && let Some(dir) = path.parent()
                    {
                        let _ = std::fs::create_dir_all(dir);
                        open_shell(&dir.to_string_lossy());
                    }
                    return;
                }
                GalleryAction::SetHistoryView(_)
                | GalleryAction::SetHistoryGroup(_)
                | GalleryAction::SetHistoryScale(_)
                | GalleryAction::HistoryPrevPage
                | GalleryAction::HistoryNextPage
                | GalleryAction::HistoryPrevMonth
                | GalleryAction::HistoryNextMonth => return,
                GalleryAction::ExportHistoryCsv => {
                    let msg = match gallery::export_history_now() {
                        Ok(p) => format!("Saved CSV to {}", p.to_string_lossy()),
                        Err(e) => e,
                    };
                    gallery::set_history_notice(Some(msg));
                    return;
                }
                GalleryAction::ClearHistoryClick => {
                    crate::history::HistoryStore::clear_disk();
                    gallery::flush_daemon_history(true);
                    gallery::reload_history_view(Some("Traffic history cleared.".to_string()));
                    return;
                }
                GalleryAction::ReloadConfigFromDisk => {
                    save_and_notify = false;
                    h.cfg = Config::load();
                }
            }
            let _ = RenderMode::Gdi;
            if save_and_notify {
                h.cfg.save();
                notify_id = h.cfg_changed_msg;
            }
            gallery::sync_state(h.cfg.clone(), h.metrics.snapshot.clone(), h.update_status.clone());
        }
    });
    if notify_id != 0 {
        notify_daemon(notify_id);
    }
}

fn spawn_install(info: ReleaseInfo) {
    let _ = HWND::default();
    std::thread::spawn(move || {
        let res = updater::download_and_install(&info);
        if let Ok(mut slot) = PENDING_DL.lock() {
            *slot = Some(res);
        }
    });
}

fn open_shell(target: &str) {
    let wide: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let _ = ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
}
