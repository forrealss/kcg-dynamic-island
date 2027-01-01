//! Teks panjang yang bisa digulir dan dipilih. Hanya baris yang terlihat yang ditata, jadi berkas besar tetap ringan.
use crate::{
    Field,
    field::Go,
    geom::{Rect, rect},
    gfx::{Gfx, Txt},
    theme::{Theme, WHITE},
    ui::BAR,
};
use std::{cell::RefCell, collections::HashMap, sync::OnceLock};
use windows::{
    Win32::Graphics::DirectWrite::*,
    core::{BOOL, HSTRING},
};

/// Jarak tulisannya dari tepi kiri, atas, kanan, dan bawah kolomnya. Yang di atas dan bawah tidak ikut bergulir.
pub const PAD: [f32; 4] = [22.0, 6.0, 14.0, 18.0];
/// Pinggir di kiri dan kanan tulisan, yang ikut bergulir ke samping.
const SIDE: f32 = 2.0;
/// Tebal bingkai kolomnya di layar berskala ini; hanya berwarna selama diketik atau dipilih.
pub fn edge(k: f32) -> f32 {
    (1.5 * k).round_ties_even() / k
}
/// Baris yang lebih panjang dari ini hanya ditata bagian yang terlihat saja.
const LONG: usize = 2000;

/// Huruf berjarak tetap yang terpasang.
pub fn mono() -> &'static HSTRING {
    static NAME: OnceLock<HSTRING> = OnceLock::new();
    NAME.get_or_init(|| {
        let has = |name: &HSTRING| unsafe {
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok()?;
            let (mut fonts, mut at, mut found) = (None, 0, BOOL(0));
            write.GetSystemFontCollection(&mut fonts, false).ok()?;
            fonts?.FindFamilyName(name, &mut at, &mut found).ok()?;
            Some(found.as_bool())
        };
        let wanted = HSTRING::from("Cascadia Mono");
        if has(&wanted) == Some(true) { wanted } else { HSTRING::from("Consolas") }
    })
}
pub fn whole() -> DWRITE_TEXT_RANGE {
    DWRITE_TEXT_RANGE { startPosition: 0, length: u32::MAX }
}

/// Banyaknya satuan UTF-16 sampai byte ini, dan sebaliknya.
pub fn wide_at(text: &str, byte: usize) -> u32 {
    text[..byte].encode_utf16().count() as u32
}
fn byte_at(text: &str, wide: u32) -> usize {
    let mut n = 0;
    text.char_indices().find(|(_, c)| {
        let here = n >= wide;
        n += c.len_utf16() as u32;
        here
    })
    .map_or(text.len(), |f| f.0)
}

/// Huruf pertamanya dibaca dari kanan, seperti Arab dan Ibrani.
pub fn from_right(text: &str) -> bool {
    text.chars().find(|c| c.is_alphabetic()).is_some_and(|c| matches!(c as u32, 0x590..=0x8FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF))
}

/// Teks yang sudah dihitung letak tiap barisnya; dibuat di thread latar.
pub struct Laid {
    text: String,
    prose: bool,
    /// Awal dan akhir tiap baris dalam byte, tanpa tanda baris barunya.
    lines: Vec<(usize, usize)>,
    /// Letak atas tiap baris, ditambah tinggi seluruhnya di akhir.
    tops: Vec<f32>,
    wide: f32,
    /// Lebar satu huruf berjarak tetap.
    letter: f32,
}

