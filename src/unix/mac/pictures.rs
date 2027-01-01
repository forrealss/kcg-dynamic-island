//! Gambar yang tidak dikenal pustaka gambarnya, misalnya HEIC, AVIF, dan TIFF, dibuka lewat ImageIO.
use objc2_core_foundation::{CFBoolean, CFData, CFDictionary, CFNumber, CFString, CFType, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGBitmapContextCreate, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo, CGImageByteOrderInfo, kCGColorSpaceSRGB};
use objc2_image_io::{CGImageSource, kCGImageSourceCreateThumbnailFromImageAlways, kCGImageSourceCreateThumbnailWithTransform, kCGImageSourceThumbnailMaxPixelSize};

/// Sisi terpanjang hasilnya; yang lebih besar dikecilkan supaya memorinya tidak habis.
const MOST: i32 = 12_000;

/// Menggambar ke piksel BGRA yang warnanya sudah dikalikan kepekatannya, baris atas lebih dulu. Titik nol `paint` di kiri bawah.
pub(super) fn draw(w: usize, h: usize, paint: impl FnOnce(&CGContext)) -> Option<Vec<u8>> {
    let size = w.checked_mul(h).filter(|n| (1..=200_000_000).contains(n))? * 4;
    let mut px = vec![0u8; size];
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    let shape = CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0;
    // Kanvasnya menulis langsung ke `px`, jadi harus selesai sebelum `px` dikembalikan.
    paint(&*unsafe { CGBitmapContextCreate(px.as_mut_ptr().cast(), w, h, 8, w * 4, Some(&space), shape) }?);
    Some(px)
}
pub(super) fn whole(w: f64, h: f64) -> CGRect {
    CGRect::new(CGPoint::ZERO, CGSize::new(w, h))
}

/// BGRA yang warnanya sudah dikalikan kepekatannya, dan sudah ditegakkan menurut arah kameranya.
pub fn decode(bytes: &[u8]) -> Option<image::RgbaImage> {
    unsafe {
        let source = CGImageSource::with_data(&CFData::from_bytes(bytes), None)?;
        // Hanya gambar mini yang ditegakkan sendiri oleh ImageIO, jadi yang diminta gambar mini seukuran aslinya.
        let (yes, most) = (CFBoolean::new(true), CFNumber::new_i32(MOST));
        let keys = [kCGImageSourceCreateThumbnailFromImageAlways, kCGImageSourceCreateThumbnailWithTransform, kCGImageSourceThumbnailMaxPixelSize];
        let options = CFDictionary::<CFString, CFType>::from_slices(&keys, &[yes.as_ref(), yes.as_ref(), most.as_ref()]);
        let found = source.thumbnail_at_index(source.primary_image_index(), Some(options.as_opaque()))?;
        let (w, h) = (CGImage::width(Some(&found)), CGImage::height(Some(&found)));
        let px = draw(w, h, |c| CGContext::draw_image(Some(c), whole(w as f64, h as f64), Some(&found)))?;
        image::RgbaImage::from_raw(w as u32, h as u32, px)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// TIFF tiga kali dua piksel tanpa pemadatan, dengan arah kamera `turn`.
    fn tiff(turn: u16, px: &[[u8; 3]; 6]) -> Vec<u8> {
        let (mut out, mut entries) = (b"II*\0\x08\0\0\0".to_vec(), vec![]);
        let after = 8 + 2 + 11 * 12 + 4;
        let mut entry = |tag: u16, kind: u16, count: u32, value: u32| {
            entries.extend(tag.to_le_bytes().into_iter().chain(kind.to_le_bytes()).chain(count.to_le_bytes()).chain(value.to_le_bytes()));
        };
        for (tag, kind, count, value) in [(256, 3, 1, 3), (257, 3, 1, 2), (258, 3, 3, after), (259, 3, 1, 1), (262, 3, 1, 2), (273, 4, 1, after + 6), (274, 3, 1, u32::from(turn)), (277, 3, 1, 3), (278, 3, 1, 2), (279, 4, 1, 18), (284, 3, 1, 1)] {
            entry(tag, kind, count, value);
        }
        out.extend(11u16.to_le_bytes());
        out.extend(entries);
        out.extend([0; 4]);
        out.extend([8, 0, 8, 0, 8, 0]);
        out.extend(px.concat());
        out
    }

    #[test]
    fn tiff_dibuka_dan_ditegakkan() {
        let (red, blue, white) = ([255, 0, 0], [0, 0, 255], [255; 3]);
        let px = [red, white, white, white, white, blue];
        let near = |p: &image::Rgba<u8>, [r, g, b]: [u8; 3]| [(p[0], b), (p[1], g), (p[2], r)].iter().all(|(a, b)| a.abs_diff(*b) < 70) && p[3] == 255;
        let flat = decode(&tiff(1, &px)).unwrap();
        assert_eq!(flat.dimensions(), (3, 2));
        assert!(near(flat.get_pixel(0, 0), red) && near(flat.get_pixel(2, 1), blue) && near(flat.get_pixel(1, 0), white));
        // Arah 6: kameranya dipegang miring, jadi kiri atasnya pindah ke kanan atas.
        let up = decode(&tiff(6, &px)).unwrap();
        assert_eq!(up.dimensions(), (2, 3));
        assert!(near(up.get_pixel(1, 0), red) && near(up.get_pixel(0, 2), blue));
        assert!(decode(b"bukan gambar").is_none());
        assert_eq!(crate::win::images::photo(&tiff(6, &px), (100.0, 100.0)).unwrap().size, (2, 3));
    }
}
