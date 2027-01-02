//! Bayangan lembut di bawah panelnya. Dihitung sekali untuk tiap skala layar, lalu bagian tengahnya diregangkan mengikuti tinggi panelnya.
use super::{CORNER, ROOM, WIDE};
use crate::{
    geom::{Rect, rect},
    gfx::{Gfx, Picture},
    win::icons,
};

/// Lebar pudarnya, dan seberapa jauh bayangannya turun dari panelnya.
const FADE: f32 = 35.0;
const DOWN: f32 = 9.0;
/// Banyaknya baris gambar tengah, yang semuanya sama.
const MIDDLE: u32 = 4;

pub struct Shadow {
    pub k: f32,
    pub light: bool,
    top: Picture,
    middle: Picture,
    bottom: Picture,
}

impl Shadow {
    pub fn new(k: f32, light: bool) -> Shadow {
        let (wide, tall) = (((WIDE + 2.0 * ROOM) * k).ceil() as u32, ((FADE + CORNER) * k).ceil() as u32);
        let most = if light { 34.0 } else { 74.0 };
        // Sepekat 34 garis bertingkat di versi C#, menurut jaraknya dari tepi bayangannya.
        let ink = |far: f32| (most * (1.15 * (1.0 - (far + 0.5) / FADE).max(0.0).powf(2.4)).min(1.0)).round() as u8;
        // `up` jarak barisnya ke atas dari titik tengah sudutnya.
        let row = |up: f32| -> Vec<u8> {
            let out = (0..wide).map(|x| {
                let side = ((x as f32 + 0.5) / k - ROOM - WIDE / 2.0).abs() - (WIDE / 2.0 - CORNER);
                let far = side.max(0.0).hypot(up) - CORNER;
                [0, 0, 0, if far <= 0.0 { most as u8 } else { ink(far) }]
            });
            out.flatten().collect()
        };
        let all: Vec<Vec<u8>> = (0..tall).map(|j| row((tall - j) as f32 / k - 0.5 / k)).collect();
        let (top, bottom) = (all.concat(), all.iter().rev().flatten().copied().collect());
        Shadow { k, light, top: icons::picture(wide, tall, top), middle: icons::picture(wide, MIDDLE, row(0.0).repeat(MIDDLE as usize)), bottom: icons::picture(wide, tall, bottom) }
    }
    /// Di bawah panel sebesar `r`.
    pub fn draw(&self, g: &Gfx, r: Rect) {
        let (k, x) = (self.k, r.x - ROOM);
        // Batas potongannya tepat di piksel, supaya sambungannya tidak terlihat.
        let whole = |v: f32| (v * k).round() / k;
        let (from, to) = (whole(r.y + DOWN + CORNER), whole(r.bottom() + DOWN - CORNER));
        let (w, h, thin) = (self.top.w as f32 / k, self.top.h as f32 / k, MIDDLE as f32 / k);
        g.picture(&self.top, rect(x, from - h, w, h), 0.0);
        g.picture(&self.bottom, rect(x, to, w, h), 0.0);
        if to > from {
            g.stretched(rect(x, from, w, to - from), (w, thin), || g.picture(&self.middle, rect(0.0, 0.0, w, thin), 0.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memudar_keluar_dan_sambungannya_rata() {
        let s = Shadow::new(1.25, false);
        let at = |p: &Picture, x: u32, y: u32| p.pixels[((y * p.w + x) * 4 + 3) as usize];
        let mid = s.top.w / 2;
        // Dari tepi luar makin pekat sampai di bawah panelnya.
        let down: Vec<u8> = (0..s.top.h).map(|y| at(&s.top, mid, y)).collect();
        assert!(down[0] == 0 && down.is_sorted() && down[down.len() - 1] == 74, "{down:?}");
        for x in [5, 40, 60, mid] {
            assert!(at(&s.top, x, s.top.h - 1).abs_diff(at(&s.middle, x, 0)) <= 1 && at(&s.bottom, x, 0).abs_diff(at(&s.middle, x, 0)) <= 1, "{x}");
        }
        assert_eq!((at(&s.middle, 0, 0), at(&s.middle, mid, 0)), (0, 74));
    }
}
