//! Wi-Fi dan Bluetooth.
use crate::news::{Link, News};
use windows::{
    Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState},
    Networking::{
        Connectivity::{NetworkInformation, NetworkStatusChangedEventHandler},
        NetworkOperators::{NetworkOperatorTetheringManager, TetheringOperationalState},
    },
    Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx},
    core::Result,
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Change {
    Wifi(bool),
    Bluetooth(bool),
    /// Mematikan atau menyalakan keduanya.
    Both(bool),
    Hotspot(bool),
}

/// Membaca keadaannya, setelah mengubah salah satunya bila diminta.
pub fn run(link: Link, change: Option<Change>) {
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let all: Vec<Radio> = Radio::GetRadiosAsync().and_then(|a| a.join()).map(|v| v.into_iter().collect()).unwrap_or_default();
        let _ = match change {
            Some(Change::Wifi(on)) => set(&all, &[RadioKind::WiFi], on),
            Some(Change::Bluetooth(on)) => set(&all, &[RadioKind::Bluetooth], on),
            Some(Change::Both(on)) => set(&all, &[RadioKind::WiFi, RadioKind::Bluetooth], on),
            Some(Change::Hotspot(on)) => share(on),
            None => Ok(()),
        };
        let state = |kind| all.iter().filter(|r| r.Kind().is_ok_and(|k| k == kind)).filter_map(|r| r.State().ok()).filter(|s| *s != RadioState::Disabled).map(|s| s == RadioState::On).reduce(|a, b| a || b);
        link.send(News::Radios { wifi: state(RadioKind::WiFi), bluetooth: state(RadioKind::Bluetooth), network: network().map(|n| if n.wifi { n.name } else { String::new() }).unwrap_or_default(), hotspot: hotspot() });
    });
}

fn tethering() -> Result<NetworkOperatorTetheringManager> {
    NetworkOperatorTetheringManager::CreateFromConnectionProfile(&NetworkInformation::GetInternetConnectionProfile()?)
}
/// None bila komputer ini tidak bisa membagikan internetnya.
fn hotspot() -> Option<bool> {
    Some(tethering().ok()?.TetheringOperationalState().ok()? == TetheringOperationalState::On)
}
fn share(on: bool) -> Result<()> {
    let m = tethering()?;
    if on { m.StartTetheringAsync()?.join()? } else { m.StopTetheringAsync()?.join()? };
    Ok(())
}

fn set(all: &[Radio], kinds: &[RadioKind], on: bool) -> Result<()> {
    if Radio::RequestAccessAsync()?.join()? != RadioAccessStatus::Allowed {
        return Ok(());
    }
    for r in all.iter().filter(|r| r.Kind().is_ok_and(|k| kinds.contains(&k))) {
        r.SetStateAsync(if on { RadioState::On } else { RadioState::Off })?.join()?;
    }
    Ok(())
}

#[derive(Clone, PartialEq, Debug)]
pub struct Network {
    pub wifi: bool,
    pub name: String,
}

/// Jaringan yang sedang dipakai; galat bila internetnya terputus.
fn network() -> Result<Network> {
    let p = NetworkInformation::GetInternetConnectionProfile()?;
    Ok(Network { wifi: p.IsWlanConnectionProfile()?, name: p.ProfileName()?.to_string_lossy() })
}

/// Kabar setiap jaringannya tersambung, terputus, atau berganti.
pub fn watch(link: Link) {
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let last = std::sync::Mutex::new(network().ok());
        let _ = NetworkInformation::NetworkStatusChanged(&NetworkStatusChangedEventHandler::new(move |_| {
            // Windows mengirim beberapa kabar sekaligus selagi berpindah jaringan.
            std::thread::sleep(std::time::Duration::from_millis(1200));
            let now = network().ok();
            if let Ok(mut last) = last.lock()
                && *last != now
            {
                link.send(News::Network(now.clone()));
                *last = now;
            }
            Ok(())
        }));
        loop {
            std::thread::park();
        }
    });
}
