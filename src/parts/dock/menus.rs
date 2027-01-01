//! Panel yang muncul dari Dock: menu klik kanan, isi grup, dan unduhan terbaru.
use super::{
    Dock, Shared, actions,
    window::{Tile, Window},
};
use crate::{
    Page,
    app::App,
    clock,
    core::{
        culture,
        dock::{self, BROWSERS, Profile},
        docking::{file_name, separate},
    },
    geom::rect,
    gfx::Txt,
    lang::{f, t},
    parts::{
        dock_icons::{self, dock_icon},
        flyout::{Beside, Sheet, Spot},
        running::{Running, RunningApp},
    },
    settings::{DockItem, DockKind},
    win::{appwindows, apps, drop, icons, media, places, shell, window},
};
use std::{
    cell::RefCell,
    collections::HashSet,
    path::{Path, PathBuf},
    rc::Rc,
    time::SystemTime,
};
use windows::Win32::{
    Foundation::HWND,
    UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_SHIFT},
};

const MOST_WINDOWS: usize = 8;
const MOST_FILES: usize = 9;

/// Menu klik kanan sebuah ikon, atau alas Dock-nya.
pub fn open(a: &mut App, shared: &mut Shared, w: &Window, id: Option<u64>) {
    let tile = id.and_then(|id| w.tile(id)).cloned();
    shared.peek.close(a);
    let (device, empty) = (w.device().to_owned(), !shared.trash_full);
    let program = tile.as_ref().map_or(String::new(), |t| program(a, t));
    let facts = Rc::new(Facts { browsers: profiles(a, tile.as_ref(), &program), program, device: device.clone(), empty, closed: RefCell::default() });
    a.open_flyout(w.beside(tile.as_ref().map(|t| t.id)), 268.0, move |a, s| fill(a, s, tile.as_ref(), &facts));
    shared.menu = Some(device);
}

/// Yang dibaca sekali saat menunya dibuka.
struct Facts {
    device: String,
    program: String,
    browsers: Vec<Profile>,
    /// Tempat Sampah kosong.
    empty: bool,
    /// Jendela yang baru saja ditutup dari menu ini.
    closed: RefCell<HashSet<isize>>,
}

fn is_web(tile: &Tile) -> bool {
    tile.pin.as_ref().is_some_and(|p| p.target.contains("_crx_")) || tile.running.as_ref().is_some_and(|r| r.app.target.contains("_crx_"))
}
fn program(a: &App, tile: &Tile) -> String {
    tile.running.as_ref().map(|r| r.app.path.clone()).filter(|p| !p.is_empty()).unwrap_or_else(|| tile.pin.as_ref().map_or(String::new(), |p| actions::program_of(a, &p.target)))
}
fn profiles(a: &App, tile: Option<&Tile>, program: &str) -> Vec<Profile> {
    if !a.set.dock_profiles || cfg!(test) || tile.is_none_or(|t| t.kind() != DockKind::App || is_web(t)) {
        return vec![];
    }
    let name = file_name(program);
    let list = BROWSERS.iter().filter(|b| b.0.eq_ignore_ascii_case(name)).find_map(|b| std::fs::read_to_string(Path::new(&std::env::var_os(b.1)?).join(b.2)).ok());
    let all = list.map_or(vec![], |text| dock::profiles(&text));
    if all.len() < 2 { vec![] } else { all.into_iter().take(8).collect() }
}

