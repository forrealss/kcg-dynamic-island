//! Perangkat keluaran suara lewat Core Audio.
use super::audio::{ANY, OUT, SYSTEM, at, get, set};
pub use crate::shared::outputs::*;
use objc2_core_audio::*;
use objc2_core_foundation::{CFRetained, CFString};
use objc2_foundation::NSString;
use objc2_io_bluetooth::IOBluetoothDevice;
use std::{
    ptr::{NonNull, null},
    time::Duration,
};

/// Perangkat keluaran bawaan; None bila tidak ada satu pun.
pub(super) fn default() -> Option<AudioObjectID> {
    get(SYSTEM, at(kAudioHardwarePropertyDefaultOutputDevice, ANY, 0)).filter(|d| *d != kAudioObjectUnknown)
}
/// Nomor semua objek di bawah objek ini.
fn list(object: AudioObjectID, what: AudioObjectPropertyAddress) -> Vec<AudioObjectID> {
    let (what, mut size) = (NonNull::from(&what), 0u32);
    unsafe {
        if AudioObjectGetPropertyDataSize(object, what, 0, null(), NonNull::from(&mut size)) != 0 || size < 4 {
            return vec![];
        }
        let mut all = vec![0u32; size as usize / 4];
        let ok = AudioObjectGetPropertyData(object, what, 0, null(), NonNull::from(&mut size), NonNull::from(all.as_mut_slice()).cast()) == 0;
        all.truncate(if ok { size as usize / 4 } else { 0 });
        all
    }
}
fn text(object: AudioObjectID, selector: u32) -> Option<String> {
    let (what, mut found, mut size) = (at(selector, ANY, 0), null::<CFString>(), size_of::<*const CFString>() as u32);
    let what = NonNull::from(&what);
    unsafe {
        let ok = AudioObjectHasProperty(object, what) && AudioObjectGetPropertyData(object, what, 0, null(), NonNull::from(&mut size), NonNull::from(&mut found).cast()) == 0;
        // Teksnya milik yang meminta, jadi dilepas di sini.
        NonNull::new(found.cast_mut()).filter(|_| ok).map(|t| CFRetained::from_raw(t).to_string())
    }
}

/// Dipakai di kepala: headphone, headset, atau earbud.
pub(super) fn headset(device: AudioObjectID) -> bool {
    const HEADPHONES: u32 = u32::from_be_bytes(*b"hdpn");
    let streams = list(device, at(kAudioDevicePropertyStreams, OUT, 0));
    // Perangkat USB melapor dengan nomor dari aturan USB: 0x302 headphone, 0x402 headset.
    let has = |kinds: &[u32]| streams.iter().filter_map(|s| get::<u32>(*s, at(kAudioStreamPropertyTerminalType, ANY, 0))).any(|k| kinds.contains(&k));
    let way = get::<u32>(device, at(kAudioDevicePropertyTransportType, ANY, 0)).unwrap_or(kAudioDeviceTransportTypeUnknown);
    if [kAudioDeviceTransportTypeBluetooth, kAudioDeviceTransportTypeBluetoothLE].contains(&way) {
        // Headset Bluetooth tidak selalu menyebut jenisnya, sedangkan speakernya menyebut.
        return !has(&[kAudioStreamTerminalTypeSpeaker, 0x301]);
    }
    get::<u32>(device, at(kAudioDevicePropertyDataSource, OUT, 0)) == Some(HEADPHONES) || has(&[kAudioStreamTerminalTypeHeadphones, 0x302, 0x402])
}

fn usable(device: &AudioObjectID) -> bool {
    let flag = |selector, scope| get::<u32>(*device, at(selector, scope, 0));
    flag(kAudioDevicePropertyIsHidden, ANY) != Some(1) && flag(kAudioDevicePropertyDeviceCanBeDefaultDevice, OUT) != Some(0) && !list(*device, at(kAudioDevicePropertyStreams, OUT, 0)).is_empty()
}
fn devices() -> Vec<AudioObjectID> {
    list(SYSTEM, at(kAudioHardwarePropertyDevices, ANY, 0))
}
/// Perangkat keluaran yang sedang bisa dipakai, dan yang menjadi bawaan.
pub fn outputs() -> (Vec<Output>, String) {
    if cfg!(test) {
        return (vec![], String::new());
    }
    let all = devices().into_iter().filter(usable).filter_map(|d| Some(Output { id: text(d, kAudioDevicePropertyDeviceUID)?, name: text(d, kAudioObjectPropertyName)?, headset: headset(d) }));
    (all.collect(), default().and_then(|d| text(d, kAudioDevicePropertyDeviceUID)).unwrap_or_default())
}
/// Menjadikan perangkat ini keluaran bawaan.
pub fn choose(id: &str) -> bool {
    if cfg!(test) {
        return false;
    }
    let Some(device) = devices().into_iter().find(|d| text(*d, kAudioDevicePropertyDeviceUID).as_deref() == Some(id)) else { return false };
    // Pergantiannya baru berlaku beberapa saat sesudah diminta.
    set(SYSTEM, at(kAudioHardwarePropertyDefaultOutputDevice, ANY, 0), device)
        && (0..40).any(|_| {
            std::thread::sleep(Duration::from_millis(25));
            default() == Some(device)
        })
}
/// Semua perangkat Bluetooth yang punya suara sudah dikenali `bluetooth`, jadi yang masih ditanyakan di sini memang tidak punya.
pub fn count(_address: &str) -> usize {
    0
}
/// Menyambungkan atau memutuskan perangkat Bluetooth dengan alamat ini, sampai selesai. Hanya dari thread utama.
pub fn connect(address: &str, on: bool) -> bool {
    let Some(d) = (unsafe { IOBluetoothDevice::deviceWithAddressString(Some(&NSString::from_str(address))) }) else { return false };
    (unsafe { if on { d.openConnection() } else { d.closeConnection() } }) == 0 || unsafe { d.isConnected() } == on
}
