use crate::config::UnitMode;
use std::time::Instant;
use windows::Win32::Foundation::{FILETIME, NO_ERROR};
use windows::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetIfTable2, IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL, MIB_IF_ROW2,
    MIB_IF_TABLE2,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

#[derive(Debug, Clone)]
pub struct AdapterInfo {
    pub luid: u64,
    pub name: String,
    pub is_hardware: bool,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

pub const HISTORY_LEN: usize = 40;

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub down_bps: f64,
    pub up_bps: f64,
    pub cpu_pct: f32,
    pub ram_pct: f32,
    pub ram_used_gb: f64,
    pub ram_total_gb: f64,
    pub session_rx: u64,
    pub session_tx: u64,
    pub active_adapter: String,
    pub adapters: Vec<AdapterInfo>,
    pub down_history: [f64; HISTORY_LEN],
    pub up_history: [f64; HISTORY_LEN],
    pub history_head: usize,
    pub history_count: usize,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            down_bps: 0.0,
            up_bps: 0.0,
            cpu_pct: 0.0,
            ram_pct: 0.0,
            ram_used_gb: 0.0,
            ram_total_gb: 0.0,
            session_rx: 0,
            session_tx: 0,
            active_adapter: String::new(),
            adapters: Vec::new(),
            down_history: [0.0; HISTORY_LEN],
            up_history: [0.0; HISTORY_LEN],
            history_head: 0,
            history_count: 0,
        }
    }
}

impl Snapshot {
    /// Returns the `i`-th oldest sample `(down_bps, up_bps)` across `0..HISTORY_LEN`.
    /// Older slots before `history_count` samples exist return `(0.0, 0.0)`.
    pub fn history_at(&self, i: usize) -> (f64, f64) {
        let pad = HISTORY_LEN.saturating_sub(self.history_count);
        if i < pad {
            return (0.0, 0.0);
        }
        let offset = i - pad;
        let oldest = (self.history_head + HISTORY_LEN - self.history_count) % HISTORY_LEN;
        let idx = (oldest + offset) % HISTORY_LEN;
        (self.down_history[idx], self.up_history[idx])
    }

    pub fn peak_bps(&self) -> f64 {
        let mut peak = 1024.0_f64; // minimum 1 KB/s scale floor
        for i in 0..HISTORY_LEN {
            let (d, u) = self.history_at(i);
            if d > peak {
                peak = d;
            }
            if u > peak {
                peak = u;
            }
        }
        peak
    }
}

pub struct MetricsCollector {
    last_time: Instant,
    prev_idle: u64,
    prev_kernel: u64,
    prev_user: u64,
    prev_rx: Option<u64>,
    prev_tx: Option<u64>,
    prev_luid: Option<u64>,
    session_rx: u64,
    session_tx: u64,
    pub snapshot: Snapshot,
}

impl MetricsCollector {
    pub fn new() -> Self {
        let (idle, kernel, user) = read_cpu_times();
        let mut collector = Self {
            last_time: Instant::now(),
            prev_idle: idle,
            prev_kernel: kernel,
            prev_user: user,
            prev_rx: None,
            prev_tx: None,
            prev_luid: None,
            session_rx: 0,
            session_tx: 0,
            snapshot: Snapshot::default(),
        };
        collector.sample(None);
        collector
    }

    pub fn reset_session(&mut self) {
        self.session_rx = 0;
        self.session_tx = 0;
        self.snapshot.session_rx = 0;
        self.snapshot.session_tx = 0;
    }

    pub fn sample(&mut self, selected_luid: Option<u64>) -> &Snapshot {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_time).as_secs_f64();
        self.last_time = now;

        // CPU
        let (idle, kernel, user) = read_cpu_times();
        let d_idle = idle.saturating_sub(self.prev_idle);
        let d_kernel = kernel.saturating_sub(self.prev_kernel);
        let d_user = user.saturating_sub(self.prev_user);
        self.prev_idle = idle;
        self.prev_kernel = kernel;
        self.prev_user = user;

