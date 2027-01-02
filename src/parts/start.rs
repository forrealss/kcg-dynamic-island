//! Sematan di baris teratas Spotlight dan logo tombol Mulai, beserta bagian "Menu Mulai" di Pengaturan.
//! Isi awal sematannya sama dengan Menu Mulai bawaan sistemnya.
use super::Part;
use crate::{
    app::App,
    core::{
        docking::{AppMatch, FOLDER, KnownApp},
        start,
    },
    lang::t,
    news::News,
    options::{List, Rows},
    settings::{DockItem, StartLogo},
    win::{apps, shell, shortcuts, user},
};
use std::{any::Any, collections::HashSet};

struct Pins(Vec<DockItem>);

#[derive(Default)]
pub struct Start {
    seeding: bool,
}

impl Start {
    /// Hanya bekerja sekali; membaca sematan Windows bisa beberapa detik.
    fn seed(&mut self, a: &App) {
        if a.set.start_seeded || self.seeding || cfg!(test) {
            return;
        }
        self.seeding = true;
        let (link, folder) = (a.link(), a.store().0.clone());
        std::thread::spawn(move || {
            crate::win::com_alone();
            let all: Vec<KnownApp> = apps::installed().into_iter().map(|x| KnownApp { name: x.name, target: x.target, path: x.path }).collect();
            let known = AppMatch::new(all.iter().cloned());
            let mut seen = HashSet::new();
            let pins = start::read_layout(&user::start_layout(&folder)).into_iter().filter_map(|p| resolve(&p, &known, &all)).filter(|i| seen.insert(i.target.to_lowercase())).collect();
            link.send(News::Part("mulai", Box::new(Pins(pins))));
        });
    }
}

/// Aplikasi untuk sebuah sematan Windows; None bila sudah tidak terpasang.
fn resolve(pin: &start::StartPin, known: &AppMatch, all: &[KnownApp]) -> Option<DockItem> {
    if !pin.id.is_empty() {
        let target = format!("{FOLDER}{}", pin.id);
        return all.iter().find(|x| x.target.eq_ignore_ascii_case(&target)).map(|x| DockItem::app(&x.name, &x.target));
    }
    let file = start::expand(&pin.link);
    if !std::path::Path::new(&file).exists() {
        return None;
    }
    let link = shortcuts::read(&file);
    Some(known.pin(&link.name, &link.path, &link.id, &link.target, &link.arguments))
}

impl Part for Start {
    fn name(&self) -> &'static str {
        "mulai"
    }
    fn act(&mut self, a: &mut App, what: &str, _n: i64, _now: f64) {
        match what {
            "ambil" => self.seed(a),
            "tambah" => a.pick_app(|a, item| a.change(|s| s.start_pins.push(DockItem::app(&item.name, &item.target)))),
            "ulang" => {
                a.change(|s| (s.start_pins, s.start_seeded) = (vec![], false));
                a.say(t("Sematannya diambil saat Spotlight dibuka lagi."), None);
            }
            "gambar" => {
                if let Some(p) = shell::pick_file(a.options_hwnd(), &t("Pilih gambar"), (&t("Gambar"), "*.svg;*.png;*.ico;*.webp;*.jpg")) {
                    a.change(|s| s.start_image = p);
                }
            }
            _ => {}
        }
    }
    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, _now: f64) {
        if let Ok(pins) = news.downcast::<Pins>() {
            self.seeding = false;
            a.change(|s| {
                s.start_seeded = true;
                if s.start_pins.is_empty() {
                    s.start_pins = pins.0;
                }
            });
        }
    }

    fn sections(&self) -> &'static [&'static str] {
        &["Menu Mulai"]
    }
    fn rows(&self, a: &App, _section: &str, r: &mut Rows) {
        let s = &a.set;
        r.head("Menu Mulai");
        r.call("Aplikasi tersemat, semua aplikasi, dan pencarian", "Buka", ("spotlight", "buka", 0));
        r.note("Tombol Menu Mulai di Dock dan bar atas membuka Spotlight.");
        r.choice("Logo tombol", &[("KCG Notch", StartLogo::Lekuk), ("Windows", StartLogo::Windows), ("Kisi titik", StartLogo::Grid), ("Gambar sendiri", StartLogo::Image)], s.start_logo, |s, v| s.start_logo = v);
        if s.start_logo == StartLogo::Image {
            let name = s.start_image.rsplit(['\\', '/']).next().unwrap_or_default();
            r.call(if name.is_empty() { t("Gambar logo") } else { name.to_owned() }, if name.is_empty() { "Pilih gambar" } else { "Ganti gambar" }, ("mulai", "gambar", 0));
        }
        r.head("Sematan");
        for (i, p) in s.start_pins.iter().enumerate() {
            r.listed(&p.name, List::Pins, i, |s, i| drop(s.start_pins.remove(i)));
        }
        r.call("Aplikasi, berkas, folder, atau alamat web", "Tambah sematan", ("mulai", "tambah", 0));
        r.call("Samakan dengan Menu Mulai Windows", "Ambil ulang", ("mulai", "ulang", 0));
    }
}

#[cfg(test)]
mod tests {
    use super::{super::trial, *};
    use crate::core::start::StartPin;

    #[test]
    fn sematan_windows_dicocokkan_dengan_aplikasinya() {
        let app = |n: &str| KnownApp { name: n.into(), target: format!("{FOLDER}{n}"), path: String::new() };
        let all = [app("Toko"), app("Chrome")];
        let known = AppMatch::new(all.iter().cloned());
        let of = |id: &str, link: &str| resolve(&StartPin { id: id.into(), link: link.into() }, &known, &all).map(|i| i.name);
        assert_eq!((of("chrome", ""), of("Dicopot", ""), of("", r"Z:\tidak\ada.lnk")), (Some("Chrome".into()), None, None));
    }

    #[test]
    fn sematan_yang_diambil_tidak_menimpa_pilihan_pengguna() {
        trial("mulai", |a| {
            let hear = |a: &mut App| a.with::<Start>(|s, a| s.heard(a, Box::new(Pins(vec![DockItem::app("Word", "word")])), 0.0));
            hear(a);
            assert!(a.set.start_seeded && a.set.start_pins[0].name == "Word");
            a.change(|s| s.start_pins = vec![DockItem::app("Figma", "figma")]);
            hear(a);
            assert_eq!(a.set.start_pins[0].name, "Figma");
            a.order(("mulai", "ulang", 0));
            assert!(!a.set.start_seeded && a.set.start_pins.is_empty());
        });
    }
}
