//! Keadaan jaringan untuk ikon sistem: nama, kekuatan sinyal, dan kecepatannya. Lewat NetworkManager, atau langsung dari kernel bila
//! jaringannya diatur program lain.
use super::{
    bus::{self, Look, Props, System},
    system::text,
    tools,
};
use crate::news::Link;
pub use crate::shared::net::*;
use std::{
    fs,
    path::Path,
    sync::mpsc::{Receiver, Sender, channel},
    thread::spawn,
    time::{Duration, Instant},
};

pub(super) const NM: &str = "org.freedesktop.NetworkManager";
pub(super) const NM_PATH: &str = "/org/freedesktop/NetworkManager";
pub(super) const WIRELESS: &str = "802-11-wireless";
const CARDS: &str = "/sys/class/net";

/// Jaringannya diatur NetworkManager.
pub(super) fn managed() -> bool {
    bus::has(System, NM)
}
/// Komputernya punya kartu Wi-Fi.
pub(super) fn has_wifi() -> bool {
    !cfg!(test) && fs::read_dir(CARDS).into_iter().flatten().flatten().any(|c| is_wifi(&c.file_name().to_string_lossy()))
}
fn is_wifi(card: &str) -> bool {
    let card = Path::new(CARDS).join(card);
    card.join("wireless").exists() || card.join("phy80211").exists()
}

pub fn read() -> Net {
    if cfg!(test) {
        return Net::default();
    }
    if managed() { by_manager().unwrap_or_default() } else { by_kernel() }
}
fn by_manager() -> Option<Net> {
    let main = bus::props(System, NM, NM_PATH, NM)?;
    // 4 berarti internetnya sudah dicoba. Yang tidak pernah dicoba dinilai dari keadaan sambungannya.
    let online = match main.number("Connectivity").unwrap_or(0.0) as u32 {
        0 => main.number("State") == Some(70.0),
        c => c == 4,
    };
    let active = main.text("PrimaryConnection");
    let now = bus::props(System, NM, &active, "org.freedesktop.NetworkManager.Connection.Active").filter(|_| active != "/")?;
    Some(match now.text("Type").as_str() {
        WIRELESS => {
            let point = bus::props(System, NM, &now.text("SpecificObject"), "org.freedesktop.NetworkManager.AccessPoint");
            let name = point.as_ref().map(ssid).filter(|n| !n.is_empty()).unwrap_or_else(|| now.text("Id"));
            Net { online, name, wifi: true, bars: point.and_then(|p| p.number("Strength")).map(bars) }
        }
        "802-3-ethernet" => Net { online, name: "Ethernet".into(), wifi: false, bars: None },
        _ => Net { online, name: now.text("Id"), wifi: false, bars: None },
    })
}
pub(super) fn ssid(point: &Props) -> String {
    String::from_utf8_lossy(&point.get("Ssid").map(|s| bus::raw(s)).unwrap_or_default()).into_owned()
}
/// Persen menjadi 0 sampai 5.
fn bars(percent: f64) -> u8 {
    (percent / 20.0).ceil().clamp(0.0, 5.0) as u8
}
fn by_kernel() -> Net {
    let Some(card) = card() else { return Net::default() };
    if !is_wifi(&card) {
        return Net { online: true, name: if card.starts_with('e') { "Ethernet".into() } else { card }, wifi: false, bars: None };
    }
    let name = tools::read("iw", &["dev", &card, "link"]).and_then(|t| t.lines().find_map(|l| l.trim().strip_prefix("SSID: ").map(str::to_owned)));
    let quality = fs::read_to_string("/proc/net/wireless").ok().and_then(|t| quality(&t, &card));
    Net { online: true, name: name.unwrap_or_else(|| "Wi-Fi".into()), wifi: true, bars: quality.map(bars) }
}
/// Persen kualitas sinyal kartu ini; kernel menghitungnya dari 70.
fn quality(text: &str, card: &str) -> Option<f64> {
    let row = text.lines().find_map(|l| l.trim().strip_prefix(card)?.strip_prefix(':'))?;
    row.split_whitespace().nth(1)?.trim_end_matches('.').parse::<f64>().ok().map(|q| q / 70.0 * 100.0)
}

/// Kartu jaringan yang dipakai ke internet.
fn card() -> Option<String> {
    let four = fs::read_to_string("/proc/net/route").ok().and_then(|t| route(&t));
    four.or_else(|| route_six(&fs::read_to_string("/proc/net/ipv6_route").ok()?))
}
/// Rute bawaan dengan biaya terkecil.
fn route(text: &str) -> Option<String> {
    let rows = text.lines().skip(1).map(|l| l.split_whitespace().collect::<Vec<_>>());
    let usual = rows.filter(|r| r.len() > 7 && r[1] == "00000000" && r[7] == "00000000" && u32::from_str_radix(r[3], 16).is_ok_and(|f| f & 1 != 0));
    usual.min_by_key(|r| r[6].parse::<u32>().unwrap_or(u32::MAX)).map(|r| r[0].to_owned())
}
fn route_six(text: &str) -> Option<String> {
    let rows = text.lines().map(|l| l.split_whitespace().collect::<Vec<_>>());
    let usual = rows.filter(|r| r.len() > 9 && r[1] == "00" && r[0].bytes().all(|b| b == b'0') && r[9] != "lo");
    usual.min_by_key(|r| u32::from_str_radix(r[5], 16).unwrap_or(u32::MAX)).map(|r| r[9].to_owned())
}

