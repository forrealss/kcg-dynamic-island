//! Isi tiap bagian Pengaturan. Hanya setelan yang benar-benar berfungsi yang ditampilkan.
use super::{Action, Cmd, Editor, Item, List, Row, Set, SetNumber, SetText, TRASH};
use crate::{
    Page,
    app::{Alert, App, Hud},
    clock,
    core::{layout, prayer::{NAMES, method_name}, water::volume},
    lang::{AVAILABLE, code, f, t},
    pages::control::module_name,
    settings::*,
    parts::{Call, widget_art},
    win::{shell, tone, window, wording},
};
use std::rc::Rc;

pub struct Section {
    pub group: &'static str,
    pub title: &'static str,
    pub icon: (&'static str, &'static str),
}

const fn section(group: &'static str, title: &'static str, glyph: &'static str, color: &'static str) -> Section {
    Section { group, title, icon: (glyph, color) }
}

pub const SECTIONS: [Section; 30] = [
    section("", "Umum", "\u{E713}", "#74839A"),
    section("Notch", "Tampilan", "\u{E790}", "#7652DD"),
    section("Notch", "Bilah tertutup", "\u{E8A1}", "#277DCF"),
    section("Notch", "Halaman", "\u{E8A9}", "#465FD6"),
    section("Notch", "Beranda", "\u{E80F}", "#E37A20"),
    section("Notch", "Interaksi", "\u{E7C9}", "#B24EA6"),
    section("Desktop", "Dock", "\u{E7F4}", "#168EBC"),
    section("Desktop", "Bar atas", "\u{E700}", "#387CDF"),
    section("Desktop", "Menu Mulai", "\u{E80A}", "#446CDD"),
    section("Desktop", "Stage Manager", "\u{E7F8}", "#8053D9"),
    section("Desktop", "Widget", "\u{ECA5}", "#258D75"),
    section("Desktop", "Wallpaper", "\u{E91B}", "#3579CD"),
    section("Desktop", "Layar siaga", "\u{E708}", "#6152CE"),
    section("Sistem", "Pusat Kontrol", "\u{E9E9}", "#687990"),
    section("Sistem", "Indikator", "\u{E995}", "#1886CC"),
    section("Sistem", "Pintasan keyboard", "\u{E765}", "#73788C"),
    section("Sistem", "Tangkapan dan pencarian", "\u{E722}", "#9761BE"),
    section("Sistem", "Notifikasi", "\u{E91C}", "#DA4858"),
    section("Sistem", "Peringatan", "\u{EA8F}", "#CB682F"),
    section("Sehari-hari", "Waktu", "\u{E916}", "#DF7524"),
    section("Sehari-hari", "Harian", "\u{E9D5}", "#168A68"),
    section("Sehari-hari", "Kalender", "\u{E787}", "#D8414D"),
    section("Sehari-hari", "Ibadah", "\u{E823}", "#118F7F"),
    section("Sehari-hari", "Lokasi dan cuaca", "\u{E753}", "#108BCA"),
    section("Lainnya", "Rak dan clipboard", "\u{E8C8}", "#4081CE"),
    section("Lainnya", "Musik dan lirik", "\u{E8D6}", "#E24666"),
    section("Lainnya", "Alat", "\u{E90F}", "#71788D"),
    section("Lainnya", "Tanya AI", "\u{E8F2}", "#0D967B"),
    section("Lainnya", "AI coding", "\u{E943}", "#B7603C"),
    section("Lainnya", "Tentang", "\u{E946}", "#337BD5"),
];

const CORE: [&str; 15] = ["Umum", "Tampilan", "Bilah tertutup", "Halaman", "Beranda", "Interaksi", "Pusat Kontrol", "Indikator", "Peringatan", "Waktu", "Harian", "Ibadah", "Lokasi dan cuaca", "Musik dan lirik", "Tentang"];

/// Bagian ini punya isi, jadi ditampilkan di daftar.
pub fn filled(a: &App, title: &str) -> bool {
    !wording::absent(title) && (CORE.contains(&title) || a.parts.iter().flatten().any(|p| p.sections().contains(&title)))
}

/// Penyusun baris, dipakai juga oleh fitur di `parts`.
pub struct Rows(pub Vec<Row>);

impl Rows {
    /// Judul kelompok; baris sesudahnya berada di lembar yang sama.
    pub fn head(&mut self, t: &'static str) {
        self.0.push(Row::Header(t));
    }
    pub fn note(&mut self, t: &'static str) {
        self.0.push(Row::Note(t.into()));
    }
    /// Masalah pada baris di atasnya; sudah diterjemahkan oleh pemanggilnya.
    pub fn warn(&mut self, text: String) {
        self.0.push(Row::Warn(text));
    }
    /// Kabar tentang baris di atasnya, boleh kosong; sudah diterjemahkan oleh pemanggilnya.
    pub fn reply(&mut self, text: String) {
        self.0.push(Row::Reply(text));
    }
    /// Pengganti daftar yang masih kosong.
    pub fn plain(&mut self, t: &'static str) {
        self.0.push(Row::Plain(t));
    }
    pub fn item(&mut self, label: impl Into<String>, editor: Editor) -> &mut Item {
        self.0.push(Row::Item(Item { label: label.into(), note: None, value: None, status: String::new(), dot: None, icon: None, grip: None, editor, tips: vec![], gap: 0.0, plain: false }));
        match self.0.last_mut() {
            Some(Row::Item(i)) => i,
            _ => unreachable!(),
        }
    }
    pub fn toggle(&mut self, label: &str, on: bool, set: fn(&mut Settings, bool)) {
        self.item(label, Editor::Switch { on, enabled: true, set: Rc::new(move |s| set(s, !on)) });
    }
    pub fn choice<T: Clone + PartialEq + 'static>(&mut self, label: &str, options: &[(&str, T)], now: T, set: fn(&mut Settings, T)) {
        let at = options.iter().position(|o| o.1 == now);
        let options = options.iter().map(|(name, v)| (t(name), Rc::new({ let v = v.clone(); move |s: &mut Settings| set(s, v.clone()) }) as Set)).collect();
        self.item(label, Editor::Choice { options, now: at });
    }
    pub fn range(&mut self, label: &str, (min, max, step): (i32, i32, i32), value: i32, show: fn(i32) -> String, set: fn(&mut Settings, i32)) -> &mut Item {
        self.item(label, Editor::Range { min, max, step, value, show, set: Rc::new(set) as SetNumber, enabled: true, least: 0.0, stride: step })
    }
    /// Isi daftar yang bisa diurutkan, dengan tombol untuk membuangnya.
    pub fn listed(&mut self, name: &str, list: List, i: usize, remove: fn(&mut Settings, usize)) {
        let item = self.item(name, Editor::Buttons(vec![(TRASH, Action::Set(Rc::new(move |s| remove(s, i))))]));
        item.grip = Some((list, Some(i)));
    }
    pub fn action(&mut self, label: impl Into<String>, button: &'static str, c: Cmd) {
        self.item(label, Editor::Buttons(vec![(button, Action::Do(c))]));
    }
    /// Tombol yang menjalankan perintah sebuah fitur.
    pub fn call(&mut self, label: impl Into<String>, button: &'static str, c: Call) {
        self.item(label, Editor::Buttons(vec![(button, Action::Part(c))]));
    }
    pub fn set(&mut self, label: impl Into<String>, buttons: Vec<(&'static str, Set)>) {
        self.item(label, Editor::Buttons(buttons.into_iter().map(|(n, s)| (n, Action::Set(s))).collect()));
    }
    pub fn color(&mut self, label: &str, now: &str, set: fn(&mut Settings, String)) {
        self.item(label, Editor::Color { now: now.into(), set: Rc::new(set) as SetText }).gap = 6.0;
    }
    /// Kolom isian satu baris; disimpan saat selesai mengetik bila `valid`.
    pub fn entry(&mut self, label: &str, now: &str, hint: &'static str, set: fn(&mut Settings, String), valid: fn(&str) -> bool) {
        self.item(label, Editor::Entry { now: now.into(), hint, set: Rc::new(set) as SetText, valid });
    }
}

