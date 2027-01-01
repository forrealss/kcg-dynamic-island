//! Mengolah piksel BGRA, baris atas lebih dulu.

/// Windows memberi sebagian ikon tanpa transparansi, atau dengan warna yang belum dikalikan transparansinya;
/// tepinya jadi bergerigi dan terang bila digambar begitu saja.
pub fn settle_alpha(px: &mut [u8]) {
    if px.chunks_exact(4).all(|p| p[3] == 0) {
        px.chunks_exact_mut(4).for_each(|p| p[3] = 255);
        return;
    }
    let (mut soft, mut wrong) = (0, 0);
    for p in px.chunks_exact(4).filter(|p| !matches!(p[3], 0 | 255)) {
        soft += 1;
        // Pada gambar yang sudah dikalikan, warna tidak mungkin melebihi alfanya; selisih kecil hanya pembulatan.
        wrong += usize::from(p[0].max(p[1]).max(p[2]) as u32 > p[3] as u32 + 2);
    }
    if wrong == 0 || (wrong as f32) < soft as f32 * 0.03 {
        return;
    }
    for p in px.chunks_exact_mut(4) {
        let alpha = p[3] as u32;
        p[..3].iter_mut().for_each(|c| *c = ((*c as u32 * alpha + 127) / 255) as u8);
    }
}

/// Ukuran yang muat dalam kotak bersisi `most` tanpa memperbesar.
pub fn fit((w, h): (u32, u32), most: u32) -> (u32, u32) {
    let k = (most as f64 / w.max(h).max(1) as f64).min(1.0);
    (((w as f64 * k).round() as u32).max(1), ((h as f64 * k).round() as u32).max(1))
}

/// Mengecilkan dengan merata-ratakan, jadi garis tipis tidak hilang.
pub fn shrink(px: &[u8], (w, h): (u32, u32), (tw, th): (u32, u32)) -> Vec<u8> {
    let (w, h, tw, th) = (w as usize, h as usize, tw as usize, th as usize);
    if (w, h) == (tw, th) || w * h == 0 {
        return px.to_vec();
    }
    // Bagian sumber untuk tiap piksel tujuan: mulai dari mana, dan bobot masing-masing.
    let share = |from: usize, to: usize| -> Vec<(usize, Vec<f32>)> {
        let k = from as f32 / to as f32;
        (0..to)
            .map(|i| {
                let (a, b) = (i as f32 * k, ((i + 1) as f32 * k).min(from as f32));
                let first = (a as usize).min(from - 1);
                let last = (b.ceil() as usize).clamp(first + 1, from);
                (first, (first..last).map(|s| ((b.min(s as f32 + 1.0) - a.max(s as f32)) / (b - a)).max(0.0)).collect())
            })
            .collect()
    };
    let (across, down) = (share(w, tw), share(h, th));
    let mut out = vec![0u8; tw * th * 4];
    let (mut line, mut sum) = (vec![0f32; tw * 4], vec![0f32; tw * 4]);
    for (y, (first, weights)) in down.iter().enumerate() {
        sum.fill(0.0);
        for (row, by) in (*first..).zip(weights) {
            let from = &px[row * w * 4..(row + 1) * w * 4];
            line.fill(0.0);
            for (to, (first, weights)) in line.chunks_exact_mut(4).zip(&across) {
                for (p, k) in from[first * 4..].chunks_exact(4).zip(weights) {
                    (0..4).for_each(|c| to[c] += p[c] as f32 * k);
                }
            }
            sum.iter_mut().zip(&line).for_each(|(s, l)| *s += l * by);
        }
        out[y * tw * 4..(y + 1) * tw * 4].iter_mut().zip(&sum).for_each(|(o, s)| *o = (s + 0.5) as u8);
    }
    out
}

