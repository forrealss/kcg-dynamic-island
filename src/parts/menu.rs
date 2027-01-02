//! Menu klik kanan ikon KCG Notch di dekat jam, dengan anak menu. Rupanya seperti menu WinForms yang dipakai versi C#: kotak putih bergaris abu-abu,
//! tidak mengikuti tema notch. Dibuka lewat `App::open_menu`.
use super::{Call, Part};
use crate::{
    app::App,
    gfx::Surface,
    win::{
        layer::{Layer, Level},
        window::{self, Pane},
    },
};
use std::any::Any;
use crate::win::keys::*;

#[derive(Clone, Default)]
pub struct Item {
    pub label: String,
    /// Ikonnya hanya tampil di panel kecil Dock dan Menu Mulai, tidak di menu ini.
    pub icon: &'static str,
    pub call: Option<Call>,
    /// Tanda centang di kiri.
    pub on: bool,
    pub off: bool,
    pub sub: Vec<Item>,
    /// Butuh klik kedua dalam tiga detik, untuk yang menutup pekerjaan pengguna; berlaku di panel kecil.
    pub confirm: bool,
    line: bool,
}

impl Item {
    pub fn new(icon: &'static str, label: impl Into<String>, call: Call) -> Item {
        Item { label: label.into(), icon, call: Some(call), ..Default::default() }
    }
    /// Pilihan bertanda centang.
    pub fn pick(label: impl Into<String>, on: bool, call: Call) -> Item {
        Item { on, ..Item::new("", label, call) }
    }
    pub fn group(icon: &'static str, label: impl Into<String>, sub: Vec<Item>) -> Item {
        Item { label: label.into(), icon, sub, ..Default::default() }
    }

    pub fn line() -> Item {
        Item { line: true, ..Default::default() }
    }
    pub fn enabled(self, on: bool) -> Item {
        Item { off: !on, ..self }
    }
    fn tall(&self) -> i32 {
        if self.line { 6 } else { 22 }
    }
}

struct Panel {
    layer: Layer,
    items: Vec<Item>,
    /// Letak dan ukurannya di layar, dalam piksel, belum termasuk bayangannya.
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    over: Option<usize>,
    /// Baris induk yang membukanya, untuk anak menu.
    from: usize,
}

#[derive(Default)]
pub struct Menu {
    panels: Vec<Panel>,
    k: f32,
    held: bool,
    opened: f64,
    /// Panel yang anak menunya perlu disesuaikan dengan baris yang ditunjuk, dan kapan. Ada jedanya, seperti menu Windows, supaya mouse
    /// bisa menyeberang ke anak menu tanpa menutupnya.
    due: Option<(usize, f64)>,
}

/// Lebar bayangan di kanan dan bawahnya, seperti bayangan menu bawaan Windows, dan kepekatannya dari dalam ke luar.
const SHADOW: [f32; 5] = [0.25, 0.19, 0.13, 0.08, 0.03];
/// Warna menu bawaan WinForms tanpa gaya visual Windows, seperti di versi C#: garis tepi, latar, kotak sorotan dan centang, garis
/// tepinya, dan garis pemisah.
const EDGE: u32 = 0x808080;
const PAPER: u32 = 0xFDFDFD;
const LIT: u32 = 0xB5D7F3;
const RIM: u32 = 0x0078D7;
const LINE: u32 = 0xBDBDBD;
/// Warna tempat centang di kiri, dari kiri ke kanan.
const WELL: [u32; 3] = [0xFCFCFC, 0xF8F8F8, 0xF0F0F0];
/// Centangnya, tujuh piksel selebar enam baris.
const TICK: [u8; 6] = [0b0000001, 0b0000011, 0b1000110, 0b1101100, 0b0111000, 0b0010000];

