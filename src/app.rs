//! Uygulama durumu, tepsi simgesi, açılır pencere ve olay işleme.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWINDOWATTRIBUTE};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromPoint, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NIM_SETVERSION, NOTIFYICONDATAW, NOTIFYICON_VERSION_4, NIF_INFO, NIIF_INFO,
};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::bt::{self, Cmd, Device, Ev, RadioInfo};
use crate::gfx::Gfx;
use crate::settings::{self, Settings};
use crate::ui::{self, Action, UiState, CONTENT_H, H, W};
use crate::update::{self, UpEv};
use crate::util::{copy_wide, is_elevated, trim_memory};

pub const MSG_CLASS: PCWSTR = w!("NooXBT.Tepsi");
const UI_CLASS: PCWSTR = w!("NooXBT.Panel");
pub const WM_APP_TRAY: u32 = WM_APP + 1;
pub const WM_APP_SHOW: u32 = WM_APP + 3;

const WM_MOUSELEAVE: u32 = 0x02A3;
const TIMER_BATTERY: usize = 10;
const TIMER_ANIM: usize = 2;
const TIMER_TICK: usize = 3;
const TIMER_PAIRED: usize = 4;
const TIMER_UPDATE: usize = 11;
/// Otomatik güncelleme denetimi: açılıştan 1 dk sonra, sonra 6 saatte bir
const UPDATE_FIRST_MS: u32 = 60_000;
const UPDATE_EVERY_MS: u32 = 6 * 60 * 60 * 1000;

const MENU_OPEN: usize = 1;
const MENU_RADIO: usize = 2;
const MENU_SCAN: usize = 3;
const MENU_QUIT: usize = 9;

static ICON_ON: &[u8] = include_bytes!("../res/nooxbt.ico");
static ICON_OFF: &[u8] = include_bytes!("../res/nooxbt_off.ico");

pub struct App {
    pub hinst: HINSTANCE,
    pub msg_hwnd: HWND,
    pub ui_hwnd: Option<HWND>,
    pub gfx: Option<Gfx>,
    pub settings: Settings,
    pub elevated: bool,
    pub radio: RadioInfo,
    pub radio_busy: bool,
    pub paired: Vec<Device>,
    pub found: Vec<Device>,
    pub scanning: bool,
    pub scan_end: Instant,
    pub busy: HashSet<String>,
    pub ui: UiState,
    tx: Sender<Cmd>,
    rx: Receiver<Ev>,
    batteries: HashMap<String, u8>,
    /// Son pil isteği: pili henüz okunamayan bağlı aygıt varsa arada bir yeniden sor.
    last_bat_req: Instant,
    icon_on: HICON,
    icon_off: HICON,
    last_hide: Instant,
    taskbar_created: u32,
    anim_on: bool,
    tray_added: bool,
    /// --demo: Bluetooth'a dokunmadan örnek verilerle arayüz önizlemesi
    demo: bool,
    up_tx: Sender<UpEv>,
    up_rx: Receiver<UpEv>,
    /// Ayarlar'daki güncelleme satırında gösterilen durum (metin, hata mı)
    pub up_status: Option<(String, bool)>,
    pub up_busy: bool,
    manual_update: bool,
    pending_update: Option<String>,
}

static mut APP: *mut App = std::ptr::null_mut();

#[allow(static_mut_refs)]
pub fn app() -> &'static mut App {
    unsafe { &mut *APP }
}

fn app_ready() -> bool {
    unsafe { !APP.is_null() }
}

// ------------------------------------------------------------------ ikon

/// .ico verisinden istenen boyuta en yakın kareyi seçip HICON üretir.
fn icon_from_ico(data: &[u8], size: i32) -> HICON {
    let count = u16::from_le_bytes([data[4], data[5]]) as usize;
    let mut best: Option<(i32, usize, usize)> = None; // (boyut, ofset, uzunluk)
    for i in 0..count {
        let e = 6 + i * 16;
        if e + 16 > data.len() {
            break;
        }
        let w = if data[e] == 0 { 256 } else { data[e] as i32 };
        let len = u32::from_le_bytes([data[e + 8], data[e + 9], data[e + 10], data[e + 11]]) as usize;
        let off = u32::from_le_bytes([data[e + 12], data[e + 13], data[e + 14], data[e + 15]]) as usize;
        let better = match best {
            None => true,
            Some((bw, _, _)) => {
                if bw >= size {
                    w >= size && w < bw
                } else {
                    w > bw
                }
            }
        };
        if better && off + len <= data.len() {
            best = Some((w, off, len));
        }
    }
    let Some((_, off, len)) = best else { return HICON::default() };
    unsafe {
        CreateIconFromResourceEx(&data[off..off + len], true, 0x0003_0000, size, size, LR_DEFAULTCOLOR)
            .unwrap_or_default()
    }
}

// ------------------------------------------------------------------ başlatma