/// Kabar setiap kali jaringan, Wi-Fi, atau Bluetooth-nya berubah.
pub(super) fn changes() -> Receiver<()> {
    let (to, from) = channel();
    let me = to.clone();
    let rules = [
        "type='signal',sender='org.freedesktop.NetworkManager',interface='org.freedesktop.DBus.Properties',member='PropertiesChanged',path='/org/freedesktop/NetworkManager'",
        "type='signal',sender='org.bluez',interface='org.freedesktop.DBus.Properties',member='PropertiesChanged',arg0='org.bluez.Adapter1'",
    ];
    bus::listen(System, &rules, move |_| {
        let _ = me.send(());
    });
    if !managed() {
        spawn(move || by_routes(&to));
    }
    from
}
/// Perubahan alamat dan rute, dikabarkan langsung oleh kernel.
fn by_routes(to: &Sender<()>) {
    let groups = libc::RTMGRP_IPV4_IFADDR | libc::RTMGRP_IPV6_IFADDR | libc::RTMGRP_IPV4_ROUTE | libc::RTMGRP_IPV6_ROUTE;
    unsafe {
        let fd = libc::socket(libc::AF_NETLINK, libc::SOCK_RAW | libc::SOCK_CLOEXEC, libc::NETLINK_ROUTE);
        let mut at = std::mem::zeroed::<libc::sockaddr_nl>();
        (at.nl_family, at.nl_groups) = (libc::AF_NETLINK as u16, groups as u32);
        if fd >= 0 && libc::bind(fd, (&raw const at).cast(), size_of_val(&at) as u32) == 0 {
            let mut room = [0u8; 8192];
            while libc::recv(fd, room.as_mut_ptr().cast(), room.len(), 0) > 0 && to.send(()).is_ok() {}
        }
        libc::close(fd);
    }
}

/// Memanggil `changed` di lingkaran utama setiap jaringannya berubah.
pub fn watch(link: Link, changed: fn(&mut crate::app::App, Net)) {
    if cfg!(test) {
        return;
    }
    spawn(move || {
        let from = changes();
        loop {
            let now = read();
            link.run(move |a| changed(a, now));
            if from.recv().is_err() {
                return;
            }
            // Jaringan sering putus-sambung sesaat; tunggu tenang dulu.
            while from.recv_timeout(Duration::from_millis(1500)).is_ok() {}
        }
    });
}

/// Penghitung kecepatan kartu jaringan yang sedang dipakai ke internet.
#[derive(Default)]
pub struct Speed(Option<(String, u64, u64, Instant)>);
impl Speed {
    /// Byte per detik yang diterima dan dikirim sejak pemanggilan sebelumnya.
    pub fn sample(&mut self) -> Option<(f64, f64)> {
        if cfg!(test) {
            return None;
        }
        let Some(card) = card() else {
            self.0 = None;
            return None;
        };
        let count = |what: &str| text(format!("{CARDS}/{card}/statistics/{what}")).and_then(|t| t.parse::<u64>().ok());
        let now = (card.clone(), count("rx_bytes")?, count("tx_bytes")?, Instant::now());
        let Some((_, down, up, at)) = self.0.as_ref().filter(|b| b.0 == card).cloned() else {
            self.0 = Some(now);
            return None;
        };
        let seconds = now.3.duration_since(at).as_secs_f64();
        if seconds <= 0.2 {
            return None;
        }
        let speed = (now.1.saturating_sub(down) as f64 / seconds, now.2.saturating_sub(up) as f64 / seconds);
        self.0 = Some(now);
        Some(speed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kartu_ke_internet() {
        let text = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\nwlan0\t00000000\t0101A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0\neth0\t00000000\t0101A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0\neth0\t0001A8C0\t00000000\t0001\t0\t0\t100\t00FFFFFF\t0\t0\t0\n";
        assert_eq!(route(text).as_deref(), Some("eth0"));
        assert_eq!(route("Iface Destination\n"), None);
        let zero = "0".repeat(32);
        let six = format!("{zero} 00 {zero} 00 fe800000000000000000000000000001 00000400 00000001 00000000 00000003 wlan0\n{zero} 00 {zero} 00 {zero} ffffffff 00000001 00000000 00200200 lo\n");
        assert_eq!(route_six(&six).as_deref(), Some("wlan0"));
    }

    #[test]
    fn kekuatan_sinyal() {
        let text = "Inter-| sta-|   Quality\n face | tus | link level noise\n wlan0: 0000   35.  -75.  -256\n";
        assert_eq!(quality(text, "wlan0"), Some(50.0));
        assert_eq!(quality(text, "wlan1"), None);
        assert_eq!([0.0, 1.0, 50.0, 81.0, 100.0].map(bars), [0, 1, 3, 5, 5]);
    }
}