/// Lukisan langsung ke piksel; ukurannya dari layar 100%, dikalikan skala layarnya.
struct Brush<'a> {
    s: &'a mut Surface,
    k: f32,
}
impl Brush<'_> {
    fn px(&self, v: i32) -> i32 {
        (v as f32 * self.k).round() as i32
    }
    fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        let (x0, y0, x1, y1) = (self.px(x), self.px(y), self.px(x + w), self.px(y + h));
        self.raw(x0, y0, x1, y1, c);
    }
    fn raw(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: u32) {
        let (wide, tall) = (self.s.w, self.s.h);
        let (x0, x1) = (x0.max(0), x1.min(wide));
        let px = self.s.pixels_mut();
        for y in y0.max(0)..if x0 < x1 { y1.min(tall) } else { 0 } {
            px[(y * wide + x0) as usize * 4..(y * wide + x1) as usize * 4].chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&(c | 0xFF00_0000).to_le_bytes()));
        }
    }
    /// Kotak berisi dengan garis tepi setebal satu piksel.
    fn boxed(&mut self, x: i32, y: i32, w: i32, h: i32, back: u32, rim: u32) {
        let (x0, y0, x1, y1) = (self.px(x), self.px(y), self.px(x + w), self.px(y + h));
        self.raw(x0, y0, x1, y1, rim);
        self.raw(x0 + 1, y0 + 1, x1 - 1, y1 - 1, back);
    }
}

/// Satu tulisan: isinya, warnanya, dan letak kiri atasnya dalam piksel.
type Word<'a> = (&'a str, u32, i32, i32);

/// Hurufnya dari GDI, sama persis dengan menu WinForms.
#[cfg(windows)]
mod ink {
    use super::{Surface, Word};
    use windows::{
        Win32::{Foundation::*, Graphics::Gdi::*},
        core::w,
    };

    const PLAIN: DRAW_TEXT_FORMAT = DRAW_TEXT_FORMAT(DT_SINGLELINE.0 | DT_NOPREFIX.0 | DT_NOCLIP.0);
    fn font(k: f32) -> HFONT {
        unsafe { CreateFontW(-(12.0 * k).round() as i32, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, DEFAULT_QUALITY, 0, w!("Segoe UI")) }
    }
    /// Lebar dan tinggi tulisan di layar berskala ini, dalam piksel.
    pub fn size(text: &str, k: f32) -> (i32, i32) {
        // `DrawText` tetap membaca penunjuknya walau panjangnya nol, dan `Vec` yang kosong tidak menunjuk ke mana pun.
        if text.is_empty() {
            return (0, 0);
        }
        unsafe {
            let dc = CreateCompatibleDC(None);
            let (font, mut r) = (font(k), RECT::default());
            let before = SelectObject(dc, font.into());
            DrawTextW(dc, &mut text.encode_utf16().collect::<Vec<_>>(), &mut r, PLAIN | DT_CALCRECT);
            SelectObject(dc, before);
            let _ = (DeleteObject(font.into()), DeleteDC(dc));
            (r.right, r.bottom)
        }
    }
    pub fn write(s: &mut Surface, words: &[Word], k: f32) {
        unsafe {
            let _ = GdiFlush();
            let font = font(k);
            let before = SelectObject(s.dc, font.into());
            SetBkMode(s.dc, TRANSPARENT);
            for (text, color, left, top) in words {
                SetTextColor(s.dc, COLORREF(*color));
                DrawTextW(s.dc, &mut text.encode_utf16().collect::<Vec<_>>(), &mut RECT { left: *left, top: *top, right: s.w, bottom: s.h }, PLAIN);
            }
            SelectObject(s.dc, before);
            let _ = DeleteObject(font.into());
            let _ = GdiFlush();
        }
    }
}
#[cfg(not(windows))]
mod ink {
    use super::{Surface, Word};
    use crate::{
        geom::rect,
        gfx::{Gfx, Txt},
        theme::rgb,
    };

