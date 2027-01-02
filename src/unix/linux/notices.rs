//! Notifikasi aplikasi lain, didengar dari bus sesi pengguna. Isinya hanya disimpan di memori selama KCG Notch berjalan.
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
const GTK: &str = "org.gtk.Notifications";
const MOST: usize = 60;
/// Notifikasi yang diperbarui lebih cepat dari ini, misalnya kemajuan unduhan, tetap dianggap notifikasi yang sama.
const SAME: i64 = 10;

struct Item {
    notice: Notice,
    from: Origin,
}
/// Cara mengenali notifikasinya lagi, untuk memperbarui atau menutupnya.
#[derive(Clone, PartialEq, Debug)]
enum Origin {
    /// Pengirim dan nomor urut panggilannya, yang disebut lagi dalam jawaban servernya.
    Call(String, u32),
    /// Nomor dari server notifikasinya.
    Server(u32),
    /// Aplikasi GTK di GNOME mengirim langsung ke desktopnya, dengan nomor aplikasi dan nama pilihannya sendiri.
    Gtk(String, String),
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
/// Semua notifikasi yang masih ada, terbaru lebih dulu; None bila gagal dibaca. Yang datang sebelum KCG Notch berjalan tidak ikut.
pub fn read() -> Option<Vec<Notice>> {
    listen().then(|| kept().all.iter().map(|i| i.notice.clone()).collect())
}
/// Menghapusnya juga dari desktopnya.
pub fn remove(ids: Vec<u32>) {
    spawn(move || {
        let gone: Vec<Item> = {
            let mut k = kept();
            k.changes += 1;
            k.all.extract_if(.., |i| ids.contains(&i.notice.id)).collect()
        };
        for i in gone {
            match i.from {
                Origin::Server(id) => drop(bus::send(Session, FACE, "/org/freedesktop/Notifications", FACE, "CloseNotification", &id)),
                Origin::Gtk(app, name) => drop(bus::send(Session, GTK, "/org/gtk/Notifications", GTK, "RemoveNotification", &(app, name))),
                Origin::Call(..) => {}
            }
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
        "type='method_call',interface='org.gtk.Notifications'",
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
    let head = m.header();
    match (m.message_type(), head.member().map(|n| n.as_str())) {
        (Kind::MethodCall, Some("Notify")) => {
            let from = Origin::Call(head.sender().map(|s| s.to_string()).unwrap_or_default(), m.primary_header().serial_num().get());
            if let Some((new, replaced)) = bus::take::<Sent>(m).and_then(common) {
                kept().add(new, &Origin::Server(replaced), from, clock::local());
            }
        }
        (Kind::MethodCall, Some("AddNotification")) => {
            if let Some((new, from)) = bus::take::<(String, String, HashMap<String, Hint>)>(m).and_then(gtk) {
                kept().add(new, &from.clone(), from, clock::local());
            }
        }
        (Kind::MethodCall, Some("RemoveNotification")) => {
            if let Some((app, name)) = bus::take::<(String, String)>(m) {
                kept().withdraw(&Origin::Gtk(app, name));
            }
        }
        // Jawaban servernya menyebut nomor notifikasinya.
        (Kind::MethodReturn, _) => {
            let (Some(serial), Some(to), Some(id)) = (head.reply_serial(), head.destination(), bus::take::<u32>(m)) else { return };
            let asked = Origin::Call(to.to_string(), serial.get());
            if let Some(i) = kept().all.iter_mut().find(|i| i.from == asked) {
                i.from = Origin::Server(id);
            }
        }
        // 2 ditutup pengguna, 3 ditarik lagi oleh aplikasinya. Yang hanya habis waktunya tetap dicatat.
        (Kind::Signal, _) => {
            if let Some((id, 2 | 3)) = bus::take::<(u32, u32)>(m) {
                kept().withdraw(&Origin::Server(id));
            }
        }
        _ => {}
    }
}

/// Aplikasi, nomor yang digantikan, ikon, judul, isi, tombol, keterangan tambahan, dan lama tampilnya.
type Sent = (String, u32, String, String, String, Vec<String>, HashMap<String, Hint>, i32);
/// Nama dan nomor aplikasinya, judul, lalu isinya.
type New = (String, String, String, String);

/// None untuk yang sementara, misalnya tampilan volume: itu bukan notifikasi untuk dibaca lagi.
fn common((app, replaced, _, title, body, _, hints, _): Sent) -> Option<(New, u32)> {
    let passing = matches!(hints.get("transient"), Some(Hint::Yes)) || hints.keys().any(|k| k.ends_with("synchronous"));
    if passing || app == "KCG Notch" {
        return None;
    }
    let said = if let Some(Hint::Text(t)) = hints.get("desktop-entry") { entries::find(t) } else { None };
    let owner = said.or_else(|| entries::get(&entries::of_window(&[], std::slice::from_ref(&app), ""))).or_else(|| entries::all().values().find(|e| e.name.eq_ignore_ascii_case(&app)).cloned());
    let (app, id) = owner.map_or((app, String::new()), |e| (e.name, entries::public(&e.id)));
    Some(((app, id, plain(&title), plain(&body)), replaced))
}
fn gtk((app, name, about): (String, String, HashMap<String, Hint>)) -> Option<(New, Origin)> {
    let text = |k: &str| if let Some(Hint::Text(t)) = about.get(k) { t.trim().to_owned() } else { String::new() };
    let (shown, id) = entries::find(&app).map_or((app.clone(), String::new()), |e| (e.name, entries::public(&e.id)));
    let body = Some(text("body")).filter(|b| !b.is_empty()).unwrap_or_else(|| plain(&text("markup-body")));
    Some(((shown, id, text("title"), body), Origin::Gtk(app, name)))
}

impl Kept {
    fn add(&mut self, (app, app_id, title, text): New, replaced: &Origin, from: Origin, at: i64) {
        if title.is_empty() && text.is_empty() {
            return;
        }
        let before = self.all.iter().position(|i| i.from == *replaced && *replaced != Origin::Server(0)).map(|at| self.all.remove(at));
        let id = match before.as_ref().filter(|b| at - b.notice.at < SAME) {
            Some(b) => b.notice.id,
            None => {
                self.next += 1;
                self.next
            }
        };
        let (title, text) = if title.is_empty() { (text, String::new()) } else { (title, text) };
        self.all.insert(0, Item { notice: Notice { id, app, app_id, title, text, at }, from });
        self.all.truncate(MOST);
        self.changes += 1;
    }
    fn withdraw(&mut self, which: &Origin) {
        let before = self.all.len();
        self.all.retain(|i| i.from != *which);
        self.changes += u32::from(self.all.len() != before);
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
        let mut add = |sent: Option<Sent>, serial: u32, at: i64| {
            if let Some((new, replaced)) = sent.and_then(common) {
                k.add(new, &Origin::Server(replaced), Origin::Call(":1.5".into(), serial), at);
            }
            // Jawaban servernya.
            k.all.iter_mut().filter(|i| i.from == Origin::Call(":1.5".into(), 7)).for_each(|i| i.from = Origin::Server(42));
            k.all.iter().map(|i| i.notice.clone()).collect::<Vec<_>>()
        };
        let all = add(Some(sent), 7, 100);
        assert_eq!((all[0].id, all[0].app.as_str(), all[0].title.as_str(), all[0].text.as_str()), (1, "Surat", "Judul", "isi"));
        for (app, hints) in [("x", HashMap::from([("transient", Value::from(true))])), ("x", HashMap::from([("x-canonical-private-synchronous", Value::from("volume"))])), ("KCG Notch", HashMap::new())] {
            assert_eq!(add(bus::take(&call(app, 0, "a", hints)), 8, 100).len(), 1, "yang sementara dan milik KCG Notch sendiri dilewati");
        }
        // Diperbarui dengan cepat berarti masih notifikasi yang sama; yang lama kemudian dianggap baru.
        let all = add(bus::take(&call("Surat", 42, "50%", HashMap::new())), 7, 105);
        assert_eq!((all.len(), all[0].id, all[0].title.as_str()), (1, 1, "50%"));
        let all = add(bus::take(&call("Surat", 42, "Selesai", HashMap::new())), 7, 200);
        assert_eq!((all.len(), all[0].id), (1, 2));
        k.withdraw(&Origin::Server(42));
        assert!(k.all.is_empty());
    }

    #[test]
    fn notifikasi_aplikasi_gtk() {
        let sent = |title: &str| {
            let about: HashMap<&str, Value> = [("title", Value::from(title)), ("body", Value::from("isi <b>apa adanya</b>")), ("priority", Value::from("high"))].into();
            let m = Message::method_call("/org/gtk/Notifications", "AddNotification").unwrap().build(&("org.gnome.clocks", "alarm", about)).unwrap();
            bus::take(&m).and_then(gtk).unwrap()
        };
        let mut k = Kept { on: true, changes: 0, next: 0, all: vec![] };
        for (title, at) in [("Bangun", 100), ("Bangun lagi", 160)] {
            let (new, from) = sent(title);
            k.add(new, &from.clone(), from, at);
        }
        assert_eq!(k.all.iter().map(|i| (i.notice.app.as_str(), i.notice.title.as_str(), i.notice.text.as_str())).collect::<Vec<_>>(), [("org.gnome.clocks", "Bangun lagi", "isi <b>apa adanya</b>")]);
        k.withdraw(&Origin::Gtk("org.gnome.clocks".into(), "alarm".into()));
        assert!(k.all.is_empty() && k.changes == 3);
    }
}
