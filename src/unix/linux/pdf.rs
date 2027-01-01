//! Halaman PDF untuk pratinjau.
use crate::gfx::{Error, Picture, Result};

pub struct Pdf;
impl Pdf {
    /// Galat bila berkasnya rusak atau dikunci kata sandi.
    pub fn open(_path: &str) -> Result<Pdf> {
        Err(Error)
    }
    pub fn count(&self) -> usize {
        0
    }
    /// Perbandingan tinggi terhadap lebar.
    pub fn ratio(&self, _i: usize) -> f32 {
        1.0
    }
    pub fn render(&self, _i: usize, _width: u32) -> Result<Picture> {
        Err(Error)
    }
}
