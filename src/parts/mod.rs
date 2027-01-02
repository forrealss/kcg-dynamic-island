//! Fitur yang berdiri sendiri: halaman tambahan, Dock, widget, dan lainnya.
//!
//! Setiap fitur adalah satu `Part` di berkasnya sendiri. Keadaannya disimpan di dalam dirinya, perintahnya datang
//! sebagai `Act::Part(nama, perintah, angka)`, dan hasil kerja thread latar sebagai `News::Part(nama, isi)`.
//! Untuk menambah fitur: buat berkasnya, lalu daftarkan di `all`.
pub mod backup;
pub mod bar;
pub mod calendar;
pub mod calls;
pub mod capture;
pub mod chat;
pub mod coding;
pub mod color;
pub mod desk;
pub mod dock;
pub mod dock_icons;
pub mod find;
pub mod fluent;
pub mod flyout;
pub mod glass;
pub mod hotkeys;
pub mod intro;
pub mod kit;
pub mod links;
pub mod load;
pub mod lyric;
pub mod marks;
pub mod menu;
pub mod money;
pub mod notices;
pub mod picker;
pub mod places;
pub mod pictures;
pub mod preview;
pub mod prompter;
pub mod reminders;
pub mod running;
pub mod search;
pub mod sensor;
pub mod sharing;
pub mod shelf;
pub mod spotlight;
pub mod stack;
pub mod stage;
pub mod standby;
pub mod start;
pub mod status;
pub mod tasks;
pub mod today;
pub mod tour;
pub mod translate;
pub mod update;
pub mod tray;
pub mod wallpaper;
pub mod watch;
pub mod water;
pub mod widget_art;
pub mod work;

use crate::{
    FieldId, Page,
    app::App,
    geom::Rect,
    options::{Paper, Rows},
    settings::Settings,
    theme::Color,
    ui::Ui,
    win::window::Pane,
};
use std::any::Any;

/// Perintah untuk sebuah fitur: namanya, perintahnya, dan satu angka.
pub type Call = (&'static str, &'static str, i64);

#[allow(unused_variables)]
pub trait Part: Any {
    /// Nama pendek yang menjadi tujuan perintah, misalnya "kalender".
    fn name(&self) -> &'static str;
    /// Halaman di notch yang diisi fitur ini.
    fn page(&self) -> Option<Page> {
        None
    }
    /// Tinggi panelnya, termasuk 50 untuk baris navigasi.
    fn height(&self, a: &App) -> f32 {
        208.0
    }
    /// Ruang tambahan di bawah isinya, lihat `pages::spare`.
    fn spare(&self, a: &App) -> f32 {
        10.0
    }
    /// `r` adalah daerah di bawah baris navigasi, dalam satuan panel selebar 700.
    fn paint(&self, a: &App, ui: &mut Ui, r: Rect) {}
    fn act(&mut self, a: &mut App, what: &str, n: i64, now: f64) {}

    /// Halamannya baru saja tampil, atau ditinggalkan.
    fn opened(&mut self, a: &mut App, now: f64) {}
    fn closed(&mut self, a: &mut App, now: f64) {}
    /// Halamannya dipilih langsung oleh pengguna, bukan sekadar ikut terbuka; saatnya menaruh kursor di kolom ketiknya.
    fn selected(&mut self, a: &mut App, now: f64) {}
    /// Isi kolom ketik berubah, dan Enter di kolom satu baris.
    fn edited(&mut self, a: &mut App, field: FieldId, now: f64) {}
    fn submit(&mut self, a: &mut App, field: FieldId, now: f64) {}
    /// Tombol lain selama mengetik, misalnya panah atau Esc; benar bila sudah ditangani.
    fn key(&mut self, a: &mut App, field: FieldId, key: u16, now: f64) -> bool {
        false
    }

    /// Banyaknya huruf yang muat di kolom ketiknya; None memakai batas umum.
    fn most(&self, field: FieldId) -> Option<usize> {
        None
    }