    fn style(color: u32) -> Txt {
        Txt::new(12.0, rgb(color)).top()
    }
    pub fn size(text: &str, k: f32) -> (i32, i32) {
        let Ok(g) = Gfx::new() else { return (0, 0) };
        let (w, h) = g.measure(text, style(0), 1e5);
        ((w * k).ceil() as i32, (h * k).round() as i32)
    }
    pub fn write(s: &mut Surface, words: &[Word], k: f32) {
        let (Ok(g), Ok(over)) = (Gfx::new(), Surface::new(s.w, s.h)) else { return };
        if g.begin(&over).is_err() {
            return;
        }
        g.place(k, 0.0, 0.0);
        for (text, color, left, top) in words {
            g.text(text, rect(*left as f32 / k, *top as f32 / k, 1e5, 30.0), style(*color));
        }
        let _ = g.end();
        for (p, o) in s.pixels_mut().chunks_exact_mut(4).zip(over.pixels().chunks_exact(4)) {
            let rest = 255 - o[3] as u32;
            (0..4).for_each(|i| p[i] = (o[i] as u32 + (p[i] as u32 * rest + 127) / 255).min(255) as u8);
        }
    }
}

/// Ukuran panelnya dalam piksel, belum termasuk bayangannya.
fn extent(items: &[Item], k: f32) -> (i32, i32) {
    let wide = items.iter().map(|i| ink::size(&i.label, k).0).max().unwrap_or(0);
    (wide + (75.0 * k).round() as i32, ((items.iter().map(Item::tall).sum::<i32>() + 4) as f32 * k).round() as i32)
}
/// Letak atas tiap baris, tanpa skala.
fn rows(items: &[Item]) -> impl Iterator<Item = (usize, i32, &Item)> {
    items.iter().enumerate().scan(2, |y, (i, item)| {
        let at = *y;
        *y += item.tall();
        Some((i, at, item))
    })
}

/// Baris berikutnya yang bisa dipilih, berputar ke ujung seberangnya.
fn beside(items: &[Item], from: Option<usize>, by: isize) -> Option<usize> {
    let n = items.len() as isize;
    let from = from.map_or(if by > 0 { -1 } else { n }, |i| i as isize);
    (1..=n).map(|i| (from + by * i).rem_euclid(n) as usize).find(|i| !items[*i].line)
}

/// Melukis panelnya beserta bayangannya ke seluruh gambar ini.
fn draw(s: &mut Surface, items: &[Item], over: Option<usize>, k: f32) {
    let soft = (SHADOW.len() as f32 * k).round() as i32;
    let (w, h) = (s.w - soft, s.h - soft);
    let shade = |d: i32| SHADOW.get((d as f32 / k) as usize).copied().unwrap_or(0.0);
    let wide = s.w;
    for (i, p) in s.pixels_mut().chunks_exact_mut(4).enumerate() {
        let (x, y) = (i as i32 % wide, i as i32 / wide);
        // Bayangannya jatuh ke kanan bawah, dan ujung-ujungnya memudar.
        let out = (x - w).max(y - h);
        let near = (x - soft).min(y - soft).min(0);
        let share = if out < 0 || near < -soft { 0.0 } else { shade(out) * (1.0 + near as f32 / soft as f32) };
        p.copy_from_slice(&[0, 0, 0, (share * 255.0) as u8]);
    }
    let mut b = Brush { s, k };
    b.raw(0, 0, w, h, EDGE);
    b.raw(1, 1, w - 1, h - 1, PAPER);
    // Tempat centangnya bergradasi dua kali, masing-masing selebar separuhnya.
    let well = b.px(24);
    for x in 0..well {
        let (half, at) = (well as f32 / 2.0, x as f32);
        let (from, to, part) = if at < half { (WELL[0], WELL[1], at / half) } else { (WELL[1], WELL[2], (at - half) / half) };
        let (from, to) = ((from & 255) as f32, (to & 255) as f32);
        let v = (from + (to - from) * part) as u32;
        b.raw(1 + x, 1, 2 + x, h - 1, v << 16 | v << 8 | v);
    }
    let wide = (w as f32 / k).round() as i32;
    for (i, y, item) in rows(items) {
        if item.line {
            b.fill(33, y + 3, wide - 35, 1, LINE);
            continue;
        }
        let lit = over == Some(i) && !item.off;
        if lit {
            b.boxed(2, y, wide - 4, 22, LIT, RIM);
        }
        if item.on {
            b.boxed(3, y + 1, 20, 20, LIT, RIM);
            for (row, bits) in TICK.iter().enumerate() {
                (0..7).filter(|x| bits >> (6 - x) & 1 == 1).for_each(|x| b.fill(10 + x, y + 7 + row as i32, 1, 1, 0x040204));
            }
        }
        if !item.sub.is_empty() {
            (0..7).for_each(|n: i32| b.fill(wide - 16, y + 8 + n, 4 - (n - 3).abs(), 1, 0));
        }
    }
    let words = rows(items).filter(|r| !r.2.label.is_empty()).map(|(_, y, item)| {
        let top = (y as f32 * k).round() as i32 + ((22.0 * k).round() as i32 - ink::size(&item.label, k).1) / 2;
        (item.label.as_str(), if item.off { 0x6D6D6D } else { 0 }, (36.0 * k).round() as i32, top)
    });
    ink::write(s, &words.collect::<Vec<Word>>(), k);
    // GDI mengosongkan kepekatan piksel yang dilewati hurufnya.
    let wide = s.w;
    for (i, p) in s.pixels_mut().chunks_exact_mut(4).enumerate() {
        if (i as i32 % wide) < w && (i as i32 / wide) < h {
            p[3] = 255;
        }
    }
}

