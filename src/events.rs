//! Masukan dari jendela dan sistem, dengan bentuk yang sama di Windows, Linux, dan macOS.
//! Semuanya hanya dicatat di antrean; yang mengolahnya lingkaran utama, jadi keadaan aplikasi tidak pernah diubah dari dua tempat.
use std::{cell::RefCell, collections::VecDeque};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Input {
    Move(i32, i32),
    Leave,
    Down(i32, i32),
    Up(i32, i32),
    /// Klik kanan di notch.
    Right(i32, i32),
    /// Putaran roda, 1 untuk satu langkah ke atas.
    Wheel(f32),
    Key(u16),
    Char(u16),
    Blur,
    Display,
    /// Tema, wallpaper, atau setelan Windows lain berubah.
    Look,
    /// Jendela lain menjadi aktif.
    Foreground(isize),
    /// Kabar dari shell tentang jendela aplikasi: kejadiannya dan jendelanya.
    Shell(u32, isize),
    /// Explorer dimulai ulang; ikon dan tempat yang dipesan di tepi layar hilang.
    Explorer,
    /// Caps Lock baru saja ditekan.
    Caps,
    /// Tombol lain di aplikasi mana pun, dan apakah sedang ditekan; hanya datang bila diminta lewat `hear_keys`.
    Raw(u16, bool),
    /// Pintasan global bernomor ini ditekan.
    Hotkey(i32),
    /// Dari jendela Pengaturan.
    Pane(Pane),
    /// Dari jendela `Layer` dengan nomor ini.
    Layer(isize, Pane),
    News,
    Tray(u32),
    Show,
    Quit,
}

/// Masukan untuk jendela biasa.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pane {
    Move(i32, i32),
    Leave,
    Down(i32, i32),
    Up(i32, i32),
    Double(i32, i32),
    Right(i32, i32),
    Middle(i32, i32),
    Wheel(f32),
    Key(u16),
    Char(u16),
    Paint,
    Blur,
    Close,
    /// Tempat yang dipesan di tepi layar perlu dihitung ulang.
    Moved,
}

thread_local! {
    static QUEUE: RefCell<VecDeque<Input>> = const { RefCell::new(VecDeque::new()) };
}

pub fn next() -> Option<Input> {
    QUEUE.with_borrow_mut(|q| q.pop_front())
}
pub fn push(i: Input) {
    QUEUE.with_borrow_mut(|q| {
        // Gerakan mouse yang beruntun cukup diwakili yang terakhir.
        let same = matches!((i, q.back()), (Input::Layer(a, Pane::Move(..)), Some(Input::Layer(b, Pane::Move(..)))) if a == *b) || matches!((i, q.back()), (Input::Move(..), Some(Input::Move(..))) | (Input::Pane(Pane::Move(..)), Some(Input::Pane(Pane::Move(..)))) | (Input::Pane(Pane::Paint), Some(Input::Pane(Pane::Paint))));
        if let (true, Some(last)) = (same, q.back_mut()) {
            *last = i;
            return;
        }
        q.push_back(i);
    });
}

/// Letak ikon tiap jendela di Dock (kiri, atas, kanan, bawah), tujuan animasi saat jendelanya diperkecil. Dibaca langsung saat Windows bertanya.
pub static ICONS: std::sync::Mutex<Vec<(isize, [i32; 4])>> = std::sync::Mutex::new(vec![]);

/// Kejadian shell yang dipakai: lihat `Input::Shell`.
pub mod shell_event {
    pub const MINIMIZE: u32 = 5;
    pub const FLASH: u32 = 0x8006;
    pub const KNOWN: [u32; 9] = [1, 2, 4, 5, 6, 13, 16, 0x8004, 0x8006];
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Monitor {
    /// Nama perangkatnya, misalnya \\.\DISPLAY1.
    pub device: String,
    pub primary: bool,
    pub left: i32,
    pub top: i32,
    pub w: i32,
    pub h: i32,
    /// Area tanpa taskbar: kiri, atas, kanan, bawah.
    pub work: (i32, i32, i32, i32),
    pub dpi: f32,
    pub hz: u32,
    /// Tepi teratas yang boleh dipakai notch dan bar; lebih rendah dari `top` bila desktopnya punya panel sendiri di atas.
    pub roof: i32,
}

/// Bentuk kursor mouse.
#[derive(Clone, Copy, PartialEq)]
pub enum Shape {
    Arrow,
    Hand,
    No,
    Text,
    Sideways,
    UpDown,
}
/// Dua jendela (kiri, atas, kanan, bawah) yang bersama-sama memenuhi lebar area kerjanya.
pub fn side_by_side(a: [i32; 4], b: [i32; 4], (l, t, r, bottom): (i32, i32, i32, i32)) -> bool {
    let (w, h) = ((r - l) as f32, (bottom - t) as f32);
    let side = |x: [i32; 4]| (x[1] - t).abs() <= 16 && (x[3] - x[1]) as f32 >= h * 0.45 && (0.18..=0.82).contains(&((x[2] - x[0]) as f32 / w));
    side(a) && side(b) && (a[0] - l).abs() <= 16 && (b[2] - r).abs() <= 16 && (a[2] - b[0]).abs() <= 24
}

#[cfg(test)]
mod tests {
    use super::side_by_side;

    #[test]
    fn dua_jendela_berbagi_layar() {
        let work = (0, 0, 1920, 1032);
        assert!(side_by_side([0, 0, 960, 1032], [960, 0, 1920, 1032], work));
        assert!(side_by_side([0, 0, 1280, 1032], [1287, 0, 1920, 1032], work));
        assert!(!side_by_side([0, 0, 1920, 1032], [960, 0, 1920, 1032], work), "satu jendela maksimal");
        assert!(!side_by_side([100, 200, 900, 800], [960, 0, 1920, 1032], work), "jendela biasa");
    }
}