    /// Tempat yang mencatat `Act::Part(nama, what, n)` ditekan lalu ditarik; benar bila menjadi seretan, jadi bukan klik lagi.
    fn dragged(&mut self, a: &mut App, what: &str, n: i64, now: f64) -> bool {
        false
    }
    /// Tombol yang ditekan atau dilepas di aplikasi mana pun, selama ada setelan yang memerlukannya. Jangan disimpan atau dicatat.
    fn raw_key(&mut self, a: &mut App, key: u16, down: bool, now: f64) {}
    /// Roda mouse di halamannya; benar bila sudah ditangani.
    fn wheel(&mut self, a: &mut App, at: (f32, f32), by: f32, now: f64) -> bool {
        false
    }

    /// Setiap detik, juga saat notch tertutup.
    fn second(&mut self, a: &mut App, now: f64) {}
    /// Setiap putaran lingkaran utama; harus ringan.
    fn step(&mut self, a: &mut App, now: f64) {}
    /// Selama benar, `step` dipanggil secepat layarnya.
    fn moving(&self, now: f64) -> bool {
        false
    }
    /// Kapan `step` perlu dipanggil lagi paling lambat.
    fn wake(&self, a: &App, now: f64) -> Option<f64> {
        None
    }
    /// Kabar dari thread latar.
    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, now: f64) {}
    /// Masukan untuk salah satu jendela `Layer` milik fitur ini; benar bila memang miliknya.
    fn layer(&mut self, a: &mut App, id: isize, pane: Pane, now: f64) -> bool {
        false
    }
    fn settings_changed(&mut self, a: &mut App, before: &Settings, now: f64) {}
    /// Jendela lain menjadi aktif.
    fn foreground(&mut self, a: &mut App, hwnd: isize, now: f64) {}
    /// Kabar dari shell tentang jendela aplikasi; hanya selama `use_running` dipakai.
    fn shell(&mut self, a: &mut App, what: u32, hwnd: isize, now: f64) {}
    /// Layar ditambah, dilepas, atau berganti ukuran, skala, dan wallpaper.
    fn display(&mut self, a: &mut App, now: f64) {}
    /// Explorer dimulai ulang; tempat yang dipesan di tepi layar hilang.
    fn explorer(&mut self, a: &mut App, now: f64) {}
    /// Aplikasi akan ditutup: simpan dan kembalikan yang pernah diubah di luar KCG Notch.
    fn quit(&mut self, a: &mut App) {}

    /// Kegiatan yang tampil di tengah notch tertutup: ikon dan teks.
    fn activity(&self, a: &App) -> Option<(&'static str, String)> {
        None
    }

    /// Titik status di notch tertutup, di sebelah kegiatan lain: warnanya, teks singkatnya, dan apakah perlu segera dilihat.
    fn light(&self, a: &App) -> Option<(Color, String, bool)> {
        None
    }
    /// Teks terakhir yang disalin pengguna, bila fitur ini mencatat riwayat salinan.
    fn copied(&self, a: &App) -> Option<String> {
        None
    }

    /// Bagian Pengaturan yang diisi fitur ini, dan barisnya.
    fn sections(&self) -> &'static [&'static str] {
        &[]
    }
    fn rows(&self, a: &App, section: &str, r: &mut Rows) {}
    /// Menggambar baris `Editor::Drawn` milik fitur ini, lalu mengembalikan tempat yang bisa diklik beserta perintahnya.
    fn drawn(&self, a: &App, p: &Paper, what: &str, r: Rect) -> Vec<(Rect, Call)> {
        vec![]
    }
}

