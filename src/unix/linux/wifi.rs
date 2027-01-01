//! Jaringan Wi-Fi di sekitar, lewat NetworkManager.
use super::{
    bus::{self, Look, Objects, Props, System},
    net::{self, NM, NM_PATH, WIRELESS},
};
pub use crate::shared::wifi::*;
use std::{
    collections::HashMap,
    sync::Mutex,
    thread::sleep,
    time::{Duration, Instant},
};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, Value};

const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const CARD: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";
const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const SETTINGS: &str = "/org/freedesktop/NetworkManager/Settings";
const PROFILE: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const SECURITY: &str = "802-11-wireless-security";

/// Setelan sebuah profil menurut bagiannya.
pub(super) type Profile = HashMap<String, Props>;

pub(super) fn objects() -> Objects {
    if net::managed() { bus::objects(System, NM, "/org/freedesktop").unwrap_or_default() } else { Objects::new() }
}
/// Alamat kartu Wi-Fi beserta propertinya.
pub(super) fn cards(all: &Objects) -> Vec<(String, &Props)> {
    all.iter().filter_map(|(path, f)| Some((path.to_string(), f.get(CARD)?))).collect()
}
/// Semua profil Wi-Fi yang tersimpan dengan alamatnya.
pub(super) fn profiles() -> Vec<(String, Profile)> {
    let all: Vec<OwnedObjectPath> = bus::ask(System, NM, SETTINGS, "org.freedesktop.NetworkManager.Settings", "ListConnections", &()).unwrap_or_default();
    let read = |p: &OwnedObjectPath| bus::ask::<Profile, _>(System, NM, p, PROFILE, "GetSettings", &()).filter(|s| s.contains_key(WIRELESS));
    all.iter().filter_map(|p| Some((p.to_string(), read(p)?))).collect()
}
/// SSID dan alamat profil tiap jaringan yang pernah dipakai. Diingat sebentar, karena daftarnya bisa puluhan dan jarang berubah.
fn saved(again: bool) -> Vec<(Vec<u8>, String)> {
    static KEPT: Mutex<Option<(Instant, Vec<(Vec<u8>, String)>)>> = Mutex::new(None);
    let Ok(mut kept) = KEPT.lock() else { return vec![] };
    if let Some((_, all)) = kept.as_ref().filter(|k| !again && k.0.elapsed() < Duration::from_secs(20)) {
        return all.clone();
    }
    let of = |(path, s): (String, Profile)| {
        let w = s.get(WIRELESS)?;
        // Pemancar hotspot juga tersimpan sebagai profil Wi-Fi.
        (w.text("mode") != "ap").then(|| (w.get("ssid").map(|s| bus::raw(s)).unwrap_or_default(), path))
    };
    let all: Vec<_> = profiles().into_iter().filter_map(of).collect();
    *kept = Some((Instant::now(), all.clone()));
    all
}

/// Kunci jaringan dari penanda WPA dan RSN pemancarnya.
fn lock_of(flags: u32, wpa: u32, rsn: u32) -> Lock {
    const PSK: u32 = 0x100;
    const ACCOUNT: u32 = 0x200 | 0x2000;
    const SAE: u32 = 0x400;
    const OWE: u32 = 0x800;
    match (wpa, rsn) {
        _ if (wpa | rsn) & ACCOUNT != 0 => Lock::Other,
        _ if rsn & PSK != 0 => Lock::Wpa2,
        _ if rsn & SAE != 0 => Lock::Wpa3,
        _ if wpa & PSK != 0 => Lock::Wpa,
        _ if rsn & OWE != 0 => Lock::Enhanced,
        // Masih memakai WEP, yang tidak lagi aman.
        (0, 0) if flags & 1 != 0 => Lock::Other,
        _ => Lock::Open,
    }
}
fn near(all: &Objects, known: &[(Vec<u8>, String)]) -> Vec<Network> {
    let used: Vec<String> = cards(all).iter().map(|c| c.1.text("ActiveAccessPoint")).collect();
    let mut found: Vec<Network> = vec![];
    for (path, p) in all.iter().filter_map(|(path, f)| Some((path.as_str(), f.get(POINT)?))) {
        let (ssid, number) = (p.get("Ssid").map(|s| bus::raw(s)).unwrap_or_default(), |k: &str| p.number(k).unwrap_or(0.0) as u32);
        let (wpa, rsn) = (number("WpaFlags"), number("RsnFlags"));
        let new = Network {
            name: String::from_utf8_lossy(&ssid).into_owned(),
            signal: number("Strength").min(100),
            lock: lock_of(number("Flags"), wpa, rsn),
            connected: used.iter().any(|u| u == path),
            profile: known.iter().find(|k| k.0 == ssid).map(|k| k.1.clone()).unwrap_or_default(),
            ssid,
            old: (wpa | rsn) & 0x8 == 0 && (wpa | rsn) & 0x4 != 0,
        };
        if new.name.trim().is_empty() || new.name.starts_with('\0') {
            continue;
        }
        // Satu nama bisa dipancarkan beberapa alat; yang tersambung atau terkuat mewakilinya.
        match found.iter_mut().find(|a| a.ssid == new.ssid) {
            Some(a) if (new.connected, new.signal) > (a.connected, a.signal) => *a = new,
            Some(_) => {}
            None => found.push(new),
        }
    }
    found.sort_by_cached_key(|n| (!n.connected, std::cmp::Reverse(n.signal), n.name.clone()));
    found
}

