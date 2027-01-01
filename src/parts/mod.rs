//! Fitur yang berdiri sendiri: halaman tambahan, Dock, widget, dan lainnya.
//!
//! Setiap fitur adalah satu `Part` di berkasnya sendiri. Keadaannya disimpan di dalam dirinya, perintahnya datang
//! sebagai `Act::Part(nama, perintah, angka)`, dan hasil kerja thread latar sebagai `News::Part(nama, isi)`.
//! Untuk menambah fitur: buat berkasnya, lalu daftarkan di `all`.
pub mod color;
pub mod flyout;
pub mod glass;
pub mod links;
pub mod menu;
pub mod prompter;
pub mod running;
pub mod watch;
pub mod work;

use crate::{
    FieldId, Page,
    app::App,
    geom::Rect,
    options::Rows,
    settings::Settings,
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
    /// Isi kolom ketik berubah, dan Enter di kolom satu baris.
    fn edited(&mut self, a: &mut App, field: FieldId, now: f64) {}
    fn submit(&mut self, a: &mut App, field: FieldId, now: f64) {}
    /// Tombol lain selama mengetik, misalnya panah; benar bila sudah ditangani.
    fn key(&mut self, a: &mut App, field: FieldId, key: u16, now: f64) -> bool {
        false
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
    /// Jendela lain menjadi aktif.
    fn foreground(&mut self, a: &mut App, hwnd: isize, now: f64) {}
    /// Kabar dari shell tentang jendela aplikasi; hanya selama `use_running` dipakai.
    fn shell(&mut self, a: &mut App, what: u32, hwnd: isize, now: f64) {}
    /// Layar ditambah, dilepas, atau berganti ukuran, skala, dan wallpaper.
    fn display(&mut self, a: &mut App, now: f64) {}
    /// Explorer dimulai ulang; tempat yang dipesan di tepi layar hilang.
    fn explorer(&mut self, a: &mut App, now: f64) {}
    /// Aplikasi akan ditutup: simpan dan kembalikan yang pernah diubah di luar HanzDeck.
    fn quit(&mut self, a: &mut App) {}

    /// Kegiatan yang tampil di tengah notch tertutup: ikon dan teks.
    fn activity(&self, a: &App) -> Option<(&'static str, String)> {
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
        Some(Box::new(flyout::Flyouts::default())),
        Some(Box::new(running::Running::default())),
        Some(Box::new(glass::Glass::default())),
        Some(Box::new(links::Links::default())),
        Some(Box::new(watch::Watch::default())),
        Some(Box::new(prompter::Prompter::new(store.0.clone()))),
        Some(Box::new(color::ColorCamera::default())),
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
            return self.refresh();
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
        let folder = std::env::temp_dir().join(format!("hanzdeck-gema-{}", std::process::id()));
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
