use std::fs;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::core::{PCWSTR, w};

const RUN_KEY_PATH: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const VALUE_NAME: PCWSTR = w!("TrafficMonitor");
const TASK_NAME: &str = "TrafficMonitor";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CACHE_TTL: Duration = Duration::from_secs(5);

static ENABLED_CACHE: Mutex<Option<(Instant, bool)>> = Mutex::new(None);

fn expected_command() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    Some(format!("\"{}\"", exe.display()))
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn current_user_id() -> Option<String> {
    let user = std::env::var("USERNAME").ok()?;
    if let Ok(domain) = std::env::var("USERDOMAIN")
        && !domain.is_empty()
    {
        Some(format!("{domain}\\{user}"))
    } else {
        Some(user)
    }
}

fn run_key_enabled() -> bool {
    let mut key = HKEY::default();
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY_PATH, Some(0), KEY_READ, &mut key) };
    if status.is_err() {
        return false;
    }
    let mut data_type = windows::Win32::System::Registry::REG_VALUE_TYPE::default();
    let mut size: u32 = 0;
    let exists = unsafe {
        RegQueryValueExW(key, VALUE_NAME, None, Some(&mut data_type), None, Some(&mut size)).is_ok()
            && data_type == REG_SZ
            && size > 0
    };
    unsafe {
        let _ = RegCloseKey(key);
    }
    exists
}

fn set_run_key(enable: bool) -> bool {
    let mut key = HKEY::default();
    let status = unsafe {
        RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY_PATH, Some(0), KEY_SET_VALUE, &mut key)
    };
    if status.is_err() {
        return false;
    }
    let ok = if enable {
        if let Some(cmd) = expected_command() {
            let wide: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
            let bytes = unsafe {
                std::slice::from_raw_parts(wide.as_ptr().cast::<u8>(), wide.len() * 2)
            };
            unsafe { RegSetValueExW(key, VALUE_NAME, Some(0), REG_SZ, Some(bytes)).is_ok() }
        } else {
            false
        }
    } else {
        unsafe { RegDeleteValueW(key, VALUE_NAME).is_ok() }
    };
    unsafe {
        let _ = RegCloseKey(key);
    }
    ok
}

fn task_exists() -> bool {
    Command::new("schtasks.exe")
        .args(["/Query", "/TN", TASK_NAME])
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Registers a user-scoped Task Scheduler `LogonTrigger` (no admin rights required)
/// so TrafficMonitor launches immediately at login without Windows' Run-key throttling delay.
fn create_logon_task() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let Some(user) = current_user_id() else {
        return false;
    };
    let exe_str = xml_escape(&exe.to_string_lossy());
    let dir_str = exe
        .parent()
        .map(|p| xml_escape(&p.to_string_lossy()))
        .unwrap_or_default();
    let user_xml = xml_escape(&user);

    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\r\n\
<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\r\n\
  <Triggers>\r\n\
    <LogonTrigger>\r\n\
      <Enabled>true</Enabled>\r\n\
      <UserId>{user_xml}</UserId>\r\n\
    </LogonTrigger>\r\n\
  </Triggers>\r\n\
  <Principals>\r\n\
    <Principal id=\"Author\">\r\n\
      <UserId>{user_xml}</UserId>\r\n\
      <LogonType>InteractiveToken</LogonType>\r\n\
      <RunLevel>LeastPrivilege</RunLevel>\r\n\
    </Principal>\r\n\
  </Principals>\r\n\
  <Settings>\r\n\
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\r\n\
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\r\n\
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\r\n\
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>\r\n\
    <Priority>5</Priority>\r\n\
  </Settings>\r\n\
  <Actions Context=\"Author\">\r\n\
    <Exec>\r\n\
      <Command>{exe_str}</Command>\r\n\
      <WorkingDirectory>{dir_str}</WorkingDirectory>\r\n\
    </Exec>\r\n\
  </Actions>\r\n\
</Task>\r\n"
    );

    // Write UTF-16LE with BOM as required by schtasks.exe /XML.
    let mut bytes = Vec::with_capacity(2 + xml.len() * 2);
    bytes.extend_from_slice(&[0xFF, 0xFE]);
    for u in xml.encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    let tmp = std::env::temp_dir().join("trafficmonitor_autostart.xml");
    if fs::write(&tmp, &bytes).is_err() {
        return false;
    }
    let ok = Command::new("schtasks.exe")
        .args(["/Create", "/TN", TASK_NAME, "/XML"])
        .arg(&tmp)
        .arg("/F")
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let _ = fs::remove_file(&tmp);
    ok
}

fn delete_logon_task() -> bool {
    Command::new("schtasks.exe")
        .args(["/Delete", "/TN", TASK_NAME, "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn is_enabled() -> bool {
    if let Ok(guard) = ENABLED_CACHE.lock()
        && let Some((ts, val)) = *guard
        && ts.elapsed() < CACHE_TTL
    {
        return val;
    }
    let val = run_key_enabled() || task_exists();
    if let Ok(mut guard) = ENABLED_CACHE.lock() {
        *guard = Some((Instant::now(), val));
    }
    val
}

pub fn set_enabled(enable: bool) -> bool {
    let ok = if enable {
        if create_logon_task() {
            // Remove legacy Run key so the app never launches twice.
            let _ = set_run_key(false);
            true
        } else {
            // Fallback to classic Run key if Task Scheduler is restricted by policy.
            set_run_key(true)
        }
    } else {
        let t_ok = delete_logon_task();
        let r_ok = set_run_key(false);
        t_ok || r_ok
    };
    if let Ok(mut guard) = ENABLED_CACHE.lock() {
        *guard = Some((Instant::now(), if ok { enable } else { run_key_enabled() || task_exists() }));
    }
    ok
}