fn fill(a: &App, s: &mut Sheet, tile: Option<&Tile>, x: &Rc<Facts>) {
    if let Some(tile) = tile.filter(|t| t.kind() != DockKind::Separator) {
        s.title(tile.title(a));
    }
    match tile.map(|tile| (tile, tile.kind())) {
        Some((tile, DockKind::App)) => app(s, tile, x),
        Some((Tile { pin: Some(pin), at, .. }, DockKind::Group)) => {
            let (group, near) = (pin.clone(), *at);
            s.sub("\u{E8AC}", t("Ubah nama"), move |_, s| rename(s, &group, near));
            let group = pin.clone();
            s.item("\u{E70F}", t("Pisahkan isinya"), move |a| {
                actions::change(a, |items| {
                    if let Some(i) = actions::place_of(items, &group, near) {
                        items.splice(i..=i, group.items.clone());
                    }
                });
            });
        }
        Some((_, DockKind::Trash)) => {
            s.item("\u{E8E5}", t("Buka"), |_| apps::open(places::RECYCLE_BIN, ""));
            s.item("\u{E74D}", t("Kosongkan Tempat Sampah"), |a| {
                let hwnd = a.hwnd().0 as isize;
                a.on_shell(move || places::empty_recycle_bin(HWND(hwnd as *mut _)), |a, ()| a.with::<Dock>(|d, a| d.check_trash(a)));
            })
            .enabled(!x.empty);
        }
        Some((_, DockKind::Downloads)) => {
            s.item("\u{E8E5}", t("Buka folder Unduhan"), |_| apps::open(&places::downloads(), ""));
        }
        Some((_, DockKind::Player)) => player(a, s),
        Some((_, DockKind::Start)) => {
            s.item("\u{E713}", t("Pengaturan Windows"), |_| apps::open("ms-settings:", ""));
            s.item("\u{E9D9}", t("Pengelola Tugas"), |_| apps::open("taskmgr.exe", ""));
            s.item("\u{E756}", t("Terminal"), |_| apps::open("wt.exe", ""));
            s.sub("\u{E7E8}", t("Daya"), |_, s| s.power());
            s.item("\u{E115}", t("Pengaturan Menu Mulai"), |a| a.open_options(Some("Menu Mulai")));
        }
        None | Some((_, DockKind::Separator)) => {
            s.item("\u{E710}", t("Tambah aplikasi"), add_app);
            let near = tile.map(|t| t.at + 1);
            s.item(dock::icon(DockKind::Separator), t("Tambah pemisah"), move |a| actions::change(a, |items| *items = separate(items, near.unwrap_or(items.len()))));
        }
        _ => {}
    }
    s.line();
    if let Some(Tile { pin: Some(pin), at, .. }) = tile {
        let (pin, near) = (pin.clone(), *at);
        s.item("\u{E77A}", t("Lepas dari Dock"), move |a| actions::unpin(a, &pin, near));
    }
    s.item("\u{E713}", t("Pengaturan Dock"), |a| a.open_options(Some("Dock")));
}

fn app(s: &mut Sheet, tile: &Tile, x: &Rc<Facts>) {
    let all = tile.windows();
    for w in all.iter().take(MOST_WINDOWS).filter(|w| !x.closed.borrow().contains(&w.hwnd)) {
        let (hwnd, x) = (w.hwnd, x.clone());
        s.item(if w.minimized { "\u{E921}" } else { "\u{E737}" }, &w.title, move |_| appwindows::activate(hwnd)).close(move |a| {
            if a.close_windows(&[hwnd]) {
                x.closed.borrow_mut().insert(hwnd);
            }
        });
    }
    if all.len() > MOST_WINDOWS {
        s.note(f("dan {0} jendela lain", &[&(all.len() - MOST_WINDOWS)]));
    }
    if !all.is_empty() {
        s.line();
    }
    let (device, id) = (x.device.clone(), tile.id);
    s.item("\u{E78B}", t(if all.is_empty() { "Buka" } else { "Jendela baru" }), move |a| a.with::<Dock>(|d, a| d.launch(a, &device, id)));
    for p in &x.browsers {
        let (program, argument) = (x.program.clone(), p.argument.clone());
        s.item("\u{E77B}", f("Buka sebagai {0}", &[&p.name]), move |_| apps::open(&program, &argument));
    }
    if x.program.to_lowercase().ends_with(".exe") && !is_web(tile) && (cfg!(test) || Path::new(&x.program).exists()) {
        let program = x.program.clone();
        s.item("\u{E838}", t("Buka lokasi berkas"), move |_| apps::open("explorer.exe", &format!("/select,\"{program}\"")));
    }
    s.line();
    if let Some(pin) = &tile.pin {
        let near = tile.at;
        let own = pin.clone();
        s.item("\u{E8B9}", t("Ganti ikon"), move |a| {
            let (own, owner) = (own.clone(), a.hwnd().0 as isize);
            let pick = move || {
                let kinds = dock_icons::TYPES.map(|k| format!("*.{k}")).join(";");
                shell::pick_file(HWND(owner as *mut _), &t("Pilih ikon"), (&t("Ikon dan gambar"), &kinds))
            };
            // Di thread lain, supaya Dock dan notch tetap bergerak selama dialognya terbuka.
            a.on_shell(pick, move |a, file| {
                if let Some(file) = file {
                    actions::replace(a, &own, near, Some(DockItem { icon: file, ..own.clone() }));
                }
            });
        });
        if !pin.icon.is_empty() {
            let own = pin.clone();
            s.item("\u{E7A7}", t("Pakai ikon asli"), move |a| actions::replace(a, &own, near, Some(DockItem { icon: String::new(), ..own.clone() })));
        }
        let own = pin.clone();
        s.sub(dock::icon(DockKind::Group), t("Masukkan ke grup"), move |a, s| groups(a, s, &own, near));
    } else if let Some(r) = &tile.running {
        let app = r.app.clone();
        s.item("\u{E718}", t("Sematkan di Dock"), move |a| actions::pin_to_dock(a, &app.name, &app.target, &app.path));
    }
    if !all.is_empty() {
        let windows: Vec<isize> = all.iter().map(|w| w.hwnd).collect();
        s.item("\u{E8BB}", t(if all.len() > 1 { "Tutup semua jendela" } else { "Tutup jendela" }), move |a| {
            a.close_windows(&windows);
        });
    }
}