pub fn read() -> (Access, Vec<Network>) {
    let all = objects();
    if cards(&all).is_empty() { (Access::NoDevice, vec![]) } else { (Access::Ready, near(&all, &saved(false))) }
}
/// Meminta pencarian baru; hasilnya menyusul beberapa detik kemudian lewat `read`.
pub fn scan() {
    for (path, _) in cards(&objects()) {
        bus::send(System, NM, &path, CARD, "RequestScan", &HashMap::<&str, Value>::new());
    }
}
pub fn disconnect() {
    for (path, _) in cards(&objects()).iter().filter(|c| c.1.text("ActiveAccessPoint") != "/") {
        bus::send(System, NM, path, DEVICE, "Disconnect", &());
    }
}

/// Benar setelah benar-benar tersambung. Kata sandi yang salah tidak disimpan.
/// Kata sandinya hanya lewat D-Bus, karena argumen program bisa dibaca pengguna lain di komputer yang sama.
pub fn connect(n: &Network, password: &str) -> bool {
    attempt(n, password).unwrap_or(false)
}
fn attempt(n: &Network, password: &str) -> Option<bool> {
    let all = objects();
    let cards = cards(&all);
    let strongest = |c: &&(String, &Props)| {
        let of = |p: &Value| bus::text(p).and_then(|p| all.get(&OwnedObjectPath::try_from(p).ok()?)?.get(POINT)?.number("Strength")).unwrap_or(0.0) as u32;
        c.1.get("AccessPoints").map(|l| bus::list(l).iter().map(of).max().unwrap_or(0)).unwrap_or(0)
    };
    let card = cards.iter().max_by_key(strongest)?.0.clone();
    let (card, any) = (ObjectPath::try_from(card).ok()?, ObjectPath::try_from("/").ok()?);
    if n.known() {
        let path = ObjectPath::try_from(n.profile.as_str()).ok()?;
        if !password.is_empty() {
            let mut s: Profile = bus::ask(System, NM, &path, PROFILE, "GetSettings", &())?;
            s.entry(SECURITY.into()).or_default().insert("psk".into(), Value::from(password).try_to_owned().ok()?);
            if !bus::send(System, NM, &path, PROFILE, "Update", &s) {
                return Some(false);
            }
        }
        let active: OwnedObjectPath = bus::ask(System, NM, NM_PATH, NM, "ActivateConnection", &(&path, &card, &any))?;
        return Some(settled(&card, &active));
    }
    let (profile, active): (OwnedObjectPath, OwnedObjectPath) = bus::ask(System, NM, NM_PATH, NM, "AddAndActivateConnection", &(fresh(n, password), &card, &any))?;
    let good = settled(&card, &active);
    if !good {
        bus::send(System, NM, &profile, PROFILE, "Delete", &());
    }
    saved(true);
    Some(good)
}
/// Setelan untuk jaringan yang belum pernah dipakai.
fn fresh<'a>(n: &'a Network, password: &'a str) -> HashMap<&'static str, HashMap<&'static str, Value<'a>>> {
    let mut all = HashMap::from([("connection", HashMap::from([("id", Value::from(n.name.as_str())), ("type", WIRELESS.into())])), (WIRELESS, HashMap::from([("ssid", Value::from(n.ssid.clone()))]))]);
    let key = match n.lock {
        Lock::Open | Lock::Other => return all,
        Lock::Enhanced => "owe",
        Lock::Wpa3 => "sae",
        Lock::Wpa | Lock::Wpa2 => "wpa-psk",
    };
    let mut lock = HashMap::from([("key-mgmt", Value::from(key))]);
    if n.lock.needs_password() {
        lock.insert("psk", password.into());
    }
    all.insert(SECURITY, lock);
    all
}
/// Menunggu sampai tersambung atau gagal.
pub(super) fn settled(card: &str, active: &str) -> bool {
    let (start, mut asked) = (Instant::now(), 0);
    while start.elapsed() < Duration::from_secs(30) {
        sleep(Duration::from_millis(250));
        let number = |path: &str, face: &str| bus::prop(System, NM, path, face, "State").and_then(|v| bus::number(&v)).map(|n| n as u32);
        match number(active, ACTIVE) {
            Some(2) => return true,
            // Sudah dibuang atau sedang ditutup.
            None | Some(3 | 4) => return false,
            Some(_) => {}
        }
        // Kata sandinya ditanyakan lagi, yang berarti tadi salah.
        asked = if number(card, DEVICE) == Some(60) { asked + 1 } else { 0 };
        if asked >= 6 {
            break;
        }
    }
    bus::send(System, NM, NM_PATH, NM, "DeactivateConnection", &ObjectPath::try_from(active).unwrap_or_default());
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kunci_dari_penandanya() {
        assert_eq!([lock_of(0, 0, 0), lock_of(1, 0, 0), lock_of(1, 0x108, 0), lock_of(1, 0x108, 0x188), lock_of(1, 0, 0x588), lock_of(1, 0, 0x488), lock_of(0, 0, 0x888), lock_of(1, 0, 0x288)], [Lock::Open, Lock::Other, Lock::Wpa, Lock::Wpa2, Lock::Wpa2, Lock::Wpa3, Lock::Enhanced, Lock::Other]);
    }

    #[test]
    fn satu_nama_diwakili_yang_terkuat() {
        let point = |name: &str, signal: u8| -> HashMap<String, Props> {
            let p = [("Ssid", Value::from(name.as_bytes().to_vec())), ("Strength", signal.into()), ("Flags", 1u32.into()), ("WpaFlags", 0u32.into()), ("RsnFlags", 0x188u32.into())];
            HashMap::from([(POINT.to_owned(), p.into_iter().map(|(k, v)| (k.to_owned(), v.try_into_owned().unwrap())).collect())])
        };
        let at = |n: u32| OwnedObjectPath::try_from(format!("/org/freedesktop/NetworkManager/AccessPoint/{n}")).unwrap();
        let card: Props = [("ActiveAccessPoint".to_owned(), Value::from(ObjectPath::try_from(at(2).as_str()).unwrap()).try_to_owned().unwrap())].into();
        let all: Objects = [(at(1), point("Rumah", 90)), (at(2), point("Rumah", 40)), (at(3), point("Kafe", 55)), (at(4), point("", 99)), (at(9), HashMap::from([(CARD.to_owned(), card)]))].into();
        let found = near(&all, &[(b"Kafe".to_vec(), "/p/1".into())]);
        assert_eq!(found.iter().map(|n| (n.name.as_str(), n.signal, n.connected, n.known(), n.lock)).collect::<Vec<_>>(), [("Rumah", 40, true, false, Lock::Wpa2), ("Kafe", 55, false, true, Lock::Wpa2)]);
    }

    #[test]
    fn setelan_jaringan_baru() {
        let n = Network { name: "Kafe".into(), ssid: b"Kafe".to_vec(), lock: Lock::Wpa3, ..Default::default() };
        let s = fresh(&n, "rahasia123");
        assert_eq!((&s[SECURITY]["key-mgmt"], &s[SECURITY]["psk"]), (&Value::from("sae"), &Value::from("rahasia123")));
        assert!(!fresh(&Network { lock: Lock::Open, ..n }, "").contains_key(SECURITY));
    }
}
