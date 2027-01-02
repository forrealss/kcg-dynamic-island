//! Awal dan akhir: pengenalan sebelum notch muncul, dan yang baru boleh berjalan sesudahnya.
//! Juga yang dibutuhkan pengenalan, tur, dan menu di dekat jam dari notch-nya.
use crate::win::window::Handle;
use super::*;
use crate::parts::{intro::Intro, tour::Tour};

/// Cara KCG Notch dijalankan.
#[derive(Default)]
pub struct Launch {
    /// Oleh Windows saat pengguna masuk, bukan dibuka pengguna.
    pub by_windows: bool,
    /// Kode bahasa yang dipilih di pemasang; hanya berlaku untuk pemasangan baru.
    pub language: Option<String>,
}

/// Fitur yang hidup selama pengenalan pertama: jendelanya, pemilih kota, dan petunjuk kecil di dekat mouse.
/// Yang lain baru mulai sesudahnya, jadi pilihan di sana belum mengubah apa pun di layar.
const AWAKE: [&str; 3] = ["perkenalan", "kota", "panel"];

impl App {
    /// Pemasangan baru: bahasa dan tampilan dipilih dulu, baru notch-nya muncul.
    pub(super) fn welcome(&mut self, first: bool, launch: Launch) {
        if first && let Some(l) = launch.language.and_then(|c| lang::AVAILABLE.iter().find(|l| l.1 == c)) {
            self.set.language = l.0;
            lang::set(l.1);
        }
        window::mark_folder(self.win.hwnd, &self.store.0);
        if first {
            self.save(); // pengenalannya hanya sekali, juga bila KCG Notch berhenti sebelum selesai
        }
        if first && !launch.by_windows {
            (self.resting, self.look) = (true, Look::Hidden);
            self.with::<Intro>(|i, a| i.open(a, true));
            if self.part::<Intro>().is_some_and(Intro::is_open) {
                return;
            }
            self.resting = false; // jendelanya gagal dibuat, jadi langsung mulai saja
        }
        self.begin(false);
    }
    /// Pengenalan pertama sudah ditutup: notch-nya muncul, lalu turnya mulai.
    pub fn introduced(&mut self) {
        if std::mem::take(&mut self.resting) {
            self.begin(true);
        }
        self.show_tour();
    }
    pub fn awake(&self, part: &str) -> bool {
        !self.resting || AWAKE.contains(&part)
    }
    /// Selama pengenalan pertama belum ditutup, hanya jendela itu dan dialog yang dibukanya yang bekerja.
    pub(super) fn rest(&mut self, now: f64) {
        self.each_part(|p, a| p.step(a, now));
        if now - self.ticked >= 1000.0 {
            self.ticked = now;
            self.stats = self.reader.read(self.stats);
            self.refresh_glass();
            self.each_part(|p, a| p.second(a, now));
        }
    }
    /// Pengenalan atau turnya sedang berjalan, jadi jangan disela.
    pub fn introducing(&self) -> bool {
        self.resting || self.part::<Intro>().is_some_and(Intro::is_open) || self.part::<Tour>().is_some_and(Tour::is_running)
    }
    /// KCG Notch dibuka lagi padahal sudah berjalan.
    pub(super) fn reveal(&mut self, now: f64) {
        match self.part::<Intro>().filter(|i| i.is_open()) {
            Some(i) => i.front(),
            None => self.ctl.peek(now, PEEK),
        }
    }
    /// Jendela yang memiliki dialog yang dibuka di dalam `f`.
    pub fn owned_by<T>(&mut self, hwnd: Handle, f: impl FnOnce(&mut App) -> T) -> T {
        let before = std::mem::replace(&mut self.owner, hwnd);
        let out = f(self);
        self.owner = before;
        out
    }
    pub fn owner(&self) -> Handle {
        self.owner
    }

