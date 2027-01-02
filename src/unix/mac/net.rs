//! Keadaan jaringan untuk ikon sistem: nama, kekuatan sinyal, dan kecepatannya.
use super::{
    cfkit::{dict, text},
    radio, wifi,
};
use crate::news::Link;
pub use crate::shared::net::*;
use dispatch2::DispatchQueue;
use objc2::rc::autoreleasepool;
use objc2_core_foundation::{CFArray, CFDictionary, CFRetained, CFString};
use objc2_system_configuration::SCDynamicStore;
use std::{
    ffi::{CString, c_void},
    ptr::{NonNull, null_mut},
    sync::{
        Mutex, Once,
        mpsc::{Receiver, Sender, channel},
    },
    time::{Duration, Instant},
};

/// Catatan di daftar keadaan jaringan milik macOS.
fn note(key: &str) -> Option<CFRetained<CFDictionary>> {
    SCDynamicStore::value(None, &CFString::from_str(key))?.downcast().ok()
}
/// Kartu yang sedang dipakai ke internet, misalnya "en0", dan nomor layanannya; None bila terputus.
fn primary() -> Option<(String, String)> {
    ["IPv4", "IPv6"].iter().find_map(|v| {
        let now = note(&format!("State:/Network/Global/{v}"))?;
        Some((text(dict(&now), "PrimaryInterface")?, text(dict(&now), "PrimaryService").unwrap_or_default()))
    })
}
fn tunnel(card: &str) -> bool {
    ["utun", "ipsec", "ppp", "tun", "tap"].iter().any(|t| card.starts_with(t))
}
/// Kekuatan sinyal 0 sampai 5 dari persennya.
fn bars(signal: u32) -> u8 {
    signal.min(100).div_ceil(20) as u8
}

pub fn read() -> Net {
    if cfg!(test) {
        return Net::default();
    }
    autoreleasepool(|_| {
        let Some((card, service)) = primary() else { return Net::default() };
        // Di balik VPN, tetap Wi-Fi yang mengantarkannya.
        if let Some(w) = wifi::joined().filter(|w| w.card == card || tunnel(&card)) {
            return Net { online: true, name: w.name, wifi: true, bars: Some(bars(w.signal)) };
        }
        // Nama yang tampil di Pengaturan Sistem, misalnya "USB 10/100/1000 LAN".
        let named = note(&format!("Setup:/Network/Service/{service}")).and_then(|s| text(dict(&s), "UserDefinedName"));
        let name = named.unwrap_or_else(|| if tunnel(&card) { "VPN" } else { "Ethernet" }.into());
        Net { online: true, name, wifi: false, bars: None }
    })
}

/// Yang menunggu kabar perubahan jaringan. Langganan ke sistemnya hanya satu, dipakai bersama.
static EARS: Mutex<Vec<Sender<()>>> = Mutex::new(vec![]);

/// Membangunkan semua yang menunggu.
pub(super) fn poke() {
    if let Ok(ears) = EARS.lock() {
        for e in ears.iter() {
            let _ = e.send(());
        }
    }
}
/// Dipanggil sistemnya dari thread lain.
unsafe extern "C-unwind" fn heard(_: NonNull<SCDynamicStore>, _: NonNull<CFArray>, _: *mut c_void) {
    poke();
}
/// Kabar setiap kali jaringannya tersambung, terputus, berganti, atau Wi-Fi-nya dinyalakan dan dimatikan.
pub(super) fn changes() -> Receiver<()> {
    static ONCE: Once = Once::new();
    let (to, from) = channel();
    if let Ok(mut ears) = EARS.lock() {
        ears.push(to);
    }
    ONCE.call_once(|| unsafe {
        let Some(store) = SCDynamicStore::new(None, &CFString::from_str("KCG Notch"), Some(heard), null_mut()) else { return };
        let of = |all: &[&str]| {
            let all: Vec<_> = all.iter().map(|k| CFString::from_str(k)).collect();
            CFArray::from_retained_objects(&all)
        };
        let (keys, patterns) = (of(&["State:/Network/Global/IPv4", "State:/Network/Global/IPv6"]), of(&["State:/Network/Interface/[^/]+/(Link|AirPort)"]));
        let queue = DispatchQueue::new("kcgnotch.jaringan", None);
        store.set_notification_keys(Some(keys.as_opaque()), Some(patterns.as_opaque()));
        store.set_dispatch_queue(Some(&queue));
        // Langganannya berakhir bila dibuang, padahal dibutuhkan selama KCG Notch berjalan.
        std::mem::forget((store, queue));
    });
    from
}

