//! Lagu yang sedang diputar, dan membuka sampulnya.
pub use super::os::media::start;
pub use crate::shared::media::*;
use crate::gfx::Result;

/// Membaca gambar dan langsung mengecilkannya, supaya sampul besar tidak menetap di memori.
pub fn decode(bytes: &[u8], most: u32) -> Result<(u32, u32, Vec<u8>)> {
    let p = super::images::photo(bytes, (f64::INFINITY, f64::INFINITY))?;
    // Sisi pendeknya yang menjadi `most`, supaya sampul yang tidak persegi tetap tajam setelah dipotong.
    let (w, h) = p.shown;
    let k = (f64::from(most) / f64::from(w.min(h))).min(1.0);
    let to = (((f64::from(w) * k).round() as u32).clamp(1, most * 4), ((f64::from(h) * k).round() as u32).clamp(1, most * 4));
    let pixels = if to == (w, h) { p.pixels } else { super::images::resize(true, (w, h), &p.pixels, to)? };
    Ok((to.0, to.1, pixels))
}
