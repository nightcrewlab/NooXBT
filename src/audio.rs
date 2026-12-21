//! Bluetooth ses aygıtlarını (kulaklık, hoparlör) Windows'un kendi Ses ayarlarındaki
//! "Bağlan / Bağlantıyı kes" yöntemiyle bağlar: ses uç noktasının KS filtresine
//! KSPROPSETID_BtAudio ONESHOT_RECONNECT / ONESHOT_DISCONNECT gönderilir.
//! Yönetici izni gerekmez, sürücü yeniden kurulmaz, birkaç saniyede sonuç verir.

use std::collections::HashSet;

use windows::core::{GUID, PCWSTR};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::{
    eAll, IDeviceTopology, IMMDevice, IMMDeviceEnumerator, IPart, MMDeviceEnumerator, DEVICE_STATE,
    DEVICE_STATEMASK_ALL,
};
use windows::Win32::Media::KernelStreaming::{IKsControl, KSIDENTIFIER, KSPROPERTY_TYPE_GET};
use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL, STGM_READ};

use crate::util::fmt_guid;

/// KSPROPSETID_BtAudio
const KSPROPSETID_BTAUDIO: GUID = GUID::from_u128(0x7fa06c40_b8f6_4c7e_8556_e8c33a12e54d);
const KSPROPERTY_ONESHOT_RECONNECT: u32 = 0;
const KSPROPERTY_ONESHOT_DISCONNECT: u32 = 1;
/// PKEY_Device_ContainerId
const PKEY_CONTAINER: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x8c7ed206_3f8a_4827_b3ab_ae9e1faefc6c),
    pid: 2,
};
const VT_CLSID: u16 = 72;

fn container_of(dev: &IMMDevice) -> Option<String> {
    unsafe {
        let store = dev.OpenPropertyStore(STGM_READ).ok()?;
        let mut pv = store.GetValue(&PKEY_CONTAINER).ok()?;
        let inner = &pv.Anonymous.Anonymous;
        let out = if inner.vt.0 == VT_CLSID && !inner.Anonymous.puuid.is_null() {
            Some(fmt_guid(&*inner.Anonymous.puuid))
        } else {
            None
        };
        let _ = PropVariantClear(&mut pv);
        out
    }
}

/// Uç noktanın bağlı olduğu KS filtresinin aygıt kimliği.
fn filter_id(endpoint: &IMMDevice) -> Option<String> {
    unsafe {
        let topo: IDeviceTopology = endpoint.Activate(CLSCTX_ALL, None).ok()?;
        let conn = topo.GetConnector(0).ok()?;
        let to = conn.GetConnectedTo().ok()?;
        let part: IPart = windows::core::Interface::cast(&to).ok()?;
        let ftopo = part.GetTopologyObject().ok()?;
        let p = ftopo.GetDeviceId().ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

/// Eşleşen Bluetooth ses filtrelerine yeniden bağlan / bağlantıyı kes komutu gönderir.
/// Komut gönderilen filtre sayısını döner (0 = bu aygıt bir ses aygıtı değil / bulunamadı).
pub fn command(addr: u64, container: Option<&str>, reconnect: bool) -> usize {
    let addr_hex = format!("{:012X}", addr);
    let container = container.map(|c| c.to_ascii_lowercase());
    let mut done: HashSet<String> = HashSet::new();
    unsafe {
        let Ok(en): windows::core::Result<IMMDeviceEnumerator> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return 0;
        };
        let Ok(list) = en.EnumAudioEndpoints(eAll, DEVICE_STATE(DEVICE_STATEMASK_ALL)) else {
            return 0;
        };
        let n = list.GetCount().unwrap_or(0);
        for i in 0..n {
            let Ok(ep) = list.Item(i) else { continue };
            let Some(fid) = filter_id(&ep) else { continue };
            let upper = fid.to_ascii_uppercase();
            // Yalnızca Bluetooth ses filtreleri
            if !(upper.contains("BTHENUM") || upper.contains("BTHHFENUM") || upper.contains("BTHLEENUM")) {
                continue;
            }
            let by_addr = addr != 0 && upper.contains(&addr_hex);
            let by_container = match (&container, container_of(&ep)) {
                (Some(c), Some(ec)) => *c == ec.to_ascii_lowercase(),
                _ => false,
            };
            if !(by_addr || by_container) || done.contains(&upper) {
                continue;
            }
            let wid: Vec<u16> = fid.encode_utf16().chain(std::iter::once(0)).collect();
            let Ok(fdev) = en.GetDevice(PCWSTR(wid.as_ptr())) else { continue };
            let Ok(ks): windows::core::Result<IKsControl> = fdev.Activate(CLSCTX_ALL, None) else {
                continue;
            };
            let mut prop = KSIDENTIFIER::default();
            prop.Anonymous.Anonymous.Set = KSPROPSETID_BTAUDIO;
            prop.Anonymous.Anonymous.Id = if reconnect {
                KSPROPERTY_ONESHOT_RECONNECT
            } else {
                KSPROPERTY_ONESHOT_DISCONNECT
            };
            prop.Anonymous.Anonymous.Flags = KSPROPERTY_TYPE_GET;
            let mut ret = 0u32;
            if ks
                .KsProperty(&prop, std::mem::size_of::<KSIDENTIFIER>() as u32, std::ptr::null_mut(), 0, &mut ret)
                .is_ok()
            {
                done.insert(upper);
            }
        }
    }
    done.len()
}
