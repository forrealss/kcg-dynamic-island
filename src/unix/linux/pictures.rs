//! Gambar berformat khusus yang tidak dikenal pustaka gambarnya: SVG digambar sendiri, sedangkan HEIC, AVIF, JPEG XL, dan TIFF
//! diubah dulu oleh program bawaan desktopnya.
use super::{icons, tools};
use resvg::usvg;
use std::fs;

/// Sisi terpanjang hasil ubahannya; cukup untuk layar 4K.
const MOST: &str = "4096";

/// BGRA yang warnanya sudah dikalikan kepekatannya.
pub fn decode(bytes: &[u8]) -> Option<image::RgbaImage> {
    if is_vector(bytes) {
        let tree = usvg::Tree::from_data(bytes, &usvg::Options::default(), &usvg::Resolvers::default()).ok()?;
        let side = tree.size().width().max(tree.size().height()).clamp(1.0, 2048.0) as u32;
        let p = icons::vector(bytes, side)?;
        return image::RgbaImage::from_raw(p.w, p.h, p.pixels);
    }
    if cfg!(test) || !is_modern(bytes) {
        return None;
    }
    let png = by_thumbnailer(bytes).or_else(|| tools::bytes(tools::first(&["magick", "convert"])?, &["-", "-resize", "4096x4096>", "png:-"], bytes, 20))?;
    let p = crate::win::images::photo(&png, (f64::INFINITY, f64::INFINITY)).ok()?;
    image::RgbaImage::from_raw(p.shown.0, p.shown.1, p.pixels)
}
fn is_vector(bytes: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]);
    let head = head.trim_start_matches('\u{FEFF}').trim_start();
    head.starts_with("<svg") || (head.starts_with("<?xml") || head.starts_with("<!")) && head.contains("<svg")
}
/// Dikenali dari byte awalnya, supaya program luar tidak pernah dijalankan untuk berkas yang bukan gambar.
fn is_modern(bytes: &[u8]) -> bool {
    let brand = bytes.get(4..12).filter(|b| b.starts_with(b"ftyp")).map(|b| &b[4..]);
    brand.is_some_and(|b| [b"heic", b"heix", b"mif1", b"msf1", b"hevc", b"avif", b"avis"].iter().any(|k| b == *k)) || bytes.starts_with(&[0xFF, 0x0A]) || bytes.starts_with(b"\0\0\0\x0cJXL ") || bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*")
}
/// Pembuat gambar mini milik GTK mengenal semua format yang dipasang pengguna, tetapi hanya dari berkas ke berkas.
fn by_thumbnailer(bytes: &[u8]) -> Option<Vec<u8>> {
    tools::first(&["gdk-pixbuf-thumbnailer"])?;
    let (from, to) = (tools::draft("gambar", bytes)?, tools::scratch("gambar.png"));
    let done = tools::run("gdk-pixbuf-thumbnailer", &["-s", MOST, &from.to_string_lossy(), &to.to_string_lossy()]);
    let png = fs::read(&to).ok().filter(|_| done);
    let _ = (fs::remove_file(from), fs::remove_file(to));
    png
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_dikenali_dari_awalnya() {
        assert!(is_vector(b"<?xml version=\"1.0\"?>\n<svg xmlns=\"x\"/>") && is_vector(b"  <svg/>") && !is_vector(b"<html><svg/></html>"));
        assert!(is_modern(b"\0\0\0\x18ftypheic\0\0") && is_modern(&[0xFF, 0x0A, 1]) && is_modern(b"II*\0abc"));
        assert!(!is_modern(b"bukan gambar") && !is_modern(b"\0\0\0\x18ftypmp42") && !is_modern(b""));
        assert!(decode(b"bukan gambar").is_none());
    }

    #[test]
    fn svg_menjadi_piksel() {
        let p = decode(b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"8\" height=\"4\"><rect width=\"8\" height=\"4\" fill=\"#ff0000\"/></svg>").unwrap();
        assert_eq!((p.width(), p.height(), p.get_pixel(4, 2).0), (8, 4, [0, 0, 255, 255]));
    }
}
