//! Memotret yang tampil di luar notch dan Pengaturan: Dock, bar atas, menu, panel samping, Menu Mulai, Stage Manager, panel beban,
//! widget, lirik melayang, pengenalan, tangkapan layar, dan layar siaga. Nama, isi, dan ukurannya sama dengan `DockSamples` dan
//! `Diagnostics` versi C#. Hanya berjalan bila KCGNOTCH_BANDING berisi folder tujuannya; KCGNOTCH_SARING membatasinya.
use super::{
    banding::{BACK, K, Stage, WINDOW, over},
    *,
};
use crate::{
    core::{
        docking::{AppMatch, FOLDER, KnownApp},
        wallpaper as painter,
    },
    parts::{
        bar::Bar, capture, chat, desk, dock::Dock, glass::Glass, intro, load, lyric::Lyric, pictures::Pictures, running::{Running, RunningApp}, sensor::Sensors, spotlight::Spotlight,
        stage::Stage as Lanes, standby, status::Status, tour, widget_art,
    },
    settings::*,
    win::{apps, appwindows::AppWindow, capture::Area, icons, net::Net, wallpaper as paper},
};

/// Layar contoh versi C#: 1920 x 1080 pada skala 100%, dengan taskbar biasa.
fn screen() -> Monitor {
    Monitor { device: "contoh".into(), primary: true, left: 0, top: 0, w: 1920, h: 1080, work: (0, 0, 1920, 1080), dpi: 1.0, hz: 60, roof: 0 }
}
/// Jam di foto versi C#.
fn at(hour: i64, minute: i64, second: i64) {
    clock::pretend(clock::days(2027, 1, 1) * clock::DAY + hour * 3600 + minute * 60 + second);
}

/// Lembar tempat beberapa jendela ditaruh, dengan piksel BGRA yang sudah penuh.
struct Sheet {
    w: i32,
    h: i32,
    px: Vec<u8>,
}
impl Sheet {
    fn new(w: i32, h: i32, back: impl Fn(i32, i32) -> [u8; 3]) -> Sheet {
        let px = (0..w * h).flat_map(|i| back(i % w, i / w).into_iter().chain([255])).collect();
        Sheet { w, h, px }
    }
    fn put(&mut self, s: &Surface, x: i32, y: i32) {
        for (i, p) in s.pixels().chunks_exact(4).enumerate() {
            let (to_x, to_y) = (x + i as i32 % s.w, y + i as i32 / s.w);
            if (0..self.w).contains(&to_x) && (0..self.h).contains(&to_y) {
                let t = (to_y * self.w + to_x) as usize * 4;
                let back = [self.px[t], self.px[t + 1], self.px[t + 2]];
                self.px[t..t + 4].copy_from_slice(&over(p, back));
            }
        }
    }
    fn save(self, s: &Stage, name: &str) {
        s.write(name, (self.w, self.h), self.px);
    }
}