impl Menu {
    /// `side` adalah tepi kiri induknya dan baris yang membukanya, untuk anak menu. `up` membukanya ke kiri atas titiknya.
    fn push(&mut self, items: Vec<Item>, x: i32, y: i32, up: bool, side: Option<(i32, usize)>) {
        let (w, h) = extent(&items, self.k);
        let all = window::monitors();
        let m = all.iter().find(|m| x >= m.left && x < m.left + m.w && y >= m.top && y < m.top + m.h).or(all.first());
        // Anak menunya tidak menutupi taskbar; menu utamanya boleh, karena dibuka dari sana.
        let (l, t, r, b) = m.map_or((0, 0, 1920, 1080), |m| if side.is_some() { m.work } else { (m.left, m.top, m.left + m.w, m.top + m.h) });
        let (mut x, mut y) = if up {
            // Dari ikon di dekat jam: ke kiri atas, kecuali bila tempatnya tidak ada.
            if y - h < t { (x - w, y) } else if x - w < l { (x, y - h) } else { (x - w, y - h) }
        } else {
            (x, y)
        };
        if let (Some((s, _)), true) = (side, x + w > r) {
            x = s - w;
        }
        (x, y) = (x.min(r - w).max(l), y.min(b - h).max(t));
        // Yang utama mengambil fokus supaya bisa dipakai dengan papan ketik, dan tertutup saat jendela lain dipilih.
        if let Ok(layer) = Layer::new("Menu KCG Notch", Level::Top, side.is_none()) {
            self.panels.push(Panel { layer, items, x, y, w, h, over: None, from: side.map_or(0, |s| s.1) });
            self.draw(self.panels.len() - 1);
            if let Some(p) = self.panels.last() {
                p.layer.show(true);
                if side.is_none() && !cfg!(test) {
                    p.layer.focus();
                }
            }
        }
    }
    /// Menyesuaikan anak menu panel ini dengan baris yang ditunjuk.
    fn unfold(&mut self, at: usize) {
        self.due = None;
        let Some(p) = self.panels.get(at) else { return };
        let open = self.panels.get(at + 1).map(|c| c.from);
        let found = p.over.and_then(|o| rows(&p.items).find(|r| r.0 == o)).filter(|r| !r.2.sub.is_empty());
        if open.is_some() && open == found.map(|r| r.0) {
            return;
        }
        let made = found.map(|(i, top, item)| (item.sub.clone(), p.x + p.w - 1, p.y + (top as f32 * self.k).round() as i32, (p.x, i)));
        self.panels.truncate(at + 1);
        if let Some((items, x, y, side)) = made {
            self.push(items, x, y, false, Some(side));
        }
    }
    fn select(&mut self, at: usize, over: Option<usize>) {
        if self.panels[at].over != over {
            self.panels[at].over = over;
            self.draw(at);
        }
    }
    /// Menjalankan baris yang ditunjuk, atau membuka anak menunya.
    fn run(&mut self, a: &mut App, at: usize, now: f64) {
        let p = &self.panels[at];
        let Some(i) = p.over.map(|i| p.items[i].clone()).filter(|i| !i.off) else { return };
        if !i.sub.is_empty() {
            self.unfold(at);
        } else if let Some(call) = i.call {
            self.close(a, now);
            a.order(call);
        }
    }
    fn key(&mut self, a: &mut App, k: VIRTUAL_KEY, now: f64) {
        let at = self.panels.len() - 1;
        let (items, over) = (&self.panels[at].items, self.panels[at].over);
        let (first, last) = (beside(items, None, 1), beside(items, None, -1));
        match k {
            VK_DOWN | VK_TAB => self.select(at, beside(items, over, 1)),
            VK_UP => self.select(at, beside(items, over, -1)),
            VK_HOME => self.select(at, first),
            VK_END => self.select(at, last),
            VK_RIGHT | VK_RETURN if over.is_some_and(|i| !items[i].sub.is_empty()) => {
                self.unfold(at);
                if at + 1 < self.panels.len() {
                    self.select(at + 1, Some(0));
                }
            }
            VK_RETURN => self.run(a, at, now),
            VK_LEFT | VK_ESCAPE if at > 0 => self.panels.truncate(at),
            VK_ESCAPE | VK_MENU | VK_F10 => self.close(a, now),
            _ => {}
        }
    }
    /// Huruf memilih baris berikutnya yang berawalan huruf itu; bila hanya satu, langsung dijalankan.
    fn letter(&mut self, a: &mut App, c: char, now: f64) {
        let at = self.panels.len() - 1;
        let (items, over) = (&self.panels[at].items, self.panels[at].over);
        let start = over.map_or(0, |i| i + 1);
        let found: Vec<usize> = (0..items.len()).map(|i| (start + i) % items.len()).filter(|i| items[*i].label.chars().next().is_some_and(|f| f.to_lowercase().eq(c.to_lowercase()))).collect();
        self.select(at, found.first().copied().or(over));
        if found.len() == 1 {
            self.run(a, at, now);
        }
    }
    fn draw(&mut self, at: usize) {
        let (k, Some(p)) = (self.k, self.panels.get_mut(at)) else { return };
        let soft = (SHADOW.len() as f32 * k).round() as i32;
        let Some(mut s) = p.layer.take(p.w + soft, p.h + soft) else { return };
        draw(&mut s, &p.items, p.over, k);
        p.layer.present(s, p.x, p.y, 1.0);
    }
    fn close(&mut self, a: &mut App, now: f64) {
        self.panels.clear();
        self.due = None;
        if std::mem::take(&mut self.held) {
            a.release(now);
        }
    }
    fn at(&self, panel: usize, x: i32, y: i32) -> Option<usize> {
        let (p, y) = (&self.panels[panel], y as f32 / self.k);
        rows(&p.items).find(|(_, top, i)| x < p.w && y >= *top as f32 && y < (top + i.tall()) as f32 && !i.line).map(|r| r.0)
    }
}

