//! Yang terjadi saat isi Dock diklik, digeser, atau menerima berkas.
use super::{Dock, Shared, menus, window::Window};
use crate::{
    Page,
    app::{Alert, App, Hud},
    core::{
        dock,
        docking::{AppMatch, app_id, put_back},
        shelf,
    },
    lang::{f, t},
    parts::{
        running::{Running, RunningApp},
        start,
    },
    settings::{DockItem, DockKind},
    win::{
        appwindows, apps, media, places,
        shortcuts::{self, Shortcut},
    },
};
use std::path::Path;

/// Paling banyak isi Dock.
pub const MOST: usize = 40;

/// Mengubah isi Dock; yang rusak atau dobel dibuang sesudahnya.
pub fn change(a: &mut App, f: impl FnOnce(&mut Vec<DockItem>)) {
    a.change(|s| {
        f(&mut s.dock_items);
        s.dock_items = DockItem::clean(std::mem::take(&mut s.dock_items));
    });
}
/// Tempat isi ini sekarang. Yang persis sama, misalnya pemisah, dibedakan dari tempat terakhirnya.
pub fn place_of(items: &[DockItem], item: &DockItem, near: usize) -> Option<usize> {
    (0..items.len()).filter(|i| items[*i] == *item).min_by_key(|i| i.abs_diff(near))
}

/// `new` berarti Ctrl atau Shift ditahan: selalu membuka jendela baru.
pub fn click(a: &mut App, shared: &mut Shared, w: &mut Window, id: u64, new: bool) {
    let (Some(tile), now) = (w.tile(id).cloned(), a.now()) else { return };
    match tile.kind() {
        DockKind::Separator => {}
        DockKind::Start => a.toggle_start(Some(start::Anchor { device: w.device().into(), center: w.center_of(id), from_top: false })),
        DockKind::Search => a.open_page(Page::Search, now),
        DockKind::Control => a.open_page(Page::Control, now),
        DockKind::Notes => a.open_page(Page::Notes, now),
        DockKind::Player if a.track.is_none() => a.open_page(Page::Music, now),
        DockKind::Player => a.media(media::Ask::Toggle),
        DockKind::Group => menus::open_group(a, shared, w, &tile),
        DockKind::Downloads => menus::open_downloads(a, w, id),
        DockKind::Desktop => places::toggle_desktop(),
        DockKind::Trash => apps::open(places::RECYCLE_BIN, ""),
        DockKind::App => match &tile.running {
            Some(r) if !r.windows.is_empty() && !new => switch(a, r),
            _ => launch(a, shared, w, id),
        },
    }
}

/// Seperti taskbar: mengaktifkan, memperkecil bila sudah aktif, dan bergiliran bila jendelanya lebih dari satu.
pub fn switch(a: &App, running: &RunningApp) {
    let (all, active) = (&running.windows, a.part::<Running>().map_or(0, Running::active));
    let (Some(first), Some(last)) = (all.first(), all.last()) else { return };
    if cfg!(test) {
        return;
    }
    if all.iter().all(|w| w.hwnd != active) {
        appwindows::activate(all.iter().find(|w| !appwindows::minimized(w.hwnd)).unwrap_or(first).hwnd);
    } else if all.len() == 1 {
        appwindows::minimize(active);
    } else {
        appwindows::activate(last.hwnd); // yang paling lama tidak dipakai, jadi semuanya kebagian giliran
    }
}

/// Membuka jendela atau aplikasi baru. Yang belum berjalan melompat sampai jendelanya muncul; yang sudah berjalan cukup sekali.
/// Yang gagal dibuka berhenti melompat.
pub fn launch(a: &App, shared: &Shared, w: &mut Window, id: u64) {
    let Some(tile) = w.tile(id).filter(|t| t.kind() == DockKind::App) else { return };
    if !cfg!(test) {
        let link = a.link();
        apps::open_or(tile.target().0, tile.pin.as_ref().map_or("", |p| &p.arguments), move || link.run(move |a| a.with::<Dock>(|d, _| d.calm(id))));
    }
    let times = if tile.running.is_none() { 10 } else { 1 };
    w.bounce(shared, id, times);
}
pub fn open(target: &str, arguments: &str) {
    if !cfg!(test) {
        apps::open(target, arguments);
    }
}

