//! Tampilan yang digambar ulang dari keadaan aplikasi. Setiap yang bisa diklik dicatat bersama perintahnya.
use crate::{
    Act, Field, FieldId, ScrollId,
    geom::{Rect, rect},
    gfx::{Face, Gfx, Txt},
    theme::*,
};
use std::collections::HashMap;

#[derive(Clone)]
pub struct Hit {
    pub area: Rect,
    pub act: Act,
}
pub struct Scrolled {
    pub area: Rect,
    pub id: ScrollId,
    pub most: f32,
    /// Panjang pegangan batang gulirnya.
    pub bar: f32,
}
/// Lebar batang gulir, yang memakan tempat di kanan isinya.
pub const BAR: f32 = 6.0;

/// Kolom ketik yang digambar: letaknya, apakah berbaris banyak, ukuran huruf, dan jarak tepinya.
#[derive(Clone, Copy)]
pub struct Drawn {
    pub id: FieldId,
    pub area: Rect,
    pub lines: bool,
    pub size: f32,
    pub pad: f32,
    /// Jarak tepi atas dan bawah untuk kolom berbaris banyak.
    pub rise: f32,
    /// Ruang tambahan di kanan, untuk tombol di dalam kolomnya.
    pub tail: f32,
    pub face: Face,
}

impl Drawn {
    /// Daerah tulisannya.
    pub fn room(&self) -> Rect {
        let mut r = self.area.inset(self.pad, if self.lines { self.rise } else { 0.0 });
        r.cut_right(self.tail);
        r
    }
}

pub struct Ui<'a> {
    pub g: &'a Gfx,
    pub th: Theme,
    /// Posisi mouse dalam satuan yang sama dengan yang digambar.
    pub mouse: Option<(f32, f32)>,
    pub pressed: Option<Act>,
    pub scrolls: &'a HashMap<ScrollId, f32>,
    pub hits: Vec<Hit>,
    pub scrolled: Vec<Scrolled>,
    /// Daerah yang punya menu klik kanan.
    pub rights: Vec<Hit>,
    pub fields: Vec<Drawn>,
    /// Petunjuk untuk yang sedang ditunjuk mouse: daerahnya, teksnya, dan berapa lama mouse harus diam.
    pub tip: Option<(Rect, String, f64)>,
    clip: Option<Rect>,
}

