//! Wallpaper desktopnya.
use crate::{
    gfx::{Error, Result},
    theme::{Color, rgb},
};
pub use crate::shared::wallpaper::*;

pub fn path() -> String {
    String::new()
}
/// Wallpaper di tiap monitor.
pub fn on_monitors() -> Result<Vec<Shown>> {
    Err(Error)
}
/// Memasang gambar; tanpa `monitor` berarti di semua layar sekaligus.
pub fn set(_monitor: Option<&str>, _path: &str) -> bool {
    false
}
/// Cara menempatkan gambarnya; 4 berarti memenuhi layar.
pub const FILL: i32 = 4;
pub fn position() -> i32 {
    FILL
}
pub fn set_position(_position: i32) {}
/// Desktopnya sedang mengganti wallpaper sendiri.
pub fn managed() -> bool {
    false
}
pub fn recent() -> Vec<String> {
    vec![]
}
pub fn set_recent(_all: &[String]) {}
/// Warna desktop bila tanpa gambar.
pub fn background() -> Color {
    rgb(0)
}
