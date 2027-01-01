//! Tampilan yang digambar ulang dari keadaan aplikasi. Setiap yang bisa diklik dicatat bersama perintahnya.
use crate::{
    Act, Field, FieldId, ScrollId,
    geom::{Rect, rect},
    gfx::{Gfx, Txt},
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
}

/// Kolom ketik yang digambar: letaknya, apakah berbaris banyak, ukuran huruf, dan jarak tepinya.
#[derive(Clone, Copy)]
pub struct Drawn {
    pub id: FieldId,
    pub area: Rect,
    pub lines: bool,
    pub size: f32,
    pub pad: f32,
    /// Ruang tambahan di kanan, untuk tombol di dalam kolomnya.
    pub tail: f32,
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
        self.g.text(icon, r, Txt::icon(size, c));
    }

    /// Latar tombol beserta sorotannya; mengembalikan pudarnya isi tombol.
    fn face(&mut self, r: Rect, radius: f32, back: Option<Color>, act: Act, on: bool) -> f32 {
        let down = on && self.pressed.as_ref() == Some(&act) && self.over(r);
        let share = if !on { 0.35 } else if down { 0.7 } else { 1.0 };
        if let Some(c) = back {
            self.g.fill(r, radius, c.fade(share));
        }
        if on && self.over(r) {
            self.g.fill(r, radius, self.th.hover);
        }
        if on {
            self.hit(r, act);
        }
        share
    }

    /// Tombol ikon. `name` tampil sebagai petunjuknya selama tombolnya bisa dipakai.
    pub fn icon_button(&mut self, r: Rect, icon: &str, size: f32, c: Color, name: &str, act: Act, on: bool) {
        let share = self.face(r, 10.0, None, act, on);
        self.glyph(icon, r, size, c.fade(share));
        if on && !name.is_empty() {
            self.tip(r, name, false);
        }
    }
    /// Lebar tombol yang cukup untuk tulisan ini, karena panjangnya berbeda di tiap bahasa.
    pub fn fit(&self, label: &str, least: f32) -> f32 {
        (self.g.width(label, self.strong(13.0)) + 28.0).ceil().max(least)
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
        let t = if chosen { self.strong(13.0) } else { self.dim(13.0) };
        let r = rect(x, y, self.g.width(label, t) + 24.0, 30.0);
        let share = self.face(r, 10.0, chosen.then_some(self.th.soft), act, on);
        self.text(label, r, self.faded(t, share).center());
        r.right()
    }
    /// Kotak dengan ikon di atas namanya, untuk Pusat Kontrol.
    pub fn tile(&mut self, r: Rect, icon: &str, label: &str, lit: Option<Color>, act: Act, on: bool) {
        let share = self.face(r, 10.0, Some(lit.unwrap_or(self.th.soft)), act, on);
        let c = match lit {
            Some(DEEP_RED) => WHITE,
            Some(_) => self.th.on_accent,
            None => self.th.fg,
        }
        .fade(share);
        // Ubin besar memakai ikon dan huruf yang lebih besar, ubin kecil jaraknya lebih rapat.
        let (size, text, gap) = if r.h > 72.0 { (21.0, 13.0, 7.0) } else if r.h < 60.0 { (18.0, 12.0, 4.0) } else { (18.0, 12.0, 7.0) };
        let top = r.cy() - (size + gap + text * 1.35) / 2.0;
        self.glyph(icon, rect(r.x, top, r.w, size), size, c);
        self.text(label, rect(r.x + 4.0, top + size + gap, r.w - 8.0, text * 1.35), Txt::new(text, c).center());
    }
    /// Baris daftar yang bisa diklik; isinya digambar pemanggil.
    pub fn row(&mut self, r: Rect, chosen: bool, act: Act) {
        self.face(r, 10.0, chosen.then_some(self.th.soft), act, true);
    }
    pub fn card(&self, r: Rect) {
        self.g.fill(r, 10.0, self.th.soft);
    }

    /// Penggeser; nilainya 0 sampai 1. Seluruh kotaknya bisa ditekan dan digeser.
    pub fn slider(&mut self, r: Rect, value: f32, act: Act, on: bool) {
        let (line, value) = (r.center(r.w - 12.0, 4.0), value.clamp(0.0, 1.0));
        self.g.fill(line, 2.0, self.th.track.fade(if on { 1.0 } else { 0.6 }));
        let at = line.x + line.w * value;
        self.g.fill(rect(line.x, line.y, at - line.x, 4.0), 2.0, self.th.accent.fade(if on { 1.0 } else { 0.6 }));
        if on {
            self.g.dot(at, r.cy(), 6.0, self.th.fg);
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

    /// Daerah bergulir. `draw` menerima kotak isi yang sudah digeser dan mengembalikan tinggi isinya.
    pub fn scroll(&mut self, r: Rect, id: ScrollId, draw: impl FnOnce(&mut Ui<'a>, Rect) -> f32) {
        let old = self.clip;
        let clip = old.map_or(r, |c| c.cross(&r));
        let at = self.scrolls.get(&id).copied().unwrap_or(0.0);
        self.g.clip(clip);
        self.clip = Some(clip);
        let tall = draw(self, rect(r.x, r.y - at, r.w, r.h));
        self.clip = old;
        self.g.unclip();
        let most = (tall - r.h).max(0.0);
        if most > 0.0 && self.over(r) {
            let bar = (r.h * r.h / tall).max(24.0);
            self.g.fill(rect(r.right() - 4.0, r.y + (r.h - bar) * (at / most).clamp(0.0, 1.0), 3.0, bar), 1.5, self.th.track);
        }
        self.scrolled.push(Scrolled { area: clip, id, most });
    }

    /// Kolom ketik. `focus` benar bila sedang diketik.
    pub fn field(&mut self, r: Rect, id: FieldId, f: &Field, hint: &str, focus: bool, caret: bool, lines: bool) {
        self.field_at(Drawn { id, area: r, lines, size: 14.0, pad: 13.0, tail: 0.0 }, f, hint, focus, caret);
    }
    pub fn field_at(&mut self, d: Drawn, f: &Field, hint: &str, focus: bool, caret: bool) {
        let Drawn { id, area: r, lines, size, pad, tail } = d;
        self.g.fill(r, 10.0, self.th.soft);
        if focus {
            self.g.frame(r.inset(0.75, 0.75), 10.0, self.th.accent, 1.5);
        }
        self.hit(r, Act::Focus(id));
        self.fields.push(d);
        let mut inner = r.inset(pad, if lines { 9.0 } else { 0.0 });
        inner.cut_right(tail);
        let t = if lines { self.plain(size).wrap().top() } else { self.plain(size) };
        if f.text.is_empty() {
            self.text(hint, inner, Txt { wrap: false, color: self.th.faint, ..t });
        }
        let shift = f.shift;
        let Ok(l) = self.g.layout(&f.text, &Txt { wrap: true, top: true, ..t }, if lines { inner.w } else { 100_000.0 }, 100_000.0) else { return };
        let y = if lines { inner.y - shift } else { inner.cy() - size * 0.68 };
        let x = if lines { inner.x } else { inner.x - shift };
        self.g.clip(inner.inset(-2.0, 0.0));
        if focus {
            for s in f.selected(&l) {
                self.g.fill(s.moved(x, y), 2.0, self.th.accent.fade(0.4));
            }
        }
        self.g.draw(&l, x, y, self.th.fg);
        if focus && caret {
            let c = f.caret_box(&l);
            self.g.fill(rect(x + c.x, y + c.y, 1.5, c.h), 0.5, self.th.accent);
        }
        self.g.unclip();
    }

    /// Judul dan penjelasan untuk halaman yang masih kosong; mengembalikan tepi bawahnya.
    pub fn empty(&self, r: Rect, title: &str, note: &str, below: f32) -> f32 {
        let t = self.dim(13.0).wrap().top().center();
        let wide = r.w.min(480.0);
        let tall = self.g.measure(note, t, wide).1;
        let y = r.cy() - (27.0 + tall + below) / 2.0;
        self.text(title, rect(r.x, y, r.w, 23.0), self.strong(17.0).center());
        self.text(note, rect(r.cx() - wide / 2.0, y + 27.0, wide, tall), t);
        y + 27.0 + tall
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
