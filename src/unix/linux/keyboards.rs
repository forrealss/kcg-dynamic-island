//! Susunan papan ketik yang terpasang, dan yang sedang dipakai. Di X11 lewat XKB; di Wayland lewat Plasma atau setelan GNOME.
use super::{
    bus::{self, Session},
    desktop::{self, Gnome, Kde},
    x11::{Server, on_wayland, side},
};
pub use crate::shared::keyboards::*;
use std::{
    fs,
    sync::{Mutex, OnceLock, mpsc::channel},
    thread::spawn,
};
use x11rb::{
    connection::Connection as _,
    protocol::{
        xkb::{self, ConnectionExt as _},
        xproto::ModMask,
    },
};

pub fn count() -> usize {
    if let Some(x) = group_keeper() { codes(x).len() } else { watched().0.len() }
}
pub fn all() -> Vec<Keyboard> {
    let Some(x) = group_keeper() else { return watched().0 };
    codes(x).iter().enumerate().map(|(i, (layout, variant))| describe(i, layout, variant)).collect()
}
/// Di Linux semua jendela memakai susunan yang sama.
pub fn current(_window: isize) -> Option<Keyboard> {
    let Some(x) = group_keeper() else {
        let (all, now) = watched();
        return all.get(now).cloned();
    };
    let now = x.conn.xkb_get_state(xkb::ID::USE_CORE_KBD.into()).ok()?.reply().ok()?.group;
    let i = usize::from(u8::from(now));
    codes(x).get(i).map(|(layout, variant)| describe(i, layout, variant))
}
pub fn choose(_window: isize, layout: isize) {
    let Ok(i) = u8::try_from(layout) else { return };
    if let Some(x) = group_keeper() {
        let none = ModMask::from(0u16);
        let _ = x.conn.xkb_latch_lock_state(xkb::ID::USE_CORE_KBD.into(), none, none, true, xkb::Group::from(i), none, false, 0);
        let _ = x.conn.flush();
    } else if desktop::now() == Kde {
        bus::send(Session, PLASMA, LAYOUTS, FACE, "setLayout", &u32::from(i));
    }
}

/// Server X11 yang memegang susunannya; None di Wayland.
fn group_keeper() -> Option<&'static Server> {
    static READY: OnceLock<bool> = OnceLock::new();
    let x = side().filter(|_| !on_wayland())?;
    READY.get_or_init(|| x.conn.xkb_use_extension(1, 0).ok().and_then(|c| c.reply().ok()).is_some_and(|r| r.supported)).then_some(x)
}
/// Kode susunan dan variannya, menurut urutan kelompoknya.
fn codes(x: &Server) -> Vec<(String, String)> {
    parse(&x.text(x.root, "_XKB_RULES_NAMES"))
}
/// Aturan, model, susunan, varian, dan pilihan, dipisah byte kosong: "evdev", "pc105", "us,ru", ",phonetic", "".
fn parse(text: &str) -> Vec<(String, String)> {
    let parts: Vec<&str> = text.split('\0').collect();
    let mut variants = parts.get(3).copied().unwrap_or_default().split(',');
    parts.get(2).copied().unwrap_or_default().split(',').filter(|l| !l.is_empty()).map(|l| (l.to_owned(), variants.next().unwrap_or_default().to_owned())).collect()
}
fn describe(i: usize, layout: &str, variant: &str) -> Keyboard {
    static NAMES: OnceLock<String> = OnceLock::new();
    let names = NAMES.get_or_init(|| ["evdev", "base"].iter().find_map(|n| fs::read_to_string(format!("/usr/share/X11/xkb/rules/{n}.lst")).ok()).unwrap_or_default());
    Keyboard { layout: i as isize, name: name_of(names, layout, variant), short: short(layout) }
}
/// Nama lengkapnya dari daftar milik sistemnya, misalnya "  us   English (US)" atau "  dvorak   us: English (Dvorak)".
fn name_of(list: &str, layout: &str, variant: &str) -> String {
    let rows = |section: &'static str| list.lines().skip_while(move |l| l.trim() != section).skip(1).take_while(|l| !l.starts_with('!')).filter_map(|l| l.trim().split_once(char::is_whitespace)).map(|(k, v)| (k, v.trim()));
    let special = rows("! variant").filter(|r| !variant.is_empty() && r.0 == variant).find_map(|r| r.1.strip_prefix(layout)?.strip_prefix(':').map(str::trim));
    special.or_else(|| rows("! layout").find(|r| r.0 == layout).map(|r| r.1)).map_or_else(|| layout.to_uppercase(), str::to_owned)
}
/// Dua huruf bahasanya. Kode susunannya sendiri memakai kode negara.
fn short(layout: &str) -> String {
    let known = match layout {
        "us" | "gb" | "au" | "nz" | "za" | "ie" | "cm" | "ng" => "EN",
        "latam" => "ES",
        "br" => "PT",
        "jp" => "JA",
        "kr" => "KO",
        "cn" | "tw" => "ZH",
        "ara" | "eg" | "iq" | "ma" | "sy" | "dz" => "AR",
        "ir" => "FA",
        "il" => "HE",
        "gr" => "EL",
        "ua" => "UK",
        "cz" => "CS",
        "dk" => "DA",
        "se" => "SV",
        "rs" => "SR",
        "si" => "SL",
        "ee" => "ET",
        "vn" => "VI",
        "in" => "HI",
        "pk" => "UR",
        "by" => "BE",
        "ge" => "KA",
        "am" => "HY",
        "kz" => "KK",
        "my" => "MS",
        "at" | "ch" => "DE",
        _ => return layout.chars().take(2).collect::<String>().to_uppercase(),
    };
    known.to_owned()
}

