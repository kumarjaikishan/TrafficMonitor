use crate::config::{
    ColorStyle, Config, FontWeightKind, RenderMode, SkinKind, TaskbarBgMode, TaskbarColorMode,
    TaskbarLayout, ThemeMode, UnitMode,
};
use crate::history::{
    HistoryGroup, HistoryScale, HistoryStore, HistoryView, LocalDate, days_in_month,
    first_weekday_mon0, month_name,
};
use crate::metrics::Snapshot;
use crate::renderer::{Renderer, UiBtnKind, UiButton, available_fonts};
use crate::updater::{CURRENT_VERSION, UpdateStatus};
use std::cell::RefCell;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowW,
    GetSystemMetrics, HWND_TOP, ICON_BIG, ICON_SMALL, IDC_ARROW, LoadCursorW, LoadIconW,
    RegisterClassExW, RegisterWindowMessageW, SM_CXSCREEN, SM_CYSCREEN, SMTO_ABORTIFHUNG,
    SW_SHOW, SWP_NOZORDER, SendMessageTimeoutW, SendMessageW, SetForegroundWindow, SetWindowPos,
    ShowWindow, WM_CLOSE, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_PAINT,
    WM_SETICON, WNDCLASSEXW, WS_CAPTION, WS_SYSMENU,
};
use windows::core::{PCWSTR, w};

const GALLERY_CLASS: PCWSTR = w!("TrafficMonitorRsGalleryClass");
const WM_MOUSELEAVE_CODE: u32 = 0x02A3;
const VK_ESCAPE_CODE: usize = 0x1B;

pub const GALLERY_W_DIP: f32 = 860.0;
pub const GALLERY_H_DIP: f32 = 590.0;
pub const SIDEBAR_W_DIP: f32 = 196.0;
const CONTENT_X_DIP: f32 = SIDEBAR_W_DIP + 22.0;
const CONTENT_W_DIP: f32 = GALLERY_W_DIP - CONTENT_X_DIP - 22.0;

#[derive(Clone)]
pub enum GalleryAction {
    SwitchTab(usize),
    SelectSkin(SkinKind),
    SelectColor(ColorStyle),
    SelectTheme(ThemeMode),
    ToggleMainWindow,
    SetRenderMode(RenderMode),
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
    ToggleTaskbarSwapUpDown,
    SetUseTextLabels(bool),
    SetTaskbarUseTextLabels(bool),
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
    ToggleAutoCheckUpdates,
    CheckUpdatesNow,
    InstallUpdateNow,
    OpenGitHub,
    OpenReleases,
    OpenConfigFolder,
    OpenWebnex,
    SetHistoryView(HistoryView),
    SetHistoryGroup(HistoryGroup),
    SetHistoryScale(HistoryScale),
    HistoryPrevPage,
    HistoryNextPage,
    HistoryPrevMonth,
    HistoryNextMonth,
    ExportHistoryCsv,
    ClearHistoryClick,
    ReloadConfigFromDisk,
}

pub const HIST_ROWS_PER_PAGE: usize = 8;

pub struct HistoryUiState {
    pub store: HistoryStore,
    pub view: HistoryView,
    pub group: HistoryGroup,
    pub scale: HistoryScale,
    pub page: usize,
    pub cal_year: i32,
    pub cal_month: u32,
    pub selected_day: String,
    pub hover_row: Option<usize>,
    pub hover_cal_day: Option<u32>,
    pub clear_armed: bool,
    pub notice: Option<String>,
}

impl HistoryUiState {
    fn new() -> Self {
        let today = LocalDate::today();
        Self {
            store: HistoryStore::default(),
            view: HistoryView::List,
            group: HistoryGroup::Day,
            scale: HistoryScale::Log,
            page: 0,
            cal_year: today.year,
            cal_month: today.month,
            selected_day: today.key(),
            hover_row: None,
            hover_cal_day: None,
            clear_armed: false,
            notice: None,
        }
    }

    pub fn reload_from_disk(&mut self) {
        flush_daemon_history(false);
        self.store = HistoryStore::load();
        let total_rows = self.store.grouped_rows(self.group).len();
        let max_page = total_rows.saturating_sub(1) / HIST_ROWS_PER_PAGE;
        if self.page > max_page {
            self.page = max_page;
        }
    }
}

pub fn flush_daemon_history(reset_pending: bool) {
    let msg_id = unsafe { RegisterWindowMessageW(w!("TrafficMonitorRs.FlushHistory")) };
    if msg_id == 0 {
        return;
    }
    if let Ok(main_hwnd) = unsafe { FindWindowW(w!("TrafficMonitorRsClass"), None) }
        && !main_hwnd.is_invalid()
    {
        let mut _res = 0usize;
        unsafe {
            let _ = SendMessageTimeoutW(
                main_hwnd,
                msg_id,
                WPARAM(if reset_pending { 1 } else { 0 }),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                250,
                Some(&mut _res),
            );
        }
    }
}

