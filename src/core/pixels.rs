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

#[cfg(test)]
mod tests {
    use super::*;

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
