//! Panggilan D-Bus singkat. Layanan yang tidak ada menghasilkan None, bukan galat.
use serde::Serialize;
use std::{
    collections::HashMap,
    sync::{Mutex, mpsc::channel},
    time::Duration,
};
use zbus::{
    MatchRule,
    blocking::{Connection, MessageIterator, connection::Builder},
    message::{Message, Type},
    zvariant::{DynamicDeserialize, DynamicType, OwnedObjectPath, OwnedValue, Value},
};

/// Bus milik sesi pengguna, atau milik seluruh komputer.
#[derive(Clone, Copy, PartialEq)]
pub enum Bus {
    Session,
    System,
}
pub use Bus::*;

pub type Props = HashMap<String, OwnedValue>;
/// Alamat objeknya, lalu properti tiap antarmukanya.
pub type Objects = HashMap<OwnedObjectPath, HashMap<String, Props>>;

pub const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

/// Sambungan sendiri, untuk yang menunggu lama atau melayani panggilan. None saat diuji.
pub fn open(bus: Bus, seconds: u64) -> Option<Connection> {
    if cfg!(test) {
        return None;
    }
    let b = if bus == Session { Builder::session() } else { Builder::system() };
    b.ok()?.method_timeout(Duration::from_secs(seconds)).build().ok()
}
/// Sambungan yang dipakai bersama semua panggilan singkat.
pub fn shared(bus: Bus) -> Option<Connection> {
    static ALL: Mutex<[Option<Connection>; 2]> = Mutex::new([None, None]);
    let mut all = ALL.lock().ok()?;
    let one = &mut all[bus as usize];
    if one.as_ref().is_none_or(Connection::is_closed) {
        *one = open(bus, 5);
    }
    one.clone()
}

/// Memanggil lewat sambungan ini; None bila gagal atau tidak dijawab.
pub fn call<B: Serialize + DynamicType>(c: &Connection, service: &str, path: &str, face: &str, member: &str, body: &B) -> Option<Message> {
    c.call_method(Some(service), path, Some(face), member, body).ok()
}
/// Membaca isi sebuah jawaban atau sinyal.
pub fn take<T: for<'d> DynamicDeserialize<'d>>(m: &Message) -> Option<T> {
    m.body().deserialize().ok()
}
pub fn send<B: Serialize + DynamicType>(bus: Bus, service: &str, path: &str, face: &str, member: &str, body: &B) -> bool {
    shared(bus).is_some_and(|c| call(&c, service, path, face, member, body).is_some())
}
pub fn ask<T: for<'d> DynamicDeserialize<'d>, B: Serialize + DynamicType>(bus: Bus, service: &str, path: &str, face: &str, member: &str, body: &B) -> Option<T> {
    take(&call(&shared(bus)?, service, path, face, member, body)?)
}
pub fn prop(bus: Bus, service: &str, path: &str, face: &str, name: &str) -> Option<OwnedValue> {
    ask(bus, service, path, PROPERTIES, "Get", &(face, name))
}
pub fn props(bus: Bus, service: &str, path: &str, face: &str) -> Option<Props> {
    ask(bus, service, path, PROPERTIES, "GetAll", &face)
}
pub fn set_prop(bus: Bus, service: &str, path: &str, face: &str, name: &str, value: Value) -> bool {
    send(bus, service, path, PROPERTIES, "Set", &(face, name, value))
}
/// Semua objek sebuah layanan beserta propertinya.
pub fn objects(bus: Bus, service: &str, root: &str) -> Option<Objects> {
    ask(bus, service, root, "org.freedesktop.DBus.ObjectManager", "GetManagedObjects", &())
}
/// Layanannya sedang berjalan. Ditanyakan dulu supaya yang memang tidak dipakai tidak ikut dinyalakan.
pub fn has(bus: Bus, name: &str) -> bool {
    ask(bus, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "NameHasOwner", &name).unwrap_or(false)
}

/// Permintaan lewat portal desktop, yang baru dijawab setelah pengguna memutuskan. None bila ditolak, dibatalkan, atau terlalu lama.
pub fn portal<B: Serialize + DynamicType>(face: &str, member: &str, body: &B, seconds: u64) -> Option<Props> {
    let c = open(Session, 25)?;
    let messages = MessageIterator::from(&c);
    call(&c, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "AddMatch", &"type='signal',interface='org.freedesktop.portal.Request',member='Response'");
    let path: OwnedObjectPath = take(&call(&c, "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", face, member, body)?)?;
    // Sambungannya ditutup begitu waktunya habis, sehingga penantian di bawah ikut berakhir.
    let (_done, over) = channel::<()>();
    std::thread::spawn(move || {
        let _ = over.recv_timeout(Duration::from_secs(seconds));
        let _ = c.close();
    });
    let answer = |m: &Message| m.header().path().is_some_and(|p| p.as_str() == path.as_str()) && m.header().member().is_some_and(|n| n.as_str() == "Response");
    let (code, found): (u32, Props) = take(&messages.map_while(Result::ok).find(answer)?)?;
    (code == 0).then_some(found)
}

