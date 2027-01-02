//! Sakelar Wi-Fi dan Bluetooth. macOS tidak menyediakan sakelar hotspot untuk aplikasi.
use super::{
    cfkit::{declared, private},
    net, night, wifi,
};
use crate::{
    news::{Link, News},
    win::program,
};
pub use crate::shared::radio::*;
use objc2::{msg_send, rc::autoreleasepool, runtime::AnyClass};
use objc2_core_foundation::{CFDictionary, CFNotificationCenter, CFNotificationName, CFNotificationSuspensionBehavior, CFString};
use objc2_io_bluetooth::{IOBluetoothHostController, IOBluetoothHostControllerPoweredOffNotification, IOBluetoothHostControllerPoweredOnNotification};
use std::{
    ffi::{CStr, c_void},
    ptr::{from_ref, null},
    sync::Mutex,
    thread::sleep,
    time::{Duration, Instant},
};

/// Membaca keadaannya, setelah mengubah salah satunya bila diminta.
pub fn run(link: Link, change: Option<Change>) {
    if cfg!(test) {
        return;
    }
    std::thread::spawn(move || {
        autoreleasepool(|_| {
            let turned = change.map(|c| {
                let done = match c {
                    Change::Wifi(on) => wifi::turn(on),
                    Change::Bluetooth(on) => turn(on),
                    Change::Airplane { wifi, bluetooth } => {
                        let done = wifi.is_none_or(wifi::turn);
                        bluetooth.is_none_or(turn) && done
                    }
                    Change::Hotspot(_) => false,
                    Change::Night(on) => night::set(on),
                };
                (c, done)
            });
            let tell = |bluetooth, turned| {
                let network = wifi::joined().map(|w| w.name).unwrap_or_default();
                link.send(News::Radios { wifi: wifi::power(), bluetooth, network, hotspot: None, night: night::on(), turned });
            };
            static LAST: Mutex<Option<(Instant, Option<bool>)>> = Mutex::new(None);
            let last = || LAST.lock().unwrap_or_else(|e| e.into_inner());
            // Tanpa izin, membaca Bluetooth butuh hampir sedetik. Wi-Fi-nya tidak perlu ikut menunggu, dan jawabannya berlaku setengah menit.
            if turned.is_none() && !allowed() {
                let before = *last();
                tell(before.and_then(|b| b.1), None);
                if before.is_some_and(|b| b.0.elapsed() < Duration::from_secs(30)) {
                    return;
                }
            }
            let now = bluetooth();
            *last() = Some((Instant::now(), now));
            tell(now, turned);
        });
    });
}

// Sakelar Bluetooth tidak didokumentasikan Apple, tetapi sudah ada sejak lama dan dipakai banyak program.
const LIBRARY: &CStr = c"/System/Library/Frameworks/IOBluetooth.framework/IOBluetooth";

type Ask = unsafe extern "C" fn() -> i32;

