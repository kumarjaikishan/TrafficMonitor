use serde::Deserialize;
use std::ffi::c_void;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use windows::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_DISABLE_REDIRECTS, WINHTTP_FLAG_SECURE,
    WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_LOCATION,
    WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen,
    WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData,
    WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
};
use windows::Win32::Security::Cryptography::{
    BCRYPT_ALG_HANDLE, BCRYPT_SHA256_ALGORITHM, BCryptCloseAlgorithmProvider, BCryptHash,
    BCryptOpenAlgorithmProvider,
};
use windows::core::{PCWSTR, w};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const REPO_API_PATH: &str = "/repos/kumarjaikishan/TrafficMonitor/releases/latest";
const MAX_REDIRECTS: usize = 5;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub version: String,
    pub exe_name: String,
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

fn is_standard_exe(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".exe")
        && lower.starts_with("trafficmonitor")
        && !lower.contains("ultralite")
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
    if host.is_empty() {
        return None;
    }
    Some((host.to_string(), path.to_string()))
}

fn query_location_header(request: *mut c_void) -> Option<String> {
    let mut len: u32 = 0;
    let _ = unsafe {
        WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_LOCATION,
            PCWSTR::null(),
            None,
            &mut len,
            std::ptr::null_mut(),
        )
    };
    if len < 2 || len > 16 * 1024 {
        return None;
    }
    let mut buf = vec![0u16; (len as usize).div_ceil(2)];
    unsafe {
        WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_LOCATION,
            PCWSTR::null(),
            Some(buf.as_mut_ptr().cast()),
            &mut len,
            std::ptr::null_mut(),
        )
    }
    .ok()?;
    let units = (len as usize / 2).min(buf.len());
    let s = String::from_utf16_lossy(&buf[..units]);
    let trimmed = s.trim_end_matches('\0').trim().to_string();
    if trimmed.is_empty() { None } else { Some(trimmed) }
}

