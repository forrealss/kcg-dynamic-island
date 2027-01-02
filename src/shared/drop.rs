//! Kabar tentang berkas yang diseret ke jendela KCG Notch.

/// Kabar selama ada berkas yang diseret di atas jendelanya.
pub enum Dragged {
    Over,
    Left,
    Dropped(Vec<String>),
}

/// Kabar untuk jendela yang peduli letak mouse-nya, misalnya Dock: nomor jendelanya, lalu titiknya di layar.
pub enum Placed {
    At(isize, i32, i32),
    Left(isize),
    Files(isize, i32, i32, Vec<String>),
}