/// Izin memakai Bluetooth: 0 belum pernah ditanyakan, 3 diizinkan.
fn permission() -> isize {
    AnyClass::get(c"CBManager").map_or(3, |c| unsafe { msg_send![c, authorization] })
}
fn usable() -> bool {
    declared("NSBluetoothAlwaysUsageDescription")
}
fn allowed() -> bool {
    usable() && permission() == 3
}
/// Menyala atau tidaknya. Selama belum diizinkan, dibaca lewat program milik macOS, supaya izinnya baru ditanyakan saat sakelarnya dipakai.
fn bluetooth() -> Option<bool> {
    if !allowed() {
        return program::output("system_profiler", &["SPBluetoothDataType", "-json"]).and_then(|t| reported(&t));
    }
    unsafe {
        let there = private::<Ask>(LIBRARY, c"IOBluetoothPreferencesAvailable").is_none_or(|ask| ask() != 0);
        private::<Ask>(LIBRARY, c"IOBluetoothPreferenceGetControllerPowerState").filter(|_| there).map(|get| get() != 0)
    }
}
/// Jawaban system_profiler: "controller_state" : "attrib_on", atau "general_power" : "attrib_On" di versi lama.
fn reported(text: &str) -> Option<bool> {
    let text = text.to_lowercase();
    let (_, rest) = ["\"controller_state\"", "\"general_power\""].iter().find_map(|k| text.split_once(k))?;
    match rest.split('"').nth(1)? {
        "attrib_on" => Some(true),
        "attrib_off" => Some(false),
        _ => None,
    }
}
fn turn(on: bool) -> bool {
    let found = unsafe { private::<Ask>(LIBRARY, c"IOBluetoothPreferenceGetControllerPowerState").zip(private::<unsafe extern "C" fn(i32)>(LIBRARY, c"IOBluetoothPreferenceSetControllerPowerState")) };
    let Some((get, set)) = found.filter(|_| usable()) else { return false };
    let mut asking = permission() == 0;
    unsafe { set(i32::from(on)) };
    let mut end = Instant::now() + Duration::from_secs(if asking { 60 } else { 10 });
    while Instant::now() < end {
        if (unsafe { get() } != 0) == on {
            return true;
        }
        // Pengguna baru saja menjawab pertanyaan izinnya; permintaan yang tadi sudah hilang.
        if asking && permission() != 0 {
            asking = false;
            unsafe { set(i32::from(on)) };
            end = Instant::now() + Duration::from_secs(10);
        }
        sleep(Duration::from_millis(200));
    }
    false
}

/// Mengikuti Bluetooth yang dinyalakan atau dimatikan dari luar KCG Notch, bila sudah diizinkan. Hanya dari thread utama.
pub(super) fn follow() {
    let Some(center) = CFNotificationCenter::local_center().filter(|_| allowed()) else { return };
    unsafe {
        // Kabarnya baru dikirim setelah pengendalinya pernah diminta.
        IOBluetoothHostController::defaultController();
        for name in [IOBluetoothHostControllerPoweredOnNotification, IOBluetoothHostControllerPoweredOffNotification].into_iter().flatten() {
            // NSString dan CFString objek yang sama.
            let name = &*from_ref(name).cast::<CFString>();
            center.add_observer(LIBRARY.as_ptr().cast(), Some(switched), Some(name), null(), CFNotificationSuspensionBehavior::DeliverImmediately);
        }
    }
}
unsafe extern "C-unwind" fn switched(_: *mut CFNotificationCenter, _: *mut c_void, _: *const CFNotificationName, _: *const c_void, _: *const CFDictionary) {
    net::poke();
}

/// Jaringan yang sedang dipakai; None bila internetnya terputus.
fn network() -> Option<Network> {
    let n = net::read();
    n.online.then_some(Network { wifi: n.wifi, name: n.name })
}
/// Kabar setiap jaringannya tersambung, terputus, atau berganti.
pub fn watch(link: Link) {
    if cfg!(test) {
        return;
    }
    std::thread::spawn(move || {
        let from = net::changes();
        let mut last = network();
        while from.recv().is_ok() {
            // Beberapa kabar datang sekaligus selagi berpindah jaringan.
            while from.recv_timeout(Duration::from_millis(1200)).is_ok() {}
            let now = network();
            if now != last {
                link.send(News::Network(now.clone()));
                last = now;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keadaan_bluetooth_dari_laporan_sistem() {
        let new = "{\n  \"SPBluetoothDataType\" : [\n    {\n      \"controller_properties\" : {\n        \"controller_chipset\" : \"BCM_4387\",\n        \"controller_state\" : \"attrib_on\"\n      }\n    }\n  ]\n}";
        assert_eq!(reported(new), Some(true));
        assert_eq!(reported("\"general_power\" : \"attrib_Off\""), Some(false));
        assert_eq!((reported("{}"), reported("\"controller_state\" : ")), (None, None));
    }
}
