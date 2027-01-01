//! Kapan notch terbuka dan menutup. Waktu (milidetik) diberikan dari luar agar mudah diuji.

pub const OPEN_DELAY: f64 = 90.0;
pub const CLOSE_DELAY: f64 = 280.0;
/// Lebar panel yang terbuka, sama untuk setiap halaman.
pub const PANEL_WIDTH: f32 = 700.0;

#[derive(Default, Debug)]
pub struct Controller {
    due: Option<(f64, bool)>,
    inside: bool,
    pub by_click: bool,
    pub open: bool,
    pub pinned: bool,
    /// Selama benar, misalnya saat mengetik, notch tidak menutup sendiri.
    held: bool,
}

impl Controller {
    pub fn new(by_click: bool) -> Controller {
        Controller { by_click, ..Default::default() }
    }
    /// Waktu saat `tick` perlu dipanggil.
    pub fn due(&self) -> Option<f64> {
        self.due.map(|d| d.0)
    }
    pub fn entered(&mut self, now: f64) {
        self.inside = true;
        self.due = (!self.open && !self.by_click).then_some((now + OPEN_DELAY, true));
    }
    pub fn left(&mut self, now: f64) {
        self.inside = false;
        self.due = None;
        self.close_soon(now + CLOSE_DELAY);
    }
    pub fn clicked(&mut self, now: f64) {
        self.due = None;
        if self.by_click {
            if !self.held {
                self.pinned = false;
                self.open = !self.open;
            }
            return;
        }
        self.open = true;
        if !self.inside {
            self.close_soon(now + CLOSE_DELAY);
        }
    }
    pub fn toggle_pin(&mut self) {
        self.due = None;
        self.pinned = !self.pinned;
        self.open = self.pinned || self.inside;
    }
    pub fn hold(&mut self, held: bool, now: f64) {
        if self.held == held {
            return;
        }
        self.held = held;
        self.due = None;
        if !held && !self.inside {
            self.close_soon(now + CLOSE_DELAY);
        }
    }
    /// Membuka sebentar tanpa diminta; mouse yang masuk membuatnya tetap terbuka.
    pub fn peek(&mut self, now: f64, length: f64) {
        if self.open {
            return;
        }
        self.open = true;
        if !self.inside {
            self.due = Some((now + length, false));
        }
    }
    pub fn close(&mut self) {
        (self.due, self.pinned, self.held, self.open) = (None, false, false, false);
    }
    pub fn tick(&mut self, now: f64) {
        if let Some((at, open)) = self.due
            && now >= at
        {
            self.due = None;
            self.open = open;
        }
    }
    fn close_soon(&mut self, at: f64) {
        if self.open && !self.pinned && !self.held {
            self.due = Some((at, false));
        }
    }
}

/// Skala dalam persen; 0 memilih sendiri menurut lebar layar setelah skala Windows.
pub fn scale(percent: u32, screen: f32) -> f32 {
    (match percent {
        0 if screen >= 3000.0 => 150,
        0 if screen >= 2400.0 => 130,
        0 if screen >= 1900.0 => 115,
        0 => 100,
        p => p,
    }) as f32
        / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terbuka_setelah_ditunjuk_sebentar_lalu_menutup() {
        let mut c = Controller::default();
        c.entered(0.0);
        c.tick(89.0);
        assert!(!c.open);
        c.tick(90.0);
        assert!(c.open);
        c.left(1000.0);
        c.tick(1279.0);
        assert!(c.open);
        c.tick(1280.0);
        assert!(!c.open);
    }

    #[test]
    fn mouse_yang_hanya_lewat_tidak_membuka() {
        let mut c = Controller::default();
        c.entered(0.0);
        c.left(50.0);
        c.tick(500.0);
        assert!(!c.open && c.due().is_none());
    }

    #[test]
    fn disematkan_atau_ditahan_tidak_menutup() {
        let mut c = Controller::default();
        c.entered(0.0);
        c.tick(90.0);
        c.toggle_pin();
        c.left(100.0);
        assert!(c.due().is_none());
        c.toggle_pin();
        assert!(!c.open);

        c.entered(0.0);
        c.tick(90.0);
        c.hold(true, 100.0);
        c.left(200.0);
        assert!(c.due().is_none());
        c.hold(false, 300.0);
        c.tick(580.0);
        assert!(!c.open);
    }

    #[test]
    fn mode_klik() {
        let mut c = Controller { by_click: true, ..Default::default() };
        c.entered(0.0);
        assert!(c.due().is_none());
        c.clicked(10.0);
        assert!(c.open);
        c.clicked(20.0);
        assert!(!c.open);
    }

    #[test]
    fn mengintip_lalu_menutup_sendiri() {
        let mut c = Controller::default();
        c.peek(0.0, 5000.0);
        assert!(c.open);
        c.tick(5000.0);
        assert!(!c.open);
        c.peek(6000.0, 5000.0);
        c.entered(7000.0);
        c.tick(99_000.0);
        assert!(c.open);
    }

    #[test]
    fn skala_otomatis() {
        assert_eq!(scale(0, 1536.0), 1.0);
        assert_eq!(scale(0, 1920.0), 1.15);
        assert_eq!(scale(130, 1280.0), 1.3);
    }
}
