//! Memotret tampilan dengan nama, ukuran, data, dan keadaan yang sama dengan `HanzDeck.exe --snapshot` versi C#, supaya keduanya
//! bisa dibandingkan piksel demi piksel. Hanya berjalan bila HANZDECK_BANDING berisi folder tujuannya; HANZDECK_SARING
//! membatasinya ke nama yang memuat salah satu potongan teks ini, dipisah koma. HANZDECK_BAHASA=en memotret jendela Pengaturan
//! dengan bahasa dan kebiasaan Inggris Amerika, seperti foto versi C# di komputer yang belum diatur.
use super::*;
use crate::{
    options::SECTIONS,
    parts::{chat, prompter::Prompter, search::Search, shelf::Shelf, translate},
    settings::*,
};

/// Skala layar contoh versi C# dan warna di belakang notch-nya.
pub const K: f32 = 1.15;
pub const BACK: [u8; 3] = [0xAA, 0x82, 0x5A];
pub const WINDOW: [u8; 3] = [0x20, 0x20, 0x20];
/// Ukuran jendela Pengaturan di foto versi C#, dan bagian isinya; sisanya tempat bingkai yang dibiarkan polos.
const OPTIONS: (i32, i32) = (990, 782);
const INSIDE: (i32, i32) = (974, 743);

pub struct Stage {
    to: PathBuf,
    only: Vec<String>,
}

impl Stage {
    pub fn new() -> Option<Stage> {
        let to = PathBuf::from(std::env::var_os("HANZDECK_BANDING")?);
        let _ = std::fs::create_dir_all(&to);
        let only = std::env::var("HANZDECK_SARING").unwrap_or_default();
        Some(Stage { to, only: only.split(',').filter(|s| !s.is_empty()).map(str::to_owned).collect() })
    }
    pub fn wants(&self, name: &str) -> bool {
        self.only.is_empty() || self.only.iter().any(|o| name.contains(o.as_str()))
    }
    /// Apakah ada yang diminta dari kelompok nama ini.
    pub fn group(&self, prefix: &str) -> bool {
        self.only.is_empty() || self.only.iter().any(|o| o.contains(prefix) || prefix.contains(o.as_str()))
    }
    /// Menyimpan gambarnya di atas latar polos ini.
    pub fn save(&self, s: &Surface, name: &str, back: [u8; 3]) {
        let px = s.pixels().chunks_exact(4).flat_map(|p| over(p, back)).collect();
        self.write(name, (s.w, s.h), px);
    }
    /// Menyimpan piksel BGRA yang sudah penuh.
    pub fn write(&self, name: &str, (w, h): (i32, i32), px: Vec<u8>) {
        if !self.wants(name) {
            return;
        }
        let n = |v: i32| v.to_le_bytes();
        let head = [&b"BM"[..], &n(54 + px.len() as i32), &n(0), &n(54), &n(40), &n(w), &n(-h), &[1, 0, 32, 0], &n(0), &n(px.len() as i32), &n(0), &n(0), &n(0), &n(0)].concat();
        let _ = std::fs::write(self.to.join(format!("{name}.bmp")), [head, px].concat());
    }
    /// Sama, tetapi di atas wallpaper contoh yang dibentangkan memenuhi kanvasnya.
    fn on_wall(&self, a: &mut App, name: &str, wall: &Surface) {
        let Some(s) = self.picture(a, name) else { return };
        // Seperti `UniformToFill`: diperbesar sampai menutupi, lalu dipotong di tengah.
        let k = (s.w as f32 / wall.w as f32).max(s.h as f32 / wall.h as f32);
        let (x0, y0) = ((wall.w as f32 * k - s.w as f32) / 2.0, (wall.h as f32 * k - s.h as f32) / 2.0);
        let (from, mut px) = (wall.pixels(), s.pixels().to_vec());
        for (i, p) in px.chunks_exact_mut(4).enumerate() {
            let (x, y) = ((i as i32 % s.w) as f32, (i as i32 / s.w) as f32);
            let at = (((y + y0) / k) as i32).clamp(0, wall.h - 1) * wall.w + (((x + x0) / k) as i32).clamp(0, wall.w - 1);
            let clear = 255 - p[3] as u32;
            (0..3).for_each(|c| p[c] = (p[c] as u32 + (from[at as usize * 4 + c] as u32 * clear + 127) / 255).min(255) as u8);
            p[3] = 255;
        }
        let out = Surface::new(s.w, s.h).unwrap();
        let _ = std::fs::write(self.to.join(format!("{name}.bmp")), { let mut o = out; o.pixels_mut().copy_from_slice(&px); bmp24(&o) });
    }
    /// Notch dalam keadaannya sekarang, setelah semua gerakannya selesai.
    fn notch(&self, a: &mut App, name: &str) {
        if let Some(s) = self.picture(a, name) {
            self.save(&s, name, BACK);
        }
    }
    fn picture(&self, a: &mut App, name: &str) -> Option<Surface> {
        if !self.wants(name) {
            return None;
        }
        a.show_tab();
        a.step(f64::from(1u32 << 20));
        a.stats = Stats { battery: Some(79), plugged: true, ..sample_stats() };
        a.refresh_idle(f64::from(1u32 << 20));
        for x in [&mut a.progress, &mut a.closed_h, &mut a.closed_w, &mut a.open_h, &mut a.fade, &mut a.slide, &mut a.glow] {
            *x = Anim::still(x.to());
        }
        let p = a.progress.to();
        let h = if p > 0.0 { a.open_h.to() * a.compact() } else { a.closed_h.to() } + a.top() + 28.0;
        let s = Surface::new((740.0 * K).round() as i32, (h * K).round() as i32).unwrap();
        a.draw(&s, 9e9, p, K).unwrap();
        Some(s)
    }
    fn page(&self, a: &mut App, page: Page, kind: &str) {
        a.page = page;
        a.focus = None;
        // Halaman yang dipilih langsung siap diketik.
        if matches!(page, Page::Search | Page::Chat | Page::Translate) {
            a.on_page(page, |p, a| p.selected(a, 0.0));
        }
        let at = Page::NAV.iter().position(|n| n.0 == page).unwrap();
        self.notch(a, &format!("hal-{at:02}-{page:?}-{kind}"));
    }
}