fn groups(a: &App, s: &mut Sheet, pin: &DockItem, near: usize) {
    s.title(t("Masukkan ke grup"));
    for (at, group) in a.set.dock_items.iter().enumerate().filter(|i| i.1.kind == DockKind::Group) {
        let (pin, name) = (pin.clone(), if group.name.is_empty() { t("Grup") } else { group.name.clone() });
        s.item(dock::icon(DockKind::Group), name, move |a| {
            actions::change(a, |items| {
                let Some(g) = items.get_mut(at).filter(|g| g.kind == DockKind::Group) else { return };
                g.items.push(pin.clone());
                if let Some(i) = actions::place_of(items, &pin, near) {
                    items.remove(i);
                }
            });
        });
    }
    let pin = pin.clone();
    s.item("\u{E710}", t("Grup baru"), move |a| {
        let group = DockItem { name: t("Grup"), items: vec![pin.clone()], ..DockItem::of(DockKind::Group) };
        actions::replace(a, &pin, near, Some(group));
    });
}

fn rename(s: &mut Sheet, group: &DockItem, near: usize) {
    s.title(t("Nama grup"));
    let save = |group: DockItem| {
        move |a: &mut App| {
            let name = a.flyout_text();
            actions::replace(a, &group, near, Some(DockItem { name, ..group.clone() }));
        }
    };
    s.field(&group.name, 40, save(group.clone()));
    s.button(t("Simpan"), save(group.clone()));
}

fn player(a: &App, s: &mut Sheet) {
    if let Some(m) = &a.track {
        s.note(&m.artist);
        s.item(if m.playing { "\u{E769}" } else { "\u{E768}" }, t(if m.playing { "Jeda" } else { "Putar" }), |a| a.media(media::Ask::Toggle));
        s.item("\u{E892}", t("Sebelumnya"), |a| a.media(media::Ask::Previous));
        s.item("\u{E893}", t("Berikutnya"), |a| a.media(media::Ask::Next));
    }
    s.item("\u{E8D6}", t("Buka halaman musik"), |a| {
        let now = a.now();
        a.open_page(Page::Music, now);
    });
}

pub fn add_app(a: &mut App) {
    a.pick_app(|a, item| actions::add(a, vec![DockItem::app(&item.name, &item.target)]));
}

// ---------------------------------------------------------------- isi grup

fn running_of(a: &App, item: &DockItem) -> Option<RunningApp> {
    let all = a.part::<Running>()?;
    all.apps.iter().find(|r| all.known.is(item, &r.app)).cloned()
}

