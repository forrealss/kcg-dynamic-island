//! Lirik berjajar vertikal: baris yang dinyanyikan terang dan besar, tetangganya memudar dan buram, dan semuanya bergeser
//! mengikuti lagu. Dipakai halaman Musik dan lirik melayang.
//!
//! Pemiliknya memanggil `update` sebelum mulai melukis, karena huruf yang buram dilukis dulu ke gambar tersendiri.
use crate::{
    core::{chat::from_right, lyrics::Lyrics, pixels::gauss},
    geom::{Rect, rect},
    gfx::{Gfx, Picture, Surface, Txt},
    motion::{Anim, Ease},
    theme::{BLACK, Color, WHITE},
    win::icons,
};
use std::collections::BTreeMap;
use windows::Win32::Graphics::DirectWrite::{DWRITE_READING_DIRECTION_RIGHT_TO_LEFT, IDWriteTextLayout};

/// Besar baris yang tidak sedang dinyanyikan, dan lama geserannya.
const REST: f32 = 0.84;
const GLIDE: f64 = 560.0;
/// Panjang tepi lembut nyalanya, dan kepekatan huruf yang belum dinyanyikan.
const SOFT: f32 = 26.0;
const UNSUNG: f32 = 0.36;
// Baris yang akan datang hurufnya sudah redup sendiri, yang sudah lewat masih menyala penuh.
const COMING: [f32; 6] = [1.0, 1.0, 0.72, 0.5, 0.36, 0.26];
const GONE: [f32; 6] = [1.0, 0.4, 0.26, 0.17, 0.12, 0.08];

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    pub size: f32,
    pub before: i64,
    pub after: i64,
    pub centered: bool,
    /// Baris lain diburamkan.
    pub hazy: bool,
    /// Bayangan di belakang huruf, supaya terbaca tanpa latar.
    pub shaded: bool,
    pub ink: Color,
    /// Tanpa animasi Windows, semua hurufnya menyala penuh, jadi redupnya hanya dari kepekatan barisnya.
    pub lively: bool,
    /// Skala layarnya; tinggi dan letak barisnya dibulatkan ke piksel di sana.
    pub grid: f32,
}
impl Look {
    fn row(&self) -> f32 {
        (self.size * 1.34).ceil()
    }
    fn gap(&self) -> f32 {
        (self.size * 0.42).round()
    }
    /// Jarak baris yang dinyanyikan dari tepi atas.
    fn anchor(&self) -> f32 {
        self.before as f32 * (self.row() * REST + self.gap())
    }
    /// Tinggi untuk semua barisnya, dengan tempat untuk baris panjang yang terlipat dua.
    pub fn span(&self) -> f32 {
        self.anchor() + self.row() * 2.0 + self.after as f32 * (self.row() * REST + self.gap())
    }
    fn snap(&self, v: f32) -> f32 {
        (v * self.grid).round_ties_even() / self.grid
    }
    /// Jari-jari buramnya baris yang sejauh ini dari yang dinyanyikan.
    fn fog(&self, away: i64) -> f32 {
        if self.hazy && away != 0 { ((away.abs() as f32 - 0.25) * self.size * 0.075).min(6.0) } else { 0.0 }
    }
    fn light(&self, away: i64) -> f32 {
        if away > self.after || -away > self.before {
            return 0.0;
        }
        let steps = if away > 0 && self.lively { COMING } else { GONE };
        steps[away.unsigned_abs().min(5) as usize]
    }
}

/// Satu lipatan baris, letak kirinya, dan lebarnya.
struct Fold {
    text: IDWriteTextLayout,
    x: f32,
    wide: f32,
}

/// Huruf yang sudah diburamkan: jari-jarinya, gambarnya, dan ruang kosong di tepinya.
struct Haze {
    radius: f32,
    picture: Picture,
    pad: f32,
}

struct Row {
    lines: Vec<Fold>,
    tall: f32,
    /// Ditulis dari kanan ke kiri.
    back: bool,
    top: Anim,
    scale: Anim,
    alpha: Anim,
    /// Seberapa buram: 0 tajam, 1 memakai gambar buramnya.
    blur: Anim,
    dark: Anim,
    haze: Option<Haze>,
    shade: Option<Haze>,
    away: i64,
}