impl Part for Menu {
    fn name(&self) -> &'static str {
        "menu"
    }
    fn step(&mut self, a: &mut App, now: f64) {
        if let Some((at, _)) = self.due.filter(|d| now >= d.1) {
            self.unfold(at);
        }
        if self.panels.is_empty() || now - self.opened < 120.0 {
            return;
        }
        let (x, y) = window::cursor();
        let inside = self.panels.iter().any(|p| x >= p.x && y >= p.y && x < p.x + p.w && y < p.y + p.h);
        let pressed = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().any(|k| window::held_now(*k));
        // Selama menunya memegang fokus, Esc sudah sampai sebagai ketikan dan menutup satu tingkat saja.
        if pressed && !inside || window::held_now(VK_ESCAPE) && self.panels[0].layer.hwnd != window::foreground() {
            self.close(a, now);
        }
    }
    fn wake(&self, _a: &App, now: f64) -> Option<f64> {
        (!self.panels.is_empty()).then(|| self.due.map_or(now + 30.0, |d| d.1.min(now + 30.0)))
    }
    fn layer(&mut self, a: &mut App, id: isize, pane: Pane, now: f64) -> bool {
        let Some(at) = self.panels.iter().position(|p| p.layer.id() == id) else { return false };
        match pane {
            Pane::Move(x, y) => {
                let over = self.at(at, x, y);
                self.panels[at].layer.track();
                if over != self.panels[at].over {
                    self.select(at, over);
                    self.due = Some((at, now + window::menu_delay()));
                }
                if at > 0 {
                    // Sudah sampai di anak menunya: baris induknya kembali menyala.
                    self.select(at - 1, Some(self.panels[at].from));
                    self.due = self.due.filter(|d| d.0 >= at);
                }
            }
            Pane::Leave => {
                self.due = self.due.filter(|d| d.0 != at);
                self.select(at, self.panels.get(at + 1).map(|c| c.from));
            }
            Pane::Up(x, y) | Pane::Right(x, y) => {
                if let Some(i) = self.at(at, x, y) {
                    self.select(at, Some(i));
                    self.run(a, at, now);
                }
            }
            Pane::Key(k) => self.key(a, VIRTUAL_KEY(k), now),
            Pane::Char(c) => {
                if let Some(c) = char::from_u32(c.into()).filter(|c| !c.is_control()) {
                    self.letter(a, c, now);
                }
            }
            Pane::Blur if at == 0 => self.close(a, now),
            _ => {}
        }
        true
    }
}