/// Lebar paling sedikit untuk nilai penggesernya.
pub fn least(i: &mut Item, wide: f32) {
    if let Editor::Range { least, .. } = &mut i.editor {
        *least = wide;
    }
}
fn enabled(i: &mut Item, on: bool) {
    match &mut i.editor {
        Editor::Range { enabled, .. } | Editor::Switch { enabled, .. } => *enabled = on,
        _ => {}
    }
}

fn percent(v: i32) -> String {
    format!("{v}%")
}
fn px(v: i32) -> String {
    format!("{v} px")
}
fn minutes(v: i32) -> String {
    f("{0} mnt", &[&v])
}
fn seconds(v: i32) -> String {
    f("{0} dtk", &[&v])
}
/// Selang waktu untuk hal yang muncul sendiri.
fn every(r: &mut Rows, label: &str, now: i32, set: fn(&mut Settings, i32)) {
    let names: Vec<(String, i32)> = [0, 5, 10, 15, 30, 60].into_iter().map(|m| (if m == 0 { t("Tidak") } else { f("Tiap {0} menit", &[&m]) }, m)).collect();
    r.choice(label, &names.iter().map(|n| (n.0.as_str(), n.1)).collect::<Vec<_>>(), now, set);
}
fn hour(v: i32) -> String {
    clock::hm(v as i64 * 3600)
}

pub fn build(a: &App, section: usize) -> Vec<Row> {
    let mut r = Rows(vec![]);
    let s = &a.set;
    match SECTIONS[section].title {
        "Umum" => general(&mut r, a),
        "Tampilan" => look(&mut r, a),
        "Bilah tertutup" => bar(&mut r, s),
        "Halaman" => pages(&mut r, a),
        "Beranda" => home(&mut r, s),
        "Interaksi" => interaction(&mut r, s),
        "Pusat Kontrol" => control(&mut r, s),
        "Indikator" => hud(&mut r, s),
        "Peringatan" => alerts(&mut r, s),
        "Waktu" => time(&mut r, s),
        "Harian" => daily(&mut r, s),
        "Ibadah" => worship(&mut r, s),
        "Lokasi dan cuaca" => place(&mut r, s),
        "Musik dan lirik" => music(&mut r, s),
        "Tentang" => about(&mut r, a),
        _ => {}
    }
    for p in a.parts.iter().flatten().filter(|p| p.sections().contains(&SECTIONS[section].title)) {
        p.rows(a, SECTIONS[section].title, &mut r);
    }
    // Yang tidak ada artinya di sistem ini tidak ditampilkan.
    r.0.retain(|row| match row {
        Row::Item(i) => !wording::skips(&i.label),
        Row::Header(h) => !wording::skips(h),
        Row::Note(n) => !wording::skips(n),
        _ => true,
    });
    // Teks tetapnya diterjemahkan di sini. Yang berasal dari pengguna tidak punya terjemahan, jadi tidak berubah.
    for row in &mut r.0 {
        match row {
            Row::Note(text) => *text = t(text).into(),
            Row::Item(i) if !matches!(i.editor, Editor::Listed { .. }) => {
                i.label = t(&i.label);
                if let Some(note) = i.note.take() {
                    i.status = t(note);
                }
            }
            _ => {}
        }
    }
    r.0
}

fn general(r: &mut Rows, a: &App) {
    let s = &a.set;
    r.head("Umum");
    // Salinan uji memakai folder data lain dan tidak boleh ikut berjalan saat Windows dimulai.
    let own = a.store().0 == crate::default_folder();
    r.item("Mulai saat masuk Windows", if own { Editor::Startup(shell::starts()) } else { Editor::Switch { on: false, enabled: false, set: Rc::new(|_| {}) } });
    r.toggle("Sapaan saat KCG Notch dimulai", s.greeting, |s, v| s.greeting = v);
    r.toggle("Sematkan terbuka saat KCG Notch dimulai", s.keep_open, |s, v| s.keep_open = v);
    r.head("Bahasa dan waktu");
    let mut languages = vec![("Ikuti Windows", AppLanguage::Windows)];
    languages.extend(AVAILABLE.iter().map(|l| (l.2, l.0)));
    r.choice("Bahasa", &languages, s.language, |s, v| s.language = v);
    r.choice("Format jam", &[("Ikuti Windows", ClockStyle::Auto), ("24 jam", ClockStyle::Hours24), ("12 jam", ClockStyle::Hours12)], s.clock, |s, v| s.clock = v);
    r.head("Susunan siap pakai");
    r.note("Mengubah beberapa pengaturan sekaligus. Data, lokasi, widget, dan aplikasi yang tersemat tidak berubah.");
    for (i, p) in PRESETS.iter().enumerate() {
        let x = r.item(p.name, Editor::Buttons(vec![("Pakai", Action::Do(Cmd::Preset(i)))]));
        (x.note, x.icon) = (Some(p.note), Some(p.icon));
    }
    crate::parts::sharing::rows(r);
    crate::parts::sensor::rows(r, a);
    r.head("Pindahkan tata letak");
    r.action("Simpan tata letak ini ke berkas", "Ekspor", Cmd::Export);
    r.action("Pakai tata letak dari berkas", "Impor", Cmd::Import);
    r.note("Berkasnya tidak memuat kalender, lokasi, catatan, API key, atau data pribadi lain.");
    crate::parts::backup::rows(r, a);
    crate::parts::intro::rows(r);
}