/// `place` urutannya di antara ikon lain; None berarti dibuang dari Dock. `into` grup yang menampungnya.
pub fn drop(a: &mut App, w: &Window, id: u64, place: Option<usize>, into: Option<u64>) {
    let Some(tile) = w.tile(id).cloned() else { return };
    let (own, at) = (tile.pin.clone(), tile.at);
    let Some(pin) = own.clone().or_else(|| tile.running.as_ref().map(|r| DockItem::app(&r.app.name, &r.app.target))) else { return };
    let group = into.and_then(|g| w.tile(g)).and_then(|g| Some((g.pin.clone().filter(|p| p.kind == DockKind::Group)?, g.at)));
    if let (Some((group, near)), DockKind::App) = (group, pin.kind) {
        return change(a, |items| {
            if let Some(g) = place_of(items, &group, near) {
                items[g].items.retain(|i| i.target != pin.target);
                items[g].items.push(pin);
            }
            if let Some(i) = own.and_then(|o| place_of(items, &o, at)) {
                items.remove(i);
            }
        });
    }
    let Some(place) = place else {
        if let Some(pin) = own {
            unpin(a, &pin, at);
        }
        return;
    };
    let before = w.tiles.iter().filter(|t| t.id != id).take(place).filter(|t| t.pin.is_some() && !t.leaving).count();
    change(a, |items| {
        if let Some(i) = own.and_then(|o| place_of(items, &o, at)) {
            items.remove(i);
        }
        items.insert(before.min(items.len()), pin);
    });
}

pub fn unpin(a: &mut App, item: &DockItem, near: usize) {
    let Some(place) = place_of(&a.set.dock_items, item, near) else { return };
    change(a, |items| drop_at(items, place));
    let (item, now) = (item.clone(), a.now());
    let name = if item.name.is_empty() { t(dock::name(item.kind)) } else { item.name.clone() };
    a.soon(move |a| {
        let mut n = 0;
        a.with::<Dock>(|d, _| {
            n = d.gone.len();
            d.gone.push((item, place));
        });
        a.announce(Alert { logged: false, actions: vec![(t("Kembalikan"), ("dock", "kembalikan", n as i64))], ..Alert::new("\u{E77A}", t("Dilepas dari Dock"), name) }, now);
    });
}
fn drop_at(items: &mut Vec<DockItem>, place: usize) {
    items.remove(place);
}
/// Mengembalikan isi yang tadi dilepas, tanpa membatalkan perubahan lain sesudahnya.
pub fn restore(a: &mut App, item: DockItem, place: usize) {
    change(a, |items| *items = put_back(items, item, place));
}
/// Mengganti satu isi, atau membuangnya bila None.
pub fn replace(a: &mut App, old: &DockItem, near: usize, item: Option<DockItem>) {
    change(a, |items| {
        if let Some(i) = place_of(items, old, near) {
            items.splice(i..=i, item);
        }
    });
}

/// Menambahkan setelah aplikasi terakhir. Yang sudah ada dilewati, dan yang tidak muat diberitahukan.
pub fn add(a: &mut App, added: Vec<DockItem>) {
    let (items, now) = (&a.set.dock_items, a.now());
    let fresh: Vec<DockItem> = added.iter().filter(|x| items.iter().all(|i| i.kind != DockKind::App || i.target != x.target || i.arguments != x.arguments)).cloned().collect();
    let room = MOST.saturating_sub(items.len());
    if let (true, Some(first)) = (fresh.is_empty(), added.first()) {
        a.show_hud(Hud::text("\u{E73E}", f("{0} sudah ada di Dock", &[&first.name])), now);
    }
    if fresh.len() > room {
        a.show_hud(Hud { warn: true, ..Hud::text("\u{E7BA}", t("Dock sudah penuh, lepas isi lain dulu")) }, now);
    }
    change(a, |items| {
        let last = items.iter().rposition(|i| matches!(i.kind, DockKind::App | DockKind::Group));
        let at = last.map_or_else(|| items.iter().filter(|i| matches!(i.kind, DockKind::Start | DockKind::Search)).count(), |l| l + 1);
        items.splice(at..at, fresh.into_iter().take(room));
    });
}