impl Laid {
    /// `room` lebar dan tinggi jendelanya, di layar berskala `k`; hanya prosa yang dibungkus.
    pub fn new(g: &Gfx, text: String, prose: bool, room: (f32, f32), k: f32) -> Laid {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let (mut lines, mut from) = (vec![], 0);
        for line in text.split('\n') {
            lines.push((from, from + line.len()));
            from += line.len() + 1;
        }
        let (tall, letter) = line(g, "x", prose, 1e6).map_or((18.0, 8.0), |l| (size_of(&l).1, size_of(&l).0));
        let pile = |w: f32| {
            let mut tops = Vec::with_capacity(lines.len() + 1);
            let mut y = 0.0;
            for (a, b) in &lines {
                tops.push(y);
                let part = &text[*a..*b];
                y += if prose && !part.is_empty() { line(g, part, prose, w).map_or(tall, |l| size_of(&l).1) } else { tall };
            }
            tops.push(y);
            tops
        };
        let (w, h) = (room.0 - 2.0 * edge(k) - PAD[0] - PAD[2] - 2.0 * SIDE, room.1 - 2.0 * edge(k) - PAD[1] - PAD[3]);
        let mut tops = pile(w);
        if prose && tops.last().is_some_and(|t| *t > h) {
            tops = pile(w - BAR);
        }
        let columns = |(a, b): &(usize, usize)| text[*a..*b].chars().map(|c| if c == '\t' { 4.0 } else { 1.0 }).sum::<f32>();
        let wide = if prose { 0.0 } else { lines.iter().map(columns).fold(0.0, f32::max) * letter + 2.0 * SIDE };
        Laid { text, prose, lines, tops, wide, letter }
    }
}

fn line(g: &Gfx, text: &str, prose: bool, room: f32) -> Option<IDWriteTextLayout> {
    let l = g.layout(text, &Txt { wrap: true, ..Txt::new(if prose { 15.0 } else { 13.0 }, WHITE).top() }, if prose { room } else { 1e6 }, 1e6).ok()?;
    unsafe {
        if prose && from_right(text) {
            let _ = l.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT);
        } else if !prose {
            let _ = l.SetFontFamilyName(mono(), whole());
        }
    }
    Some(l)
}
fn size_of(l: &IDWriteTextLayout) -> (f32, f32) {
    let mut m = DWRITE_TEXT_METRICS::default();
    let _ = unsafe { l.GetMetrics(&mut m) };
    (m.widthIncludingTrailingWhitespace, m.height)
}

pub struct TextView {
    laid: Laid,
    /// Pilihan pengguna: pangkal dan ujungnya, dalam byte.
    pick: (usize, usize),
    /// Baris yang terlihat, beserta byte awal bagian yang ditata.
    seen: RefCell<HashMap<usize, (usize, IDWriteTextLayout)>>,
}

impl TextView {
    pub fn new(laid: Laid) -> TextView {
        TextView { laid, pick: (0, 0), seen: Default::default() }
    }
    pub fn tall(&self) -> f32 {
        self.laid.tops.last().copied().unwrap_or(0.0)
    }
    /// Lebar isinya; 0 bila selalu muat.
    pub fn wide(&self) -> f32 {
        self.laid.wide
    }
    /// Jauhnya roda mouse menggulir sekali putar: tiga baris.
    pub fn stride(&self) -> f32 {
        3.0 * self.laid.tops.get(1).map_or(20.0, |t| if self.laid.prose { 15.0 * 1.33 } else { *t })
    }
    fn row_at(&self, y: f32) -> usize {
        self.laid.tops.partition_point(|t| *t <= y).saturating_sub(1).min(self.laid.lines.len() - 1)
    }
    /// Baris yang sangat panjang dipotong di sekitar bagian yang terlihat; letaknya dihitung dari lebar hurufnya.
    fn piece(&self, i: usize, shift: f32, room: f32) -> (usize, usize, f32) {
        let (a, b) = self.laid.lines[i];
        if self.laid.prose || b - a <= LONG {
            return (a, b, 0.0);
        }
        let first = ((shift / self.laid.letter) as usize).saturating_sub(8);
        let text = &self.laid.text[a..b];
        let from = text.char_indices().nth(first).map_or(text.len(), |c| c.0);
        let to = text[from..].char_indices().nth((room / self.laid.letter) as usize + 32).map_or(text.len(), |c| from + c.0);
        (a + from, a + to, first as f32 * self.laid.letter)
    }