/// Folder pengguna, yang namanya tidak ikut tersimpan di berkas tata letak.
fn profile() -> String {
    crate::win::program::home().to_string_lossy().into_owned()
}

fn look(r: &mut Rows, a: &App) {
    let s = &a.set;
    r.0.push(Row::Preview);
    r.head("Tampilan");
    r.choice("Tema", &[("Ikuti Windows", NotchTheme::Windows), ("Gelap", NotchTheme::Dark), ("Terang", NotchTheme::Light), ("Warna sendiri", NotchTheme::Custom)], s.theme, |s, v| s.theme = v);
    if s.theme == NotchTheme::Custom {
        r.color("Warna latar", &s.surface_color, |s, v| s.surface_color = v);
    }
    r.choice("Isian latar", &[("Polos", SurfaceFill::Plain), ("Gradasi lembut", SurfaceFill::Soft), ("Gradasi penuh", SurfaceFill::Full)], s.surface_fill, |s, v| s.surface_fill = v);
    if s.surface_fill == SurfaceFill::Full {
        r.color("Warna kedua", &s.surface_color2, |s, v| s.surface_color2 = v);
    }
    r.range("Butiran", (0, 100, 5), s.surface_grain, percent, |s, v| s.surface_grain = v);
    if s.backdrop == NotchBackdrop::Plain {
        r.range("Kepekatan latar", (40, 100, 5), s.opacity_percent, percent, |s, v| s.opacity_percent = v);
    } else {
        r.range("Keburaman kaca", (0, 100, 5), s.glass_blur, percent, |s, v| s.glass_blur = v);
        r.range("Kepekatan warna kaca", (20, 100, 5), s.glass_tint, percent, |s, v| s.glass_tint = v);
        r.note("Kacanya memakai wallpaper yang diburamkan. Di wallpaper terang, warnanya dipekatkan seperlunya supaya teks tetap terbaca.");
    }
    r.item("Warna aksen", Editor::Accent(ACCENTS.iter().position(|a| a.0.eq_ignore_ascii_case(&s.accent)).unwrap_or(0)));

    r.head("Bentuk");
    use NotchBackdrop::{Glass, Plain};
    use NotchStyle::{Attached, Floating};
    r.choice("Gaya", &[("Klasik", (Attached, Plain)), ("Kaca buram", (Attached, Glass)), ("Melayang", (Floating, Plain)), ("Melayang, kaca buram", (Floating, Glass))], (s.style, s.backdrop), |s, v| (s.style, s.backdrop) = v);
    enabled(r.range("Jarak dari tepi atas", (0, 24, 1), s.top_margin, px, |s, v| s.top_margin = v), s.style == Floating);
    let free = !crate::notch::follows_bar(s) || (!window::monitor(&s.notch_monitor).primary && !s.bar_all_screens);
    enabled(r.range("Tinggi saat tertutup", (28, 44, 1), s.closed_height, px, |s, v| s.closed_height = v), free);
    if !free {
        r.note("Selama bar atas menyala, tinggi notch mengikuti tinggi bar itu.");
    }

    r.head("Letak dan ukuran");
    let mut screens: Vec<(String, String)> = vec![(t("Layar utama"), String::new())];
    screens.extend(window::monitors().into_iter().filter(|m| !m.primary).enumerate().map(|(i, m)| (f("Layar {0}, {1}", &[&(i + 2), &format!("{} × {}", m.w, m.h)]), m.device)));
    if !screens.iter().any(|x| x.1 == s.notch_monitor) {
        screens.push((t("Layar yang sedang dilepas"), s.notch_monitor.clone()));
    }
    let now = screens.iter().position(|x| x.1 == s.notch_monitor);
    let options = screens.into_iter().map(|(name, device)| (name, Rc::new(move |s: &mut Settings| s.notch_monitor = device.clone()) as Set)).collect();
    r.item("Layar", Editor::Choice { options, now });
    r.toggle("Ringkaskan panel notch", s.compact_notch, |s, v| s.compact_notch = v);
    r.choice("Ukuran", &[("Otomatis", 0), ("100%", 100), ("115%", 115), ("130%", 130), ("150%", 150)], s.scale_percent, |s, v| s.scale_percent = v);
    r.toggle("Kunci posisi", s.notch_locked, |s, v| s.notch_locked = v);
    r.note("Bila kuncinya dilepas, notch bisa digeser ke kiri dan kanan dengan menyeret bagian atasnya.");
    let most = a.offset(4000.0).round() as i32;
    let shift = r.range("Geser dari tengah", (-most, most, 1), a.offset(s.notch_offset as f32).round() as i32, px, |s, v| s.notch_offset = v);
    if let Editor::Range { stride, least, enabled, .. } = &mut shift.editor {
        (*stride, *least, *enabled) = (12, 64.0, most > 0);
    }
    r.action("Kembalikan ke tengah layar", "Tengahkan", Cmd::Center);

    r.head("Animasi");
    r.choice("FPS animasi", &[("Otomatis", None), ("30", Some(30)), ("60", Some(60)), ("120", Some(120)), ("144", Some(144))], s.fps, |s, v| s.fps = v);
    r.note("Otomatis mengikuti kecepatan refresh layar, dan turun ke 60 saat penghemat energi Windows menyala.");
    r.toggle("Animasi lebih singkat", s.fast_animation, |s, v| s.fast_animation = v);
}