/// Isi grup sebagai kisi ikon kecil.
pub fn open_group(a: &mut App, shared: &mut Shared, w: &Window, tile: &Tile) {
    let Some(group) = tile.pin.clone() else { return };
    let (columns, near) = ((group.items.len() as f32).sqrt().ceil().clamp(3.0, 5.0), tile.at);
    shared.peek.close(a);
    a.open_flyout(w.beside(Some(tile.id)), columns * 84.0 + 18.0, move |_, s| {
        s.title(if group.name.is_empty() { t("Grup") } else { group.name.clone() });
        if group.items.is_empty() {
            s.note(t("Grup ini masih kosong. Geser ikon aplikasi ke atasnya untuk mengisi."));
        }
        let (group, rows) = (group.clone(), (group.items.len() as f32 / columns).ceil());
        s.free(rows * 80.0, move |a, c, r| {
            for (i, item) in group.items.iter().enumerate() {
                let (row, column) = ((i as f32 / columns).floor(), i as f32 % columns);
                let b = rect(r.x + column * 84.0, r.y + row * 80.0, 84.0, 80.0);
                let (running, own) = (running_of(a, item), item.clone());
                let (running_too, group, mine) = (running.is_some(), group.clone(), item.clone());
                let spot = Spot::run(move |a| {
                    let new = window::held(VK_CONTROL) || window::held(VK_SHIFT);
                    match &running {
                        Some(r) if !new => actions::switch(a, r),
                        _ => actions::open(&own.target, &own.arguments),
                    }
                })
                .right(move |a| {
                    let (group, mine) = (group.clone(), mine.clone());
                    a.refill_flyout(Rc::new(move |_, s| inside(s, &group, near, &mine)));
                });
                let share = c.spot(b, 10.0, spot);
                let (g, th) = (c.ui.g, c.ui.th);
                g.alpha.set(share);
                if let Some(p) = dock_icon(a, &item.target, &item.name, &item.icon, 80) {
                    g.picture(&p, icons::inside(&p, rect(b.cx() - 20.0, b.y + 8.0, 40.0, 40.0)), 0.0);
                }
                if running_too {
                    g.fill(rect(b.cx() - 2.0, b.y + 51.0, 4.0, 4.0), 2.0, th.dim);
                }
                g.text(&item.name, rect(b.x + 4.0, b.y + 56.0, b.w - 8.0, 16.0), Txt::new(12.0, th.fg).center());
                g.alpha.set(1.0);
            }
        });
    });
    shared.menu = Some(w.device().into());
}

/// Menu klik kanan sebuah isi grup.
fn inside(s: &mut Sheet, group: &DockItem, near: usize, item: &DockItem) {
    let without = || DockItem { items: group.items.iter().filter(|i| *i != item).cloned().collect(), ..group.clone() };
    s.title(&item.name);
    let own = item.clone();
    s.item("\u{E78B}", t("Buka"), move |_| actions::open(&own.target, &own.arguments));
    let (old, rest, own) = (group.clone(), without(), item.clone());
    s.item("\u{E70F}", t("Keluarkan dari grup"), move |a| {
        actions::change(a, |items| {
            if let Some(i) = actions::place_of(items, &old, near) {
                items.splice(i..=i, [rest.clone(), own.clone()]);
            }
        });
    });
    let (old, rest) = (group.clone(), without());
    s.item("\u{E77A}", t("Hapus dari grup"), move |a| actions::replace(a, &old, near, Some(rest.clone())));
}

// ---------------------------------------------------------------- unduhan

/// Berkas di folder Unduhan, dan kapan terakhir berubah atau dibuat.
type Found = (PathBuf, SystemTime);

fn recent(folder: &str) -> Vec<Found> {
    let hidden = |m: &std::fs::Metadata| std::os::windows::fs::MetadataExt::file_attributes(m) & 6 != 0;
    let Ok(all) = std::fs::read_dir(folder) else { return vec![] };
    let mut all: Vec<Found> = all
        .flatten()
        .filter_map(|f| {
            let (path, m) = (f.path(), f.metadata().ok()?);
            let busy = path.extension().is_some_and(|e| ["crdownload", "part", "tmp"].iter().any(|b| e.eq_ignore_ascii_case(b)));
            let at = m.modified().ok().into_iter().chain(m.created().ok()).max()?;
            (!busy && !hidden(&m)).then_some((path, at))
        })
        .collect();
    all.sort_by_key(|f| std::cmp::Reverse(f.1));
    all.truncate(MOST_FILES);
    all
}
fn ago(at: SystemTime) -> String {
    let minutes = SystemTime::now().duration_since(at).map_or(0, |d| d.as_secs() / 60);
    match minutes {
        0 => t("baru saja"),
        m if m < 60 => f("{0} mnt", &[&m]),
        m if m < 24 * 60 => f("{0} jam", &[&(m / 60)]),
        m if m < 7 * 24 * 60 => f("{0} hari", &[&(m / 1440)]),
        _ => culture::day_text(at.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) + clock::offset(), "d MMM"),
    }
}

