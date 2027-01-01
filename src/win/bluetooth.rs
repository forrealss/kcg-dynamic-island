//! Perangkat Bluetooth yang tersanding dan yang ada di sekitar, selama dipantau.
use super::outputs;
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    time::Duration,
};
use windows::{
    Devices::Enumeration::*,
    Foundation::{IReference, TypedEventHandler},
    core::{Interface, Ref, Result, h},
};

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub paired: bool,
    pub connected: bool,
    pub can_pair: bool,
    pub audio: bool,
}
impl Device {
    /// Alamatnya tanpa titik dua, dari bagian terakhir nomornya.
    pub fn address(&self) -> String {
        self.id.rsplit('-').next().unwrap_or_default().replace(':', "")
    }
}

type Found = Arc<Mutex<HashMap<String, DeviceInformation>>>;

pub struct Nearby {
    watcher: DeviceWatcher,
    found: Found,
    searching: Arc<AtomicBool>,
}

impl Nearby {
    /// `changed` dipanggil dari thread Windows setiap kali ada perangkat yang muncul, berubah, atau hilang.
    pub fn start(changed: impl Fn() + Send + Sync + 'static) -> Result<Nearby> {
        let aqs = h!("System.Devices.Aep.ProtocolId:=\"{e0cbf06c-cd8b-4647-bb8a-263b43f0f974}\" OR System.Devices.Aep.ProtocolId:=\"{bb7bb05e-5972-42b5-94fc-76eaa7084d49}\"");
        let wanted = windows_collections::IIterable::from(vec![h!("System.Devices.Aep.IsConnected").clone(), h!("System.Devices.Aep.Category").clone()]);
        let watcher = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(aqs, &wanted, DeviceInformationKind::AssociationEndpoint)?;
        let (found, searching, changed) = (Found::default(), Arc::new(AtomicBool::new(true)), Arc::new(changed));
        let (f, tell) = (found.clone(), changed.clone());
        watcher.Added(&TypedEventHandler::new(move |_, d: Ref<DeviceInformation>| {
            if let (Some(d), Ok(mut f)) = (d.as_ref(), f.lock()) {
                f.insert(d.Id()?.to_string_lossy(), d.clone());
            }
            tell();
            Ok(())
        }))?;
        let (f, tell) = (found.clone(), changed.clone());
        watcher.Updated(&TypedEventHandler::new(move |_, u: Ref<DeviceInformationUpdate>| {
            if let (Some(u), Ok(f)) = (u.as_ref(), f.lock())
                && let Some(d) = f.get(&u.Id()?.to_string_lossy())
            {
                d.Update(u)?;
            }
            tell();
            Ok(())
        }))?;
        let (f, tell) = (found.clone(), changed.clone());
        watcher.Removed(&TypedEventHandler::new(move |_, u: Ref<DeviceInformationUpdate>| {
            if let (Some(u), Ok(mut f)) = (u.as_ref(), f.lock()) {
                f.remove(&u.Id()?.to_string_lossy());
            }
            tell();
            Ok(())
        }))?;
        let s = searching.clone();
        watcher.EnumerationCompleted(&TypedEventHandler::new(move |_, _| {
            s.store(false, Ordering::Relaxed);
            changed();
            Ok(())
        }))?;
        watcher.Start()?;
        Ok(Nearby { watcher, found, searching })
    }
    pub fn searching(&self) -> bool {
        self.searching.load(Ordering::Relaxed)
    }
    pub fn devices(&self) -> Vec<Device> {
        let mut all: Vec<Device> = vec![];
        let Ok(found) = self.found.lock() else { return all };
        for d in found.values().filter_map(|d| describe(d).ok()).filter(|d| !d.name.is_empty() && (d.paired || d.can_pair)) {
            // Perangkat yang memakai dua jenis Bluetooth muncul dua kali.
            match all.iter_mut().find(|a| a.name == d.name) {
                Some(a) if (d.connected, d.paired, d.audio) > (a.connected, a.paired, a.audio) => *a = d,
                Some(_) => {}
                None => all.push(d),
            }
        }
        all.sort_by_cached_key(|d| (!d.connected, !d.paired, d.name.to_lowercase()));
        all
    }
    fn get(&self, id: &str) -> Option<DeviceInformation> {
        self.found.lock().ok()?.get(id).cloned()
    }
    /// Menyandingkan di thread sendiri. `ask` menerima angka penyandingan, dan benar bila pengguna harus mencocokkannya;
    /// jawabannya dikirim lewat saluran yang dikembalikan.
    pub fn pair(&self, id: &str, ask: impl Fn(String, bool) + Send + Sync + 'static, done: impl FnOnce(bool) + Send + 'static) -> Sender<bool> {
        let (to, from) = channel();
        let device = self.get(id);
        std::thread::spawn(move || done(device.is_some_and(|d| pair(&d, ask, from).unwrap_or(false))));
        to
    }
    /// Menyambungkan atau memutuskan perangkat suara yang sudah tersanding.
    pub fn connect(&self, d: &Device, done: impl FnOnce(bool) + Send + 'static) {
        let (address, want, info) = (d.address(), !d.connected, self.get(&d.id));
        std::thread::spawn(move || {
            let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
            if !outputs::connect(&address, want) {
                return done(false);
            }
            for _ in 0..40 {
                std::thread::sleep(Duration::from_millis(250));
                if info.as_ref().is_some_and(|i| is_on(i) == want) {
                    return done(true);
                }
            }
            done(false);
        });
    }
}
impl Drop for Nearby {
    fn drop(&mut self) {
        if matches!(self.watcher.Status(), Ok(DeviceWatcherStatus::Started | DeviceWatcherStatus::EnumerationCompleted)) {
            let _ = self.watcher.Stop();
        }
    }
}