fn bar(r: &mut Rows, s: &Settings) {
    let slots = [("Kosong", IdleSlot::Empty), ("Jam", IdleSlot::Clock), ("Tanggal", IdleSlot::Date), ("Baterai", IdleSlot::Battery), ("CPU", IdleSlot::Cpu), ("RAM", IdleSlot::Ram), ("Suhu", IdleSlot::Temperature), ("GPU", IdleSlot::Gpu), ("Suhu GPU", IdleSlot::GpuTemperature), ("Tugas hari ini", IdleSlot::Tasks), ("Air minum", IdleSlot::Water)];
    r.0.push(Row::Preview);
    r.head("Bilah tertutup");
    r.choice("Kiri", &slots, s.left_slot, |s, v| s.left_slot = v);
    r.choice("Tengah", &slots, s.center_slot, |s, v| s.center_slot = v);
    r.choice("Kanan", &slots, s.right_slot, |s, v| s.right_slot = v);
    r.set(
        "Susunan slot",
        vec![
            ("Tukar kiri dan kanan", Rc::new(|s| std::mem::swap(&mut s.left_slot, &mut s.right_slot))),
            ("Pulihkan", Rc::new(|s| (s.left_slot, s.center_slot, s.right_slot) = (IdleSlot::Clock, IdleSlot::Empty, IdleSlot::Battery))),
        ],
    );
    r.choice("Cincin status", &[("Tanpa cincin", StatusRing::None), ("Baterai", StatusRing::Battery), ("Target air", StatusRing::Water), ("Tugas selesai", StatusRing::Tasks)], s.ring, |s, v| s.ring = v);
    r.toggle("Tampilkan persentase cincin", s.ring_percent, |s, v| s.ring_percent = v);
    r.head("Mata");
    r.toggle("Mata yang berkedip saat bagian tengah kosong", s.idle_eyes, |s, v| s.idle_eyes = v);
    r.choice("Gaya mata", &[("Bersinar", EyeStyle::Glow), ("Klasik", EyeStyle::Classic)], s.eye_style, |s, v| s.eye_style = v);
    r.toggle("Melirik ke arah kursor", s.eyes_follow, |s, v| s.eyes_follow = v);
    r.toggle("Terpejam saat kata sandi diketik", s.eyes_shy, |s, v| s.eyes_shy = v);
    r.note("KCG Notch hanya menanyakan ke Windows apakah kolom yang dipakai kolom sandi. Isinya tidak pernah dibaca.");
    r.head("Kegiatan di tengah");
    r.note("Kegiatan yang sedang berlangsung tampil di sebelah isi slot tengah.");
    r.toggle("Status AI coding", s.show_ai_in_bar, |s, v| s.show_ai_in_bar = v);
    r.toggle("Timer yang berjalan", s.show_timer_in_bar, |s, v| s.show_timer_in_bar = v);
    r.toggle("Lagu yang diputar", s.show_music_in_bar, |s, v| s.show_music_in_bar = v);
    r.toggle("Lirik menggantikan judul lagu", s.lyrics_in_bar, |s, v| s.lyrics_in_bar = v);
    r.note("Selama lagu diputar, status AI cukup berupa titik, kecuali bila butuh jawabanmu.");
    r.head("Notch minimal");
    r.toggle("Hanya tampilkan jam", s.notch_minimal, |s, v| s.notch_minimal = v);
    r.toggle("Logo kecil di notch minimal dan tipis", s.thin_logo, |s, v| s.thin_logo = v);
    r.head("Mengintip");
    every(r, "Terbuka sendiri sebentar", s.peek_minutes, |s, v| s.peek_minutes = v);
    r.note("Notch terbuka beberapa detik di halaman pertama, lalu tertutup lagi. Notch minimal cukup melebar.");
}

fn pages(r: &mut Rows, a: &App) {
    let s = &a.set;
    r.head("Halaman");
    r.note("Halaman teratas menjadi halaman pertama saat notch dibuka.");
    let hidden = Page::NAV.iter().map(|n| n.0).filter(|p| !s.pages.contains(p));
    for p in s.pages.iter().copied().chain(hidden).filter(|p| a.has_page(*p)) {
        let at = s.pages.iter().position(|x| *x == p);
        let name = Page::NAV.iter().find(|n| n.0 == p).map_or("", |n| n.1);
        let set: Set = Rc::new(move |s| if at.is_some() { s.pages.retain(|x| *x != p) } else { s.pages.push(p) });
        let i = r.item(name, Editor::Switch { on: at.is_some(), enabled: at.is_none() || s.pages.len() > 1, set });
        i.grip = Some((List::Pages, at));
    }
}

fn home(r: &mut Rows, s: &Settings) {
    r.head("Beranda");
    r.choice("Isi halaman", &[("Ringkas", false), ("Lengkap", true)], s.home_wide, |s, v| s.home_wide = v);
    r.note("Mode lengkap menambahkan teks yang terakhir disalin dan baris pintasan di bawah jam.");
    r.head("Hari ini");
    let kinds: Vec<(&str, WidgetKind)> = widget_art::FOR_NOTCH.iter().map(|k| (widget_art::name(*k), *k)).collect();
    // Memilih widget yang sudah tampil di sebelahnya menukar letak keduanya.
    fn place(s: &mut Settings, at: usize, kind: WidgetKind) {
        if s.today_widgets.get(1 - at) == Some(&kind) { s.today_widgets.swap(0, 1) } else if let Some(k) = s.today_widgets.get_mut(at) { *k = kind }
    }
    if let [first, second] = s.today_widgets[..] {
        r.choice("Widget pertama", &kinds, first, |s, v| place(s, 0, v));
        r.choice("Widget kedua", &kinds, second, |s, v| place(s, 1, v));
    }
    r.note("Tampil di halaman Hari ini, di sebelah acara pekan ini dan notifikasi terbaru.");
    r.head("Pintasan");
    for (i, x) in s.shortcuts.iter().enumerate() {
        r.listed(&x.name, List::Shortcuts, i, |s, i| drop(s.shortcuts.remove(i)));
    }
    r.call("Aplikasi, berkas, folder, atau alamat web", "Tambah pintasan", ("pemilih", "beranda", 0));
}

fn interaction(r: &mut Rows, s: &Settings) {
    r.head("Interaksi");
    r.choice("Buka dengan", &[("Arahkan mouse", NotchTrigger::Hover), ("Klik", NotchTrigger::Click)], s.trigger, |s, v| s.trigger = v);
    r.toggle("Ingat halaman terakhir", s.remember_last_page, |s, v| s.remember_last_page = v);
    r.choice("Ikon halaman", &[("Selalu tampil", false), ("Saat bagian atas ditunjuk", true)], s.nav_on_hover, |s, v| s.nav_on_hover = v);
    r.action("Susunan ringkas: notch pendek, animasi singkat, ikon tersembunyi", "Pakai", Cmd::Compact);
    r.head("Layar penuh dan layar terbagi");
    r.choice("Saat aplikasi memakai layar penuh", &[("Sembunyikan notch", FullscreenMode::Hide), ("Notch tipis", FullscreenMode::Thin), ("Tetap tampil", FullscreenMode::Keep)], s.fullscreen, |s, v| s.fullscreen = v);
    r.toggle("Berlaku juga untuk video di browser", s.fullscreen_browsers, |s, v| s.fullscreen_browsers = v);
    r.toggle("Notch tipis saat dua jendela berbagi layar", s.thin_on_split, |s, v| s.thin_on_split = v);
    every(r, "Info sekilas di notch tipis", s.glance_minutes, |s, v| s.glance_minutes = v);
    r.note("Notch tipis hanya garis kecil di tepi atas. Arahkan mouse ke sana untuk membukanya seperti biasa.");
}