struct GalleryState {
    hwnd: HWND,
    renderer: Renderer,
    tab: usize,
    cfg: Config,
    snapshot: Snapshot,
    update_status: UpdateStatus,
    hist: HistoryUiState,
    fonts: Vec<String>,
    hover_btn: Option<usize>,
    hover_skin: Option<usize>,
    hover_color: Option<usize>,
    hover_engine: Option<usize>,
    tracking: bool,
    on_action: fn(GalleryAction),
}

thread_local! {
    static GALLERY: RefCell<Option<GalleryState>> = const { RefCell::new(None) };
    static REGISTERED: RefCell<bool> = const { RefCell::new(false) };
    static DAEMON_CFG_MSG: RefCell<u32> = const { RefCell::new(0) };
}

fn build_buttons(
    tab: usize,
    cfg: &Config,
    fonts: &[String],
    update_status: &UpdateStatus,
    hist: &HistoryUiState,
) -> Vec<(UiButton, GalleryAction)> {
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

    // Left Sidebar Navigation (8 tabs)
    let nav_items = [
        "Skins",
        "Display & Units",
        "Taskbar",
        "Typography",
        "Rendering",
        "History",
        "Updates",
        "About & Help",
    ];
    for (i, lbl) in nav_items.iter().enumerate() {
        let y = 88.0 + i as f32 * 30.0;
        push(
            &mut out,
            10.0,
            y,
            SIDEBAR_W_DIP - 20.0,
            27.0,
            lbl,
            tab == i,
            UiBtnKind::NavItem,
            GalleryAction::SwitchTab(i),
        );
    }

    // Subtle Star on GitHub link pinned just above THEME in the sidebar
    push(
        &mut out,
        12.0,
        331.0,
        SIDEBAR_W_DIP - 24.0,
        22.0,
        "★ Star on GitHub",
        false,
        UiBtnKind::Segment,
        GalleryAction::OpenGitHub,
    );

    // Bottom-pinned Appearance Theme selector inside the left sidebar (2-col grid)
    let col_w = (SIDEBAR_W_DIP - 24.0 - 6.0) * 0.5;
    let theme_slots: [(ThemeMode, usize, usize, bool); 7] = [
        (ThemeMode::System, 0, 0, false),
        (ThemeMode::Dark, 1, 0, false),
        (ThemeMode::Light, 0, 1, false),
        (ThemeMode::NeumorphLight, 1, 1, false),
        (ThemeMode::NeumorphDark, 0, 2, false),
        (ThemeMode::SoftMint, 1, 2, false),
        (ThemeMode::WarmSakura, 0, 3, true),
    ];
    for (mode, col, row, full_width) in theme_slots {
        let bx = 12.0 + col as f32 * (col_w + 6.0);
        let by = 386.0 + row as f32 * 30.0;
        let bw = if full_width {
            SIDEBAR_W_DIP - 24.0
        } else {
            col_w
        };
        push(
            &mut out,
            bx,
            by,
            bw,
            25.0,
            mode.label(),
            cfg.theme == mode,
            UiBtnKind::Segment,
            GalleryAction::SelectTheme(mode),
        );
    }

    let x0 = CONTENT_X_DIP;
    let right = CONTENT_X_DIP + CONTENT_W_DIP;

    match tab {
        0 => {
            // Skins grid handled by hit_skin_or_color
        }
        1 => {
            // Display & Units Tab (Rendering moved to its own sidebar tab!)
            let c1_y = 122.0;
            push(&mut out, right - 58.0, c1_y + 18.0, 42.0, 22.0, "", cfg.widget_visible, UiBtnKind::Switch, GalleryAction::ToggleMainWindow);

            let c2_y = 190.0;
            push(&mut out, x0 + 96.0, c2_y + 12.0, 56.0, 24.0, "Auto", cfg.units == UnitMode::Auto, UiBtnKind::Segment, GalleryAction::SetUnitMode(UnitMode::Auto));
            push(&mut out, x0 + 158.0, c2_y + 12.0, 48.0, 24.0, "KB", cfg.units == UnitMode::Kb, UiBtnKind::Segment, GalleryAction::SetUnitMode(UnitMode::Kb));
            push(&mut out, x0 + 212.0, c2_y + 12.0, 48.0, 24.0, "MB", cfg.units == UnitMode::Mb, UiBtnKind::Segment, GalleryAction::SetUnitMode(UnitMode::Mb));

            push(&mut out, right - 208.0, c2_y + 12.0, 96.0, 24.0, "Bytes (B/s)", cfg.unit_bytes, UiBtnKind::Segment, GalleryAction::SetUnitBytes(true));
            push(&mut out, right - 106.0, c2_y + 12.0, 92.0, 24.0, "Bits (bps)", !cfg.unit_bytes, UiBtnKind::Segment, GalleryAction::SetUnitBytes(false));

            for d in 0u8..=3 {
                let lbl = match d {
                    0 => "0  (7)",
                    1 => "1  (7.4)",
                    2 => "2  (7.42)",
                    _ => "3  (7.421)",
                };
                push(&mut out, x0 + 196.0 + d as f32 * 104.0, c2_y + 58.0, 96.0, 24.0, lbl, cfg.decimal_places == d, UiBtnKind::Segment, GalleryAction::SetDecimals(d));
            }

            push(&mut out, x0 + 236.0, c2_y + 104.0, 42.0, 22.0, "", cfg.show_unit, UiBtnKind::Switch, GalleryAction::ToggleShowUnit);
            push(&mut out, right - 58.0, c2_y + 104.0, 42.0, 22.0, "", cfg.short_unit, UiBtnKind::Switch, GalleryAction::ToggleShortUnit);
            push(&mut out, x0 + 236.0, c2_y + 138.0, 42.0, 22.0, "", cfg.space_before_unit, UiBtnKind::Switch, GalleryAction::ToggleSpaceUnit);
            push(&mut out, right - 58.0, c2_y + 138.0, 42.0, 22.0, "", cfg.swap_up_down, UiBtnKind::Switch, GalleryAction::ToggleSwapUpDown);

            push(&mut out, x0 + 136.0, c2_y + 184.0, 114.0, 24.0, "↓ / ↑  Arrows", !cfg.use_text_labels, UiBtnKind::Segment, GalleryAction::SetUseTextLabels(false));
            push(&mut out, x0 + 258.0, c2_y + 184.0, 114.0, 24.0, "DN / UP  Text", cfg.use_text_labels, UiBtnKind::Segment, GalleryAction::SetUseTextLabels(true));

            let c3_y = 422.0;
            push(&mut out, x0 + 136.0, c3_y + 12.0, 68.0, 24.0, "CPU", cfg.show_cpu, UiBtnKind::Segment, GalleryAction::ToggleCpu);
            push(&mut out, x0 + 212.0, c3_y + 12.0, 68.0, 24.0, "RAM", cfg.show_ram, UiBtnKind::Segment, GalleryAction::ToggleRam);
            push(&mut out, right - 58.0, c3_y + 13.0, 42.0, 22.0, "", cfg.locked, UiBtnKind::Switch, GalleryAction::ToggleLock);
            push(&mut out, x0 + 236.0, c3_y + 47.0, 42.0, 22.0, "", crate::autostart::is_enabled(), UiBtnKind::Switch, GalleryAction::ToggleAutostart);
            push(&mut out, right - 58.0, c3_y + 47.0, 42.0, 22.0, "", cfg.auto_hide_fullscreen, UiBtnKind::Switch, GalleryAction::ToggleAutoHideFs);

            push(&mut out, x0 + 136.0, c3_y + 88.0, 82.0, 24.0, "0.5 sec", cfg.refresh_ms == 500, UiBtnKind::Segment, GalleryAction::SetRefreshMs(500));
            push(&mut out, x0 + 226.0, c3_y + 88.0, 82.0, 24.0, "1 sec", cfg.refresh_ms == 1000, UiBtnKind::Segment, GalleryAction::SetRefreshMs(1000));
            push(&mut out, x0 + 316.0, c3_y + 88.0, 82.0, 24.0, "2 sec", cfg.refresh_ms == 2000, UiBtnKind::Segment, GalleryAction::SetRefreshMs(2000));

            for (i, &op) in [65u8, 80, 92, 100].iter().enumerate() {
                push(&mut out, x0 + 136.0 + i as f32 * 90.0, c3_y + 120.0, 82.0, 24.0, &format!("{op}%"), cfg.opacity == op, UiBtnKind::Segment, GalleryAction::SetOpacity(op));
            }
        }
        2 => {
            // Taskbar Strip Tab
            let c1_y = 172.0;
            push(&mut out, right - 58.0, c1_y + 18.0, 42.0, 22.0, "", cfg.show_taskbar_wnd, UiBtnKind::Switch, GalleryAction::ToggleTaskbarWindow);
            push(&mut out, x0 + 92.0, c1_y + 68.0, 86.0, 24.0, "2-Row", cfg.taskbar_layout == TaskbarLayout::DualRow, UiBtnKind::Segment, GalleryAction::SetTaskbarLayout(TaskbarLayout::DualRow));
            push(&mut out, x0 + 184.0, c1_y + 68.0, 88.0, 24.0, "Single Row", cfg.taskbar_layout == TaskbarLayout::SingleRow, UiBtnKind::Segment, GalleryAction::SetTaskbarLayout(TaskbarLayout::SingleRow));
            push(&mut out, right - 166.0, c1_y + 68.0, 72.0, 24.0, "CPU", cfg.taskbar_show_cpu, UiBtnKind::Segment, GalleryAction::ToggleTaskbarCpu);
            push(&mut out, right - 86.0, c1_y + 68.0, 72.0, 24.0, "RAM", cfg.taskbar_show_ram, UiBtnKind::Segment, GalleryAction::ToggleTaskbarRam);

            push(&mut out, x0 + 236.0, c1_y + 114.0, 42.0, 22.0, "", cfg.taskbar_show_border, UiBtnKind::Switch, GalleryAction::ToggleTaskbarBorder);
            push(&mut out, right - 58.0, c1_y + 114.0, 42.0, 22.0, "", cfg.taskbar_show_meters, UiBtnKind::Switch, GalleryAction::ToggleTaskbarMeters);

            let c2_y = 334.0;
            for (i, &bm) in TaskbarBgMode::ALL.iter().enumerate() {
                push(&mut out, x0 + 132.0 + i as f32 * 119.0, c2_y + 16.0, 111.0, 24.0, bm.label(), cfg.taskbar_bg_mode == bm, UiBtnKind::Segment, GalleryAction::SetTaskbarBg(bm));
            }
            for (i, &cm) in TaskbarColorMode::ALL.iter().enumerate() {
                push(&mut out, x0 + 132.0 + i as f32 * 119.0, c2_y + 76.0, 111.0, 24.0, cm.label(), cfg.taskbar_color_mode == cm, UiBtnKind::Segment, GalleryAction::SetTaskbarColor(cm));
            }
            for (i, (lbl, gap)) in [("Compact (3px)", 3), ("Normal (8px)", 8), ("Wide (16px)", 16)].iter().enumerate() {
                push(&mut out, x0 + 132.0 + i as f32 * 119.0, c2_y + 122.0, 111.0, 24.0, lbl, cfg.taskbar_gap_px == *gap, UiBtnKind::Segment, GalleryAction::SetTaskbarGap(*gap));
            }
            push(&mut out, x0 + 132.0, c2_y + 160.0, 34.0, 24.0, "−", false, UiBtnKind::Stepper, GalleryAction::StepTaskbarFontSize(-0.5));
            push(&mut out, x0 + 250.0, c2_y + 160.0, 34.0, 24.0, "+", false, UiBtnKind::Stepper, GalleryAction::StepTaskbarFontSize(0.5));
            push(&mut out, x0 + 132.0, c2_y + 200.0, 114.0, 24.0, "↓ / ↑  Arrows", !cfg.taskbar_use_text_labels, UiBtnKind::Segment, GalleryAction::SetTaskbarUseTextLabels(false));
            push(&mut out, x0 + 254.0, c2_y + 200.0, 114.0, 24.0, "DN / UP  Text", cfg.taskbar_use_text_labels, UiBtnKind::Segment, GalleryAction::SetTaskbarUseTextLabels(true));
            push(&mut out, right - 58.0, c2_y + 201.0, 42.0, 22.0, "", cfg.taskbar_swap_up_down, UiBtnKind::Switch, GalleryAction::ToggleTaskbarSwapUpDown);
        }
        3 => {
            // Typography Tab
            push(&mut out, x0 + 100.0, 190.0, 34.0, 26.0, "−", false, UiBtnKind::Stepper, GalleryAction::StepFontSize(-0.5));
            push(&mut out, x0 + 214.0, 190.0, 34.0, 26.0, "+", false, UiBtnKind::Stepper, GalleryAction::StepFontSize(0.5));
            push(&mut out, right - 58.0, 192.0, 42.0, 22.0, "", cfg.font_italic, UiBtnKind::Switch, GalleryAction::ToggleFontItalic);

            for (i, &wt) in FontWeightKind::ALL.iter().enumerate() {
                push(&mut out, x0 + 100.0 + i as f32 * 102.0, 237.0, 94.0, 26.0, wt.label(), cfg.font_weight == wt, UiBtnKind::Segment, GalleryAction::SetFontWeight(wt));
            }

            let col_w = (CONTENT_W_DIP - 44.0) * 0.5;
            for (i, fam) in fonts.iter().take(10).enumerate() {
                let col = (i % 2) as f32;
                let row = (i / 2) as f32;
                let fx = x0 + 14.0 + col * (col_w + 16.0);
                let fy = 320.0 + row * 48.0;
                push(&mut out, fx, fy, col_w, 38.0, fam, cfg.font_family.eq_ignore_ascii_case(fam), UiBtnKind::FontItem, GalleryAction::SetFontFamily(fam.clone()));
            }
        }
        4 => {
            // Rendering Engine Tab — cards themselves are clickable via hit_rendering_card
        }
        5 => {
            // History Tab Toolbar (y = 144, h = 28)
            let ty = 144.0;
            let th = 26.0;
            push(&mut out, x0, ty, 50.0, th, "List", hist.view == HistoryView::List, UiBtnKind::Segment, GalleryAction::SetHistoryView(HistoryView::List));
            push(&mut out, x0 + 54.0, ty, 68.0, th, "Calendar", hist.view == HistoryView::Calendar, UiBtnKind::Segment, GalleryAction::SetHistoryView(HistoryView::Calendar));

            if hist.view == HistoryView::List {
                let gx = x0 + 132.0;
                push(&mut out, gx, ty, 44.0, th, "Day", hist.group == HistoryGroup::Day, UiBtnKind::Segment, GalleryAction::SetHistoryGroup(HistoryGroup::Day));
                push(&mut out, gx + 48.0, ty, 48.0, th, "Week", hist.group == HistoryGroup::Week, UiBtnKind::Segment, GalleryAction::SetHistoryGroup(HistoryGroup::Week));
                push(&mut out, gx + 100.0, ty, 54.0, th, "Month", hist.group == HistoryGroup::Month, UiBtnKind::Segment, GalleryAction::SetHistoryGroup(HistoryGroup::Month));
                push(&mut out, gx + 158.0, ty, 44.0, th, "Year", hist.group == HistoryGroup::Year, UiBtnKind::Segment, GalleryAction::SetHistoryGroup(HistoryGroup::Year));
            } else {
                let mx = x0 + 132.0;
                push(&mut out, mx, ty, 28.0, th, "‹", false, UiBtnKind::Stepper, GalleryAction::HistoryPrevMonth);
                push(&mut out, mx + 148.0, ty, 28.0, th, "›", false, UiBtnKind::Stepper, GalleryAction::HistoryNextMonth);
                let _ = month_name(hist.cal_month);
            }

            let sx = x0 + 344.0;
            push(&mut out, sx, ty, 52.0, th, "Linear", hist.scale == HistoryScale::Linear, UiBtnKind::Segment, GalleryAction::SetHistoryScale(HistoryScale::Linear));
            push(&mut out, sx + 56.0, ty, 42.0, th, "Log", hist.scale == HistoryScale::Log, UiBtnKind::Segment, GalleryAction::SetHistoryScale(HistoryScale::Log));

            let clear_lbl = if hist.clear_armed { "Confirm?" } else { "Clear" };
            let clear_w = if hist.clear_armed { 70.0 } else { 54.0 };
            push(&mut out, right - clear_w, ty, clear_w, th, clear_lbl, hist.clear_armed, UiBtnKind::Segment, GalleryAction::ClearHistoryClick);
            push(&mut out, right - clear_w - 6.0 - 82.0, ty, 82.0, th, "Export CSV", false, UiBtnKind::Segment, GalleryAction::ExportHistoryCsv);

            // List view pagination controls (when > 1 page)
            if hist.view == HistoryView::List {
                let total_rows = hist.store.grouped_rows(hist.group).len();
                let pages = (total_rows + HIST_ROWS_PER_PAGE - 1) / HIST_ROWS_PER_PAGE;
                if pages > 1 {
                    push(&mut out, x0 + 178.0, 535.0, 26.0, 22.0, "‹", false, UiBtnKind::Stepper, GalleryAction::HistoryPrevPage);
                    push(&mut out, x0 + 250.0, 535.0, 26.0, 22.0, "›", false, UiBtnKind::Stepper, GalleryAction::HistoryNextPage);
                }
            }
        }
        6 => {
            // Updates Tab
            match update_status {
                UpdateStatus::Available(info) => {
                    push(
                        &mut out,
                        right - 196.0,
                        94.0,
                        178.0,
                        32.0,
                        &format!("Install {}", info.version),
                        true,
                        UiBtnKind::Primary,
                        GalleryAction::InstallUpdateNow,
                    );
                    push(
                        &mut out,
                        right - 294.0,
                        94.0,
                        88.0,
                        32.0,
                        "Recheck",
                        false,
                        UiBtnKind::Segment,
                        GalleryAction::CheckUpdatesNow,
                    );
                }
                UpdateStatus::Checking => {
                    push(
                        &mut out,
                        right - 166.0,
                        94.0,
                        148.0,
                        32.0,
                        "Checking…",
                        false,
                        UiBtnKind::Segment,
                        GalleryAction::CheckUpdatesNow,
                    );
                }
                UpdateStatus::Downloading => {
                    push(
                        &mut out,
                        right - 186.0,
                        94.0,
                        168.0,
                        32.0,
                        "Downloading…",
                        false,
                        UiBtnKind::Segment,
                        GalleryAction::CheckUpdatesNow,
                    );
                }
                _ => {
                    push(
                        &mut out,
                        right - 166.0,
                        94.0,
                        148.0,
                        32.0,
                        "Check for Updates",
                        false,
                        UiBtnKind::Primary,
                        GalleryAction::CheckUpdatesNow,
                    );
                }
            }
            push(
                &mut out,
                right - 58.0,
                221.0,
                42.0,
                22.0,
                "",
                cfg.check_updates_on_start,
                UiBtnKind::Switch,
                GalleryAction::ToggleAutoCheckUpdates,
            );
        }
        _ => {
            // About & Help Tab — quick links row inside top brand card
            push(
                &mut out,
                x0 + 16.0,
                140.0,
                144.0,
                28.0,
                "★ Star on GitHub",
                false,
                UiBtnKind::Primary,
                GalleryAction::OpenGitHub,
            );
            push(
                &mut out,
                x0 + 170.0,
                140.0,
                96.0,
                28.0,
                "Releases",
                false,
                UiBtnKind::Segment,
                GalleryAction::OpenReleases,
            );
            push(
                &mut out,
                x0 + 276.0,
                140.0,
                118.0,
                28.0,
                "Config Folder",
                false,
                UiBtnKind::Segment,
                GalleryAction::OpenConfigFolder,
            );
            push(
                &mut out,
                x0 + 404.0,
                140.0,
                130.0,
                28.0,
                "webnex labs ↗",
                false,
                UiBtnKind::Segment,
                GalleryAction::OpenWebnex,
            );
        }
    }

    out
}