/// Satu piksel dengan alpha yang sudah dikalikan, di atas warna ini.
pub fn over(p: &[u8], back: [u8; 3]) -> [u8; 4] {
    let clear = 255 - p[3] as u32;
    let c = |i: usize| (p[i] as u32 + (back[i] as u32 * clear + 127) / 255).min(255) as u8;
    [c(0), c(1), c(2), 255]
}

/// Keadaan yang sudah disiapkan untuk foto biasa, dicari menurut namanya.
fn set(a: &mut App, name: &str) {
    let found = chat::page::SHOTS.iter().chain(&translate::SHOTS).chain(&parts::coding::SHOTS).find(|s| s.0 == name);
    found.unwrap_or_else(|| panic!("tidak ada keadaan {name}")).2(a);
}

#[test]
fn foto_untuk_dibandingkan() {
    let Some(s) = Stage::new() else { return };
    unsafe {
        let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
    }
    let english = std::env::var("HANZDECK_BAHASA").is_ok_and(|l| l == "en");
    let _bahasa = lang::only(if english { "en" } else { "id" });
    clock::set_style(if english { ClockStyle::Hours12 } else { ClockStyle::Hours24 });
    let mut app = App::trial("banding");
    let a = &mut app;
    if ["hal-", "pesan", "tutup", "bentuk", "kaca-notch"].iter().any(|g| s.group(g)) {
        pages(&s, a);
        messages(&s, a);
    }
    if s.wants("atur-") || s.only.iter().any(|o| o.starts_with("atur")) || s.wants("data-baru-cadangan") {
        options(&s, a, english);
    }
    let _ = std::fs::remove_dir_all(a.folder());
}