fn control(r: &mut Rows, s: &Settings) {
    r.head("Pusat Kontrol");
    r.choice("Ukuran", &[("Kecil", ControlSize::Small), ("Sedang", ControlSize::Medium), ("Besar", ControlSize::Large)], s.control_size, |s, v| s.control_size = v);
    r.range("Kepekatan ubin", (20, 100, 5), s.control_opacity, percent, |s, v| s.control_opacity = v);
    r.head("Modul");
    let hidden = ControlModule::ALL.iter().copied().filter(|m| !s.control_modules.contains(m));
    for m in s.control_modules.iter().copied().chain(hidden) {
        let at = s.control_modules.iter().position(|x| *x == m);
        let set: Set = Rc::new(move |s| if at.is_some() { s.control_modules.retain(|x| *x != m) } else { s.control_modules.push(m) });
        r.item(module_name(m), Editor::Switch { on: at.is_some(), enabled: true, set }).grip = Some((List::Modules, at));
    }
    r.set("Susunan bawaan", vec![("Pulihkan", Rc::new(|s| (s.control_modules, s.control_size, s.control_opacity) = (ControlModule::ALL.to_vec(), ControlSize::Medium, 100)))]);
}

fn hud(r: &mut Rows, s: &Settings) {
    r.head("Indikator");
    r.note("Muncul sebentar di notch saat ada perubahan.");
    r.toggle("Volume dan senyap", s.hud_volume, |s, v| s.hud_volume = v);
    r.toggle("Ganti indikator volume Windows", s.hud_replace_windows, |s, v| s.hud_replace_windows = v);
    r.note("KCG Notch menangani tombol volume di keyboard supaya indikator Windows tidak ikut muncul. Berhenti otomatis saat aplikasi layar penuh dipakai.");
    r.toggle("Kecerahan layar", s.hud_brightness, |s, v| s.hud_brightness = v);
    r.toggle("Pengisi daya dan baterai lemah", s.hud_power, |s, v| s.hud_power = v);
    r.toggle("Jaringan tersambung atau terputus", s.hud_network, |s, v| s.hud_network = v);
    r.toggle("Headset terhubung atau dilepas", s.hud_headset, |s, v| s.hud_headset = v);
    r.toggle("Jeda musik saat headset dilepas", s.headset_pauses_music, |s, v| s.headset_pauses_music = v);
    r.toggle("Caps Lock", s.hud_caps_lock, |s, v| s.hud_caps_lock = v);
    r.note("Untuk Caps Lock, Windows mengirim setiap ketukan tombol ke KCG Notch. Hanya Caps Lock yang diperiksa, yang lain langsung diabaikan dan tidak dicatat.");
    r.action("Contoh indikator", "Coba", Cmd::TryHud);
}

fn alerts(r: &mut Rows, s: &Settings) {
    r.head("Peringatan");
    r.toggle("Mode tenang", s.quiet_mode, |s, v| s.quiet_mode = v);
    r.note("Suara dan peringatan dimatikan. Timer dan pengingat tetap berjalan dan tercatat di aktivitas hari ini.");
    r.choice("Bentuk peringatan", &[("Kartu", AlertStyle::Card), ("Satu baris", AlertStyle::Line)], s.alert_style, |s, v| s.alert_style = v);
    r.choice("Lama tampil", &[("Singkat", AlertDuration::Short), ("Normal", AlertDuration::Normal), ("Lama", AlertDuration::Long)], s.alert_duration, |s, v| s.alert_duration = v);
    r.choice("Nada", &[("Lonceng", AlertSound::Bell), ("Lembut", AlertSound::Soft), ("Naik", AlertSound::Rise), ("Tanpa suara", AlertSound::None)], s.alert_sound, |s, v| s.alert_sound = v);
    r.range("Volume nada", (0, 100, 5), s.alert_volume, percent, |s, v| s.alert_volume = v);
    r.action("Contoh peringatan", "Coba", Cmd::TryAlert);
}

fn time(r: &mut Rows, s: &Settings) {
    r.head("Pomodoro");
    r.choice("Tampilan", &[("Blok", PomodoroStyle::Blocks), ("Roda", PomodoroStyle::Wheel)], s.pomodoro_style, |s, v| s.pomodoro_style = v);
    r.range("Lama fokus", (5, 120, 5), s.pomodoro_focus, minutes, |s, v| s.pomodoro_focus = v);
    r.range("Jeda pendek", (1, 60, 1), s.pomodoro_short, minutes, |s, v| s.pomodoro_short = v);
    r.range("Jeda panjang", (5, 90, 5), s.pomodoro_long, minutes, |s, v| s.pomodoro_long = v);
    r.range("Jeda panjang setelah", (2, 8, 1), s.pomodoro_long_every, |v| f("{0} sesi", &[&v]), |s, v| s.pomodoro_long_every = v);
    r.toggle("Lanjut ke sesi berikutnya otomatis", s.pomodoro_auto_next, |s, v| s.pomodoro_auto_next = v);
    r.head("Saat waktunya habis");
    r.toggle("Bunyikan nada setelah sesi pomodoro", s.pomodoro_sound, |s, v| s.pomodoro_sound = v);
    r.toggle("Kirim juga sebagai notifikasi Windows", s.pomodoro_desktop, |s, v| s.pomodoro_desktop = v);
    r.note("Notifikasi Windows berlaku untuk timer dan pomodoro, dan tetap tersimpan di pusat notifikasi.");
}

