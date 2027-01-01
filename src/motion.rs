//! Gerak berbasis waktu. Arahnya bisa berbalik di tengah jalan tanpa lompatan.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ease {
    Smooth,
    Springy,
    /// Cepat di awal lalu lama mengendap.
    Settle,
    /// Pelan di awal dan di akhir.
    Both,
    /// Satu pantulan kecil lalu diam, dipakai di jendela Pengaturan.
    Spring,
    Steady,
}

impl Ease {
    fn at(self, t: f32) -> f32 {
        let back = 1.0 - t;
        match self {
            Ease::Smooth => 1.0 - back.powi(3),
            Ease::Settle => 1.0 - back.powi(5),
            Ease::Both => if t < 0.5 { 4.0 * t.powi(3) } else { 1.0 - (2.0 * back).powi(3) / 2.0 },
            Ease::Springy => 1.0 - (back.powi(3) - back * 0.28 * (std::f32::consts::PI * back).sin()),
            Ease::Spring if t >= 1.0 => 1.0,
            Ease::Spring => 1.0 - (-7.0 * t).exp() * ((10.0 * t).cos() + 0.7 * (10.0 * t).sin()),
            Ease::Steady => t,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Anim {
    from: f32,
    to: f32,
    start: f64,
    length: f64,
    ease: Ease,
}

impl Anim {
    pub fn still(value: f32) -> Anim {
        Anim { from: value, to: value, start: 0.0, length: 0.0, ease: Ease::Smooth }
    }
    pub fn at(&self, now: f64) -> f32 {
        let t = now - self.start;
        if t >= self.length { self.to } else { self.from + (self.to - self.from) * self.ease.at((t / self.length).max(0.0) as f32) }
    }
    pub fn to(&self) -> f32 {
        self.to
    }
    pub fn moving(&self, now: f64) -> bool {
        now - self.start < self.length
    }
    /// Bergerak dari nilainya sekarang. `length` dalam milidetik.
    pub fn go(&mut self, now: f64, to: f32, length: f64, ease: Ease) {
        if to == self.to {
            return;
        }
        *self = Anim { from: self.at(now), to, start: now, length, ease };
    }
    /// Seperti `go`, tetapi baru mulai setelah `late` milidetik; selama menunggu, nilainya bertahan.
    pub fn go_late(&mut self, now: f64, to: f32, length: f64, late: f64, ease: Ease) {
        *self = Anim { from: self.at(now), to, start: now + late, length, ease };
    }
    pub fn from_to(now: f64, from: f32, to: f32, length: f64) -> Anim {
        Anim { from, to, start: now, length, ease: Ease::Smooth }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mulai_dan_berakhir_tepat() {
        for ease in [Ease::Smooth, Ease::Springy] {
            assert!(ease.at(0.0).abs() < 1e-5);
            assert!((ease.at(1.0) - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn berbalik_arah_tanpa_lompatan() {
        let mut a = Anim::still(0.0);
        a.go(0.0, 1.0, 400.0, Ease::Smooth);
        let before = a.at(150.0);
        a.go(150.0, 0.0, 280.0, Ease::Smooth);
        assert!((a.at(150.0) - before).abs() < 1e-5);
        assert_eq!(a.at(500.0), 0.0);
        assert!(!a.moving(500.0));
    }

    #[test]
    fn pegas_sedikit_melewati_sasaran() {
        let most = (0..=100).map(|i| Ease::Springy.at(i as f32 / 100.0)).fold(0.0f32, f32::max);
        assert!(most > 1.0 && most < 1.1, "{most}");
    }
}
