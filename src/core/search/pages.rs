//! Halaman Pengaturan sistem yang paling sering dicari.
use super::score;
use crate::lang::t;

pub struct SettingsPage {
    pub name: &'static str,
    /// Bagian setelah "ms-settings:".
    pub address: &'static str,
    pub icon: &'static str,
    /// Kata lain yang mungkin diketik, dalam bahasa Inggris dan Indonesia.
    also: &'static str,
    /// Halamannya juga ada di Linux, di macOS, atau di keduanya.
    other: u8,
}
const LINUX: u8 = 1;
const MAC: u8 = 2;
const BOTH: u8 = LINUX | MAC;

const fn page(name: &'static str, address: &'static str, icon: &'static str, also: &'static str, other: u8) -> SettingsPage {
    SettingsPage { name, address, icon, also, other }
}
#[rustfmt::skip]
const ALL: [SettingsPage; 28] = [
    page("Bluetooth", "bluetooth", "\u{E702}", "perangkat|devices", BOTH),
    page("Wi-Fi", "network-wifi", "\u{E701}", "wifi|internet", BOTH),
    page("Jaringan dan internet", "network-status", "\u{E774}", "network|ethernet|proxy", BOTH),
    page("VPN", "network-vpn", "\u{E72E}", "", MAC),
    page("Hotspot", "network-mobilehotspot", "\u{E701}", "tethering", 0),
    page("Layar", "display", "\u{E7F4}", "display|resolution|resolusi|brightness|kecerahan|scale|monitor", BOTH),
    page("Cahaya malam", "nightlight", "\u{E708}", "night light", BOTH),
    page("Suara", "sound", "\u{E995}", "sound|volume|speaker|audio", BOTH),
    page("Notifikasi", "notifications", "\u{E91C}", "notifications|do not disturb|jangan ganggu", BOTH),
    page("Daya dan baterai", "powersleep", "\u{E83F}", "power|sleep|battery|baterai|tidur", BOTH),
    page("Penyimpanan", "storagesense", "\u{E8B7}", "storage|disk", MAC),
    page("Aplikasi terpasang", "appsfeatures", "\u{E71D}", "uninstall|copot|hapus aplikasi|apps|installed apps|add or remove programs", 0),
    page("Aplikasi bawaan", "defaultapps", "\u{E71D}", "default apps|default browser", 0),
    page("Aplikasi saat masuk", "startupapps", "\u{E7E8}", "startup apps|autostart", MAC),
    page("Wallpaper", "personalization-background", "\u{E91B}", "background|latar belakang|personalization", BOTH),
    page("Warna", "personalization-colors", "\u{E790}", "colors|dark mode|mode gelap|theme|tema", MAC),
    page("Layar kunci", "lockscreen", "\u{E72E}", "lock screen", MAC),
    page("Taskbar", "taskbar", "\u{E700}", "", 0),
    page("Mouse", "mousetouchpad", "\u{E7C9}", "mouse|touchpad|cursor|kursor", MAC),
    page("Keyboard", "typing", "\u{E765}", "keyboard|typing|papan ketik", MAC),
    page("Printer", "printers", "\u{E8A5}", "printer|scanner|pemindai", MAC),
    page("Bahasa dan wilayah", "regionlanguage", "\u{E774}", "language|region|bahasa", BOTH),
    page("Tanggal dan waktu", "dateandtime", "\u{E916}", "date|time|jam|timezone|zona waktu", BOTH),
    page("Akun", "yourinfo", "\u{E77B}", "account|profile|profil", MAC),
    page("Pembaruan Windows", "windowsupdate", "\u{E72C}", "windows update|update", MAC),
    page("Izin kamera", "privacy-webcam", "\u{E722}", "camera|webcam|privacy|privasi", MAC),
    page("Izin mikrofon", "privacy-microphone", "\u{E72E}", "microphone|mic", MAC),
    page("Tentang komputer ini", "about", "\u{E946}", "about|specs|spesifikasi|pc name", MAC),
];

impl SettingsPage {
    /// 0 bila tidak cocok. Nama lain dihitung sedikit lebih rendah daripada namanya sendiri.
    pub fn score(&self, query: &str) -> i32 {
        let also = self.also.split('|').filter(|a| !a.is_empty()).map(|a| score(a, query) - 30).max().unwrap_or(0);
        score(&t(self.name), query).max(also)
    }
}
/// Yang ada di sistem ini.
pub fn all() -> impl Iterator<Item = &'static SettingsPage> {
    let here = if cfg!(target_os = "macos") { MAC } else { LINUX };
    ALL.iter().filter(move |p| cfg!(windows) || p.other & here != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dicari_dari_namanya_atau_kata_lain() {
        let best = |query: &str| all().map(|p| (p.score(query), p.address)).max_by_key(|p| p.0).unwrap();
        assert_eq!(best("bluetooth"), (1000, "bluetooth"));
        assert_eq!(best("resolusi"), (970, "display"));
        assert_eq!(best("latar belakang"), (970, "personalization-background"));
        assert!(best("entah apa").0 <= 0);
    }

    #[test]
    fn setiap_halaman_punya_terjemahan() {
        let english: std::collections::HashMap<String, String> = serde_json::from_str(include_str!("../../../aset/bahasa/en.json")).unwrap();
        for p in &ALL {
            assert!(english.contains_key(p.name) || ["VPN", "Wi-Fi", "Bluetooth"].contains(&p.name), "{}", p.name);
        }
    }
}
