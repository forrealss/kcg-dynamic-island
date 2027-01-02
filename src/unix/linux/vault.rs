//! Penyimpan rahasia desktopnya lewat Secret Service: GNOME Keyring, KWallet, atau KeePassXC. Tidak pernah ditulis ke berkas biasa.
use super::{
    ask,
    bus::{self, Session},
};
use std::{
    collections::HashMap,
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::channel,
    },
    thread::spawn,
    time::Duration,
};
use zbus::{
    blocking::{Connection, MessageIterator},
    zvariant::{OwnedObjectPath, OwnedValue, Value},
};

const SERVICE: &str = "org.freedesktop.secrets";
const ROOT: &str = "/org/freedesktop/secrets";
const FACE: &str = "org.freedesktop.Secret.Service";
const ITEM: &str = "org.freedesktop.Secret.Item";
const COLLECTION: &str = "org.freedesktop.Secret.Collection";
const PROMPT: &str = "org.freedesktop.Secret.Prompt";
/// Lama pengguna boleh mengetik sandi gantungan kuncinya.
const PATIENCE: Duration = Duration::from_secs(120);

/// Ditanyakan berkali-kali oleh tampilannya, jadi jawabannya diingat selama KCG Notch berjalan.
static KNOWN: LazyLock<Mutex<HashMap<String, Option<String>>>> = LazyLock::new(Mutex::default);

pub fn read(target: &str) -> Option<String> {
    if let Some(v) = KNOWN.lock().ok()?.get(target) {
        return v.clone();
    }
    let value = find(target)?;
    KNOWN.lock().ok()?.insert(target.to_owned(), value.clone());
    value
}
pub fn write(target: &str, value: &str) -> bool {
    let (name, text) = (target.to_owned(), value.to_owned());
    let done = patiently(move || put(&name, &text).is_some());
    if done && let Ok(mut k) = KNOWN.lock() {
        k.insert(target.to_owned(), Some(value.to_owned()));
    }
    done
}
pub fn delete(target: &str) -> bool {
    forget(|t| t == target);
    let name = target.to_owned();
    patiently(move || remove(|t| t == name).unwrap_or(false))
}
/// Menghapus semua yang namanya berawalan ini.
pub fn clear(start: &str) {
    forget(|t| t.starts_with(start));
    let start = start.to_owned();
    patiently(move || remove(|t| t.starts_with(&start)).unwrap_or(false));
}
fn forget(which: impl Fn(&str) -> bool) {
    if let Ok(mut k) = KNOWN.lock() {
        k.retain(|t, _| !which(t));
    }
}
/// Desktopnya mungkin menampilkan permintaan sandi, jadi dikerjakan di thread lain sambil jendela KCG Notch tetap hidup.
fn patiently(work: impl FnOnce() -> bool + Send + 'static) -> bool {
    if cfg!(test) {
        return false;
    }
    let (to, from) = channel();
    spawn(move || to.send(work()));
    ask::wait(&from).unwrap_or(false)
}

/// Sambungan beserta sesinya. Rahasianya dikirim apa adanya ("plain") lewat soket yang hanya bisa dibuka pengguna ini, cara yang juga
/// dipakai kebanyakan aplikasi desktop.
struct Open {
    bus: Connection,
    session: OwnedObjectPath,
}
/// Alamat sesi, lalu rahasianya beserta keterangannya.
type Secret = (OwnedObjectPath, Vec<u8>, Vec<u8>, String);

