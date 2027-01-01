//! Memilih perangkat suara bawaan dan menyambungkan headset Bluetooth. Dijalankan di thread latar.
use windows::{
    Win32::{
        Devices::Properties::DEVPKEY_Device_FriendlyName,
        Foundation::PROPERTYKEY,
        Media::{Audio::*, KernelStreaming::*},
        System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ, StructuredStorage::PropVariantToStringAlloc},
    },
    core::*,
};

#[derive(Clone, PartialEq, Debug)]
pub struct Output {
    pub id: String,
    pub name: String,
    pub headset: bool,
}

fn taken(p: PWSTR) -> String {
    let text = unsafe { p.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(p.0.cast())) };
    text
}
fn devices() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}
fn endpoints(all: &IMMDeviceEnumerator, flow: EDataFlow, states: DEVICE_STATE) -> Result<Vec<IMMDevice>> {
    unsafe {
        let list = all.EnumAudioEndpoints(flow, states)?;
        (0..list.GetCount()?).map(|i| list.Item(i)).collect()
    }
}
/// Perangkat keluaran yang sedang bisa dipakai, dan yang menjadi bawaan.
pub fn outputs() -> (Vec<Output>, String) {
    let read = || -> Result<(Vec<Output>, String)> {
        let all = devices()?;
        unsafe {
            let now = all.GetDefaultAudioEndpoint(eRender, eMultimedia).and_then(|d| d.GetId()).map(taken).unwrap_or_default();
            let ends = endpoints(&all, eRender, DEVICE_STATE_ACTIVE)?;
            let list = ends.iter().filter_map(|d| {
                let store = d.OpenPropertyStore(STGM_READ).ok()?;
                let name = store.GetValue(&DEVPKEY_Device_FriendlyName as *const _ as *const PROPERTYKEY).and_then(|v| PropVariantToStringAlloc(&v)).map(taken).unwrap_or_default();
                // Bentuk fisiknya: 3 headphone, 5 headset.
                let shape = store.GetValue(&PKEY_AudioEndpoint_FormFactor).ok().and_then(|v| u32::try_from(&v).ok());
                Some(Output { id: taken(d.GetId().ok()?), name, headset: matches!(shape, Some(3 | 5)) })
            });
            Ok((list.collect(), now))
        }
    };
    read().unwrap_or_default()
}

// Tidak didokumentasikan Microsoft, tetapi tidak berubah sejak Windows 7. Sepuluh fungsi pertamanya tidak dipakai.
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn a(&self) -> HRESULT;
    fn b(&self) -> HRESULT;
    fn c(&self) -> HRESULT;
    fn d(&self) -> HRESULT;
    fn e(&self) -> HRESULT;
    fn f(&self) -> HRESULT;
    fn g(&self) -> HRESULT;
    fn h(&self) -> HRESULT;
    fn i(&self) -> HRESULT;
    fn j(&self) -> HRESULT;
    fn set_default_endpoint(&self, id: PCWSTR, role: i32) -> HRESULT;
}

/// Menjadikan perangkat ini keluaran bawaan untuk semua keperluan.
pub fn choose(id: &str) -> bool {
    unsafe {
        let Ok(policy) = CoCreateInstance::<_, IPolicyConfig>(&GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9), None, CLSCTX_ALL) else { return false };
        let id = HSTRING::from(id);
        (0..3).all(|role| policy.set_default_endpoint(PCWSTR(id.as_ptr()), role).is_ok())
    }
}

// Headset yang terputus tetap tercatat sebagai perangkat suara yang dicabut; di belakangnya ada penggerak Bluetooth yang bisa diminta menyambung.
fn links(address: &str) -> Result<Vec<IKsControl>> {
    let all = devices()?;
    let ends = endpoints(&all, eAll, DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0))?;
    let found = ends.iter().filter_map(|d| unsafe {
        let behind = taken(d.Activate::<IDeviceTopology>(CLSCTX_ALL, None).ok()?.GetConnector(0).ok()?.GetDeviceIdConnectedTo().ok()?);
        if !behind.to_lowercase().contains(&address.to_lowercase()) {
            return None;
        }
        all.GetDevice(&HSTRING::from(behind)).ok()?.Activate::<IKsControl>(CLSCTX_ALL, None).ok()
    });
    Ok(found.collect())
}
/// Banyaknya jalur suara perangkat ini yang bisa disambungkan. `address` tanpa titik dua.
pub fn count(address: &str) -> usize {
    links(address).map_or(0, |l| l.len())
}
pub fn connect(address: &str, on: bool) -> bool {
    let ask = KSIDENTIFIER { Anonymous: KSIDENTIFIER_0 { Anonymous: KSIDENTIFIER_0_0 { Set: GUID::from_u128(0x7fa06c40_b8f6_4c7e_8556_e8c33a12e54d), Id: u32::from(!on), Flags: 1 } } };
    let mut any = false;
    for l in links(address).unwrap_or_default() {
        let mut n = 0;
        any |= unsafe { l.KsProperty(&ask, size_of::<KSIDENTIFIER_0_0>() as u32, std::ptr::null_mut(), 0, &mut n) }.is_ok();
    }
    any
}

/// Hanya membaca, dan tidak pernah mencetak nama perangkat atau jaringannya.
#[cfg(test)]
mod laptop {
    use super::*;

    #[test]
    #[ignore = "membaca perangkat suara, Wi-Fi, Bluetooth, dan layar laptop ini"]
    fn daftar_perangkat_terbaca() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let (all, now) = outputs();
        assert!(!all.is_empty() && all.iter().all(|o| !o.id.is_empty() && !o.name.is_empty()) && all.iter().any(|o| o.id == now));
        let (access, near) = crate::win::wifi::read();
        println!("wifi {access:?}, {} jaringan, {} tersambung", near.len(), near.iter().filter(|n| n.connected).count());
        assert!(matches!(crate::win::project::read(), Some(1 | 2 | 4 | 8)));
        let nearby = crate::win::bluetooth::Nearby::start(|| {}).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(4));
        println!("bluetooth {} perangkat, {} tersanding, mencari {}", nearby.devices().len(), nearby.devices().iter().filter(|d| d.paired).count(), nearby.searching());
        assert!(nearby.devices().iter().all(|d| d.address().len() == 12 || d.address().is_empty()));
    }
}
