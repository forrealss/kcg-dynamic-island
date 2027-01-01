//! Notifikasi aplikasi lain, didengar dari bus sesi pengguna. Isinya hanya disimpan di memori selama HanzDeck berjalan.
use super::{
    bus::{self, Session},
    entries,
};
use crate::clock;
pub use crate::shared::notices::*;
use serde::{
    Deserialize, Deserializer,
    de::{Error as _, IgnoredAny, SeqAccess, Visitor},
};
use std::{
    collections::HashMap,
    fmt,
    sync::{Mutex, MutexGuard},
    thread::spawn,
};
use zbus::{
    blocking::MessageIterator,
    message::{Message, Type as Kind},
    zvariant::{Signature, Type},
};

const FACE: &str = "org.freedesktop.Notifications";
const MOST: usize = 60;
/// Notifikasi yang diperbarui lebih cepat dari ini, misalnya kemajuan unduhan, tetap dianggap notifikasi yang sama.
const SAME: i64 = 10;

struct Item {
    notice: Notice,
    /// Pengirim dan nomor urut panggilannya, untuk mengenali jawaban servernya.
    call: (String, u32),
    /// Nomor dari server notifikasinya; 0 selama belum diketahui.
    told: u32,
}
struct Kept {
    on: bool,
    changes: u32,
    next: u32,
    /// Terbaru lebih dulu.
    all: Vec<Item>,
}
static KEPT: Mutex<Kept> = Mutex::new(Kept { on: false, changes: 0, next: 0, all: vec![] });
fn kept() -> MutexGuard<'static, Kept> {
    KEPT.lock().unwrap_or_else(|e| e.into_inner())
}

/// Berubah setiap kali daftarnya berubah; None bila tidak bisa dibaca.
pub fn stamp() -> Option<(u32, u32)> {
    let k = kept();
    k.on.then_some((k.changes, 0))
}
/// Meminta izin membacanya.
pub fn request(done: impl FnOnce(bool) + Send + 'static) {
    spawn(move || done(listen()));
}
/// Semua notifikasi yang masih ada, terbaru lebih dulu; None bila gagal dibaca. Yang datang sebelum HanzDeck berjalan tidak ikut.
pub fn read() -> Option<Vec<Notice>> {
    listen().then(|| kept().all.iter().map(|i| i.notice.clone()).collect())
}
/// Menghapusnya juga dari desktopnya.
pub fn remove(ids: Vec<u32>) {
    spawn(move || {
        let mut told = vec![];
        {
            let mut k = kept();
            k.all.retain(|i| {
                let gone = ids.contains(&i.notice.id);
                told.extend((gone && i.told > 0).then_some(i.told));
                !gone
            });
            k.changes += 1;
        }
        for id in told {
            bus::send(Session, FACE, "/org/freedesktop/Notifications", FACE, "CloseNotification", &id);
        }
    });
}

/// Mulai mendengar sebagai pemantau bus; salah bila busnya menolak. Sambungannya tidak bisa dipakai untuk hal lain sesudahnya.
fn listen() -> bool {
    // Bukan kunci daftarnya, karena tampilannya menanyakan daftarnya setiap detik selagi busnya mungkin lambat menjawab.
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock();
    if kept().on {
        return true;
    }
    let Some(c) = bus::open(Session, 5) else { return false };
    let messages = MessageIterator::from(&c);
    let rules = vec![
        "type='method_call',interface='org.freedesktop.Notifications',member='Notify'",
        "type='method_return',sender='org.freedesktop.Notifications'",
        "type='signal',interface='org.freedesktop.Notifications',member='NotificationClosed'",
    ];
    if bus::call(&c, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus.Monitoring", "BecomeMonitor", &(rules, 0u32)).is_none() {
        return false;
    }
    kept().on = true;
    spawn(move || {
        messages.map_while(Result::ok).for_each(|m| heard(&m));
        kept().on = false;
        drop(c);
    });
    true
}
fn heard(m: &Message) {
    let (head, mut k) = (m.header(), kept());
    match m.message_type() {
        Kind::MethodCall => {
            let call = (head.sender().map(|s| s.to_string()).unwrap_or_default(), m.primary_header().serial_num().get());
            if let Some(sent) = bus::take::<Sent>(m) {
                k.add(sent, call, clock::local());
            }
        }
        // Jawaban servernya menyebut nomor notifikasinya, yang dipakai untuk memperbarui atau menutupnya.
        Kind::MethodReturn => {
            let (Some(serial), Some(to)) = (head.reply_serial(), head.destination()) else { return };
            let (serial, to) = (serial.get(), to.to_string());
            if let Some(i) = k.all.iter_mut().find(|i| i.told == 0 && i.call.1 == serial && i.call.0 == to) {
                i.told = bus::take::<u32>(m).unwrap_or(0);
            }
        }
        // 2 ditutup pengguna, 3 ditarik lagi oleh aplikasinya. Yang hanya habis waktunya tetap dicatat.
        Kind::Signal => {
            if let Some((id, 2 | 3)) = bus::take::<(u32, u32)>(m) {
                let before = k.all.len();
                k.all.retain(|i| i.told != id);
                k.changes += u32::from(k.all.len() != before);
            }
        }
        Kind::Error => {}
    }
}

