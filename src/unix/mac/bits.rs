//! Antara piksel BGRA milik aplikasi dan gambar CoreGraphics.
use objc2_core_foundation::{CFData, CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::*;

/// Warna sRGB, delapan bit, dengan urutan biru, hijau, merah, lalu kepekatan yang sudah dikalikan ke warnanya.
const KIND: u32 = CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0;
/// Byte keempatnya tidak berarti apa-apa.
const SOLID: u32 = CGImageAlphaInfo::NoneSkipFirst.0 | CGImageByteOrderInfo::Order32Little.0;

fn space() -> Option<CFRetained<CGColorSpace>> {
    CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB })).or_else(CGColorSpace::new_device_rgb)
}

/// Gambar dari piksel BGRA, baris atas lebih dulu, beserta salinan pikselnya. `alpha` salah berarti seluruhnya pekat.
pub fn image((w, h): (usize, usize), px: &[u8], alpha: bool) -> Option<(CFRetained<CGImage>, CFRetained<CFData>)> {
    if w == 0 || h == 0 || px.len() < w * h * 4 {
        return None;
    }
    let data = CFData::from_bytes(&px[..w * h * 4]);
    let from = CGDataProvider::with_cf_data(Some(&data))?;
    let kind = CGBitmapInfo(if alpha { KIND } else { SOLID });
    // Datanya dipegang bersama oleh gambarnya dan tidak pernah diubah lagi.
    let made = unsafe { CGImage::new(w, h, 8, 32, w * 4, space().as_deref(), kind, Some(&from), std::ptr::null(), false, CGColorRenderingIntent::RenderingIntentDefault) }?;
    Some((made, data))
}

/// Menggambar `image` menjadi w x h piksel BGRA.
pub fn pixels(image: &CGImage, (w, h): (usize, usize)) -> Option<Vec<u8>> {
    if w == 0 || h == 0 || w.saturating_mul(h) > 200_000_000 {
        return None;
    }
    let mut px = vec![0u8; w * h * 4];
    // Konteksnya dilepas sebelum `px` dipakai lagi.
    let to = unsafe { CGBitmapContextCreate(px.as_mut_ptr().cast(), w, h, 8, w * 4, space().as_deref(), KIND) }?;
    CGContext::set_interpolation_quality(Some(&to), CGInterpolationQuality::High);
    CGContext::draw_image(Some(&to), CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w as f64, h as f64)), Some(image));
    drop(to);
    Some(px)
}
pub fn size(image: &CGImage) -> (usize, usize) {
    (CGImage::width(Some(image)), CGImage::height(Some(image)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn piksel_bolak_balik() {
        // Kiri atas merah pekat, kanan atas hijau setengah, kiri bawah biru pekat, kanan bawah kosong.
        let px = [[0, 0, 255, 255], [0, 128, 0, 128], [255, 0, 0, 255], [0; 4]].concat();
        let (made, _) = image((2, 2), &px, true).unwrap();
        let back = pixels(&made, (2, 2)).unwrap();
        assert!(size(&made) == (2, 2) && back.iter().zip(&px).all(|(a, b)| a.abs_diff(*b) <= 1), "{back:?}");
        let (solid, _) = image((2, 2), &px, false).unwrap();
        assert!(pixels(&solid, (2, 2)).unwrap().chunks(4).all(|p| p[3] == 255));
        assert!(image((2, 3), &px, true).is_none() && pixels(&made, (0, 2)).is_none());
    }
}
