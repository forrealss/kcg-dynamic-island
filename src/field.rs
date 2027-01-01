//! Isi kolom ketik: kursor, pilihan, dan penyuntingan. Posisi disimpan sebagai indeks byte.
use crate::geom::{Rect, rect};
use windows::{
    Win32::Graphics::DirectWrite::{DWRITE_HIT_TEST_METRICS, IDWriteTextLayout},
    core::BOOL,
};

const DOT: &str = "\u{25CF}";

#[derive(Default, Debug)]
pub struct Field {
    pub text: String,
    caret: usize,
    anchor: usize,
    /// Geseran isi supaya kursornya tetap terlihat.
    pub shift: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Go {
    Left,
    Right,
    WordLeft,
    WordRight,
    Home,
    End,
    Start,
    Finish,
}

impl Field {
    pub fn set(&mut self, text: &str) {
        self.text = text.to_owned();
        self.caret = self.text.len();
        self.anchor = self.caret;
        self.shift = 0.0;
    }
    /// Salinan untuk digambar saat isinya kata sandi: setiap huruf menjadi bulatan.
    pub fn masked(&self) -> Field {
        let at = |i: usize| self.text[..i].chars().count() * DOT.len();
        Field { text: DOT.repeat(self.text.chars().count()), caret: at(self.caret), anchor: at(self.anchor), shift: self.shift }
    }
    /// Memakai letak kursor dari salinannya.
    pub fn follow_mask(&mut self, m: &Field) {
        let at = |i: usize| self.text.char_indices().nth(i / DOT.len()).map_or(self.text.len(), |c| c.0);
        (self.caret, self.anchor, self.shift) = (at(m.caret), at(m.anchor), m.shift);
    }
    pub fn range(&self) -> (usize, usize) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }
    /// Kursor dan pangkal pilihannya.
    pub fn marks(&self) -> (usize, usize) {
        (self.caret, self.anchor)
    }
    /// Pilihan sebelum diklik kanan dipertahankan bila kliknya jatuh di dalamnya.
    pub fn keep(&mut self, (caret, anchor): (usize, usize)) {
        if caret != anchor && (caret.min(anchor)..=caret.max(anchor)).contains(&self.caret) {
            (self.caret, self.anchor) = (caret, anchor);
        }
    }
    pub fn chosen(&self) -> &str {
        let (a, b) = self.range();
        &self.text[a..b]
    }
    pub fn insert(&mut self, s: &str, most: usize) {
        let (a, b) = self.range();
        let room = most.saturating_sub(self.text.len() - (b - a));
        let mut end = s.len().min(room);
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        self.text.replace_range(a..b, &s[..end]);
        self.caret = a + end;
        self.anchor = self.caret;
    }
    /// Menghapus pilihan, atau satu langkah ke arah `go`.
    pub fn erase(&mut self, go: Go) {
        if self.caret == self.anchor {
            self.caret = self.step(go);
        }
        self.insert("", usize::MAX);
    }
    pub fn all(&mut self) {
        (self.anchor, self.caret) = (0, self.text.len());
    }
    pub fn go(&mut self, go: Go, extend: bool) {
        let (a, b) = self.range();
        self.caret = match go {
            Go::Left if a != b && !extend => a,
            Go::Right if a != b && !extend => b,
            _ => self.step(go),
        };
        if !extend {
            self.anchor = self.caret;
        }
    }
    fn step(&self, go: Go) -> usize {
        Field::stepped(&self.text, self.caret, go)
    }
    /// Letak kursor setelah melangkah dari `c`.
    pub fn stepped(t: &str, c: usize, go: Go) -> usize {
        let word = |ch: char| ch.is_alphanumeric();
        match go {
            Go::Left => t[..c].char_indices().next_back().map_or(0, |(i, _)| i),
            Go::Right => t[c..].chars().next().map_or(c, |ch| c + ch.len_utf8()),
            Go::WordLeft => {
                let head = t[..c].trim_end_matches(|ch| !word(ch));
                head.trim_end_matches(word).len()
            }
            Go::WordRight => {
                let tail = t[c..].trim_start_matches(word);
                t.len() - tail.trim_start_matches(|ch| !word(ch)).len()
            }
            Go::Home => t[..c].rfind('\n').map_or(0, |i| i + 1),
            Go::End => t[c..].find('\n').map_or(t.len(), |i| c + i),
            Go::Start => 0,
            Go::Finish => t.len(),
        }
    }

    fn wide(&self, byte: usize) -> u32 {
        self.text[..byte].encode_utf16().count() as u32
    }
    fn byte(&self, wide: u32) -> usize {
        let mut n = 0;
        for (i, ch) in self.text.char_indices() {
            if n >= wide {
                return i;
            }
            n += ch.len_utf16() as u32;
        }
        self.text.len()
    }