/// Jendela Pengaturan, dengan setelan yang sama dengan `pengaturan.json` di sebelah foto versi C#.
fn options(s: &Stage, a: &mut App, english: bool) {
    a.change(|s| {
        if !english {
            (s.language, s.clock) = (AppLanguage::Indonesian, ClockStyle::Hours24);
        } else {
            (s.week_start, s.fahrenheit, s.prayer_method, s.currency) = (DayOfWeek::Sunday, true, PrayerMethod::NorthAmerica, "$".into());
        }
        (s.control_size, s.home_wide) = (ControlSize::Large, true);
        (s.music_style, s.pomodoro_style, s.shelf_style, s.water_style, s.prayer_style) = (MusicStyle::Cassette, PomodoroStyle::Wheel, ShelfStyle::Classic, WaterStyle::Classic, PrayerStyle::Ring);
        (s.calendar_week_view, s.windows_notifications, s.lyrics_online) = (true, true, false);
        if !s.shortcuts.iter().any(|x| x.name == "Notepad") {
            s.shortcuts.push(Shortcut { name: "Notepad".into(), target: r"C:\Windows\System32\notepad.exe".into(), glyph: None });
        }
    });
    a.sample();
    // Versi C# memotret baterai komputernya, yang saat itu 79% dan sedang diisi.
    a.stats = Stats { battery: Some(79), plugged: true, ..sample_stats() };
    a.with::<parts::calendar::Calendar>(|c, a| c.sample(a));
    set(a, "aicoding-sesi");
    for i in 0..SECTIONS.len() {
        let name = format!("atur-{i:02}");
        if !s.wants(&name) {
            continue;
        }
        let (before, timers) = (a.set.clone(), a.timers.clone());
        if english {
            clock::set_style(ClockStyle::Hours12);
        }
        match SECTIONS[i].title {
            // Difoto di sesi lain, setelah kegiatan di tengah bilahnya dimatikan.
            "Bilah tertutup" => (a.set.show_ai_in_bar, a.set.show_music_in_bar, a.set.prayer_in_bar, a.timers) = (false, false, false, Timers::default()),
            "Tanya AI" => set(a, "tanya-mulai"),
            "AI coding" => set(a, "aicoding-lepas"),
            // Notch contohnya menyanyikan baris yang sama dengan notch aslinya. Fotonya diambil pada waktu nol.
            "Umum" | "Tampilan" => a.as_demo(|a| a.refresh_idle(-1000.0)),
            _ => {}
        }
        let mut shot = a.option_photo_of(i, 0.0, INSIDE, 1.0).unwrap();
        if SECTIONS[i].title == "Wallpaper" {
            // Gambarnya dibuat di latar setelah halamannya tampil, seperti di versi C#.
            a.until("pratinjau wallpaper", parts::wallpaper::ready);
            shot = a.option_photo_of(i, 0.0, INSIDE, 1.0).unwrap();
        }
        (a.set, a.timers) = (before, timers);
        s.save(&framed(&shot), &name, WINDOW);
    }
    // Bagian Umum yang digulir sampai ke bawah.
    a.with::<parts::backup::Backup>(|b, _| b.unused());
    let end = a.option_photo_of(0, f32::MAX, INSIDE, 1.0).unwrap();
    s.save(&framed(&end), "data-baru-cadangan", WINDOW);
}
/// Isi jendela Pengaturan di sudut kiri atas gambar seukuran jendelanya.
fn framed(shot: &Surface) -> Surface {
    let mut whole = Surface::new(OPTIONS.0, OPTIONS.1).unwrap();
    let (from, to, wide) = (shot.pixels(), whole.pixels_mut(), INSIDE.0 as usize * 4);
    for y in 0..INSIDE.1 as usize {
        to[y * OPTIONS.0 as usize * 4..][..wide].copy_from_slice(&from[y * wide..][..wide]);
    }
    whole
}

