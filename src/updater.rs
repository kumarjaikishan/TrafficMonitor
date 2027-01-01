use serde::Deserialize;
use std::ffi::c_void;
use std::fs;
use std::path::PathBuf;
use windows::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen,
    WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData,
    WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
};
use windows::Win32::Security::Cryptography::{
    BCRYPT_ALG_HANDLE, BCRYPT_SHA256_ALGORITHM, BCryptCloseAlgorithmProvider, BCryptHash,
    BCryptOpenAlgorithmProvider,
};
use windows::core::{PCWSTR, w};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const REPO_API_PATH: &str = "/repos/kumarjaikishan/TrafficMonitor/releases/latest";

#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub version: String,
    pub exe_url: String,
    pub sha_url: Option<String>,
}

#[derive(Debug, Clone)]
pub enum UpdateStatus {
    Idle,
    Checking,
    UpToDate,
    Available(ReleaseInfo),
    Downloading,
    Failed(String),
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

struct HttpHandle(*mut c_void);

impl Drop for HttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

/// Removes any leftover `.old` executable from a previous self-update.
pub fn cleanup_old_exe() {
    if let Ok(exe) = std::env::current_exe() {
        let old = old_exe_path(&exe);
        if old.exists() {
            let _ = fs::remove_file(old);
        }
    }
}

fn old_exe_path(exe: &PathBuf) -> PathBuf {
    let mut name = exe.file_name().unwrap_or_default().to_os_string();
    name.push(".old");
    exe.with_file_name(name)
}

pub fn parse_semver(s: &str) -> (u32, u32, u32) {
    let clean = s.trim().trim_start_matches(['v', 'V']);
    let mut parts = clean.split('.').map(|p| {
        p.chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse::<u32>()
            .unwrap_or(0)
    });
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

fn is_newer(remote: &str, current: &str) -> bool {
    parse_semver(remote) > parse_semver(current)
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn parse_https_url(url: &str) -> Option<(String, String)> {
    let rest = url.strip_prefix("https://")?;
    let (host, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    Some((host.to_string(), path.to_string()))
}

fn https_get_bytes(host: &str, path: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    let ua = to_wide(&format!("TrafficMonitor-webnex-labs/{CURRENT_VERSION}"));
    let host_w = to_wide(host);
    let path_w = to_wide(path);

    let session = HttpHandle(unsafe {
        WinHttpOpen(
            PCWSTR(ua.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        )
    });
    if session.0.is_null() {
        return Err("Unable to initialize WinHTTP.".to_string());
    }
    unsafe {
        let _ = WinHttpSetTimeouts(session.0, 5000, 5000, 10000, 30000);
    }

    let connect = HttpHandle(unsafe { WinHttpConnect(session.0, PCWSTR(host_w.as_ptr()), 443, 0) });
    if connect.0.is_null() {
        return Err("Unable to connect to GitHub.".to_string());
    }

    let request = HttpHandle(unsafe {
        WinHttpOpenRequest(
            connect.0,
            w!("GET"),
            PCWSTR(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    });
    if request.0.is_null() {
        return Err("Unable to create HTTP request.".to_string());
    }

    let headers = if host == "api.github.com" {
        Some(to_wide("Accept: application/vnd.github+json\r\n"))
    } else {
        None
    };
    let sent = unsafe {
        WinHttpSendRequest(
            request.0,
            headers.as_deref().map(|h| &h[..h.len() - 1]),
            None,
            0,
            0,
            0,
        )
    };
    if sent.is_err() {
        return Err("No internet connection or GitHub unreachable.".to_string());
    }
    if unsafe { WinHttpReceiveResponse(request.0, std::ptr::null_mut()) }.is_err() {
        return Err("No response received from GitHub.".to_string());
    }

    let mut status_code: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    let _ = unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut status_code as *mut u32).cast()),
            &mut size,
            std::ptr::null_mut(),
        )
    };
    if status_code != 200 {
        return Err(format!("GitHub returned HTTP {status_code}."));
    }

    let mut out = Vec::new();
    loop {
        let mut avail: u32 = 0;
        if unsafe { WinHttpQueryDataAvailable(request.0, &mut avail) }.is_err() {
            return Err("Failed while reading update response.".to_string());
        }
        if avail == 0 {
            break;
        }
        if out.len().saturating_add(avail as usize) > max_bytes {
            return Err("Downloaded file exceeded safety size limit.".to_string());
        }
        let start = out.len();
        out.resize(start + avail as usize, 0);
        let mut read: u32 = 0;
        if unsafe { WinHttpReadData(request.0, out[start..].as_mut_ptr().cast(), avail, &mut read) }
            .is_err()
        {
            return Err("Network error while downloading.".to_string());
        }
        out.truncate(start + read as usize);
    }

    Ok(out)
}

fn sha256_hex(data: &[u8]) -> Result<String, String> {
    let mut alg = BCRYPT_ALG_HANDLE::default();
    let open = unsafe {
        BCryptOpenAlgorithmProvider(
            &mut alg,
            BCRYPT_SHA256_ALGORITHM,
            PCWSTR::null(),
            Default::default(),
        )
    };
    if open.is_err() {
        return Err("Unable to initialize Windows SHA-256.".to_string());
    }
    let mut digest = [0u8; 32];
    let res = unsafe { BCryptHash(alg, None, data, &mut digest) };
    unsafe {
        let _ = BCryptCloseAlgorithmProvider(alg, 0);
    }
    if res.is_err() {
        return Err("SHA-256 verification failed.".to_string());
    }
    let mut hex = String::with_capacity(64);
    for b in digest {
        hex.push_str(&format!("{b:02X}"));
    }
    Ok(hex)
}

pub fn check_latest_release() -> Result<Option<ReleaseInfo>, String> {
    let bytes = https_get_bytes("api.github.com", REPO_API_PATH, 512 * 1024)?;
    let rel: GhRelease =
        serde_json::from_slice(&bytes).map_err(|_| "Invalid release metadata from GitHub.".to_string())?;

    if !is_newer(&rel.tag_name, CURRENT_VERSION) {
        return Ok(None);
    }

    let exe_asset = rel
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("TrafficMonitor.exe"))
        .ok_or_else(|| "Latest release does not contain TrafficMonitor.exe.".to_string())?;
    let sha_url = rel
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt"))
        .map(|a| a.browser_download_url.clone());

    Ok(Some(ReleaseInfo {
        version: rel.tag_name,
        exe_url: exe_asset.browser_download_url.clone(),
        sha_url,
    }))
}

/// Downloads the verified release binary, swaps the running exe cleanly, and relaunches.
pub fn download_and_install(info: &ReleaseInfo) -> Result<(), String> {
    let (exe_host, exe_path) =
        parse_https_url(&info.exe_url).ok_or_else(|| "Invalid download URL.".to_string())?;
    let exe_bytes = https_get_bytes(&exe_host, &exe_path, 16 * 1024 * 1024)?;
    if exe_bytes.len() < 64 * 1024 || &exe_bytes[..2] != b"MZ" {
        return Err("Downloaded file is not a valid Windows executable.".to_string());
    }

    // Verify SHA-256 against SHA256SUMS.txt when published in the release.
    if let Some(sha_url) = &info.sha_url {
        let (sh, sp) =
            parse_https_url(sha_url).ok_or_else(|| "Invalid checksum URL.".to_string())?;
        let sha_bytes = https_get_bytes(&sh, &sp, 64 * 1024)?;
        let sha_text = String::from_utf8_lossy(&sha_bytes);
        let expected = sha_text
            .lines()
            .find(|l| l.to_ascii_lowercase().contains("trafficmonitor.exe"))
            .and_then(|l| l.split_whitespace().next())
            .ok_or_else(|| "Checksum entry for TrafficMonitor.exe missing.".to_string())?
            .to_ascii_uppercase();
        let actual = sha256_hex(&exe_bytes)?;
        if actual != expected {
            return Err("SHA-256 checksum mismatch — update aborted for safety.".to_string());
        }
    } else {
        return Err("Release is missing SHA256SUMS.txt — update aborted for safety.".to_string());
    }

    let current_exe =
        std::env::current_exe().map_err(|_| "Cannot determine current executable path.".to_string())?;
    let temp_new = current_exe.with_extension("exe.new");
    let old_exe = old_exe_path(&current_exe);

    fs::write(&temp_new, &exe_bytes)
        .map_err(|e| format!("Cannot write update file (try moving app to a writable folder): {e}"))?;

    let _ = fs::remove_file(&old_exe);
    if let Err(e) = fs::rename(&current_exe, &old_exe) {
        let _ = fs::remove_file(&temp_new);
        return Err(format!("Cannot stage running executable swap: {e}"));
    }
    if let Err(e) = fs::rename(&temp_new, &current_exe) {
        let _ = fs::rename(&old_exe, &current_exe);
        return Err(format!("Cannot replace executable: {e}"));
    }

    let _ = std::process::Command::new(&current_exe).spawn();
    Ok(())
}
