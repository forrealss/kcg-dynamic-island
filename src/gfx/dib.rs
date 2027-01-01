//! Bitmap GDI, yang bisa langsung dikirim ke jendela Windows.
use windows::{
    Win32::Graphics::Gdi::*,
    core::Result,
};

/// Bitmap di memori yang dikirim ke layar.
pub struct Surface {
    pub dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    pub w: i32,
    pub h: i32,
    bits: *mut u8,
}

impl Surface {
    pub fn new(w: i32, h: i32) -> Result<Surface> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let old = SelectObject(dc, bitmap.into());
            Ok(Surface { dc, bitmap, old, w, h, bits: bits.cast() })
        }
    }

    /// Isi pikselnya (BGRA), baris atas lebih dulu.
    pub fn pixels(&self) -> &[u8] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts(self.bits, self.w as usize * self.h as usize * 4)
        }
    }
    pub fn pixels_mut(&mut self) -> &mut [u8] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, self.w as usize * self.h as usize * 4)
        }
    }
}

/// Untuk mesin gambar murni Rust, yang melukis di memorinya sendiri.
#[cfg(feature = "lunak")]
pub(super) struct Target(*mut u8, usize);
#[cfg(feature = "lunak")]
impl Target {
    pub fn take(s: &Surface) -> (Target, Vec<u8>) {
        (Target(s.bits, s.w as usize * s.h as usize * 4), s.pixels().to_vec())
    }
    pub fn give(self, px: Vec<u8>) {
        unsafe { self.0.copy_from_nonoverlapping(px.as_ptr(), self.1.min(px.len())) };
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}