    /// `r` daerah yang terlihat; `at` gulirannya ke bawah dan ke samping.
    pub fn paint(&self, g: &Gfx, th: &Theme, r: Rect, at: (f32, f32)) {
        let (first, last) = (self.row_at(at.0), self.row_at(at.0 + r.h));
        let (a, b) = (self.pick.0.min(self.pick.1), self.pick.0.max(self.pick.1));
        let mut seen = self.seen.borrow_mut();
        seen.retain(|i, _| (first..=last).contains(i));
        g.clip(r);
        for i in first..=last {
            let (from, to, lead) = self.piece(i, at.1, r.w);
            if seen.get(&i).is_none_or(|s| s.0 != from)
                && let Some(l) = line(g, &self.laid.text[from..to], self.laid.prose, r.w - SIDE * 2.0)
            {
                seen.insert(i, (from, l));
            }
            let Some((_, l)) = seen.get(&i) else { continue };
            let (x, y) = (r.x + SIDE + lead - at.1, r.y + self.laid.tops[i] - at.0);
            let (pa, pb) = (a.clamp(from, to), b.clamp(from, to));
            if pa < pb {
                let text = &self.laid.text[from..to];
                let (wa, wb) = (wide_at(text, pa - from), wide_at(text, pb - from));
                for s in boxes(l, wa, wb - wa) {
                    g.fill(s.moved(x, y), 0.0, th.accent.fade(0.4));
                }
            }
            g.draw(l, x, y, th.fg);
        }
        g.unclip();
    }

    /// Byte di titik ini, dihitung dari sudut daerah yang terlihat.
    fn byte(&self, (x, y): (f32, f32), at: (f32, f32)) -> usize {
        let i = self.row_at(y + at.0);
        let seen = self.seen.borrow();
        let Some((from, l)) = seen.get(&i) else { return self.laid.lines[i].0 };
        let lead = if *from == self.laid.lines[i].0 { 0.0 } else { self.laid.text[self.laid.lines[i].0..*from].chars().count() as f32 * self.laid.letter };
        let (mut after, mut inside, mut m) = (BOOL(0), BOOL(0), DWRITE_HIT_TEST_METRICS::default());
        let _ = unsafe { l.HitTestPoint(x - SIDE - lead + at.1, y + at.0 - self.laid.tops[i], &mut after, &mut inside, &mut m) };
        from + byte_at(&self.laid.text[*from..self.laid.lines[i].1], m.textPosition + if after.as_bool() { m.length } else { 0 })
    }
    pub fn press(&mut self, m: (f32, f32), at: (f32, f32), extend: bool) {
        let b = self.byte(m, at);
        self.pick = (if extend { self.pick.0 } else { b }, b);
    }
    pub fn word(&mut self, m: (f32, f32), at: (f32, f32)) {
        let (b, t) = (self.byte(m, at), &self.laid.text);
        let part = |c: char| c.is_alphanumeric() || c == '_';
        let from = t[..b].rfind(|c| !part(c)).map_or(0, |i| i + t[i..].chars().next().map_or(1, char::len_utf8));
        let to = t[b..].find(|c| !part(c)).map_or(t.len(), |i| b + i);
        self.pick = (from, to);
    }
    /// Ujung pilihannya digeser dengan keyboard; mengembalikan tepi atas dan bawah barisnya.
    pub fn stretch(&mut self, go: Go) -> Option<(f32, f32)> {
        self.pick.1 = Field::stepped(&self.laid.text, self.pick.1, go);
        self.edge()
    }
    /// Ujung pilihannya pindah sekian baris, di kolom yang sama.
    pub fn stretch_rows(&mut self, by: isize) -> Option<(f32, f32)> {
        let row = self.row_of(self.pick.1);
        let column = self.laid.text[self.laid.lines[row].0..self.pick.1].chars().count();
        self.pick.1 = match row.checked_add_signed(by) {
            None => 0,
            Some(i) if i >= self.laid.lines.len() => self.laid.text.len(),
            Some(i) => {
                let (a, b) = self.laid.lines[i];
                self.laid.text[a..b].char_indices().nth(column).map_or(b, |c| a + c.0)
            }
        };
        self.edge()
    }
    fn row_of(&self, byte: usize) -> usize {
        self.laid.lines.partition_point(|l| l.0 <= byte).saturating_sub(1)
    }
    fn edge(&self) -> Option<(f32, f32)> {
        let i = self.row_of(self.pick.1);
        Some((*self.laid.tops.get(i)?, *self.laid.tops.get(i + 1)?))
    }
    pub fn all(&mut self) {
        self.pick = (0, self.laid.text.len());
    }
    pub fn chosen(&self) -> &str {
        &self.laid.text[self.pick.0.min(self.pick.1)..self.pick.0.max(self.pick.1)]
    }
}