pub fn run(hinst: HINSTANCE, open_ui: bool, open_settings: bool, admin_declined: bool, demo: Option<usize>, updated: bool) {
    unsafe {
        let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(msg_proc),
            hInstance: hinst,
            lpszClassName: MSG_CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let wc2 = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_DROPSHADOW,
            lpfnWndProc: Some(ui_proc),
            hInstance: hinst,
            hCursor: cursor,
            lpszClassName: UI_CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc2);

        // Görünmez üst düzey pencere: tepsi mesajlarını ve "TaskbarCreated" yayınını alır.
        let msg_hwnd = match CreateWindowExW(
            WS_EX_TOOLWINDOW,
            MSG_CLASS,
            w!("NooXBT"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinst),
            None,
        ) {
            Ok(h) => h,
            Err(_) => return,
        };
        let taskbar_created = RegisterWindowMessageW(w!("TaskbarCreated"));
        // Yönetici olarak çalışırken de Explorer ve ikinci örnek bize ulaşabilsin.
        let _ = ChangeWindowMessageFilterEx(msg_hwnd, taskbar_created, MSGFLT_ALLOW, None);
        let _ = ChangeWindowMessageFilterEx(msg_hwnd, WM_APP_SHOW, MSGFLT_ALLOW, None);

        let (tx, rx) = bt::spawn(msg_hwnd.0 as isize);
        let sm = GetSystemMetrics(SM_CXSMICON).max(16);
        let settings = Settings::load();
        let (up_tx, up_rx) = std::sync::mpsc::channel::<UpEv>();

        let boxed = Box::new(App {
            hinst,
            msg_hwnd,
            ui_hwnd: None,
            gfx: None,
            settings,
            elevated: is_elevated(),
            radio: RadioInfo::Unknown,
            radio_busy: false,
            paired: Vec::new(),
            found: Vec::new(),
            scanning: false,
            scan_end: Instant::now(),
            busy: HashSet::new(),
            ui: UiState::new(),
            tx,
            rx,
            batteries: HashMap::new(),
            last_bat_req: Instant::now() - Duration::from_secs(60),
            icon_on: icon_from_ico(ICON_ON, sm),
            icon_off: icon_from_ico(ICON_OFF, sm),
            last_hide: Instant::now() - Duration::from_secs(5),
            taskbar_created,
            anim_on: false,
            tray_added: false,
            demo: demo.is_some(),
            up_tx,
            up_rx,
            up_status: None,
            up_busy: false,
            manual_update: false,
            pending_update: None,
        });
        APP = Box::into_raw(boxed);
        let a = app();

        a.tray_add();
        if let Some(tab) = demo {
            a.fill_demo(tab);
        }
        a.send(Cmd::RefreshRadio);
        a.send(Cmd::RefreshPaired);
        a.restart_battery_timer();
        SetTimer(Some(msg_hwnd), TIMER_UPDATE, UPDATE_FIRST_MS, None);
        if updated {
            a.balloon(
                t!("NooXBT güncellendi", "NooXBT updated"),
                &t!(
                    format!("Yeni sürüm {} kuruldu ve çalışıyor.", update::CURRENT),
                    format!("Version {} is installed and running.", update::CURRENT)
                ),
            );
        }

        // Kurulum sihirbazı "Windows ile başlat"ı seçtiyse ayarı eşitle.
        if !a.settings.autostart && settings::run_registered() {
            a.settings.autostart = true;
            a.settings.save();
        }
        // Başlangıç kaydını sessizce tazele (exe taşınmış olabilir, yönetici görevi gerekebilir).
        if a.settings.autostart {
            let s = a.settings.clone();
            std::thread::spawn(move || {
                let _ = settings::apply_autostart(&s);
            });
        }
        if admin_declined {
            a.toast(t!("Yönetici izni verilmedi — normal modda çalışıyor", "Admin permission was not given — running in normal mode"), true);
        }
        if open_ui {
            let tab = if open_settings {
                Some(2)
            } else {
                demo.map(|t| match t {
                    3 => 2,
                    4 => 0,
                    t => t.min(2),
                })
            };
            a.open_window(None, tab);
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let a = app();
        a.tray_remove();
    }
}

impl App {
    fn send(&self, c: Cmd) {
        if !self.demo {
            let _ = self.tx.send(c);
        }
    }

    fn fill_demo(&mut self, tab: usize) {
        use crate::bt::Kind;
        let mk = |id: &str, name: &str, addr: u64, le: bool, con: bool, kind: Kind, bat: Option<u8>, rssi: Option<i32>| Device {
            id: id.into(),
            name: name.into(),
            addr,
            le,
            connected: con,
            paired: rssi.is_none(),
            container: None,
            kind,
            battery: bat,
            rssi,
        };
        self.radio = RadioInfo::On;
        self.paired = vec![
            mk("d1", "Galaxy Buds2 Pro", 0xA4C3F085AC2D, false, true, Kind::Audio, Some(80), None),
            mk("d2", "MX Master 3S", 0xD24E1196FF01, true, true, Kind::Input, Some(15), None),
            mk("d3", "Pixel 8", 0x3C286D11A0B2, false, false, Kind::Phone, None, None),
            mk("d4", "JBL Flip 6", 0x00A1B2C3D4E5, false, false, Kind::Audio, None, None),
        ];
        self.found = vec![
            mk("f1", "WH-1000XM5", 0x88C9E8112233, false, false, Kind::Audio, None, Some(-58)),
            mk("f2", "Xbox Wireless Controller", 0x98B6E9AA0011, true, false, Kind::Input, None, Some(-71)),
            mk("f3", "Mi Band 8", 0xC80F10EE7722, true, false, Kind::Wearable, None, Some(-84)),
        ];
        if tab == 1 {
            self.scanning = true;
            self.scan_end = Instant::now() + Duration::from_secs(24);
        }
        if tab == 0 {
            self.ui.expanded = Some("d1".into());
        }
        if tab == 3 {
            self.ui.scroll[2] = 330.0;
        }
        if tab == 4 {
            self.radio = RadioInfo::Off;
        }
    }