/// Semua fitur yang ada, menurut urutan pemanggilannya.
pub fn all(store: &crate::settings::Store) -> Vec<Option<Box<dyn Part>>> {
    vec![
        Some(Box::new(menu::Menu::default())),
        Some(Box::new(flyout::Flyouts::default())),
        Some(Box::new(running::Running::default())),
        Some(Box::new(status::Status::default())),
        Some(Box::new(glass::Glass::default())),
        Some(Box::new(sensor::Sensors::default())),
        Some(Box::new(load::Load::default())),
        Some(Box::new(links::Links::default())),
        Some(Box::new(watch::Watch::default())),
        Some(Box::new(notices::Notices::default())),
        Some(Box::new(shelf::Shelf::default())),
        Some(Box::new(find::Finder::default())),
        // Ketiganya mengisi bagian "Tangkapan dan pencarian", menurut urutan ini.
        Some(Box::new(capture::Capture::default())),
        Some(Box::new(spotlight::Spotlight::default())),
        Some(Box::new(search::Search::default())),
        Some(Box::new(start::Start::default())),
        Some(Box::new(calls::Calls::default())),
        Some(Box::new(bar::Bar::default())),
        Some(Box::new(lyric::Lyric::default())),
        Some(Box::new(wallpaper::Wallpaper::new(store.0.clone()))),
        Some(Box::new(hotkeys::Hotkeys::default())),
        Some(Box::new(desk::Desk::default())),
        Some(Box::new(standby::Standby::default())),
        Some(Box::new(pictures::Pictures::default())),
        Some(Box::new(dock::Dock::default())),
        Some(Box::new(picker::Picker::default())),
        Some(Box::new(places::Places::default())),
        Some(Box::new(sharing::Sharing)),
        Some(Box::new(intro::Intro::default())),
        Some(Box::new(tour::Tour::default())),
        Some(Box::new(tray::TrayMenu)),
        Some(Box::new(stage::Stage::default())),
        Some(Box::new(prompter::Prompter::new(store.0.clone()))),
        Some(Box::new(preview::Preview::default())),
        Some(Box::new(color::ColorCamera::default())),
        Some(Box::new(tasks::TaskAlerts::default())),
        Some(Box::new(water::Drink::new(store))),
        Some(Box::new(reminders::Reminding::new(store))),
        Some(Box::new(money::Wallet::default())),
        Some(Box::new(calendar::Calendar::new(store))),
        Some(Box::new(today::Today::new(store))),
        Some(Box::new(chat::Chat::new(&store.0))),
        Some(Box::new(translate::Translate::default())),
        Some(Box::new(coding::Coding::new(&store.0))),
        Some(Box::new(backup::Backup::new(store.0.clone()))),
        Some(Box::new(update::Update::new(store.0.clone()))),
    ]
}

