//! Perangkat Bluetooth yang tersanding dan yang ada di sekitar, lewat BlueZ.
use super::bus::{self, Look, Objects, Props, System};
use crate::{
    gfx::{Error, Result},
    win::program::random,
};
pub use crate::shared::bluetooth::*;
use std::{
    future::Future,
    pin::Pin,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    task::{Context, Poll, Waker},
    thread::{sleep, spawn},
    time::{Duration, Instant},
};
use zbus::{
    blocking::{Connection, MessageIterator},
    fdo,
    message::Type,
    zvariant::{ObjectPath, OwnedObjectPath, Value},
};

const BLUEZ: &str = "org.bluez";
const ADAPTER: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";
const MANAGER: &str = "org.bluez.AgentManager1";
const AGENT: &str = "/id/hanzdeck/agen";
/// Mencari terus-menerus memperlambat headset yang sedang dipakai, jadi berhenti sendiri; tombol "Cari lagi" memulainya lagi.
const SEARCH: Duration = Duration::from_secs(25);

fn objects() -> Objects {
    if bus::has(System, BLUEZ) { bus::objects(System, BLUEZ, "/").unwrap_or_default() } else { Objects::new() }
}
/// Alamat pemancar Bluetooth komputer ini, dan apakah sedang menyala.
pub(super) fn adapter() -> Option<(String, bool)> {
    let all = objects().into_iter().filter_map(|(path, faces)| Some((path.to_string(), faces.get(ADAPTER)?.yes("Powered"))));
    all.max_by_key(|a| (a.1, std::cmp::Reverse(a.0.clone())))
}
pub(super) fn power(path: &str, on: bool) -> bool {
    bus::set_prop(System, BLUEZ, path, ADAPTER, "Powered", Value::from(on))
}
/// Menyambungkan atau memutuskan perangkat beralamat ini, yang ditulis tanpa titik dua.
pub(super) fn link(address: &str, on: bool) -> bool {
    let found = objects().into_iter().find(|(_, f)| f.get(DEVICE).is_some_and(|d| d.text("Address").replace(':', "").eq_ignore_ascii_case(address)));
    found.is_some_and(|(path, _)| connect(&path, on))
}
/// Membangunkan headset bisa belasan detik, jadi lewat sambungan yang lebih sabar.
fn connect(path: &str, on: bool) -> bool {
    bus::open(System, 30).is_some_and(|c| bus::call(&c, BLUEZ, path, DEVICE, if on { "Connect" } else { "Disconnect" }, &()).is_some())
}

/// Nomornya alamat objeknya, lalu alamat perangkatnya sesudah tanda hubung.
fn describe(path: &str, p: &Props) -> Option<Device> {
    let (paired, name) = (p.yes("Paired"), p.text("Name"));
    // Perangkat tanpa nama hanya bisa dikenali dari alamatnya, yang tidak berarti apa-apa bagi pengguna.
    let name = if name.trim().is_empty() && paired { p.text("Alias") } else { name };
    let class = p.number("Class").unwrap_or(0.0) as u32;
    let audio = p.text("Icon").starts_with("audio") || class >> 8 & 0x1F == 4;
    Some(Device { id: format!("{path}-{}", p.text("Address")), name: name.trim().to_owned(), paired, connected: p.yes("Connected"), can_pair: !paired, audio }).filter(|d| !d.name.is_empty())
}
fn path_of(id: &str) -> &str {
    id.split('-').next().unwrap_or_default()
}
fn listed(all: &Objects) -> Vec<Device> {
    let mut found: Vec<Device> = vec![];
    for d in all.iter().filter_map(|(path, f)| describe(path, f.get(DEVICE)?)) {
        // Perangkat yang memakai dua jenis Bluetooth muncul dua kali.
        match found.iter_mut().find(|a| a.name == d.name) {
            Some(a) if (d.connected, d.paired, d.audio) > (a.connected, a.paired, a.audio) => *a = d,
            Some(_) => {}
            None => found.push(d),
        }
    }
    found.sort_by_cached_key(|d| (!d.connected, !d.paired, d.name.to_lowercase(), d.id.clone()));
    found
}