/// Aplikasi, nomor yang digantikan, ikon, judul, isi, tombol, keterangan tambahan, dan lama tampilnya.
type Sent = (String, u32, String, String, String, Vec<String>, HashMap<String, Hint>, i32);

impl Kept {
    fn add(&mut self, (app, replaced, _, title, body, _, hints, _): Sent, call: (String, u32), at: i64) {
        // Yang sementara, misalnya tampilan volume, bukan notifikasi untuk dibaca lagi.
        let passing = matches!(hints.get("transient"), Some(Hint::Yes)) || hints.keys().any(|k| k.ends_with("synchronous"));
        let (title, text) = (plain(&title), plain(&body));
        if passing || app == "HanzDeck" || title.is_empty() && text.is_empty() {
            return;
        }
        let said = if let Some(Hint::Text(t)) = hints.get("desktop-entry") { entries::find(t) } else { None };
        let owner = said.or_else(|| entries::get(&entries::of_window(&[], std::slice::from_ref(&app), ""))).or_else(|| entries::all().values().find(|e| e.name.eq_ignore_ascii_case(&app)).cloned());
        let (app, app_id) = owner.map_or((app, String::new()), |e| (e.name, entries::public(&e.id)));
        let before = self.all.iter().position(|i| replaced > 0 && i.told == replaced).map(|at| self.all.remove(at));
        let id = match before.as_ref().filter(|b| at - b.notice.at < SAME) {
            Some(b) => b.notice.id,
            None => {
                self.next += 1;
                self.next
            }
        };
        let (title, text) = if title.is_empty() { (text, String::new()) } else { (title, text) };
        self.all.insert(0, Item { notice: Notice { id, app, app_id, title, text, at }, call, told: before.map_or(0, |b| b.told) });
        self.all.truncate(MOST);
        self.changes += 1;
    }
}

/// Satu keterangan tambahan. Hanya teks dan tanda benar yang dibaca; gambarnya bisa berjuta byte, jadi dilewati tanpa disalin.
#[derive(Debug, PartialEq)]
enum Hint {
    Text(String),
    Yes,
    Other,
}
impl Type for Hint {
    const SIGNATURE: &'static Signature = &Signature::Variant;
}
impl<'de> Deserialize<'de> for Hint {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Hint, D::Error> {
        struct Reader;
        impl<'de> Visitor<'de> for Reader {
            type Value = Hint;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("sebuah nilai")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Hint, A::Error> {
                let empty = || A::Error::custom("nilainya kosong");
                Ok(match a.next_element::<Signature>()?.ok_or_else(empty)? {
                    Signature::Str => Hint::Text(a.next_element()?.ok_or_else(empty)?),
                    Signature::Bool => if a.next_element::<bool>()?.ok_or_else(empty)? { Hint::Yes } else { Hint::Other },
                    _ => {
                        a.next_element::<IgnoredAny>()?;
                        Hint::Other
                    }
                })
            }
        }
        d.deserialize_any(Reader)
    }
}