/// Memanggil `changed` di lingkaran utama setiap jaringan, Wi-Fi, atau Bluetooth berubah. Dipanggil dari thread utama.
pub fn watch(link: Link, changed: fn(&mut crate::app::App, Net)) {
    if cfg!(test) {
        return;
    }
    radio::follow();
    std::thread::spawn(move || {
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

/// Byte yang pernah diterima dan dikirim kartu ini.
fn counted(card: &str) -> Option<(u64, u64)> {
    let index = unsafe { libc::if_nametoindex(CString::new(card).ok()?.as_ptr()) };
    let (mut what, mut size) = ([libc::CTL_NET, libc::PF_ROUTE, 0, 0, libc::NET_RT_IFLIST2, index as i32], 0);
    if index == 0 || unsafe { libc::sysctl(what.as_mut_ptr(), 6, null_mut(), &mut size, null_mut(), 0) } != 0 {
        return None;
    }
    // Daftarnya bisa bertambah di antara dua panggilan.
    size += 1024;
    let mut room = vec![0u8; size];
    let ok = unsafe { libc::sysctl(what.as_mut_ptr(), 6, room.as_mut_ptr().cast(), &mut size, null_mut(), 0) } == 0;
    bytes(room.get(..size).filter(|_| ok)?, index as u16)
}
/// Mencari kartu bernomor ini di jawaban NET_RT_IFLIST2. Setiap pesannya diawali panjangnya, lalu jenisnya di byte keempat.
fn bytes(mut room: &[u8], index: u16) -> Option<(u64, u64)> {
    while let [a, b, _, kind, ..] = *room {
        let long = usize::from(u16::from_ne_bytes([a, b]));
        if i32::from(kind) == libc::RTM_IFINFO2 && room.len() >= size_of::<libc::if_msghdr2>() {
            let m = unsafe { room.as_ptr().cast::<libc::if_msghdr2>().read_unaligned() };
            if m.ifm_index == index {
                return Some((m.ifm_data.ifi_ibytes, m.ifm_data.ifi_obytes));
            }
        }
        room = room.get(long.max(4)..)?;
    }
    None
}

/// Penghitung kecepatan kartu jaringan yang sedang dipakai ke internet.
#[derive(Default)]
pub struct Speed(Option<(String, (u64, u64), Instant)>);
impl Speed {
    /// Byte per detik yang diterima dan dikirim sejak pemanggilan sebelumnya.
    pub fn sample(&mut self) -> Option<(f64, f64)> {
        if cfg!(test) {
            return None;
        }
        let Some((card, now)) = autoreleasepool(|_| primary()).and_then(|(card, _)| counted(&card).map(|n| (card, n))) else {
            self.0 = None;
            return None;
        };
        let at = Instant::now();
        let before = self.0.as_ref().filter(|b| b.0 == card).map(|b| (b.1, at.duration_since(b.2).as_secs_f64()));
        if before.is_some_and(|b| b.1 <= 0.2) {
            return None;
        }
        self.0 = Some((card, now, at));
        before.map(|((down, up), seconds)| (now.0.saturating_sub(down) as f64 / seconds, now.1.saturating_sub(up) as f64 / seconds))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn penghitung_kartu_dicari_di_antara_pesan_lain() {
        let message = |kind: i32, index: u16, down: u64, up: u64| {
            let mut m: libc::if_msghdr2 = unsafe { std::mem::zeroed() };
            (m.ifm_msglen, m.ifm_type, m.ifm_index) = (size_of::<libc::if_msghdr2>() as u16 + 8, kind as u8, index);
            (m.ifm_data.ifi_ibytes, m.ifm_data.ifi_obytes) = (down, up);
            let mut all = unsafe { std::slice::from_raw_parts((&raw const m).cast::<u8>(), size_of::<libc::if_msghdr2>()) }.to_vec();
            all.extend([0; 8]);
            all
        };
        let room = [message(libc::RTM_NEWADDR, 4, 1, 1), message(libc::RTM_IFINFO2, 1, 5, 6), message(libc::RTM_IFINFO2, 4, 1 << 40, 7)].concat();
        assert_eq!(bytes(&room, 4), Some((1 << 40, 7)));
        assert_eq!((bytes(&room, 9), bytes(&room[..50], 4), bytes(&[], 1), bytes(&[0; 64], 1)), (None, None, None, None));
    }

    #[test]
    fn kekuatan_sinyal() {
        assert_eq!([0, 1, 20, 55, 81, 100, 130].map(bars), [0, 1, 1, 3, 5, 5, 5]);
        assert!(tunnel("utun3") && !tunnel("en0"));
    }
}
