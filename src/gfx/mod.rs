//! Menggambar. Di Windows memakai Direct2D dan DirectWrite; di tempat lain mesinnya sendiri, dengan perintah yang sama.
use crate::{
    geom::{Rect, rect},
    theme::Color,
};
use std::{cell::RefCell, collections::HashMap, sync::Arc};

#[cfg(windows)]
mod dib;
#[cfg(all(windows, not(feature = "lunak")))]
mod direct;
#[cfg(not(windows))]
mod memory;
#[cfg(any(not(windows), feature = "lunak"))]
mod soft;
#[cfg(any(not(windows), feature = "lunak"))]
mod words;
#[cfg(windows)]
pub use dib::Surface;
#[cfg(all(windows, not(feature = "lunak")))]
pub use direct::*;
#[cfg(any(not(windows), feature = "lunak"))]
pub use {soft::*, words::Layout};

/// Logo KCG Notch: huruf K dari enam ubin aplikasi, sebagai kolom dan baris di kisi tiga kali tiga. Sama dengan versi C#.
pub const LOGO: [(usize, usize); 6] = [(0, 0), (0, 1), (0, 2), (1, 1), (2, 0), (2, 2)];

/// Gaya untuk sebagian huruf di dalam teks yang sudah ditata.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    Weight(u16),
    Italic,
    Underline,
    Size(f32),
    Face(Face),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Tinggi baris: bawaan hurufnya, tetap sekian (hurufnya ikut bergeser), atau paling sedikit sekian (sisanya kosong di bawah).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Line {
    Natural,
    Block(f32),
    Least(f32),
}
/// Jenis huruf: untuk layar besar seperti notch, untuk tulisan kecil seperti di jendela pengaturan, Segoe UI biasa, tulisan tangan, dan kode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    Display,
    Text,
    Classic,
    Script,
    /// Berjarak tetap, untuk kode.
    Mono,
}
/// Letak garis dasar dan tinggi baris Segoe UI, sebagai kelipatan ukuran hurufnya.
const RISE: f32 = 1.079;
const TALL: f32 = 1.33;

/// Gaya teks.
#[derive(Clone, Copy, Debug)]
pub struct Txt {
    pub size: f32,
    pub weight: u16,
    pub color: Color,
    pub align: Align,
    pub wrap: bool,
    pub icon: bool,
    /// Ditulis mulai dari atas kotaknya, bukan di tengah.
    pub top: bool,
    /// Semua angka sama lebar, supaya jam dan hitungan tidak bergeser-geser.
    #[cfg_attr(any(not(windows), feature = "lunak"), allow(dead_code))] // huruf bawaannya memang selalu berangka sama lebar
    pub digits: bool,
    /// Diratakan per baris di dalam kotaknya, bukan kotaknya yang digeser; letak mendatarnya tidak dibulatkan ke piksel.
    pub flush: bool,
    /// Ditulis dari kanan ke kiri, tetapi tetap menempel di sisi yang sama.
    pub back: bool,
    pub face: Face,
    pub line: Line,
}

impl Txt {
    pub const fn new(size: f32, color: Color) -> Txt {
        Txt { size, weight: 400, color, align: Align::Left, wrap: false, icon: false, top: false, digits: false, flush: false, back: false, face: Face::Display, line: Line::Natural }
    }
    pub fn bold(self) -> Txt {
        Txt { weight: 600, ..self }
    }
    pub fn center(self) -> Txt {
        Txt { align: Align::Center, ..self }
    }
    pub fn right(self) -> Txt {
        Txt { align: Align::Right, ..self }
    }
    pub fn wrap(self) -> Txt {
        Txt { wrap: true, ..self }
    }
    pub fn top(self) -> Txt {
        Txt { top: true, ..self }
    }
    pub fn digits(self) -> Txt {
        Txt { digits: true, ..self }
    }
    /// Angka besar seperti jam di Beranda: sama lebar, setengah tebal, dengan tinggi baris sendiri.
    pub fn clock(size: f32, line: f32, color: Color) -> Txt {
        Txt { weight: 600, digits: true, line: Line::Block(line), ..Txt::new(size, color) }
    }
    pub fn line(self, line: Line) -> Txt {
        Txt { line, ..self }
    }
    pub fn flush(self) -> Txt {
        Txt { flush: true, ..self }
    }
    /// Arah bacanya menurut isinya, untuk tulisan milik pengguna seperti judul lagu dan catatan.
    pub fn own(self, text: &str) -> Txt {
        Txt { back: crate::core::chat::from_right(text), ..self }
    }
    /// Tinggi satu barisnya.
    pub fn tall(&self) -> f32 {
        match self.line {
            Line::Block(tall) => tall,
            _ if self.icon => self.size,
            Line::Least(tall) => tall.max(self.size * TALL),
            Line::Natural => self.size * TALL,
        }
    }
    /// Memakai Segoe UI Variable Text, huruf isi jendela biasa.
    pub const fn small(self) -> Txt {
        Txt { face: Face::Text, ..self }
    }
    pub fn icon(size: f32, color: Color) -> Txt {
        Txt { icon: true, align: Align::Center, ..Txt::new(size, color) }
    }
}