// ---------------------------------------------------------------- Wayland

const PLASMA: &str = "org.kde.keyboard";
const LAYOUTS: &str = "/Layouts";
const FACE: &str = "org.kde.KeyboardLayouts";
const GNOME: &str = "org.gnome.desktop.input-sources";

/// Semua susunan dan yang sedang dipakai. Dibaca lagi hanya saat desktopnya mengabarkan perubahan.
fn watched() -> (Vec<Keyboard>, usize) {
    static NOW: Mutex<(Vec<Keyboard>, usize)> = Mutex::new((vec![], 0));
    static STARTED: OnceLock<()> = OnceLock::new();
    let store = |new| {
        if let Ok(mut n) = NOW.lock() {
            *n = new;
        }
    };
    STARTED.get_or_init(|| {
        if cfg!(test) || !matches!(desktop::now(), Kde | Gnome) {
            return;
        }
        spawn(move || {
            let (to, from) = channel();
            bus::listen(Session, &["type='signal',interface='org.kde.KeyboardLayouts'", "type='signal',interface='ca.desrt.dconf.Writer',member='Notify'"], move |m| {
                let setting = m.header().member().is_some_and(|n| n.as_str() == "Notify");
                if !setting || bus::take::<(String, Vec<String>, String)>(m).is_some_and(|(path, ..)| path.contains("/input-sources")) {
                    let _ = to.send(());
                }
            });
            loop {
                store(if desktop::now() == Kde { of_plasma() } else { of_gnome() });
                if from.recv().is_err() {
                    return;
                }
                from.try_iter().for_each(drop);
            }
        });
    });
    NOW.lock().map(|n| n.clone()).unwrap_or_default()
}
fn of_plasma() -> (Vec<Keyboard>, usize) {
    let all: Vec<(String, String, String)> = bus::ask(Session, PLASMA, LAYOUTS, FACE, "getLayoutsList", &()).unwrap_or_default();
    let now = bus::ask::<u32, _>(Session, PLASMA, LAYOUTS, FACE, "getLayout", &()).unwrap_or(0);
    (all.into_iter().enumerate().map(|(i, (code, _, name))| Keyboard { layout: i as isize, name, short: short(&code) }).collect(), now as usize)
}
/// GNOME mencatat susunan yang terakhir dipakai di urutan pertama daftar riwayatnya.
fn of_gnome() -> (Vec<Keyboard>, usize) {
    let read = |key: &str| desktop::setting(GNOME, key).map(|t| sources(&t)).unwrap_or_default();
    let (all, recent) = (read("sources"), read("mru-sources"));
    let now = recent.first().and_then(|r| all.iter().position(|a| a == r)).unwrap_or(0);
    let made = all.iter().enumerate().map(|(i, (kind, id))| {
        let (layout, variant) = id.split_once('+').unwrap_or((id, ""));
        if kind == "xkb" { describe(i, layout, variant) } else { Keyboard { layout: i as isize, name: id.clone(), short: id.chars().take(2).collect::<String>().to_uppercase() } }
    });
    (made.collect(), now)
}
/// "[('xkb', 'us'), ('ibus', 'libpinyin')]"
fn sources(text: &str) -> Vec<(String, String)> {
    desktop::items(text).chunks_exact(2).map(|p| (p[0].clone(), p[1].clone())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn susunan_dari_xkb_dan_gnome() {
        assert_eq!(parse("evdev\0pc105\0us,ru,id\0,phonetic\0grp:alt_shift_toggle\0"), [("us".into(), String::new()), ("ru".into(), "phonetic".into()), ("id".into(), String::new())]);
        assert!(parse("").is_empty());
        assert_eq!(sources("[('xkb', 'us'), ('xkb', 'ru+phonetic')]"), [("xkb".into(), "us".into()), ("xkb".into(), "ru+phonetic".into())]);
    }

    #[test]
    fn nama_dan_singkatannya() {
        let list = "! model\n  pc105           Generic 105-key PC\n\n! layout\n  us              English (US)\n  ru              Russian\n\n! variant\n  dvorak          us: English (Dvorak)\n  phonetic        ru: Russian (phonetic)\n\n! option\n  us              salah\n";
        assert_eq!([name_of(list, "us", ""), name_of(list, "us", "dvorak"), name_of(list, "ru", "phonetic"), name_of(list, "us", "phonetic"), name_of(list, "zz", "")], ["English (US)", "English (Dvorak)", "Russian (phonetic)", "English (US)", "ZZ"]);
        assert_eq!([short("us"), short("id"), short("latam"), short("ru")], ["EN", "ID", "ES", "RU"]);
    }
}
