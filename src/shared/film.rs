//! Kabar dari pemutar video dan suara.

/// Kabar untuk pemiliknya, beserta nomor yang diberikan saat membukanya.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Event {
    /// Ukuran dan lamanya sudah diketahui.
    Ready,
    Ended,
    Failed,
}

pub struct Told(pub u64, pub Event);
