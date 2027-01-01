//! Persegi di layar dan gambar hasil tangkapannya.

/// Persegi dalam piksel layar.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub w: i32,
    pub h: i32,
}

impl Area {
    pub fn right(&self) -> i32 {
        self.left + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.top + self.h
    }
    pub fn has(&self, x: i32, y: i32) -> bool {
        x >= self.left && y >= self.top && x < self.right() && y < self.bottom()
    }
    /// Bagian yang sama-sama dimiliki; kosong bila tidak bersinggungan.
    pub fn cross(&self, o: Area) -> Area {
        let (left, top) = (self.left.max(o.left), self.top.max(o.top));
        Area { left, top, w: (self.right().min(o.right()) - left).max(0), h: (self.bottom().min(o.bottom()) - top).max(0) }
    }
    /// Persegi terkecil yang memuat keduanya; yang kosong diabaikan.
    pub fn with(&self, o: Area) -> Area {
        if self.w <= 0 || self.h <= 0 {
            return o;
        }
        if o.w <= 0 || o.h <= 0 {
            return *self;
        }
        let (left, top) = (self.left.min(o.left), self.top.min(o.top));
        Area { left, top, w: self.right().max(o.right()) - left, h: self.bottom().max(o.bottom()) - top }
    }
    pub fn grown(&self, by: i32) -> Area {
        Area { left: self.left - by, top: self.top - by, w: self.w + by * 2, h: self.h + by * 2 }
    }
    pub fn moved(&self, dx: i32, dy: i32) -> Area {
        Area { left: self.left + dx, top: self.top + dy, ..*self }
    }
}

/// Gambar semua monitor sekaligus: BGRX, baris atas lebih dulu.
pub struct Shot {
    pub area: Area,
    pub pixels: Vec<u8>,
}

impl Shot {
    /// Potongannya saja; None bila tidak ada yang tersisa.
    pub fn crop(&self, area: Area) -> Option<(u32, u32, Vec<u8>)> {
        let a = self.area.cross(area);
        if a.w < 1 || a.h < 1 {
            return None;
        }
        let (stride, from) = (self.area.w as usize * 4, (a.left - self.area.left) as usize * 4);
        let rows = (a.top - self.area.top) as usize..(a.bottom() - self.area.top) as usize;
        Some((a.w as u32, a.h as u32, rows.flat_map(|y| &self.pixels[y * stride + from..y * stride + from + a.w as usize * 4]).copied().collect()))
    }
}
