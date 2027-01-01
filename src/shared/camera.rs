//! Kabar dari kamera, dan gambar yang siap ditampilkan.
use crate::gfx::Picture;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    Off,
    Starting,
    Running,
    NoCamera,
    Denied,
    Busy,
}

/// Kabar untuk halamannya: keadaan, atau satu gambar beserta warna rata-rata di tengahnya.
pub enum Seen {
    State(State),
    Frame(Picture, [f64; 3]),
}

/// Mencerminkan gambarnya, supaya terasa seperti bercermin saat mengarahkan benda, dan merata-ratakan warna tengahnya.
pub fn prepare(bytes: &[u8], w: usize, h: usize, id: u64) -> Seen {
    let mut pixels = vec![0u8; w * h * 4];
    for (to, from) in pixels.chunks_exact_mut(w * 4).zip(bytes.chunks_exact(w * 4)) {
        for (t, f) in to.chunks_exact_mut(4).zip(from.chunks_exact(4).rev()) {
            t.copy_from_slice(&[f[0], f[1], f[2], 255]);
        }
    }
    let half = (w.min(h) / 24).max(2);
    let (mut sum, mut n) = ([0.0; 3], 0.0);
    for y in h / 2 - half..h / 2 + half {
        for x in w / 2 - half..w / 2 + half {
            let p = &pixels[(y * w + x) * 4..];
            for (i, s) in sum.iter_mut().enumerate() {
                *s += p[2 - i] as f64;
            }
            n += 1.0;
        }
    }
    Seen::Frame(Picture { w: w as u32, h: h as u32, pixels, id }, sum.map(|s| s / n))
}