/// Isi notifikasi Linux boleh memuat tanda HTML sederhana.
fn plain(text: &str) -> String {
    const TAGS: [&str; 8] = ["b", "i", "u", "a", "img", "br", "p", "span"];
    let (mut out, mut rest) = (String::new(), text);
    while let Some(at) = rest.find(['<', '&']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let tag = rest.strip_prefix('<').and_then(|r| r.split_once('>')).map(|(t, after)| (t.trim_start_matches('/').split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or_default().to_lowercase(), after));
        let sign = rest.strip_prefix('&').and_then(|r| r.split_once(';')).and_then(|(e, after)| Some((letter(e)?, after)));
        if let Some((name, after)) = tag.filter(|t| TAGS.contains(&t.0.as_str())) {
            out.push_str(if name == "br" { "\n" } else { "" });
            rest = after;
        } else if let Some((c, after)) = sign {
            out.push(c);
            rest = after;
        } else {
            out.push_str(&rest[..1]);
            rest = &rest[1..];
        }
    }
    (out + rest).trim().to_owned()
}
fn letter(entity: &str) -> Option<char> {
    Some(match entity {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{A0}',
        _ => {
            let n = entity.strip_prefix('#')?;
            char::from_u32(n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())?)?
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::Value;

    #[test]
    fn tanda_html_dibuang() {
        assert_eq!(plain("<b>Budi</b> &amp; Ani<br/>Halo &#x1F44B; 1 < 2"), "Budi & Ani\nHalo 👋 1 < 2");
        assert_eq!(plain("a <tag lain> &salah; b"), "a <tag lain> &salah; b");
        assert_eq!(plain(" <a href=\"https://x\">tautan</a> "), "tautan");
    }

    fn call(app: &str, replaced: u32, title: &str, hints: HashMap<&str, Value>) -> Message {
        let none: Vec<&str> = vec![];
        Message::method_call("/org/freedesktop/Notifications", "Notify").unwrap().interface(FACE).unwrap().build(&(app, replaced, "", title, "isi", none, hints, -1i32)).unwrap()
    }

    #[test]
    fn panggilan_menjadi_notifikasi() {
        let image = Value::from((2i32, 2i32, vec![0u8; 5000]));
        let sent: Sent = bus::take(&call("Surat", 0, "Judul", HashMap::from([("image-data", image), ("desktop-entry", Value::from("surat")), ("transient", Value::from(false))]))).unwrap();
        assert_eq!((&sent.6["image-data"], &sent.6["desktop-entry"], &sent.6["transient"]), (&Hint::Other, &Hint::Text("surat".into()), &Hint::Other));
        let mut k = Kept { on: true, changes: 0, next: 0, all: vec![] };
        k.add(sent, (":1.5".into(), 7), 100);
        assert_eq!((k.all[0].notice.id, k.all[0].notice.app.as_str(), k.all[0].notice.title.as_str(), k.all[0].notice.text.as_str()), (1, "Surat", "Judul", "isi"));
        for (app, hints) in [("x", HashMap::from([("transient", Value::from(true))])), ("x", HashMap::from([("x-canonical-private-synchronous", Value::from("volume"))])), ("HanzDeck", HashMap::new())] {
            k.add(bus::take(&call(app, 0, "a", hints)).unwrap(), (":1.5".into(), 8), 100);
        }
        assert_eq!(k.all.len(), 1, "yang sementara dan milik HanzDeck sendiri dilewati");
        // Diperbarui dengan cepat berarti masih notifikasi yang sama; yang lama kemudian dianggap baru.
        k.all[0].told = 42;
        k.add(bus::take(&call("Surat", 42, "50%", HashMap::new())).unwrap(), (":1.5".into(), 9), 105);
        assert_eq!((k.all.len(), k.all[0].notice.id, k.all[0].notice.title.as_str()), (1, 1, "50%"));
        k.add(bus::take(&call("Surat", 42, "Selesai", HashMap::new())).unwrap(), (":1.5".into(), 10), 200);
        assert_eq!((k.all.len(), k.all[0].notice.id), (1, 2));
    }
}
