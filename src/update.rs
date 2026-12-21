//! GitHub sürümlerinden (nightcrewlab/NooXBT) sessiz otomatik güncelleme.
//!
//! Akış: en son sürüm bilgisini GitHub API'den okur → daha yeniyse kurulum dosyasını
//! %TEMP% klasörüne indirir → uygulama kapanırken kurulumu `/S /UPDATE` ile sessiz
//! çalıştırır (ekranda kurulum sihirbazı çıkmaz) → kurulum bitince NooXBT kendini açar.

use std::sync::mpsc::Sender;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::util::wide;

pub const WM_APP_UPDATE: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 4;
pub const REPO: &str = "nightcrewlab/NooXBT";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

pub enum UpEv {
    Checking,
    UpToDate,
    /// Yeni sürüm var ama bu kopya kurulu değil (taşınabilir) — kendisi güncellenemez.
    Portable(String),
    Downloading(String),
    Ready(String, String),
    Failed(String),
}

fn send(tx: &Sender<UpEv>, hwnd: isize, e: UpEv) {
    let _ = tx.send(e);
    unsafe {
        let _ = PostMessageW(
            Some(HWND(hwnd as *mut core::ffi::c_void)),
            WM_APP_UPDATE,
            WPARAM(0),
            LPARAM(0),
        );
    }
}

pub fn spawn_check(hwnd: isize, tx: Sender<UpEv>) {
    let _ = std::thread::Builder::new()
        .name("nooxbt-update".into())
        .stack_size(256 * 1024)
        .spawn(move || {
            send(&tx, hwnd, UpEv::Checking);
            let e = match check_and_download(&tx, hwnd) {
                Ok(e) => e,
                Err(m) => UpEv::Failed(m),
            };
            send(&tx, hwnd, e);
        });
}

/// Kurulu kopya mı? (kurulum klasöründe kaldırıcı bulunur)
pub fn is_installed() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("Kaldir.exe").exists()))
        .unwrap_or(false)
}

fn parse_ver(s: &str) -> (u32, u32, u32) {
    let s = s.trim().trim_start_matches(['v', 'V']);
    let mut it = s.split(['.', '-', '+']).map(|p| p.parse::<u32>().unwrap_or(0));
    (it.next().unwrap_or(0), it.next().unwrap_or(0), it.next().unwrap_or(0))
}

pub fn is_newer(remote: &str) -> bool {
    parse_ver(remote) > parse_ver(CURRENT)
}

/// Basit JSON dize değeri okuyucu: `"key": "value"` (kaçış karakterlerini çözer).
fn json_strings(body: &str, key: &str) -> Vec<String> {
    let pat = format!("\"{}\"", key);
    let mut out = Vec::new();
    let mut rest = body;
    while let Some(i) = rest.find(&pat) {
        rest = &rest[i + pat.len()..];
        let r = rest.trim_start();
        let Some(r) = r.strip_prefix(':') else { continue };
        let r = r.trim_start();
        let Some(r) = r.strip_prefix('"') else { continue };
        let mut val = String::new();
        let mut chars = r.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => match chars.next() {
                    Some('/') => val.push('/'),
                    Some('n') => val.push('\n'),
                    Some(o) => val.push(o),
                    None => break,
                },
                c => val.push(c),
            }
        }
        out.push(val);
    }
    out
}

