use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::Win32::System::SystemInformation::GetLocalTime;

const MAX_DAYS: usize = 3660;
const FLUSH_INTERVAL: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HistoryView {
    #[default]
    List,
    Calendar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HistoryGroup {
    #[default]
    Day,
    Week,
    Month,
    Year,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HistoryScale {
    Linear,
    #[default]
    Log,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct DayTraffic {
    pub rx: u64,
    pub tx: u64,
    #[serde(default)]
    pub peak_down: f64,
    #[serde(default)]
    pub peak_up: f64,
    #[serde(default)]
    pub active_secs: u32,
}

impl DayTraffic {
    pub fn total(&self) -> u64 {
        self.rx.saturating_add(self.tx)
    }

    fn merge(&mut self, delta: &DayTraffic) {
        self.rx = self.rx.saturating_add(delta.rx);
        self.tx = self.tx.saturating_add(delta.tx);
        if delta.peak_down > self.peak_down {
            self.peak_down = delta.peak_down;
        }
        if delta.peak_up > self.peak_up {
            self.peak_up = delta.peak_up;
        }
        self.active_secs = self.active_secs.saturating_add(delta.active_secs);
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HistoryStore {
    #[serde(default)]
    pub days: BTreeMap<String, DayTraffic>,
}

#[derive(Debug, Clone)]
pub struct HistoryRow {
    pub label: String,
    pub rx: u64,
    pub tx: u64,
    pub total: u64,
    pub peak_down: f64,
    pub active_secs: u32,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct HistorySummary {
    pub today_rx: u64,
    pub today_tx: u64,
    pub week_total: u64,
    pub week_days: u32,
    pub month_total: u64,
    pub month_days: u32,
    pub all_total: u64,
    pub peak_day_total: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalDate {
    pub year: i32,
    pub month: u32, // 1..=12
    pub day: u32,   // 1..=31
    pub weekday: u32, // 0=Sun..=6=Sat
}

impl LocalDate {
    pub fn today() -> Self {
        let st = unsafe { GetLocalTime() };
        Self {
            year: st.wYear as i32,
            month: st.wMonth as u32,
            day: st.wDay as u32,
            weekday: st.wDayOfWeek as u32,
        }
    }

    pub fn key(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    pub fn parse_key(s: &str) -> Option<Self> {
        let mut it = s.split('-');
        let year: i32 = it.next()?.parse().ok()?;
        let month: u32 = it.next()?.parse().ok()?;
        let day: u32 = it.next()?.parse().ok()?;
        if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
            return None;
        }
        Some(Self {
            year,
            month,
            day,
            weekday: weekday_sun0(year, month, day),
        })
    }

    pub fn weekday_short(self) -> &'static str {
        const NAMES: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
        NAMES[(self.weekday as usize) % 7]
    }

    pub fn days_ago(self, n: i64) -> Self {
        from_epoch_days(to_epoch_days(self.year, self.month, self.day) - n)
    }

    pub fn iso_week_label(self) -> String {
        // Group cleanly by Monday-start week key (YYYY-MM-DD of that week's Monday).
        let mon_offset = ((self.weekday + 6) % 7) as i64;
        let mon = self.days_ago(mon_offset);
        format!("Wk {:04}-{:02}-{:02}", mon.year, mon.month, mon.day)
    }
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

pub fn month_name(month: u32) -> &'static str {
    const NAMES: [&str; 12] = [
        "January", "February", "March", "April", "May", "June",
        "July", "August", "September", "October", "November", "December",
    ];
    NAMES[((month.saturating_sub(1)) as usize).min(11)]
}

/// Returns 0=Sun..=6=Sat (Tomohiko Sakamoto's algorithm).
pub fn weekday_sun0(year: i32, month: u32, day: u32) -> u32 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if month < 3 { year - 1 } else { year };
    let m = month.clamp(1, 12) as usize - 1;
    let w = (y + y / 4 - y / 100 + y / 400 + T[m] + day as i32).rem_euclid(7);
    w as u32
}

/// Returns 0=Mon..=6=Sun for calendar grids.
pub fn first_weekday_mon0(year: i32, month: u32) -> usize {
    ((weekday_sun0(year, month, 1) + 6) % 7) as usize
}

// Howard Hinnant's civil <-> epoch days algorithms (zero dependencies).
fn to_epoch_days(year: i32, month: u32, day: u32) -> i64 {
    let y = year as i64 - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = month as i64;
    let d = day as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn from_epoch_days(z: i64) -> LocalDate {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = (y + if m <= 2 { 1 } else { 0 }) as i32;
    let month = m as u32;
    let day = d as u32;
    LocalDate {
        year,
        month,
        day,
        weekday: weekday_sun0(year, month, day),
    }
}

pub fn history_path() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(base).join("TrafficMonitor").join("history.json"))
}

impl HistoryStore {
    pub fn load() -> Self {
        let Some(path) = history_path() else {
            return Self::default();
        };
        let Ok(raw) = fs::read_to_string(&path) else {
            return Self::default();
        };
        let clean = raw.trim_start_matches('\u{FEFF}');
        serde_json::from_str(clean).unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = history_path() else {
            return;
        };
        let Some(parent) = path.parent() else {
            return;
        };
        if fs::create_dir_all(parent).is_err() {
            return;
        }
        let Ok(json) = serde_json::to_string_pretty(self) else {
            return;
        };
        let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
        if let Ok(mut file) = fs::File::create(&tmp) {
            use std::io::Write;
            if file.write_all(json.as_bytes()).is_ok() && file.sync_all().is_ok() {
                drop(file);
                let _ = fs::rename(&tmp, &path);
                return;
            }
        }
        let _ = fs::remove_file(&tmp);
    }

    pub fn clear_disk() {
        let empty = Self::default();
        empty.save();
    }

    pub fn prune(&mut self) {
        while self.days.len() > MAX_DAYS {
            let Some(oldest) = self.days.keys().next().cloned() else {
                break;
            };
            self.days.remove(&oldest);
        }
    }

    pub fn summary(&self) -> HistorySummary {
        let today = LocalDate::today();
        let today_key = today.key();
        let week_start = today.days_ago(6).key();
        let month_prefix = format!("{:04}-{:02}-", today.year, today.month);
        let mut s = HistorySummary::default();

        for (k, d) in &self.days {
            let tot = d.total();
            s.all_total = s.all_total.saturating_add(tot);
            if tot > s.peak_day_total {
                s.peak_day_total = tot;
            }
            if *k == today_key {
                s.today_rx = d.rx;
                s.today_tx = d.tx;
            }
            if k.as_str() >= week_start.as_str() && k.as_str() <= today_key.as_str() {
                s.week_total = s.week_total.saturating_add(tot);
                if tot > 0 {
                    s.week_days += 1;
                }
            }
            if k.starts_with(&month_prefix) {
                s.month_total = s.month_total.saturating_add(tot);
                if tot > 0 {
                    s.month_days += 1;
                }
            }
        }
        s
    }

    pub fn grouped_rows(&self, group: HistoryGroup) -> Vec<HistoryRow> {
        let mut buckets: BTreeMap<String, HistoryRow> = BTreeMap::new();
        for (k, d) in &self.days {
            let Some(date) = LocalDate::parse_key(k) else {
                continue;
            };
            let (sort_key, display_label) = match group {
                HistoryGroup::Day => (k.clone(), format!("{} ({})", k, date.weekday_short())),
                HistoryGroup::Week => {
                    let lbl = date.iso_week_label();
                    (lbl.clone(), lbl)
                }
                HistoryGroup::Month => {
                    let sk = format!("{:04}-{:02}", date.year, date.month);
                    (sk, format!("{} {:04}", month_name(date.month), date.year))
                }
                HistoryGroup::Year => {
                    let sk = format!("{:04}", date.year);
                    (sk.clone(), sk)
                }
            };
            let entry = buckets.entry(sort_key).or_insert_with(|| HistoryRow {
                label: display_label,
                rx: 0,
                tx: 0,
                total: 0,
                peak_down: 0.0,
                active_secs: 0,
            });
            entry.rx = entry.rx.saturating_add(d.rx);
            entry.tx = entry.tx.saturating_add(d.tx);
            entry.total = entry.total.saturating_add(d.total());
            if d.peak_down > entry.peak_down {
                entry.peak_down = d.peak_down;
            }
            entry.active_secs = entry.active_secs.saturating_add(d.active_secs);
        }
        let mut rows: Vec<HistoryRow> = buckets.into_values().collect();
        rows.reverse(); // Newest first
        rows
    }

    pub fn month_total(&self, year: i32, month: u32) -> u64 {
        let prefix = format!("{:04}-{:02}-", year, month);
        self.days
            .iter()
            .filter(|(k, _)| k.starts_with(&prefix))
            .map(|(_, d)| d.total())
            .sum()
    }

    pub fn export_csv(&self) -> Result<PathBuf, String> {
        let desktop = std::env::var_os("USERPROFILE")
            .map(|u| PathBuf::from(u).join("Desktop"))
            .or_else(|| history_path().and_then(|p| p.parent().map(|d| d.to_path_buf())))
            .ok_or_else(|| "Could not determine export folder".to_string())?;
        let _ = fs::create_dir_all(&desktop);
        let out_path = desktop.join("TrafficMonitor-history.csv");
        let mut csv = String::from("Date,Weekday,DownloadBytes,UploadBytes,TotalBytes,PeakDownBps,TrackedSeconds\r\n");
        for (k, d) in &self.days {
            let wd = LocalDate::parse_key(k).map(|dt| dt.weekday_short()).unwrap_or("");
            csv.push_str(&format!(
                "{k},{wd},{},{},{},{:.0},{}\r\n",
                d.rx, d.tx, d.total(), d.peak_down, d.active_secs
            ));
        }
        fs::write(&out_path, csv).map_err(|e| format!("Export failed: {e}"))?;
        Ok(out_path)
    }
}

/// Normalizes `val` against `max_val` using linear or logarithmic scale (0.0..=1.0).
pub fn scale_ratio(val: u64, max_val: u64, mode: HistoryScale) -> f32 {
    if val == 0 || max_val == 0 {
        return 0.0;
    }
    match mode {
        HistoryScale::Linear => (val as f64 / max_val as f64).clamp(0.0, 1.0) as f32,
        HistoryScale::Log => {
            let num = (1.0 + val as f64 / 1024.0).ln();
            let den = (1.0 + max_val as f64 / 1024.0).ln();
            if den <= 0.0 {
                0.0
            } else {
                (num / den).clamp(0.0, 1.0) as f32
            }
        }
    }
}

pub fn format_bytes_compact(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    const TB: f64 = GB * 1024.0;
    let b = bytes as f64;
    if b >= TB {
        format!("{:.1}T", b / TB)
    } else if b >= GB {
        format!("{:.1}G", b / GB)
    } else if b >= MB {
        if b >= 100.0 * MB {
            format!("{:.0}M", b / MB)
        } else {
            format!("{:.1}M", b / MB)
        }
    } else if b >= KB {
        format!("{:.0}K", b / KB)
    } else if bytes == 0 {
        String::new()
    } else {
        format!("{bytes}B")
    }
}

pub fn format_duration(secs: u32) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    if h > 0 {
        format!("{h}h {m:02}m")
    } else if m > 0 {
        format!("{m}m")
    } else {
        format!("{secs}s")
    }
}

/// Ultra-lightweight daemon tracker: holds only TODAY's unsaved delta (~64 bytes RAM!),
/// never keeps the full history map resident, and flushes to disk once per minute or on exit.
pub struct HistoryTracker {
    current_key: String,
    pending: DayTraffic,
    prev_session_rx: u64,
    prev_session_tx: u64,
    last_tick: Instant,
    last_flush: Instant,
    secs_accum: f64,
}

impl HistoryTracker {
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            current_key: LocalDate::today().key(),
            pending: DayTraffic::default(),
            prev_session_rx: 0,
            prev_session_tx: 0,
            last_tick: now,
            last_flush: now,
            secs_accum: 0.0,
        }
    }

    pub fn record_sample(&mut self, session_rx: u64, session_tx: u64, down_bps: f64, up_bps: f64) {
        let today = LocalDate::today().key();
        if today != self.current_key {
            // Day rolled over past midnight — flush yesterday cleanly first!
            self.flush();
            self.current_key = today;
        }

        let d_rx = if session_rx >= self.prev_session_rx {
            session_rx - self.prev_session_rx
        } else {
            session_rx // user reset session totals
        };
        let d_tx = if session_tx >= self.prev_session_tx {
            session_tx - self.prev_session_tx
        } else {
            session_tx
        };
        self.prev_session_rx = session_rx;
        self.prev_session_tx = session_tx;

        self.pending.rx = self.pending.rx.saturating_add(d_rx);
        self.pending.tx = self.pending.tx.saturating_add(d_tx);
        if down_bps > self.pending.peak_down {
            self.pending.peak_down = down_bps;
        }
        if up_bps > self.pending.peak_up {
            self.pending.peak_up = up_bps;
        }

        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f64();
        self.last_tick = now;
        // Clamp sleep gaps so waking from hibernate doesn't count as tracked hours.
        if dt > 0.0 && dt <= 5.0 {
            self.secs_accum += dt;
            if self.secs_accum >= 1.0 {
                let whole = self.secs_accum.floor() as u32;
                self.secs_accum -= whole as f64;
                self.pending.active_secs = self.pending.active_secs.saturating_add(whole);
            }
        }

        if now.duration_since(self.last_flush) >= FLUSH_INTERVAL {
            self.flush();
        }
    }

    pub fn flush(&mut self) {
        self.last_flush = Instant::now();
        if self.pending.rx == 0 && self.pending.tx == 0 && self.pending.active_secs == 0 {
            return;
        }
        let mut store = HistoryStore::load();
        store
            .days
            .entry(self.current_key.clone())
            .or_default()
            .merge(&self.pending);
        store.prune();
        store.save();
        self.pending = DayTraffic::default();
    }

    pub fn reset_pending(&mut self) {
        self.pending = DayTraffic::default();
        self.secs_accum = 0.0;
        self.last_flush = Instant::now();
    }
}
