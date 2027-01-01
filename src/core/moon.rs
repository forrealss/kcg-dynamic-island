//! Fase bulan, dihitung dari lamanya satu putaran bulan. Bisa meleset beberapa jam, tidak terlihat di gambar sekecil ini.
use crate::clock::{DAY, days};

const MONTH: f64 = 29.530588853;

/// 0 sampai 1: 0 bulan baru, 0,5 purnama.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Moon(pub f64);

impl Moon {
    /// `utc` detik sejak 1970.
    pub fn at(utc: i64) -> Moon {
        let new = days(2000, 1, 6) * DAY + 18 * 3600 + 14 * 60;
        Moon(((utc - new) as f64 / DAY as f64 / MONTH).rem_euclid(1.0))
    }
    /// Bagian yang terang, 0 sampai 1.
    pub fn lit(self) -> f64 {
        (1.0 - (std::f64::consts::TAU * self.0).cos()) / 2.0
    }
    pub fn growing(self) -> bool {
        self.0 < 0.5
    }
    pub fn days_to_full(self) -> i64 {
        ((if self.0 <= 0.5 { 0.5 - self.0 } else { 1.5 - self.0 }) * MONTH).round_ties_even() as i64
    }
    pub fn name(self) -> &'static str {
        ["Bulan baru", "Sabit muda", "Kuartal pertama", "Cembung muda", "Bulan purnama", "Cembung tua", "Kuartal terakhir", "Sabit tua"][(self.0 * 8.0 + 0.5).floor() as usize % 8]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fase_yang_dikenal() {
        // Purnama 24 Desember 2026 pukul 01.28 UTC; bulan baru 7 Januari 2027.
        let full = Moon::at(days(2026, 12, 24) * DAY + 5400);
        assert!(full.name() == "Bulan purnama" && full.lit() > 0.98 && matches!(full.days_to_full(), 0 | 1 | 29 | 30), "{full:?}");
        let new = Moon::at(days(2027, 1, 7) * DAY + 20 * 3600);
        assert!(new.name() == "Bulan baru" && new.lit() < 0.02 && matches!(new.days_to_full(), 14 | 15), "{new:?}");
        assert!(Moon::at(days(2027, 1, 12) * DAY).growing());
    }
}