/// Pilihan daya, sama di Menu Mulai, Dock, dan tempat lain.
pub fn power_items() -> Vec<Item> {
    [("\u{E72E}", "Kunci"), ("\u{E708}", "Tidur"), ("\u{F3B1}", "Keluar akun"), ("\u{E777}", "Mulai ulang"), ("\u{E7E8}", "Matikan")]
        .into_iter()
        .enumerate()
        .map(|(i, (icon, label))| Item { confirm: i > 1, ..Item::new(icon, crate::lang::t(label), ("app", "daya", i as i64)) })
        .collect()
}

impl App {
    /// Membuka menu di titik layar ini (piksel); `up` berarti ke kiri atas dari titiknya, untuk ikon di dekat jam.
    pub fn open_menu(&mut self, items: Vec<Item>, (x, y): (i32, i32), up: bool) {
        let now = self.now();
        self.with_part("menu", |p, a| {
            if let Some(m) = (p as &mut dyn Any).downcast_mut::<Menu>() {
                m.close(a, now);
                if items.is_empty() {
                    return;
                }
                m.k = window::monitors().iter().find(|m| x >= m.left && x < m.left + m.w && y >= m.top && y < m.top + m.h).map_or(1.0, |m| m.dpi);
                m.opened = now;
                m.held = a.notch_open();
                if m.held {
                    a.hold(true, now);
                }
                m.push(items, x, y, up, None);
            }
        });
    }
    pub fn menu_open(&self) -> bool {
        self.part::<Menu>().is_some_and(|m| !m.panels.is_empty())
    }
}

/// Satu panel dengan baris ini yang sedang ditunjuk, pada skala ini, untuk foto pembanding. Bayangannya tidak ikut.
#[cfg(test)]
pub fn photo(items: &[Item], over: Option<usize>, k: f32) -> Surface {
    let (w, h) = extent(items, k);
    let soft = (SHADOW.len() as f32 * k).round() as i32;
    let mut whole = Surface::new(w + soft, h + soft).unwrap();
    draw(&mut whole, items, over, k);
    let mut s = Surface::new(w, h).unwrap();
    let (from, wide) = (whole.pixels(), (w + soft) as usize * 4);
    s.pixels_mut().chunks_exact_mut(w as usize * 4).enumerate().for_each(|(y, row)| row.copy_from_slice(&from[y * wide..][..w as usize * 4]));
    s
}

