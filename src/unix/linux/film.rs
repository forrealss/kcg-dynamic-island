//! Memutar video dan suara di pratinjau.
use crate::{
    gfx::{Error, Result},
    news::Link,
    win::window::Handle,
};
pub use crate::shared::film::*;

pub struct Film;
impl Film {
    /// Langsung diputar. `parent` jendela yang memuat gambarnya; None untuk suara saja.
    pub fn open(_path: &str, _parent: Option<Handle>, _link: Link, _owner: &'static str, _serial: u64) -> Result<Film> {
        Err(Error)
    }
    pub fn play(&self, _on: bool) {}
    /// Detik.
    pub fn at(&self) -> f64 {
        0.0
    }
    pub fn seek(&self, _to: f64) {}
    /// Lamanya dalam detik; None selama belum diketahui.
    pub fn length(&self) -> Option<f64> {
        None
    }
    pub fn video_size(&self) -> Option<(u32, u32)> {
        None
    }
    /// Letak gambarnya di dalam jendela induknya, dalam piksel.
    pub fn place(&self, _area: (i32, i32, i32, i32)) {}
}