/// Isi Dock untuk sebuah pintasan. Pintasannya disalin ke folder KCG Notch, karena yang asli bisa dihapus atau dilepas dari taskbar.
pub fn keep(folder: &str, link: &Shortcut, known: &AppMatch) -> DockItem {
    let item = known.pin(&link.name, &link.path, &link.id, &link.target, &link.arguments);
    if link.path.is_empty() || item.target != link.path {
        return item;
    }
    let copy = || -> std::io::Result<String> {
        let (folder, bytes) = (Path::new(folder).join("pintasan"), std::fs::read(&link.path)?);
        std::fs::create_dir_all(&folder)?;
        let mut to = folder.join(format!("{}{LINK}", link.name));
        for i in 2.. {
            if !to.exists() || std::fs::read(&to)? == bytes {
                break;
            }
            to = folder.join(format!("{} {i}{LINK}", link.name));
        }
        std::fs::write(&to, bytes)?;
        Ok(to.to_string_lossy().into_owned())
    };
    match copy() {
        Ok(target) => DockItem { target, ..item },
        Err(_) => item,
    }
}

/// Berkas program di balik isi Dock ini; kosong untuk aplikasi Microsoft Store.
pub fn program_of(a: &App, target: &str) -> String {
    if target.to_lowercase().ends_with(".exe") { target.into() } else { a.part::<Running>().map_or(String::new(), |r| r.known.path_of(target)) }
}

pub const LINK: &str = if cfg!(target_os = "linux") { ".desktop" } else { ".lnk" };
fn is_link(path: &str) -> bool {
    path.to_lowercase().ends_with(LINK)
}
/// Program, pintasan, dan folder disematkan; berkas lain dibuka.
pub fn pinnable(path: &str) -> bool {
    let kind = Path::new(path).extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase());
    matches!(kind.as_str(), "lnk" | "exe" | "url" | "appref-ms") || Path::new(path).is_dir()
}
fn name_of(path: &str) -> String {
    if Path::new(path).is_dir() { shelf::name_of(path).to_owned() } else { Path::new(path).file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() }
}

/// Berkas yang dijatuhkan: dibuang, dibuka dengan aplikasi itu, atau disematkan.
pub fn drop_files(a: &mut App, w: &Window, id: Option<u64>, files: Vec<String>) {
    let tile = id.and_then(|id| w.tile(id)).cloned();
    let kind = tile.as_ref().map(|t| t.kind());
    if files.is_empty() {
        return;
    }
    if kind == Some(DockKind::Trash) {
        return a.on_shell(move || places::recycle(&files), |a, ()| a.with::<Dock>(|d, a| d.check_trash(a)));
    }
    if let (Some(DockKind::App), Some(tile), false) = (kind, &tile, files.iter().all(|f| pinnable(f))) {
        let target = tile.running.as_ref().map_or(tile.target().0, |r| &r.app.target).to_owned();
        let program = tile.running.as_ref().map(|r| r.app.path.clone()).filter(|p| !p.is_empty()).unwrap_or_else(|| program_of(a, tile.target().0));
        if !program.is_empty() {
            return open(&program, &files.iter().map(|f| format!("\"{f}\"")).collect::<Vec<_>>().join(" "));
        }
        let (id, title) = (app_id(&target).map(str::to_owned), tile.title(a));
        return a.on_shell(
            move || id.is_some_and(|id| apps::open_files(&id, &files)),
            move |a, opened| {
                if !opened {
                    let now = a.now();
                    a.show_hud(Hud { warn: true, ..Hud::text("\u{E783}", f("{0} tidak bisa membuka berkas itu", &[&title])) }, now);
                }
            },
        );
    }
    let read = move || -> Vec<Shortcut> { files.iter().map(|f| if is_link(f) { shortcuts::read(f) } else { Shortcut { name: name_of(f), path: f.clone(), ..Default::default() } }).collect() };
    a.on_shell(read, |a, links| {
        let folder = a.folder();
        let none = AppMatch::default();
        let known = a.part::<Running>().map_or(&none, |r| &r.known);
        let items = links.iter().map(|l| if is_link(&l.path) { keep(&folder, l, known) } else { DockItem::app(&l.name, &l.path) }).collect();
        add(a, items);
    });
}

/// Menyematkan aplikasi ini di Dock, misalnya dari Menu Mulai.
pub fn pin_to_dock(a: &mut App, name: &str, target: &str, _path: &str) {
    add(a, vec![DockItem::app(name, target)]);
}
