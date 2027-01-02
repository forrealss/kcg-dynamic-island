//! Spotlight dengan aplikasi dan berkas karangan: tidak ada yang dibaca dari komputer penggunanya, dan tidak ada yang dibuka.
use super::*;
use crate::{
    parts::trial,
    settings::PartTheme,
};
use std::path::Path;

const APPS: [&str; 30] = [
    "7-Zip File Manager", "Ableton Live", "Blender", "Brave", "Calculator", "Catatan", "Catatan Kaki", "Discord", "Excel", "Figma", "Firefox", "GIMP", "Kalender", "Kamera", "Minecraft Launcher", "Musik", "Notepad", "Notepad++", "Notion", "Obsidian",
    "Paint", "Peta", "PowerPoint", "Spotify", "Steam", "Terminal", "Uninstall Musik", "VLC media player", "Visual Studio Code", "WhatsApp",
];

fn target(name: &str) -> String {
    format!("{}contoh.{}", apps::FOLDER, name.to_lowercase().replace(' ', ""))
}
fn installed() -> Vec<Installed> {
    APPS.iter().map(|n| Installed { name: (*n).into(), target: target(n), path: format!(r"C:\Program Files\{n}\{n}.exe") }).collect()
}
fn monitor(dpi: f32) -> Monitor {
    Monitor { device: "uji".into(), w: 1920, h: 1080, work: (0, 0, 1920, 1080), dpi, ..Default::default() }
}

impl Spotlight {
    /// Jendelanya terbuka di layar karangan, dengan aplikasi ini saja.
    pub fn pose(&mut self, a: &mut App, m: Monitor, apps: Vec<Installed>) {
        self.monitor = m;
        self.start(a, 0.0);
        self.drawer.load(&apps);
        self.apps = Some(Arc::new(apps));
        self.layer = Layer::new("Spotlight", Level::Top, true).ok();
        self.paint(a, 1e6);
    }
    /// Foto untuk dibandingkan dengan versi C#: "*" berarti semua aplikasi. `down` berapa kali panah bawah ditekan.
    pub fn photo_of(&mut self, a: &mut App, text: &str, files: &[&str], down: usize) -> Surface {
        match text {
            "" => {}
            "*" => self.show_apps(a, 0.0),
            _ => {
                self.write(a, text, 0.0);
                self.bring(a, files, 0.0);
            }
        }
        for _ in 0..down {
            self.press(a, VK_DOWN, 0.0);
        }
        if let Some(path) = self.results.selected().map(|x| x.file.clone()) {
            self.results.learn(&path, results::read(&path));
        }
        // Tanpa kursor ketik, yang berkedip menurut jamnya.
        self.board.set_focus(None);
        // Lebar batang gulirnya baru diketahui setelah gambar pertama.
        self.photo(a, 1e7);
        self.photo(a, 1e7)
    }
    fn write(&mut self, a: &mut App, text: &str, now: f64) {
        a.set_field(FIELD, text);
        self.typed(a, now);
    }
    /// Berkas karangan seolah-olah baru ditemukan pencarinya.
    fn bring(&mut self, a: &mut App, paths: &[&str], now: f64) {
        let all = paths.iter().map(|p| ((*p).to_owned(), Path::new(p).extension().is_none())).collect();
        self.heard(a, Box::new(files::Found { query: self.results.query.clone(), all }), now);
    }
    pub fn is_open(&self) -> bool {
        self.open
    }
    fn height(&self) -> f32 {
        self.tall.to()
    }
    fn titles(&self) -> Vec<&str> {
        self.results.rows.iter().map(|x| x.title.as_str()).collect()
    }
    fn photo(&mut self, a: &mut App, now: f64) -> Surface {
        let (w, h) = self.size(now);
        let s = Surface::new(w, h).unwrap();
        self.render(a, &s, now);
        s
    }
}

fn posed(name: &str, test: impl FnOnce(&mut Spotlight, &mut App)) {
    trial(name, |a| a.with::<Spotlight>(|s, a| {
        s.pose(a, monitor(1.0), installed());
        test(s, a);
    }));
}