        let total = d_kernel.saturating_add(d_user);
        let cpu_pct = if total > 0 {
            let busy = total.saturating_sub(d_idle);
            ((busy as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32
        } else {
            self.snapshot.cpu_pct
        };

        // RAM
        let (ram_pct, ram_used_gb, ram_total_gb) = read_memory();

        // Network (reuse Vec buffer to avoid per-tick allocation churn)
        let mut adapters = std::mem::take(&mut self.snapshot.adapters);
        list_active_adapters_into(&mut adapters);
        let (rx_total, tx_total, active_name) = aggregate_counters(&adapters, selected_luid);

        let selection_changed = self.prev_luid != selected_luid;
        self.prev_luid = selected_luid;

        let (down_bps, up_bps) = if selection_changed {
            self.prev_rx = Some(rx_total);
            self.prev_tx = Some(tx_total);
            (0.0, 0.0)
        } else if let (Some(prx), Some(ptx)) = (self.prev_rx, self.prev_tx) {
            let d_rx = rx_total.saturating_sub(prx);
            let d_tx = tx_total.saturating_sub(ptx);
            self.prev_rx = Some(rx_total);
            self.prev_tx = Some(tx_total);
            if elapsed >= 0.05 {
                // Guard against spurious spikes when an adapter appears/disappears.
                let rx_rate = d_rx as f64 / elapsed;
                let tx_rate = d_tx as f64 / elapsed;
                if rx_rate < 12.5 * 1024.0 * 1024.0 * 1024.0 {
                    self.session_rx = self.session_rx.saturating_add(d_rx);
                }
                if tx_rate < 12.5 * 1024.0 * 1024.0 * 1024.0 {
                    self.session_tx = self.session_tx.saturating_add(d_tx);
                }
                (rx_rate, tx_rate)
            } else {
                (self.snapshot.down_bps, self.snapshot.up_bps)
            }
        } else {
            self.prev_rx = Some(rx_total);
            self.prev_tx = Some(tx_total);
            (0.0, 0.0)
        };

        let mut down_history = self.snapshot.down_history;
        let mut up_history = self.snapshot.up_history;
        let mut history_head = self.snapshot.history_head;
        let mut history_count = self.snapshot.history_count;
        if selection_changed {
            down_history = [0.0; HISTORY_LEN];
            up_history = [0.0; HISTORY_LEN];
            history_head = 0;
            history_count = 0;
        } else {
            down_history[history_head] = down_bps;
            up_history[history_head] = up_bps;
            history_head = (history_head + 1) % HISTORY_LEN;
            if history_count < HISTORY_LEN {
                history_count += 1;
            }
        }

        self.snapshot = Snapshot {
            down_bps,
            up_bps,
            cpu_pct,
            ram_pct,
            ram_used_gb,
            ram_total_gb,
            session_rx: self.session_rx,
            session_tx: self.session_tx,
            active_adapter: active_name,
            adapters,
            down_history,
            up_history,
            history_head,
            history_count,
        };
        &self.snapshot
    }
}

fn filetime_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

fn read_cpu_times() -> (u64, u64, u64) {
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    let ok = unsafe {
        GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).is_ok()
    };
    if ok {
        (
            filetime_to_u64(idle),
            filetime_to_u64(kernel),
            filetime_to_u64(user),
        )
    } else {
        (0, 0, 0)
    }
}

fn read_memory() -> (f32, f64, f64) {
    let mut mem = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let ok = unsafe { GlobalMemoryStatusEx(&mut mem).is_ok() };
    if ok && mem.ullTotalPhys > 0 {
        let total = mem.ullTotalPhys as f64 / (1024.0 * 1024.0 * 1024.0);
        let avail = mem.ullAvailPhys as f64 / (1024.0 * 1024.0 * 1024.0);
        let used = (total - avail).max(0.0);
        let pct = ((used / total) * 100.0).clamp(0.0, 100.0) as f32;
        (pct, used, total)
    } else {
        (0.0, 0.0, 0.0)
    }
}

fn utf16_array_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

pub fn list_active_adapters_into(result: &mut Vec<AdapterInfo>) {
    result.clear();
    let mut table_ptr: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    let err = unsafe { GetIfTable2(&mut table_ptr) };
    if err != NO_ERROR || table_ptr.is_null() {
        return;
    }

    unsafe {
        let table = &*table_ptr;
        let rows: &[MIB_IF_ROW2] =
            std::slice::from_raw_parts(table.Table.as_ptr(), table.NumEntries as usize);
        for row in rows {
            if row.OperStatus != IfOperStatusUp {
                continue;
            }
            if row.Type == IF_TYPE_SOFTWARE_LOOPBACK || row.Type == IF_TYPE_TUNNEL {
                continue;
            }
            // Bit 0: HardwareInterface, Bit 1: FilterInterface
            let flags = row.InterfaceAndOperStatusFlags._bitfield;
            let is_filter = (flags & 0x02) != 0;
            if is_filter {
                continue;
            }
            let is_hardware = (flags & 0x01) != 0;

            // Skip empty-name virtual stubs with no traffic unless hardware.
            if !is_hardware && row.InOctets == 0 && row.OutOctets == 0 {
                continue;
            }

            let mut name = utf16_array_to_string(&row.Alias);
            if name.is_empty() {
                name = utf16_array_to_string(&row.Description);
            }
            let luid = row.InterfaceLuid.Value;

            result.push(AdapterInfo {
                luid,
                name,
                is_hardware,
                rx_bytes: row.InOctets,
                tx_bytes: row.OutOctets,
            });
        }
        FreeMibTable(table_ptr.cast());
    }

    // Sort hardware adapters first, then by name.
    result.sort_by(|a, b| b.is_hardware.cmp(&a.is_hardware).then_with(|| a.name.cmp(&b.name)));
}

