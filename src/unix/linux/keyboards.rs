//! Susunan papan ketik yang terpasang.
pub use crate::shared::keyboards::*;

pub fn count() -> usize {
    0
}
pub fn all() -> Vec<Keyboard> {
    vec![]
}
pub fn current(_window: isize) -> Option<Keyboard> {
    None
}
pub fn choose(_window: isize, _layout: isize) {}
