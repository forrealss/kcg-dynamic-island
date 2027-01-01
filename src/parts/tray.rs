//! Menu ikon HanzDeck di dekat jam Windows.
use super::{Call, Part, menu::Item};
use crate::{
    Act, Page,
    app::App,
    lang::t,
    settings::{NotchTrigger, RATES},
    win::window,
};

#[derive(Default)]
pub struct TrayMenu;

const NAME: &str = "nampan";

fn items(a: &App) -> Vec<Item> {
    let s = &a.set;
    let new = |label: &str, call: Call| Item::new("", t(label), call);
    let page = |p: Page| ("app", "halaman", p as i64);
    let mut all = vec![
        new("Sematkan / lepas notch", (NAME, "sematkan", 0)),
        new("Pengaturan…", ("app", "pengaturan", 0)),
        new("Cari", page(Page::Search)),
        new("Tanya AI", page(Page::Chat)),
        new("Tangkap layar", ("tangkap", "pilih", 0)),
        Item::pick(t("Mode tenang"), s.quiet_mode, (NAME, "tenang", 0)),
        Item::pick(t("Tampilkan widget"), s.widgets_on, ("widget", "ganti", 0)),
    ];
    if s.floating_lyrics {
        // Lirik yang terkunci tembus klik, jadi kuncinya harus bisa dibuka dari luar jendelanya.
        all.push(new(if s.floating_lyrics_locked { "Buka kunci lirik melayang" } else { "Kunci lirik melayang" }, ("lirik", "ganti-kunci", 0)));
    }
    all.push(new("Layar siaga", ("siaga", "tampilkan", 0)));
    let by = [("Arahkan mouse", NotchTrigger::Hover), ("Klik", NotchTrigger::Click)];
    all.push(Item::group("", t("Buka dengan"), by.iter().enumerate().map(|(i, (label, v))| Item::pick(t(label), s.trigger == *v, (NAME, "buka", i as i64))).collect()));
    let rates = [None].into_iter().chain(RATES.map(Some));
    all.push(Item::group("", t("FPS animasi"), rates.map(|r| Item::pick(r.map_or_else(|| t("Otomatis"), |r| r.to_string()), s.fps == r, (NAME, "fps", r.unwrap_or(0) as i64))).collect()));
    all.extend([Item::line(), new("Tutup HanzDeck", (NAME, "tutup", 0))]);
    all
}

/// Ikonnya diklik kanan; menunya menjauhi tepi layar yang terdekat.
pub fn open(a: &mut App) {
    let (x, y) = window::cursor();
    let up = window::monitors().iter().find(|m| x >= m.left && x < m.left + m.w && y >= m.top && y < m.top + m.h).is_none_or(|m| y > m.top + m.h / 2);
    a.open_menu(items(a), (x, y), up);
}

impl Part for TrayMenu {
    fn name(&self) -> &'static str {
        NAME
    }
    fn act(&mut self, a: &mut App, what: &str, n: i64, _now: f64) {
        match what {
            "sematkan" => a.act(Act::Pin),
            "tenang" => a.change(|s| s.quiet_mode = !s.quiet_mode),
            "buka" => a.change(|s| s.trigger = if n == 1 { NotchTrigger::Click } else { NotchTrigger::Hover }),
            "fps" => a.change(|s| s.fps = (n > 0).then_some(n as i32)),
            "tutup" => a.finish(),
            _ => {}
        }
    }
}

/// Menunya, lalu kedua anak menunya.
#[cfg(test)]
pub fn photos(a: &mut App, save: &dyn Fn(&crate::gfx::Surface, &str)) {
    let (set, all) = (a.set.clone(), |a: &App| items(a));
    a.set.quiet_mode = true;
    let menu = all(a);
    for (i, list) in [vec![menu.clone()], menu.into_iter().map(|i| i.sub).filter(|s| !s.is_empty()).collect()].concat().into_iter().enumerate() {
        a.open_menu(list, (100, 100), false);
        a.menu_photos().iter().for_each(|s| save(s, &format!("tray-menu-{}", i + 1)));
    }
    a.open_menu(vec![], (0, 0), false);
    a.set = set;
}

#[cfg(test)]
mod tests {
    use super::{super::trial, *};

    fn pick(a: &App, path: &[&str]) -> Item {
        let (mut list, mut found) = (items(a), None);
        for label in path {
            let item = list.into_iter().find(|i| i.label == *label).unwrap();
            list = item.sub.clone();
            found = Some(item);
        }
        found.unwrap()
    }

    #[test]
    fn isi_menu_dan_perintahnya() {
        trial("nampan", |a| {
            let labels = |a: &App| items(a).into_iter().map(|i| i.label).collect::<Vec<_>>();
            assert_eq!(labels(a), ["Sematkan / lepas notch", "Pengaturan…", "Cari", "Tanya AI", "Tangkap layar", "Mode tenang", "Tampilkan widget", "Layar siaga", "Buka dengan", "FPS animasi", "", "Tutup HanzDeck"]);
            a.change(|s| s.floating_lyrics = true);
            assert_eq!(labels(a)[7], "Kunci lirik melayang");
            a.order(pick(a, &["Kunci lirik melayang"]).call.unwrap());
            assert!(a.set.floating_lyrics_locked && labels(a)[7] == "Buka kunci lirik melayang");

            a.order(pick(a, &["Sematkan / lepas notch"]).call.unwrap());
            assert!(a.pinned());
            a.order(pick(a, &["Sematkan / lepas notch"]).call.unwrap());
            assert!(!a.pinned());
            for label in ["Mode tenang", "Tampilkan widget"] {
                let on = pick(a, &[label]).on;
                a.order(pick(a, &[label]).call.unwrap());
                assert_ne!(pick(a, &[label]).on, on, "{label}");
            }
            assert!(pick(a, &["Buka dengan", "Arahkan mouse"]).on);
            a.order(pick(a, &["Buka dengan", "Klik"]).call.unwrap());
            assert!(a.set.trigger == NotchTrigger::Click && pick(a, &["Buka dengan", "Klik"]).on);
            assert_eq!(pick(a, &["FPS animasi"]).sub.iter().map(|i| i.label.as_str()).collect::<Vec<_>>(), ["Otomatis", "30", "60", "120", "144"]);
            a.order(pick(a, &["FPS animasi", "120"]).call.unwrap());
            assert!(a.set.fps == Some(120) && pick(a, &["FPS animasi", "120"]).on && !pick(a, &["FPS animasi", "Otomatis"]).on);
            a.order(pick(a, &["FPS animasi", "Otomatis"]).call.unwrap());
            assert_eq!(a.set.fps, None);
            a.order(pick(a, &["Cari"]).call.unwrap());
            assert!(a.is_open(Page::Search));
            // Semua perintahnya punya penerima.
            for i in items(a).into_iter().flat_map(|i| [vec![i.clone()], i.sub].concat()) {
                assert!(i.call.is_none_or(|c| c.0 == "app" || a.parts.iter().flatten().any(|p| p.name() == c.0)), "{}", i.label);
            }
        });
    }
}
