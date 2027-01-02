//! Berbagi setelan lewat satu baris kode untuk obrolan: barisnya di Pengaturan, bagian Umum, dan perintahnya.
use super::{Part, dock};
use crate::{
    app::App,
    core::layout::{self, Problem},
    lang::t,
    options::Rows,
    settings::DockItem,
    win::{
        apps::{self, Installed},
        shell,
    },
};
use std::collections::HashMap;

#[derive(Default)]
pub struct Sharing;

pub fn rows(r: &mut Rows) {
    r.head("Bagikan setelan lewat kode");
    r.call("Salin kode setelan ini", "Salin kode", ("bagikan", "salin", 0));
    r.call("Pakai kode dari teman", "Tempel kode", ("bagikan", "tempel", 0));
    r.note("Kirim kodenya lewat obrolan, lalu teman Anda menempelnya di sini. Wallpaper, lokasi, kalender, catatan, API key, dan berkas pribadi tidak ikut.");
}

/// Memakai kode di dalam pesan ini. `taskbar` adalah aplikasi yang akan mengisi Dock yang belum pernah dinyalakan;
/// itu juga dihitung milik penerima.
fn take(a: &mut App, text: &str, all: &[Installed], taskbar: Vec<DockItem>) {
    let mut names: HashMap<String, &str> = HashMap::new();
    for x in all {
        names.entry(x.target.to_lowercase()).or_insert(&x.name);
    }
    let (before, mut mine) = (a.set.clone(), a.set.clone());
    let new: Vec<DockItem> = taskbar.into_iter().filter(|t| mine.dock_items.iter().all(|i| !i.target.eq_ignore_ascii_case(&t.target))).collect();
    mine.dock_items.splice(0..0, new);
    match layout::read_code(text, &mine, &|target| names.get(&target.to_lowercase()).map(|n| (*n).to_owned())) {
        Ok(next) => {
            a.change(|s| *s = next);
            a.say(t("Setelan dari kode dipakai. Aplikasi yang tidak ada di komputer ini dilewati."), Some(before));
        }
        Err(why) => a.say(
            t(match why {
                Problem::Missing => "Tidak ada kode setelan di clipboard. Salin pesannya dulu, lalu coba lagi.",
                Problem::Broken => "Kodenya tidak utuh. Minta dikirim ulang, lalu salin seluruhnya.",
                Problem::Newer => "Kode ini dibuat versi KCG Notch yang lebih baru. Perbarui dulu aplikasinya.",
            }),
            None,
        ),
    }
}

impl Part for Sharing {
    fn name(&self) -> &'static str {
        "bagikan"
    }
    fn act(&mut self, a: &mut App, what: &str, _n: i64, _now: f64) {
        match what {
            "salin" => {
                let s = a.set.clone();
                a.background(move || layout::write_code(&s), |a, code| {
                    let done = code.is_some_and(|c| a.copy(&c));
                    a.say(t(if done { "Kode disalin. Tempel di obrolan untuk dikirim." } else { "Clipboard sedang dipakai aplikasi lain. Coba lagi." }), None);
                });
            }
            "tempel" => {
                let (folder, seeded, text) = (a.folder(), a.set.dock_seeded, if cfg!(test) { String::new() } else { shell::paste(a.hwnd()) });
                a.on_shell(move || (apps::installed(), if seeded { vec![] } else { dock::taskbar_items(&folder) }), move |a, (all, taskbar)| take(a, &text, &all, taskbar));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{super::trial, *};
    use crate::{options::SECTIONS, settings::Settings};

    #[test]
    fn kode_teman_dipakai_lalu_diurungkan() {
        trial("bagikan", |a| {
            let app = |n: &str, t: &str| DockItem::app(n, &format!("{}{t}", apps::FOLDER));
            let friend = Settings { accent: "#BF5AF2".into(), dock_size: 60, dock_items: vec![app("x", "Chrome"), app("x", "Lain")], ..Default::default() };
            let code = layout::write_code(&friend).unwrap();
            let all = [Installed { name: "Google Chrome".into(), target: format!("{}chrome", apps::FOLDER), path: String::new() }];
            a.open_options(Some(SECTIONS[0].title));
            a.change(|s| s.dock_items = vec![app("Milikku", "Milikku")]);
            let before = a.set.clone();
            take(a, "halo", &all, vec![]);
            assert_eq!(a.set, before);
            assert_eq!(a.options_said(), Some(("Tidak ada kode setelan di clipboard. Salin pesannya dulu, lalu coba lagi.", false)));
            take(a, &format!("nih {code}"), &all, vec![app("Dari taskbar", "Taskbar"), app("Milikku", "Milikku")]);
            assert_eq!((a.set.accent.as_str(), a.set.dock_size), ("#BF5AF2", 60));
            assert_eq!(a.set.dock_items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["Google Chrome", "Dari taskbar", "Milikku"]);
            assert_eq!(a.options_said(), Some(("Setelan dari kode dipakai. Aplikasi yang tidak ada di komputer ini dilewati.", true)));
            a.undo_options();
            assert_eq!(a.set, before);
        });
    }
}