pub struct Nearby {
    /// Pencariannya milik sambungan ini, jadi ikut berhenti begitu ditutup.
    bus: Connection,
    found: Arc<Mutex<Vec<Device>>>,
    searching: Arc<AtomicBool>,
}
impl Nearby {
    /// `changed` dipanggil dari thread lain setiap kali ada perangkat yang muncul, berubah, atau hilang.
    pub fn start(changed: impl Fn() + Send + Sync + 'static) -> Result<Nearby> {
        let (path, _) = adapter().ok_or(Error)?;
        let bus = bus::open(System, 10).ok_or(Error)?;
        let near = Nearby { found: Arc::new(Mutex::new(listed(&objects()))), searching: Arc::new(AtomicBool::new(true)), bus: bus.clone() };
        let (to, from) = channel();
        let messages = MessageIterator::from(&bus);
        spawn(move || messages.map_while(std::result::Result::ok).filter(|m| m.message_type() == Type::Signal).map_while(|_| to.send(()).ok()).for_each(drop));
        for rule in ["type='signal',sender='org.bluez',interface='org.freedesktop.DBus.ObjectManager'", "type='signal',sender='org.bluez',interface='org.freedesktop.DBus.Properties',member='PropertiesChanged'"] {
            bus::call(&bus, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "AddMatch", &rule);
        }
        let (found, searching) = (near.found.clone(), near.searching.clone());
        spawn(move || {
            let (order, until) = (|what: &str| bus::call(&bus, BLUEZ, &path, ADAPTER, what, &()), Instant::now() + SEARCH);
            order("StartDiscovery");
            changed();
            loop {
                let left = if searching.load(Relaxed) { until.saturating_duration_since(Instant::now()) } else { Duration::from_secs(3600) };
                match from.recv_timeout(left) {
                    Ok(()) => {
                        // Kekuatan sinyal tiap perangkat dikabarkan terus; cukup dibaca dua kali sedetik.
                        sleep(Duration::from_millis(500));
                        while from.try_recv().is_ok() {}
                        let now = listed(&objects());
                        let fresh = found.lock().is_ok_and(|mut f| std::mem::replace(&mut *f, now.clone()) != now);
                        if fresh {
                            changed();
                        }
                    }
                    Err(RecvTimeoutError::Timeout) if searching.swap(false, Relaxed) => {
                        order("StopDiscovery");
                        changed();
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        });
        Ok(near)
    }
    pub fn searching(&self) -> bool {
        self.searching.load(Relaxed)
    }
    pub fn devices(&self) -> Vec<Device> {
        self.found.lock().map(|f| f.clone()).unwrap_or_default()
    }
    /// `ask` menerima angka penyandingan, dan benar bila pengguna harus mencocokkannya; jawabannya dikirim lewat saluran yang dikembalikan.
    pub fn pair(&self, id: &str, ask: impl Fn(String, bool) + Send + Sync + 'static, done: impl FnOnce(bool) + Send + 'static) -> Sender<bool> {
        let (to, from) = channel();
        let (path, audio) = (path_of(id).to_owned(), self.devices().iter().any(|d| d.id == id && d.audio));
        spawn(move || done(join(&path, audio, Box::new(ask), from).unwrap_or(false)));
        to
    }
    /// Menyambungkan atau memutuskan perangkat yang sudah tersanding.
    pub fn connect(&self, d: &Device, done: impl FnOnce(bool) + Send + 'static) {
        let (path, want) = (path_of(&d.id).to_owned(), !d.connected);
        spawn(move || done(connect(&path, want)));
    }
}
impl Drop for Nearby {
    fn drop(&mut self) {
        let _ = self.bus.clone().close();
    }
}

// ---------------------------------------------------------------- menyandingkan

fn join(path: &str, audio: bool, ask: Box<dyn Fn(String, bool) + Send + Sync>, answers: Receiver<bool>) -> Option<bool> {
    // BlueZ bertanya ke agen di sambungan yang sama dengan yang meminta penyandingannya.
    let c = bus::open(System, 90)?;
    let reply = Reply::default();
    let (told, me, device) = (reply.clone(), c.clone(), path.to_owned());
    spawn(move || {
        while let Ok(yes) = answers.recv() {
            told.set(yes);
            if !yes {
                bus::call(&me, BLUEZ, &device, DEVICE, "CancelPairing", &());
            }
        }
    });
    let own = ObjectPath::try_from(AGENT).ok()?;
    c.object_server().at(&own, Agent { ask, reply, audio }).ok()?;
    bus::call(&c, BLUEZ, "/org/bluez", MANAGER, "RegisterAgent", &(&own, "DisplayYesNo"));
    let good = match c.call_method(Some(BLUEZ), path, Some(DEVICE), "Pair", &()) {
        Ok(_) => true,
        Err(zbus::Error::MethodError(name, ..)) => name.as_str().ends_with(".AlreadyExists"),
        Err(_) => false,
    };
    if good {
        // Dipercaya, supaya lain kali menyambung sendiri.
        bus::call(&c, BLUEZ, path, bus::PROPERTIES, "Set", &(DEVICE, "Trusted", Value::from(true)));
        bus::call(&c, BLUEZ, path, DEVICE, "Connect", &());
    }
    bus::call(&c, BLUEZ, "/org/bluez", MANAGER, "UnregisterAgent", &own);
    let _ = c.close();
    Some(good)
}

/// Jawaban pengguna, yang ditunggu agennya tanpa menahan sambungannya.
#[derive(Clone, Default)]
struct Reply(Arc<Mutex<(Option<bool>, Option<Waker>)>>);
impl Reply {
    fn set(&self, yes: bool) {
        if let Ok(mut s) = self.0.lock() {
            s.0 = Some(yes);
            if let Some(w) = s.1.take() {
                w.wake();
            }
        }
    }
}
impl Future for Reply {
    type Output = bool;
    fn poll(self: Pin<&mut Self>, c: &mut Context) -> Poll<bool> {
        let Ok(mut s) = self.0.lock() else { return Poll::Ready(false) };
        match s.0.take() {
            Some(yes) => Poll::Ready(yes),
            None => {
                s.1 = Some(c.waker().clone());
                Poll::Pending
            }
        }
    }
}

/// Menjawab pertanyaan BlueZ selama menyandingkan. Yang tidak dikenal ditolak.
struct Agent {
    ask: Box<dyn Fn(String, bool) + Send + Sync>,
    reply: Reply,
    audio: bool,
}
fn refused() -> fdo::Error {
    fdo::Error::AccessDenied("ditolak".into())
}
#[zbus::interface(name = "org.bluez.Agent1")]
impl Agent {
    async fn request_confirmation(&self, _device: OwnedObjectPath, code: u32) -> fdo::Result<()> {
        (self.ask)(format!("{code:06}"), true);
        if self.reply.clone().await { Ok(()) } else { Err(refused()) }
    }
    fn display_passkey(&self, _device: OwnedObjectPath, code: u32, _entered: u16) {
        (self.ask)(format!("{code:06}"), false);
    }
    fn display_pin_code(&self, _device: OwnedObjectPath, code: String) {
        (self.ask)(code, false);
    }
    /// Perangkat lama tidak mencocokkan angka: headset memakai 0000, papan ketik mengetik angka yang ditampilkan.
    fn request_pin_code(&self, _device: OwnedObjectPath) -> fdo::Result<String> {
        if self.audio {
            return Ok("0000".into());
        }
        let mut n = [0u8; 4];
        random(&mut n).map_err(|_| refused())?;
        let code = format!("{:06}", u32::from_le_bytes(n) % 1_000_000);
        (self.ask)(code.clone(), false);
        Ok(code)
    }
    fn request_passkey(&self, _device: OwnedObjectPath) -> fdo::Result<u32> {
        Err(refused())
    }
    fn request_authorization(&self, _device: OwnedObjectPath) {}
    fn authorize_service(&self, _device: OwnedObjectPath, _service: String) {}
    fn cancel(&self) {
        self.reply.set(false);
    }
    fn release(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn perangkat_dari_propertinya() {
        let device = |name: &str, address: &str, paired: bool, icon: &str| -> Props {
            [("Name", Value::from(name)), ("Address", address.into()), ("Paired", paired.into()), ("Connected", false.into()), ("Icon", icon.into())].into_iter().map(|(k, v)| (k.to_owned(), v.try_into_owned().unwrap())).collect()
        };
        let object = |path: &str, p: Props| (OwnedObjectPath::try_from(path).unwrap(), HashMap::from([(DEVICE.to_owned(), p)]));
        let all: Objects = [
            object("/org/bluez/hci0/dev_AA_BB_CC_DD_EE_01", device("Speaker dapur", "AA:BB:CC:DD:EE:01", false, "audio-card")),
            object("/org/bluez/hci0/dev_AA_BB_CC_DD_EE_02", device("Mouse", "AA:BB:CC:DD:EE:02", true, "input-mouse")),
            object("/org/bluez/hci0/dev_AA_BB_CC_DD_EE_03", device("  ", "AA:BB:CC:DD:EE:03", false, "")),
        ]
        .into();
        let found = listed(&all);
        assert_eq!(found.iter().map(|d| (d.name.as_str(), d.paired, d.can_pair, d.audio)).collect::<Vec<_>>(), [("Mouse", true, false, false), ("Speaker dapur", false, true, true)]);
        assert_eq!((found[1].address().as_str(), path_of(&found[1].id)), ("AABBCCDDEE01", "/org/bluez/hci0/dev_AA_BB_CC_DD_EE_01"));
    }
}