    /// Kotak kursor di dalam tata letak teksnya.
    pub fn caret_box(&self, l: &IDWriteTextLayout) -> Rect {
        let (mut x, mut y, mut m) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
        let _ = unsafe { l.HitTestTextPosition(self.wide(self.caret), false, &mut x, &mut y, &mut m) };
        rect(x, y, 1.5, if m.height > 0.0 { m.height } else { 19.0 })
    }
    pub fn selected(&self, l: &IDWriteTextLayout) -> Vec<Rect> {
        let (a, b) = self.range();
        if a == b {
            return vec![];
        }
        let (from, to) = (self.wide(a), self.wide(b));
        let mut all = vec![DWRITE_HIT_TEST_METRICS::default(); 64];
        let mut n = 0;
        match unsafe { l.HitTestTextRange(from, to - from, 0.0, 0.0, Some(&mut all), &mut n) } {
            Ok(()) => all[..n as usize].iter().map(|m| rect(m.left, m.top, m.width.max(3.0), m.height)).collect(),
            Err(_) => vec![],
        }
    }
    /// Menaruh kursor di titik yang ditekan, dihitung dari sudut tata letaknya.
    pub fn point(&mut self, l: &IDWriteTextLayout, x: f32, y: f32, extend: bool) {
        let (mut after, mut inside, mut m) = (BOOL(0), BOOL(0), DWRITE_HIT_TEST_METRICS::default());
        if unsafe { l.HitTestPoint(x, y, &mut after, &mut inside, &mut m) }.is_err() {
            return;
        }
        self.caret = self.byte(m.textPosition + if after.as_bool() { m.length } else { 0 });
        if !extend {
            self.anchor = self.caret;
        }
    }
    /// Kursor naik atau turun satu baris.
    pub fn vertical(&mut self, l: &IDWriteTextLayout, down: bool, extend: bool) {
        let c = self.caret_box(l);
        let y = if down { c.bottom() + c.h / 2.0 } else { c.y - c.h / 2.0 };
        if y < 0.0 {
            self.go(Go::Start, extend);
        } else {
            self.point(l, c.x, y, extend);
        }
    }
    /// Menggeser isinya secukupnya supaya kursornya terlihat.
    pub fn follow(&mut self, l: &IDWriteTextLayout, w: f32, h: f32, lines: bool) {
        let c = self.caret_box(l);
        let (at, size, room) = if lines { (c.y, c.h, h) } else { (c.x, 2.0, w) };
        if at < self.shift {
            self.shift = at;
        } else if at + size > self.shift + room {
            self.shift = at + size - room;
        }
        self.shift = self.shift.max(0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mengetik_menghapus_dan_memilih() {
        let mut f = Field::default();
        f.insert("rapat bésok", 99);
        f.erase(Go::Left);
        assert_eq!(f.text, "rapat béso");
        f.go(Go::WordLeft, true);
        assert_eq!(f.chosen(), "béso");
        f.insert("lusa", 99);
        assert_eq!(f.text, "rapat lusa");
        f.go(Go::Start, false);
        f.erase(Go::WordRight);
        assert_eq!(f.text, "lusa");
        f.all();
        f.erase(Go::Left);
        assert_eq!(f.text, "");
    }

    #[test]
    fn batas_panjang_tidak_memotong_huruf() {
        let mut f = Field::default();
        f.insert("ééé", 5);
        assert_eq!(f.text, "éé");
    }

    #[test]
    fn awal_dan_akhir_baris() {
        let mut f = Field::default();
        f.set("satu\ndua");
        f.go(Go::Home, false);
        assert_eq!(f.range().0, 5);
        f.go(Go::Left, false);
        f.go(Go::Home, false);
        assert_eq!(f.range().0, 0);
        f.go(Go::End, false);
        assert_eq!(f.range().0, 4);
    }
}

#[cfg(test)]
mod mask {
    use super::*;

    #[test]
    fn kata_sandi_hanya_berupa_bulatan() {
        let mut f = Field::default();
        f.set("rahasiaé1");
        f.go(Go::WordLeft, false);
        f.go(Go::Finish, false);
        f.go(Go::Left, true);
        let m = f.masked();
        assert_eq!((m.text.chars().count(), m.text.contains('r')), (9, false));
        assert_eq!(m.chosen(), DOT);
        // Letak kursornya kembali ke huruf yang sama, termasuk huruf yang lebih dari satu byte.
        let mut g = Field { text: f.text.clone(), ..Default::default() };
        g.follow_mask(&m);
        assert_eq!((g.chosen(), g.range()), ("1", f.range()));
    }
}
