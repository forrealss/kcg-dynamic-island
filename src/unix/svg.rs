//! Menggambar SVG menjadi piksel dengan resvg.
use super::icons;
pub use crate::shared::svg::*;
use crate::gfx::Picture;
use resvg::{tiny_skia, usvg};

/// Menggambar dokumen yang lebar dan tingginya sudah ditulis `px`.
pub fn draw(text: &str, px: u32) -> Result<Picture, String> {
    let tree = usvg::Tree::from_str(text, &usvg::Options::default(), &usvg::Resolvers::default()).map_err(|e| e.to_string())?;
    let mut to = tiny_skia::Pixmap::new(px, px).ok_or("ukurannya nol")?;
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut to.as_mut());
    let mut pixels = to.take();
    pixels.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
    Ok(icons::picture(px, px, pixels))
}