#[test]
fn dibuka_sebagai_kolom_lalu_hasilnya_turun() {
    posed("spotlight-hasil", |s, a| {
        assert!(s.open && s.height() == BAR && s.size(1e6) == (828, 150), "baru kolomnya saja");
        s.write(a, "not", 1e6);
        assert!(s.mode == Mode::Results && s.height() > 300.0, "{}", s.height());
        assert_eq!(s.titles()[..3], ["Notion", "Notepad", "Notepad++"]);
        assert_eq!(s.titles().last(), Some(&"Cari \"not\" di web"));
        assert!(s.press(a, VK_DOWN, 1e6) && s.results.at == 1);
        assert!(s.press(a, VK_UP, 1e6) && s.press(a, VK_UP, 1e6) && s.results.at == s.results.rows.len() - 1, "berputar di kedua ujung");
        s.write(a, "note", 1e6);
        assert_eq!((s.results.at, s.ghost(a).as_str()), (0, "pad  —  Aplikasi"));
        assert!(s.press(a, VK_RIGHT, 1e6) && a.field(FIELD) == "Notepad", "panah kanan melengkapi namanya");
        assert!(!s.press(a, VK_RIGHT, 1e6), "sudah lengkap, jadi panahnya menggerakkan kursor");
        // Esc pertama mengosongkan, yang kedua menutup.
        assert!(s.press(a, VK_ESCAPE, 1e6) && s.open && a.field(FIELD).is_empty() && s.mode == Mode::Bar && s.height() == BAR);
        assert!(s.press(a, VK_ESCAPE, 1e6) && !s.open);
    });
}

#[test]
fn berkas_yang_menyusul_tidak_menggeser_pilihan() {
    posed("spotlight-berkas", |s, a| {
        s.write(a, "catatan", 1e6);
        assert_eq!(s.results.due, Some(1e6 + results::PAUSE), "berkas menunggu ketikannya berhenti");
        assert_eq!(s.titles()[..2], ["Catatan", "Catatan Kaki"]);
        s.press(a, VK_DOWN, 1e6);
        let files: Vec<String> = (0..9).map(|i| format!(r"D:\Kerja\Catatan {i}.txt")).collect();
        s.bring(a, &files.iter().map(String::as_str).chain([r"D:\Kerja\Catatan kuliah", r"D:\Kerja\Catatan.lnk"]).collect::<Vec<_>>(), 1e6);
        assert!(s.titles()[0] == "Catatan" && s.results.selected().unwrap().title == "Catatan Kaki");
        assert_eq!(s.results.rows.iter().filter(|x| x.kind == Kind::File).count(), 5);
        assert_eq!(s.results.rows.iter().filter(|x| x.kind == Kind::Folder).map(|x| x.title.as_str()).collect::<Vec<_>>(), ["Catatan kuliah"]);
        // "Tampilkan lainnya" membuka kelompoknya tanpa memindahkan pilihan.
        let head = (0..40).find(|n| { let before = s.results.rows.len(); s.results.more(a, *n); s.results.rows.len() > before });
        assert!(head.is_some() && s.results.rows.iter().filter(|x| x.kind == Kind::File).count() == 9);
        assert_eq!(s.results.selected().unwrap().title, "Catatan Kaki");
        // Jawaban untuk ketikan yang lama diabaikan.
        let old = files::Found { query: "lama".into(), all: vec![(r"D:\lama.txt".into(), false)] };
        s.heard(a, Box::new(old), 1e6);
        assert!(!s.titles().contains(&"lama.txt"));
    });
}

#[test]
fn berkas_menggantikan_baris_web_yang_sendirian() {
    posed("spotlight-web", |s, a| {
        s.write(a, "resep soto", 1e6);
        assert_eq!(s.titles(), ["Cari \"resep soto\" di web"]);
        s.bring(a, &[r"D:\Dapur\Resep soto.docx"], 1e6);
        assert_eq!(s.results.selected().unwrap().title, "Resep soto.docx");
        let does = |s: &Spotlight, a: &App| s.results.actions(a).into_iter().map(|x| x.3).collect::<Vec<_>>();
        assert_eq!(does(s, a), [Do::Run, Do::Reveal, Do::CopyPath]);
        a.set.dock_on = true;
        s.write(a, "notepad", 1e6);
        assert_eq!(does(s, a), [Do::Run, Do::Reveal, Do::Pin]);
        // Tab berpindah ke tindakannya, dan Enter di sana menjalankannya.
        s.press(a, VK_TAB, 1e6);
        s.press(a, VK_DOWN, 1e6);
        s.press(a, VK_DOWN, 1e6);
        assert_eq!(s.focus, Focus::Action(2));
        s.press(a, VK_RETURN, 1e6);
        assert!(!s.open && a.set.dock_items.iter().any(|i| i.name == "Notepad"));
    });
}

