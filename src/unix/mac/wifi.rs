//! Jaringan Wi-Fi di sekitar lewat CoreWLAN. Semua panggilannya bisa lama, jadi dijalankan di thread latar.
use super::senses;
use crate::win::program;
pub use crate::shared::wifi::*;
use objc2::{
    msg_send,
    rc::{Retained, autoreleasepool},
};
use objc2_core_wlan::*;
use objc2_foundation::{NSData, NSOrderedSet, NSString};
use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    thread::sleep,
    time::{Duration, Instant},
};

/// Kartu Wi-Fi bawaan; None bila komputernya tidak punya.
fn card() -> Option<Retained<CWInterface>> {
    unsafe { CWWiFiClient::sharedWiFiClient().interface() }
}
fn name_of(i: &CWInterface) -> String {
    unsafe { i.interfaceName() }.map_or_else(|| "en0".into(), |n| n.to_string())
}
/// Persen dari kekuatan dalam dBm, dengan rumus yang sama seperti di Windows.
fn percent(rssi: isize) -> u32 {
    ((rssi + 100) * 2).clamp(0, 100) as u32
}

/// Jaringan yang sedang dipakai.
pub(super) struct Joined {
    pub card: String,
    /// Tanpa izin lokasi, namanya dirahasiakan macOS, jadi hanya "Wi-Fi".
    pub name: String,
    pub signal: u32,
}
pub(super) fn joined() -> Option<Joined> {
    let i = card()?;
    let rssi = unsafe { i.rssiValue() };
    // Nol berarti tidak tersambung.
    (rssi != 0).then(|| Joined { card: name_of(&i), name: unsafe { i.ssid() }.map_or_else(|| "Wi-Fi".into(), |n| n.to_string()), signal: percent(rssi) })
}
/// Menyala atau tidaknya; None bila tidak ada kartunya.
pub(super) fn power() -> Option<bool> {
    card().map(|i| unsafe { i.powerOn() })
}
/// Benar setelah kartunya benar-benar menyala atau mati.
pub(super) fn turn(on: bool) -> bool {
    let Some(i) = card() else { return false };
    let asked = unsafe { i.setPower_error(on) }.is_ok() || program::run("networksetup", &["-setairportpower", &name_of(&i), if on { "on" } else { "off" }]);
    asked && wait(Duration::from_secs(6), || unsafe { i.powerOn() } == on)
}
fn wait(most: Duration, done: impl Fn() -> bool) -> bool {
    let end = Instant::now() + most;
    while !done() {
        if Instant::now() > end {
            return false;
        }
        sleep(Duration::from_millis(200));
    }
    true
}

fn lock(has: impl Fn(CWSecurity) -> bool) -> Lock {
    use CWSecurity as S;
    let any = |all: &[S]| all.iter().any(|s| has(*s));
    // Jaringan campuran disebut dengan nama pengaman yang paling luas dikenal perangkat.
    match () {
        _ if any(&[S::WPA2Personal, S::WPA3Transition, S::WPAPersonalMixed, S::Personal]) => Lock::Wpa2,
        _ if has(S::WPA3Personal) => Lock::Wpa3,
        _ if has(S::WPAPersonal) => Lock::Wpa,
        _ if any(&[S::OWE, S::OWETransition]) => Lock::Enhanced,
        _ if has(S::None) => Lock::Open,
        _ => Lock::Other,
    }
}

/// Nama semua jaringan yang pernah dipakai.
fn known(i: &CWInterface) -> Vec<String> {
    let profiles: Option<Retained<NSOrderedSet<CWNetworkProfile>>> = unsafe { i.configuration() }.and_then(|c| unsafe { msg_send![&*c, networkProfiles] });
    let profiles = profiles.map(|p| p.array());
    let all: Vec<String> = profiles.iter().flat_map(|p| p.iter()).filter_map(|p| unsafe { p.ssid() }).map(|n| n.to_string()).collect();
    if !all.is_empty() {
        return all;
    }
    // Di sini pun namanya bisa dirahasiakan. Di daftar networksetup tidak, dan itu cukup dibaca semenit sekali.
    static LISTED: Mutex<Option<(Instant, Vec<String>)>> = Mutex::new(None);
    let Ok(mut listed) = LISTED.lock() else { return all };
    if listed.as_ref().is_none_or(|l| l.0.elapsed() > Duration::from_secs(60)) {
        *listed = Some((Instant::now(), preferred(&program::output("networksetup", &["-listpreferredwirelessnetworks", &name_of(i)]).unwrap_or_default())));
    }
    listed.as_ref().map(|l| l.1.clone()).unwrap_or_default()
}
/// Baris pertamanya judul; tiap nama sesudahnya diawali satu tab.
fn preferred(text: &str) -> Vec<String> {
    text.lines().filter_map(|l| l.strip_prefix('\t')).filter(|l| !l.is_empty()).map(str::to_owned).collect()
}

