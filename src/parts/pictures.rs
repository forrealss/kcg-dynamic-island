//! Gambar terakhir tiap jendela, dipakai pratinjau Dock dan Stage Manager. Hanya disimpan di memori.
use super::{Part, running::Running};
use crate::{
    app::App,
    gfx::Picture,
    news::News,
    win::{icons, snapshot},
};
use std::{any::Any, collections::HashSet, sync::Arc};

/// Kartu terlebar 192 satuan. Dua piksel per satuan cukup sampai skala layar 200%.
const WIDTH: i32 = 384;
const BUDGET: usize = 12 << 20;

#[derive(Default)]
pub struct Pictures {
    /// Jendela, gambarnya, dan kapan terakhir dipakai atau diganti.
    all: Vec<(isize, Arc<Picture>, u64)>,
    clock: u64,
    /// Bertambah saat ada gambar baru, supaya pemakainya tahu kapan harus menggambar ulang.
    pub version: u64,
    busy: HashSet<isize>,
    seen: u64,
    active: isize,
    /// Jendela yang baru dipakai dipotret setelah tenang.
    later: Option<(f64, isize)>,
}

struct Taken(isize, Option<Picture>);

impl Pictures {
    pub fn of(&self, hwnd: isize) -> Option<Arc<Picture>> {
        self.all.iter().find(|p| p.0 == hwnd).map(|p| p.1.clone())
    }
    /// Menyimpan gambarnya; yang paling lama tidak diganti dibuang bila melewati batas memorinya.
    pub fn put(&mut self, hwnd: isize, picture: Picture) {
        self.all.retain(|p| p.0 != hwnd);
        self.clock += 1;
        self.all.push((hwnd, Arc::new(picture), self.clock));
        while self.all.len() > 1 && self.all.iter().map(|p| p.1.pixels.len()).sum::<usize>() > BUDGET {
            self.all.remove(0);
        }
        self.version += 1;
    }
    /// Jendela ini sedang dipotret.
    pub fn taking(&self, hwnd: isize) -> bool {
        self.busy.contains(&hwnd)
    }
    fn take(&mut self, a: &App, hwnd: isize) {
        if hwnd == 0 || cfg!(test) || a.part::<Running>().is_none_or(|r| r.of(hwnd).is_none()) || !self.busy.insert(hwnd) {
            return;
        }
        let link = a.link();
        std::thread::spawn(move || {
            let picture = snapshot::read(hwnd, WIDTH).map(|(w, h, px)| icons::picture(w, h, px));
            link.send(News::Part("potret", Box::new(Taken(hwnd, picture))));
        });
    }
}

impl App {
    /// Memotret jendela yang masih terlihat; yang diperkecil tetap memakai gambar lamanya.
    pub fn take_picture(&mut self, hwnd: isize) {
        self.with::<Pictures>(|p, a| p.take(a, hwnd));
    }
}

impl Part for Pictures {
    fn name(&self) -> &'static str {
        "potret"
    }
    fn step(&mut self, a: &mut App, now: f64) {
        if !a.set.dock_on && !a.set.stage_on {
            if !self.all.is_empty() {
                self.all.clear();
                self.version += 1;
            }
            return;
        }
        if let Some((_, hwnd)) = self.later.filter(|l| now >= l.0) {
            self.later = None;
            if a.part::<Running>().is_some_and(|r| r.active() == hwnd) && !a.fullscreen() {
                self.take(a, hwnd);
            }
        }
        let Some(r) = a.part::<Running>() else { return };
        if r.version == self.seen {
            return;
        }
        let active = r.active();
        self.seen = r.version;
        self.all.retain(|p| r.of(p.0).is_some());
        if active != self.active {
            let left = std::mem::replace(&mut self.active, active);
            // Jendela yang diperkecil tidak bisa dipotret lagi, jadi gambarnya diambil selagi masih dipakai.
            if !a.fullscreen() {
                self.take(a, left);
            }
            self.later = (a.set.dock_on && active != 0).then_some((now + 1500.0, active));
        }
    }
    fn wake(&self, _a: &App, _now: f64) -> Option<f64> {
        self.later.map(|l| l.0)
    }
    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, _now: f64) {
        if let Ok(t) = news.downcast::<Taken>() {
            self.busy.remove(&t.0);
            if let (Some(p), true) = (t.1, a.part::<Running>().is_some_and(|r| r.of(t.0).is_some())) {
                self.put(t.0, p);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gambar_lama_dibuang_saat_melewati_batas() {
        let mut p = Pictures::default();
        for i in 1..=20 {
            p.put(i, icons::picture(384, 576, vec![1; 384 * 576 * 4]));
        }
        assert!(p.of(20).is_some() && p.of(1).is_none() && p.all.len() == BUDGET / (384 * 576 * 4));
        p.put(20, icons::picture(1, 1, vec![9; 4]));
        assert_eq!((p.of(20).unwrap().w, p.version), (1, 21));
    }
}