/// Gambar BGRA (alpha dikalikan) yang siap dilukis.
pub struct Picture {
    pub w: u32,
    pub h: u32,
    pub pixels: Vec<u8>,
    pub id: u64,
}

/// Tampilan latar notch.
pub struct Skin<'a> {
    pub floating: bool,
    /// Tinggi saat tertutup, yang menentukan lengkung gaya melayang.
    pub closed: f32,
    pub top: Color,
    pub bottom: Color,
    pub glow: Option<Color>,
    pub grain: i32,
    /// Wallpaper yang diburamkan dan letaknya terhadap notch.
    pub glass: Option<(&'a Picture, Rect)>,
}


impl Gfx {
    /// Dibulatkan ke piksel terdekat bila jendelanya memakai pembulatan.
    pub fn snap(&self, v: f32) -> f32 {
        match self.grid.get() {
            0.0 => v,
            k => (v * k).round_ties_even() / k,
        }
    }
    /// Kotak sebesar ini di tengah `r`, dengan letak yang dibulatkan bila perlu.
    pub fn middle(&self, r: Rect, w: f32, h: f32) -> Rect {
        rect(r.x + self.snap((r.w - self.snap(w)) / 2.0), r.y + self.snap((r.h - self.snap(h)) / 2.0), w, h)
    }
    /// Kotak berbingkai tipis seperti `Border` di versi C#: latarnya hanya di dalam bingkainya, jadi bingkai yang tembus pandang
    /// memperlihatkan yang ada di belakang kotaknya.
    pub fn framed(&self, r: Rect, radius: f32, back: Color, edge: Color) {
        self.frame(r.inset(0.5, 0.5), radius, edge, 1.0);
        self.fill(r.inset(1.0, 1.0), radius - 0.5, back);
    }
    /// Gambar ini, atau salinannya yang sudah dikecilkan dengan merata-ratakan pikselnya bila `r`, tempat seluruh gambarnya, jauh lebih kecil.
    /// Tanpa itu garis-garis kecil di gambarnya bergerigi.
    pub fn shrunk(&self, pic: &Arc<Picture>, r: Rect) -> Arc<Picture> {
        // Ukurannya bertingkat, supaya tidak dibuat ulang terus selama kotaknya membesar atau mengecil.
        let w = ((r.w * self.base().0 / 16.0).ceil() as u32 * 16).max(16);
        if w * 5 >= pic.w * 4 {
            return pic.clone();
        }
        let mut all = self.aids.shrunk.borrow_mut();
        if let Some(p) = all.iter().find(|p| p.0 == pic.id && p.1.w == w) {
            return p.1.clone();
        }
        let h = (w * pic.h / pic.w).max(1);
        let pixels = crate::core::pixels::shrink(&pic.pixels, (pic.w, pic.h), (w, h));
        let made = Arc::new(Picture { w, h, pixels, id: pic.id ^ (w as u64) << 40 ^ 0x51 });
        all.truncate(23);
        all.insert(0, (pic.id, made.clone()));
        made
    }
    /// Bayangan hitam di bawah kotak bersudut bulat ini, seperti `DropShadowEffect` versi C# dengan `BlurRadius` sebesar `blur`.
    pub fn shadow(&self, r: Rect, radius: f32, blur: f32, share: f32) {
        let key = [r.w, r.h, radius, blur].map(|v| (v * 10.0).round() as u32);
        let mut all = self.aids.shadows.borrow_mut();
        let pic = all.entry(key).or_insert_with(|| {
            let (w, h, pixels) = crate::core::pixels::soft_box((r.w, r.h), radius, blur);
            Picture { w, h, pixels, id: key.iter().fold(0x5AD0, |id, v| id << 12 ^ id >> 50 ^ *v as u64) }
        });
        let before = self.alpha.replace(self.alpha.get() * share);
        self.picture(pic, rect(r.x - blur, r.y - blur, pic.w as f32, pic.h as f32), 0.0);
        self.alpha.set(before);
    }

