//! Memotret keadaan jendela Pengaturan yang tidak tampak di foto biasa: ditunjuk, ditekan, dituju keyboard, menu terbuka,
//! pencarian, baris yang dipindah, tema terang, dan jendela sempit. Hanya berjalan bila HANZDECK_KEADAAN berisi folder tujuannya.
use super::*;
use crate::settings::*;

const SIZE: (i32, i32) = (974, 743);

fn at(title: &str) -> usize {
    SECTIONS.iter().position(|s| s.title == title).unwrap()
}
fn save(s: &Surface, name: &str) {
    let to = std::path::PathBuf::from(std::env::var_os("HANZDECK_KEADAAN").unwrap());
    let _ = std::fs::create_dir_all(&to);
    std::fs::write(to.join(format!("{name}.bmp")), crate::app::bmp(s)).unwrap();
}
/// Kotak tempat ini setelah halamannya digulir sampai terlihat.
fn place(a: &mut App, title: &str, want: impl Fn(&App, Hit) -> bool) -> (Rect, f32) {
    for i in 0..60 {
        let scroll = i as f32 * 40.0;
        a.option_photo_of(at(title), scroll, SIZE, 1.0).unwrap();
        let hits = a.options.as_ref().unwrap().hits.clone();
        if let Some((r, _)) = hits.into_iter().find(|(r, h)| r.h > 24.0 && want(a, *h)) {
            return (r, a.options.as_ref().unwrap().scroll);
        }
    }
    panic!("tidak ada tempat seperti itu di {title}");
}
fn row(label: &'static str) -> impl Fn(&App, Hit) -> bool {
    move |a, h| h.row().is_some_and(|i| matches!(a.option_rows().get(i), Some(Row::Item(x)) if x.label == label))
}
/// Keadaannya digambar apa adanya, tanpa menyetel ulang gerakan dan guliran.
fn shot(a: &mut App, name: &str, size: (i32, i32), k: f32, now: f64) {
    let mut o = a.options.take().unwrap();
    let s = Surface::new(size.0, size.1).unwrap();
    assert!(a.draw_options(&mut o, &s, k, now));
    a.options = Some(o);
    save(&s, name);
}

