//! Membaca gambar kamera hanya di memori. Kamera menyala selama `Camera` hidup.
use crate::news::{Link, News};
pub use crate::shared::camera::*;
use std::sync::{Arc, atomic::AtomicBool};

pub struct Camera {
    /// Gambar terakhir belum sempat dipakai, jadi yang baru dilewati.
    pub pending: Arc<AtomicBool>,
}
impl Camera {
    pub fn start(link: Link) -> Camera {
        link.send(News::Part("warna", Box::new(Seen::State(State::NoCamera))));
        Camera { pending: Arc::default() }
    }
}
