//! Membuka, mengubah ukuran, dan memadatkan gambar.
pub use crate::shared::images::*;
use crate::gfx::{Error, Result};
use image::{DynamicImage, ImageDecoder, ImageEncoder, ImageReader, RgbaImage, imageops, imageops::FilterType};
use std::io::Cursor;

/// Dari berkas gambar ke BGRA yang warnanya sudah dikalikan kepekatannya, dan sudah ditegakkan menurut arah kameranya.
fn open(bytes: &[u8]) -> Option<RgbaImage> {
    let mut decoder = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?.into_decoder().ok()?;
    let turn = decoder.orientation().ok()?;
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    image.apply_orientation(turn);
    let mut px = image.into_rgba8();
    px.as_mut().chunks_exact_mut(4).for_each(|p| {
        let a = u32::from(p[3]);
        let of = |v: u8| ((u32::from(v) * a + 127) / 255) as u8;
        (p[0], p[1], p[2]) = (of(p[2]), of(p[1]), of(p[0]));
    });
    Some(px)
}

/// Galat bila datanya bukan gambar yang dikenali. Hasilnya muat dalam `room` piksel tanpa diperbesar.
pub fn photo(bytes: &[u8], room: (f64, f64)) -> Result<Photo> {
    let all = open(bytes).or_else(|| super::pictures::decode(bytes)).ok_or(Error)?;
    let size = all.dimensions();
    if size.0 == 0 || size.1 == 0 {
        return Err(Error);
    }
    let k = (room.0 / f64::from(size.0)).min(room.1 / f64::from(size.1)).min(1.0);
    let shown = ((f64::from(size.0) * k).round().max(1.0) as u32, (f64::from(size.1) * k).round().max(1.0) as u32);
    let pixels = if shown == size { all.into_raw() } else { imageops::resize(&all, shown.0, shown.1, FilterType::Triangle).into_raw() };
    Ok(Photo { size, shown, pixels })
}

/// Mengubah ukuran gambar 32 bit dengan halus, juga untuk memperbesar.
pub fn scale(size: (u32, u32), px: &[u8], to: (u32, u32)) -> Result<Vec<u8>> {
    resize(false, size, px, to)
}
/// `alpha` berarti byte keempatnya kepekatan yang sudah dikalikan ke warnanya.
pub fn resize(_alpha: bool, (w, h): (u32, u32), px: &[u8], (tw, th): (u32, u32)) -> Result<Vec<u8>> {
    let from = RgbaImage::from_raw(w, h, px[..(w as usize * h as usize * 4).min(px.len())].to_vec()).ok_or(Error)?;
    Ok(imageops::resize(&from, tw.max(1), th.max(1), if tw < w { FilterType::Triangle } else { FilterType::CatmullRom }).into_raw())
}

fn rgb(px: &[u8]) -> Vec<u8> {
    px.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect()
}
/// `px` berurutan biru, hijau, merah, lalu satu byte yang diabaikan.
pub fn png((w, h): (u32, u32), px: &[u8]) -> Result<Vec<u8>> {
    let mut out = vec![];
    image::codecs::png::PngEncoder::new(&mut out).write_image(&rgb(px), w, h, image::ExtendedColorType::Rgb8).map_err(|_| Error)?;
    Ok(out)
}
/// `quality` 0 sampai 1.
pub fn jpeg((w, h): (u32, u32), px: &[u8], quality: f32) -> Result<Vec<u8>> {
    let mut out = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, (quality * 100.0).clamp(1.0, 100.0) as u8).write_image(&rgb(px), w, h, image::ExtendedColorType::Rgb8).map_err(|_| Error)?;
    Ok(out)
}
