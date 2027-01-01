//! Fitur yang berdiri sendiri: halaman tambahan, Dock, widget, dan lainnya.
//!
//! Setiap fitur adalah satu `Part` di berkasnya sendiri. Keadaannya disimpan di dalam dirinya, perintahnya datang
//! sebagai `Act::Part(nama, perintah, angka)`, dan hasil kerja thread latar sebagai `News::Part(nama, isi)`.
//! Untuk menambah fitur: buat berkasnya, lalu daftarkan di `all`.
pub mod chat;
pub mod coding;
pub mod color;
pub mod menu;
pub mod prompter;
pub mod translate;

use crate::{
    FieldId, Page,
    app::App,
    geom::Rect,
    options::Rows,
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
    /// `r` adalah daerah di bawah baris navigasi, dalam satuan panel selebar 700.
    fn paint(&self, a: &App, ui: &mut Ui, r: Rect) {}
    fn act(&mut self, a: &mut App, what: &str, n: i64, now: f64) {}

    /// Halamannya baru saja tampil, atau ditinggalkan.
    fn opened(&mut self, a: &mut App, now: f64) {}
    fn closed(&mut self, a: &mut App, now: f64) {}
    /// Halamannya dipilih langsung oleh pengguna, bukan sekadar ikut terbuka; saatnya memindahkan ketikan ke kolomnya.
    fn chosen(&mut self, a: &mut App, now: f64) {}
    /// Esc di halamannya; benar bila sudah dipakai, misalnya untuk menutup pilihan.
    fn escape(&mut self, a: &mut App, now: f64) -> bool {
        false
    }
    /// Isi kolom ketik berubah, dan Enter di kolom satu baris.
    fn edited(&mut self, a: &mut App, field: FieldId, now: f64) {}
    fn submit(&mut self, a: &mut App, field: FieldId, now: f64) {}
    /// Tombol lain selama mengetik, misalnya panah; benar bila sudah ditangani.
    fn key(&mut self, a: &mut App, field: FieldId, key: u16, now: f64) -> bool {
        false
    }

    /// Banyaknya huruf yang muat di kolom ketiknya; None memakai batas umum.
    fn most(&self, field: FieldId) -> Option<usize> {
        None
    }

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
    /// Aplikasi akan ditutup: simpan dan kembalikan yang pernah diubah di luar HanzDeck.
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
}

/// Semua fitur yang ada, menurut urutan pemanggilannya.
pub fn all(store: &crate::settings::Store) -> Vec<Option<Box<dyn Part>>> {
    vec![
        Some(Box::new(menu::Menu::default())),
        Some(Box::new(prompter::Prompter::new(store.0.clone()))),
        Some(Box::new(color::ColorCamera::default())),
        Some(Box::new(chat::Chat::new(&store.0))),
        Some(Box::new(translate::Translate::default())),
        Some(Box::new(coding::Coding::new(&store.0))),
    ]
}

impl App {
    /// Menjalankan `f` pada setiap fitur. Fiturnya dikeluarkan dulu dari daftar, jadi boleh mengubah `App`.
    pub fn each_part(&mut self, mut f: impl FnMut(&mut dyn Part, &mut App)) {
        for i in 0..self.parts.len() {
            if let Some(mut p) = self.parts[i].take() {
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
    /// Mengembalikan fitur ke daftarnya, setelah mengabarkan setelan yang ia ubah sendiri.
    fn settle(&mut self, i: usize, mut p: Box<dyn Part>) {
        while let Some(at) = self.owed.iter().position(|o| o.0 == i) {
            let (before, now) = (self.owed.remove(at).1, self.now());
            p.settings_changed(self, &before, now);
        }
        self.parts[i] = Some(p);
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
            "hentikan-suara" => self.stop_adzan(),
            "pengaturan" => self.open_options(crate::options::SECTIONS.get(n as usize).filter(|_| n > 0).map(|s| s.title)),
            _ => {}
        }
    }
    pub fn page_part(&self, page: Page) -> Option<&dyn Part> {
        self.parts.iter().flatten().find(|p| p.page() == Some(page)).map(|p| &**p)
    }
    /// Halaman ini sudah bisa dipakai.
    pub fn has_page(&self, page: Page) -> bool {
        crate::pages::core_page(page) || self.page_part(page).is_some()
    }
    /// Halaman yang tampil, sesuai urutan pengguna.
    pub fn shown_pages(&self) -> Vec<Page> {
        self.set.pages.iter().copied().filter(|p| self.has_page(*p)).collect()
    }
    pub fn order(&mut self, (name, what, n): Call) {
        let now = self.now();
        if name == "app" {
            self.general(what, n, now);
        }
        self.with_part(name, |p, a| p.act(a, what, n, now));
        self.refresh();
    }
}