impl App {
    /// Menjalankan `f` pada setiap fitur. Fiturnya dikeluarkan dulu dari daftar, jadi boleh mengubah `App`.
    pub fn each_part(&mut self, mut f: impl FnMut(&mut dyn Part, &mut App)) {
        for i in 0..self.parts.len() {
            if self.parts[i].as_ref().is_some_and(|p| self.awake(p.name()))
                && let Some(mut p) = self.parts[i].take()
            {
                f(&mut *p, self);
                self.settle(i, p);
            }
        }
    }
    pub fn with_part(&mut self, name: &str, f: impl FnOnce(&mut dyn Part, &mut App)) {
        if let Some(i) = self.parts.iter().position(|p| p.as_ref().is_some_and(|p| p.name() == name))
            && let Some(mut p) = self.parts[i].take()
        {
            f(&mut *p, self);
            self.settle(i, p);
        }
    }
    /// Seperti `with_part`, menurut jenisnya; tidak melakukan apa-apa bila fitur itu sendiri yang sedang bekerja.
    pub fn with<T: Part>(&mut self, f: impl FnOnce(&mut T, &mut App)) {
        let is = |p: &Box<dyn Part>| (&**p as &dyn Any).is::<T>();
        if let Some(i) = self.parts.iter().position(|p| p.as_ref().is_some_and(is))
            && let Some(mut p) = self.parts[i].take()
        {
            if let Some(t) = (&mut *p as &mut dyn Any).downcast_mut::<T>() {
                f(t, self);
            }
            self.settle(i, p);
        }
    }
    /// Mengembalikan fitur ke daftarnya, setelah mengabarkan setelan yang ia ubah sendiri.
    fn settle(&mut self, i: usize, mut p: Box<dyn Part>) {
        while let Some(at) = self.owed.iter().position(|o| o.0 == i) {
            let (before, now) = (self.owed.remove(at).1, self.now());
            p.settings_changed(self, &before, now);
        }
        let name = p.name();
        self.parts[i] = Some(p);
        while let Some(at) = self.later.iter().position(|c| c.0 == name) {
            let call = self.later.remove(at);
            self.order(call);
        }
    }
    fn part_named(&self, name: &str) -> bool {
        self.parts.iter().flatten().any(|p| p.name() == name)
    }
    /// Membaca fitur lain menurut jenisnya, misalnya `a.part::<Water>()`.
    pub fn part<T: Part>(&self) -> Option<&T> {
        self.parts.iter().flatten().find_map(|p| (&**p as &dyn Any).downcast_ref::<T>())
    }
    /// Mengubah fitur lain menurut jenisnya.
    pub fn part_mut<T: Part>(&mut self) -> Option<&mut T> {
        self.parts.iter_mut().flatten().find_map(|p| (&mut **p as &mut dyn Any).downcast_mut::<T>())
    }
    /// Perintah umum dengan nama "app", untuk menu, pintasan, dan tombol di Pengaturan.
    fn general(&mut self, what: &str, n: i64, now: f64) {
        match what {
            "halaman" => {
                if let Some(p) = Page::NAV.iter().map(|p| p.0).find(|p| *p as i64 == n) {
                    self.open_page(p, now);
                }
            }
            "daya" => {
                if let Some(d) = [crate::Daya::Lock, crate::Daya::Sleep, crate::Daya::SignOut, crate::Daya::Restart, crate::Daya::ShutDown].get(n as usize) {
                    self.power_now(*d);
                }
            }
            "hentikan-suara" => self.stop_adzan(),
            "timer-tambah" => self.run_timer(|t, unix| t.timer.extend(n, unix)),
            "pomodoro-mulai" => self.run_timer(|t, unix| t.pomodoro.clock.start(unix)),
            "pengaturan" => self.open_options(crate::options::SECTIONS.get(n as usize).filter(|_| n > 0).map(|s| s.title)),
            _ => {}
        }
    }
    pub fn page_part(&self, page: Page) -> Option<&dyn Part> {
        self.parts.iter().flatten().find(|p| p.page() == Some(page)).map(|p| &**p)
    }
    /// Halaman ini sudah bisa dipakai.
    pub fn has_page(&self, page: Page) -> bool {
        crate::pages::core_page(page) || self.part_pages.contains(&page)
    }
    /// Halaman yang tampil, sesuai urutan pengguna.
    pub fn shown_pages(&self) -> Vec<Page> {
        self.set.pages.iter().copied().filter(|p| self.has_page(*p)).collect()
    }
    pub fn order(&mut self, (name, what, n): Call) {
        let now = self.now();
        if name == "app" {
            self.general(what, n, now);
            return self.refresh();
        }
        if name == flyout::EDIT {
            return self.edit_menu_closed();
        }
        // Fitur yang sedang menjalankan sesuatu menerima perintahnya setelah selesai.
        if self.part_named(name) {
            self.with_part(name, |p, a| p.act(a, what, n, now));
        } else if self.later.len() < 32 {
            self.later.push((name, what, n));
        }
        self.refresh();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fitur karangan yang memerintah dirinya sendiri lewat `order`.
    #[derive(Default)]
    struct Echo(Vec<i64>);
    impl Part for Echo {
        fn name(&self) -> &'static str {
            "gema"
        }
        fn act(&mut self, a: &mut App, what: &str, n: i64, _now: f64) {
            self.0.push(n);
            if what == "ulang" && n > 0 {
                a.order(("gema", "ulang", n - 1));
                self.0.push(100 + n);
            }
        }
    }