fn daily(r: &mut Rows, s: &Settings) {
    r.head("Tugas");
    r.toggle("Ingatkan saat mulai dan tenggat", s.task_alerts, |s, v| s.task_alerts = v);
    least(r.range("Pengingat tugas seharian", (4, 20, 1), s.task_morning_hour, hour, |s, v| s.task_morning_hour = v), 64.0);
    r.head("Air minum");
    r.choice("Tampilan", &[("Cincin", WaterStyle::Ring), ("Klasik, gelas", WaterStyle::Classic)], s.water_style, |s, v| s.water_style = v);
    least(r.range("Target harian", (500, 6000, 250), s.water_goal, volume, |s, v| s.water_goal = v), 66.0);
    least(r.range("Sekali minum", (50, 1000, 50), s.water_glass, volume, |s, v| s.water_glass = v), 66.0);
    r.toggle("Ingatkan minum", s.water_remind, |s, v| s.water_remind = v);
    least(r.range("Jarak pengingat", (15, 240, 15), s.water_interval, minutes, |s, v| s.water_interval = v), 66.0);
    least(r.range("Aktif mulai pukul", (0, 22, 1), s.water_from, hour, |s, v| s.water_from = v), 64.0);
    least(r.range("Aktif sampai pukul", (1, 24, 1), s.water_to, hour, |s, v| s.water_to = v), 64.0);
    r.toggle("Ulangi bunyi sampai ditanggapi", s.water_repeat, |s, v| s.water_repeat = v);
    r.toggle("Kirim juga sebagai notifikasi Windows", s.water_desktop, |s, v| s.water_desktop = v);
    r.call("Catatan air hari ini", "Kosongkan", ("air", "kosongkan", 0));
    r.head("Keuangan");
    let symbol = match code() {
        "id" => "Rp",
        "ms" => "RM",
        "ru" => "₽",
        "es" => "€",
        _ => "$",
    };
    r.entry("Simbol mata uang", &s.currency, symbol, |s, v| s.currency = v, |v| (1..=5).contains(&v.chars().count()));
    r.note("Catatan keuangan hanya tersimpan di komputer ini dan tidak terhubung ke akun mana pun.");
}

fn place_row(r: &mut Rows, s: &Settings) {
    r.action(s.place.as_ref().map_or("Kota belum dipilih".into(), |p| f("Kota: {0}", &[&p.name])), "Pilih kota", Cmd::City(false));
    r.toggle("Ikuti lokasi perangkat", s.place_auto, |s, v| s.place_auto = v);
}

/// "Doa pagi 05.30" per baris.
pub fn read_times(text: &str) -> Vec<CustomTime> {
    text.lines()
        .filter_map(|l| {
            let (name, at) = l.trim().rsplit_once(char::is_whitespace)?;
            let (h, m) = at.split_once(['.', ':'])?;
            let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok().filter(|_| m.len() == 2)?);
            let name = name.trim_end_matches([',', '-', ':', ' ']);
            (h < 24 && m < 60 && !name.is_empty()).then(|| CustomTime { name: name.into(), at: format!("{h:02}:{m:02}:00") })
        })
        .collect()
}
fn write_times(all: &[CustomTime]) -> String {
    all.iter().map(|t| format!("{} {:02}.{:02}", t.name, t.minutes() / 60, t.minutes() % 60)).collect::<Vec<_>>().join("\n")
}

fn worship(r: &mut Rows, s: &Settings) {
    r.head("Ibadah");
    r.choice("Jadwal", &[("Salat", WorshipMode::Prayer), ("Kustom", WorshipMode::Custom)], s.worship, |s, v| s.worship = v);
    r.choice("Tampilan", &[("Langit", PrayerStyle::Sky), ("Cincin", PrayerStyle::Ring)], s.prayer_style, |s, v| s.prayer_style = v);
    if s.worship == WorshipMode::Custom {
        r.item("Jadwal kustom", Editor::Lines { now: write_times(&s.custom_times), set: Rc::new(|s, v| s.custom_times = read_times(&v)) });
        r.note("Satu jadwal per baris, misalnya: Doa pagi 05.30");
        r.action("Mulai dari jadwal salat kota Anda, lalu ubah seperlunya", "Isi waktu salat hari ini", Cmd::FillTimes);
    } else {
        place_row(r, s);
        let all: Vec<(&str, PrayerMethod)> = PrayerMethod::ALL.iter().map(|m| (method_name(*m), *m)).collect();
        r.choice("Metode perhitungan", &all, s.prayer_method, |s, v| s.prayer_method = v);
        r.choice("Asar", &[("Syafii, Maliki, Hanbali", false), ("Hanafi", true)], s.hanafi_asr, |s, v| s.hanafi_asr = v);
        r.range("Koreksi tanggal Hijriah", (-2, 2, 1), s.hijri_correction, |v| f("{0} hari", &[&v]), |s, v| s.hijri_correction = v);
    }
    r.head("Pengingat");
    r.toggle("Ingatkan saat waktunya tiba", s.prayer_alerts, |s, v| s.prayer_alerts = v);
    r.range("Ingatkan lebih awal", (0, 60, 5), s.prayer_early_minutes, minutes, |s, v| s.prayer_early_minutes = v);
    r.toggle("Hitung mundur 15 menit terakhir di bilah", s.prayer_in_bar, |s, v| s.prayer_in_bar = v);
    r.choice("Suara", &[("Nada", PrayerSound::Tone), ("Takbir saja", PrayerSound::Takbir), ("Azan lengkap", PrayerSound::File), ("Tanpa suara", PrayerSound::None)], s.prayer_sound, |s, v| s.prayer_sound = v);
    if matches!(s.prayer_sound, PrayerSound::File | PrayerSound::Takbir) {
        let name = Some(crate::core::shelf::name_of(&s.prayer_sound_file)).filter(|n| !n.is_empty()).unwrap_or("Belum ada berkas azan");
        r.action(name, "Pilih berkas", Cmd::AzanFile);
        if s.prayer_sound == PrayerSound::Takbir {
            r.range("Panjang takbir dari awal berkas", (5, 60, 1), s.prayer_takbir_seconds, seconds, |s, v| s.prayer_takbir_seconds = v);
        }
        r.toggle("Jeda musik selama azan diputar", s.prayer_pause_music, |s, v| s.prayer_pause_music = v);
    }
    r.note("KCG Notch tidak menyertakan rekaman azan. Pilih berkas azan milik Anda bila ingin memakainya.");
    r.toggle("Ucapkan pengingatnya", s.prayer_voice, |s, v| s.prayer_voice = v);
    if s.prayer_voice || matches!(s.prayer_sound, PrayerSound::File | PrayerSound::Takbir) {
        r.range("Volume suara", (0, 100, 5), s.prayer_volume, percent, |s, v| s.prayer_volume = v);
    }
    if s.worship == WorshipMode::Prayer {
        r.head("Koreksi waktu");
        const SET: [fn(&mut Settings, i32); 7] = [
            |s, v| s.prayer_corrections[0] = v,
            |s, v| s.prayer_corrections[1] = v,
            |s, v| s.prayer_corrections[2] = v,
            |s, v| s.prayer_corrections[3] = v,
            |s, v| s.prayer_corrections[4] = v,
            |s, v| s.prayer_corrections[5] = v,
            |s, v| s.prayer_corrections[6] = v,
        ];
        for (i, name) in NAMES.iter().enumerate() {
            r.range(name, (-30, 30, 1), s.prayer_corrections[i], minutes, SET[i]);
        }
    }
}

