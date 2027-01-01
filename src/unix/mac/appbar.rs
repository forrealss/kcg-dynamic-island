//! Ruang di tepi layar untuk Dock dan bar atas.
use super::appwindows::Place;
use crate::win::window::{Handle, Monitor};

pub struct AppBar;
impl AppBar {
    pub fn new(_window: Handle) -> AppBar {
        AppBar
    }
    /// Memesan tepi atas atau bawah setebal `thick` piksel.
    pub fn reserve(&mut self, top: bool, m: &Monitor, thick: i32, _again: bool) -> Place {
        (m.left, if top { m.roof } else { m.top + m.h - thick }, m.w, thick)
    }
    pub fn forget(&mut self) {}
    pub fn release(&mut self) {}
}