fn is_on(d: &DeviceInformation) -> bool {
    let read = || d.Properties()?.Lookup(h!("System.Devices.Aep.IsConnected"))?.cast::<IReference<bool>>()?.Value();
    read().unwrap_or(false)
}
fn describe(d: &DeviceInformation) -> Result<Device> {
    let kinds = || -> Result<Vec<windows::core::HSTRING>> {
        let all = d.Properties()?.Lookup(h!("System.Devices.Aep.Category"))?.cast::<windows::Foundation::IPropertyValue>()?;
        let mut list = windows::core::Array::new();
        all.GetStringArray(&mut list)?;
        Ok(list.to_vec())
    };
    let pairing = d.Pairing()?;
    Ok(Device {
        id: d.Id()?.to_string_lossy(),
        name: d.Name()?.to_string_lossy().trim().to_owned(),
        paired: pairing.IsPaired()?,
        connected: is_on(d),
        can_pair: pairing.CanPair()?,
        audio: kinds().is_ok_and(|k| k.iter().any(|k| k.to_string_lossy().to_lowercase().starts_with("audio"))),
    })
}
fn pair(d: &DeviceInformation, ask: impl Fn(String, bool) + Send + Sync + 'static, answer: Receiver<bool>) -> Result<bool> {
    let custom = d.Pairing()?.Custom()?;
    let answer = Mutex::new(answer);
    let token = custom.PairingRequested(&TypedEventHandler::new(move |_, e: Ref<DevicePairingRequestedEventArgs>| {
        let Some(e) = e.as_ref() else { return Ok(()) };
        let wait = e.GetDeferral()?;
        let kind = e.PairingKind()?;
        if kind == DevicePairingKinds::ConfirmPinMatch {
            ask(e.Pin()?.to_string_lossy(), true);
            if answer.lock().is_ok_and(|a| a.recv_timeout(Duration::from_secs(60)).unwrap_or(false)) {
                e.Accept()?;
            }
        } else {
            if kind == DevicePairingKinds::DisplayPin {
                ask(e.Pin()?.to_string_lossy(), false);
            }
            e.Accept()?;
        }
        wait.Complete()
    }))?;
    let result = custom.PairAsync(DevicePairingKinds::ConfirmOnly | DevicePairingKinds::DisplayPin | DevicePairingKinds::ConfirmPinMatch)?.join()?;
    custom.RemovePairingRequested(token)?;
    Ok(matches!(result.Status()?, DevicePairingResultStatus::Paired | DevicePairingResultStatus::AlreadyPaired))
}