impl<'a> Ui<'a> {
    pub fn new(g: &'a Gfx, th: Theme, mouse: Option<(f32, f32)>, pressed: Option<Act>, scrolls: &'a HashMap<ScrollId, f32>) -> Ui<'a> {
        Ui { g, th, mouse, pressed, scrolls, hits: vec![], scrolled: vec![], rights: vec![], fields: vec![], tip: None, clip: None }
    }

    /// Untuk jendela yang letak isinya dibulatkan ke piksel di layar berskala ini; lihat `Gfx::grid`.
    pub fn rounded(self, dpi: f32) -> Ui<'a> {
        self.g.grid.set(dpi);
        self
    }
    pub fn over(&self, r: Rect) -> bool {
        self.mouse.is_some_and(|m| r.has(m) && self.clip.is_none_or(|c| c.has(m)))
    }
    /// Mencatat kotak yang bisa diklik; yang terakhir dicatat berada paling depan.
    pub fn hit(&mut self, r: Rect, act: Act) {
        let area = self.clip.map_or(r, |c| c.cross(&r));
        if area.w > 0.0 && area.h > 0.0 {
            self.hits.push(Hit { area, act });
        }
    }

    /// Klik kanan di kotak ini menjalankan `act`, biasanya membuka menu.
    pub fn right(&mut self, r: Rect, act: Act) {
        let area = self.clip.map_or(r, |c| c.cross(&r));
        if area.w > 0.0 && area.h > 0.0 {
            self.rights.push(Hit { area, act });
        }
    }
    /// Petunjuk yang muncul bila mouse diam sejenak di kotak ini. Di grafik, `soon` memunculkannya lebih cepat.
    pub fn tip(&mut self, r: Rect, text: impl Into<String>, soon: bool) {
        if self.over(r) {
            self.tip = Some((r, text.into(), if soon { 120.0 } else { 400.0 }));
        }
    }
    pub fn strong(&self, size: f32) -> Txt {
        Txt::new(size, self.th.fg).bold()
    }
    pub fn plain(&self, size: f32) -> Txt {
        Txt::new(size, self.th.fg)
    }
    pub fn dim(&self, size: f32) -> Txt {
        Txt::new(size, self.th.dim)
    }
    pub fn faint(&self, size: f32) -> Txt {
        Txt::new(size, self.th.faint)
    }
    pub fn text(&self, s: &str, r: Rect, t: Txt) {
        self.g.text(s, r, t);
    }
    pub fn glyph(&self, icon: &str, r: Rect, size: f32, c: Color) {
        self.g.text(icon, self.g.middle(r, size, size), Txt::icon(size, c));
    }

    /// Latar tombol beserta sorotannya; mengembalikan pudarnya isi tombol.
    fn face(&mut self, r: Rect, radius: f32, back: Option<Color>, act: Act, on: bool) -> f32 {
        let down = on && self.pressed.as_ref() == Some(&act) && self.over(r);
        let share = if !on { 0.35 } else if down { 0.7 } else { 1.0 };
        if let Some(c) = back {
            self.g.fill(r, radius, c.fade(share));
        }
        if on && self.over(r) {
            self.g.fill(r, radius, self.th.hover.fade(share));
        }
        if on {
            self.hit(r, act);
        }
        share
    }

    /// Daerah yang hanya berlatar saat ditunjuk mouse; isinya digambar pemanggil dengan pudar yang dikembalikan.
    pub fn press(&mut self, r: Rect, act: Act) -> f32 {
        self.face(r, 10.0, None, act, true)
    }
    /// Tombol ikon. `name` tampil sebagai petunjuknya selama tombolnya bisa dipakai.
    pub fn icon_button(&mut self, r: Rect, icon: &str, size: f32, c: Color, name: &str, act: Act, on: bool) {
        let share = self.face(r, 10.0, None, act, on);
        self.glyph(icon, r, size, c.fade(share));
        if on && !name.is_empty() {
            self.tip(r, name, false);
        }
    }
    /// Tombol ikon dengan latarnya sendiri.
    pub fn soft_icon(&mut self, r: Rect, icon: &str, size: f32, name: &str, act: Act, on: bool) {
        let share = self.face(r, 10.0, Some(self.th.soft), act, on);
        self.glyph(icon, r, size, self.th.fg.fade(share));
        if on {
            self.tip(r, name, false);
        }
    }
    pub fn soft_button(&mut self, r: Rect, label: &str, act: Act, on: bool) {
        let share = self.face(r, 10.0, Some(self.th.soft), act, on);
        self.text(label, r, self.faded(self.plain(13.0), share).center());
    }
    pub fn primary_button(&mut self, r: Rect, label: &str, act: Act) {
        let share = self.face(r, 10.0, Some(self.th.accent), act, true);
        self.text(label, r, Txt::new(13.0, self.th.on_accent.fade(share)).bold().center());
    }
    /// Pilihan bersegmen; mengembalikan tepi kanannya.
    pub fn chip(&mut self, x: f32, y: f32, label: &str, chosen: bool, act: Act, on: bool) -> f32 {
        self.chip_in(x, y, label, chosen, act, on, (12.0, 6.0))
    }
    /// Pilihan bersegmen yang lebih rapat.
    pub fn small_chip(&mut self, x: f32, y: f32, label: &str, chosen: bool, act: Act, on: bool) -> f32 {
        self.chip_in(x, y, label, chosen, act, on, (10.0, 5.0))
    }
    #[allow(clippy::too_many_arguments)]
    fn chip_in(&mut self, x: f32, y: f32, label: &str, chosen: bool, act: Act, on: bool, pad: (f32, f32)) -> f32 {
        let t = if chosen { self.strong(13.0) } else { self.dim(13.0) };
        let r = rect(x, y, self.g.width(label, t) + 2.0 * pad.0, 17.3 + 2.0 * pad.1);
        let share = self.face(r, 10.0, chosen.then_some(self.th.soft), act, on);
        self.text(label, r, self.faded(t, share).center());
        r.right()
    }
    /// Kotak dengan ikon di atas namanya, untuk Pusat Kontrol. `face` berisi ukuran ikon, ukuran huruf, jarak di antaranya, dan lebar tempat namanya.
    pub fn tile(&mut self, r: Rect, icon: &str, label: &str, lit: Option<Color>, act: Act, on: bool, [size, text, gap, wide]: [f32; 4]) {
        let share = self.face(r, 10.0, Some(lit.unwrap_or(self.th.soft)), act, on);
        let c = match lit {
            Some(DEEP_RED) => WHITE,
            Some(_) => self.th.on_accent,
            None => self.th.fg,
        }
        .fade(share);
        let name = self.caption(label, text, wide);
        let top = r.cy() - (size + gap + name.1) / 2.0;
        self.glyph(icon, rect(r.x, top, r.w, size), size, c);
        self.text(label, rect(r.cx() - name.2 / 2.0, top + size + gap, name.2, name.1), Txt { color: c, ..name.0 });
    }
    /// Nama di bawah ikon: gayanya, tingginya, dan lebar tempatnya. Yang sedikit terlalu panjang dikecilkan, yang jauh lebih panjang dibagi dua baris.
    pub fn caption(&self, text: &str, size: f32, width: f32) -> (Txt, f32, f32) {
        const LEAST: f32 = 0.84;
        let wide = |t: &str| self.g.measure(t, Txt::new(size, self.th.fg), 1e4).0;
        let (one, whole) = (Txt::new(size, self.th.fg).center(), wide(text));
        if whole <= width {
            return (one, size * 1.33, width);
        }
        let split = whole * LEAST > width && text.contains(' ');
        let widest = if split { text.split(' ').map(wide).fold(0.0, f32::max) } else { whole };
        let small = if widest > width { ((size * width / widest * 4.0).floor() / 4.0).max(size * LEAST) } else { size };
        let one = Txt { size: small, ..one };
        if !split {
            return (one, small * 1.33, width);
        }
        let line = (size * 1.15).ceil();
        let style = Txt { wrap: true, top: true, line: crate::gfx::Line::Block(line), ..one };
        (style, self.g.measure(text, style, width).1.min(line * 2.0), width)
    }
    /// Baris daftar yang bisa diklik; isinya digambar pemanggil, sepudar nilai yang dikembalikan selama barisnya ditekan.
    pub fn row(&mut self, r: Rect, chosen: bool, act: Act) -> f32 {
        self.face(r, 10.0, chosen.then_some(self.th.soft), act, true)
    }
    pub fn card(&self, r: Rect) {
        self.g.fill(r, 10.0, self.th.soft);
    }

    /// Penggeser; nilainya 0 sampai 1. Seluruh kotaknya bisa ditekan dan digeser.
    pub fn slider(&mut self, r: Rect, value: f32, act: Act, on: bool) {
        // Relnya selebar kotaknya; titik tengah pegangannya bergerak di dalam jarak 6 dari kedua ujung.
        let (line, done) = (r.center(r.w, 4.0), (r.w - 12.0) * value.clamp(0.0, 1.0));
        self.g.fill(line, 2.0, self.th.track.fade(if on { 1.0 } else { 0.6 }));
        self.g.fill(rect(line.x, line.y, done, 4.0), 2.0, self.th.accent.fade(if on { 1.0 } else { 0.6 }));
        if on {
            self.g.dot(r.x + 6.0 + done, r.cy(), 6.0, self.th.fg);
            self.hit(r, act);
        }
    }
    /// Nilai 0 sampai 1 untuk posisi mouse di atas penggeser.
    pub fn slide_at(r: Rect, x: f32) -> f32 {
        ((x - r.x - 6.0) / (r.w - 12.0)).clamp(0.0, 1.0)
    }

    pub fn check(&mut self, r: Rect, done: bool, act: Act) {
        let c = if done || self.over(r) { self.th.accent } else { self.th.faint };
        if done {
            self.g.dot(r.cx(), r.cy(), 9.0, c);
            self.g.text("\u{E73E}", r, Txt { weight: 700, ..Txt::icon(10.0, self.th.on_accent) });
        } else {
            self.g.circle(r.cx(), r.cy(), 8.2, c, 1.6);
        }
        self.hit(r, act);
    }

    fn faded(&self, t: Txt, share: f32) -> Txt {
        Txt { color: t.color.fade(share), ..t }
    }

    /// Daerah bergulir. `draw` menerima kotak isi yang sudah digeser dan mengembalikan tinggi isinya. Batang gulirnya tampil selama isinya
    /// lebih tinggi dari tempatnya; karena lebar isinya jadi berkurang, gambar pertama setelah itu berubah diulang sekali.
    pub fn scroll(&mut self, r: Rect, id: ScrollId, draw: impl FnOnce(&mut Ui<'a>, Rect) -> f32) {
        let old = self.clip;
        let clip = old.map_or(r, |c| c.cross(&r));
        let at = self.scrolls.get(&id).copied().unwrap_or(0.0);
        let long = self.g.long.borrow().contains(&id);
        self.g.clip(clip);
        self.clip = Some(clip);
        let tall = draw(self, rect(r.x, r.y - at, if long { r.w - BAR } else { r.w }, r.h));
        self.clip = old;
        self.g.unclip();
        let most = if tall > r.h + 0.5 { tall - r.h } else { 0.0 };
        if (most > 0.0) != long {
            self.g.resized.set(true);
            let mut all = self.g.long.borrow_mut();
            if long { all.retain(|i| *i != id) } else { all.push(id) }
        }
        let bar = if most > 0.0 { (r.h * r.h / tall).max(12.0) } else { 0.0 };
        if most > 0.0 {
            let thumb = rect(r.right() - BAR, r.y + (r.h - bar) * (at / most).clamp(0.0, 1.0), BAR, bar);
            self.g.fill(thumb, 3.0, self.th.faint.fade(0.7));
            self.hit(thumb, Act::Bar(id));
        }
        self.scrolled.push(Scrolled { area: clip, id, most, bar });
    }

    /// Kolom ketik. `focus` benar bila sedang diketik.
    pub fn field(&mut self, r: Rect, id: FieldId, f: &Field, hint: &str, focus: bool, caret: bool, lines: bool) {
        self.field_at(Drawn { id, area: r, lines, size: 14.0, pad: 15.5, rise: 12.5, tail: 0.0, face: Face::Display }, f, hint, focus, caret);
    }
    pub fn field_at(&mut self, d: Drawn, f: &Field, hint: &str, focus: bool, caret: bool) {
        let r = d.area;
        // Latarnya berada di dalam bingkai setebal 1,5 yang baru berwarna selama diketik.
        let edge = self.g.snap(1.5);
        self.g.fill(r.inset(edge, edge), 10.0 - edge / 2.0, self.th.soft);
        if focus {
            self.g.frame(r.inset(edge / 2.0, edge / 2.0), 10.0, self.th.accent, edge);
        }
        self.field_text(d, f, hint, focus, caret.then_some(self.th.accent));
    }
    /// Isi kolomnya saja, tanpa latar dan bingkai. `caret` warna kursornya, selama sedang terlihat.
    pub fn field_text(&mut self, d: Drawn, f: &Field, hint: &str, focus: bool, caret: Option<Color>) {
        let Drawn { id, area: r, lines, size, .. } = d;
        let edge = self.g.snap(1.5);
        self.hit(r, Act::Focus(id));
        let t = if lines { self.plain(size).wrap().top() } else { self.plain(size) };
        let mut d = Drawn { pad: d.pad + edge - 1.5, rise: d.rise + edge - 1.5, ..d };
        let mut inner = d.room();
        let tall = if lines { self.g.measure(&f.text, t, inner.w).1 } else { 0.0 };
        if tall > inner.h + 0.5 {
            d.tail += BAR;
            inner = d.room();
            let (tall, bar) = (self.g.measure(&f.text, t, inner.w).1, rect(inner.right() + 2.0, inner.y, BAR, inner.h));
            let thumb = (bar.h * bar.h / tall).max(12.0);
            self.g.fill(rect(bar.x, bar.y + (bar.h - thumb) * (f.shift / (tall - inner.h)).clamp(0.0, 1.0), BAR, thumb), 3.0, self.th.faint.fade(0.7));
        }
        self.fields.push(d);
        if f.text.is_empty() {
            self.text(hint, inner, Txt { wrap: false, color: self.th.faint, ..t });
        }
        let shift = f.shift;
        let Ok(l) = self.g.layout(&f.text, &Txt { wrap: true, top: true, ..t }, if lines { inner.w } else { 100_000.0 }, 100_000.0) else { return };
        let y = if lines { inner.y - shift } else if self.g.grid.get() > 0.0 { self.g.snap(inner.cy() - size * 0.665) } else { inner.cy() - size * 0.665 + 0.5 };
        let x = if lines { inner.x } else { inner.x - shift };
        self.g.clip(inner.inset(-2.0, 0.0));
        if focus {
            for s in f.selected(&l) {
                self.g.fill(s.moved(x, y), 2.0, self.th.accent.fade(0.4));
            }
        }
        self.g.draw(&l, x, y, self.th.fg);
        if let Some(ink) = caret.filter(|_| focus) {
            let c = f.caret_box(&l);
            self.g.fill(rect(x + c.x, y + c.y, 1.5, c.h), 0.5, ink);
        }
        self.g.unclip();
    }

    /// Judul dan penjelasan untuk halaman yang masih kosong, di tengah `r` bersama yang setinggi `below` di bawahnya; mengembalikan tepi bawahnya.
    pub fn empty(&self, r: Rect, title: &str, note: &str, below: f32) -> f32 {
        let t = self.dim(13.0).wrap().top().center();
        let wide = r.w.min(480.0);
        let (head, tall) = (self.g.snap(22.6), self.g.snap(self.g.measure(note, t, wide).1));
        let y = r.cy() - (head + 4.0 + tall + below) / 2.0;
        self.text(title, rect(r.x, y, r.w, head), self.strong(17.0).center());
        self.text(note, rect(r.cx() - wide / 2.0, y + head + 4.0, wide, tall), t);
        y + head + 4.0 + tall
    }
    /// Tombol utama di tengah `x`, selebar tulisannya.
    pub fn primary_mid(&mut self, x: f32, y: f32, label: &str, act: Act) {
        let wide = self.g.width(label, self.strong(13.0)) + 32.0;
        self.primary_button(rect(x - wide / 2.0, y, wide, 31.3), label, act);
    }
}

impl Ui<'_> {
    /// Tombol tanpa latar dengan huruf biasa, misalnya "Bersihkan".
    pub fn text_button(&mut self, r: Rect, label: &str, act: Act, on: bool) {
        let share = self.face(r, 10.0, None, act, on);
        self.text(label, r, self.faded(self.plain(13.0), share).center());
    }
    /// Tombol teks tanpa latar, misalnya "Ganti kota".
    pub fn icon_text(&mut self, r: Rect, label: &str, act: Act) {
        let share = self.face(r, 10.0, None, act, true);
        self.text(label, r, self.faded(self.plain(12.5), share).center());
    }
}