fn pages(s: &Stage, a: &mut App) {
    s.notch(a, "tutup-biasa");
    a.ctl.toggle_pin();
    for (page, ..) in Page::NAV {
        s.page(a, page, "kosong");
    }
    a.sample();
    a.set.windows_notifications = true;
    a.act(Act::OpenNote(a.notes.items[0].id));
    set(a, "aicoding-sesi");
    set(a, "tanya-mulai");
    a.page = Page::Home;
    for (page, ..) in Page::NAV {
        s.page(a, page, "isi");
        if page == Page::Notifications {
            a.today.iter_mut().for_each(|e| e.missed = false);
        }
    }
    (a.set.music_style, a.set.floating_lyrics, a.set.floating_lyrics_locked) = (MusicStyle::Cassette, true, true);
    s.page(a, Page::Music, "kaset");
    (a.set.music_style, a.set.floating_lyrics, a.set.floating_lyrics_locked) = (MusicStyle::Cover, false, false);
    let synced = std::mem::replace(&mut a.lyrics, lyrics::Lyrics::plain(&(1..=14).map(|i| if i % 5 == 0 { String::new() } else { format!("Baris ke-{i} dari lirik yang tidak punya penanda waktu") }).collect::<Vec<_>>().join("\n")).map_or(Found::Missing, Found::Ready));
    s.page(a, Page::Music, "lirik-polos");
    a.lyrics = synced;
    (a.set.prayer_style, a.set.water_style, a.set.calendar_week_view) = (PrayerStyle::Ring, WaterStyle::Classic, true);
    s.page(a, Page::Prayer, "cincin");
    s.page(a, Page::Calendar, "pekan");
    s.page(a, Page::Water, "klasik");
    a.set.control_size = ControlSize::Small;
    s.page(a, Page::Control, "kecil");
    a.set.control_opacity = 40;
    s.page(a, Page::Control, "tembus");
    (a.set.control_size, a.set.control_opacity) = (ControlSize::Large, 100);
    s.page(a, Page::Control, "besar");
    a.power_menu = true;
    s.page(a, Page::Control, "daya");
    a.power_menu = false;
    for (text, kind) in [("kal", "hasil"), ("15% dari 80rb", "hitung"), ("100 usd", "kurs"), ("50rb ke ringgit", "kurs-tujuan")] {
        a.page = Page::Search;
        a.with::<Search>(|p, a| p.sample(a, text));
        s.page(a, Page::Search, kind);
    }
    for (state, kind) in [("tanya-menunggu", "menunggu"), ("tanya-jawaban", "jawaban"), ("tanya-gagal", "gagal"), ("tanya-model", "model"), ("tanya-model-tanpa-kunci", "model-tanpa-kunci")] {
        set(a, state);
        s.page(a, Page::Chat, kind);
    }
    set(a, "terjemah-hasil");
    s.page(a, Page::Translate, "hasil");
    sample_tools(a);
    s.page(a, Page::Prompter, "naskah");
    s.page(a, Page::Color, "hidup");
    a.hud = Some((Hud::volume(0.64, false), f64::MAX));
    s.page(a, Page::System, "indikator");
    a.hud = None;
    a.set.home_wide = true;
    a.set.shortcuts.push(Shortcut { name: "Notepad".into(), target: r"C:\Windows\System32\notepad.exe".into(), glyph: None });
    s.page(a, Page::Home, "lebar");
    for (kind, name) in [(Clockwork::Pomodoro, "pomodoro"), (Clockwork::Stopwatch, "stopwatch")] {
        a.kind = kind;
        s.page(a, Page::Timer, name);
    }
    (a.set.pomodoro_style, a.set.shelf_style, a.kind) = (PomodoroStyle::Wheel, ShelfStyle::Classic, Clockwork::Pomodoro);
    s.page(a, Page::Timer, "roda");
    s.page(a, Page::Shelf, "klasik");
    a.with::<Shelf>(|p, _| p.sample_adding(true));
    s.page(a, Page::Shelf, "alamat");
    a.show_all = true;
    s.notch(a, "hal-99-semua");
    (a.show_all, a.page) = (false, Page::Home);
    let _ = a.part::<Prompter>();
}

