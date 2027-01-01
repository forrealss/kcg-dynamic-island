//! Memindah baris daftar dengan menahannya lalu menggeser, seperti `RowSorter` versi C#: baris lain menepi selama digeser.
use super::{Item, List, Row};
use crate::{
    geom::Rect,
    motion::{Anim, Ease},
};

/// Barisnya boleh digeser sedikit melewati ujung daftarnya.
const SLACK: f32 = 12.0;

pub(super) struct Sort {
    /// Nomor baris yang dipegang, dan baris pertama daftarnya.
    pub row: usize,
    first: usize,
    pub list: List,
    /// Tinggi tiap baris daftarnya, termasuk garis pemisahnya.
    tall: Vec<f32>,
    pub from: usize,
    pub to: usize,
    grab: f32,
    /// Sudah digeser cukup jauh, jadi bukan klik biasa.
    pub lifted: bool,
    landing: bool,
    at: Anim,
    others: Vec<Anim>,
    size: (Anim, Anim),
}

/// Jarak dari tempat asal ke tempat baru.
fn travel(tall: &[f32], from: usize, to: usize) -> f32 {
    if to > from { tall[from + 1..=to].iter().sum() } else { -tall[to..from].iter().sum::<f32>() }
}
/// Tempat baris yang sedang digeser. Baris lain dilewati begitu tepi yang digeser melampaui tengahnya.
fn slot(tall: &[f32], from: usize, shift: f32) -> usize {
    let (mut slot, mut passed) = (from, 0.0);
    let mut pass = |i: usize| {
        let over = shift.abs() > passed + tall[i] / 2.0;
        if over {
            passed += tall[i];
            slot = i;
        }
        over
    };
    if shift < 0.0 { (0..from).rev().all(&mut pass) } else { (from + 1..tall.len()).all(&mut pass) };
    slot
}

impl Sort {
    /// Menahan baris ini. `y` letak mouse di halamannya; None bila tidak ada yang bisa ditukar.
    pub fn hold(rows: &[Row], places: &[Rect], row: usize, y: f32, line: f32) -> Option<Sort> {
        let place = |r: &Row| if let Row::Item(Item { grip: Some((l, Some(i))), .. }) = r { Some((*l, *i)) } else { None };
        let (list, from) = rows.get(row).and_then(place)?;
        let first = rows.iter().position(|r| place(r).is_some_and(|p| p.0 == list))?;
        let tall: Vec<f32> = rows.iter().zip(places).filter(|(r, _)| place(r).is_some_and(|p| p.0 == list)).map(|(_, at)| at.h + line).collect();
        (tall.len() > 1 && from < tall.len()).then(|| Sort {
            row,
            first,
            list,
            others: vec![Anim::still(0.0); tall.len()],
            tall,
            from,
            to: from,
            grab: y,
            lifted: false,
            landing: false,
            at: Anim::still(0.0),
            size: (Anim::still(1.0), Anim::still(1.0)),
        })
    }
    /// `ms` mengubah lama gerakan menurut pengaturan.
    pub fn drag(&mut self, y: f32, now: f64, ms: impl Fn(f64) -> f64) {
        let shift = y - self.grab;
        if self.landing || !self.lifted && shift.abs() < 4.0 {
            return;
        }
        if !std::mem::replace(&mut self.lifted, true) {
            self.size.0.go(now, 1.012, ms(130.0), Ease::Smooth);
            self.size.1.go(now, 1.04, ms(130.0), Ease::Smooth);
        }
        let (tall, from) = (&self.tall, self.from);
        let shift = shift.clamp(travel(tall, from, 0) - SLACK, travel(tall, from, tall.len() - 1) + SLACK);
        (self.at, self.to) = (Anim::still(shift), slot(tall, from, shift));
        for (i, x) in self.others.iter_mut().enumerate().filter(|x| x.0 != from) {
            let goal = if i > from && i <= self.to { -tall[from] } else if i < from && i >= self.to { tall[from] } else { 0.0 };
            x.go(now, goal, ms(190.0), Ease::Smooth);
        }
    }
    /// `keep` salah berarti batal dan kembali ke tempat asal.
    pub fn release(&mut self, keep: bool, now: f64, ms: impl Fn(f64) -> f64) {
        if self.landing {
            return;
        }
        if !keep {
            self.to = self.from;
            self.others.iter_mut().for_each(|x| x.go(now, 0.0, ms(170.0), Ease::Smooth));
        }
        self.landing = true;
        self.size.0.go(now, 1.0, ms(170.0), Ease::Smooth);
        self.size.1.go(now, 1.0, ms(170.0), Ease::Smooth);
        self.at.go(now, travel(&self.tall, self.from, self.to), ms(170.0), Ease::Smooth);
    }
    /// Barisnya sudah sampai di tempat barunya.
    pub fn landed(&self, now: f64) -> bool {
        self.landing && !self.at.moving(now)
    }
    /// Masih dipegang, jadi halamannya boleh ikut bergulir.
    pub fn held(&self) -> bool {
        self.lifted && !self.landing
    }
    /// Seberapa jauh baris ini bergeser dari tempatnya.
    pub fn shift(&self, row: usize, now: f64) -> f32 {
        if row == self.row { self.at.at(now) } else { row.checked_sub(self.first).and_then(|i| self.others.get(i)).map_or(0.0, |x| x.at(now)) }
    }
    pub fn size(&self, now: f64) -> (f32, f32) {
        (self.size.0.at(now), self.size.1.at(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn baris_dilewati_setelah_tengahnya() {
        let tall = [48.0, 49.0, 49.0, 73.0];
        assert_eq!([slot(&tall, 0, 20.0), slot(&tall, 0, 25.0), slot(&tall, 0, 74.0), slot(&tall, 0, 1000.0)], [0, 1, 2, 3]);
        assert_eq!([slot(&tall, 3, -24.0), slot(&tall, 3, -25.0), slot(&tall, 3, -1000.0)], [3, 2, 0]);
        assert_eq!((travel(&tall, 0, 2), travel(&tall, 3, 1), travel(&tall, 1, 1)), (98.0, -98.0, 0.0));
    }
}
