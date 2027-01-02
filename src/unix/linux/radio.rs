//! Sakelar Wi-Fi, Bluetooth, dan hotspot.
use super::{
    bluetooth,
    bus::{self, Look, System},
    net::{self, NM, NM_PATH, WIRELESS},
    night,
    system::text,
    wifi,
};
use crate::{
    news::{Link, News},
    win::program::random,
};
pub use crate::shared::radio::*;
use std::{
    collections::HashMap,
    fs,
    io::Write,
    thread::{sleep, spawn},
    time::Duration,
};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, Value};

/// Membaca keadaannya, setelah mengubah salah satunya bila diminta.
pub fn run(link: Link, change: Option<Change>) {
    spawn(move || {
        if cfg!(test) {
            return;
        }
        let turned = change.map(|c| (c, turn(c)));
        let now = net::read();
        link.send(News::Radios { wifi: wifi_on(), bluetooth: bluetooth_on(), network: if now.wifi { now.name } else { String::new() }, hotspot: hotspot(), night: night::on(), turned });
    });
}
/// Benar bila perangkatnya benar-benar berubah.
fn turn(c: Change) -> bool {
    match c {
        Change::Wifi(on) => set_wifi(on),
        Change::Bluetooth(on) => set_bluetooth(on),
        Change::Airplane { wifi, bluetooth } => {
            let done = wifi.is_none_or(set_wifi);
            bluetooth.is_none_or(set_bluetooth) && done
        }
        Change::Hotspot(on) => share(on).unwrap_or(false),
        Change::Night(on) => night::set(on),
    }
}
/// Menunggu perangkatnya menyusul; salah bila tidak berubah juga.
fn soon(seconds: u32, done: impl Fn() -> bool) -> bool {
    (0..seconds * 5).any(|i| {
        if i > 0 {
            sleep(Duration::from_millis(200));
        }
        done()
    })
}

fn wifi_on() -> Option<bool> {
    if !net::has_wifi() {
        return blocked(WLAN).map(|b| !b);
    }
    if !net::managed() {
        return Some(blocked(WLAN) != Some(true));
    }
    bus::prop(System, NM, NM_PATH, NM, "WirelessEnabled").and_then(|v| bus::yes(&v))
}
fn set_wifi(on: bool) -> bool {
    if on {
        block(1, false);
    }
    let sent = if net::managed() { bus::set_prop(System, NM, NM_PATH, NM, "WirelessEnabled", Value::from(on)) } else { block(1, !on) };
    sent && soon(4, || wifi_on() == Some(on))
}
fn bluetooth_on() -> Option<bool> {
    // Sebagian laptop mencabut pemancarnya sama sekali selama sakelarnya dimatikan.
    bluetooth::adapter().map(|a| a.1).or_else(|| blocked(BLUETOOTH).filter(|b| *b).map(|_| false))
}
fn set_bluetooth(on: bool) -> bool {
    if on {
        block(2, false);
    }
    soon(3, || bluetooth::adapter().is_some()) && bluetooth::adapter().is_some_and(|a| bluetooth::power(&a.0, on)) && soon(4, || bluetooth::adapter().is_some_and(|a| a.1 == on))
}

// ---------------------------------------------------------------- sakelar milik kernel

const WLAN: &str = "wlan";
const BLUETOOTH: &str = "bluetooth";

/// Semua radio jenis ini sedang dimatikan; None bila tidak ada radionya.
fn blocked(kind: &str) -> Option<bool> {
    let on = |d: &std::path::Path, what: &str| text(d.join(what)).as_deref() == Some("1");
    let own = fs::read_dir("/sys/class/rfkill").into_iter().flatten().flatten().map(|d| d.path()).filter(|d| text(d.join("type")).as_deref() == Some(kind));
    own.map(|d| on(&d, "soft") || on(&d, "hard")).reduce(|a, b| a && b)
}
/// Mengubah semua radio jenis ini: 1 Wi-Fi, 2 Bluetooth.
fn block(kind: u8, on: bool) -> bool {
    // Nomor radionya, jenisnya, perintah 3 untuk semua yang sejenis, lalu keadaannya.
    let event = [0, 0, 0, 0, kind, 3, u8::from(on), 0];
    fs::OpenOptions::new().write(true).open("/dev/rfkill").and_then(|mut f| f.write_all(&event)).is_ok()
}

