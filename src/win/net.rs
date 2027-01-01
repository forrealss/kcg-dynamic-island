//! Keadaan jaringan untuk ikon sistem: nama, kekuatan sinyal, dan kecepatannya.
use crate::news::Link;
use std::time::{Duration, Instant};
use windows::{
    Devices::Radios::{Radio, RadioKind},
    Foundation::TypedEventHandler,
    Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation, NetworkStatusChangedEventHandler},
    Win32::{
        NetworkManagement::IpHelper::{GetBestInterface, GetIfEntry2, MIB_IF_ROW2},
        System::Com::{COINIT_MULTITHREADED, CoInitializeEx},
    },
    core::Result,
};

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Net {
    pub online: bool,
    pub name: String,
    pub wifi: bool,
    /// Kekuatan sinyal Wi-Fi 0 sampai 5; None bila bukan Wi-Fi.
    pub bars: Option<u8>,
}

/// Dipanggil dari thread yang COM-nya sudah disiapkan.
pub fn read() -> Net {
    let read = || -> Result<Net> {
        let p = NetworkInformation::GetInternetConnectionProfile()?;
        Ok(Net {
            online: p.GetNetworkConnectivityLevel()? == NetworkConnectivityLevel::InternetAccess,
            name: p.ProfileName()?.to_string_lossy(),
            wifi: p.IsWlanConnectionProfile()?,
            bars: p.GetSignalBars().and_then(|b| b.Value()).ok(),
        })
    };
    read().unwrap_or_default()
}

/// Memanggil `changed` di lingkaran utama setiap jaringan, Wi-Fi, atau Bluetooth berubah. Threadnya hidup selama HanzDeck berjalan.
pub fn watch(link: Link, changed: fn(&mut crate::app::App, Net)) {
    let _ = std::thread::Builder::new().stack_size(256 * 1024).spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let (to, from) = std::sync::mpsc::channel::<()>();
        let poke = to.clone();
        let _ = NetworkInformation::NetworkStatusChanged(&NetworkStatusChangedEventHandler::new(move |_| {
            let _ = poke.send(());
            Ok(())
        }));
        let radios: Vec<Radio> = Radio::GetRadiosAsync().and_then(|a| a.join()).map(|v| v.into_iter().collect()).unwrap_or_default();
        for r in radios.iter().filter(|r| r.Kind().is_ok_and(|k| matches!(k, RadioKind::WiFi | RadioKind::Bluetooth))) {
            let poke = to.clone();
            let _ = r.StateChanged(&TypedEventHandler::new(move |_, _| {
                let _ = poke.send(());
                Ok(())
            }));
        }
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
pub struct Speed(Option<(u32, u64, u64, Instant)>);

impl Speed {
    /// Byte per detik yang diterima dan dikirim sejak pemanggilan sebelumnya.
    pub fn sample(&mut self) -> Option<(f64, f64)> {
        let (mut card, mut row) = (0, MIB_IF_ROW2::default());
        unsafe {
            if GetBestInterface(u32::from_ne_bytes([8, 8, 8, 8]), &mut card) != 0 {
                self.0 = None;
                return None;
            }
            row.InterfaceIndex = card;
            if GetIfEntry2(&mut row).is_err() {
                self.0 = None;
                return None;
            }
        }
        let (now, before) = (Instant::now(), self.0);
        let fresh = Some((card, row.InOctets, row.OutOctets, now));
        let Some((_, down, up, at)) = before.filter(|b| b.0 == card) else {
            self.0 = fresh;
            return None;
        };
        let seconds = now.duration_since(at).as_secs_f64();
        if seconds <= 0.2 {
            return None;
        }
        self.0 = fresh;
        Some((row.InOctets.saturating_sub(down) as f64 / seconds, row.OutOctets.saturating_sub(up) as f64 / seconds))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "membaca jaringan laptop ini; namanya tidak dicetak"]
    fn jaringan_terbaca() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let n = read();
        println!("tersambung {}, wifi {}, sinyal {:?}", n.online, n.wifi, n.bars);
        let mut s = Speed::default();
        s.sample();
        std::thread::sleep(Duration::from_millis(600));
        println!("kecepatan {:?}", s.sample());
    }
}