    /// Radyo kesin olarak kapalı/yok mu? (Bilinmiyorsa işlemi engelleme.)
    fn radio_blocked(&self) -> bool {
        matches!(self.radio, RadioInfo::Off | RadioInfo::Disabled | RadioInfo::NoAdapter)
    }

    fn toast_off(&mut self) {
        self.toast(t!("Önce Bluetooth'u açın", "Turn Bluetooth on first"), true);
    }

    pub fn toast(&mut self, s: impl Into<String>, err: bool) {
        self.ui.toast = Some((s.into(), Instant::now(), err));
        self.invalidate();
    }

    pub fn invalidate(&self) {
        if let Some(h) = self.ui_hwnd {
            unsafe {
                let _ = InvalidateRect(Some(h), None, false);
            }
        }
    }

    fn scale(&self) -> f32 {
        self.gfx.as_ref().map(|g| g.dpi / 96.0).unwrap_or(1.0)
    }

    pub fn px_size(&self) -> (u32, u32) {
        let s = self.scale();
        ((W * s).round() as u32, (H * s).round() as u32)
    }

    // -------------------------------------------------------------- tepsi

    fn nid(&self) -> NOTIFYICONDATAW {
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.msg_hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: WM_APP_TRAY,
            hIcon: if self.radio == RadioInfo::On { self.icon_on } else { self.icon_off },
            ..Default::default()
        };
        copy_wide(&mut nid.szTip, &self.tooltip());
        nid
    }

    fn tooltip(&self) -> String {
        let mut s = String::from(match self.radio {
            RadioInfo::On => t!("NooXBT · Bluetooth açık", "NooXBT · Bluetooth on"),
            RadioInfo::Off => t!("NooXBT · Bluetooth kapalı", "NooXBT · Bluetooth off"),
            RadioInfo::Disabled => t!("NooXBT · Bluetooth devre dışı", "NooXBT · Bluetooth disabled"),
            RadioInfo::NoAdapter => t!("NooXBT · Adaptör yok", "NooXBT · No adapter"),
            RadioInfo::Unknown => "NooXBT",
        });
        for d in self.paired.iter().filter(|d| d.connected) {
            let line = match d.battery {
                Some(b) => t!(format!("\n{} · %{}", d.name, b), format!("\n{} · {}%", d.name, b)),
                None => format!("\n{}", d.name),
            };
            if s.encode_utf16().count() + line.encode_utf16().count() > 126 {
                break;
            }
            s.push_str(&line);
        }
        s
    }

    fn tray_add(&mut self) {
        unsafe {
            let mut nid = self.nid();
            if Shell_NotifyIconW(NIM_ADD, &nid).as_bool() {
                nid.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                let _ = Shell_NotifyIconW(NIM_SETVERSION, &nid);
                self.tray_added = true;
            }
        }
    }

    fn balloon(&mut self, title: &str, text: &str) {
        if !self.tray_added {
            return;
        }
        unsafe {
            let mut nid = self.nid();
            nid.uFlags |= NIF_INFO;
            copy_wide(&mut nid.szInfoTitle, title);
            copy_wide(&mut nid.szInfo, text);
            nid.dwInfoFlags = NIIF_INFO;
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    // -------------------------------------------------------------- güncelleme

    pub fn check_update(&mut self, manual: bool) {
        if self.up_busy || self.demo {
            return;
        }
        self.up_busy = true;
        self.manual_update = manual;
        update::spawn_check(self.msg_hwnd.0 as isize, self.up_tx.clone());
    }

    fn on_update(&mut self) {
        while let Ok(e) = self.up_rx.try_recv() {
            match e {
                UpEv::Checking => {
                    self.up_status = Some((t!("Denetleniyor…", "Checking…").to_string(), false));
                }
                UpEv::UpToDate => {
                    self.up_busy = false;
                    self.up_status = Some((
                        t!(
                            format!("Güncel (v{})", update::CURRENT),
                            format!("Up to date (v{})", update::CURRENT)
                        ),
                        false,
                    ));
                }
                UpEv::Portable(v) => {
                    self.up_busy = false;
                    self.up_status = Some((
                        t!(
                            format!("v{} çıktı — taşınabilir sürüm, kurulumla güncelleyin", v),
                            format!("v{} is out — portable copy, update with the installer", v)
                        ),
                        false,
                    ));
                }
                UpEv::Downloading(v) => {
                    self.up_status = Some((t!(format!("v{} indiriliyor…", v), format!("Downloading v{}…", v)), false));
                }
                UpEv::Ready(v, path) => {
                    self.up_busy = false;
                    self.up_status = Some((
                        t!(format!("v{} hazır — kuruluyor", v), format!("v{} ready — installing", v)),
                        false,
                    ));
                    // Panel açıkken kullanıcıyı bölme: kapanınca kur. Elle denetimde hemen kur.
                    if self.ui_hwnd.is_none() || self.manual_update {
                        self.install_update(path);
                    } else {
                        self.pending_update = Some(path);
                    }
                }
                UpEv::Failed(m) => {
                    self.up_busy = false;
                    self.up_status = Some((m, true));
                }
            }
        }
        self.invalidate();
    }

    fn install_update(&mut self, path: String) {
        if update::run_installer(&path) {
            // Kurulum sessiz çalışır, NooXBT'yi kapatıp yeni sürümü açar.
            self.quit();
        } else {
            self.up_status = Some((t!("Kurulum başlatılamadı", "Could not start installer").to_string(), true));
        }
    }

    fn tray_update(&mut self) {
        if !self.tray_added {
            self.tray_add();
            return;
        }
        unsafe {
            let nid = self.nid();
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    pub fn tray_remove(&mut self) {
        if self.tray_added {
            unsafe {
                let nid = self.nid();
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            }
            self.tray_added = false;
        }
    }

    fn tray_menu(&mut self, x: i32, y: i32) {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            let open = crate::util::wide(t!("NooXBT'yi aç", "Open NooXBT"));
            let radio = crate::util::wide(if self.radio == RadioInfo::On {
                t!("Bluetooth'u kapat", "Turn Bluetooth off")
            } else {
                t!("Bluetooth'u aç", "Turn Bluetooth on")
            });
            let scan = crate::util::wide(t!("Aygıt tara", "Scan for devices"));
            let quit = crate::util::wide(t!("Çıkış", "Quit"));
            let _ = AppendMenuW(menu, MF_STRING, MENU_OPEN, PCWSTR(open.as_ptr()));
            if self.radio != RadioInfo::NoAdapter {
                let _ = AppendMenuW(menu, MF_STRING, MENU_RADIO, PCWSTR(radio.as_ptr()));
            }
            let scan_flags = if self.radio == RadioInfo::On { MF_STRING } else { MF_STRING | MF_GRAYED };
            let _ = AppendMenuW(menu, scan_flags, MENU_SCAN, PCWSTR(scan.as_ptr()));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, MENU_QUIT, PCWSTR(quit.as_ptr()));
            let _ = SetForegroundWindow(self.msg_hwnd);
            let cmd = TrackPopupMenuEx(
                menu,
                (TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_RIGHTALIGN).0,
                x,
                y,
                self.msg_hwnd,
                None,
            );
            let _ = PostMessageW(Some(self.msg_hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
            match cmd.0 as usize {
                MENU_OPEN => self.open_window(Some((x, y)), None),
                MENU_RADIO => self.do_action(Action::Radio),
                MENU_SCAN => {
                    self.open_window(Some((x, y)), Some(1));
                    if !self.scanning {
                        self.do_action(Action::Scan);
                    }
                }
                MENU_QUIT => self.quit(),
                _ => {}
            }
        }
    }

    // -------------------------------------------------------------- pencere

    pub fn open_window(&mut self, anchor: Option<(i32, i32)>, tab: Option<usize>) {
        if let Some(t) = tab {
            self.ui.tab = t;
            self.ui.needle = ui::tab_center(t);
        }
        if let Some(h) = self.ui_hwnd {
            unsafe {
                let _ = SetForegroundWindow(h);
            }
            self.invalidate();
            return;
        }
        unsafe {
            let mut pt = POINT::default();
            match anchor {
                Some((x, y)) => {
                    pt.x = x;
                    pt.y = y;
                }
                None => {
                    let _ = GetCursorPos(&mut pt);
                }
            }
            let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let _ = GetMonitorInfoW(mon, &mut mi);
            let (mut dx, mut dy) = (96u32, 96u32);
            let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            let s = dx as f32 / 96.0;
            let w = (W * s).round() as i32;
            let h = (H * s).round() as i32;
            let m = (12.0 * s) as i32;
            let work = mi.rcWork;
            let full = mi.rcMonitor;
            let clamp_x = |x: i32| x.clamp(work.left + m, (work.right - w - m).max(work.left + m));
            let clamp_y = |y: i32| y.clamp(work.top + m, (work.bottom - h - m).max(work.top + m));
            let (x, y) = if work.top > full.top {
                (clamp_x(pt.x - w / 2), work.top + m)
            } else if work.left > full.left {
                (work.left + m, clamp_y(pt.y - h / 2))
            } else if work.right < full.right {
                (work.right - w - m, clamp_y(pt.y - h / 2))
            } else {
                (clamp_x(pt.x - w / 2), work.bottom - h - m)
            };

            let Ok(hwnd) = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                UI_CLASS,
                w!("NooXBT"),
                WS_POPUP,
                x,
                y,
                w,
                h,
                None,
                None,
                Some(self.hinst),
                None,
            ) else {
                return;
            };
            // Windows 11: yuvarlak köşe + koyu kenarlık rengi (Windows 10'da sessizce yok sayılır)
            let corner: u32 = 2; // DWMWCP_ROUND
            let _ = DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(33), &corner as *const _ as _, 4);
            let border: u32 = 0x00252B31; // COLORREF (BGR) = #312B25
            let _ = DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(34), &border as *const _ as _, 4);

            let dpi = GetDpiForWindow(hwnd).max(96) as f32;
            self.gfx = Gfx::new(hwnd, dpi).ok();
            self.ui_hwnd = Some(hwnd);
            self.ui.hover = None;
            self.ui.t0 = Instant::now();
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
            SetTimer(Some(hwnd), TIMER_TICK, 1000, None);
            SetTimer(Some(hwnd), TIMER_PAIRED, 10_000, None);
        }
        self.send(Cmd::RefreshRadio);
        self.send(Cmd::RefreshPaired);
        self.update_anim();
    }

    pub fn close_window(&mut self) {
        if let Some(h) = self.ui_hwnd {
            unsafe {
                let _ = DestroyWindow(h);
            }
        }
    }

    fn on_ui_destroyed(&mut self) {
        self.ui_hwnd = None;
        self.gfx = None;
        self.anim_on = false;
        self.ui.expanded = None;
        self.ui.confirm = None;
        self.last_hide = Instant::now();
        if let Some(p) = self.pending_update.take() {
            self.install_update(p);
            return;
        }
        // Pencere kapanınca Direct2D kaynakları bırakıldı; boş sayfaları da geri ver.
        trim_memory();
    }

    fn toggle_window(&mut self, x: i32, y: i32) {
        if self.ui_hwnd.is_some() {
            self.close_window();
        } else if self.last_hide.elapsed() > Duration::from_millis(300) {
            self.open_window(Some((x, y)), None);
        }
    }

    fn update_anim(&mut self) {
        let Some(h) = self.ui_hwnd else { return };
        let need = self.ui.needle_moving() || (self.scanning && self.ui.tab == 1) || !self.busy.is_empty() || self.radio_busy;
        unsafe {
            if need && !self.anim_on {
                SetTimer(Some(h), TIMER_ANIM, 16, None);
                self.anim_on = true;
            } else if !need && self.anim_on {
                let _ = KillTimer(Some(h), TIMER_ANIM);
                self.anim_on = false;
            }
        }
    }

    pub fn quit(&mut self) {
        self.close_window();
        self.tray_remove();
        unsafe {
            let _ = DestroyWindow(self.msg_hwnd);
        }
    }

    fn restart_battery_timer(&self) {
        unsafe {
            SetTimer(
                Some(self.msg_hwnd),
                TIMER_BATTERY,
                self.settings.battery_interval.max(15) * 1000,
                None,
            );
        }
    }

    fn request_battery(&mut self) {
        let list: Vec<_> = self
            .paired
            .iter()
            .filter(|d| d.connected)
            .map(|d| (d.id.clone(), d.container.clone(), d.le, d.connected))
            .collect();
        if !list.is_empty() {
            self.last_bat_req = Instant::now();
            self.send(Cmd::Battery(list));
        }
    }

    // -------------------------------------------------------------- olaylar

    fn drain(&mut self) {
        let mut tray_dirty = false;
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                Ev::Radio(r) => {
                    let was = self.radio;
                    self.radio = r;
                    self.radio_busy = false;
                    if was != r && was != RadioInfo::Unknown {
                        // Radyo açıldı/kapandı: bağlantı durumları değişti, listeyi tazele.
                        self.send(Cmd::RefreshPaired);
                    }
                    if r != RadioInfo::On {
                        self.scanning = false;
                        for d in &mut self.paired {
                            d.connected = false;
                        }
                    }
                    tray_dirty = true;
                }
                Ev::Paired(mut list) => {
                    let prev: HashSet<String> =
                        self.paired.iter().filter(|d| d.connected).map(|d| d.id.clone()).collect();
                    for d in &mut list {
                        if d.connected {
                            d.battery = self.batteries.get(&d.id).copied();
                        }
                    }
                    list.sort_by(|a, b| {
                        b.connected
                            .cmp(&a.connected)
                            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                    });
                    let now: HashSet<String> =
                        list.iter().filter(|d| d.connected).map(|d| d.id.clone()).collect();
                    let paired_ids: HashSet<String> = list.iter().map(|d| d.id.clone()).collect();
                    self.found.retain(|f| !paired_ids.contains(&f.id));
                    // Windows pil yüzdesini bağlantıdan birkaç saniye sonra yazar:
                    // pili hâlâ bilinmeyen bağlı aygıt varsa 15 sn'de bir yeniden sor.
                    let missing = list.iter().any(|d| d.connected && d.battery.is_none());
                    self.paired = list;
                    if now != prev || (missing && self.last_bat_req.elapsed() > Duration::from_secs(15)) {
                        self.request_battery();
                    }
                    tray_dirty = true;
                }
                Ev::Found(d) => {
                    if d.paired {
                        continue;
                    }
                    if let Some(ex) = self.found.iter_mut().find(|x| x.id == d.id) {
                        *ex = d;
                    } else {
                        self.found.push(d);
                    }
                }
                Ev::FoundUpdate { id, name, rssi } => {
                    if let Some(ex) = self.found.iter_mut().find(|x| x.id == id) {
                        if let Some(n) = name {
                            ex.name = n;
                        }
                        if rssi.is_some() {
                            ex.rssi = rssi;
                        }
                    }
                }
                Ev::FoundRemoved(id) => {
                    if !self.busy.contains(&id) {
                        self.found.retain(|x| x.id != id);
                    }
                }
                Ev::Scan(on) => {
                    self.scanning = on;
                }
                Ev::Battery(list) => {
                    for (id, b) in list {
                        match b {
                            Some(v) => {
                                self.batteries.insert(id.clone(), v);
                            }
                            None => {
                                self.batteries.remove(&id);
                            }
                        }
                        if let Some(d) = self.paired.iter_mut().find(|d| d.id == id) {
                            d.battery = b;
                        }
                    }
                    tray_dirty = true;
                }
                Ev::Busy(id, on) => {
                    if on {
                        self.busy.insert(id);
                    } else {
                        self.busy.remove(&id);
                    }
                }
                Ev::Toast(s, err) => self.toast(s, err),
                Ev::NeedAdmin => {
                    self.toast(t!("Bu işlem yönetici izni istiyor — Ayarlar'dan izin ver", "This needs admin permission — allow it in Settings"), true);
                    self.ui.tab = 2;
                    self.ui.admin_flash = Some(Instant::now());
                    // yönetici kartına kaydır
                    self.ui.scroll[2] = (self.ui.content_h[2] - CONTENT_H).max(0.0);
                }
                Ev::Services(addr, guids) => self.settings.set_disabled(addr, guids),
                Ev::Paired_(id) => {
                    self.found.retain(|x| x.id != id);
                    self.ui.tab = 0;
                    self.ui.expanded = None;
                }
            }
        }
        if tray_dirty {
            self.tray_update();
        }
        self.update_anim();
        self.invalidate();
    }

    fn device(&self, id: &str) -> Option<&Device> {
        self.paired.iter().find(|d| d.id == id)
    }

    pub fn do_action(&mut self, a: Action) {
        match a {
            Action::Tab(i) => {
                self.ui.tab = i;
                self.ui.expanded = None;
                if i == 1 && self.found.is_empty() && !self.scanning && self.radio == RadioInfo::On {
                    // ilk girişte otomatik tarama yok: kullanıcı TARA'ya basar
                }
            }
            Action::Radio => {
                if self.radio_busy {
                    return;
                }
                let on = self.radio == RadioInfo::On;
                if self.radio == RadioInfo::NoAdapter {
                    return;
                }
                if self.radio == RadioInfo::Unknown {
                    // Durum henüz bilinmiyor: yanlış yöne çevirmek yerine önce oku.
                    self.send(Cmd::RefreshRadio);
                    self.toast(t!("Bluetooth durumu okunuyor, tekrar deneyin", "Reading Bluetooth state, try again"), false);
                    return;
                }
                self.radio_busy = true;
                self.send(Cmd::SetRadio(!on));
            }
            Action::Row(id) => {
                self.ui.confirm = None;
                if self.ui.expanded.as_deref() == Some(id.as_str()) {
                    self.ui.expanded = None;
                } else {
                    self.ui.expanded = Some(id);
                }
            }
            Action::Disconnect(id) => {
                if let Some(d) = self.device(&id) {
                    let (addr, c) = (d.addr, d.container.clone());
                    if self.radio_blocked() {
                        self.toast_off();
                        return;
                    }
                    self.send(Cmd::Disconnect(id, addr, c));
                }
            }
            Action::Connect(id) => {
                if let Some(d) = self.device(&id) {
                    let (addr, c) = (d.addr, d.container.clone());
                    if self.radio_blocked() {
                        self.toast_off();
                        return;
                    }
                    let stored = self.settings.disabled_for(addr);
                    self.send(Cmd::Connect(id, addr, c, stored));
                }
            }
            Action::Forget(id) => {
                let confirmed = self
                    .ui
                    .confirm
                    .as_ref()
                    .map(|(c, t)| c == &id && t.elapsed() < Duration::from_secs(4))
                    .unwrap_or(false);
                if confirmed {
                    self.ui.confirm = None;
                    self.ui.expanded = None;
                    if let Some(d) = self.device(&id) {
                        let addr = d.addr;
                        self.settings.set_disabled(addr, None);
                    }
                    self.send(Cmd::Forget(id));
                } else {
                    self.ui.confirm = Some((id, Instant::now()));
                }
            }
            Action::Refresh => {
                self.send(Cmd::RefreshRadio);
                self.send(Cmd::RefreshPaired);
                self.toast(t!("Liste yenilendi", "List refreshed"), false);
            }
            Action::Scan => {
                if self.scanning {
                    self.send(Cmd::StopScan);
                    self.scanning = false;
                } else {
                    self.found.clear();
                    self.scanning = true;
                    self.scan_end = Instant::now() + Duration::from_secs(self.settings.scan_seconds as u64);
                    self.send(Cmd::StartScan(self.settings.scan_seconds));
                }
            }
            Action::Pair(id) => {
                if self.scanning {
                    // Eşleştirme sırasında tarama radyoyu meşgul eder; durdur.
                    self.send(Cmd::StopScan);
                    self.scanning = false;
                }
                self.busy.insert(id.clone());
                self.send(Cmd::Pair(id));
            }
            Action::Autostart => {
                self.settings.autostart = !self.settings.autostart;
                match settings::apply_autostart(&self.settings) {
                    Ok(note) => {
                        self.settings.save();
                        match note {
                            Some(n) => self.toast(n, false),
                            None => self.toast(
                                if self.settings.autostart {
                                    t!("Windows ile başlayacak", "Will start with Windows")
                                } else {
                                    t!("Windows ile başlatma kapatıldı", "Start with Windows turned off")
                                },
                                false,
                            ),
                        }
                    }
                    Err(e) => {
                        self.settings.autostart = !self.settings.autostart;
                        self.toast(e, true);
                    }
                }
            }
            Action::BatteryInterval(v) => {
                self.settings.battery_interval = v;
                self.settings.save();
                self.restart_battery_timer();
                self.request_battery();
            }
            Action::ScanSecs(v) => {
                self.settings.scan_seconds = v;
                self.settings.save();
            }
            Action::Unnamed => {
                self.settings.show_unnamed = !self.settings.show_unnamed;
                self.settings.save();
            }
            Action::AdminOn => {
                self.settings.admin = true;
                self.settings.save();
                match settings::relaunch_elevated(false) {
                    Ok(true) => self.quit(),
                    Ok(false) => {
                        self.settings.admin = false;
                        self.settings.save();
                        self.toast(t!("Yönetici izni verilmedi", "Admin permission was not given"), true);
                    }
                    Err(e) => {
                        self.settings.admin = false;
                        self.settings.save();
                        self.toast(e, true);
                    }
                }
            }
            Action::AdminOff => {
                self.settings.admin = false;
                self.settings.save();
                if self.settings.autostart {
                    // Hâlâ yönetici iken görevi sil, normal Run kaydına geç.
                    let _ = settings::apply_autostart(&self.settings);
                }
                // Önce kendi penceremizi kapat ki yeni (normal) örnek bizi bulmasın.
                self.quit();
                settings::relaunch_normal();
            }
            Action::Lang(v) => {
                let code = if v == 1 { "en" } else { "tr" };
                self.settings.lang = code.to_string();
                self.settings.save();
                crate::lang::set(code);
                self.tray_update();
            }
            Action::AutoUpdate => {
                self.settings.auto_update = !self.settings.auto_update;
                self.settings.save();
            }
            Action::CheckUpdate => self.check_update(true),
            Action::Quit => self.quit(),
        }
        self.update_anim();
        self.invalidate();
    }

    fn on_tick(&mut self) {
        // Tarama süresi dolduysa arayüz kendi kapatır (işçi meşgul olsa bile DUR'da kalmasın).
        if self.scanning && Instant::now() >= self.scan_end + Duration::from_millis(500) {
            self.scanning = false;
            self.send(Cmd::StopScan);
            self.update_anim();
        }
        if let Some((_, t, _)) = &self.ui.toast {
            if t.elapsed() > Duration::from_secs(4) {
                self.ui.toast = None;
            }
        }
        if let Some((_, t)) = &self.ui.confirm {
            if t.elapsed() > Duration::from_secs(4) {
                self.ui.confirm = None;
            }
        }
        self.invalidate();
    }

    fn on_anim(&mut self) {
        let target = ui::tab_center(self.ui.tab);
        let d = target - self.ui.needle;
        if d.abs() > 0.4 {
            self.ui.needle += d * 0.22;
        } else {
            self.ui.needle = target;
        }
        self.update_anim();
        self.invalidate();
    }
}