    /// Kotak yang lebarnya dibulatkan bisa sedikit lebih sempit dari tulisannya; itu belum alasan untuk memotongnya.
    fn spare(&self, t: &Txt) -> f32 {
        if self.grid.get() > 0.0 && !t.wrap && !t.flush { 0.5 / self.grid.get() } else { 0.0 }
    }
    /// Tempat melukis tulisannya. Di jendela yang membulatkan tata letak, ukuran tulisannya dibulatkan dulu, lalu letaknya, seperti di WPF.
    fn nudge(&self, [left, top, wide, tall]: [f32; 4], r: Rect, t: &Txt) -> (f32, f32) {
        if self.grid.get() == 0.0 {
            return (r.x, r.y);
        }
        let y = self.snap(r.y) + if t.top { 0.0 } else { self.snap((r.h - self.snap(tall)) / 2.0) };
        let x = match t.align {
            Align::Center if !t.wrap && !t.flush => self.snap(r.x) + self.snap((r.w - self.snap(wide)) / 2.0) - left,
            Align::Right if !t.wrap && !t.flush => self.snap(r.right()) - self.snap(wide) - left,
            _ => self.snap(r.x),
        };
        (x, y - top)
    }
    /// Teks beberapa baris. Bila masih ada lanjutannya, baris terakhir yang muat diisi sampai ke tepinya lalu diakhiri elipsis, tidak berhenti
    /// di batas kata.
    pub fn paragraph(&self, text: &str, r: Rect, t: Txt) {
        let t = Txt { wrap: true, ..t };
        let Ok(l) = self.layout(text, &t, r.w, r.h) else { return };
        let rows = l.rows();
        let shown = rows_in(&rows, r.h);
        if shown == rows.len() {
            let (x, y) = self.nudge(l.frame(), r, &t);
            return self.draw(&l, x, y, t.color);
        }
        let (high, last) = (rows[..shown - 1].iter().map(|m| m.1).sum::<f32>(), rows[shown - 1].1);
        let (head, rest) = text.split_at(if shown > 1 { rows[shown - 2].0 } else { 0 });
        let y = self.snap(r.y) + if t.top { 0.0 } else { self.snap((r.h - self.snap(high + last)) / 2.0) };
        let (t, x) = (Txt { top: true, ..t }, self.snap(r.x));
        if let Ok(l) = self.layout(head.trim_end(), &t, r.w, high) {
            self.draw(&l, x, y, t.color);
        }
        if let Ok(l) = self.layout(rest.lines().next().unwrap_or_default(), &Txt { wrap: false, ..t }, r.w, last) {
            self.draw(&l, x, y + high, t.color);
        }
    }
    /// Tinggi baris-baris yang utuh di kotak setinggi `most`.
    pub fn rows_tall(&self, text: &str, t: Txt, w: f32, most: f32) -> f32 {
        self.layout(text, &Txt { wrap: true, ..t }, w, most).map_or(0.0, |l| {
            let rows = l.rows();
            rows[..rows_in(&rows, most)].iter().map(|m| m.1).sum()
        })
    }
    /// Lebar batang gulir daftar ini sekarang; 0 bila isinya muat.
    pub fn bar(&self, id: crate::ScrollId) -> f32 {
        if self.long.borrow().contains(&id) { crate::ui::BAR } else { 0.0 }
    }
}

/// Gambar bantu yang dipakai berkali-kali.
#[derive(Default)]
struct Aids {
    /// Bayangan yang sudah dibuat, menurut ukuran kotak, lengkung, dan pudarnya.
    shadows: RefCell<HashMap<[u32; 4], Picture>>,
    /// Gambar yang sudah dikecilkan, beserta nomor gambar aslinya.
    shrunk: RefCell<Vec<(u64, Arc<Picture>)>>,
}

/// Jumlah baris yang utuh di tempat setinggi `most`, paling sedikit satu.
fn rows_in(rows: &[(usize, f32)], most: f32) -> usize {
    let mut room = most + 0.1;
    let fit = rows.iter().take_while(|m| {
        room -= m.1;
        room >= 0.0
    });
    fit.count().clamp(rows.len().min(1), rows.len())
}