fn messages(s: &Stage, a: &mut App) {
    const NOW: f64 = (1u32 << 20) as f64;
    let card = |a: &mut App, name: &str| {
        a.alert_until = f64::MAX;
        s.notch(a, name);
        (a.alert, a.page) = (None, Page::Home);
        a.alerts.clear();
    };
    let keys = |all: &[&str]| all.iter().map(|l| (lang::t(l), ("", "", 0))).collect::<Vec<_>>();
    a.set.alert_volume = 0;
    a.alert = Some(Alert { actions: keys(&["Mulai", "Tambah 5 menit"]), ..Alert::new("\u{E916}", lang::t("Sesi fokus selesai"), lang::f("Jeda {0} menit.", &[&5])) });
    card(a, "pesan-kartu");
    a.with::<parts::sensor::Sensors>(|p, a| p.offer(a, NOW));
    card(a, "pesan-kipas");
    a.with::<parts::update::Update>(|p, a| p.pretend(a, NOW));
    card(a, "pesan-pembaruan");
    a.with::<parts::reminders::Reminding>(|p, a| p.alert(a, 0));
    a.page = Page::Reminders;
    card(a, "pesan-pengingat");
    a.set.alert_style = AlertStyle::Line;
    a.alert = Some(Alert::new("\u{E916}", lang::t("Timer selesai"), lang::f("{0} sudah berlalu.", &[&lang::f("{0} menit", &[&10])])));
    card(a, "pesan-baris");
    a.set.alert_style = AlertStyle::Card;
    let shot: Vec<u8> = (0..400 * 250 * 4).map(|i| if i % 4 == 3 { 255 } else { (i / 1600 % 256) as u8 }).collect();
    let image = crate::win::icons::picture(400, 250, shot);
    a.alert = Some(Alert { image: Some(Badge::Shot(std::sync::Arc::new(image))), actions: keys(&["Buka", "Lihat di folder", "Taruh di rak"]), ..Alert::new("\u{E722}", lang::t("Tangkapan layar disalin dan disimpan"), "400 × 250") });
    card(a, "pesan-tangkapan");

    a.ctl.toggle_pin();
    a.today.iter_mut().take(1).for_each(|e| e.missed = true);
    s.notch(a, "tutup-timer");
    a.timers.pomodoro = Default::default();
    s.notch(a, "tutup-kegiatan");
    for (hud, kind) in [(Hud::volume(0.64, false), "volume"), (Hud { value: "76%".into(), ..Hud::text("\u{E945}", lang::t("Mengisi daya")) }, "daya"), (Hud { warn: true, ..Hud::text("\u{F384}", lang::t("Internet terputus")) }, "jaringan")] {
        a.hud = Some((hud, f64::MAX));
        s.notch(a, &format!("tutup-indikator-{kind}"));
    }
    a.hud = None;
    if s.group("bentuk") {
        shapes(s, a);
    }
    if s.group("kaca-notch") {
        glass(s, a);
    }
}

