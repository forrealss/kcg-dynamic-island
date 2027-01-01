//! Halaman PDF untuk pratinjau, digambar Core Graphics dengan prosesor.
use super::pictures::{draw, whole};
use crate::gfx::{Error, Picture, Result};
use objc2_core_foundation::{CFRetained, CFURL};
use objc2_core_graphics::{CGContext, CGPDFBox, CGPDFDocument, CGPDFPage};
use std::ptr::NonNull;

pub struct Pdf(CFRetained<CGPDFDocument>);

/// Semuanya dipanggil dari thread latar.
impl Pdf {
    /// Galat bila berkasnya rusak atau dikunci kata sandi.
    pub fn open(path: &str) -> Result<Pdf> {
        let file = CFURL::from_file_path(path).and_then(|u| CGPDFDocument::with_url(Some(&u))).ok_or(Error)?;
        // Dokumen yang hanya dilarang dicetak atau disalin terbuka dengan kata sandi kosong.
        let open = CGPDFDocument::is_unlocked(Some(&file)) || unsafe { CGPDFDocument::unlock_with_password(Some(&file), NonNull::from(c"").cast()) };
        if open && CGPDFDocument::number_of_pages(Some(&file)) > 0 { Ok(Pdf(file)) } else { Err(Error) }
    }
    pub fn count(&self) -> usize {
        CGPDFDocument::number_of_pages(Some(&self.0))
    }
    /// Halamannya beserta lebar dan tingginya setelah diputar. Nomor halaman di sistemnya dimulai dari satu.
    fn page(&self, i: usize) -> Option<(CFRetained<CGPDFPage>, f64, f64)> {
        let page = CGPDFDocument::page(Some(&self.0), i + 1)?;
        let size = CGPDFPage::box_rect(Some(&page), CGPDFBox::CropBox).size;
        let (w, h) = if CGPDFPage::rotation_angle(Some(&page)) % 180 == 0 { (size.width, size.height) } else { (size.height, size.width) };
        (w > 0.0 && h > 0.0).then_some((page, w, h))
    }
    /// Perbandingan tinggi terhadap lebar.
    pub fn ratio(&self, i: usize) -> f32 {
        self.page(i).map_or(1.414, |(_, w, h)| (h / w) as f32)
    }
    pub fn render(&self, i: usize, width: u32) -> Result<Picture> {
        let (page, pw, ph) = self.page(i).ok_or(Error)?;
        let (w, h) = (width, ((f64::from(width) * ph / pw).round() as u32).max(1));
        let (fw, fh) = (f64::from(w), f64::from(h));
        let pixels = draw(w as usize, h as usize, |c| {
            let c = Some(c);
            CGContext::set_rgb_fill_color(c, 1.0, 1.0, 1.0, 1.0);
            CGContext::fill_rect(c, whole(fw, fh));
            // Penata letak dari sistemnya tidak pernah memperbesar, jadi halamannya ditata seukuran aslinya dan kanvasnya yang diperbesar.
            CGContext::scale_ctm(c, fw / pw, fh / ph);
            CGContext::concat_ctm(c, CGPDFPage::drawing_transform(Some(&page), CGPDFBox::CropBox, whole(pw, ph), 0, true));
            CGContext::draw_pdf_page(c, Some(&page));
        });
        Ok(super::icons::picture(w, h, pixels.ok_or(Error)?))
    }
}
