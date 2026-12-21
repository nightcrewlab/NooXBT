//! Bluetooth işçi iş parçacığı.
//!
//! Tüm WinRT / Win32 Bluetooth çağrıları bu tek iş parçacığında yapılır, böylece
//! arayüz hiçbir zaman donmaz. Arka planda sürekli tarama YOKTUR: tarama yalnızca
//! kullanıcı "TARA"ya bastığında, ayarlardaki süre kadar çalışır.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::core::{Interface, HSTRING};
use windows::Devices::Bluetooth::GenericAttributeProfile::{
    GattCharacteristicUuids, GattCommunicationStatus, GattServiceUuids,
};
use windows::Devices::Bluetooth::{BluetoothCacheMode, BluetoothLEDevice};
use windows::Devices::Enumeration::{
    DeviceInformation, DeviceInformationKind, DeviceInformationUpdate, DevicePairingKinds,
    DevicePairingRequestedEventArgs, DevicePairingResultStatus, DeviceUnpairingResultStatus,
    DeviceWatcher, DeviceInformationCustomPairing,
};
use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};
use windows::Foundation::{IPropertyValue, PropertyType, TypedEventHandler};
use windows_future::{AsyncStatus, IAsyncOperation};
use windows::Storage::Streams::DataReader;
use windows::Win32::Devices::Bluetooth::{
    BluetoothEnumerateInstalledServices, BluetoothFindFirstRadio, BluetoothFindRadioClose,
    BluetoothGetDeviceInfo, BluetoothSetServiceState, BLUETOOTH_ADDRESS, BLUETOOTH_ADDRESS_0,
    BLUETOOTH_DEVICE_INFO, BLUETOOTH_FIND_RADIO_PARAMS, BLUETOOTH_SERVICE_DISABLE,
    BLUETOOTH_SERVICE_ENABLE,
};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows_collections::{IIterable, IMapView};
use windows_core::IInspectable;

use crate::util::{fmt_guid, parse_addr, parse_guid};

pub const WM_APP_EVENT: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 2;

const PROTO_CLASSIC: &str = "{e0cbf06c-cd8b-4647-bb8a-263b43f0f974}";
const PROTO_LE: &str = "{bb7bb05e-5972-42b5-94fc-76eaa7084d49}";
const P_ADDR: &str = "System.Devices.Aep.DeviceAddress";
const P_CONNECTED: &str = "System.Devices.Aep.IsConnected";
const P_PAIRED: &str = "System.Devices.Aep.IsPaired";
const P_CONTAINER: &str = "System.Devices.Aep.ContainerId";
const P_RSSI: &str = "System.Devices.Aep.SignalStrength";
const P_COD_MAJOR: &str = "System.Devices.Aep.Bluetooth.Cod.Major";
const P_COD_MINOR: &str = "System.Devices.Aep.Bluetooth.Cod.Minor";
const P_LE_APPEARANCE_CAT: &str = "System.Devices.Aep.Bluetooth.Le.Appearance.Category";
const P_NAME: &str = "System.ItemNameDisplay";
/// Windows'un Bluetooth pil yüzdesini yazdığı aygıt özelliği (DEVPKEY_Bluetooth_Battery)
const P_BATTERY: &str = "{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Audio,
    Input,
    Phone,
    Computer,
    Wearable,
    Other,
}

#[derive(Clone, Debug)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub addr: u64,
    pub le: bool,
    pub connected: bool,
    pub paired: bool,
    pub container: Option<String>,
    pub kind: Kind,
    pub battery: Option<u8>,
    pub rssi: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RadioInfo {
    Unknown,
    NoAdapter,
    On,
    Off,
    /// Radyo var ama kullanıcı ayarı / donanım anahtarı kapalı
    Disabled,
}

pub enum Cmd {
    RefreshRadio,
    SetRadio(bool),
    RefreshPaired,
    StartScan(u32),
    StopScan,
    Pair(String),
    Forget(String),
    /// (id, adres, konteyner)
    Disconnect(String, u64, Option<String>),
    /// (id, adres, konteyner, eski sürümlerin kapattığı servisler)
    Connect(String, u64, Option<String>, Vec<String>),
    /// (id, konteyner, le, bağlı)
    Battery(Vec<(String, Option<String>, bool, bool)>),
}

pub enum Ev {
    Radio(RadioInfo),
    Paired(Vec<Device>),
    Found(Device),
    FoundUpdate {
        id: String,
        name: Option<String>,
        rssi: Option<i32>,
    },
    FoundRemoved(String),
    Scan(bool),
    Battery(Vec<(String, Option<u8>)>),
    Busy(String, bool),
    Toast(String, bool),
    NeedAdmin,
    /// Servis durumu değişti: Some(guid listesi) = NooXBT kapattı, None = geri açıldı
    Services(u64, Option<Vec<String>>),
    Paired_(String),
}

#[derive(Clone)]
struct Notifier {
    tx: Sender<Ev>,
    hwnd: isize,
}

