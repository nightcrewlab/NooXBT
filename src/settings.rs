//! Ayarlar (%APPDATA%\NooXBT\ayarlar.ini), Windows ile başlatma ve yönetici modu.

use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{ERROR_CANCELLED, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ,
};
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::util::{exe_path, is_elevated, wide};

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const APP_NAME: &str = "NooXBT";
const TASK_NAME: &str = "NooXBT";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug)]
pub struct Settings {
    pub autostart: bool,
    pub admin: bool,
    /// Pil yenileme aralığı (saniye)
    pub battery_interval: u32,
    /// Tarama süresi (saniye)
    pub scan_seconds: u32,
    pub show_unnamed: bool,
    /// NooXBT'nin bağlantıyı keserken kapattığı servisler: (adres, servis GUID'leri)
    pub disabled: Vec<(u64, Vec<String>)>,
    /// "tr" / "en"
    pub lang: String,
    /// GitHub'dan sessiz otomatik güncelleme
    pub auto_update: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            autostart: false,
            admin: false,
            battery_interval: 60,
            scan_seconds: 30,
            show_unnamed: false,
            disabled: Vec::new(),
            lang: crate::lang::system_default().to_string(),
            auto_update: true,
        }
    }
}

fn dir() -> PathBuf {
    let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".into());
    PathBuf::from(base).join("NooXBT")
}

fn file() -> PathBuf {
    dir().join("ayarlar.ini")
}

