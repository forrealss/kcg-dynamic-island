//! Permintaan ke pengatur volume.

pub enum Ask {
    Level(f32),
    Mute(bool),
    /// Satu langkah naik atau turun, seperti tombol di keyboard.
    Step(bool),
    Toggle,
    Device,
    Changed,
}
