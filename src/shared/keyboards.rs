//! Bahasa keyboard.

#[derive(Clone, PartialEq, Debug)]
pub struct Keyboard {
    pub layout: isize,
    pub name: String,
    /// Dua huruf, misalnya ID atau EN.
    pub short: String,
}