pub fn open_or_focus(
    cfg: Config,
    snapshot: Snapshot,
    update_status: UpdateStatus,
    initial_tab: usize,
    on_action: fn(GalleryAction),
) {
    let existing = GALLERY.with(|c| c.try_borrow().ok().and_then(|g| g.as_ref().map(|s| s.hwnd)));
    if let Some(h) = existing {
        GALLERY.with(|c| {
            if let Ok(mut guard) = c.try_borrow_mut()
                && let Some(st) = guard.as_mut()
            {
                st.tab = initial_tab.min(7);
                st.cfg = cfg;
                st.snapshot = snapshot;
                st.update_status = update_status;
                if st.tab == 5 {
                    st.hist.reload_from_disk();
                }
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
        let msg_id = unsafe { RegisterWindowMessageW(w!("TrafficMonitorRs.DaemonConfigChanged")) };
        DAEMON_CFG_MSG.with(|m| *m.borrow_mut() = msg_id);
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
            w!("TrafficMonitor by webnex labs — Settings"),
            style,
            100,
            100,
            860,
            590,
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
    let tab = initial_tab.min(7);
    let mut hist = HistoryUiState::new();
    if tab == 5 {
        hist.reload_from_disk();
    }
    GALLERY.with(|c| {
        *c.borrow_mut() = Some(GalleryState {
            hwnd,
            renderer,
            tab,
            cfg,
            snapshot,
            update_status,
            hist,
            fonts,
            hover_btn: None,
            hover_skin: None,
            hover_color: None,
            hover_engine: None,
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

pub fn is_open() -> bool {
    GALLERY.with(|c| c.try_borrow().ok().and_then(|g| g.as_ref().map(|_| ())).is_some())
}

pub fn active_tab() -> usize {
    GALLERY.with(|c| c.try_borrow().ok().and_then(|g| g.as_ref().map(|s| s.tab)).unwrap_or(0))
}

pub fn reload_history_view(notice: Option<String>) {
    GALLERY.with(|c| {
        if let Ok(mut guard) = c.try_borrow_mut()
            && let Some(st) = guard.as_mut()
        {
            st.hist.reload_from_disk();
            st.hist.clear_armed = false;
            st.hist.notice = notice;
            unsafe {
                let _ = InvalidateRect(Some(st.hwnd), None, false);
            }
        }
    });
}

pub fn set_history_notice(notice: Option<String>) {
    GALLERY.with(|c| {
        if let Ok(mut guard) = c.try_borrow_mut()
            && let Some(st) = guard.as_mut()
        {
            st.hist.notice = notice;
            st.hist.clear_armed = false;
            unsafe {
                let _ = InvalidateRect(Some(st.hwnd), None, false);
            }
        }
    });
}

pub fn export_history_now() -> Result<std::path::PathBuf, String> {
    GALLERY.with(|c| {
        let Ok(mut guard) = c.try_borrow_mut() else {
            return Err("Settings UI busy".to_string());
        };
        let Some(st) = guard.as_mut() else {
            return Err("Settings UI closed".to_string());
        };
        st.hist.reload_from_disk();
        st.hist.store.export_csv()
    })
}

fn hit_rendering_card(tab: usize, dip_x: f32, dip_y: f32) -> Option<usize> {
    if tab != 4 {
        return None;
    }
    let gap = 12.0_f32;
    let cw = (CONTENT_W_DIP - gap) * 0.5;
    let cy = 72.0_f32;
    let ch = 152.0_f32;
    if dip_y >= cy && dip_y <= cy + ch {
        if dip_x >= CONTENT_X_DIP && dip_x <= CONTENT_X_DIP + cw {
            return Some(0); // GDI (Lite)
        }
        if dip_x >= CONTENT_X_DIP + cw + gap && dip_x <= CONTENT_X_DIP + CONTENT_W_DIP {
            return Some(1); // Direct2D
        }
    }
    None
}

fn hit_history_target(tab: usize, hist: &HistoryUiState, dip_x: f32, dip_y: f32) -> (Option<usize>, Option<u32>) {
    if tab != 5 {
        return (None, None);
    }
    if hist.view == HistoryView::List {
        if dip_x >= CONTENT_X_DIP && dip_x <= CONTENT_X_DIP + CONTENT_W_DIP && dip_y >= 216.0 && dip_y < 216.0 + HIST_ROWS_PER_PAGE as f32 * 38.0 {
            let row = ((dip_y - 216.0) / 38.0) as usize;
            let total_rows = hist.store.grouped_rows(hist.group).len();
            let start = hist.page * HIST_ROWS_PER_PAGE;
            if start + row < total_rows {
                return (Some(row), None);
            }
        }
    } else {
        let gap = 6.0_f32;
        let pad = 14.0_f32;
        let cw = (CONTENT_W_DIP - pad * 2.0 - gap * 6.0) / 7.0;
        let ch = 45.0_f32;
        let gx0 = CONTENT_X_DIP + pad;
        let gy0 = 214.0_f32;
        let first = first_weekday_mon0(hist.cal_year, hist.cal_month);
        let dim = days_in_month(hist.cal_year, hist.cal_month);
        for d in 1..=dim {
            let idx = first + (d - 1) as usize;
            let col = (idx % 7) as f32;
            let row = (idx / 7) as f32;
            let x = gx0 + col * (cw + gap);
            let y = gy0 + row * (ch + gap);
            if dip_x >= x && dip_x <= x + cw && dip_y >= y && dip_y <= y + ch {
                return (None, Some(d));
            }
        }
    }
    (None, None)
}

pub fn sync_state(cfg: Config, snapshot: Snapshot, update_status: UpdateStatus) {
    GALLERY.with(|c| {
        if let Ok(mut guard) = c.try_borrow_mut()
            && let Some(st) = guard.as_mut()
        {
            st.cfg = cfg;
            st.snapshot = snapshot;
            st.update_status = update_status;
            unsafe {
                let _ = InvalidateRect(Some(st.hwnd), None, false);
            }
        }
    });
}

fn hit_skin_or_color(tab: usize, dip_x: f32, dip_y: f32) -> (Option<usize>, Option<usize>) {
    // Accent color dots live in the bottom of the left sidebar (visible on ALL tabs!)
    for i in 0..ColorStyle::ALL.len() {
        let cx = 26.0 + i as f32 * 28.5;
        let cy = 552.0;
        let dx = dip_x - cx;
        let dy = dip_y - cy;
        if dx * dx + dy * dy <= 12.5 * 12.5 {
            return (None, Some(i));
        }
    }

    if tab != 0 {
        return (None, None);
    }

    let gap = 10.0_f32;
    let card_w = (CONTENT_W_DIP - gap * 2.0) / 3.0;
    let card_h = 92.0_f32;
    let grid_top = 72.0_f32;
    for idx in 0..SkinKind::ALL.len() {
        let col = (idx % 3) as f32;
        let row = (idx / 3) as f32;
        let x = CONTENT_X_DIP + col * (card_w + gap);
        let y = grid_top + row * (card_h + gap);
        if dip_x >= x && dip_x <= x + card_w && dip_y >= y && dip_y <= y + card_h {
            return (Some(idx), None);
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

pub fn installed_version() -> &'static str {
    CURRENT_VERSION
}

extern "system" fn gallery_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let daemon_cfg_msg = DAEMON_CFG_MSG.with(|m| *m.borrow());
    if daemon_cfg_msg != 0 && msg == daemon_cfg_msg {
        let cb = GALLERY.with(|c| c.try_borrow().ok().and_then(|g| g.as_ref().map(|s| s.on_action)));
        if let Some(cb) = cb {
            cb(GalleryAction::ReloadConfigFromDisk);
        }
        return LRESULT(0);
    }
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
                    let pairs = build_buttons(st.tab, &st.cfg, &st.fonts, &st.update_status, &st.hist);
                    let buttons: Vec<UiButton> = pairs.into_iter().map(|(b, _)| b).collect();
                    let _ = unsafe {
                        st.renderer.render_settings_window(
                            hwnd,
                            GALLERY_W_DIP,
                            GALLERY_H_DIP,
                            st.tab,
                            &st.cfg,
                            &st.snapshot,
                            &st.update_status,
                            &st.hist,
                            &buttons,
                            st.hover_btn,
                            st.hover_skin,
                            st.hover_color,
                            st.hover_engine,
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
                    let pairs = build_buttons(st.tab, &st.cfg, &st.fonts, &st.update_status, &st.hist);
                    let hb = pairs.iter().position(|(b, _)| {
                        dx >= b.x && dx <= b.x + b.w && dy >= b.y && dy <= b.y + b.h
                    });
                    let (hs, hc) = if hb.is_none() {
                        hit_skin_or_color(st.tab, dx, dy)
                    } else {
                        (None, None)
                    };
                    let he = if hb.is_none() { hit_rendering_card(st.tab, dx, dy) } else { None };
                    let (hrow, hcal) = if hb.is_none() {
                        hit_history_target(st.tab, &st.hist, dx, dy)
                    } else {
                        (None, None)
                    };
                    if st.hover_btn != hb
                        || st.hover_skin != hs
                        || st.hover_color != hc
                        || st.hover_engine != he
                        || st.hist.hover_row != hrow
                        || st.hist.hover_cal_day != hcal
                    {
                        st.hover_btn = hb;
                        st.hover_skin = hs;
                        st.hover_color = hc;
                        st.hover_engine = he;
                        st.hist.hover_row = hrow;
                        st.hist.hover_cal_day = hcal;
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
                    if st.hover_btn.is_some()
                        || st.hover_skin.is_some()
                        || st.hover_color.is_some()
                        || st.hover_engine.is_some()
                        || st.hist.hover_row.is_some()
                        || st.hist.hover_cal_day.is_some()
                    {
                        st.hover_btn = None;
                        st.hover_skin = None;
                        st.hover_color = None;
                        st.hover_engine = None;
                        st.hist.hover_row = None;
                        st.hist.hover_cal_day = None;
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
                let pairs = build_buttons(st.tab, &st.cfg, &st.fonts, &st.update_status, &st.hist);
                if let Some((_, act)) = pairs.into_iter().find(|(b, _)| {
                    dx >= b.x && dx <= b.x + b.w && dy >= b.y && dy <= b.y + b.h
                }) {
                    match act {
                        GalleryAction::SwitchTab(t) => {
                            st.tab = t;
                            st.hover_btn = None;
                            st.hover_skin = None;
                            st.hover_color = None;
                            st.hover_engine = None;
                            st.hist.hover_row = None;
                            st.hist.hover_cal_day = None;
                            st.hist.clear_armed = false;
                            st.hist.notice = None;
                            if t == 5 {
                                st.hist.reload_from_disk();
                            }
                            unsafe {
                                let _ = InvalidateRect(Some(hwnd), None, false);
                            }
                            return None;
                        }
                        GalleryAction::SetHistoryView(v) => {
                            st.hist.view = v;
                            st.hist.clear_armed = false;
                            st.hist.notice = None;
                            unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
                            return None;
                        }
                        GalleryAction::SetHistoryGroup(g) => {
                            st.hist.group = g;
                            st.hist.page = 0;
                            st.hist.clear_armed = false;
                            st.hist.notice = None;
                            unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
                            return None;
                        }
                        GalleryAction::SetHistoryScale(sc) => {
                            st.hist.scale = sc;
                            unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
                            return None;
                        }
                        GalleryAction::HistoryPrevPage => {
                            st.hist.page = st.hist.page.saturating_sub(1);
                            unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
                            return None;
                        }
                        GalleryAction::HistoryNextPage => {
                            let total = st.hist.store.grouped_rows(st.hist.group).len();
                            let max_p = total.saturating_sub(1) / HIST_ROWS_PER_PAGE;
                            if st.hist.page < max_p {
                                st.hist.page += 1;
                            }
                            unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
                            return None;
                        }
                        GalleryAction::HistoryPrevMonth => {
                            if st.hist.cal_month <= 1 {
                                st.hist.cal_month = 12;
                                st.hist.cal_year -= 1;
                            } else {
                                st.hist.cal_month -= 1;
                            }
                            unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
                            return None;
                        }
                        GalleryAction::HistoryNextMonth => {
                            if st.hist.cal_month >= 12 {
                                st.hist.cal_month = 1;
                                st.hist.cal_year += 1;
                            } else {
                                st.hist.cal_month += 1;
                            }
                            unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
                            return None;
                        }
                        GalleryAction::ClearHistoryClick => {
                            if !st.hist.clear_armed {
                                st.hist.clear_armed = true;
                                st.hist.notice = Some("Click Confirm? again to erase all saved history.".to_string());
                                unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
                                return None;
                            }
                        }
                        _ => {}
                    }
                    return Some((st.on_action, act));
                }
                if let Some(eng) = hit_rendering_card(st.tab, dx, dy) {
                    let mode = if eng == 0 { RenderMode::Gdi } else { RenderMode::Direct2d };
                    return Some((st.on_action, GalleryAction::SetRenderMode(mode)));
                }
                let (_, hcal) = hit_history_target(st.tab, &st.hist, dx, dy);
                if let Some(day) = hcal {
                    st.hist.selected_day = format!("{:04}-{:02}-{:02}", st.hist.cal_year, st.hist.cal_month, day);
                    st.hist.notice = None;
                    unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
                    return None;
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