// ---------------------------------------------------------------- mendengar sinyal

type Heard = Box<dyn FnMut(&Message) + Send>;
static EARS: [Mutex<Vec<(Vec<MatchRule<'static>>, Heard)>>; 2] = [Mutex::new(vec![]), Mutex::new(vec![])];

/// Satu sambungan dan satu thread untuk semua pendengar di bus ini.
fn hub(bus: Bus) -> Option<Connection> {
    static HUBS: Mutex<[Option<Connection>; 2]> = Mutex::new([None, None]);
    let mut all = HUBS.lock().ok()?;
    if let Some(c) = &all[bus as usize] {
        return Some(c.clone());
    }
    let c = open(bus, 5)?;
    let messages = MessageIterator::from(&c);
    std::thread::spawn(move || {
        for m in messages.map_while(Result::ok).filter(|m| m.message_type() == Type::Signal) {
            let Ok(mut ears) = EARS[bus as usize].lock() else { return };
            for (rules, heard) in ears.iter_mut() {
                if rules.iter().any(|r| r.matches(&m).unwrap_or(false)) {
                    heard(&m);
                }
            }
        }
    });
    all[bus as usize] = Some(c.clone());
    Some(c)
}
/// Meneruskan setiap sinyal yang cocok dengan salah satu aturan ini, selama KCG Notch berjalan.
/// `heard` dipanggil dari thread pendengarnya, jadi harus singkat dan tidak boleh memanggil `listen`.
pub fn listen(bus: Bus, rules: &[&str], heard: impl FnMut(&Message) + Send + 'static) {
    let Some(c) = hub(bus) else { return };
    let rules: Vec<MatchRule> = rules.iter().filter_map(|r| MatchRule::try_from(*r).ok()).map(MatchRule::into_owned).collect();
    let texts: Vec<String> = rules.iter().map(ToString::to_string).collect();
    if let Ok(mut ears) = EARS[bus as usize].lock() {
        ears.push((rules, Box::new(heard)));
    }
    for t in texts {
        call(&c, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "AddMatch", &t);
    }
}

// ---------------------------------------------------------------- isi sebuah nilai

fn inner<'a, 'b>(v: &'a Value<'b>) -> &'a Value<'b> {
    if let Value::Value(v) = v { inner(v) } else { v }
}
/// Teks atau alamat objek.
pub fn text(v: &Value) -> Option<String> {
    match inner(v) {
        Value::Str(s) => Some(s.as_str().to_owned()),
        Value::ObjectPath(p) => Some(p.as_str().to_owned()),
        _ => None,
    }
}
pub fn yes(v: &Value) -> Option<bool> {
    if let Value::Bool(b) = inner(v) { Some(*b) } else { None }
}
/// Angka dengan tipe apa pun.
pub fn number(v: &Value) -> Option<f64> {
    Some(match inner(v) {
        Value::U8(n) => f64::from(*n),
        Value::I16(n) => f64::from(*n),
        Value::U16(n) => f64::from(*n),
        Value::I32(n) => f64::from(*n),
        Value::U32(n) => f64::from(*n),
        Value::I64(n) => *n as f64,
        Value::U64(n) => *n as f64,
        Value::F64(n) => *n,
        _ => return None,
    })
}
/// Isi sebuah daftar; kosong bila bukan daftar.
pub fn list<'a>(v: &'a Value<'a>) -> &'a [Value<'a>] {
    if let Value::Array(a) = inner(v) { a.inner() } else { &[] }
}
pub fn raw(v: &Value) -> Vec<u8> {
    list(v).iter().filter_map(|b| if let Value::U8(b) = b { Some(*b) } else { None }).collect()
}

/// Mengambil isi sebuah kumpulan properti dengan tipe yang diharapkan; yang meleset dianggap tidak ada.
pub trait Look {
    fn text(&self, name: &str) -> String;
    fn yes(&self, name: &str) -> bool;
    fn number(&self, name: &str) -> Option<f64>;
}
impl Look for Props {
    fn text(&self, name: &str) -> String {
        self.get(name).and_then(|v| text(v)).unwrap_or_default()
    }
    fn yes(&self, name: &str) -> bool {
        self.get(name).and_then(|v| yes(v)).unwrap_or(false)
    }
    fn number(&self, name: &str) -> Option<f64> {
        self.get(name).and_then(|v| number(v))
    }
}