// ---------------------------------------------------------------- hotspot

const HOTSPOT: &str = "KCG Notch Hotspot";

/// Kartu Wi-Fi yang bisa menjadi pemancar, dan apakah sedang memancar.
fn emitter() -> Option<(String, bool)> {
    let all = wifi::objects();
    let able = wifi::cards(&all).into_iter().filter(|c| c.1.number("WirelessCapabilities").unwrap_or(0.0) as u32 & 0x40 != 0);
    able.map(|(path, p)| (path, p.number("Mode") == Some(3.0))).max_by_key(|c| c.1)
}
/// None bila komputer ini tidak bisa membagikan internetnya.
fn hotspot() -> Option<bool> {
    emitter().map(|e| e.1)
}
fn share(on: bool) -> Option<bool> {
    let (card, now) = emitter()?;
    if !on {
        return Some(!now || bus::send(System, NM, &card, "org.freedesktop.NetworkManager.Device", "Disconnect", &()));
    }
    let (path, any) = (ObjectPath::try_from(card.as_str()).ok()?, ObjectPath::try_from("/").ok()?);
    // Yang pernah dibuat pengguna dipakai lagi, supaya nama dan kata sandinya tidak berganti.
    let own = wifi::profiles().into_iter().filter(|p| p.1.get(WIRELESS).is_some_and(|w| w.text("mode") == "ap"));
    let active: OwnedObjectPath = match own.max_by_key(|p| p.1.get("connection").is_some_and(|c| c.text("id") == HOTSPOT)) {
        Some((profile, _)) => bus::ask(System, NM, NM_PATH, NM, "ActivateConnection", &(ObjectPath::try_from(profile).ok()?, &path, &any))?,
        None => bus::ask::<(OwnedObjectPath, OwnedObjectPath), _>(System, NM, NM_PATH, NM, "AddAndActivateConnection", &(emitting()?, &path, &any))?.1,
    };
    Some(wifi::settled(&card, &active))
}
/// Setelan pemancar baru. Kata sandinya acak, dan terlihat di pengaturan jaringan desktopnya.
fn emitting() -> Option<HashMap<&'static str, HashMap<&'static str, Value<'static>>>> {
    const LETTERS: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut n = [0u8; 10];
    random(&mut n).ok()?;
    let password: String = n.iter().map(|b| LETTERS[*b as usize % LETTERS.len()] as char).collect();
    let name = text("/proc/sys/kernel/hostname").filter(|n| !n.is_empty() && n.len() <= 32).unwrap_or_else(|| "KCG Notch".into());
    let words = |all: &[&'static str]| Value::from(all.iter().map(|w| (*w).to_owned()).collect::<Vec<String>>());
    Some(HashMap::from([
        ("connection", HashMap::from([("id", Value::from(HOTSPOT)), ("type", WIRELESS.into()), ("autoconnect", false.into())])),
        (WIRELESS, HashMap::from([("ssid", Value::from(name.into_bytes())), ("mode", "ap".into())])),
        ("802-11-wireless-security", HashMap::from([("key-mgmt", Value::from("wpa-psk")), ("psk", password.into()), ("proto", words(&["rsn"])), ("pairwise", words(&["ccmp"])), ("group", words(&["ccmp"]))])),
        ("ipv4", HashMap::from([("method", Value::from("shared"))])),
        ("ipv6", HashMap::from([("method", Value::from("ignore"))])),
    ]))
}

// ---------------------------------------------------------------- kabar

/// Kabar setiap jaringannya tersambung, terputus, atau berganti.
pub fn watch(link: Link) {
    spawn(move || {
        let from = net::changes();
        let now = || Some(net::read()).filter(|n| n.online).map(|n| Network { wifi: n.wifi, name: n.name });
        let mut last = now();
        while from.recv().is_ok() {
            // Selagi berpindah jaringan datang beberapa kabar sekaligus.
            sleep(Duration::from_millis(1200));
            while from.try_recv().is_ok() {}
            let new = now();
            if new != last {
                link.send(News::Network(new.clone()));
                last = new;
            }
        }
    });
}