// ------------------------------------------------------------------ pencere prosedürleri

fn loword(v: usize) -> u32 {
    (v & 0xFFFF) as u32
}

fn get_x(v: usize) -> i32 {
    (v & 0xFFFF) as i16 as i32
}

fn get_y(v: usize) -> i32 {
    ((v >> 16) & 0xFFFF) as i16 as i32
}

unsafe extern "system" fn msg_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if !app_ready() {
        return unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
    }
    let a = app();
    match msg {
        bt::WM_APP_EVENT => {
            a.drain();
            LRESULT(0)
        }
        WM_APP_TRAY => {
            // NOTIFYICON_VERSION_4: lParam alt kelime = olay, wParam = imleç konumu
            let ev = loword(lp.0 as usize);
            let x = get_x(wp.0);
            let y = get_y(wp.0);
            const NIN_SELECT: u32 = WM_USER;
            const NIN_KEYSELECT: u32 = WM_USER + 1;
            match ev {
                NIN_SELECT | NIN_KEYSELECT => a.toggle_window(x, y),
                WM_CONTEXTMENU => a.tray_menu(x, y),
                _ => {}
            }
            LRESULT(0)
        }
        update::WM_APP_UPDATE => {
            a.on_update();
            LRESULT(0)
        }
        WM_APP_SHOW => {
            a.open_window(None, None);
            LRESULT(0)
        }
        WM_TIMER => {
            if wp.0 == TIMER_BATTERY && !a.scanning {
                a.send(Cmd::RefreshPaired);
                a.request_battery();
            }
            if wp.0 == TIMER_UPDATE {
                unsafe {
                    SetTimer(Some(hwnd), TIMER_UPDATE, UPDATE_EVERY_MS, None);
                }
                if a.settings.auto_update {
                    a.check_update(false);
                }
            }
            LRESULT(0)
        }
        WM_POWERBROADCAST => {
            // PBT_APMRESUMEAUTOMATIC: uykudan dönünce durumu tazele
            if wp.0 == 0x12 {
                a.send(Cmd::RefreshRadio);
                a.send(Cmd::RefreshPaired);
            }
            LRESULT(1)
        }
        WM_ENDSESSION => {
            a.tray_remove();
            LRESULT(0)
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => {
            if msg == a.taskbar_created && msg != 0 {
                // Explorer yeniden başladı: simgeyi tekrar ekle
                a.tray_added = false;
                a.tray_add();
                return LRESULT(0);
            }
            unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
        }
    }
}