/// Gradasi miring seperti `Native.Line` versi C#; warnanya BGR.
fn slanted((w, h): (i32, i32), from: [u8; 3], to: [u8; 3], angle: f32) -> impl Fn(i32, i32) -> [u8; 3] {
    let (sin, cos) = angle.to_radians().sin_cos();
    let (dx, dy) = (w as f32 * cos, h as f32 * sin);
    move |x, y| {
        let t = (((x as f32 + 0.5) * dx + (y as f32 + 0.5) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        [0, 1, 2].map(|i| (from[i] as f32 + (to[i] as f32 - from[i] as f32) * t).round() as u8)
    }
}

/// Wallpaper karangan versi C#, dan bagiannya yang mengisi latar sebuah jendela.
struct Wall(Vec<u8>);
impl Wall {
    fn new() -> Wall {
        Wall(painter::paint(&painter::recipe(WallpaperKind::Gradient, 2, 11, 0, ""), 1920, 1080))
    }
    /// `view`: kiri, atas, lebar, dan tinggi bagian itu, 0 sampai 1.
    fn back(&self, (w, h): (i32, i32), view: (f32, f32, f32, f32)) -> impl Fn(i32, i32) -> [u8; 3] {
        move |x, y| {
            let along = |i: i32, n: i32, from: f32, size: f32, whole: f32| ((from + (i as f32 + 0.5) / n as f32 * size) * whole - 0.5).clamp(0.0, whole - 1.001);
            let (fx, fy) = (along(x, w, view.0, view.2, 1920.0), along(y, h, view.1, view.3, 1080.0));
            let (x0, y0, kx, ky) = (fx as usize, fy as usize, fx.fract(), fy.fract());
            let p = |x: usize, y: usize, c: usize| self.0[(y * 1920 + x) * 4 + c] as f32;
            [0, 1, 2].map(|c| {
                let line = |y: usize| p(x0, y, c) * (1.0 - kx) + p(x0 + 1, y, c) * kx;
                (line(y0) * (1.0 - ky) + line(y0 + 1) * ky).round() as u8
            })
        }
    }
    fn save(&self, s: &Stage, name: &str, made: &Surface, view: (f32, f32, f32, f32)) {
        let mut sheet = Sheet::new(made.w, made.h, self.back((made.w, made.h), view));
        sheet.put(made, 0, 0);
        sheet.save(s, name);
    }
    /// Kaca yang sama dengan yang dihitung program dari wallpaper di berkas.
    fn glass(&self, blur: i32) -> Picture {
        let size = paper::small((1920, 1080));
        paper::frosted(size, crate::core::pixels::shrink(&self.0, (1920, 1080), size), blur)
    }
}

/// Setelan yang sudah berubah sebelum foto ini diambil di versi C#.
fn ready(a: &mut App) {
    a.sample();
    a.with::<parts::calendar::Calendar>(|c, a| c.sample(a));
    let s = &mut a.set;
    (s.prayer_style, s.water_style, s.calendar_week_view, s.control_size, s.home_wide) = (PrayerStyle::Ring, WaterStyle::Classic, true, ControlSize::Large, true);
    (s.pomodoro_style, s.shelf_style, s.music_style, s.alert_volume, s.windows_notifications) = (PomodoroStyle::Wheel, ShelfStyle::Classic, MusicStyle::Cassette, 0, true);
    s.shortcuts.push(Shortcut { name: "Notepad".into(), target: r"C:\Windows\System32\notepad.exe".into(), glyph: None });
    a.stats = Stats { battery: Some(79), plugged: true, saver: false, minutes_left: None, cpu: Some(28), ram: 55, ram_used: 12.9, ram_total: 23.2 };
    if let Some(s) = a.part_mut::<Status>() {
        s.net = Net { online: true, name: "Rumah 5G".into(), wifi: true, bars: Some(4) };
    }
}

#[test]
fn foto_desktop_untuk_dibandingkan() {
    let Some(s) = Stage::new() else { return };
    crate::win::sharp();
    crate::win::com_alone();
    icons::REAL.set(true);
    let _bahasa = lang::only("id");
    clock::set_style(ClockStyle::Hours24);
    // Tiap kelompok mulai dari keadaan yang sama, supaya hasilnya tidak berbeda saat dipotret sendirian.
    let groups: [(&str, fn(&Stage, &mut App)); 4] = [("dock-", dock), ("spotlight-", spotlight), ("data-baru", newer), ("", others)];
    for (name, scenes) in groups {
        if s.group(name) {
            at(20, 10, 9);
            let mut app = App::trial("banding-desktop");
            ready(&mut app);
            scenes(&s, &mut app);
            let _ = std::fs::remove_dir_all(app.folder());
        }
    }
}

// ---------------------------------------------------------------- Dock, bar atas, dan yang muncul dari keduanya

/// Hanya aplikasi bawaan Windows, urutannya sama dengan `DockSamples`.
const BUILT_IN: [&str; 9] = [
    "Microsoft.Windows.Explorer",
    "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App",
    "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App",
    "Microsoft.Paint_8wekyb3d8bbwe!App",
    "Microsoft.Windows.Photos_8wekyb3d8bbwe!App",
    "Microsoft.WindowsStore_8wekyb3d8bbwe!App",
    "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel",
    "Microsoft.WindowsAlarms_8wekyb3d8bbwe!App",
    "Microsoft.ScreenSketch_8wekyb3d8bbwe!App",
];

/// Jendela karangan di layar contoh.
fn window(hwnd: isize, title: &str, minimized: bool) -> AppWindow {
    AppWindow { hwnd, id: String::new(), path: String::new(), title: title.into(), minimized, monitor: "contoh".into() }
}

/// Aplikasi sungguhan dari Windows saja, seperti di `DockSamples`; berkasnya karangan.
fn spotlight(s: &Stage, a: &mut App) {
    let (wall, m) = (Wall::new(), screen());
    a.with::<Glass>(|g, _| g.sample(&m, 100, wall.glass(100)));
    let real: Vec<_> = apps::real().into_iter().filter(|x| x.target.to_lowercase().contains("microsoft") || x.target.to_lowercase().contains("windows.")).collect();
    let mut known: Vec<_> = BUILT_IN.iter().filter_map(|id| real.iter().find(|x| x.target.eq_ignore_ascii_case(&format!("{FOLDER}{id}")))).collect();
    if known.is_empty() {
        known = real.iter().collect();
    }
    let pin = |x: &&apps::Installed| DockItem { program: x.path.clone(), ..DockItem::app(&x.name, &x.target) };
    (a.set.dock_on, a.set.start_seeded) = (false, true);
    a.set.start_pins = known.iter().chain(known.iter().take(4)).map(pin).collect();
    // Berkas contohnya benar-benar ada, supaya ikonnya sama.
    let folder = PathBuf::from(a.folder()).join("contoh");
    let _ = std::fs::create_dir_all(folder.join("Catatan kuliah"));
    let files: Vec<String> = ["Catatan rapat.txt", "Catatan belanja.docx", "Catatan perjalanan.pdf", "Catatan kuliah"].map(|n| folder.join(n).to_string_lossy().into_owned()).into();
    files[..3].iter().for_each(|p| drop(std::fs::write(p, "contoh")));
    let files: Vec<&str> = files.iter().map(String::as_str).collect();
    let shots: [(&str, &str, usize, PartTheme); 10] = [
        ("kosong", "", 0, PartTheme::Dark),
        ("hasil", "cat", 0, PartTheme::Dark),
        ("berkas", "catatan", 3, PartTheme::Dark),
        ("terang", "no", 0, PartTheme::Light),
        ("hitung", "25*48", 0, PartTheme::Dark),
        ("perintah", "tugas belanja besok jam 10", 0, PartTheme::Dark),
        ("pengaturan", "bluetooth", 0, PartTheme::Dark),
        ("web", "resep soto ayam lamongan", 0, PartTheme::Dark),
        ("aplikasi", "*", 0, PartTheme::Dark),
        ("aplikasi-terang", "*", 0, PartTheme::Light),
    ];
    for (name, text, down, theme) in shots {
        let name = format!("spotlight-{name}");
        if !s.wants(&name) {
            continue;
        }
        a.set.dock_theme = theme;
        let found = if !text.is_empty() && "catatan".starts_with(text) { &files[..] } else { &[] };
        let mut made = None;
        a.with::<Spotlight>(|x, a| {
            x.pose(a, m.clone(), real.clone());
            made = Some(x.photo_of(a, text, found, down));
        });
        let made = made.unwrap();
        // Jendela versi C# selalu setinggi isinya yang paling panjang; wallpapernya memenuhi jendela itu.
        let (w, h) = (828, 586);
        let share = (1920.0 * h as f32 / 1080.0).max(w as f32);
        let mut sheet = Sheet::new(w, h, wall.back((w, h), ((1.0 - w as f32 / share) / 2.0, 0.0, w as f32 / share, 1.0)));
        sheet.put(&made, 0, 0);
        sheet.save(s, &name);
    }
}

fn dock(s: &Stage, a: &mut App) {
    let (wall, m) = (Wall::new(), screen());
    for blur in [0, 30, 60, 70, 100] {
        a.with::<Glass>(|g, _| g.sample(&m, blur, wall.glass(blur)));
    }
    let real: Vec<KnownApp> = apps::real().into_iter().map(|x| KnownApp { name: x.name, target: x.target, path: x.path }).filter(|x| x.target.contains("Microsoft") || x.target.to_lowercase().contains("windows.")).collect();
    let known: Vec<KnownApp> = BUILT_IN.iter().filter_map(|id| real.iter().find(|x| x.target.eq_ignore_ascii_case(&format!("{FOLDER}{id}"))).cloned()).collect();
    assert!(known.len() > 6, "aplikasi bawaan Windows terbaca");
    let pin = |i: usize| DockItem::app(&known[i % known.len()].name, &known[i % known.len()].target);
    let of = DockItem::of;
    let usual = {
        use DockKind::*;
        let group = DockItem { name: "Alat".into(), items: vec![pin(2), pin(3), pin(7), pin(8)], ..of(Group) };
        vec![of(Start), of(Search), pin(0), pin(1), pin(4), pin(5), group, of(Separator), of(Player), of(Notes), of(Control), of(Desktop), of(Downloads), of(Trash)]
    };
    (a.set.dock_seeded, a.set.dock_items) = (true, usual);
    let mut running = vec![
        RunningApp { app: known[0].clone(), windows: vec![window(1, "Dokumen", false), window(2, "Gambar liburan", false), window(3, "Unduhan", true)] },
        RunningApp { app: known[1].clone(), windows: vec![window(4, "catatan rapat.txt - Notepad", false)] },
        RunningApp { app: known[6].clone(), windows: vec![window(5, "Pengaturan", false)] },
    ];
    let show = |a: &mut App, all: &[RunningApp]| a.with::<Running>(|r, _| r.show(all.to_vec(), AppMatch::new(known.iter().cloned()), 1));
    show(a, &running);

    let base = a.set.clone();
    let many: Vec<DockItem> = std::iter::once(of(DockKind::Start)).chain((0..34).map(|i| DockItem { name: format!("Aplikasi {}", i + 1), target: format!(r"C:\contoh\{i}.exe"), ..pin(i) })).collect();
    type Change<'a> = Box<dyn Fn(&mut Settings) + 'a>;
    let shots: Vec<(&str, Option<f64>, Change)> = vec![
        ("dock-kaca", None, Box::new(|_| {})),
        ("dock-kaca-besar", Some(700.0), Box::new(|_| {})),
        ("dock-kaca-tanpa-batas", None, Box::new(|s| (s.dock_border, s.dock_opacity, s.dock_blur) = (false, 20, 30))),
        ("dock-nama", None, Box::new(|s| (s.dock_labels, s.dock_size, s.dock_spacing) = (true, 48, 18))),
        ("dock-polos", None, Box::new(|s| (s.dock_material, s.dock_opacity, s.dock_corner, s.dock_size) = (DockMaterial::Flat, 90, 10, 36))),
        ("dock-kiri-besar", Some(260.0), Box::new(|s| (s.dock_place, s.dock_size, s.dock_magnify) = (DockPlace::Left, 56, 170))),
        ("dock-taskbar", None, Box::new(|s| (s.dock_layout, s.dock_size, s.dock_place) = (DockLayout::Taskbar, 36, DockPlace::Center))),
        ("dock-sistem", None, Box::new(|s| (s.dock_system, s.dock_fade) = (DockSystem::Always, 60))),
        ("dock-sistem-kanan", Some(1500.0), Box::new(|s| (s.dock_system, s.dock_place, s.dock_tray) = (DockSystem::Always, DockPlace::Right, false))),
        ("dock-penuh", None, Box::new(|s| (s.dock_items, s.dock_size, s.dock_labels, s.dock_system) = (many.clone(), 56, true, DockSystem::Always))),
        ("dock-penuh-taskbar", None, Box::new(|s| (s.dock_items, s.dock_layout, s.dock_size) = (many.clone(), DockLayout::Taskbar, 48))),
    ];
    for (name, mouse, change) in shots.iter().filter(|x| s.wants(x.0)) {
        at(20, 10, 20);
        a.set = base.clone();
        change(&mut a.set);
        let mut made = None;
        a.with::<Dock>(|d, a| {
            d.pose(a, &m);
            made = Some(d.photo(a, *mouse));
        });
        let made = made.unwrap();
        let part = made.h as f32 / 1080.0;
        wall.save(s, name, &made, (0.0, 1.0 - part, 1.0, part));
    }
    a.set = base.clone();

    let bars: [(&str, fn(&mut Settings)); 4] = [
        ("dock-bar-kaca", |_| {}),
        ("dock-bar-lengkap", |s| {
            use BarItem::*;
            s.bar_left = vec![Logo, AppName, Weather, Cpu, Temperature, Gpu, Fan, Ram, Network];
            s.bar_right = [Tray].into_iter().chain(s.bar_right.iter().copied()).chain([Notifications, Assistant]).collect();
            (s.bar_seconds, s.start_logo) = (true, StartLogo::Windows);
        }),
        ("dock-bar-polos", |s| (s.bar_material, s.bar_opacity, s.bar_color, s.start_logo, s.bar_date) = (DockMaterial::Flat, 100, "#FAFAFC".into(), StartLogo::Grid, false)),
        ("dock-bar-aksen", |s| (s.bar_opacity, s.bar_color, s.bar_height) = (90, "aksen".into(), 40)),
    ];
    for (name, change) in bars.iter().filter(|b| s.wants(b.0)) {
        at(20, 10, 25);
        change(&mut a.set);
        let made = Bar::photo_on(a, &m).unwrap();
        wall.save(s, name, &made, (0.0, 0.0, 1.0, made.h as f32 / 1080.0));
        a.set = base.clone();
    }

    running.push(RunningApp { app: known[2].clone(), windows: vec![window(6, "Kalkulator", false), window(7, "Kalkulator", false)] });
    running.push(RunningApp { app: known[3].clone(), windows: vec![window(8, "Gambar tanpa judul - Paint", false)] });
    show(a, &running);
    if s.group("dock-stage") {
        a.with::<Pictures>(|p, _| {
            for (hwnd, seed) in [(4, 4), (5, 7), (6, 3), (7, 5)] {
                p.put(hwnd, icons::picture(480, 300, painter::paint(&painter::recipe(WallpaperKind::Abstract, seed, seed, 0, ""), 480, 300)));
            }
        });
        for side in [StageSide::Left, StageSide::Right] {
            a.set.stage_side = side;
            let part = (0.0, 0.2, 0.12, 0.6);
            for (name, big, mouse, end, away, view) in [("", vec![], None, false, false, part), ("tutup-", vec![1, 4], Some(4), false, false, part), ("akhir-", vec![1, 4], Some(4), true, false, (0.0, 0.0, 1.0, 1.0)), ("sembunyi-", vec![], None, true, true, (0.0, 0.0, 1.0, 1.0))] {
                let made = Lanes::photo_on(a, &m, &big, mouse, end, away).unwrap();
                wall.save(s, &format!("dock-stage-{name}{side:?}"), &made, view);
            }
        }
        a.set = base.clone();
    }

    for page in [Page::Calendar, Page::Chat, Page::Weather, Page::Notifications, Page::System] {
        let name = format!("dock-panel-{page:?}");
        if s.wants(&name) {
            if page == Page::Chat {
                chat::page::SHOTS.iter().find(|x| x.0 == "tanya-jawaban").unwrap().2(a);
            }
            a.stats.cpu = Some(39);
            let made = a.shade_photo_on(page, &m).unwrap();
            wall.save(s, &name, &made, (0.0, 0.0, 1.0, 1.0));
        }
    }

    const WHITE: [u8; 3] = [255, 255, 255];
    // Ukuran jendela contoh versi C# dibulatkan ke bawah, dan fotonya 14 lebih lebar dan lebih tinggi daripada isinya.
    let sized = |w: f32, h: i32, inside: [u8; 3]| Sheet::new(w as i32 + 14, h + 13, move |x, y| if (x as f32) < w && y < h { inside } else { BACK });
    if s.wants("dock-suara") {
        // Ikonnya sendiri di kiri, lalu panel yang dibukanya.
        a.set.bar_right = vec![BarItem::Volume, BarItem::Battery];
        let cards = [Bar::open_panel(a, &m, BarItem::Volume, 0.0), Bar::open_panel(a, &m, BarItem::Battery, 263.9)];
        let strip = Bar::strip_photo(a, 34.0);
        let (w, h) = (strip.w + cards.iter().map(|c| c.w).sum::<i32>(), cards.iter().map(|c| c.h).max().unwrap_or(0));
        let mut sheet = sized(w as f32 - 0.4, h, WHITE);
        sheet.put(&strip, 0, (h - strip.h) / 2);
        let mut x = strip.w;
        for c in &cards {
            sheet.put(c, x, (h - c.h) / 2);
            x += c.w;
        }
        sheet.save(s, "dock-suara");
        a.set = base.clone();
    }

    for (name, theme, cpu) in [("dock-beban-gelap", NotchTheme::Dark, 11), ("dock-beban-terang", NotchTheme::Light, 11)] {
        if !s.wants(name) {
            continue;
        }
        (a.set.theme, a.stats.cpu) = (theme, Some(cpu));
        a.th = Theme::of(&a.set, false);
        a.with::<Sensors>(|x, _| {
            x.sample();
            (x.hottest, x.hottest_gpu) = (Some(68), Some(61));
        });
        let items = [BarItem::Cpu, BarItem::Ram, BarItem::Gpu, BarItem::Temperature, BarItem::Fan];
        let cards: Vec<Surface> = items.into_iter().map(|i| load::photo_on(a, i, &m, (i == BarItem::Cpu).then_some(1))).collect();
        let tall = |row: &[Surface]| row.iter().map(|c| c.h).max().unwrap_or(0);
        let (first, second) = (tall(&cards[..3]), tall(&cards[3..]));
        let mut sheet = sized(1010.0, first + second, WHITE);
        for (i, c) in cards.iter().enumerate() {
            sheet.put(c, (i % 3) as i32 * c.w, if i < 3 { 0 } else { first });
        }
        sheet.save(s, name);
        (a.set, a.th) = (base.clone(), Theme::of(&base, false));
    }

    if s.wants("dock-menu") {
        let mut cards = vec![];
        for i in 0..4 {
            a.with::<Dock>(|d, a| {
                d.pose(a, &m);
                d.open_menu(
                    a,
                    |t| match i {
                        0 => t.pin.as_ref().is_some_and(|p| p.target == known[0].target),
                        1 => t.pin.is_none(),
                        2 => t.kind() == DockKind::Trash,
                        _ => t.kind() == DockKind::Group,
                    },
                    i == 3,
                );
            });
            cards.push(a.flyout_photo().unwrap());
            a.close_flyout(false);
        }
        let (w, h) = (cards.iter().map(|c| c.w).sum::<i32>(), cards.iter().map(|c| c.h).max().unwrap_or(0));
        let mut sheet = sized(w as f32, h, BACK);
        let mut x = 0;
        for c in &cards {
            sheet.put(c, x, h - c.h);
            x += c.w;
        }
        sheet.save(s, "dock-menu");
    }
    a.with::<Running>(|r, _| r.show(vec![], AppMatch::default(), 0));
}

// ---------------------------------------------------------------- notch setelah tugas berulang, pesan terlewat, dan unduhan

fn newer(s: &Stage, a: &mut App) {
    let (set, before) = (a.set.clone(), a.tasks.items.clone());

    at(20, 10, 49);
    a.set = Settings { show_music_in_bar: false, show_ai_in_bar: false, show_timer_in_bar: false, prayer_in_bar: false, ..a.set.clone() };
    a.today.iter_mut().for_each(|e| e.missed = false);
    // Pesan penting yang sedang tampil, lalu dilewatkan; dua berikutnya datang dalam mode tenang.
    let finished = || Alert { persistent: true, pulse: true, ..Alert::new("\u{E916}", lang::t("Timer selesai"), "") };
    let sample = |persistent| Alert { persistent, ..Alert::new("\u{EA8F}", lang::t("Contoh peringatan"), "") };
    (a.alert, a.alert_until) = (Some(finished()), f64::MAX);
    a.ctl.toggle_pin();
    notch(s, a, "data-baru-denyut", 109);
    // Fotonya diambil 700 milidetik setelah pesannya muncul, selagi notch-nya membesar sebentar.
    a.pulse = 0.0;
    draw(s, a, "data-baru-denyut", 109, 700.0);
    a.pulse = f64::MIN;
    a.ctl.toggle_pin();
    a.alert = None;
    a.alerts.clear();
    a.record(&finished(), true);
    a.record(&sample(true), true);
    a.record(&sample(false), true);
    a.ctl.close();
    a.set.quiet_mode = true;
    notch(s, a, "data-baru-terlewat", 334);
    a.set.quiet_mode = false;
    a.ctl.toggle_pin();
    a.page = Page::Notifications;
    notch(s, a, "data-baru-daftar", 372);
    a.today.iter_mut().for_each(|e| e.missed = false);
    a.page = Page::Tasks;
    notch(s, a, "data-baru-geser", 376);
    a.tasks.items.retain(|t| t.done.is_some() || t.repeat.is_some());
    notch(s, a, "data-baru-tugas", 299);
    // Tugas yang berulang ditandai selesai: barisnya menutup dulu, lalu jadwal berikutnya muncul.
    if let Some(id) = a.tasks.items.iter().find(|t| t.done.is_none()).map(|t| t.id) {
        a.order(("tugas", "tandai", id as i64));
        std::thread::sleep(std::time::Duration::from_millis(430));
        draw(s, a, "data-baru-selesai", 299, 9e9);
        notch(s, a, "data-baru-berikutnya", 338);
    }
    a.ctl.toggle_pin();
    a.ctl.close();
    a.with::<parts::update::Update>(|u, _| u.sample(false, Some(42)));
    notch(s, a, "data-baru-unduh", 338);
    a.with::<parts::update::Update>(|u, _| u.sample(false, None));
    (a.set, a.tasks.items) = (set, before);
}

/// Notch di kanvas setinggi ini, setelah semua gerakannya selesai.
fn notch(s: &Stage, a: &mut App, name: &str, tall: i32) {
    a.show_tab();
    let stats = a.stats;
    a.step(f64::from(1u32 << 20));
    a.stats = stats;
    a.refresh_idle(f64::from(1u32 << 20));
    for x in [&mut a.progress, &mut a.closed_h, &mut a.closed_w, &mut a.open_h, &mut a.fade, &mut a.slide, &mut a.glow] {
        *x = Anim::still(x.to());
    }
    draw(s, a, name, tall, 9e9);
}
fn draw(s: &Stage, a: &mut App, name: &str, tall: i32, now: f64) {
    if s.wants(name) {
        let made = Surface::new((740.0 * K).round() as i32, tall).unwrap();
        a.draw(&made, now, a.progress.to(), K).unwrap();
        s.save(&made, name, BACK);
    }
}

// ---------------------------------------------------------------- lirik melayang, layar siaga, widget, pengenalan, dan tangkapan layar

/// Lagu karangan versi C#: baris pendek, panjang, jeda musik, dan huruf Arab.
const SONG: &str = "[01:14.00]Lampu kota menyala satu per satu\n[01:20.00]Dan kereta terakhir masih menunggu di peron\n[01:26.00]Kita pulang\n[01:31.00]Lewat jalan kecil di belakang pasar yang selalu wangi roti sampai pagi\n[01:38.00]\n[01:46.00]مدينة صغيرة تنام على صوت المطر\n[01:52.00]Selamat malam";

/// Lagunya sedang diputar dan sudah sampai di sini.
fn sing(a: &mut App, ms: i64) {
    if let Some(t) = &mut a.track {
        (t.playing, t.position, t.at) = (true, ms, unix_ms());
    }
}

fn others(s: &Stage, a: &mut App) {
    let base = a.set.clone();
    if s.group("tangkap-") {
        // Gambar 400 x 250 yang barisnya makin terang, direntangkan menjadi 1000 x 625.
        let row = |y: i32| ((y as f32 + 0.5) * 0.4 - 0.5).clamp(0.0, 249.0).round() as u8;
        let pixels = (0..1000 * 625).flat_map(|i| [row(i / 1000), row(i / 1000), row(i / 1000), 255]).collect();
        capture::photos_on(a, (1000, 625), pixels, Area { left: 100, top: 100, w: 400, h: 300 }, [(200, 120), (520, 330)], &|made, name| s.save(made, name, BACK));
    }
    let words = std::mem::replace(&mut a.lyrics, lyrics::Lyrics::lrc(SONG).map_or(Found::Missing, Found::Ready));
    lyrics(s, a);
    (a.set, a.lyrics) = (base.clone(), words);

    if s.wants("siaga") {
        at(20, 10, 30);
        s.save(&standby::photo_on(a, (1920, 1100)).unwrap(), "siaga", BACK);
    }
    if s.group("widget-") {
        at(20, 10, 31);
        widgets(s, a);
    }
    a.set = base.clone();
    if s.group("tray-") {
        parts::tray::photos(a, &|made, name| s.save(made, name, BACK));
    }
    if s.group("lihat-") {
        parts::preview::photos(a, &|made, name| s.save(made, name, BACK));
    }
    if s.group("pilih-") {
        // Tanpa pasangan di foto versi C#; letak dan warnanya diperiksa terhadap XAML-nya.
        for (name, query, light) in [("aplikasi", "", false), ("aplikasi-alamat", "contoh.id", false), ("aplikasi-terang", "ka", true)] {
            a.light = light;
            s.save(&parts::picker::Picker::photo(a, query).unwrap(), &format!("pilih-{name}"), WINDOW);
        }
        for (name, light) in [("kota", false), ("kota-terang", true)] {
            a.light = light;
            s.save(&parts::places::Places::photo(a).unwrap(), &format!("pilih-{name}"), WINDOW);
        }
        a.light = false;
    }
    if s.group("kenalan-") {
        at(20, 10, 53);
        introduce(s, a);
    }
    a.set = base;
}

fn lyrics(s: &Stage, a: &mut App) {
    type Change = fn(&mut Settings);
    let all: [(&str, Change); 10] = [
        ("teks", |_| {}),
        ("teks-ditunjuk", |_| {}),
        ("kaca", |s| (s.lyrics_back, s.lyrics_header) = (LyricsBack::Glass, LyricsHeader::Always)),
        ("kaca-kiri", |s| (s.lyrics_centered, s.lyrics_ink, s.lyrics_lines) = (false, LyricsInk::Cover, 7)),
        ("polos", |s| (s.lyrics_back, s.lyrics_centered, s.lyrics_ink, s.lyrics_lines, s.lyrics_header) = (LyricsBack::Solid, true, LyricsInk::Accent, 3, LyricsHeader::Hover)),
        ("satu", |s| (s.lyrics_back, s.lyrics_ink, s.lyrics_lines) = (LyricsBack::None, LyricsInk::White, 1)),
        ("terkunci-ditunjuk", |s| (s.lyrics_back, s.lyrics_lines, s.floating_lyrics_locked) = (LyricsBack::Song, 5, true)),
        ("penuh-terkunci-ditunjuk", |s| s.lyrics_full = true),
        ("penuh-warna-ditunjuk", |s| (s.lyrics_back_opacity, s.floating_lyrics_locked) = (100, false)),
        ("penuh-transparan", |s| (s.lyrics_back, s.lyrics_lines) = (LyricsBack::None, 7)),
    ];

    let save = |name: &str, made: Surface| {
        let mut sheet = Sheet::new(made.w, made.h, slanted((made.w, made.h), [0x6B, 0xB2, 0xF2], [0x92, 0x5B, 0x3B], 35.0));
        sheet.put(&made, 0, 0);
        sheet.save(s, &format!("lirik-melayang-{name}"));
    };
    for (kind, change) in all {
        a.set.floating_lyrics = true;
        change(&mut a.set);
        // Fotonya diambil sedetik setelah lagunya mulai di titik itu.
        sing(a, if kind == "kaca-kiri" { 92_970 } else { 85_370 });
        a.with::<Lyric>(|l, a| save(kind, l.photo_on(a, kind.ends_with("ditunjuk"), 1e6).unwrap()));
        if kind == "teks" {
            sing(a, 86_204);
            a.with::<Lyric>(|l, a| save("geser", l.photo_on(a, false, 204.0).unwrap()));
        }
    }
}

fn widgets(s: &Stage, a: &mut App) {
    // Stopwatch yang dijeda, sisa dari adegan kegiatan sebelumnya.
    a.timers = Default::default();
    a.timers.stopwatch.before = 95_000;
    let note = a.notes.items.iter().find(|n| n.text.starts_with("Belanja")).map_or(0, |n| n.id);
    let folder = PathBuf::from(a.folder()).join("foto");
    let _ = std::fs::create_dir_all(&folder);
    let _ = std::fs::write(folder.join("contoh.png"), crate::win::images::png((300, 300), &sample_cover()).unwrap());
    let widget = |kind: WidgetKind, size: WidgetSize| Widget { id: format!("{kind:?}{size:?}"), kind, size, x: 0.0, y: 0.0, monitor: String::new(), color: String::new(), note, folder: if kind == WidgetKind::Gallery { folder.display().to_string() } else { String::new() }, cities: vec![], items: vec![] };
    let mut all: Vec<Widget> = WidgetKind::ALL.iter().flat_map(|k| widget_art::sizes(*k).iter().map(|x| widget(*k, *x))).collect();
    let colored: Vec<Widget> = all.iter().filter(|w| matches!(w.kind, WidgetKind::Note | WidgetKind::Date | WidgetKind::Tasks) && w.size != WidgetSize::Large).cloned().collect();
    all.extend(colored.into_iter().enumerate().map(|(i, w)| Widget { color: crate::core::widgets::COLORS[1 + i % 6].into(), id: format!("warna{i}"), ..w }));
    for (part, cards) in all.chunks(11).enumerate() {
        let name = format!("widget-{}", part + 1);
        if !s.wants(&name) {
            continue;
        }
        // Berjajar seperti WrapPanel selebar 1440, masing-masing berjarak 4.
        let (mut x, mut y, mut row, mut places) = (0, 0, 0, vec![]);
        for w in cards {
            let (wide, tall) = widget_art::extent(w.size);
            let (wide, tall) = (wide as i32 + 8, tall as i32 + 8);
            if x + wide > 1440 {
                (x, y, row) = (0, y + row, 0);
            }
            places.push((12 + x + 4, 12 + y + 4));
            (x, row) = (x + wide, row.max(tall));
        }
        let size = (1464, y + row + 24);
        let mut sheet = Sheet::new(size.0, size.1, slanted(size, [0xA3, 0x84, 0x6B], [0x78, 0x5A, 0x47], 60.0));
        for (w, (x, y)) in cards.iter().zip(places) {
            if w.kind == WidgetKind::Gallery {
                widget_art::show_photo(a, w);
            }
            sheet.put(&desk::photo_on(a, w), x, y);
        }
        sheet.save(s, &name);
    }
}

fn introduce(s: &Stage, a: &mut App) {
    (a.set.clock, a.set.show_music_in_bar) = (ClockStyle::Hours24, false);
    for step in 0..4 {
        let name = format!("kenalan-{}", step + 1);
        if s.wants(&name) {
            let made = intro::photo_on(a, step);
            // Jendela versi C# diukur beserta bingkai Windows-nya.
            let mut sheet = Sheet::new(880, 664, |_, _| WINDOW);
            sheet.put(&made, 0, 0);
            sheet.save(s, &name);
        }
    }
    a.with::<intro::Intro>(|i, _| *i = intro::Intro::default());
    a.run_soon();
    if !s.group("kenalan-tur") {
        return;
    }
    // Halaman terakhir di versi C# adalah Musik bergaya kaset, dan notch-nya disematkan.
    (a.page, a.alert, a.set.music_style) = (Page::Music, None, MusicStyle::Cassette);
    sing(a, 115_000);
    if !a.pinned() {
        a.act(Act::Pin);
    }
    for step in 0..5 {
        s.save(&tour::photo_on(a, step), &format!("kenalan-tur-{}", step + 1), BACK);
        if matches!(step, 1 | 2) {
            notch(s, a, &format!("kenalan-tur-{}-notch", step + 1), 376);
        }
    }
}