fn check_and_download(tx: &Sender<UpEv>, hwnd: isize) -> Result<UpEv, String> {
    let path = format!("/repos/{}/releases/latest", REPO);
    let body = http_get("api.github.com", &path, Some("application/vnd.github+json"), 2 * 1024 * 1024)?;
    let body = String::from_utf8_lossy(&body);
    let tag = json_strings(&body, "tag_name")
        .into_iter()
        .next()
        .ok_or_else(|| crate::t!("Sürüm bilgisi okunamadı", "Could not read release info").to_string())?;
    if !is_newer(&tag) {
        return Ok(UpEv::UpToDate);
    }
    let ver = tag.trim_start_matches(['v', 'V']).to_string();
    if !is_installed() {
        return Ok(UpEv::Portable(ver));
    }
    // Yalnızca bu deponun sürüm eklerinden, "Setup" içeren .exe kabul edilir.
    let prefix = format!("https://github.com/{}/releases/download/", REPO).to_lowercase();
    let url = json_strings(&body, "browser_download_url")
        .into_iter()
        .find(|u| {
            let l = u.to_lowercase();
            l.starts_with(&prefix) && l.ends_with(".exe") && l.contains("setup")
        })
        .ok_or_else(|| crate::t!("Sürümde kurulum dosyası yok", "Release has no setup file").to_string())?;

    send(tx, hwnd, UpEv::Downloading(ver.clone()));
    let rest = &url["https://github.com".len()..];
    let data = http_get("github.com", rest, None, 64 * 1024 * 1024)?;
    if data.len() < 100 * 1024 || &data[..2] != b"MZ" {
        return Err(crate::t!("İndirilen dosya geçersiz", "Downloaded file is invalid").to_string());
    }
    let file = std::env::temp_dir().join(format!("NooXBT-Update-{}.exe", ver));
    std::fs::write(&file, &data).map_err(|e| format!("{}", e))?;
    Ok(UpEv::Ready(ver, file.to_string_lossy().into_owned()))
}

struct H(*mut core::ffi::c_void);
impl Drop for H {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

/// HTTPS GET (yönlendirmeleri WinHTTP kendisi izler).
fn http_get(host: &str, path: &str, accept: Option<&str>, max: usize) -> Result<Vec<u8>, String> {
    let err = |what: &str| format!("{} ({})", crate::t!("Bağlantı hatası", "Network error"), what);
    unsafe {
        let agent = wide(&format!("NooXBT/{} (+https://github.com/{})", CURRENT, REPO));
        let session = H(WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ));
        if session.0.is_null() {
            return Err(err("open"));
        }
        let _ = WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 30_000);
        let h = wide(host);
        let conn = H(WinHttpConnect(session.0, PCWSTR(h.as_ptr()), 443, 0));
        if conn.0.is_null() {
            return Err(err("connect"));
        }
        let p = wide(path);
        let req = H(WinHttpOpenRequest(
            conn.0,
            w!("GET"),
            PCWSTR(p.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ));
        if req.0.is_null() {
            return Err(err("request"));
        }
        if let Some(a) = accept {
            let hdr: Vec<u16> = format!("Accept: {}\r\nX-GitHub-Api-Version: 2022-11-28", a).encode_utf16().collect();
            let _ = WinHttpAddRequestHeaders(req.0, &hdr, WINHTTP_ADDREQ_FLAG_ADD);
        }
        WinHttpSendRequest(req.0, None, None, 0, 0, 0).map_err(|_| err("send"))?;
        WinHttpReceiveResponse(req.0, std::ptr::null_mut()).map_err(|_| err("receive"))?;
        let mut status: u32 = 0;
        let mut len = 4u32;
        let mut idx = 0u32;
        let _ = WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut core::ffi::c_void),
            &mut len,
            &mut idx,
        );
        if status == 404 {
            return Err(crate::t!("Henüz yayınlanmış sürüm yok", "No published release yet").to_string());
        }
        if status != 200 {
            return Err(err(&format!("HTTP {}", status)));
        }
        let mut out = Vec::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let mut read = 0u32;
            WinHttpReadData(req.0, buf.as_mut_ptr() as *mut _, buf.len() as u32, &mut read)
                .map_err(|_| err("read"))?;
            if read == 0 {
                break;
            }
            out.extend_from_slice(&buf[..read as usize]);
            if out.len() > max {
                return Err(err("size"));
            }
        }
        Ok(out)
    }
}

/// İndirilen kurulumu sessiz modda başlatır (sihirbaz görünmez). Başarılıysa true.
pub fn run_installer(path: &str) -> bool {
    std::process::Command::new(path)
        .args(["/S", "/UPDATE"])
        .spawn()
        .is_ok()
}
