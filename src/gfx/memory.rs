//! Bitmap di memori biasa, untuk Linux dan macOS.
use std::{cell::UnsafeCell, rc::Rc};

pub type Result<T> = std::result::Result<T, Error>;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error;
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("gambarnya tidak bisa dibuat")
    }
}
impl std::error::Error for Error {}
impl Error {
    /// Sebabnya, untuk ditampilkan.
    pub fn message(&self) -> String {
        self.to_string()
    }
}

/// Bitmap di memori yang dikirim ke layar.
pub struct Surface {
    pub w: i32,
    pub h: i32,
    // Selama digambar, isinya dipinjam `Gfx` dan dikembalikan oleh `end`; sama seperti bitmap GDI, jangan dibaca di antaranya.
    px: Rc<UnsafeCell<Vec<u8>>>,
}
impl Surface {
    pub fn new(w: i32, h: i32) -> Result<Surface> {
        if w <= 0 || h <= 0 || w.checked_mul(h).is_none_or(|n| n > 200_000_000) {
            return Err(Error);
        }
        Ok(Surface { w, h, px: Rc::new(UnsafeCell::new(vec![0; w as usize * h as usize * 4])) })
    }
    /// Isi pikselnya (BGRA), baris atas lebih dulu.
    pub fn pixels(&self) -> &[u8] {
        unsafe { &*self.px.get() }
    }
    pub fn pixels_mut(&mut self) -> &mut [u8] {
        unsafe { &mut *self.px.get() }
    }
}

/// Tempat mengembalikan pikselnya setelah selesai digambar.
pub(super) struct Target(Rc<UnsafeCell<Vec<u8>>>);
impl Target {
    pub fn take(s: &Surface) -> (Target, Vec<u8>) {
        (Target(s.px.clone()), unsafe { std::mem::take(&mut *s.px.get()) })
    }
    pub fn give(self, px: Vec<u8>) {
        unsafe { *self.0.get() = px };
    }
}