/// Kotak di belakang serentetan huruf; `length` dalam UTF-16.
pub fn boxes(l: &IDWriteTextLayout, from: u32, length: u32) -> Vec<Rect> {
    let (mut all, mut n) = (vec![DWRITE_HIT_TEST_METRICS::default(); 32], 0);
    for _ in 0..2 {
        if unsafe { l.HitTestTextRange(from, length, 0.0, 0.0, Some(&mut all), &mut n) }.is_ok() {
            break;
        }
        all.resize((n as usize).max(32), Default::default());
    }
    all[..(n as usize).min(all.len())].iter().map(|m| rect(m.left, m.top, m.width, m.height)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn baris_dihitung_dan_dipilih() {
        let g = Gfx::new().unwrap();
        let long = "kata ".repeat(200);
        let text = format!("satu dua\r\n\r\n{long}\nakhir é");
        let mut v = TextView::new(Laid::new(&g, text.clone(), true, (400.0, 900.0), 1.0));
        assert_eq!(v.laid.lines.len(), 4);
        assert!(v.laid.tops[3] - v.laid.tops[2] > 100.0, "prosa dibungkus");
        v.all();
        assert_eq!(v.chosen(), text.replace("\r\n", "\n"));
        let code = TextView::new(Laid::new(&g, text, false, (400.0, 900.0), 1.0));
        assert!((code.laid.tops[3] - code.laid.tops[2] - (code.laid.tops[1] - code.laid.tops[0])).abs() < 0.01 && code.wide() > 5000.0);
        assert_eq!((v.row_at(0.0), v.row_at(1e9)), (0, 3));
    }

    #[test]
    fn memilih_dengan_panah() {
        let g = Gfx::new().unwrap();
        let mut v = TextView::new(Laid::new(&g, "satu dua\ntiga\nempat lima".into(), false, (400.0, 900.0), 1.0));
        v.stretch(Go::Right);
        v.stretch(Go::WordRight);
        assert_eq!(v.chosen(), "satu ");
        let (top, bottom) = v.stretch_rows(1).unwrap();
        assert!(v.chosen() == "satu dua\ntiga" && top > 0.0 && bottom > top, "barisnya lebih pendek, jadi sampai ujungnya");
        v.stretch_rows(9);
        assert_eq!(v.chosen(), "satu dua\ntiga\nempat lima");
        v.stretch(Go::Home);
        assert_eq!(v.chosen(), "satu dua\ntiga\n");
        v.stretch_rows(-9);
        assert_eq!(v.chosen(), "");
    }

    #[test]
    fn kata_dan_arah_baca() {
        let g = Gfx::new().unwrap();
        let mut v = TextView::new(Laid::new(&g, "satu dua_tiga empat".into(), false, (400.0, 900.0), 1.0));
        v.seen.borrow_mut().insert(0, (0, line(&g, "satu dua_tiga empat", false, 400.0).unwrap()));
        v.word((SIDE + v.laid.letter * 7.5, 10.0), (0.0, 0.0));
        assert_eq!(v.chosen(), "dua_tiga");
        v.press((SIDE + 1.0, 10.0), (0.0, 0.0), false);
        v.press((SIDE + v.laid.letter * 4.0, 10.0), (0.0, 0.0), true);
        assert_eq!(v.chosen(), "satu");
        assert!(from_right("1. مدينة") && !from_right("Kota مدينة"));
    }

    #[test]
    fn baris_sangat_panjang_hanya_ditata_sebagian() {
        let g = Gfx::new().unwrap();
        let v = TextView::new(Laid::new(&g, "abcdefghij".repeat(5000), false, (400.0, 900.0), 1.0));
        let (a, b, lead) = v.piece(0, v.laid.letter * 1000.0, 400.0);
        assert_eq!((a, lead), (992, v.laid.letter * 992.0));
        assert!(b - a < 120);
    }
}