#[test]
fn hitungan_disalin_dan_perintah_dijalankan() {
    posed("spotlight-perintah", |s, a| {
        s.write(a, "25*48", 1e6);
        assert_eq!(s.titles()[0], "= 1.200");
        assert_eq!(s.ghost(a), "", "jawabannya tidak ditulis di belakang ketikan");
        let open = a.tasks.open().count();
        s.write(a, "todo spotlight", 1e6);
        assert_eq!(s.titles()[0], "Tambah tugas: Spotlight");
        s.press(a, VK_RETURN, 1e6);
        assert!(!s.open && a.tasks.open().count() == open + 1, "perintah tugas tersimpan dan jendelanya menutup");
        s.pose(a, monitor(1.0), installed());
        s.write(a, "timer mie", 1e6);
        s.press(a, VK_RETURN, 1e6);
        assert!(s.open && !a.timers.timer.active(), "lamanya belum ditulis, jadi belum ada yang dijalankan");
    });
}

#[test]
fn semua_aplikasi_dari_panah_bawah_dan_kembali() {
    posed("spotlight-aplikasi", |s, a| {
        a.set.start_pins = ["Word", "Spotify"].map(|n| DockItem::app(n, &target(n))).into();
        s.press(a, VK_DOWN, 1e6);
        assert!(s.mode == Mode::Apps && s.height() == BAR + s.most && s.focus == Focus::Field);
        assert_eq!(s.drawer.cells.len(), 2 + 29, "pencopotnya tidak ikut");
        s.press(a, VK_DOWN, 1e6);
        s.press(a, VK_RIGHT, 1e6);
        s.press(a, VK_DOWN, 1e6);
        assert_eq!(s.focus, Focus::Cell(3));
        s.press(a, VK_UP, 1e6);
        s.press(a, VK_UP, 1e6);
        assert_eq!(s.focus, Focus::Field, "dari baris teratas kembali ke kolomnya");
        // Mengetik menyaring, dan Enter membuka yang paling cocok.
        s.write(a, "vis", 1e6);
        assert_eq!(s.drawer.first.as_ref().unwrap().name, "Visual Studio Code");
        s.press(a, VK_ESCAPE, 1e6);
        assert!(s.mode == Mode::Apps && a.field(FIELD).is_empty());
        s.press(a, VK_ESCAPE, 1e6);
        assert!(s.mode == Mode::Bar && s.open);
        // Tombol di ujung kanan membuka, lalu menutupnya lagi.
        s.act(a, "samping", 0, 1e6);
        assert_eq!(s.mode, Mode::Apps);
        s.act(a, "samping", 0, 1e6);
        assert!(s.mode == Mode::Bar && s.open);
        s.press(a, VK_TAB, 1e6);
        assert_eq!(s.focus, Focus::Side);
        s.press(a, VK_SPACE, 1e6);
        assert_eq!(s.mode, Mode::Apps);
    });
}

#[test]
fn menu_klik_kanan_menyematkan() {
    trial("spotlight-menu", |a| {
        a.set.dock_on = true;
        a.set.start_pins = ["Word", "Spotify"].map(|n| DockItem::app(n, &target(n))).into();
        a.with::<Spotlight>(|s, a| {
            s.pose(a, monitor(1.0), installed());
            s.show_apps(a, 1e6);
        });
        let menu = |a: &mut App, i: usize| {
            a.with::<Spotlight>(|s, a| s.menu(a, i, None));
            a.run_soon();
        };
        menu(a, 1);
        assert_eq!(a.flyout_labels(), ["Spotify", "Buka", "Lepas sematan", "Pindah ke depan", "Sematkan di Dock", "Buka lokasi berkas", "Copot aplikasi"]);
        a.flyout_press("Pindah ke depan");
        a.run_soon();
        assert_eq!(a.set.start_pins[0].name, "Spotify");
        // Aplikasi biasa: yang pertama sesudah sematan. Sematan lain yang datang selagi menunya terbuka menggeser isinya, bukan pilihannya.
        menu(a, 2);
        assert_eq!(a.flyout_labels()[..3], ["7-Zip File Manager", "Buka", "Sematkan"]);
        a.change(|s| s.start_pins.insert(0, DockItem::app("Figma", &target("Figma"))));
        a.flyout_press("Sematkan");
        a.run_soon();
        assert!(a.set.start_pins.len() == 4 && a.part::<Spotlight>().unwrap().is_open(), "jendelanya tetap terbuka");
        assert_eq!(a.set.start_pins[3].name, "7-Zip File Manager");
        assert_eq!(a.part::<Spotlight>().unwrap().drawer.cells.len(), 4 + 29, "langsung tampil di baris teratas");
        a.order((NAME, "lepas", 0));
        a.order((NAME, "lepas", 2));
        assert_eq!(a.set.start_pins.len(), 2);
        a.order((NAME, "dock", 2));
        assert!(a.set.dock_items.iter().any(|i| i.name == "7-Zip File Manager"));
    });
}