    /// Menjalankan `f` seolah-olah notch-nya terlihat dan tidak sedang memberi pesan, untuk menggambar notch contoh.
    pub fn as_demo<T>(&mut self, f: impl FnOnce(&mut App) -> T) -> T {
        let look = if self.set.notch_minimal { Look::Minimal } else { Look::Full };
        let before = (std::mem::replace(&mut self.look, look), self.hud.take());
        let out = f(self);
        (self.look, self.hud) = before;
        out
    }
    /// Kaca yang sedang dipakai notch; berganti setelah wallpaper atau keburamannya berganti.
    pub fn glass_id(&self) -> u64 {
        self.glass.as_ref().map_or(0, |g| g.id)
    }

    /// Titik tengah bawah notch di layar, dalam piksel.
    pub fn below(&self) -> (i32, i32) {
        let tall = if self.ctl.open { self.open_h.to() * self.compact() } else { self.closed_h.to() };
        (self.middle(), self.mon.roof + ((self.top() + tall) * self.k()).round() as i32)
    }
    /// Letak mendatar titik panel ini di layar, dalam piksel.
    pub fn across(&self, x: f32) -> f32 {
        self.middle() as f32 + (x - PANEL_WIDTH / 2.0) * self.k() * self.compact()
    }
    /// Selama tur, notch dibuka atau ditutup menurut langkahnya.
    pub fn open_for_tour(&mut self, open: bool, now: f64) {
        if open {
            self.ctl.peek(now, 600_000.0);
            self.ctl.hold(true, now);
        } else if !self.ctl.pinned {
            self.ctl.close();
        }
        self.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fitur karangan yang mencatat kapan ia dipanggil, dan selalu minta segera dibangunkan.
    #[derive(Default)]
    struct Witness(u32);
    impl Part for Witness {
        fn name(&self) -> &'static str {
            "saksi"
        }
        fn step(&mut self, _a: &mut App, _now: f64) {
            self.0 += 1;
        }
        fn second(&mut self, _a: &mut App, _now: f64) {
            self.0 += 1;
        }
        fn display(&mut self, _a: &mut App, _now: f64) {
            self.0 += 1;
        }
        fn settings_changed(&mut self, _a: &mut App, _before: &Settings, _now: f64) {
            self.0 += 1;
        }
        fn wake(&self, _a: &App, now: f64) -> Option<f64> {
            Some(now)
        }
    }
    fn seen(a: &App) -> u32 {
        a.part::<Witness>().map_or(0, |w| w.0)
    }

    #[test]
    fn selama_pengenalan_pertama_fitur_lain_belum_berjalan() {
        parts::trial("pertama", |a| {
            a.parts.push(Some(Box::new(Witness::default())));
            a.welcome(true, Launch { by_windows: false, language: Some("es".into()) });
            let _after = lang::only(lang::code());
            assert!(a.resting && a.look == Look::Hidden && lang::code() == "es" && a.set.language == crate::settings::AppLanguage::Spanish);
            assert!(a.store.0.join("pengaturan.json").exists(), "pengenalannya hanya sekali");
            a.order(("perkenalan", "lanjut", 0));
            a.order(("perkenalan", "susunan", 1));
            a.step(1000.0);
            a.input(Input::Look);
            a.input(Input::Display);
            assert!(a.set.dock_on && a.set.dock_hide_taskbar && seen(a) == 0, "Dock baru muncul sesudah pengenalan ditutup");
            a.step(9000.0);
            assert!(a.wake(9000.0) >= 9500.0, "tidak berputar terus menunggu fitur yang belum berjalan");
            a.input(Input::Show);
            assert!(!a.ctl.open && a.look == Look::Hidden);
            (0..3).for_each(|_| a.order(("perkenalan", "lanjut", 0)));
            a.run_soon();
            assert!(!a.resting && a.set.dock_on && a.part::<Tour>().is_some_and(Tour::is_running));
            a.step(15_000.0);
            assert!(seen(a) > 0);
        });
        for (first, by_windows) in [(false, false), (true, true)] {
            parts::trial("bukan-pertama", |a| {
                a.welcome(first, Launch { by_windows, language: None });
                assert!(!a.resting && !a.introducing());
            });
        }
    }
}
