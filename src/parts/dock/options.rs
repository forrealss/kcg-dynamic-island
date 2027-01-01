//! Bagian "Dock" di Pengaturan.
use super::actions::{self, MOST};
use crate::{
    app::App,
    core::{
        dock::{self, PRESETS},
        docking::separate,
        shelf,
    },
    lang::{f, t},
    options::{Action, Editor, List, Rows, Value},
    settings::*,
    win::shell,
};
use windows::Win32::Foundation::HWND;

fn px(v: i32) -> String {
    format!("{v} px")
}
fn percent(v: i32) -> String {
    format!("{v}%")
}

pub fn rows(a: &App, r: &mut Rows) {
    let s = &a.set;
    r.head("Dock");
    r.toggle("Tampilkan Dock", s.dock_on, |s, v| s.dock_on = v);
    if !s.dock_on {
        r.note("Aplikasi favorit dan yang sedang berjalan di bawah layar. Saat pertama dinyalakan, isinya diambil dari aplikasi yang tersemat di taskbar.");
    }
    r.toggle("Sembunyikan taskbar Windows", s.dock_hide_taskbar, |s, v| s.dock_hide_taskbar = v);
    r.note("Taskbar kembali sendiri saat Dock dimatikan atau HanzDeck ditutup, juga bila HanzDeck berhenti mendadak.");
    r.toggle("Tampilkan di semua layar", s.dock_all_screens, |s, v| s.dock_all_screens = v);

    r.head("Susunan");
    r.item("Susunan siap pakai", Editor::Buttons(PRESETS.iter().enumerate().map(|(i, p)| (p.name, Action::Part(("dock", "susunan", i as i64)))).collect()));
    r.choice("Bentuk", &[("Melayang", DockLayout::Modern), ("Selebar layar, seperti taskbar", DockLayout::Taskbar)], s.dock_layout, |s, v| s.dock_layout = v);
    r.choice("Letak", &[("Kiri", DockPlace::Left), ("Tengah", DockPlace::Center), ("Kanan", DockPlace::Right)], s.dock_place, |s, v| s.dock_place = v);
    r.range("Jarak dari tepi layar", (0, 40, 1), s.dock_margin, px, |s, v| s.dock_margin = v);
    r.note("Jarak hanya berlaku untuk Dock melayang.");
    r.choice("Ikon sistem dan jam", &[("Hanya di Dock selebar layar", DockSystem::Wide), ("Selalu", DockSystem::Always), ("Tidak", DockSystem::Off)], s.dock_system, |s, v| s.dock_system = v);
    r.toggle("Sertakan ikon tersembunyi (uji coba)", s.dock_tray, |s, v| s.dock_tray = v);
    r.note("Ikon tersembunyi membuka panel milik Windows, yang tidak selalu mau tampil saat taskbar disembunyikan.");

    r.head("Perilaku");
    r.choice("Jendela maksimal", &[("Berhenti di atas Dock", DockSpace::Reserve), ("Berada di belakang Dock", DockSpace::Over), ("Menutupi Dock", DockSpace::Under)], s.dock_space, |s, v| s.dock_space = v);
    r.choice("Sembunyikan Dock", &[("Tidak pernah", DockHiding::Never), ("Saat tertutup jendela", DockHiding::WhenCovered), ("Selalu", DockHiding::Always)], s.dock_hiding, |s, v| s.dock_hiding = v);
    r.note("Dock yang tersembunyi muncul saat mouse menyentuh tepi bawah layar.");
    r.toggle("Tampilkan aplikasi yang sedang berjalan", s.dock_running, |s, v| s.dock_running = v);
    r.toggle("Nama selalu tampil", s.dock_labels, |s, v| s.dock_labels = v);
    r.toggle("Jendela mengecil ke ikonnya di Dock", s.dock_minimize, |s, v| s.dock_minimize = v);
    r.toggle("Profil browser di menu klik kanan", s.dock_profiles, |s, v| s.dock_profiles = v);

    r.head("Tampilan");
    r.range("Ukuran ikon", (28, 80, 2), s.dock_size, px, |s, v| s.dock_size = v);
    r.range("Pembesaran saat ditunjuk", (100, 200, 5), s.dock_magnify, percent, |s, v| s.dock_magnify = v);
    r.range("Jarak antar ikon", (0, 24, 1), s.dock_spacing, px, |s, v| s.dock_spacing = v);
    r.choice("Tema", &[("Sama dengan notch", PartTheme::Same), ("Gelap", PartTheme::Dark), ("Terang", PartTheme::Light)], s.dock_theme, |s, v| s.dock_theme = v);
    r.choice("Bahan", &[("Kaca", DockMaterial::Glass), ("Polos", DockMaterial::Flat)], s.dock_material, |s, v| s.dock_material = v);
    r.range("Keburaman kaca", (0, 100, 5), s.dock_blur, percent, |s, v| s.dock_blur = v);
    r.range("Kepekatan warna", (0, 100, 5), s.dock_opacity, percent, |s, v| s.dock_opacity = v);
    r.range("Kepekatan latar", (20, 100, 5), s.dock_fade, percent, |s, v| s.dock_fade = v);
    r.range("Lengkung sudut", (0, 40, 1), s.dock_corner, px, |s, v| s.dock_corner = v);
    r.toggle("Garis tepi", s.dock_border, |s, v| s.dock_border = v);
    let mut buttons = vec![("Pilih folder", Action::Part(("dock", "paket", 0)))];
    if !s.dock_icon_folder.is_empty() {
        buttons.push(("Hapus", Action::Part(("dock", "paket-hapus", 0))));
    }
    r.item("Paket ikon", Editor::Buttons(buttons)).value = Some(Value::Chosen(if s.dock_icon_folder.is_empty() { t("Ikon asli Windows") } else { shelf::name_of(&s.dock_icon_folder).to_owned() }));
    r.note("Folder berisi gambar SVG atau PNG yang dinamai seperti aplikasinya, misalnya spotify.svg. Aplikasi tanpa gambar tetap memakai ikon aslinya.");

    r.head("Isi Dock");
    r.note("Ikon juga bisa digeser langsung di Dock. Geser keluar untuk melepasnya, atau klik kanan untuk pilihan lain.");
    for (i, item) in s.dock_items.iter().enumerate() {
        let name = match item.kind {
            kind if item.name.is_empty() => t(dock::name(kind)),
            DockKind::Group => f("Grup {0}", &[&t(&item.name)]),
            _ => item.name.clone(),
        };
        r.listed(&name, List::Dock, i, |s, i| drop(s.dock_items.remove(i)));
    }
    r.call("Aplikasi, berkas, folder, atau alamat web", "Tambah aplikasi", ("dock", "tambah", 0));
    let free = DockKind::ALL.iter().copied().filter(|k| *k != DockKind::App && (!DockItem::single(*k) || s.dock_items.iter().all(|i| i.kind != *k)));
    let options: Vec<(&str, Option<DockKind>)> = std::iter::once(("Pilih", None)).chain(free.map(|k| (dock::name(k), Some(k)))).collect();
    r.choice(EXTRA, &options, None, |s, v| {
        if let Some(kind) = v {
            append(s, DockItem::of(kind));
        }
    });
    r.call("Kembalikan isi Dock dari taskbar", "Ambil ulang", ("dock", "ulang", 0));
}