fn place(r: &mut Rows, s: &Settings) {
    r.head("Lokasi dan cuaca");
    place_row(r, s);
    r.note("Dipakai untuk jadwal salat dan cuaca. Hanya koordinat kota ini yang dikirim ke open-meteo.com saat mengambil cuaca.");
    match &s.weather_place {
        Some(p) => r.set(f("Kota khusus cuaca: {0}", &[&p.name]), vec![("Samakan", Rc::new(|s| s.weather_place = None))]),
        None => r.action("Kota cuaca: sama dengan di atas", "Pilih kota lain", Cmd::City(true)),
    }
    r.choice("Satuan suhu", &[("Celsius", false), ("Fahrenheit", true)], s.fahrenheit, |s, v| s.fahrenheit = v);
}

fn music(r: &mut Rows, s: &Settings) {
    r.head("Musik dan lirik");
    r.choice("Gaya halaman musik", &[("Sampul lagu", MusicStyle::Cover), ("Kaset retro", MusicStyle::Cassette)], s.music_style, |s, v| s.music_style = v);
    r.item("Alamat pemutar web", Editor::Entry { now: s.music_web_url.clone(), hint: "https://", set: Rc::new(|s, v| s.music_web_url = v), valid: |v| v.is_empty() || is_web(v) });
    r.note("Misalnya alamat Navidrome, Jellyfin, atau YouTube Music. Muncul sebagai tombol saat tidak ada lagu.");
    r.head("Lirik");
    r.toggle("Cari lirik di internet", s.lyrics_online, |s, v| s.lyrics_online = v);
    r.note("Judul, artis, album, dan durasi lagu dikirim ke lrclib.net, hanya untuk yang tampak seperti lagu. Lirik yang ditemukan disimpan di komputer ini.");
    r.toggle("Lirik menyala mengikuti lagu", s.lyrics_glow, |s, v| s.lyrics_glow = v);
    r.note("Hurufnya menyala bertahap seperti karaoke, dan latar notch mengikuti warna sampul. Waktu tiap hurufnya perkiraan.");
    least(r.range("Koreksi waktu lirik", (-5000, 5000, 100), s.lyrics_offset_ms, |v| format!("{v}{}", t(" ms")), |s, v| s.lyrics_offset_ms = v), 74.0);
    r.head("Lirik melayang");
    r.toggle("Tampilkan lirik melayang", s.floating_lyrics, |s, v| s.floating_lyrics = v);
    r.toggle("Kunci lirik melayang (klik tembus)", s.floating_lyrics_locked, |s, v| s.floating_lyrics_locked = v);
    r.note("Selama tidak dikunci, liriknya bisa diseret. Saat terkunci, arahkan mouse ke liriknya lalu klik Buka kunci. Pintasan keyboard, halaman Musik, dan klik kanan ikon KCG Notch di dekat jam juga bisa membukanya.");
    r.toggle("Lirik layar penuh", s.lyrics_full, |s, v| s.lyrics_full = v);
    r.note("Klik dua kali pada liriknya untuk berganti antara layar penuh dan ukuran biasa. Di layar penuh, tombolnya ada di tengah bawah.");
    r.choice("Latar lirik", &[("Transparan, hanya teks", LyricsBack::None), ("Warna lagu", LyricsBack::Song), ("Kaca dari sampul lagu", LyricsBack::Glass), ("Polos", LyricsBack::Solid)], s.lyrics_back, |s, v| s.lyrics_back = v);
    if s.lyrics_back != LyricsBack::None {
        r.range("Kepekatan latar lirik", (20, 100, 5), s.lyrics_back_opacity, |v| format!("{v}%"), |s, v| s.lyrics_back_opacity = v);
    }
    r.choice("Warna huruf", &[("Putih", LyricsInk::White), ("Warna aksen", LyricsInk::Accent), ("Warna sampul", LyricsInk::Cover)], s.lyrics_ink, |s, v| s.lyrics_ink = v);
    r.choice("Sampul dan tombol musik", &[("Saat ditunjuk", LyricsHeader::Hover), ("Selalu", LyricsHeader::Always), ("Tidak ditampilkan", LyricsHeader::Never)], s.lyrics_header, |s, v| s.lyrics_header = v);
    r.choice("Baris yang tampil", &[("1", 1), ("3", 3), ("5", 5), ("7", 7)], s.lyrics_lines, |s, v| s.lyrics_lines = v);
    r.range("Ukuran huruf lirik", (18, 44, 1), s.lyrics_size, |v| format!("{v} px"), |s, v| s.lyrics_size = v);
    if !s.lyrics_full {
        least(r.range("Lebar lirik", (420, 1100, 20), s.lyrics_width, |v| format!("{v} px"), |s, v| s.lyrics_width = v), 74.0);
    }
    r.toggle("Rata tengah", s.lyrics_centered, |s, v| s.lyrics_centered = v);
    r.toggle("Buramkan baris lain", s.lyrics_blur, |s, v| s.lyrics_blur = v);
}

fn about(r: &mut Rows, a: &App) {
    r.head("Tentang");
    crate::parts::update::rows(r, a);
    r.action("Pengaturan, tugas, dan catatan tersimpan di folder ini", "Buka folder", Cmd::DataFolder);
    if crate::errors::file(&a.store().0).exists() {
        r.action("Catatan galat, hanya tersimpan di komputer ini", "Buka", Cmd::Errors);
    }
    r.action("Lisensi komponen yang dipakai", "Buka", Cmd::Licenses);
    r.head("Yang dikirim ke internet");
    r.note("KCG Notch tidak punya server sendiri dan tidak mengumpulkan data pemakaian. Sambungan hanya terjadi untuk fitur berikut.");
    for (name, note) in [
        ("Cuaca", "Koordinat kota yang Anda pilih dikirim ke Open-Meteo, paling sering tiap 30 menit."),
        ("Lirik", "Judul, artis, album, dan durasi lagu dikirim ke lrclib.net. Bisa dimatikan di Musik dan lirik."),
        ("Kalender", "Alamat langganan yang Anda tambahkan dibaca tiap 30 menit."),
        ("Tanya AI", "Pertanyaan dikirim ke penyedia yang Anda pilih, dengan kunci Anda sendiri."),
        ("Terjemahan", "Teksnya dikirim ke penyedia AI yang Anda pilih, dengan kunci Anda sendiri."),
        ("Konversi mata uang", "Kurs harian diambil dari exchangerate-api.com setelah Anda mengetik konversi. Angkanya tidak ikut dikirim."),
        ("Pembaruan", "Sekali sehari versi terbaru ditanyakan ke GitHub. Data Anda tidak ikut dikirim."),
        // Tidak disebut di versi C#, padahal keduanya mengirimnya.
        ("Pencarian kota", "Nama kota yang diketik dikirim ke Open-Meteo."),
    ] {
        r.item(name, Editor::None).note = Some(note);
    }
}

