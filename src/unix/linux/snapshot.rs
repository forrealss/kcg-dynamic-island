//! Gambar kecil sebuah jendela, dari salinan yang sudah dimiliki desktopnya sehingga aplikasinya tidak terganggu.
use super::{
    window::{bounds, minimized},
    x11::{Server, side},
};
use std::{collections::HashMap, sync::OnceLock};
use x11rb::{
    connection::Connection as _,
    protocol::{
        composite::ConnectionExt as _,
        render::{ConnectionExt as _, CreatePictureAux, PictOp, Transform},
        xproto::{ConnectionExt as _, ImageFormat},
    },
};

/// Lebar, tinggi, dan piksel BGRA; lebarnya paling banyak `most`. None bila jendelanya diperkecil atau tidak mengizinkan.
pub fn read(window: isize, most: i32) -> Option<(u32, u32, Vec<u8>)> {
    let (x, w) = (side()?, window as u32);
    if most < 1 || window <= 0 || minimized(x, w) {
        return None;
    }
    let (b, top, formats) = (bounds(x, w)?, outermost(x, w)?, formats(x)?);
    let (outer, seen) = (x.place(top)?, (b[2] - b[0], b[3] - b[1]));
    if seen.0 < 40 || seen.1 < 40 {
        return None;
    }
    let kind = *formats.each.get(&x.conn.get_window_attributes(top).ok()?.reply().ok()?.visual)?;
    let mut made = Made { x, pixmaps: vec![], pictures: vec![] };
    let copy = x.conn.generate_id().ok()?;
    // Hanya jendela yang digabungkan desktopnya yang punya salinan sendiri.
    x.conn.composite_name_window_pixmap(top, copy).ok()?.check().ok()?;
    made.pixmaps.push(copy);
    let (to, mut from, mut at, mut size) = (small(seen, most), made.picture(copy, kind)?, (b[0] - outer.0, b[1] - outer.1), seen);
    // Diperkecil setengah demi setengah, supaya garis tipis dan tulisannya tidak hilang.
    while size != to {
        let next = (step(size.0, to.0), step(size.1, to.1));
        let canvas = x.conn.generate_id().ok()?;
        x.conn.create_pixmap(32, canvas, x.root, next.0 as u16, next.1 as u16).ok()?;
        made.pixmaps.push(canvas);
        let onto = made.picture(canvas, formats.clear)?;
        let share = |a: i32, b: i32| (f64::from(a) / f64::from(b) * 65536.0) as i32;
        let turn = Transform { matrix11: share(size.0, next.0), matrix13: at.0 << 16, matrix22: share(size.1, next.1), matrix23: at.1 << 16, matrix33: 1 << 16, ..Default::default() };
        x.conn.render_set_picture_transform(from, turn).ok()?;
        x.conn.render_set_picture_filter(from, b"bilinear", &[]).ok()?;
        x.conn.render_composite(PictOp::SRC, from, x11rb::NONE, onto, 0, 0, 0, 0, 0, 0, next.0 as u16, next.1 as u16).ok()?;
        (from, at, size) = (onto, (0, 0), next);
    }
    let got = x.conn.get_image(ImageFormat::Z_PIXMAP, *made.pixmaps.last()?, 0, 0, to.0 as u16, to.1 as u16, !0).ok()?.reply().ok()?;
    let px = got.data;
    // Isi yang dilindungi datang hitam seluruhnya.
    let black = px.chunks_exact(4).all(|p| p[0] | p[1] | p[2] == 0);
    (!black && px.len() == (to.0 * to.1 * 4) as usize).then_some((to.0 as u32, to.1 as u32, px))
}
/// Ukuran gambarnya: lebar paling banyak `most`, dan tidak terlalu jangkung. Selalu lebih kecil sedikitnya satu piksel dari aslinya,
/// karena yang dibaca salinannya, bukan jendelanya.
fn small((w, h): (i32, i32), most: i32) -> (i32, i32) {
    let (w1, h1, most) = (f64::from(w), f64::from(h), f64::from(most));
    let k = (most / w1).min(1.5 * most / h1).min((w1 - 1.0) / w1);
    (((w1 * k).round() as i32).max(1), ((h1 * k).round() as i32).max(1))
}
fn step(now: i32, to: i32) -> i32 {
    if now > to * 2 { (now + 1) / 2 } else { to }
}
/// Jendela terluar yang memuat jendela ini: bingkai dari pengelola jendela, atau jendela itu sendiri.
fn outermost(x: &Server, window: u32) -> Option<u32> {
    let mut at = window;
    for _ in 0..16 {
        let parent = x.conn.query_tree(at).ok()?.reply().ok()?.parent;
        if parent == x.root || parent == 0 {
            return Some(at);
        }
        at = parent;
    }
    None
}

struct Formats {
    /// Berkepekatan, dengan urutan biru, hijau, merah.
    clear: u32,
    /// Milik tiap jenis jendela.
    each: HashMap<u32, u32>,
}
fn formats(x: &Server) -> Option<&'static Formats> {
    static ALL: OnceLock<Option<Formats>> = OnceLock::new();
    let read = || {
        // Versinya harus disepakati dulu di tiap sambungan.
        x.conn.composite_query_version(0, 4).ok()?.reply().ok()?;
        x.conn.render_query_version(0, 11).ok()?.reply().ok()?;
        let all = x.conn.render_query_pict_formats().ok()?.reply().ok()?;
        let clear = all.formats.iter().find(|f| f.depth == 32 && (f.direct.alpha_shift, f.direct.red_shift, f.direct.blue_shift) == (24, 16, 0) && f.direct.alpha_mask == 0xFF)?.id;
        Some(Formats { clear, each: all.screens.iter().flat_map(|s| &s.depths).flat_map(|d| &d.visuals).map(|v| (v.visual, v.format)).collect() })
    };
    ALL.get_or_init(read).as_ref()
}

/// Membuang semua yang dibuat di server, juga bila berhenti di tengah jalan.
struct Made<'a> {
    x: &'a Server,
    pixmaps: Vec<u32>,
    pictures: Vec<u32>,
}
impl Made<'_> {
    fn picture(&mut self, of: u32, format: u32) -> Option<u32> {
        let id = self.x.conn.generate_id().ok()?;
        self.x.conn.render_create_picture(id, of, format, &CreatePictureAux::new()).ok()?;
        self.pictures.push(id);
        Some(id)
    }
}
impl Drop for Made<'_> {
    fn drop(&mut self) {
        self.pictures.iter().for_each(|p| drop(self.x.conn.render_free_picture(*p)));
        self.pixmaps.iter().for_each(|p| drop(self.x.conn.free_pixmap(*p)));
        let _ = self.x.conn.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ukuran_dan_langkah_pengecilannya() {
        assert_eq!([small((1920, 1080), 384), small((400, 4000), 384), small((100, 80), 384)], [(384, 216), (58, 576), (99, 79)]);
        let (mut w, mut steps) = (1920, vec![]);
        while w != 384 {
            w = step(w, 384);
            steps.push(w);
        }
        assert_eq!(steps, [960, 480, 384]);
    }
}