fn aggregate_counters(adapters: &[AdapterInfo], selected_luid: Option<u64>) -> (u64, u64, String) {
    if let Some(target) = selected_luid {
        if let Some(a) = adapters.iter().find(|a| a.luid == target) {
            return (a.rx_bytes, a.tx_bytes, a.name.clone());
        }
        return (0, 0, "Disconnected".to_string());
    }

    let has_hw = adapters.iter().any(|a| a.is_hardware);
    let mut rx = 0u64;
    let mut tx = 0u64;
    let mut primary_name = String::new();
    let mut count = 0usize;
    let mut max_bytes = 0u64;

    for a in adapters {
        if has_hw && !a.is_hardware {
            continue;
        }
        rx = rx.saturating_add(a.rx_bytes);
        tx = tx.saturating_add(a.tx_bytes);
        count += 1;
        let sum = a.rx_bytes.saturating_add(a.tx_bytes);
        if sum >= max_bytes {
            max_bytes = sum;
            primary_name = a.name.clone();
        }
    }

    let label = match count {
        0 => "No Connection".to_string(),
        1 => primary_name,
        n => format!("{primary_name} (+{})", n - 1),
    };
    (rx, tx, label)
}

pub fn format_speed_cfg(bytes_per_sec: f64, cfg: &crate::config::Config) -> String {
    let raw = if cfg.unit_bytes {
        bytes_per_sec.max(0.0)
    } else {
        bytes_per_sec.max(0.0) * 8.0
    };
    let decimals = cfg.decimal_places.min(3) as usize;

    let (base_k, base_m, base_g) = if cfg.unit_bytes {
        (1024.0_f64, 1024.0 * 1024.0, 1024.0 * 1024.0 * 1024.0)
    } else {
        (1000.0_f64, 1_000_000.0, 1_000_000_000.0)
    };

    let (val, unit) = match cfg.units {
        UnitMode::Kb => (
            raw / base_k,
            unit_label('K', cfg.unit_bytes, cfg.short_unit),
        ),
        UnitMode::Mb => (
            raw / base_m,
            unit_label('M', cfg.unit_bytes, cfg.short_unit),
        ),
        UnitMode::Auto => {
            if raw >= base_g {
                (raw / base_g, unit_label('G', cfg.unit_bytes, cfg.short_unit))
            } else if raw >= base_m {
                (raw / base_m, unit_label('M', cfg.unit_bytes, cfg.short_unit))
            } else if raw >= base_k {
                (raw / base_k, unit_label('K', cfg.unit_bytes, cfg.short_unit))
            } else {
                (raw, unit_label('B', cfg.unit_bytes, cfg.short_unit))
            }
        }
    };

    let num = match decimals {
        0 => format!("{val:.0}"),
        1 => format!("{val:.1}"),
        2 => format!("{val:.2}"),
        _ => format!("{val:.3}"),
    };

    if !cfg.show_unit {
        num
    } else if cfg.space_before_unit {
        format!("{num} {unit}")
    } else {
        format!("{num}{unit}")
    }
}

fn unit_label(prefix: char, bytes: bool, short: bool) -> &'static str {
    match (prefix, bytes, short) {
        ('B', true, true) => "B",
        ('B', true, false) => "B/s",
        ('B', false, true) => "b",
        ('B', false, false) => "bps",
        ('K', true, true) => "K",
        ('K', true, false) => "KB/s",
        ('K', false, true) => "K",
        ('K', false, false) => "Kbps",
        ('M', true, true) => "M",
        ('M', true, false) => "MB/s",
        ('M', false, true) => "M",
        ('M', false, false) => "Mbps",
        ('G', true, true) => "G",
        ('G', true, false) => "GB/s",
        ('G', false, true) => "G",
        ('G', false, false) => "Gbps",
        _ => "B/s",
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}