/// Fallback using Windows' built-in `System32\curl.exe` (handles Happy Eyeballs / multi-IP
/// failover when one of GitHub's Fastly CDN IPs is dropped by an ISP, unlike WinHTTP).
fn curl_https_get_bytes(url: &str, max_bytes: usize, is_github_api: bool) -> Result<Vec<u8>, String> {
    if !url.starts_with("https://") {
        return Err("Refused non-HTTPS URL for safety.".to_string());
    }
    let windir = std::env::var_os("SystemRoot")
        .or_else(|| std::env::var_os("WINDIR"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let curl = windir.join("System32").join("curl.exe");
    if !curl.exists() {
        return Err("curl.exe unavailable.".to_string());
    }

    let mut cmd = Command::new(curl);
    cmd.args([
        "--silent",
        "--show-error",
        "--fail",
        "--location",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--max-redirs",
        "5",
        "--connect-timeout",
        "6",
        "--max-time",
        "45",
        "--max-filesize",
        &max_bytes.to_string(),
        "--user-agent",
        &format!("TrafficMonitor-webnex-labs/{CURRENT_VERSION}"),
    ]);
    if is_github_api {
        cmd.args(["--header", "Accept: application/vnd.github+json"]);
    }
    let out = cmd
        .arg(url)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Failed to start downloader: {e}"))?;

    if !out.status.success() {
        let msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if msg.is_empty() {
            "Download failed.".to_string()
        } else {
            msg
        });
    }
    if out.stdout.len() > max_bytes {
        return Err("Downloaded file exceeded safety size limit.".to_string());
    }
    Ok(out.stdout)
}

/// Fetches an HTTPS URL using WinHTTP first (manual HTTPS-only redirect handling), and
/// falls back automatically to built-in `System32\curl.exe` if WinHTTP hits a timeout or
/// dead CDN IP (common when ISPs drop one of GitHub's Fastly IP addresses).
fn https_get_bytes(initial_host: &str, initial_path: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    let winhttp_res = winhttp_get_bytes(initial_host, initial_path, max_bytes);
    match winhttp_res {
        Ok(bytes) => Ok(bytes),
        Err(win_err) => {
            let url = format!("https://{initial_host}{initial_path}");
            curl_https_get_bytes(&url, max_bytes, initial_host == "api.github.com")
                .map_err(|_| win_err)
        }
    }
}

fn winhttp_get_bytes(initial_host: &str, initial_path: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    let ua = to_wide(&format!("TrafficMonitor-webnex-labs/{CURRENT_VERSION}"));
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
        return Err("Unable to initialize Windows HTTP.".to_string());
    }
    unsafe {
        // Short connect timeout (4s) fails fast onto curl.exe multi-IP failover if a CDN IP is dead.
        let _ = WinHttpSetTimeouts(session.0, 5000, 4000, 8000, 20000);
    }

    let mut host = initial_host.to_string();
    let mut path = initial_path.to_string();

    for _hop in 0..=MAX_REDIRECTS {
        let host_w = to_wide(&host);
        let path_w = to_wide(&path);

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

        // Disable automatic redirects so cross-host GitHub CDN redirects never stall WinHTTP.
        let disable_flag: u32 = WINHTTP_DISABLE_REDIRECTS;
        unsafe {
            let _ = WinHttpSetOption(
                Some(request.0),
                WINHTTP_OPTION_DISABLE_FEATURE,
                Some(std::slice::from_raw_parts(
                    (&disable_flag as *const u32).cast::<u8>(),
                    std::mem::size_of::<u32>(),
                )),
            );
        }

        let headers = if host == "api.github.com" {
            Some(to_wide("Accept: application/vnd.github+json\r\n"))
        } else {
            None
        };
        if let Err(e) = unsafe {
            WinHttpSendRequest(
                request.0,
                headers.as_deref().map(|h| &h[..h.len() - 1]),
                None,
                0,
                0,
                0,
            )
        } {
            return Err(format!("Unable to reach GitHub ({}).", e.code().0 as u32));
        }
        if let Err(e) = unsafe { WinHttpReceiveResponse(request.0, std::ptr::null_mut()) } {
            return Err(format!("No response received from GitHub ({}).", e.code().0 as u32));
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

        if matches!(status_code, 301 | 302 | 303 | 307 | 308) {
            let Some(loc) = query_location_header(request.0) else {
                return Err("GitHub redirect missing destination URL.".to_string());
            };
            let Some((next_host, next_path)) = parse_https_url(&loc) else {
                return Err("Refused non-HTTPS redirect for safety.".to_string());
            };
            host = next_host;
            path = next_path;
            continue;
        }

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
        return Ok(out);
    }

    Err("Too many redirects while downloading update.".to_string())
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
    let rel: GhRelease = serde_json::from_slice(&bytes)
        .map_err(|_| "Invalid release metadata from GitHub.".to_string())?;

    if !is_newer(&rel.tag_name, CURRENT_VERSION) {
        return Ok(None);
    }

    let exe_asset = rel
        .assets
        .iter()
        .find(|a| is_standard_exe(&a.name))
        .ok_or_else(|| "Latest release does not contain TrafficMonitor executable.".to_string())?;
    let sha_url = rel
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt"))
        .map(|a| a.browser_download_url.clone());

    Ok(Some(ReleaseInfo {
        version: rel.tag_name,
        exe_name: exe_asset.name.clone(),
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

    // Verify SHA-256 against SHA256SUMS.txt published in the release.
    if let Some(sha_url) = &info.sha_url {
        let (sh, sp) =
            parse_https_url(sha_url).ok_or_else(|| "Invalid checksum URL.".to_string())?;
        let sha_bytes = https_get_bytes(&sh, &sp, 64 * 1024)?;
        let sha_text = String::from_utf8_lossy(&sha_bytes);
        let want_lower = info.exe_name.to_ascii_lowercase();
        let expected = sha_text
            .lines()
            .find(|l| {
                let mut parts = l.split_whitespace();
                let _hash = parts.next();
                parts
                    .next()
                    .map(|fname| fname.to_ascii_lowercase() == want_lower)
                    .unwrap_or(false)
            })
            .or_else(|| {
                sha_text.lines().find(|l| {
                    let lower = l.to_ascii_lowercase();
                    lower.contains("trafficmonitor")
                        && lower.contains(".exe")
                        && !lower.contains("ultralite")
                })
            })
            .and_then(|l| l.split_whitespace().next())
            .ok_or_else(|| "Checksum entry for release executable missing.".to_string())?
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
