//! NooXBT — Windows 10/11 için sistem tepsisinde çalışan hafif Bluetooth yöneticisi.
//! Geliştiren: NooXRii (NIGHTCREW)

#![windows_subsystem = "windows"]

#[macro_use]
mod lang;
mod app;
mod audio;
mod bt;
mod gfx;
mod settings;
mod theme;
mod ui;
mod update;
mod util;

use std::time::{Duration, Instant};

use windows::core::{w, PCSTR};
use windows::Win32::Foundation::{HINSTANCE, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, FindWindowW, PostMessageW, ASFW_ANY,
};

/// Windows 10 1903+ ve 11'de tepsi sağ tık menüsünü koyu yapar (uxtheme sıralı #135/#136).
fn dark_menus() {
    unsafe {
        let Ok(ux) = LoadLibraryW(w!("uxtheme.dll")) else { return };
        if let Some(f) = GetProcAddress(ux, PCSTR(135usize as *const u8)) {
            let set_mode: extern "system" fn(i32) -> i32 = std::mem::transmute(f);
            set_mode(2); // ForceDark
        }
        if let Some(f) = GetProcAddress(ux, PCSTR(136usize as *const u8)) {
            let flush: extern "system" fn() = std::mem::transmute(f);
            flush();
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |a: &str| args.iter().any(|x| x.eq_ignore_ascii_case(a));
    let tray_only = has("--tray");
    let updated = has("--updated");
    let relaunch = has("--relaunch");
    let demo = args
        .iter()
        .find_map(|a| a.strip_prefix("--demo"))
        .map(|t| t.trim_start_matches('=').parse::<usize>().unwrap_or(0));

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    // ---- tek örnek
    unsafe {
        if relaunch {
            // Eski örneğin kapanmasını bekle (yönetici / normal mod geçişi).
            let t = Instant::now();
            while FindWindowW(app::MSG_CLASS, None).is_ok() && t.elapsed() < Duration::from_secs(10) {
                std::thread::sleep(Duration::from_millis(150));
            }
        } else if let Ok(h) = FindWindowW(app::MSG_CLASS, None) {
            // Çalışan örnek panelini öne getirebilsin.
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            let _ = PostMessageW(Some(h), app::WM_APP_SHOW, WPARAM(0), LPARAM(0));
            return;
        }
        // Inno Setup kurulumu çalışan uygulamayı bu mutex ile tanır.
        // (tanıtıcı süreç boyunca açık kalır)
        let _ = CreateMutexW(None, false, w!("NooXBT_TekOrnek"));
    }

    // ---- yönetici modu kalıcı: gerekirse kendini yükselterek yeniden başlat
    let s = settings::Settings::load();
    lang::set(&s.lang);
    // --lang=en / --lang=tr: önizleme ve ekran görüntüleri için dili geçici olarak değiştir
    if let Some(l) = args.iter().find_map(|a| a.strip_prefix("--lang=")) {
        lang::set(l);
    }
    let mut admin_declined = false;
    if s.admin && !util::is_elevated() && !relaunch {
        match settings::relaunch_elevated(tray_only) {
            Ok(true) => return,
            _ => admin_declined = true,
        }
    }

    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    dark_menus();

    let hinst: HINSTANCE = unsafe { GetModuleHandleW(None).map(|h| h.into()).unwrap_or_default() };
    // --tray: Windows ile başlarken sessiz açılış. --relaunch: ayarlar sekmesinde aç.
    app::run(hinst, !tray_only && !updated, relaunch && !tray_only, admin_declined, demo, updated);
}