    #[test]
    fn perintah_untuk_diri_sendiri_menunggu_giliran() {
        let folder = std::env::temp_dir().join(format!("kcgnotch-gema-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&folder);
        let mut a = App::quiet(folder).unwrap();
        a.parts.push(Some(Box::new(Echo::default())));
        a.order(("gema", "ulang", 2));
        assert_eq!(a.part::<Echo>().unwrap().0, [2, 102, 1, 101, 0]);
        a.order(("tidak ada", "apa saja", 1));
        a.order(("app", "tidak ada", 0));
        assert_eq!(a.later.len(), 1);
        let _ = std::fs::remove_dir_all(a.folder());
    }
}

/// Menguji perilaku fitur pada aplikasi yang jendelanya tidak tampil, dengan folder data sementara.
#[cfg(test)]
pub fn trial(name: &str, test: impl FnOnce(&mut App)) {
    let folder = std::env::temp_dir().join(format!("kcgnotch-uji-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    test(&mut App::quiet(folder.clone()).unwrap());
    let _ = std::fs::remove_dir_all(folder);
}

/// Isi karangan untuk foto halaman.
#[cfg(test)]
pub fn samples(a: &mut App) {
    use crate::app::Alert;
    a.today.clear();
    for (alert, hushed) in [(Alert::new("\u{EB42}", "Waktunya minum", "1.250 / 2.000 ml"), false), (Alert { persistent: true, ..Alert::new("\u{E916}", "Timer selesai", "10 menit sudah berlalu.") }, true)] {
        a.record(&alert, hushed);
    }
    a.with::<notices::Notices>(|n, _| n.sample());
    a.with::<shelf::Shelf>(|s, _| s.sample());
    a.with::<water::Drink>(|d, _| d.sample());
    a.with::<reminders::Reminding>(|r, _| r.sample());
    a.with::<money::Wallet>(|w, _| w.sample(true));
    a.with::<calendar::Calendar>(|c, a| c.sample(a));
    a.with::<today::Today>(|t, _| t.sample());
}

/// Isi satu halaman saja, selebar ini dan dengan mouse di titik ini.
#[cfg(test)]
fn alone(p: &dyn Part, a: &App, w: f32, mouse: Option<(f32, f32)>, save: &dyn Fn(&crate::gfx::Surface)) {
    use crate::geom::rect;
    let (g, h, scrolls) = (a.gfx(), p.height(a) - 50.0, Default::default());
    let to = crate::gfx::Surface::new((w * 1.5) as i32, (h * 1.5) as i32).unwrap();
    g.begin(&to).unwrap();
    g.place(1.5, 0.0, 0.0);
    g.fill(rect(0.0, 0.0, w, h), 0.0, a.th.panel.fade(1.0));
    p.paint(a, &mut Ui::new(g, a.th, mouse, None, &scrolls), rect(0.0, 0.0, w, h));
    g.end().unwrap();
    save(&to);
}

/// Foto halaman dalam keadaan yang tidak langsung terlihat.
#[cfg(test)]
pub fn photos(a: &mut App, shot: &dyn Fn(&mut App, &str), save: &dyn Fn(&crate::gfx::Surface, &str)) {
    use crate::{app::{Alert, Badge}, settings::ShelfStyle};
    a.sample();
    for (text, name) in [("kal", "hasil"), ("15% dari 80rb", "hitung"), ("100 usd", "kurs"), ("50rb ke ringgit", "kurs-tujuan"), ("rak", "pengaturan")] {
        a.page = Page::Search;
        a.with::<search::Search>(|s, a| s.sample(a, text));
        shot(a, &format!("cari-{name}"));
    }
    for (style, name, mice) in [(ShelfStyle::Bento, "bento", [(100.0, 145.0), (440.0, 60.0)]), (ShelfStyle::Classic, "klasik", [(60.0, 60.0), (500.0, 60.0)])] {
        a.set.shelf_style = style;
        for (i, mouse) in mice.into_iter().enumerate() {
            a.with::<shelf::Shelf>(|s, a| alone(s, a, 700.0, Some(mouse), &|s| save(s, &format!("rak-ditunjuk-{name}-{i}"))));
        }
    }
    a.set.shelf_style = ShelfStyle::Bento;
    a.page = Page::Home;
    shot(a, "beranda-salinan");
    a.set.home_wide = true;
    shot(a, "beranda-lengkap");
    a.set.shortcuts.extend((1..=6).map(|i| crate::settings::Shortcut { name: format!("Berkas {i}"), target: format!(r"D:\Kerja\{i}.xlsx"), glyph: None }));
    (1..=6).for_each(|i| crate::win::icons::sample(&format!(r"D:\Kerja\{i}.xlsx"), 64));
    let history = a.part_mut::<shelf::Shelf>().map(|s| std::mem::take(&mut s.history));
    shot(a, "beranda-lengkap-kosong");
    if let (Some(s), Some(h)) = (a.part_mut::<shelf::Shelf>(), history) {
        s.history = h;
    }
    a.set.home_wide = false;
    a.set.shortcuts.truncate(3);
    a.page = Page::Notifications;
    a.set.windows_notifications = true;
    shot(a, "notifikasi-menyala");
    a.set.muted_apps = vec!["Permainan".into()];
    if let Some(s) = crate::options::SECTIONS.iter().position(|s| s.title == "Notifikasi").and_then(|i| a.option_photo(i)) {
        save(&s, "atur-notifikasi-menyala");
    }
    a.options = None;
    a.set.notification_preview = false;
    shot(a, "notifikasi-tanpa-isi");
    (a.set.windows_notifications, a.set.notification_preview) = (false, true);
    a.today.clear();
    shot(a, "notifikasi-kosong");
    a.page = Page::Shelf;
    a.set.shelf_style = ShelfStyle::Classic;
    shot(a, "rak-klasik");
    a.with::<shelf::Shelf>(|s, _| s.sample_adding(true));
    shot(a, "rak-alamat");
    a.set.shelf_style = ShelfStyle::Bento;
    a.with::<shelf::Shelf>(|s, _| *s = Default::default());
    shot(a, "rak-kosong");
    for (name, badge, actions) in [("kabar", Badge::App(format!("{}contoh.surat", crate::win::apps::FOLDER)), vec![]), ("tangkapan", Badge::Shot(std::sync::Arc::new(crate::win::icons::picture(64, 40, (0..64 * 40).flat_map(|i| [(i / 16) as u8, 120, 200, 255]).collect()))), vec!["Buka", "Lihat di folder", "Taruh di rak"])] {
        let text = if actions.is_empty() { "Hari ini pukul 13.30 di ruang Melati" } else { "640 × 400" };
        let title = if actions.is_empty() { "Undangan: Tinjauan desain" } else { "Tangkapan layar disalin dan disimpan" };
        let actions = actions.into_iter().map(|l| (l.to_owned(), ("", "", 0))).collect();
        a.announce(Alert { image: Some(badge), actions, logged: false, sound: Some(crate::settings::AlertSound::None), ..Alert::new("\u{E91C}", title, text) }, f64::from(1u32 << 20));
        shot(a, &format!("peringatan-{name}"));
        a.alert = None;
    }
    spotlight::tests::photos(a, save);
    capture::photos(a, save);
    preview::photos(a, save);
    backup::photos(a, shot, save);
    intro::photos(a, save);
    let theme = (a.set.theme, a.th);
    for (light, suffix) in [(false, ""), (true, "-terang")] {
        a.set.theme = if light { crate::settings::NotchTheme::Light } else { crate::settings::NotchTheme::Dark };
        a.th = crate::theme::Theme::of(&a.set, light);
        tour::photos(a, &|a, name| shot(a, &format!("{name}{suffix}")), &|s, name| save(s, &format!("{name}{suffix}")));
        tray::photos(a, &|s, name| save(s, &format!("{name}{suffix}")));
    }
    (a.set.theme, a.th) = theme;
    a.sample();
    kit::photos(a, shot);
}
