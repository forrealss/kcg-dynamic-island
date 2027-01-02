//! Mic, kamera, dan panggilan. Di luar Windows belum dipantau, jadi tandanya dan setelannya tidak tampil.
pub use crate::shared::live::*;
use crate::news::Link;
use std::sync::mpsc::{Sender, channel};

pub const ABLE: bool = false;

#[allow(dead_code)]
pub enum Ask {
    Stop(Stop),
    Quit,
}
pub fn watch(_link: Link) -> Sender<Ask> {
    channel().0
}