impl App {
    pub(super) fn command(&mut self, c: Cmd, now: f64) {
        let owner = self.options.as_ref().map(|o| o.frame.hwnd).unwrap_or_default();
        let before = self.set.clone();
        match c {
            Cmd::Startup(on) => {
                shell::set_starts(on);
                if shell::starts() != on {
                    self.say("Windows menolak perubahan ini.", None);
                }
            }
            Cmd::Preset(i) => {
                self.change(|s| PRESETS[i].apply(s));
                self.say(f("Susunan {0} dipakai.", &[&t(PRESETS[i].name)]), Some(before));
            }
            Cmd::Compact => {
                self.change(|s| (s.closed_height, s.scale_percent, s.fast_animation, s.nav_on_hover, s.home_wide, s.alert_style) = (28, 100, true, true, false, AlertStyle::Line));
                self.say(f("Susunan {0} dipakai.", &[&t("Ringkas")]), Some(before));
            }
            Cmd::Export => {
                if let (Some(path), Some(text)) = (shell::save_file(owner, &t("Simpan tata letak"), &format!("{}.json", t("Tata letak KCG Notch")), ("JSON", "*.json")), layout::write_file(&self.set, &profile())) {
                    let ok = std::fs::write(path, text).is_ok();
                    self.say(if ok { "Tata letak disimpan." } else { "Berkasnya tidak bisa ditulis. Pilih folder lain." }, None);
                }
            }
            Cmd::Import => {
                let Some(path) = shell::pick_file(owner, &t("Pilih berkas tata letak"), ("JSON", "*.json")) else { return };
                let small = std::fs::metadata(&path).is_ok_and(|m| m.len() < 4_000_000);
                match std::fs::read_to_string(&path).ok().filter(|_| small).and_then(|t| layout::read_file(&t, &self.set, &profile(), &|p| std::path::Path::new(p).exists())) {
                    Some(next) => {
                        self.change(|s| *s = next);
                        self.say("Tata letak dipakai. Aplikasi yang tidak ada di komputer ini dilewati.", Some(before));
                    }
                    None => self.say("Ini bukan berkas tata letak KCG Notch. Tidak ada yang diubah.", None),
                }
            }
            Cmd::City(weather) => self.pick_place(move |a, p| a.change(|s| if weather { s.weather_place = Some(p) } else { (s.place, s.place_auto) = (Some(p), false) })),
            Cmd::DataFolder => shell::open(&self.folder()),
            Cmd::Errors => shell::open(&crate::errors::file(&self.store().0).display().to_string()),
            Cmd::Licenses => {
                let file = std::env::temp_dir().join("KcgNotch-THIRD-PARTY-NOTICES.txt");
                if std::fs::write(&file, include_str!("../../THIRD-PARTY-NOTICES.txt")).is_ok() {
                    shell::open(&file.display().to_string());
                }
            }
            Cmd::Center => self.change(|s| s.notch_offset = 0),
            Cmd::TryAlert => self.announce(Alert::new("\u{EA8F}", t("Contoh peringatan"), t("Begini tampilan peringatan dari KCG Notch.")), now),
            Cmd::TryTone => tone::play(self.set.alert_sound, self.set.alert_volume),
            Cmd::TryHud => self.show_hud(Hud::volume(self.volume.unwrap_or(0.5), self.muted), now),
            Cmd::AzanFile => {
                if let Some(path) = shell::pick_file(owner, &t("Pilih suara"), (&t("Suara"), "*.mp3;*.wav;*.m4a;*.wma;*.flac")) {
                    self.change(|s| s.prayer_sound_file = path);
                }
            }
            Cmd::FillTimes => {
                let Some(p) = self.set.place.clone() else { return self.say("Pilih kotanya dulu di bagian Lokasi dan cuaca.", None) };
                let rules = crate::core::prayer::Rules { method: self.set.prayer_method, hanafi: self.set.hanafi_asr, corrections: &self.set.prayer_corrections };
                let off = crate::core::prayer::fixed_offset(&p.zone).unwrap_or_else(clock::offset);
                let Some(t) = crate::core::prayer::day(clock::day_of(clock::local()), &p, rules) else { return };
                let times = (0..7).filter(|i| crate::core::prayer::ALERTS[*i]).map(|i| (NAMES[i], (t[i] + off).rem_euclid(clock::DAY) / 60)).map(|(n, m)| CustomTime { name: n.into(), at: format!("{:02}:{:02}:00", m / 60, m % 60) }).collect();
                self.change(|s| s.custom_times = times);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jadwal_kustom_dari_teks() {
        let t = read_times("Doa pagi 05.30\n  Tahajud, 3:15 \nbukan jadwal\nsalah 25.00\nlain 7.5");
        assert_eq!(write_times(&t), "Doa pagi 05.30\nTahajud 03.15");
    }

    #[test]
    fn pencarian_tidak_memuat_baris_tanpa_nama() {
        let a = App::trial("cari-pengaturan");
        let found = a.search(&["kalender".into()]);
        assert!(found.iter().any(|f| f.1.is_none() && SECTIONS[f.0].title == "Kalender"));
        assert!(found.iter().any(|f| f.1.as_deref() == Some("Berkas .ics dari komputer ini")));
        assert!(found.iter().all(|f| f.1.as_deref() != Some("")));
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn widget_hari_ini_bertukar_tempat() {
        let mut a = App::trial("tukar-widget");
        let pick = |a: &mut App, row: &str, name: &str| {
            let at = SECTIONS.iter().position(|s| s.title == "Beranda").unwrap();
            let set = build(a, at).into_iter().find_map(|r| match r {
                Row::Item(Item { label, editor: Editor::Choice { options, .. }, .. }) if label == row => options.into_iter().find(|o| o.0 == name).map(|o| o.1),
                _ => None,
            });
            a.change(|s| set.unwrap()(s));
        };
        pick(&mut a, "Widget pertama", "Fase bulan");
        assert_eq!(a.set.today_widgets, [WidgetKind::Moon, WidgetKind::Prayer]);
        pick(&mut a, "Widget kedua", "Fase bulan");
        assert_eq!(a.set.today_widgets, [WidgetKind::Prayer, WidgetKind::Moon]);
        let _ = std::fs::remove_dir_all(a.folder());
    }
}
