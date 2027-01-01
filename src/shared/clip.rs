//! Isi papan klip yang diingat.
use crate::{
    core::{pixels, shelf::ClipImage},
    win::{icons, images},
};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
};

/// Kabar: isinya berubah, belum dibaca.
pub struct Changed;

/// Isi yang baru disalin pengguna.
pub enum Copied {
    Text(String),
    Image(ClipImage),
}

/// Lebar gambar kecil untuk daftar.
const SMALL: u32 = 160;

/// Memadatkan gambar untuk riwayat.
pub fn pack((w, h): (u32, u32), mut px: Vec<u8>) -> Option<ClipImage> {
    // Banyak aplikasi mengisi saluran transparannya dengan nol, sehingga gambarnya tampak kosong; di sini selalu dianggap penuh.
    px.chunks_exact_mut(4).for_each(|p| p[3] = 255);
    let print = |salt: u8| {
        let mut all = DefaultHasher::new();
        (salt, &px).hash(&mut all);
        all.finish()
    };
    let hash = format!("{w}x{h}:{:016x}{:016x}", print(0), print(1));
    let png = images::png((w, h), &px).ok()?;
    // Gambar yang sangat tinggi cukup bagian tengahnya.
    let tall = h.min(w * 3);
    let from = ((h - tall) / 2 * w * 4) as usize;
    let wide = w.min(SMALL);
    let to = (wide, ((tall as u64 * wide as u64 / w as u64) as u32).max(1));
    let small = pixels::shrink(&px[from..from + (tall * w * 4) as usize], (w, tall), to);
    Some(ClipImage { png: Arc::new(png), small: Arc::new(icons::picture(to.0, to.1, small)), w, h, hash })
}