/// Bayangan hitam kotak bersudut bulat ini, dengan ruang `blur` di sekelilingnya tempat bayangannya memudar.
pub fn soft_box((w, h): (f32, f32), radius: f32, blur: f32) -> (u32, u32, Vec<u8>) {
    let (wide, tall) = ((w + 2.0 * blur).ceil() as usize, (h + 2.0 * blur).ceil() as usize);
    // Bagian tiap piksel yang tertutup kotaknya, menurut jaraknya dari tepi.
    let cover = |x: usize, y: usize| {
        let far = |at: usize, size: f32| (at as f32 + 0.5 - blur - size / 2.0).abs() - size / 2.0 + radius;
        let (dx, dy) = (far(x, w), far(y, h));
        (0.5 - (dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius)).clamp(0.0, 1.0)
    };
    let mut px: Vec<f32> = (0..tall * wide).map(|i| cover(i % wide, i / wide)).collect();
    gauss(&mut px, wide, tall, blur);
    (wide as u32, tall as u32, px.iter().flat_map(|a| [0, 0, 0, (a * 255.0).round() as u8]).collect())
}

/// Buram Gauss untuk satu saluran, sekuat `BlurEffect` versi C# dengan jari-jari ini. Di luar gambarnya dianggap kosong.
pub fn gauss(px: &mut [f32], w: usize, h: usize, radius: f32) {
    let (sigma, half) = (radius / 3.0, radius.ceil() as usize);
    if half == 0 {
        return;
    }
    let mut bell: Vec<f32> = (0..=2 * half).map(|i| (-((i as f32 - half as f32) / sigma).powi(2) / 2.0).exp()).collect();
    let whole: f32 = bell.iter().sum();
    bell.iter_mut().for_each(|b| *b /= whole);
    let mut line = vec![0.0; w.max(h) + 2 * half];
    let mut pass = |count: usize, length: usize, at: &dyn Fn(usize, usize) -> usize| {
        line.fill(0.0);
        for i in 0..count {
            (0..length).for_each(|j| line[half + j] = px[at(i, j)]);
            (0..length).for_each(|j| px[at(i, j)] = bell.iter().zip(&line[j..]).map(|(b, l)| b * l).sum());
        }
    };
    pass(h, w, &|y, x| y * w + x);
    pass(w, h, &|x, y| y * w + x);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bayangan_memudar_ke_segala_arah() {
        let (w, h, px) = soft_box((40.0, 30.0), 8.0, 12.0);
        let at = |x: usize, y: usize| px[(y * w as usize + x) * 4 + 3];
        assert_eq!((w, h), (64, 54));
        assert!(at(32, 27) > 250 && at(0, 0) == 0, "penuh di tengah, hilang di tepi");
        assert!((120..135).contains(&((at(11, 27) as u32 + at(12, 27) as u32) / 2)), "separuh tepat di tepinya");
        assert_eq!((at(5, 27), at(20, 3)), (at(58, 27), at(43, 50)), "setangkup");
        assert!(at(13, 13) < at(13, 27), "sudutnya lebih tipis");
    }

    #[test]
    fn transparansi_diluruskan() {
        let mut flat = [10, 20, 30, 0, 40, 50, 60, 0];
        settle_alpha(&mut flat);
        assert_eq!(flat, [10, 20, 30, 255, 40, 50, 60, 255], "tanpa saluran transparan berarti penuh");
        let mut raw = [200, 100, 0, 128, 255, 255, 255, 255];
        settle_alpha(&mut raw);
        assert_eq!(raw, [100, 50, 0, 128, 255, 255, 255, 255]);
        let mut good = [100, 50, 0, 128];
        settle_alpha(&mut good);
        assert_eq!(good, [100, 50, 0, 128], "yang sudah benar tidak diubah");
    }

    #[test]
    fn mengecil_dengan_rata_rata() {
        let px: Vec<u8> = (0..6 * 4).flat_map(|i| if (i % 6) < 3 { [0, 0, 0, 255] } else { [90, 90, 90, 255] }).collect();
        assert_eq!(shrink(&px, (6, 4), (2, 1)), [0, 0, 0, 255, 90, 90, 90, 255]);
        let one = shrink(&px, (6, 4), (1, 1));
        assert!((44..=46).contains(&one[0]) && one[3] == 255);
        let odd = shrink(&px, (6, 4), (4, 3));
        assert_eq!((odd.len(), odd[3], odd[47]), (48, 255, 255));
        assert_eq!((fit((4000, 2000), 160), fit((20, 10), 160), fit((1, 9000), 100)), ((160, 80), (20, 10), (1, 100)));
    }
}
