//! Foto yang sudah dibuka, dan cara menempatkannya di layar.
use crate::{
    gfx::Result,
    win::images::{resize, scale},
};

/// Foto yang sudah ditegakkan menurut arah kameranya dan dikecilkan seperlunya.
pub struct Photo {
    /// Ukuran aslinya setelah ditegakkan.
    pub size: (u32, u32),
    pub shown: (u32, u32),
    pub pixels: Vec<u8>,
}

/// Bagian tengah gambarnya, memenuhi ukuran ini.
pub fn cover(p: &Photo, (w, h): (u32, u32)) -> Result<Vec<u8>> {
    let (iw, ih) = p.shown;
    let k = (w as f64 / iw as f64).max(h as f64 / ih as f64);
    let (cw, ch) = (((w as f64 / k).round() as u32).clamp(1, iw), ((h as f64 / k).round() as u32).clamp(1, ih));
    let (x, y) = ((iw - cw) as usize / 2, (ih - ch) as usize / 2);
    let part: Vec<u8> = p.pixels.chunks_exact(iw as usize * 4).skip(y).take(ch as usize).flat_map(|row| &row[x * 4..(x + cw as usize) * 4]).copied().collect();
    let mut out = resize(true, (cw, ch), &part, (w, h))?;
    // Bagian tembus pandang menjadi hitam, karena wallpaper tidak bisa tembus pandang.
    out.chunks_exact_mut(4).for_each(|p| p[3] = 255);
    Ok(out)
}

/// Gambar utuh di tengah; sisa tempatnya diisi salinan buramnya sendiri yang digelapkan.
pub fn whole(p: &Photo, (w, h): (u32, u32)) -> Result<Vec<u8>> {
    // Dibuat kecil lalu diperbesar: lebih cepat, dan hasil akhirnya sama halusnya.
    let small = (320, (320 * h / w).max(1));
    let mut soft = cover(p, small)?;
    crate::shared::wallpaper::soft(&mut soft, small.0 as usize, small.1 as usize, 14);
    let mut out = scale(small, &soft, (w, h))?;
    out.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&[dark(p[0]), dark(p[1]), dark(p[2]), 255]));
    let (iw, ih) = p.shown;
    let k = (w as f64 / iw as f64).min(h as f64 / ih as f64);
    let (tw, th) = (((iw as f64 * k).round() as u32).clamp(1, w), ((ih as f64 * k).round() as u32).clamp(1, h));
    let front = resize(true, p.shown, &p.pixels, (tw, th))?;
    let (x, y) = ((w - tw) as usize / 2, (h - th) as usize / 2);
    for (row, from) in out.chunks_exact_mut(w as usize * 4).skip(y).zip(front.chunks_exact(tw as usize * 4)) {
        for (to, from) in row[x * 4..].chunks_exact_mut(4).zip(from.chunks_exact(4)) {
            let keep = 255 - from[3] as u32;
            (0..3).for_each(|c| to[c] = (from[c] as u32 + to[c] as u32 * keep / 255).min(255) as u8);
        }
    }
    Ok(out)
}

fn dark(v: u8) -> u8 {
    (v as u32 * (255 - 0x48) / 255) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::images::*;
    use crate::win::media::decode;

    #[test]
    fn png_bolak_balik() {
        crate::win::com_alone();
        let px: Vec<u8> = (0..30 * 20u32).flat_map(|i| [i as u8, (i * 3) as u8, (i / 30 * 9) as u8, 0]).collect();
        let (w, h, back) = decode(&png((30, 20), &px).unwrap(), 30_000).unwrap();
        assert_eq!((w, h), (30, 20));
        assert!(back.chunks(4).zip(px.chunks(4)).all(|(a, b)| a[..3] == b[..3] && a[3] == 255), "saluran transparannya diabaikan");
        let p = photo(&png((30, 20), &px).unwrap(), (15.0, 100.0)).unwrap();
        assert_eq!((p.size, p.shown, p.pixels.len()), ((30, 20), (15, 10), 600));
        assert!(photo(b"bukan gambar", (9.0, 9.0)).is_err());
    }

    /// Dulu pustaka gambarnya dilepas di tengah pemakaian begitu thread lain yang menyiapkan COM selesai.
    #[test]
    fn gambar_diolah_selagi_thread_lain_datang_dan_pergi() {
        use std::time::{Duration, Instant};
        let (px, end) = (vec![90u8; 90 * 30 * 4], Instant::now() + Duration::from_millis(400));
        std::thread::scope(|s| {
            s.spawn(|| {
                while Instant::now() < end {
                    let guest = std::thread::spawn(|| {
                        if crate::win::com_shared() {
                            crate::win::com_end();
                        }
                    });
                    guest.join().unwrap();
                }
            });
            for _ in 0..3 {
                s.spawn(|| {
                    while Instant::now() < end {
                        jpeg((90, 30), &px, 0.5).unwrap();
                    }
                });
            }
        });
    }

    #[test]
    fn jpeg_penuh_dan_utuh() {
        crate::win::com_alone();
        // Gambar lebar: kiri biru, tengah hijau, kanan merah.
        let px: Vec<u8> = (0..90 * 30u32).flat_map(|i| match i % 90 / 30 { 0 => [200, 0, 0, 255], 1 => [0, 200, 0, 255], _ => [0, 0, 200, 255] }).collect();
        let p = Photo { size: (90, 30), shown: (90, 30), pixels: px.clone() };
        let c = cover(&p, (60, 60)).unwrap();
        assert!(c.len() == 60 * 60 * 4 && c.chunks_exact(4).skip(60 * 30 + 10).take(40).all(|p| p[1] > 190 && p[3] == 255), "hanya bagian tengahnya");
        let all = whole(&p, (60, 60)).unwrap();
        let at = |x: usize, y: usize| &all[(y * 60 + x) * 4..][..4];
        assert!(at(5, 30)[0] > 190 && at(30, 30)[1] > 190 && at(55, 30)[2] > 190, "gambarnya utuh di tengah");
        assert!(at(30, 2)[1] > 20 && at(30, 2)[1] < 190, "sisanya buram dan gelap");
        let (small, large) = (jpeg((90, 30), &px, 0.2).unwrap(), jpeg((90, 30), &px, 0.97).unwrap());
        assert!(small[..2] == [0xFF, 0xD8] && small.len() < large.len());
        assert_eq!(photo(&large, (900.0, 900.0)).unwrap().shown, (90, 30));
    }
}