pub fn read() -> (Access, Vec<Network>) {
    if cfg!(test) {
        return (Access::NoDevice, vec![]);
    }
    autoreleasepool(|_| {
        let Some(i) = card() else { return (Access::NoDevice, vec![]) };
        let (mine, known) = (unsafe { i.ssid() }.map(|n| n.to_string()), known(&i));
        let mut all: Vec<Network> = vec![];
        let mut add = |name: String, ssid, signal, lock| {
            // Satu nama bisa dipancarkan beberapa pemancar.
            match all.iter_mut().find(|a| a.name == name) {
                Some(a) => a.signal = a.signal.max(signal),
                None if name.trim().is_empty() => {}
                None => all.push(Network { signal, lock, connected: mine.as_ref() == Some(&name), profile: if known.contains(&name) { name.clone() } else { String::new() }, ssid, old: false, name }),
            }
        };
        unsafe {
            for n in i.cachedScanResults().iter().flat_map(|all| all.iter()) {
                let Some(name) = n.ssid() else { continue };
                add(name.to_string(), n.ssidData().map(|d| d.to_vec()).unwrap_or_default(), percent(n.rssiValue()), lock(|s| n.supportsSecurity(s)));
            }
            if let Some(name) = &mine {
                let now = i.security();
                add(name.clone(), name.clone().into_bytes(), percent(i.rssiValue()), lock(|s| s == now));
            }
        }
        // Tanpa izin lokasi, nama jaringannya tidak pernah diberikan.
        let hidden = all.is_empty() && unsafe { i.powerOn() } && !senses::may_locate();
        (if hidden { Access::NoPermission } else { Access::Ready }, all)
    })
}
/// Meminta pencarian baru; hasilnya menyusul beberapa detik kemudian lewat `read`.
pub fn scan() {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if cfg!(test) || BUSY.swap(true, Relaxed) {
        return;
    }
    std::thread::spawn(|| {
        autoreleasepool(|_| card().map(|i| unsafe { i.scanForNetworksWithSSID_error(None) }.is_ok()));
        BUSY.store(false, Relaxed);
    });
}
pub fn disconnect() {
    if let Some(i) = card().filter(|_| !cfg!(test)) {
        unsafe { i.disassociate() };
    }
}
/// Benar setelah benar-benar tersambung. Kata sandi yang salah tidak disimpan.
pub fn connect(n: &Network, password: &str) -> bool {
    let Some(i) = card().filter(|_| !cfg!(test)) else { return false };
    autoreleasepool(|_| {
        let asked = if password.is_empty() && n.known() && !n.lock.free() {
            // Kata sandi dan akun yang tersimpan hanya boleh dibaca program milik macOS. Kegagalannya hanya ditulis, kode keluarnya tetap nol.
            program::output("networksetup", &["-setairportnetwork", &name_of(&i), &n.name]).is_some_and(|said| said.trim().is_empty())
        } else {
            let key = (!password.is_empty()).then(|| NSString::from_str(password));
            near(&i, n).is_some_and(|found| unsafe { i.associateToNetwork_password_error(&found, key.as_deref()) }.is_ok())
        };
        asked && wait(Duration::from_secs(12), || unsafe { i.ssid().map_or_else(|| i.rssiValue() != 0, |now| now.to_string() == n.name) })
    })
}
/// Pemancar terkuat dari jaringan ini.
fn near(i: &CWInterface, n: &Network) -> Option<Retained<CWNetwork>> {
    let pick = |all: Retained<objc2_foundation::NSSet<CWNetwork>>| all.iter().filter(|x| unsafe { x.ssid() }.is_some_and(|s| s.to_string() == n.name)).max_by_key(|x| unsafe { x.rssiValue() });
    unsafe { i.cachedScanResults() }.and_then(pick).or_else(|| unsafe { i.scanForNetworksWithSSID_error(Some(&NSData::with_bytes(&n.ssid))) }.ok().and_then(pick))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pengaman_jaringan() {
        let of = |all: &'static [CWSecurity]| lock(move |s| all.contains(&s));
        assert_eq!(of(&[CWSecurity::WPA2Personal, CWSecurity::WPA3Personal]), Lock::Wpa2);
        assert_eq!(of(&[CWSecurity::WPA3Personal]), Lock::Wpa3);
        assert_eq!((of(&[CWSecurity::None]), of(&[CWSecurity::OWE]), of(&[CWSecurity::WPA2Enterprise]), of(&[])), (Lock::Open, Lock::Enhanced, Lock::Other, Lock::Other));
    }

    #[test]
    fn jaringan_tersimpan_dan_sinyal() {
        assert_eq!(preferred("Preferred networks on en0:\n\tRumah\n\tKafe  Senja\n"), ["Rumah", "Kafe  Senja"]);
        assert!(preferred("en9 is not a Wi-Fi interface.\n").is_empty());
        assert_eq!([-120, -100, -75, -50, 0].map(percent), [0, 0, 50, 100, 100]);
    }
}