/// Bentuk lain notch yang tertutup.
fn shapes(s: &Stage, a: &mut App) {
    (a.set.notch_minimal, a.set.thin_on_split, a.set.idle_eyes, a.set.show_music_in_bar, a.set.show_ai_in_bar, a.set.prayer_in_bar) = (false, true, true, false, false, false);
    let face = |a: &mut App, x, y, name: &str| {
        a.eyes.face(x, y);
        s.notch(a, name);
    };
    for (name, x, y) in [("bentuk-mata", 0.0, 0.0), ("bentuk-mata-kiri", -0.8, 0.5), ("bentuk-mata-kanan", 0.85, 0.7)] {
        face(a, x, y, name);
    }
    a.shut_eyes(true);
    face(a, 0.0, 0.0, "bentuk-mata-sandi");
    a.shut_eyes(false);
    a.set.eye_style = EyeStyle::Classic;
    face(a, 0.7, 0.6, "bentuk-mata-klasik");
    (a.set.eye_style, a.set.theme) = (EyeStyle::Glow, NotchTheme::Light);
    a.th = Theme::of(&a.set, true);
    face(a, 0.0, 0.0, "bentuk-mata-terang");
    a.set.theme = NotchTheme::Dark;
    a.th = Theme::of(&a.set, false);
    a.look = Look::Thin;
    s.notch(a, "bentuk-tipis");
    (a.look, a.set.notch_minimal) = (Look::Minimal, true);
    s.notch(a, "bentuk-minimal");
    (a.look, a.set.notch_minimal, a.set.idle_eyes, a.set.thin_on_split) = (Look::Full, false, false, false);
    (a.set.show_music_in_bar, a.set.show_ai_in_bar) = (true, true);
}

/// Notch kaca di atas wallpaper contoh yang sama.
fn glass(s: &Stage, a: &mut App) {
    a.timers.pomodoro = Default::default();
    for (kind, bright) in [("gelap", false), ("cerah", true)] {
        let wall = wall(a, bright);
        let path = Path::new(&a.folder()).join("dinding.bmp");
        std::fs::write(&path, bmp24(&wall)).unwrap();
        (a.set.backdrop, a.set.center_slot) = (NotchBackdrop::Glass, IdleSlot::Date);
        a.set.style = if bright { NotchStyle::Floating } else { NotchStyle::Attached };
        a.glass = wallpaper::blurred(&path.to_string_lossy(), (1920, 1080), a.set.glass_blur);
        a.ctl.toggle_pin();
        for page in [Page::Today, Page::Home, Page::Music] {
            a.page = page;
            s.on_wall(a, &format!("kaca-notch-{kind}-{page:?}"), &wall);
        }
        a.ctl.toggle_pin();
        s.on_wall(a, &format!("kaca-notch-{kind}-tutup"), &wall);
    }
    (a.set.backdrop, a.set.style, a.set.center_slot, a.glass) = (NotchBackdrop::Plain, NotchStyle::Attached, IdleSlot::Empty, None);
}
fn wall(a: &App, bright: bool) -> Surface {
    let s = Surface::new(1536, 960).unwrap();
    let (top, low, sun, hill) = if bright { (0x9FD8FF, 0xFFF1D6, 0xFFFFFF, 0x5FA86E) } else { (0x2A1B5E, 0xE05A8C, 0xFFB35C, 0x1D244A) };
    let (g, c) = (a.gfx(), crate::theme::rgb);
    g.begin(&s).unwrap();
    g.place(1.0, 0.0, 0.0);
    g.fade_fill(rect(0.0, 0.0, 1536.0, 960.0), 0.0, c(top), c(low));
    g.oval(930.0, 210.0, 130.0, 130.0, c(sun));
    g.oval(470.0, 120.0, 150.0, 90.0, c(0x359DE8));
    g.oval(500.0, 1000.0, 900.0, 380.0, c(hill));
    g.end().unwrap();
    s
}
/// Berkas BMP dari gambar yang tidak tembus pandang.
fn bmp24(s: &Surface) -> Vec<u8> {
    let n = |v: i32| v.to_le_bytes();
    let px = s.pixels();
    [&b"BM"[..], &n(54 + px.len() as i32), &n(0), &n(54), &n(40), &n(s.w), &n(-s.h), &[1, 0, 32, 0], &n(0), &n(px.len() as i32), &n(0), &n(0), &n(0), &n(0), px].concat()
}