/// Baris yang memberi tahu bila Dock sudah penuh.
pub const EXTRA: &str = "Tambah isi khusus";

fn append(s: &mut Settings, item: DockItem) {
    if item.kind == DockKind::Separator {
        s.dock_items = separate(&s.dock_items, s.dock_items.len());
    } else {
        s.dock_items.push(item);
    }
}

pub fn act(a: &mut App, what: &str, n: i64) {
    match what {
        "susunan" => {
            let Some(p) = PRESETS.get(n as usize) else { return };
            a.change(|s| {
                (s.dock_size, s.dock_magnify, s.dock_spacing, s.dock_margin, s.dock_corner, s.dock_running, s.dock_labels) = (p.size, p.magnify, p.spacing, p.margin, p.corner, p.running, p.labels);
                s.dock_items = p.apply(&s.dock_items);
            });
            a.say(f("Susunan {0} dipakai. Aplikasi yang tersemat tidak berubah.", &[&t(p.name)]), None);
        }
        "tambah" => a.pick_app(|a, item| {
            let full = a.set.dock_items.len() >= MOST;
            actions::change(a, |items| items.push(DockItem::app(&item.name, &item.target)));
            if full {
                a.say(t("Dock sudah penuh, lepas isi lain dulu"), None);
            }
        }),
        "paket" => {
            let owner = a.options_hwnd().0 as isize;
            a.on_shell(
                move || shell::pick_folder(HWND(owner as *mut _), &t("Folder paket ikon")),
                |a, folder| {
                    if let Some(folder) = folder {
                        a.change(|s| s.dock_icon_folder = folder);
                    }
                },
            );
        }
        "paket-hapus" => a.change(|s| s.dock_icon_folder.clear()),
        "ulang" => a.change(|s| (s.dock_items, s.dock_seeded) = (DockItem::defaults(), false)),
        _ => {}
    }
}