pub struct Stack {
    look: Look,
    width: f32,
    song: u64,
    index: i64,
    rows: BTreeMap<i64, Row>,
}

impl Default for Stack {
    fn default() -> Self {
        Stack { look: Look { size: 20.0, before: 1, after: 3, centered: false, hazy: true, shaded: false, ink: WHITE, lively: true, grid: 1.0 }, width: 0.0, song: 0, index: i64::MIN, rows: BTreeMap::new() }
    }
}

/// Membagi teks menjadi paling banyak `most` baris selebar `room`; sisanya diakhiri elipsis.
fn wrap(text: &str, room: f32, most: usize, width: impl Fn(&str) -> f32) -> Vec<String> {
    let (mut lines, mut line) = (vec![], String::new());
    for word in text.split(' ').filter(|w| !w.is_empty()) {
        let longer = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        if width(&longer) <= room {
            line = longer;
            continue;
        }
        if !line.is_empty() {
            lines.push(std::mem::take(&mut line));
        }
        line = word.to_owned();
        // Tulisan tanpa spasi, misalnya Jepang, dipotong di antara hurufnya.
        while width(&line) > room && lines.len() < most {
            let cut = line.char_indices().skip(1).map(|c| c.0).take_while(|i| width(&line[..*i]) <= room).last();
            let Some(cut) = cut else { break };
            let rest = line.split_off(cut);
            lines.push(std::mem::replace(&mut line, rest));
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    if lines.len() > most {
        let rest = lines.split_off(most - 1).join(" ");
        lines.push(rest);
    }
    lines
}

impl Stack {
    pub fn dress(&mut self, look: Look, width: f32) {
        if (self.look, self.width) != (look, width) {
            (self.look, self.width) = (look, width);
            self.clear();
        }
    }
    pub fn index(&self) -> i64 {
        self.index
    }
    pub fn look(&self) -> &Look {
        &self.look
    }
    fn clear(&mut self) {
        self.rows.clear();
        self.index = i64::MIN;
    }
    fn make(&self, g: &Gfx, text: &str, away: i64) -> Row {
        let (text, look) = (if text.is_empty() { "♪" } else { text }, &self.look);
        let (style, back) = (Txt { weight: 700, ..Txt::new(look.size, look.ink) }.top(), from_right(text));
        let width = |s: &str| g.measure(s, style, 100_000.0).0;
        let folds: Vec<(String, f32)> = wrap(text, self.width, 2, width).into_iter().map(|l| (width(&l).min(self.width), l)).map(|(w, l)| (l, w)).collect();
        let widest = folds.iter().map(|f| f.1).fold(0.0, f32::max);
        // Tulisan dari kanan ke kiri menempel di kanan, kecuali bila semuanya di tengah.
        let side = look.snap((self.width - look.snap(widest)) * if look.centered { 0.5 } else if back { 1.0 } else { 0.0 });
        let lines: Vec<Fold> = folds
            .iter()
            .filter_map(|(l, wide)| {
                let text = g.layout(l, &style, wide + 0.1, look.size * 2.0).ok()?;
                if back {
                    let _ = unsafe { text.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT) };
                }
                Some(Fold { text, x: side + if look.centered { (widest - wide) / 2.0 } else { 0.0 }, wide: *wide })
            })
            .collect();
        let tall = look.snap(lines.len().max(1) as f32 * style.tall());
        let none = Anim::still(0.0);
        Row { lines, tall, back, top: none, scale: Anim::still(REST), alpha: none, blur: none, dark: none, haze: None, shade: None, away }
    }

    /// Menyiapkan baris yang dinyanyikan sekarang. `index` -1 sebelum baris pertama, `song` berubah saat liriknya berganti,
    /// dan `zoom` skala layarnya. Dipanggil sebelum mulai melukis.
    pub fn update(&mut self, g: &Gfx, lyrics: &Lyrics, song: u64, index: i64, zoom: f32, still: bool, now: f64) {
        if self.width < 40.0 {
            return;
        }
        if song != self.song {
            self.clear();
            self.song = song;
        }
        if index != self.index {
            self.arrange(g, lyrics, index, still, now);
        }
        // Gambar buramnya dibuat sekali untuk tiap jari-jari.
        let (look, width) = (self.look, self.width);
        for row in self.rows.values_mut() {
            let radius = look.fog(row.away);
            if radius > 0.0 && look.light(row.away) > 0.0 && row.haze.as_ref().is_none_or(|h| h.radius != radius) {
                row.haze = haze(g, row, &look, width, look.ink, radius, zoom * REST);
            }
            if look.shaded && row.shade.is_none() {
                row.shade = haze(g, row, &look, width, BLACK, (look.size * 0.36).max(6.0), zoom);
            }
        }
    }
    fn arrange(&mut self, g: &Gfx, lyrics: &Lyrics, index: i64, still: bool, now: f64) {
        let look = self.look;
        let first = (index - look.before - 1).max(if index < 0 { -1 } else { 0 });
        let last = (index + look.after + 1).min(lyrics.lines.len() as i64 - 1);
        let jump = still || !self.rows.contains_key(&index);
        let shift = if jump { 0.0 } else { self.rows[&index].top.to() - look.anchor() };
        self.rows.retain(|i, _| *i >= first && *i <= last && !jump);
        let mut fresh = vec![];
        for i in first..=last {
            if !self.rows.contains_key(&i) {
                let text = if i < 0 { "" } else { lyrics.lines[i as usize].1.as_str() };
                let row = self.make(g, text, i - index);
                self.rows.insert(i, row);
                fresh.push(i);
            }
        }
        // Letak setiap baris, dari yang dinyanyikan ke bawah lalu ke atas.
        let mut tops = BTreeMap::new();
        let mut y = look.anchor();
        for i in index.max(first)..=last {
            tops.insert(i, y);
            y += self.rows[&i].tall * if i == index { 1.0 } else { REST } + look.gap();
        }
        y = look.anchor();
        for i in (first..index).rev() {
            y -= self.rows[&i].tall * REST + look.gap();
            tops.insert(i, y);
        }
        for (i, row) in &mut self.rows {
            let (away, top, new) = (i - index, tops.get(i).copied().unwrap_or(0.0), fresh.contains(i));
            row.away = away;
            // Baris di bawah menyusul sedikit belakangan, jadi geseran terasa mengalir.
            let (late, time) = if jump { (0.0, 0.0) } else { (away.clamp(0, 5) as f64 * 34.0, GLIDE) };
            if new {
                (row.top, row.alpha) = (Anim::still(top + shift), Anim::still(0.0));
            }
            let on = away == 0;
            row.top.go_late(now, top, time, late, Ease::Settle);
            row.scale.go_late(now, if on { 1.0 } else { REST }, time, late, Ease::Settle);
            row.alpha.go_late(now, look.light(away), if still { 0.0 } else if jump { 260.0 } else { 420.0 }, late, Ease::Both);
            row.blur.go_late(now, if on { 0.0 } else { 1.0 }, time * 0.8, 0.0, Ease::Both);
            row.dark.go_late(now, if on { 0.85 } else { 0.3 }, time, late, Ease::Both);
        }
        self.index = index;
    }

    pub fn moving(&self, now: f64) -> bool {
        self.rows.values().any(|r| r.top.moving(now) || r.alpha.moving(now))
    }
    /// Kotak baris yang terlihat, untuk diklik; `area` kotak yang sama dengan saat melukis.
    pub fn spots(&self, area: Rect, now: f64) -> Vec<(i64, Rect)> {
        self.rows.iter().filter(|r| *r.0 >= 0 && r.1.alpha.to() > 0.0).map(|(i, r)| (*i, rect(area.x, area.y + r.top.at(now), area.w, r.tall * r.scale.at(now)))).collect()
    }
    /// Tepi atas dan bawah semua barisnya, juga yang tidak terlihat. Pudar di tepi lirik melayang diukur dari sini, bukan dari tepi
    /// kotaknya, jadi baris pertama dan terakhir sebuah lagu ikut memudar.
    pub fn reach(&self, now: f64) -> (f32, f32) {
        self.rows.values().fold((f32::MAX, f32::MIN), |(top, low), r| {
            let (y, k) = (r.top.at(now), r.scale.at(now));
            let fog = self.look.fog(r.away) * r.blur.at(now) * k;
            (top.min(y - fog), low.max(y + r.tall * k + fog))
        })
    }
    /// `done` bagian baris ini yang sudah dinyanyikan, 0 sampai 1.
    pub fn paint(&self, g: &Gfx, area: Rect, done: f32, now: f64) {
        let (z, ox, oy) = g.base();
        let share = g.alpha.get();
        let (look, w) = (&self.look, self.width);
        let fold = look.size * 1.33;
        for row in self.rows.values() {
            let alpha = row.alpha.at(now) * share;
            if alpha <= 0.004 {
                continue;
            }
            let k = row.scale.at(now);
            let origin = if look.centered { 0.5 } else if row.back { 1.0 } else { 0.0 };
            g.place(z * k, ox + z * (area.x + origin * w * (1.0 - k)), oy + z * (area.y + row.top.at(now)));
            let whole = |h: &Haze| rect(-h.pad, -h.pad, w + 2.0 * h.pad, row.tall + 2.0 * h.pad);
            if let Some(h) = &row.shade {
                g.alpha.set(alpha * row.dark.at(now));
                g.picture(&h.picture, whole(h).moved(0.0, 1.5), 0.0);
            }
            let dim = if row.away > 0 && look.lively { UNSUNG } else { 1.0 };
            let (blurred, sings) = (row.haze.as_ref().map_or(0.0, |_| row.blur.at(now)), row.away == 0 && done < 1.0);
            // Gambar buram di bawah huruf tajamnya dibuat sedikit lebih pekat, supaya keduanya bersama-sama tetap sepekat barisnya.
            let under = |a: f32| a * blurred / (1.0 - a * (1.0 - blurred)).max(0.01);
            if let (Some(h), false, true) = (&row.haze, sings, blurred > 0.0) {
                g.alpha.set(under(alpha * dim));
                g.picture(&h.picture, whole(h), 0.0);
            }
            let total: f32 = row.lines.iter().map(|l| l.wide).sum();
            let mut before = 0.0;
            for (n, Fold { text, x, wide }) in row.lines.iter().enumerate() {
                let y = n as f32 * fold;
                // Nyalanya berpindah ke lipatan berikutnya setelah lipatan ini selesai.
                let part = ((done * total - before) / wide.max(1.0)).clamp(0.0, 1.0);
                let edge = if row.back { wide - part * (wide + SOFT) } else { -SOFT + part * (wide + SOFT) };
                before += wide;
                if let (Some(h), true, true) = (&row.haze, sings, blurred > 0.0) {
                    // Baris yang baru mulai dinyanyikan masih memudar dari buramnya.
                    let (first, last) = (n == 0, n + 1 == row.lines.len());
                    let (top, low) = (if first { -h.pad } else { y }, if last { row.tall + h.pad } else { y + fold });
                    let rest = under(alpha * UNSUNG) / under(alpha).max(0.01);
                    let (from, to) = if row.back { (rest, 1.0) } else { (1.0, rest) };
                    let (r, at) = (rect(-h.pad, top, w + 2.0 * h.pad, low - top), |v: f32| ((x + v + h.pad) / (w + 2.0 * h.pad)).clamp(0.0, 1.0));
                    g.alpha.set(under(alpha));
                    g.mask_across(r, &[(0.0, from), (at(edge), from), (at(edge + SOFT), to), (1.0, to)], |g| g.picture(&h.picture, whole(h), 0.0));
                }
                g.alpha.set(alpha * (1.0 - blurred));
                if blurred >= 1.0 {
                    continue;
                }
                if !sings {
                    g.draw(text, *x, y, look.ink.fade(dim));
                } else if row.back {
                    g.sung_back(text, *x, y, look.ink, edge, SOFT, UNSUNG);
                } else {
                    g.sung(text, *x, y, look.ink, edge, SOFT, UNSUNG);
                }
            }
        }
        g.alpha.set(share);
        g.place(z, ox, oy);
    }
}

/// Melukis hurufnya ke gambar tersendiri lalu memburamkannya. `zoom` piksel per satuan saat ditampilkan.
fn haze(g: &Gfx, row: &Row, look: &Look, width: f32, c: Color, radius: f32, zoom: f32) -> Option<Haze> {
    let pad = radius.ceil() + 1.0;
    let (w, h) = (((width + 2.0 * pad) * zoom).ceil() as i32, ((row.tall + 2.0 * pad) * zoom).ceil() as i32);
    let s = Surface::new(w, h).ok()?;
    g.begin(&s).ok()?;
    g.place(zoom, pad * zoom, pad * zoom);
    for (i, f) in row.lines.iter().enumerate() {
        g.draw(&f.text, f.x, i as f32 * look.size * 1.33, WHITE);
    }
    g.end().ok()?;
    let mut alpha: Vec<f32> = s.pixels().chunks_exact(4).map(|p| p[3] as f32).collect();
    gauss(&mut alpha, w as usize, h as usize, radius * zoom);
    let pixels = alpha.iter().flat_map(|a| [c.b * a, c.g * a, c.r * a, *a].map(|v| (v + 0.5) as u8)).collect();
    Some(Haze { radius, picture: icons::picture(w as u32, h as u32, pixels), pad })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn baris_panjang_dilipat() {
        let w = |s: &str| s.chars().count() as f32 * 10.0;
        assert_eq!(wrap("satu dua tiga", 90.0, 2, w), ["satu dua", "tiga"]);
        assert_eq!(wrap("satu dua tiga empat lima", 90.0, 2, w), ["satu dua", "tiga empat lima"], "sisanya di baris terakhir");
        assert_eq!(wrap("さくらさくらさくら", 50.0, 2, w), ["さくらさく", "らさくら"]);
        assert_eq!(wrap("a", 5.0, 2, w), ["a"]);
    }

    #[test]
    fn berganti_baris_menggeser_semuanya() {
        let g = Gfx::new().unwrap();
        let text: String = (0..8).map(|i| format!("[00:{:02}.00]baris ke {i}\n", i * 4)).collect();
        let l = Lyrics::lrc(&text).unwrap();
        let mut s = Stack::default();
        s.dress(Look { before: 1, after: 2, shaded: true, ..s.look }, 400.0);
        s.update(&g, &l, 1, 2, 1.5, false, 0.0);
        let top = |s: &Stack, i: i64, now: f64| s.rows[&i].top.at(now);
        assert!((top(&s, 2, 0.0) - s.look.anchor()).abs() < 0.01 && s.rows.len() == 6, "langsung di tempatnya");
        assert!(s.rows[&3].haze.is_some() && s.rows[&2].haze.is_none() && s.rows[&2].shade.is_some());
        s.update(&g, &l, 1, 3, 1.5, false, 1000.0);
        assert!(top(&s, 3, 1000.0) > s.look.anchor() && (top(&s, 3, 9000.0) - s.look.anchor()).abs() < 0.01, "bergeser naik");
        assert!(s.rows[&3].scale.at(9000.0) == 1.0 && s.rows[&2].scale.at(9000.0) == REST && s.moving(1100.0) && !s.moving(9000.0));
        assert!(s.rows[&5].alpha.at(9000.0) > 0.0 && s.rows[&6].alpha.at(9000.0) == 0.0);
        // Lagu lain dimulai dari awal.
        s.update(&g, &l, 2, 0, 1.5, false, 10_000.0);
        assert_eq!(s.rows.keys().copied().collect::<Vec<_>>(), [0, 1, 2, 3]);
        assert_eq!((l.sung_for(0), l.sung_for(7)), (2650, 2650), "paling pelan 240 milidetik per huruf");
    }
}
