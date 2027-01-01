//! Wi-Fi dan Bluetooth.
use crate::news::{Link, News};
use windows::{
    Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState},
    Networking::Connectivity::NetworkInformation,
    Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx},
    core::Result,
};

/// Membaca keadaannya, setelah mengubah salah satunya bila diminta.
pub fn run(link: Link, change: Option<(RadioKind, bool)>) {
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let all: Vec<Radio> = Radio::GetRadiosAsync().and_then(|a| a.join()).map(|v| v.into_iter().collect()).unwrap_or_default();
        if let Some((kind, on)) = change {
            let _ = set(&all, kind, on);
        }
        let state = |kind| all.iter().filter(|r| r.Kind().is_ok_and(|k| k == kind)).filter_map(|r| r.State().ok()).filter(|s| *s != RadioState::Disabled).map(|s| s == RadioState::On).reduce(|a, b| a || b);
        link.send(News::Radios { wifi: state(RadioKind::WiFi), bluetooth: state(RadioKind::Bluetooth), network: network().unwrap_or_default() });
    });
}

fn set(all: &[Radio], kind: RadioKind, on: bool) -> Result<()> {
    if Radio::RequestAccessAsync()?.join()? != RadioAccessStatus::Allowed {
        return Ok(());
    }
    for r in all.iter().filter(|r| r.Kind().is_ok_and(|k| k == kind)) {
        r.SetStateAsync(if on { RadioState::On } else { RadioState::Off })?.join()?;
    }
    Ok(())
}

/// Nama Wi-Fi yang sedang dipakai.
fn network() -> Result<String> {
    let p = NetworkInformation::GetInternetConnectionProfile()?;
    Ok(if p.IsWlanConnectionProfile()? { p.ProfileName()?.to_string_lossy() } else { String::new() })
}
