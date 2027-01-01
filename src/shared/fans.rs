//! Hasil memasang pembaca kipas.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Setup {
    Done,
    Failed,
    /// Laptopnya tidak menyediakan putaran kipas, jadi tidak ada yang dipasang.
    NoFans,
    /// Pengguna tidak memberi izin administrator.
    Refused,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Service {
    Own,
    /// Dipasang oleh versi C#.
    Other,
}