#[test]
fn baris_di_bawah_mouse_yang_diam_tidak_terpilih() {
    posed("spotlight-mouse", |s, a| {
        s.write(a, "not", 1e6);
        s.paint(a, 1e7);
        let layer = Layer::new("uji", Level::Top, true).unwrap();
        // Baris kedua: di bawah hasil terbaik dan judul kelompoknya.
        let (x, y) = (ROOM as i32 + 100, (ROOM + BAR + 1.0 + 10.0 + 58.0 + 32.0 + 18.0) as i32);
        for _ in 0..3 {
            s.mouse(a, &layer, Pane::Move(x, y), 1e7);
        }
        assert_eq!(s.results.at, 0);
        s.mouse(a, &layer, Pane::Move(x + 3, y), 1e7);
        assert_eq!(s.results.at, 1);
        // Mengetik lagi mengembalikan pilihannya ke yang terbaik, walau mouse-nya masih di sana.
        s.write(a, "note", 1e7);
        s.mouse(a, &layer, Pane::Move(x + 3, y), 1e7);
        assert_eq!(s.results.at, 0);
    });
}

#[test]
fn pilihan_jenis_digeser_hanya_bila_tidak_muat() {
    let _bahasa = crate::lang::only("ru");
    posed("spotlight-jenis", |s, a| {
        s.show_apps(a, 1e6);
        s.paint(a, 1e7);
        let layer = Layer::new("uji", Level::Top, true).unwrap();
        let (x, y) = (ROOM as i32 + 500, (ROOM + BAR + 20.0) as i32);
        assert!(s.drawer.slides(), "tulisan Rusia lebih panjang dari panelnya");
        for pane in [Pane::Move(x, y), Pane::Down(x, y), Pane::Move(x - 30, y), Pane::Move(x - 400, y), Pane::Up(x - 400, y)] {
            s.mouse(a, &layer, pane, 1e7);
        }
        a.run_soon();
        assert!(s.mode == Mode::Apps && !s.sliding && s.press.is_none());
        assert_eq!(s.drawer.chosen(), 0, "menggeser bukan memilih");
        // Roda mouse di atasnya kembali ke awal, tanpa menggulir aplikasinya.
        s.mouse(a, &layer, Pane::Wheel(1.0), 1e7);
        assert!(s.drawer.moving(1e7 + 10.0) && s.board.scrolled_to(GRID) == 0.0);
    });
}

#[test]
fn letaknya_di_layar_kecil_dan_besar() {
    trial("spotlight-letak", |a| {
        a.with::<Spotlight>(|s, _| {
            let mut at = |w: i32, h: i32, work: (i32, i32, i32, i32), dpi: f32| {
                s.monitor = Monitor { w, h, work, dpi, ..Default::default() };
                s.locate();
                (s.place, s.most)
            };
            // Kolomnya 19% dari tinggi area kerjanya, di tengah.
            assert_eq!(at(1920, 1080, (0, 0, 1920, 1080), 1.0), ((546, 161), MOST));
            let ((x, y), most) = at(1920, 1080, (0, 0, 1920, 1020), 1.25);
            assert!(((x as f32 / 1.25 + ROOM + WIDE / 2.0) - 768.0).abs() < 1.0 && (y as f32 / 1.25 + ROOM - 816.0 * 0.19).abs() < 1.0 && most == MOST);
            // Di layar pendek kolomnya naik dulu, baru hasilnya memendek.
            let ((_, y), most) = at(1366, 768, (0, 0, 1366, 728), 1.5);
            assert!((y as f32 / 1.5 + ROOM - 16.0).abs() < 1.0 && most < MOST && most > 160.0, "{y} {most}");
        });
    });
}

#[test]
fn tombol_windows_sendirian_membukanya() {
    trial("spotlight-tombol", |a| {
        let key = |a: &mut App, key: VIRTUAL_KEY, down: bool| a.with::<Spotlight>(|s, a| s.raw_key(a, key.0, down, 0.0));
        let open = |a: &App| a.part::<Spotlight>().unwrap().open;
        key(a, VK_LWIN, true);
        key(a, VK_LWIN, false);
        assert!(!open(a), "belum dipilih di Pengaturan");
        a.set.start_windows_key = true;
        a.with::<Spotlight>(|s, _| s.held = Some(true));
        key(a, VK_A, true);
        key(a, VK_LWIN, false);
        assert!(!open(a), "Win+A milik Windows");
        a.with::<Spotlight>(|s, _| s.held = Some(true));
        key(a, VK_A, false);
        key(a, VK_LWIN, false);
        assert!(!open(a), "tekanan A diambil Windows, jadi hanya lepasnya yang dikabarkan");
        a.with::<Spotlight>(|s, _| s.held = Some(true));
        key(a, VK_LWIN, false);
        assert!(open(a));
        a.with::<Spotlight>(|s, _| s.held = Some(true));
        key(a, VK_LWIN, false);
        assert!(!open(a), "tekanan kedua menutupnya");
    });
}