#[test]
fn foto_keadaan() {
    if std::env::var_os("HANZDECK_KEADAAN").is_none() {
        return;
    }
    unsafe {
        let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
    }
    let mut app = App::trial("keadaan");
    let a = &mut app;
    a.sample();
    a.with::<crate::parts::calendar::Calendar>(|c, a| c.sample(a));
    for light in [false, true] {
        a.change(|s| s.theme = if light { NotchTheme::Light } else { NotchTheme::Dark });
        let tone = if light { "terang" } else { "gelap" };
        crate::parts::wallpaper::sample(a);
        for (i, s) in SECTIONS.iter().enumerate().filter(|s| light || s.0 == 0) {
            save(&a.option_photo_of(i, 0.0, SIZE, 1.0).unwrap(), &format!("{tone}-{i:02}-{}", s.title.replace(' ', "-")));
        }
        let tip = Look::of(&a.th, hex(&a.set.accent)).tip(light);
        for (n, text) in ["Hapus", "Tahan lalu geser untuk mengurutkan. Dengan keyboard, tekan panah atas atau bawah."].into_iter().enumerate() {
            save(&tip.photo(a.gfx(), text, 1.0).unwrap(), &format!("{tone}-petunjuk-{n}"));
        }
        // Ditunjuk, lalu ditekan.
        for (n, (title, label)) in [("Umum", "Bahasa"), ("Umum", "Mirip macOS"), ("Umum", "Sematkan terbuka saat HanzDeck dimulai"), ("Tampilan", "Butiran"), ("Tampilan", "Warna aksen"), ("Beranda", "File"), ("Musik dan lirik", "Alamat pemutar web")].into_iter().enumerate() {
            let (r, _) = place(a, title, row(label));
            let m = (r.cx() as i32, r.cy() as i32);
            a.options_input(Pane::Move(m.0, m.1));
            shot(a, &format!("{tone}-tunjuk-{n}"), SIZE, 1.0, 1e9);
            a.options_input(Pane::Down(m.0, m.1));
            shot(a, &format!("{tone}-tekan-{n}"), SIZE, 1.0, 1e9);
            a.options_input(Pane::Up(m.0, m.1));
            a.options_input(Pane::Key(VK_ESCAPE.0));
            a.options_input(Pane::Leave);
        }
        // Menu yang panjang, dengan yang terpilih di bagian bawahnya.
        a.change(|s| s.right_slot = IdleSlot::Water);
        let (r, _) = place(a, "Bilah tertutup", row("Kanan"));
        a.options_input(Pane::Down(r.cx() as i32, r.cy() as i32));
        shot(a, &format!("{tone}-menu"), SIZE, 1.0, 1e9);
        a.options_input(Pane::Move(r.cx() as i32, r.bottom() as i32 + 60));
        shot(a, &format!("{tone}-menu-tunjuk"), SIZE, 1.0, 1e9);
        a.options_input(Pane::Key(VK_ESCAPE.0));
        a.options_input(Pane::Leave);
        // Tujuan keyboard.
        a.option_photo_of(0, 0.0, SIZE, 1.0).unwrap();
        for n in 0..8 {
            a.options_input(Pane::Key(VK_TAB.0));
            shot(a, &format!("{tone}-tab-{n}"), SIZE, 1.0, 1e9);
        }
        a.options_input(Pane::Down(600, 40));
        // Mencari, lalu memilih hasilnya.
        for (text, name) in [("kalender", "cari"), ("zzz", "cari-kosong")] {
            a.options_input(Pane::Down(100, 86));
            a.options_input(Pane::Up(100, 86));
            a.edit_option(Field::all, 0.0);
            text.encode_utf16().for_each(|c| a.options_input(Pane::Char(c)));
            shot(a, &format!("{tone}-{name}"), SIZE, 1.0, 1e9);
            if name == "cari" {
                let now = a.now();
                a.run_option(Hit::Found(6), now);
                shot(a, &format!("{tone}-cari-pilih"), SIZE, 1.0, now);
            }
        }
        a.options.as_mut().unwrap().clear_find();
        // Baris yang sedang dipindah.
        let (r, _) = place(a, "Halaman", |_, h| matches!(h, Hit::Grip(_)));
        a.options_input(Pane::Down(r.cx() as i32, r.cy() as i32));
        a.options_input(Pane::Move(r.cx() as i32, r.cy() as i32 + 120));
        shot(a, &format!("{tone}-pindah"), SIZE, 1.0, 1e9);
        a.options_input(Pane::Blur);
        a.options.as_mut().unwrap().sort = None;
        // Bentuk lain yang hanya muncul untuk setelan tertentu.
        let before = a.set.clone();
        a.change(|s| (s.theme, s.surface_color, s.surface_fill, s.surface_color2) = (if light { NotchTheme::Light } else { NotchTheme::Custom }, "#16213A".into(), SurfaceFill::Full, "#F3E9D8".into()));
        let s = a.option_photo_of(at("Tampilan"), 0.0, SIZE, 1.0).unwrap();
        save(&s, &format!("{tone}-warna-sendiri"));
        a.change(|s| *s = before.clone());
        a.change(|s| (s.worship, s.prayer_sound, s.custom_times) = (WorshipMode::Custom, PrayerSound::Takbir, sections::read_times("Doa pagi 05.30\nDoa malam 20.00")));
        let s = a.option_photo_of(at("Ibadah"), 0.0, SIZE, 1.0).unwrap();
        save(&s, &format!("{tone}-jadwal"));
        a.change(|s| *s = before);
        // Kabar panjang dengan tombol untuk mengurungkannya.
        let now = a.now();
        a.run_option(Hit::Reset, now);
        shot(a, &format!("{tone}-urungkan"), (704, 560), 1.0, 0.0);
        let now = a.now();
        a.run_option(Hit::Undo, now);
    }
    a.change(|s| s.theme = NotchTheme::Dark);
    // Bola sakelar yang bergeser, lalu halaman yang baru dibuka.
    let (r, _) = place(a, "Umum", row("Sapaan saat HanzDeck dimulai"));
    shot(a, "gerak-sakelar-0", SIZE, 1.0, a.now());
    a.options_input(Pane::Down(r.cx() as i32, r.cy() as i32));
    a.options_input(Pane::Up(r.cx() as i32, r.cy() as i32));
    a.options_input(Pane::Leave);
    let start = a.now();
    for ms in [0, 40, 90, 160, 320] {
        shot(a, &format!("gerak-sakelar-{ms}"), SIZE, 1.0, start + ms as f64);
    }
    a.run_option(Hit::Section(3), start);
    for ms in [0, 40, 90, 260] {
        shot(a, &format!("gerak-halaman-{ms}"), SIZE, 1.0, start + ms as f64);
    }
    // Bagian bawah halaman yang panjang, dengan beberapa widget yang sudah terpasang.
    for n in [0, 1, 8] {
        a.order(("widget", "tambah", n));
    }
    a.change(|s| (s.dock_icon_folder, s.backup_folder) = (r"D:\Ikon\Paket dengan nama yang sangat panjang sekali".into(), r"D:\Cadangan HanzDeck".into()));
    for (i, s) in SECTIONS.iter().enumerate() {
        let shot = a.option_photo_of(i, f32::MAX, SIZE, 1.0).unwrap();
        if a.options.as_ref().unwrap().most > 0.0 {
            save(&shot, &format!("bawah-{i:02}-{}", s.title.replace(' ', "-")));
        }
    }
    // Jendela terkecil, dan skala layar lain.
    for (i, s) in SECTIONS.iter().enumerate() {
        let shot = a.option_photo_of(i, 0.0, (704, 560), 1.0).unwrap();
        save(&shot, &format!("sempit-{i:02}-{}", s.title.replace(' ', "-")));
    }
    for (k, name) in [(1.25, "125"), (1.5, "150")] {
        for title in ["Umum", "Tampilan", "Wallpaper", "Kalender"] {
            let shot = a.option_photo_of(at(title), 0.0, ((SIZE.0 as f32 * k) as i32, (SIZE.1 as f32 * k) as i32), k).unwrap();
            save(&shot, &format!("skala-{name}-{title}"));
        }
    }
    let _ = std::fs::remove_dir_all(a.folder());
}

/// Lama menggambar satu bingkai tiap bagian; dijalankan manual saat mengubah penggambarannya.
#[test]
#[ignore = "mengukur kecepatan"]
fn lama_menggambar() {
    let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
    let mut app = App::trial("lama-gambar");
    app.sample();
    crate::parts::wallpaper::sample(&mut app);
    for (i, s) in SECTIONS.iter().enumerate() {
        app.option_photo_of(i, 0.0, SIZE, 1.0).unwrap();
        let start = std::time::Instant::now();
        (0..20).for_each(|_| drop(app.option_photo_of(i, 0.0, SIZE, 1.0).unwrap()));
        println!("{:5.1} ms  {}", start.elapsed().as_secs_f64() * 50.0, s.title);
    }
    let _ = std::fs::remove_dir_all(app.folder());
}
