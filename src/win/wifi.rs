//! Jaringan Wi-Fi di sekitar. Semua panggilannya bisa lama, jadi dijalankan di thread latar.
use std::{
    thread::sleep,
    time::{Duration, Instant},
};
use windows::{
    Win32::{Foundation::HANDLE, NetworkManagement::WiFi::*},
    core::{GUID, HSTRING, PCWSTR},
};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Lock {
    #[default]
    Open,
    Enhanced,
    Wpa,
    Wpa2,
    Wpa3,
    /// Masuknya memakai akun, bukan satu kata sandi.
    Other,
}
impl Lock {
    pub fn needs_password(self) -> bool {
        matches!(self, Lock::Wpa | Lock::Wpa2 | Lock::Wpa3)
    }
    pub fn free(self) -> bool {
        matches!(self, Lock::Open | Lock::Enhanced)
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Network {
    pub name: String,
    /// 0 sampai 100.
    pub signal: u32,
    pub lock: Lock,
    pub connected: bool,
    /// Nama profil yang tersimpan di Windows; kosong bila belum pernah dipakai.
    pub profile: String,
    pub ssid: Vec<u8>,
    /// Router lama yang masih memakai TKIP.
    pub old: bool,
}
impl Network {
    pub fn known(&self) -> bool {
        !self.profile.is_empty()
    }
    pub fn bars(&self) -> u32 {
        (self.signal / 25).min(3)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Access {
    Ready,
    NoPermission,
    NoDevice,
}

pub fn is_password(text: &str) -> bool {
    (8..=63).contains(&text.len()) || text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}
/// Profil yang diserahkan ke Windows untuk jaringan yang belum pernah dipakai.
fn profile(name: &str, ssid: &[u8], lock: Lock, password: &str, old: bool) -> String {
    let (auth, cipher) = match lock {
        Lock::Enhanced => ("OWE", "AES"),
        Lock::Wpa => ("WPAPSK", if old { "TKIP" } else { "AES" }),
        Lock::Wpa2 => ("WPA2PSK", if old { "TKIP" } else { "AES" }),
        Lock::Wpa3 => ("WPA3SAE", "AES"),
        _ => ("open", "none"),
    };
    let hex: String = ssid.iter().map(|b| format!("{b:02X}")).collect();
    // 64 angka heksadesimal adalah kunci jadinya, bukan kata sandi.
    let kind = if password.len() == 64 { "networkKey" } else { "passPhrase" };
    let key = if lock.needs_password() { format!("<sharedKey><keyType>{kind}</keyType><protected>false</protected><keyMaterial>{}</keyMaterial></sharedKey>", escape(password)) } else { String::new() };
    format!(
        "<?xml version=\"1.0\"?><WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\"><name>{}</name><SSIDConfig><SSID><hex>{hex}</hex></SSID></SSIDConfig><connectionType>ESS</connectionType><connectionMode>auto</connectionMode><MSM><security><authEncryption><authentication>{auth}</authentication><encryption>{cipher}</encryption><useOneX>false</useOneX></authEncryption>{key}</security></MSM></WLANProfile>",
        escape(name)
    )
}

struct Session(HANDLE, GUID);
impl Session {
    fn open() -> Option<Session> {
        unsafe {
            let (mut version, mut handle, mut list) = (0, HANDLE::default(), std::ptr::null_mut());
            if WlanOpenHandle(2, None, &mut version, &mut handle) != 0 {
                return None;
            }
            let mut s = Session(handle, GUID::zeroed());
            if WlanEnumInterfaces(handle, None, &mut list) != 0 || list.is_null() {
                return None;
            }
            let found = (*list).dwNumberOfItems > 0;
            s.1 = (*list).InterfaceInfo[0].InterfaceGuid;
            WlanFreeMemory(list.cast());
            found.then_some(s)
        }
    }
    /// Keadaan sambungannya: 1 berarti tersambung, 4 terputus; beserta nama profilnya.
    fn current(&self) -> (i32, String) {
        unsafe {
            let (mut size, mut data) = (0, std::ptr::null_mut());
            if WlanQueryInterface(self.0, &self.1, wlan_intf_opcode_current_connection, None, &mut size, &mut data, None) != 0 {
                return (4, String::new());
            }
            let now = &*data.cast::<WLAN_CONNECTION_ATTRIBUTES>();
            let out = (now.isState.0, text(&now.strProfileName));
            WlanFreeMemory(data);
            out
        }
    }
    fn wait(&self, profile: &str) -> bool {
        let (start, mut idle) = (Instant::now(), None::<Instant>);
        while start.elapsed() < Duration::from_secs(20) {
            sleep(Duration::from_millis(250));
            let (state, name) = self.current();
            if state == 1 && name == profile {
                return true;
            }
            if state == 1 && start.elapsed() > Duration::from_millis(2500) {
                // Kembali ke jaringan sebelumnya.
                return false;
            }
            if matches!(state, 1 | 4) {
                if idle.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(4) {
                    return false;
                }
            } else {
                idle = None;
            }
        }
        false
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        unsafe { WlanCloseHandle(self.0, None) };
    }
}

fn text(wide: &[u16]) -> String {
    String::from_utf16_lossy(wide.split(|c| *c == 0).next().unwrap_or_default())
}

pub fn read() -> (Access, Vec<Network>) {
    let Some(s) = Session::open() else { return (Access::NoDevice, vec![]) };
    let mut all: Vec<Network> = vec![];
    unsafe {
        let mut list = std::ptr::null_mut();
        // Sejak Windows 11 24H2, daftarnya hanya diberikan bila izin lokasi menyala.
        match WlanGetAvailableNetworkList(s.0, &s.1, 0, None, &mut list) {
            0 if !list.is_null() => {}
            5 => return (Access::NoPermission, all),
            _ => return (Access::Ready, all),
        }
        for n in std::slice::from_raw_parts((&raw const (*list).Network).cast::<WLAN_AVAILABLE_NETWORK>(), (*list).dwNumberOfItems as usize) {
            let ssid = n.dot11Ssid.ucSSID[..(n.dot11Ssid.uSSIDLength as usize).min(32)].to_vec();
            let lock = match n.dot11DefaultAuthAlgorithm.0 {
                _ if !n.bSecurityEnabled.as_bool() => Lock::Open,
                4 => Lock::Wpa,
                7 => Lock::Wpa2,
                9 => Lock::Wpa3,
                10 => Lock::Enhanced,
                _ => Lock::Other,
            };
            let profile = if n.dwFlags & 2 != 0 { text(&n.strProfileName) } else { String::new() };
            let new = Network { name: String::from_utf8_lossy(&ssid).into_owned(), signal: n.wlanSignalQuality, lock, connected: n.dwFlags & 1 != 0, profile, ssid, old: n.dot11DefaultCipherAlgorithm.0 == 2 };
            if new.name.trim().is_empty() {
                continue;
            }
            // Satu nama bisa muncul dua kali: sekali sebagai profil tersimpan, sekali sebagai jaringan biasa.
            match all.iter_mut().find(|a| a.name == new.name) {
                Some(a) => {
                    let signal = a.signal.max(new.signal);
                    if (new.connected, new.known()) > (a.connected, a.known()) {
                        *a = new;
                    }
                    a.signal = signal;
                }
                None => all.push(new),
            }
        }
        WlanFreeMemory(list.cast());
    }
    (Access::Ready, all)
}
/// Meminta pencarian baru; hasilnya menyusul beberapa detik kemudian lewat `read`.
pub fn scan() {
    if let Some(s) = Session::open() {
        unsafe { WlanScan(s.0, &s.1, None, None, None) };
    }
}
pub fn disconnect() {
    if let Some(s) = Session::open() {
        unsafe { WlanDisconnect(s.0, &s.1, None) };
    }
}
/// Benar setelah benar-benar tersambung. Kata sandi yang salah tidak disimpan, supaya Windows tidak terus mencobanya.
pub fn connect(n: &Network, password: &str) -> bool {
    let Some(s) = Session::open() else { return false };
    let name = if n.known() { &n.profile } else { &n.name };
    let wide = HSTRING::from(name);
    unsafe {
        if !n.known() || !password.is_empty() {
            let (xml, mut why) = (HSTRING::from(profile(name, &n.ssid, n.lock, password, n.old)), 0);
            let mut error = WlanSetProfile(s.0, &s.1, 0, &xml, PCWSTR::null(), true, None, &mut why);
            if error == 5 {
                // Hanya untuk pengguna ini.
                error = WlanSetProfile(s.0, &s.1, 2, &xml, PCWSTR::null(), true, None, &mut why);
            }
            if error != 0 {
                return false;
            }
        }
        let how = WLAN_CONNECTION_PARAMETERS { wlanConnectionMode: wlan_connection_mode_profile, strProfile: PCWSTR(wide.as_ptr()), dot11BssType: dot11_BSS_type_infrastructure, ..Default::default() };
        let ok = WlanConnect(s.0, &s.1, &how, None) == 0 && s.wait(name);
        if !ok && !n.known() {
            WlanDeleteProfile(s.0, &s.1, &wide, None);
        }
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profil_jaringan_baru() {
        let p = profile("Kafe & Kopi", b"Kafe", Lock::Wpa2, "rahasia<1>", false);
        assert!(p.contains("<name>Kafe &amp; Kopi</name>") && p.contains("<hex>4B616665</hex>") && p.contains("WPA2PSK</authentication><encryption>AES") && p.contains("<keyType>passPhrase</keyType>") && p.contains("rahasia&lt;1&gt;"));
        assert!(!profile("x", b"x", Lock::Open, "", false).contains("sharedKey"));
        assert!(profile("x", b"x", Lock::Wpa, &"a".repeat(64), true).contains("networkKey") && is_password(&"a".repeat(64)) && !is_password(&"z".repeat(64)));
        assert!(!is_password("pendek") && is_password("delapan8"));
    }
}