/// Gambarnya di atas wallpaper buatan, seperti terlihat di layar.
fn on_wall(made: &Surface, glass: &Picture, s: &Spotlight) -> Surface {
    let mut out = Surface::new(made.w, made.h).unwrap();
    let (w, h, m) = (made.w as usize, made.h as usize, &s.monitor);
    let over = made.pixels().to_vec();
    let px = out.pixels_mut();
    for y in 0..h {
        for x in 0..w {
            let (gx, gy) = (((x as i32 + s.place.0) as f32 / m.w as f32 * glass.w as f32) as u32, ((y as i32 + s.place.1) as f32 / m.h as f32 * glass.h as f32) as u32);
            let (i, j) = ((y * w + x) * 4, ((gy.min(glass.h - 1) * glass.w + gx.min(glass.w - 1)) * 4) as usize);
            let rest = 255 - over[i + 3] as u32;
            (0..3).for_each(|c| px[i + c] = (over[i + c] as u32 + glass.pixels[j + c] as u32 * rest / 255).min(255) as u8);
            px[i + 3] = 255;
        }
    }
    out
}

pub fn photos(a: &mut App, save: &dyn Fn(&Surface, &str)) {
    let (set, th) = (a.set.clone(), a.th);
    let files = [r"D:\Kerja\Catatan rapat.txt", r"D:\Kerja\Catatan belanja.docx", r"D:\Foto\Catatan perjalanan.pdf", r"D:\Kerja\Catatan kuliah"];
    a.set.start_pins = ["Firefox", "Spotify", "Visual Studio Code", "Discord", "Notion", "Kalender", "WhatsApp", "Steam", "Musik"].map(|n| DockItem::app(n, &target(n))).into();
    a.set.dock_on = true;
    // Warna buatan, bukan wallpaper pemilik komputernya.
    let glass = Arc::new(icons::picture(160, 90, (0..160 * 90u32).flat_map(|i| [(i / 160 * 2 + 60) as u8, (i % 160 / 2 + 30) as u8, (160 - i / 160) as u8, 255]).collect()));
    let shots: [(&str, &str, usize, PartTheme); 11] = [
        ("kosong", "", 0, PartTheme::Dark),
        ("hasil", "cat", 0, PartTheme::Dark),
        ("berkas", "catatan", 3, PartTheme::Dark),
        ("terang", "no", 0, PartTheme::Light),
        ("hitung", "25*48", 0, PartTheme::Dark),
        ("perintah", "tugas belanja besok jam 10", 0, PartTheme::Dark),
        ("pengaturan", "bluetooth", 0, PartTheme::Dark),
        ("web", "resep soto ayam lamongan", 0, PartTheme::Dark),
        ("aplikasi", "*", 1, PartTheme::Dark),
        ("aplikasi-terang", "*", 0, PartTheme::Light),
        ("polos", "not", 0, PartTheme::Dark),
    ];
    for (name, text, down, theme) in shots {
        a.set.dock_theme = theme;
        a.set.dock_material = if name == "polos" { DockMaterial::Flat } else { DockMaterial::Glass };
        a.with::<Spotlight>(|s, a| {
            s.pose(a, monitor(1.5), installed());
            if name != "polos" {
                s.glass = Some(glass.clone());
            }
            let found: &[&str] = match name {
                "berkas" => &files,
                "hasil" => &files[..3],
                _ => &[],
            };
            s.photo_of(a, text, found, down);
            // Ikon karangan, hanya untuk yang terlihat.
            for (i, path) in s.results.rows.iter().enumerate().filter_map(|(i, x)| Some((i, x.icon.as_ref()?))) {
                let sizes: &[u32] = if i == s.results.at { &[48, 96, 240] } else { &[48, 96] };
                sizes.iter().for_each(|px| icons::sample(path, *px));
            }
            s.results.learn(r"D:\Kerja\Catatan rapat.txt", Some(results::Facts { size: Some(18_432), changed: 1_798_794_000 }));
            let made = s.photo(a, 1e7);
            save(&on_wall(&made, &glass, s), &format!("spotlight-{name}"));
            s.layer = None;
        });
    }
    (a.set, a.th) = (set, th);
    a.with::<Spotlight>(|s, _| *s = Spotlight::default());
}