impl Notifier {
    fn send(&self, e: Ev) {
        let _ = self.tx.send(e);
        unsafe {
            let _ = PostMessageW(
                Some(HWND(self.hwnd as *mut core::ffi::c_void)),
                WM_APP_EVENT,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
    fn toast(&self, s: impl Into<String>, err: bool) {
        self.send(Ev::Toast(s.into(), err));
    }
}

pub fn spawn(hwnd: isize) -> (Sender<Cmd>, Receiver<Ev>) {
    let (ctx, crx) = channel::<Cmd>();
    let (etx, erx) = channel::<Ev>();
    let n = Notifier { tx: etx, hwnd };
    let _ = std::thread::Builder::new()
        .name("nooxbt-bt".into())
        .stack_size(512 * 1024)
        .spawn(move || worker(crx, n));
    (ctx, erx)
}

// ------------------------------------------------------------------ yardımcılar

fn hs(s: &str) -> HSTRING {
    HSTRING::from(s)
}

fn props(list: &[&str]) -> IIterable<HSTRING> {
    let v: Vec<HSTRING> = list.iter().map(|s| hs(s)).collect();
    IIterable::from(v)
}

fn pv(map: &IMapView<HSTRING, IInspectable>, key: &str) -> Option<IPropertyValue> {
    let k = hs(key);
    if !map.HasKey(&k).ok()? {
        return None;
    }
    let v = map.Lookup(&k).ok()?;
    v.cast::<IPropertyValue>().ok()
}

fn p_bool(map: &IMapView<HSTRING, IInspectable>, key: &str) -> Option<bool> {
    pv(map, key)?.GetBoolean().ok()
}

fn p_str(map: &IMapView<HSTRING, IInspectable>, key: &str) -> Option<String> {
    Some(pv(map, key)?.GetString().ok()?.to_string_lossy())
}

fn p_guid(map: &IMapView<HSTRING, IInspectable>, key: &str) -> Option<String> {
    let g = pv(map, key)?.GetGuid().ok()?;
    if g == windows_core::GUID::zeroed() {
        return None;
    }
    Some(fmt_guid(&g))
}

fn p_int(map: &IMapView<HSTRING, IInspectable>, key: &str) -> Option<i64> {
    let v = pv(map, key)?;
    let t = v.Type().ok()?;
    let r = if t == PropertyType::UInt8 {
        v.GetUInt8().ok()? as i64
    } else if t == PropertyType::Int16 {
        v.GetInt16().ok()? as i64
    } else if t == PropertyType::UInt16 {
        v.GetUInt16().ok()? as i64
    } else if t == PropertyType::Int32 {
        v.GetInt32().ok()? as i64
    } else if t == PropertyType::UInt32 {
        v.GetUInt32().ok()? as i64
    } else if t == PropertyType::Int64 {
        v.GetInt64().ok()?
    } else if t == PropertyType::UInt64 {
        v.GetUInt64().ok()? as i64
    } else {
        return None;
    };
    Some(r)
}

fn kind_of(map: &IMapView<HSTRING, IInspectable>, le: bool) -> Kind {
    if !le {
        match p_int(map, P_COD_MAJOR) {
            Some(1) => Kind::Computer,
            Some(2) => Kind::Phone,
            Some(4) => Kind::Audio,
            Some(5) => Kind::Input,
            Some(7) => Kind::Wearable,
            _ => {
                let _ = p_int(map, P_COD_MINOR);
                Kind::Other
            }
        }
    } else {
        match p_int(map, P_LE_APPEARANCE_CAT) {
            Some(1) => Kind::Phone,
            Some(2) => Kind::Computer,
            Some(3) | Some(49) => Kind::Wearable,
            Some(15) => Kind::Input,
            Some(10) | Some(33) | Some(34) | Some(35) | Some(36) | Some(37) | Some(38) | Some(39) => {
                Kind::Audio
            }
            _ => Kind::Other,
        }
    }
}

fn device_from(di: &DeviceInformation) -> Option<Device> {
    let id = di.Id().ok()?.to_string_lossy();
    let name = di.Name().map(|n| n.to_string_lossy()).unwrap_or_default();
    let map = di.Properties().ok()?;
    let le = id.starts_with("BluetoothLE#") || id.starts_with("BluetoothLe#");
    let addr = p_str(&map, P_ADDR)
        .map(|s| parse_addr(&s))
        .unwrap_or_else(|| {
            // Kimliğin sonundaki "-aa:bb:cc:dd:ee:ff" kısmından çıkar.
            id.rsplit('-').next().map(parse_addr).unwrap_or(0)
        });
    Some(Device {
        name: name.trim().to_string(),
        addr,
        le,
        connected: p_bool(&map, P_CONNECTED).unwrap_or(false),
        paired: p_bool(&map, P_PAIRED).unwrap_or(false),
        container: p_guid(&map, P_CONTAINER),
        kind: kind_of(&map, le),
        battery: None,
        rssi: p_int(&map, P_RSSI).map(|v| v as i32),
        id,
    })
}

const FULL_PROPS: &[&str] = &[
    P_ADDR,
    P_CONNECTED,
    P_PAIRED,
    P_CONTAINER,
    P_RSSI,
    P_COD_MAJOR,
    P_COD_MINOR,
    P_LE_APPEARANCE_CAT,
];
const BASIC_PROPS: &[&str] = &[P_ADDR, P_CONNECTED, P_PAIRED, P_CONTAINER, P_RSSI];

/// Windows'un kendi seçicisiyle aynı sorgu (BluetoothDevice::GetDeviceSelectorFromPairingState).
/// `IssueInquiry` koşulu önemli: eşleşmiş liste için radyo taraması YAPILMAZ. Bu koşul
/// olmadan Windows her sorguda arka planda tarama başlatıp ~30 sn zaman aşımını bekliyordu;
/// liste geç geliyor, işçi kuyruğu tıkanıyor, radyo/tarama/pil komutları sırada kalıyordu.
fn aqs(paired: bool) -> String {
    let one = |proto: &str| {
        if paired {
            format!(
                "(System.Devices.DevObjectType:=5 AND System.Devices.Aep.ProtocolId:=\"{}\" AND (System.Devices.Aep.IsPaired:=System.StructuredQueryType.Boolean#True OR System.Devices.Aep.Bluetooth.IssueInquiry:=System.StructuredQueryType.Boolean#False))",
                proto
            )
        } else {
            format!(
                "(System.Devices.DevObjectType:=5 AND System.Devices.Aep.ProtocolId:=\"{}\" AND (System.Devices.Aep.IsPaired:=System.StructuredQueryType.Boolean#False OR System.Devices.Aep.Bluetooth.IssueInquiry:=System.StructuredQueryType.Boolean#True))",
                proto
            )
        }
    };
    format!("{} OR {}", one(PROTO_CLASSIC), one(PROTO_LE))
}

/// WinRT işlemini en fazla `max` kadar bekler; süre dolarsa iptal eder ve `None` döner.
fn wait_op<T: windows_core::RuntimeType + 'static>(
    op: &IAsyncOperation<T>,
    max: Duration,
) -> windows_core::Result<Option<T>> {
    let t0 = Instant::now();
    loop {
        if op.Status()? != AsyncStatus::Started {
            return op.GetResults().map(Some);
        }
        if t0.elapsed() >= max {
            let _ = op.Cancel();
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn map_state(s: windows_core::Result<RadioState>) -> RadioInfo {
    match s {
        Ok(RadioState::On) => RadioInfo::On,
        Ok(RadioState::Off) => RadioInfo::Off,
        Ok(RadioState::Disabled) => RadioInfo::Disabled,
        _ => RadioInfo::Unknown,
    }
}

// ------------------------------------------------------------------ radyo

fn bt_radio() -> windows_core::Result<Option<Radio>> {
    let _ = Radio::RequestAccessAsync()?.get();
    let radios = Radio::GetRadiosAsync()?.get()?;
    for i in 0..radios.Size()? {
        let r = radios.GetAt(i)?;
        if r.Kind()? == RadioKind::Bluetooth {
            return Ok(Some(r));
        }
    }
    Ok(None)
}

fn radio_info() -> RadioInfo {
    match bt_radio() {
        Ok(Some(r)) => map_state(r.State()),
        // WinRT radyo listesi boş/erişilemez olabilir (ör. bazı sistemlerde yönetici modunda):
        // Win32 ile adaptör açık mı diye bak; emin olamıyorsak "bilinmiyor" de, listeyi engelleme.
        Ok(None) => {
            if first_radio().is_ok() {
                RadioInfo::On
            } else {
                RadioInfo::NoAdapter
            }
        }
        Err(_) => {
            if first_radio().is_ok() {
                RadioInfo::On
            } else {
                RadioInfo::Unknown
            }
        }
    }
}

fn set_radio(on: bool, n: &Notifier) {
    match bt_radio() {
        Ok(Some(r)) => {
            let st = if on { RadioState::On } else { RadioState::Off };
            match r.SetStateAsync(st).and_then(|op| op.get()) {
                Ok(RadioAccessStatus::Allowed) => {
                    // Sürücü durumu hemen yansıtmayabilir: istenen duruma geçene kadar bekle.
                    let t0 = Instant::now();
                    while t0.elapsed() < Duration::from_secs(4) {
                        if r.State().ok() == Some(st) {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(150));
                    }
                }
                Ok(RadioAccessStatus::DeniedBySystem) => {
                    n.toast(t!("Windows radyo değişikliğine izin vermedi (Uçak modu?)", "Windows did not allow the radio change (Airplane mode?)"), true)
                }
                Ok(RadioAccessStatus::DeniedByUser) => n.toast(
                    t!("Radyo erişimi kapalı: Ayarlar > Gizlilik > Radyolar'dan izin verin", "Radio access is off: allow it in Settings > Privacy > Radios"),
                    true,
                ),
                Ok(_) => n.toast(t!("Bluetooth durumu değiştirilemedi", "Could not change Bluetooth state"), true),
                Err(e) => n.toast(format!("{} ({:#X})", t!("Bluetooth değiştirilemedi", "Could not change Bluetooth"), e.code().0), true),
            }
        }
        Ok(None) => n.toast(t!("Bluetooth adaptörü bulunamadı", "No Bluetooth adapter found"), true),
        Err(e) => n.toast(format!("{} ({:#X})", t!("Radyo okunamadı", "Could not read radio"), e.code().0), true),
    }
    n.send(Ev::Radio(radio_info()));
}

/// Radyo durumu dışarıdan (Windows Ayarlar, Uçak modu, kısayol tuşu) değişince arayüze bildirir.
fn watch_radio(n: &Notifier) -> Option<(Radio, i64)> {
    let r = bt_radio().ok()??;
    let nn = n.clone();
    let token = r
        .StateChanged(&TypedEventHandler::<Radio, IInspectable>::new(move |sender, _| {
            if let Some(s) = sender.as_ref() {
                nn.send(Ev::Radio(map_state(s.State())));
            }
            Ok(())
        }))
        .ok()?;
    Some((r, token))
}

// ------------------------------------------------------------------ eşleşmiş aygıtlar

fn find_all(paired: bool) -> windows_core::Result<Vec<Device>> {
    let q = hs(&aqs(paired));
    let col = match DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(
        &q,
        &props(FULL_PROPS),
        DeviceInformationKind::AssociationEndpoint,
    )
    .and_then(|op| op.get())
    {
        Ok(c) => c,
        Err(_) => DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(
            &q,
            &props(BASIC_PROPS),
            DeviceInformationKind::AssociationEndpoint,
        )?
        .get()?,
    };
    let mut out: Vec<Device> = Vec::new();
    for i in 0..col.Size()? {
        let di = col.GetAt(i)?;
        let Some(d) = device_from(&di) else { continue };
        // Çift modlu aygıtlar (klasik + LE) iki kez gelebilir: adrese göre birleştir.
        if d.addr != 0 {
            if let Some(ex) = out.iter_mut().find(|x| x.addr == d.addr) {
                ex.connected |= d.connected;
                if ex.le && !d.le {
                    let c = ex.connected;
                    *ex = d;
                    ex.connected = c;
                }
                continue;
            }
        }
        out.push(d);
    }
    Ok(out)
}

fn refresh_paired(n: &Notifier) {
    match find_all(true) {
        Ok(list) => n.send(Ev::Paired(list)),
        Err(e) => n.toast(format!("{} ({:#X})", t!("Aygıt listesi okunamadı", "Could not read device list"), e.code().0), true),
    }
}

// ------------------------------------------------------------------ pil

fn battery_prop(container: &str) -> Option<u8> {
    let q = hs(&format!("System.Devices.ContainerId:=\"{}\"", container));
    let col = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(
        &q,
        &props(&[P_BATTERY]),
        DeviceInformationKind::Device,
    )
    .ok()?
    .get()
    .ok()?;
    let mut best: Option<u8> = None;
    for i in 0..col.Size().ok()? {
        let Ok(di) = col.GetAt(i) else { continue };
        let Ok(map) = di.Properties() else { continue };
        if let Some(v) = p_int(&map, P_BATTERY) {
            if (0..=100).contains(&v) {
                best = Some(best.map_or(v as u8, |b: u8| b.max(v as u8)));
            }
        }
    }
    best
}

/// BLE aygıtlarda standart Pil Servisi (0x180F / 0x2A19) üzerinden okuma.
fn battery_gatt(id: &str) -> windows_core::Result<Option<u8>> {
    let dev = BluetoothLEDevice::FromIdAsync(&hs(id))?.get()?;
    let res = (|| -> windows_core::Result<Option<u8>> {
        let sr = dev
            .GetGattServicesForUuidWithCacheModeAsync(GattServiceUuids::Battery()?, BluetoothCacheMode::Cached)?
            .get()?;
        if sr.Status()? != GattCommunicationStatus::Success {
            return Ok(None);
        }
        let services = sr.Services()?;
        if services.Size()? == 0 {
            return Ok(None);
        }
        let svc = services.GetAt(0)?;
        let out = (|| -> windows_core::Result<Option<u8>> {
            let cr = svc
                .GetCharacteristicsForUuidWithCacheModeAsync(
                    GattCharacteristicUuids::BatteryLevel()?,
                    BluetoothCacheMode::Cached,
                )?
                .get()?;
            if cr.Status()? != GattCommunicationStatus::Success {
                return Ok(None);
            }
            let chars = cr.Characteristics()?;
            if chars.Size()? == 0 {
                return Ok(None);
            }
            let ch = chars.GetAt(0)?;
            let rr = ch.ReadValueWithCacheModeAsync(BluetoothCacheMode::Uncached)?.get()?;
            if rr.Status()? != GattCommunicationStatus::Success {
                return Ok(None);
            }
            let reader = DataReader::FromBuffer(&rr.Value()?)?;
            let v = reader.ReadByte()?;
            Ok((v <= 100).then_some(v))
        })();
        let _ = svc.Close();
        out
    })();
    let _ = dev.Close();
    res
}

// ------------------------------------------------------------------ servis anahtarlama (Win32)

struct RadioHandle(HANDLE);
impl Drop for RadioHandle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn first_radio() -> Result<RadioHandle, u32> {
    unsafe {
        let params = BLUETOOTH_FIND_RADIO_PARAMS {
            dwSize: std::mem::size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32,
        };
        let mut h = HANDLE::default();
        match BluetoothFindFirstRadio(&params, &mut h) {
            Ok(find) => {
                let _ = BluetoothFindRadioClose(find);
                Ok(RadioHandle(h))
            }
            Err(e) => Err((e.code().0 & 0xFFFF) as u32),
        }
    }
}

fn device_info(radio: &RadioHandle, addr: u64) -> Result<BLUETOOTH_DEVICE_INFO, u32> {
    unsafe {
        let mut info = BLUETOOTH_DEVICE_INFO {
            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
            Address: BLUETOOTH_ADDRESS {
                Anonymous: BLUETOOTH_ADDRESS_0 { ullLong: addr },
            },
            ..Default::default()
        };
        let r = BluetoothGetDeviceInfo(Some(radio.0), &mut info);
        if r == 0 {
            Ok(info)
        } else {
            Err(r)
        }
    }
}

fn installed_services(radio: &RadioHandle, info: &BLUETOOTH_DEVICE_INFO) -> Vec<windows_core::GUID> {
    unsafe {
        let mut count: u32 = 32;
        let mut buf = vec![windows_core::GUID::zeroed(); 32];
        let r = BluetoothEnumerateInstalledServices(
            Some(radio.0),
            info,
            &mut count,
            Some(buf.as_mut_ptr()),
        );
        if r != 0 && r != 234 {
            // 234 = ERROR_MORE_DATA
            return Vec::new();
        }
        buf.truncate((count as usize).min(32));
        buf
    }
}

fn set_service(radio: &RadioHandle, info: &BLUETOOTH_DEVICE_INFO, g: &windows_core::GUID, on: bool) -> u32 {
    unsafe {
        BluetoothSetServiceState(
            Some(radio.0),
            info,
            g,
            if on { BLUETOOTH_SERVICE_ENABLE } else { BLUETOOTH_SERVICE_DISABLE },
        )
    }
}

const ERROR_ACCESS_DENIED: u32 = 5;

fn radio_off_msg() -> String {
    t!("Bluetooth kapalı ya da adaptör bulunamadı", "Bluetooth is off or no adapter was found").to_string()
}

/// Eski sürümlerin (1.1.0 ve öncesi) kapattığı servisleri sessizce geri açar.
fn restore_services(addr: u64, stored: &[String], n: &Notifier) {
    if stored.is_empty() {
        return;
    }
    if let Ok(radio) = first_radio() {
        if let Ok(info) = device_info(&radio, addr) {
            for g in stored.iter().filter_map(|s| parse_guid(s)) {
                set_service(&radio, &info, &g, true);
            }
        }
    }
    n.send(Ev::Services(addr, None));
}

fn disconnect(addr: u64, container: Option<&str>, n: &Notifier) -> bool {
    // 1) Ses aygıtları: Windows Ses ayarlarının kullandığı yöntem, hızlı ve izinsiz.
    if crate::audio::command(addr, container, false) > 0 {
        n.toast(t!("Bağlantı kesildi", "Disconnected"), false);
        return true;
    }
    // 2) Diğer klasik aygıtlar: servisleri kapat.
    let radio = match first_radio() {
        Ok(r) => r,
        Err(_) => {
            n.toast(radio_off_msg(), true);
            return false;
        }
    };
    let info = match device_info(&radio, addr) {
        Ok(i) => i,
        Err(e) => {
            n.toast(format!("{} ({})", t!("Aygıt bilgisi alınamadı", "Could not read device info"), e), true);
            return false;
        }
    };
    let services = installed_services(&radio, &info);
    if services.is_empty() {
        n.toast(t!("Bu aygıtta kapatılabilecek servis yok", "This device has no services to turn off"), true);
        return false;
    }
    let mut done = Vec::new();
    for g in &services {
        let r = set_service(&radio, &info, g, false);
        if r == ERROR_ACCESS_DENIED {
            // Kapattıklarımızı geri aç, yetki iste.
            for d in &done {
                set_service(&radio, &info, d, true);
            }
            n.send(Ev::NeedAdmin);
            return false;
        }
        if r == 0 {
            done.push(*g);
        }
    }
    if done.is_empty() {
        n.toast(t!("Bağlantı kesilemedi", "Could not disconnect"), true);
        return false;
    }
    n.send(Ev::Services(addr, Some(done.iter().map(fmt_guid).collect())));
    n.toast(t!("Bağlantı kesildi", "Disconnected"), false);
    true
}

fn connect(addr: u64, container: Option<&str>, stored: Vec<String>, n: &Notifier) -> bool {
    restore_services(addr, &stored, n);
    // 1) Ses aygıtları: Windows'un kendi "Bağlan" komutu.
    if crate::audio::command(addr, container, true) > 0 {
        n.toast(t!("Bağlanılıyor… aygıtın açık ve yakında olduğundan emin olun", "Connecting… make sure the device is on and nearby"), false);
        return true;
    }
    // 2) Diğer klasik aygıtlar: servisleri kapatıp açarak Windows'u yeniden bağlanmaya zorla.
    let radio = match first_radio() {
        Ok(r) => r,
        Err(_) => {
            n.toast(radio_off_msg(), true);
            return false;
        }
    };
    let info = match device_info(&radio, addr) {
        Ok(i) => i,
        Err(e) => {
            n.toast(format!("{} ({})", t!("Aygıt bilgisi alınamadı", "Could not read device info"), e), true);
            return false;
        }
    };
    let guids: Vec<windows_core::GUID> = {
        let list = installed_services(&radio, &info);
        for g in &list {
            let r = set_service(&radio, &info, g, false);
            if r == ERROR_ACCESS_DENIED {
                n.send(Ev::NeedAdmin);
                return false;
            }
        }
        std::thread::sleep(Duration::from_millis(600));
        list
    };
    if guids.is_empty() {
        n.toast(t!("Bağlanacak servis bulunamadı; aygıtı açıp tekrar deneyin", "No services to connect; turn the device on and try again"), true);
        return false;
    }
    let mut ok = 0;
    for g in &guids {
        let r = set_service(&radio, &info, g, true);
        if r == ERROR_ACCESS_DENIED {
            n.send(Ev::NeedAdmin);
            return false;
        }
        if r == 0 {
            ok += 1;
        }
    }
    n.send(Ev::Services(addr, None));
    if ok > 0 {
        n.toast(t!("Bağlanılıyor… aygıtın açık ve yakında olduğundan emin olun", "Connecting… make sure the device is on and nearby"), false);
        true
    } else {
        n.toast(t!("Bağlantı başlatılamadı", "Could not start the connection"), true);
        false
    }
}

// ------------------------------------------------------------------ eşleştirme

fn device_by_id(id: &str) -> windows_core::Result<DeviceInformation> {
    let empty: Vec<HSTRING> = Vec::new();
    DeviceInformation::CreateFromIdAsyncWithKindAndAdditionalProperties(
        &hs(id),
        &IIterable::from(empty),
        DeviceInformationKind::AssociationEndpoint,
    )?
    .get()
}

fn pair(id: &str, n: &Notifier) -> bool {
    let di = match device_by_id(id) {
        Ok(d) => d,
        Err(e) => {
            n.toast(format!("{} ({:#X})", t!("Aygıt bulunamadı", "Device not found"), e.code().0), true);
            return false;
        }
    };
    let result = (|| -> windows_core::Result<DevicePairingResultStatus> {
        let pairing = di.Pairing()?;
        if pairing.IsPaired()? {
            return Ok(DevicePairingResultStatus::AlreadyPaired);
        }
        let custom: DeviceInformationCustomPairing = pairing.Custom()?;
        let nn = n.clone();
        let token = custom.PairingRequested(&TypedEventHandler::<
            DeviceInformationCustomPairing,
            DevicePairingRequestedEventArgs,
        >::new(move |_, args| {
            if let Some(a) = args.as_ref() {
                let kind = a.PairingKind()?;
                if kind == DevicePairingKinds::ProvidePin {
                    // Eski aygıtların çoğu varsayılan olarak 0000 kullanır.
                    a.AcceptWithPin(&HSTRING::from("0000"))?;
                } else {
                    if kind == DevicePairingKinds::DisplayPin
                        || kind == DevicePairingKinds::ConfirmPinMatch
                    {
                        let pin = a.Pin()?.to_string_lossy();
                        nn.toast(format!("PIN: {}  ({})", pin, t!("aygıtta onaylayın", "confirm on the device")), false);
                    }
                    a.Accept()?;
                }
            }
            Ok(())
        }))?;
        let kinds = DevicePairingKinds::ConfirmOnly
            | DevicePairingKinds::DisplayPin
            | DevicePairingKinds::ConfirmPinMatch
            | DevicePairingKinds::ProvidePin;
        // Aygıt yanıt vermezse PairAsync dakikalarca dönmeyebilir: en fazla 45 sn bekle.
        let r = custom.PairAsync(kinds).and_then(|op| wait_op(&op, Duration::from_secs(45)));
        let _ = custom.RemovePairingRequested(token);
        match r? {
            Some(res) => res.Status(),
            None => Ok(DevicePairingResultStatus::AuthenticationTimeout),
        }
    })();
    match result {
        Ok(DevicePairingResultStatus::Paired) | Ok(DevicePairingResultStatus::AlreadyPaired) => {
            n.toast(t!("Eşleştirildi", "Paired"), false);
            true
        }
        Ok(s) => {
            let msg = match s {
                DevicePairingResultStatus::AuthenticationTimeout => t!("zaman aşımı", "timed out"),
                DevicePairingResultStatus::AuthenticationFailure => t!("kimlik doğrulama başarısız", "authentication failed"),
                DevicePairingResultStatus::ConnectionRejected => t!("aygıt bağlantıyı reddetti", "device rejected the connection"),
                DevicePairingResultStatus::NotReadyToPair => t!("aygıt eşleştirme modunda değil", "device is not in pairing mode"),
                DevicePairingResultStatus::TooManyConnections => t!("çok fazla bağlantı", "too many connections"),
                DevicePairingResultStatus::HardwareFailure => t!("donanım hatası", "hardware failure"),
                DevicePairingResultStatus::AccessDenied => t!("erişim reddedildi", "access denied"),
                DevicePairingResultStatus::PairingCanceled => t!("iptal edildi", "canceled"),
                DevicePairingResultStatus::NoSupportedProfiles => t!("desteklenen profil yok", "no supported profiles"),
                _ => t!("başarısız", "failed"),
            };
            n.toast(format!("{}: {} ({})", t!("Eşleştirilemedi", "Pairing failed"), msg, s.0), true);
            false
        }
        Err(e) => {
            n.toast(format!("{} ({:#X})", t!("Eşleştirilemedi", "Pairing failed"), e.code().0), true);
            false
        }
    }
}

fn forget(id: &str, n: &Notifier) -> bool {
    let res = device_by_id(id).and_then(|di| di.Pairing()?.UnpairAsync()?.get()?.Status());
    match res {
        Ok(DeviceUnpairingResultStatus::Unpaired) | Ok(DeviceUnpairingResultStatus::AlreadyUnpaired) => {
            n.toast(t!("Aygıt unutuldu", "Device forgotten"), false);
            true
        }
        Ok(DeviceUnpairingResultStatus::AccessDenied) => {
            n.send(Ev::NeedAdmin);
            false
        }
        Ok(s) => {
            n.toast(format!("{} ({})", t!("Aygıt kaldırılamadı", "Could not remove device"), s.0), true);
            false
        }
        Err(e) => {
            n.toast(format!("{} ({:#X})", t!("Aygıt kaldırılamadı", "Could not remove device"), e.code().0), true);
            false
        }
    }
}

// ------------------------------------------------------------------ tarama

fn start_watcher(n: &Notifier) -> windows_core::Result<DeviceWatcher> {
    // Bazı Windows sürümleri ek özelliklerin bir kısmını tanımayabilir: sade listeyle tekrar dene.
    watcher_with(n, FULL_PROPS).or_else(|_| watcher_with(n, BASIC_PROPS))
}

fn watcher_with(n: &Notifier, list: &[&str]) -> windows_core::Result<DeviceWatcher> {
    let q = hs(&aqs(false));
    let w = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(
        &q,
        &props(list),
        DeviceInformationKind::AssociationEndpoint,
    )?;
    let a = n.clone();
    w.Added(&TypedEventHandler::<DeviceWatcher, DeviceInformation>::new(move |_, di| {
        if let Some(di) = di.as_ref() {
            if let Some(d) = device_from(di) {
                a.send(Ev::Found(d));
            }
        }
        Ok(())
    }))?;
    let u = n.clone();
    w.Updated(&TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(move |_, up| {
        if let Some(up) = up.as_ref() {
            let id = up.Id()?.to_string_lossy();
            let map = up.Properties()?;
            let name = p_str(&map, P_NAME).filter(|s| !s.trim().is_empty());
            let rssi = p_int(&map, P_RSSI).map(|v| v as i32);
            let paired = p_bool(&map, P_PAIRED).unwrap_or(false);
            if paired {
                u.send(Ev::FoundRemoved(id));
            } else if name.is_some() || rssi.is_some() {
                u.send(Ev::FoundUpdate { id, name, rssi });
            }
        }
        Ok(())
    }))?;
    let r = n.clone();
    w.Removed(&TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(move |_, up| {
        if let Some(up) = up.as_ref() {
            r.send(Ev::FoundRemoved(up.Id()?.to_string_lossy()));
        }
        Ok(())
    }))?;
    let s = n.clone();
    w.Stopped(&TypedEventHandler::<DeviceWatcher, IInspectable>::new(move |_, _| {
        s.send(Ev::Scan(false));
        Ok(())
    }))?;
    w.Start()?;
    Ok(w)
}

fn stop_watcher(w: &DeviceWatcher) {
    use windows::Devices::Enumeration::DeviceWatcherStatus as S;
    if let Ok(st) = w.Status() {
        if st == S::Started || st == S::EnumerationCompleted {
            let _ = w.Stop();
        }
    }
}

// ------------------------------------------------------------------ ana döngü

/// Uzun süren aygıt işlemlerini ayrı iş parçacığında yürütür; radyo komutları beklemez.
fn job<F: FnOnce() + Send + 'static>(f: F) {
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        f();
    });
}

fn worker(rx: Receiver<Cmd>, n: Notifier) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let mut scan: Option<(DeviceWatcher, Instant)> = None;
    // GATT ile pil okunamayan (ör. HID'e ait) aygıtlar: tekrar denenmez.
    let no_gatt: Arc<Mutex<HashSet<String>>> = Arc::new(Mutex::new(HashSet::new()));
    // Pil okuma ayrı iş parçacığında; üst üste binmesin.
    let battery_running = Arc::new(AtomicBool::new(false));
    // Radyo durum değişikliklerini dinle (nesne ve kayıt döngü boyunca yaşar).
    let mut radio_watch = watch_radio(&n);

    loop {
        let timeout = scan
            .as_ref()
            .map(|(_, end)| end.saturating_duration_since(Instant::now()))
            .unwrap_or(Duration::from_secs(3600));
        let cmd = match rx.recv_timeout(timeout) {
            Ok(c) => Some(c),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        if let Some((w, end)) = &scan {
            if Instant::now() >= *end {
                stop_watcher(w);
                scan = None;
                n.send(Ev::Scan(false));
            }
        }
        let Some(cmd) = cmd else { continue };
        match cmd {
            Cmd::RefreshRadio => {
                if radio_watch.is_none() {
                    radio_watch = watch_radio(&n);
                }
                n.send(Ev::Radio(radio_info()))
            }
            Cmd::SetRadio(on) => {
                if !on {
                    if let Some((w, _)) = scan.take() {
                        stop_watcher(&w);
                        n.send(Ev::Scan(false));
                    }
                }
                set_radio(on, &n);
                if on {
                    std::thread::sleep(Duration::from_millis(800));
                }
                refresh_paired(&n);
            }
            Cmd::RefreshPaired => refresh_paired(&n),
            Cmd::StartScan(secs) => {
                if let Some((w, _)) = scan.take() {
                    stop_watcher(&w);
                }
                match start_watcher(&n) {
                    Ok(w) => {
                        scan = Some((w, Instant::now() + Duration::from_secs(secs as u64)));
                        n.send(Ev::Scan(true));
                    }
                    Err(e) => {
                        n.toast(format!("{} ({:#X})", t!("Tarama başlatılamadı", "Could not start scan"), e.code().0), true);
                        n.send(Ev::Scan(false));
                    }
                }
            }
            Cmd::StopScan => {
                if let Some((w, _)) = scan.take() {
                    stop_watcher(&w);
                }
                n.send(Ev::Scan(false));
            }
            Cmd::Pair(id) => {
                let n = n.clone();
                job(move || {
                    n.send(Ev::Busy(id.clone(), true));
                    if pair(&id, &n) {
                        n.send(Ev::Paired_(id.clone()));
                    }
                    n.send(Ev::Busy(id, false));
                    refresh_paired(&n);
                });
            }
            Cmd::Forget(id) => {
                let n = n.clone();
                job(move || {
                    n.send(Ev::Busy(id.clone(), true));
                    forget(&id, &n);
                    n.send(Ev::Busy(id, false));
                    refresh_paired(&n);
                });
            }
            Cmd::Disconnect(id, addr, container) => {
                let n = n.clone();
                job(move || {
                    n.send(Ev::Busy(id.clone(), true));
                    if disconnect(addr, container.as_deref(), &n) {
                        std::thread::sleep(Duration::from_millis(1500));
                    }
                    n.send(Ev::Busy(id, false));
                    refresh_paired(&n);
                });
            }
            Cmd::Connect(id, addr, container, stored) => {
                let n = n.clone();
                job(move || {
                    n.send(Ev::Busy(id.clone(), true));
                    if connect(addr, container.as_deref(), stored, &n) {
                        // Bağlantının oturmasını bekle, ara ara listeyi yenile.
                        for _ in 0..4 {
                            std::thread::sleep(Duration::from_millis(1500));
                            refresh_paired(&n);
                        }
                    }
                    n.send(Ev::Busy(id, false));
                    refresh_paired(&n);
                });
            }
            Cmd::Battery(list) => {
                // GATT okuması uzun sürebilir: işçiyi (radyo/tarama komutlarını) bekletme.
                if battery_running.swap(true, Ordering::SeqCst) {
                    continue;
                }
                let n = n.clone();
                let no_gatt = no_gatt.clone();
                let running = battery_running.clone();
                job(move || {
                    let mut out = Vec::new();
                    for (id, container, le, connected) in list {
                        if !connected {
                            out.push((id, None));
                            continue;
                        }
                        let mut b = container.as_deref().and_then(battery_prop);
                        let skip = no_gatt.lock().map(|s| s.contains(&id)).unwrap_or(true);
                        if b.is_none() && le && !skip {
                            let r = battery_gatt(&id);
                            if !matches!(r, Ok(Some(_))) {
                                if let Ok(mut s) = no_gatt.lock() {
                                    s.insert(id.clone());
                                }
                            }
                            b = r.ok().flatten();
                        }
                        out.push((id, b));
                    }
                    n.send(Ev::Battery(out));
                    running.store(false, Ordering::SeqCst);
                });
            }
        }
    }
    if let Some((w, _)) = scan.take() {
        stop_watcher(&w);
    }
    if let Some((r, token)) = radio_watch.take() {
        let _ = r.RemoveStateChanged(token);
    }
}