impl Open {
    fn new(seconds: u64) -> Option<Open> {
        let bus = bus::open(Session, seconds)?;
        let (_, session): (OwnedValue, OwnedObjectPath) = bus::take(&bus::call(&bus, SERVICE, ROOT, FACE, "OpenSession", &("plain", Value::from("")))?)?;
        Some(Open { bus, session })
    }
    /// Semua simpanan KCG Notch dengan label ini: yang terbuka dan yang masih terkunci.
    fn search(&self, labels: &HashMap<&str, &str>) -> Option<(Vec<OwnedObjectPath>, Vec<OwnedObjectPath>)> {
        bus::take(&bus::call(&self.bus, SERVICE, ROOT, FACE, "SearchItems", labels)?)
    }
    /// Membuka kuncinya; desktop menampilkan permintaan sandinya sendiri bila perlu.
    fn unlock(&self, paths: &[OwnedObjectPath]) -> bool {
        let asked = bus::call(&self.bus, SERVICE, ROOT, FACE, "Unlock", &paths).and_then(|m| bus::take::<(Vec<OwnedObjectPath>, OwnedObjectPath)>(&m));
        asked.is_some_and(|(_, prompt)| self.prompt(&prompt).is_some())
    }
    /// Menunggu jawaban pengguna. None bila ditolak atau terlalu lama.
    fn prompt(&self, path: &OwnedObjectPath) -> Option<OwnedValue> {
        if path.as_str() == "/" {
            return OwnedValue::try_from(Value::from("")).ok();
        }
        let messages = MessageIterator::from(&self.bus);
        bus::call(&self.bus, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "AddMatch", &"type='signal',interface='org.freedesktop.Secret.Prompt',member='Completed'");
        bus::call(&self.bus, SERVICE, path, PROMPT, "Prompt", &"")?;
        // Sambungannya ditutup begitu waktunya habis, sehingga penantian di bawah ikut berakhir.
        let ((_done, over), bus) = (channel::<()>(), self.bus.clone());
        spawn(move || {
            if over.recv_timeout(PATIENCE) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
                let _ = bus.close();
            }
        });
        let found = messages.map_while(Result::ok).find(|m| m.header().path().is_some_and(|p| p.as_str() == path.as_str()) && m.header().member().is_some_and(|n| n.as_str() == "Completed"))?;
        let (dismissed, value): (bool, OwnedValue) = bus::take(&found)?;
        (!dismissed).then_some(value)
    }
    /// Gantungan kunci bawaan; dibuat dulu bila belum pernah ada.
    fn collection(&self) -> Option<OwnedObjectPath> {
        let own: OwnedObjectPath = bus::take(&bus::call(&self.bus, SERVICE, ROOT, FACE, "ReadAlias", &"default")?)?;
        if own.as_str() != "/" {
            self.unlock(std::slice::from_ref(&own));
            return Some(own);
        }
        let label: HashMap<&str, Value> = [("org.freedesktop.Secret.Collection.Label", Value::from("Login"))].into();
        let (made, prompt): (OwnedObjectPath, OwnedObjectPath) = bus::take(&bus::call(&self.bus, SERVICE, ROOT, FACE, "CreateCollection", &(label, "default"))?)?;
        if made.as_str() != "/" {
            return Some(made);
        }
        self.prompt(&prompt).and_then(|v| bus::text(&v)).and_then(|p| OwnedObjectPath::try_from(p).ok())
    }
}
fn labels(target: &str) -> HashMap<&str, &str> {
    [("application", "kcgnotch-rust"), ("target", target)].into()
}

/// None bila belum bisa ditanyakan, jadi tidak boleh diingat sebagai kosong.
fn find(target: &str) -> Option<Option<String>> {
    static ASKED: AtomicBool = AtomicBool::new(false);
    let o = Open::new(3)?;
    let (open, locked) = o.search(&labels(target))?;
    let Some(item) = open.first() else {
        // Diminta sekali saja; jawabannya dipakai pada pembacaan berikutnya, karena yang bertanya tidak boleh ditahan.
        if !locked.is_empty() && !ASKED.swap(true, Relaxed) {
            spawn(move || Open::new(30).is_some_and(|o| o.unlock(&locked)));
            return None;
        }
        return if locked.is_empty() { Some(None) } else { None };
    };
    let (_, _, secret, _): Secret = bus::take(&bus::call(&o.bus, SERVICE, item, ITEM, "GetSecret", &o.session)?)?;
    Some(String::from_utf8(secret).ok())
}
fn put(target: &str, value: &str) -> Option<()> {
    let o = Open::new(30)?;
    let collection = o.collection()?;
    let about: HashMap<&str, Value> = [("org.freedesktop.Secret.Item.Label", Value::from(format!("KCG Notch: {target}"))), ("org.freedesktop.Secret.Item.Attributes", Value::from(labels(target)))].into();
    let secret = (&o.session, Vec::<u8>::new(), value.as_bytes(), "text/plain; charset=utf8");
    // Yang lama dengan label yang sama digantikan.
    let (_, prompt): (OwnedObjectPath, OwnedObjectPath) = bus::take(&bus::call(&o.bus, SERVICE, &collection, COLLECTION, "CreateItem", &(about, secret, true))?)?;
    o.prompt(&prompt).map(drop)
}
/// Menghapus yang namanya cocok; benar bila tidak ada lagi yang tersisa.
fn remove(which: impl Fn(&str) -> bool) -> Option<bool> {
    let o = Open::new(30)?;
    let (mut all, locked) = o.search(&[("application", "kcgnotch-rust")].into())?;
    let target = |p: &OwnedObjectPath| {
        let all = bus::take::<OwnedValue>(&bus::call(&o.bus, SERVICE, p, bus::PROPERTIES, "Get", &(ITEM, "Attributes"))?)?;
        HashMap::<String, String>::try_from(all).ok()?.remove("target")
    };
    let locked: Vec<OwnedObjectPath> = locked.into_iter().filter(|p| target(p).is_none_or(|t| which(&t))).collect();
    if !locked.is_empty() && o.unlock(&locked) {
        all.extend(locked);
    }
    let gone = |p: &OwnedObjectPath| bus::call(&o.bus, SERVICE, p, ITEM, "Delete", &()).and_then(|m| bus::take::<OwnedObjectPath>(&m)).is_some_and(|prompt| o.prompt(&prompt).is_some());
    Some(all.iter().filter(|p| target(p).is_some_and(|t| which(&t))).fold(true, |all, p| gone(p) && all))
}