unsafe extern "system" fn ui_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if !app_ready() {
        return unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
    }
    let a = app();
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            unsafe { BeginPaint(hwnd, &mut ps) };
            ui::paint(a);
            unsafe {
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_SIZE => {
            let w = loword(lp.0 as usize);
            let h = ((lp.0 as usize >> 16) & 0xFFFF) as u32;
            if let Some(g) = a.gfx.as_mut() {
                g.resize(w, h);
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let dpi = loword(wp.0) as f32;
            if let Some(g) = a.gfx.as_mut() {
                g.set_dpi(dpi);
            }
            let r = unsafe { &*(lp.0 as *const RECT) };
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            a.invalidate();
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let s = a.scale();
            let x = get_x(lp.0 as usize) as f32 / s;
            let y = get_y(lp.0 as usize) as f32 / s;
            if a.ui.mouse.0 < 0.0 {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                unsafe {
                    let _ = TrackMouseEvent(&mut tme);
                }
            }
            a.ui.mouse = (x, y);
            let h = a.ui.hit_at(x, y);
            if h != a.ui.hover {
                a.ui.hover = h;
                a.invalidate();
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            a.ui.mouse = (-1.0, -1.0);
            if a.ui.hover.is_some() {
                a.ui.hover = None;
                a.invalidate();
            }
            LRESULT(0)
        }
        WM_SETCURSOR => {
            if loword(lp.0 as usize) == HTCLIENT {
                let id = if a.ui.hover.is_some() { IDC_HAND } else { IDC_ARROW };
                unsafe {
                    if let Ok(c) = LoadCursorW(None, id) {
                        SetCursor(Some(c));
                    }
                }
                return LRESULT(1);
            }
            unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
        }
        WM_LBUTTONUP => {
            let s = a.scale();
            let x = get_x(lp.0 as usize) as f32 / s;
            let y = get_y(lp.0 as usize) as f32 / s;
            if let Some(act) = a.ui.hit_at(x, y) {
                a.do_action(act);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp.0 >> 16) & 0xFFFF) as i16 as f32;
            let tab = a.ui.tab;
            let max = (a.ui.content_h[tab] - CONTENT_H).max(0.0);
            a.ui.scroll[tab] = (a.ui.scroll[tab] - delta / 120.0 * 48.0).clamp(0.0, max);
            a.ui.hover = None;
            a.invalidate();
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wp.0 as u16 == VK_ESCAPE.0 {
                a.close_window();
            } else if wp.0 as u16 == 0x09 {
                // Tab: sekmeler arasında dolaş
                let t = (a.ui.tab + 1) % 3;
                a.do_action(Action::Tab(t));
            }
            LRESULT(0)
        }
        WM_ACTIVATE => {
            // Odak başka yere geçince panel kapanır (Windows'un hızlı ayarlar paneli gibi).
            if loword(wp.0) == WA_INACTIVE {
                unsafe {
                    let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            a.close_window();
            LRESULT(0)
        }
        WM_TIMER => {
            match wp.0 {
                TIMER_ANIM => a.on_anim(),
                TIMER_TICK => a.on_tick(),
                TIMER_PAIRED => {
                    // Tarama sürerken işçiyi meşgul etme.
                    if !a.scanning {
                        a.send(Cmd::RefreshPaired);
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            a.on_ui_destroyed();
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}
