use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::core::{PCWSTR, w};

const RUN_KEY_PATH: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const VALUE_NAME: PCWSTR = w!("TrafficMonitor");

fn expected_command() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    Some(format!("\"{}\"", exe.display()))
}

pub fn is_enabled() -> bool {
    let mut key = HKEY::default();
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY_PATH, Some(0), KEY_READ, &mut key) };
    if status.is_err() {
        return false;
    }
    let mut data_type = windows::Win32::System::Registry::REG_VALUE_TYPE::default();
    let mut size: u32 = 0;
    let exists = unsafe {
        RegQueryValueExW(
            key,
            VALUE_NAME,
            None,
            Some(&mut data_type),
            None,
            Some(&mut size),
        )
        .is_ok()
            && data_type == REG_SZ
            && size > 0
    };
    unsafe {
        let _ = RegCloseKey(key);
    }
    exists
}

pub fn set_enabled(enable: bool) -> bool {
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
