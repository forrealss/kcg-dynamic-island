//! Gambar kecil sebuah jendela.
/// Lebar, tinggi, dan piksel BGRA; lebarnya paling banyak `most`. None bila jendelanya diperkecil atau tidak mengizinkan.
pub fn read(_window: isize, _most: i32) -> Option<(u32, u32, Vec<u8>)> {
    None
}