/// Unduhan terbaru, seperti tumpukan di Dock macOS. Foldernya dibaca di latar, karena bisa sangat penuh.
pub fn open_downloads(a: &mut App, w: &Window, id: u64) {
    let beside = w.beside(Some(id));
    a.background(
        || {
            let folder = places::downloads();
            let files = recent(&folder);
            (folder, files)
        },
        move |a, (folder, files)| show_downloads(a, beside, folder, files),
    );
}
pub fn show_downloads(a: &mut App, beside: Beside, folder: String, files: Vec<Found>) {
    let device = beside.monitor.device.clone();
    a.with::<Dock>(|d, a| d.shared.peek.close(a));
    a.open_flyout(beside, 320.0, move |_, s| {
        s.title(t("Unduhan"));
        if files.is_empty() {
            s.note(t("Belum ada berkas di folder Unduhan."));
        }
        for (path, at) in files.clone() {
            s.free(40.0, move |a, c, r| {
                let (text, name) = (path.to_string_lossy().into_owned(), path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
                let (open, drag) = (text.clone(), text.clone());
                // Bisa diseret langsung ke aplikasi lain.
                let share = c.spot(
                    r,
                    10.0,
                    Spot::run(move |_| apps::open(&open, "")).pull(move |a| {
                        if let Some(hwnd) = a.flyout_hwnd().filter(|_| !cfg!(test)) {
                            let _ = drop::drag_out(hwnd, &drag);
                        }
                    }),
                );
                let (g, th) = (c.ui.g, c.ui.th);
                g.alpha.set(share);
                if let Some(p) = icons::get(&a.link(), "dock", &text, 48) {
                    g.picture(&p, icons::inside(&p, rect(r.x + 6.0, r.cy() - 12.0, 24.0, 24.0)), 0.0);
                }
                let when = ago(at);
                let w = g.width(&when, Txt::new(12.0, th.dim)) + 1.0;
                g.text(&when, rect(r.right() - 6.0 - w, r.y, w, r.h), Txt::new(12.0, th.dim).right());
                g.text(&name, rect(r.x + 38.0, r.y, r.w - 54.0 - w, r.h), Txt::new(13.5, th.fg));
                g.alpha.set(1.0);
            });
        }
        s.line();
        let folder = folder.clone();
        s.item("\u{E8E5}", t("Buka folder Unduhan"), move |_| apps::open(&folder, ""));
    });
    a.with::<Dock>(|d, _| d.shared.menu = Some(device));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn unduhan_terbaru_lebih_dulu_tanpa_yang_belum_selesai() {
        let folder = std::env::temp_dir().join(format!("hanzdeck-unduhan-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for (i, name) in ["lama.txt", "baru.pdf", "setengah.crdownload", "sisa.TMP"].iter().enumerate() {
            let file = std::fs::File::create(folder.join(name)).unwrap();
            file.set_modified(SystemTime::now() + Duration::from_secs(i as u64 * 60)).unwrap();
        }
        let found = recent(&folder.to_string_lossy());
        assert_eq!(found.iter().map(|f| f.0.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>(), ["baru.pdf", "lama.txt"]);
        assert!(recent("tidak ada").is_empty());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn umur_berkas() {
        let _bahasa = crate::lang::only("id");
        let before = |minutes: u64| ago(SystemTime::now() - Duration::from_secs(minutes * 60 + 5));
        assert_eq!([before(0), before(7), before(130), before(3 * 1440)], ["baru saja", "7 mnt", "2 jam", "3 hari"]);
        assert!(before(40 * 1440).contains(' '));
    }
}