#[cfg(test)]
mod tests {
    use super::{super::trial, *};

    fn sample() -> Vec<Item> {
        let quiet = || Item::new("", "Mode tenang", ("nampan", "tenang", 0));
        vec![quiet(), Item::group("", "Buka dengan", vec![Item::new("", "Klik", ("nampan", "buka", 1)), Item::new("", "Arahkan mouse", ("nampan", "buka", 0))]), Item::line(), Item { label: "Tutup".into(), ..quiet() }]
    }
    /// Panel yang terbuka, dan baris yang menyala di masing-masing.
    fn lit(a: &App) -> Vec<Option<usize>> {
        a.part::<Menu>().unwrap().panels.iter().map(|p| p.over).collect()
    }
    fn send(a: &mut App, at: usize, pane: Pane) {
        a.with::<Menu>(|m, a| {
            let id = m.panels[at].layer.id();
            m.layer(a, id, pane, 1000.0);
        });
    }

    #[test]
    fn anak_menu_terbuka_sesudah_jeda() {
        trial("menu-mouse", |a| {
            a.open_menu(sample(), (100, 100), false);
            let k = a.part::<Menu>().unwrap().k;
            let row = |i: i32| ((2 + 22 * i + 11) as f32 * k) as i32;
            send(a, 0, Pane::Move(40, row(1)));
            assert!(lit(a) == [Some(1)] && a.part::<Menu>().unwrap().due.is_some(), "belum terbuka");
            a.with::<Menu>(|m, _| m.unfold(0));
            let m = a.part::<Menu>().unwrap();
            let (root, sub) = (&m.panels[0], &m.panels[1]);
            assert_eq!((sub.x, sub.y), (root.x + root.w - 1, root.y + (24.0 * k).round() as i32));
            assert!(m.due.is_none());
            // Menyeberangi baris lain sebelum jedanya habis tidak menutup anak menunya.
            send(a, 0, Pane::Move(60, row(0)));
            send(a, 1, Pane::Move(5, row(0)));
            assert!(lit(a) == [Some(1), Some(0)] && a.part::<Menu>().unwrap().due.is_none_or(|d| d.0 == 1));
            send(a, 1, Pane::Up(5, row(0)));
            assert!(!a.menu_open() && a.set.trigger == crate::settings::NotchTrigger::Click);
        });
    }

    #[test]
    fn dipakai_dengan_papan_ketik() {
        trial("menu-ketik", |a| {
            let quiet = a.set.quiet_mode;
            a.open_menu(sample(), (100, 100), false);
            let keys = |a: &mut App, all: &[VIRTUAL_KEY]| all.iter().for_each(|k| send(a, 0, Pane::Key(k.0)));
            keys(a, &[VK_UP]);
            assert_eq!(lit(a), [Some(3)], "berputar dari atas ke bawah");
            keys(a, &[VK_UP]);
            assert_eq!(lit(a), [Some(1)], "garis pemisahnya dilewati");
            keys(a, &[VK_RIGHT, VK_DOWN]);
            assert_eq!(lit(a), [Some(1), Some(1)]);
            keys(a, &[VK_ESCAPE]);
            assert_eq!(lit(a), [Some(1)], "Esc menutup satu tingkat");
            keys(a, &[VK_HOME, VK_RETURN]);
            assert!(!a.menu_open() && a.set.quiet_mode != quiet);
            a.open_menu(sample(), (100, 100), false);
            send(a, 0, Pane::Char(b'b'.into()));
            assert_eq!(lit(a).len(), 2, "satu-satunya yang berawalan B langsung terbuka");
            keys(a, &[VK_LEFT]);
            send(a, 0, Pane::Blur);
            assert!(!a.menu_open());
        });
    }
}