impl Settings {
    pub fn load() -> Self {
        let mut s = Settings::default();
        let Ok(text) = std::fs::read_to_string(file()) else {
            return s;
        };
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "autostart" => s.autostart = v == "1",
                "admin" => s.admin = v == "1",
                "battery_interval" => {
                    s.battery_interval = v.parse().unwrap_or(60).clamp(15, 3600)
                }
                "scan_seconds" => s.scan_seconds = v.parse().unwrap_or(30).clamp(5, 300),
                "show_unnamed" => s.show_unnamed = v == "1",
                "lang" => s.lang = if v == "en" { "en".into() } else { "tr".into() },
                "auto_update" => s.auto_update = v != "0",
                "disabled" => {
                    for item in v.split(';').filter(|x| !x.is_empty()) {
                        if let Some((a, g)) = item.split_once(':') {
                            let addr = u64::from_str_radix(a, 16).unwrap_or(0);
                            let guids: Vec<String> = g
                                .split('|')
                                .filter(|x| !x.is_empty())
                                .map(|x| x.to_string())
                                .collect();
                            if addr != 0 && !guids.is_empty() {
                                s.disabled.push((addr, guids));
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        s
    }

    pub fn save(&self) {
        let _ = std::fs::create_dir_all(dir());
        let disabled: Vec<String> = self
            .disabled
            .iter()
            .map(|(a, g)| format!("{:012X}:{}", a, g.join("|")))
            .collect();
        let text = format!(
            "; NooXBT ayarlari - gelistiren NooXRii\r\nautostart={}\r\nadmin={}\r\nbattery_interval={}\r\nscan_seconds={}\r\nshow_unnamed={}\r\nlang={}\r\nauto_update={}\r\ndisabled={}\r\n",
            self.autostart as u8,
            self.admin as u8,
            self.battery_interval,
            self.scan_seconds,
            self.show_unnamed as u8,
            self.lang,
            self.auto_update as u8,
            disabled.join(";")
        );
        let _ = std::fs::write(file(), text);
    }

    pub fn disabled_for(&self, addr: u64) -> Vec<String> {
        self.disabled
            .iter()
            .find(|(a, _)| *a == addr)
            .map(|(_, g)| g.clone())
            .unwrap_or_default()
    }

    pub fn set_disabled(&mut self, addr: u64, guids: Option<Vec<String>>) {
        self.disabled.retain(|(a, _)| *a != addr);
        if let Some(g) = guids {
            if !g.is_empty() {
                self.disabled.push((addr, g));
            }
        }
        self.save();
    }
}

// ---------------------------------------------------------------- kayıt defteri

fn open_run(access: windows::Win32::System::Registry::REG_SAM_FLAGS) -> Option<HKEY> {
    unsafe {
        let mut key = HKEY::default();
        let k = wide(RUN_KEY);
        let r = RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), Some(0), access, &mut key);
        (r == ERROR_SUCCESS).then_some(key)
    }
}

fn run_value_set(enable: bool) -> bool {
    unsafe {
        let Some(key) = open_run(KEY_SET_VALUE) else { return false };
        let name = wide(APP_NAME);
        let ok = if enable {
            let cmd = format!("\"{}\" --tray", exe_path());
            let data = wide(&cmd);
            let bytes =
                std::slice::from_raw_parts(data.as_ptr() as *const u8, data.len() * 2);
            RegSetValueExW(key, PCWSTR(name.as_ptr()), Some(0), REG_SZ, Some(bytes)) == ERROR_SUCCESS
        } else {
            let _ = RegDeleteValueW(key, PCWSTR(name.as_ptr()));
            true
        };
        let _ = RegCloseKey(key);
        ok
    }
}

/// Başlangıç kaydı (ör. kurulum sihirbazının eklediği) var mı?
pub fn run_registered() -> bool {
    unsafe {
        let Some(key) = open_run(KEY_QUERY_VALUE) else { return false };
        let name = wide(APP_NAME);
        let r = RegQueryValueExW(key, PCWSTR(name.as_ptr()), None, None, None, None);
        let _ = RegCloseKey(key);
        r == ERROR_SUCCESS
    }
}

// ---------------------------------------------------------------- görev zamanlayıcı

fn schtasks(args: &[&str]) -> bool {
    Command::new("schtasks.exe")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn task_exists() -> bool {
    schtasks(&["/Query", "/TN", TASK_NAME])
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Oturum açılışında UAC sormadan "en yüksek yetkiyle" çalışan görev oluşturur.
/// (Run anahtarı yönetici uygulamalarını başlatamadığı için gerekli.)
fn create_admin_task() -> bool {
    let user = format!(
        "{}\\{}",
        std::env::var("USERDOMAIN").unwrap_or_default(),
        std::env::var("USERNAME").unwrap_or_default()
    );
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Author>NooXRii</Author>
    <Description>NooXBT - Windows ile yonetici olarak baslat</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
      <UserId>{user}</UserId>
      <Delay>PT3S</Delay>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>false</StartWhenAvailable>
    <IdleSettings>
      <StopOnIdleEnd>false</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>7</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{cmd}</Command>
      <Arguments>--tray</Arguments>
    </Exec>
  </Actions>
</Task>
"#,
        user = xml_escape(&user),
        cmd = xml_escape(&exe_path())
    );
    // schtasks XML dosyasını UTF-16 LE (BOM'lu) bekler.
    let mut bytes: Vec<u8> = vec![0xFF, 0xFE];
    for u in xml.encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    let path = std::env::temp_dir().join("nooxbt_task.xml");
    if std::fs::write(&path, bytes).is_err() {
        return false;
    }
    let p = path.to_string_lossy().into_owned();
    let ok = schtasks(&["/Create", "/F", "/TN", TASK_NAME, "/XML", &p]);
    let _ = std::fs::remove_file(&path);
    ok
}

/// Ayarlara göre başlangıç kaydını uygular. Kullanıcıya gösterilecek bir not dönebilir.
pub fn apply_autostart(s: &Settings) -> Result<Option<String>, String> {
    let elevated = is_elevated();
    if s.autostart {
        if s.admin && elevated {
            if create_admin_task() {
                run_value_set(false);
                return Ok(None);
            }
            // Görev oluşturulamadıysa Run anahtarına düş.
            run_value_set(true);
            return Ok(Some(t!("Görev oluşturulamadı, normal başlangıç kullanılıyor", "Could not create task, using normal startup").into()));
        }
        if !run_value_set(true) {
            return Err(t!("Başlangıç kaydı yazılamadı", "Could not write startup entry").into());
        }
        if task_exists() && elevated {
            schtasks(&["/Delete", "/F", "/TN", TASK_NAME]);
        }
        if s.admin {
            return Ok(Some(
                t!(
                    "Açılışta UAC onayı istenecek (yönetici görevi için yönetici modunda tekrar kaydedin)",
                    "UAC will ask at sign-in (save again in admin mode to create the admin task)",
                )
                .into(),
            ));
        }
        Ok(None)
    } else {
        run_value_set(false);
        if task_exists() && !schtasks(&["/Delete", "/F", "/TN", TASK_NAME]) {
            return Err(t!("Yönetici görevi silinemedi; yönetici modunda kapatın", "Could not delete the admin task; turn it off in admin mode").into());
        }
        Ok(None)
    }
}

// ---------------------------------------------------------------- yeniden başlatma

/// Kendini yönetici olarak yeniden başlatır. Ok(true) => yeni süreç başladı.
pub fn relaunch_elevated(tray: bool) -> Result<bool, String> {
    unsafe {
        let verb = wide("runas");
        let file = wide(&exe_path());
        let params = wide(if tray { "--relaunch --tray" } else { "--relaunch" });
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOASYNC,
            lpVerb: PCWSTR(verb.as_ptr()),
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: PCWSTR(params.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        match ShellExecuteExW(&mut info) {
            Ok(()) => Ok(true),
            Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => Ok(false),
            Err(e) => Err(format!("{} ({})", t!("Yeniden başlatılamadı", "Could not restart"), e.code().0)),
        }
    }
}

/// Yönetici süreçten normal (kısıtlı) bir süreç başlatır: Explorer üzerinden açılır.
pub fn relaunch_normal() -> bool {
    Command::new("explorer.exe")
        .arg(exe_path())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .is_ok()
}
