//! Mesin gambar murni Rust untuk Linux dan macOS, dengan perintah yang sama seperti mesin Direct2D di Windows.
//! Semua warnanya disimpan berurutan BGRA dan sudah dikalikan kepekatannya, persis seperti yang diminta layar.
use super::{
    Aids, Picture, Skin, Txt,
    words::{self, Layout, Shaped},
};
use crate::{
    ScrollId,
    geom::{Rect, rect},
    theme::{self, Color},
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    f32::consts::{PI, TAU},
    rc::Rc,
};
use tiny_skia as sk;

#[cfg(windows)]
pub use windows::core::{Error, Result};
#[cfg(windows)]
fn failed() -> Error {
    Error::from_hresult(windows::Win32::Foundation::E_FAIL)
}
#[cfg(not(windows))]
pub use super::memory::{Error, Result};
#[cfg(not(windows))]
fn failed() -> Error {
    Error
}


#[cfg(windows)]
use super::dib::{Surface, Target};
#[cfg(not(windows))]
use super::memory::Target;
#[cfg(not(windows))]
pub use super::memory::Surface;

/// Kotak potongan dalam piksel: kiri, atas, kanan, bawah.
type Edges = (f32, f32, f32, f32);
fn meet(a: Edges, b: Edges) -> Edges {
    (a.0.max(b.0), a.1.max(b.1), a.2.min(b.2), a.3.min(b.3))
}

#[derive(Default)]
struct Canvas {
    /// Yang terakhir sedang dilukis; yang di bawahnya menunggu digabungkan.
    layers: Vec<sk::Pixmap>,
    clips: Vec<Edges>,
    /// Topeng untuk potongan yang terakhir dipakai.
    mask: Option<(Edges, sk::Mask)>,
    at: (f32, f32, f32),
    target: Option<Target>,
}
impl Canvas {
    fn size(&self) -> (u32, u32) {
        self.layers.last().map_or((0, 0), |l| (l.width(), l.height()))
    }
    fn whole(&self) -> Edges {
        let (w, h) = self.size();
        (0.0, 0.0, w as f32, h as f32)
    }
    fn clip(&self) -> Edges {
        self.clips.last().copied().unwrap_or(self.whole())
    }
    fn edges(&self, r: Rect) -> Edges {
        let (k, x, y) = self.at;
        (r.x * k + x, r.y * k + y, r.right() * k + x, r.bottom() * k + y)
    }
    fn mask_for(&mut self, clip: Edges) {
        if self.mask.as_ref().is_some_and(|m| m.0 == clip && (m.1.width(), m.1.height()) == self.size()) {
            return;
        }
        let (w, h) = self.size();
        self.mask = sk::Mask::new(w, h).map(|mut m| {
            if let Some(r) = sk::Rect::from_ltrb(clip.0, clip.1, clip.2.max(clip.0), clip.3.max(clip.1)).filter(|r| r.width() > 0.0 && r.height() > 0.0) {
                m.fill_path(&sk::PathBuilder::from_rect(r), sk::FillRule::Winding, true, sk::Transform::identity());
            }
            (clip, m)
        });
    }
}

/// Warna tulisan: satu warna, atau berganti dari kiri ke kanan di antara dua letak piksel.
enum Ink {
    Plain(Color),
    Across(f32, f32, Color, Color),
}

/// Kepekatan tiap piksel sebuah lapisan: sama sepanjang baris, sama sepanjang kolom, atau berbeda-beda.
#[derive(Clone, Copy)]
enum Share<'a> {
    Rows(&'a dyn Fn(usize, usize) -> f32),
    Columns(&'a dyn Fn(usize, usize) -> f32),
    Each(&'a dyn Fn(usize, usize) -> f32),
}

pub struct Gfx {
    /// Tinggi dibanding lebar, selama isinya diregangkan oleh `stretched`.
    squeeze: Cell<f32>,
    canvas: RefCell<Canvas>,
    grains: RefCell<HashMap<i32, Rc<sk::Pixmap>>>,
    pub(super) aids: Aids,
    /// Piksel tiap satuan untuk membulatkan letak tulisan dan ikon, seperti di jendela versi C# yang memakai `UseLayoutRounding`: semua
    /// jendela selain notch, Dock, dan panel kecil. 0 berarti tidak dibulatkan; setiap `begin` mengembalikannya ke 0.
    pub grid: Cell<f32>,
    /// Kepekatan untuk semua yang dilukis berikutnya.
    pub alpha: Cell<f32>,
    /// Daftar yang isinya lebih tinggi dari tempatnya pada gambar terakhir, dan apakah ada yang baru berubah.
    pub long: RefCell<Vec<ScrollId>>,
    pub resized: Cell<bool>,
}

// Pelukisnya tidak peduli urutan warnanya, jadi merah dan biru cukup ditukar di sini.
fn shade(c: Color) -> sk::Color {
    let f = |v: f32| v.clamp(0.0, 1.0);
    sk::Color::from_rgba(f(c.b), f(c.g), f(c.r), f(c.a)).unwrap_or(sk::Color::TRANSPARENT)
}
fn stop(at: f32, c: Color) -> sk::GradientStop {
    sk::GradientStop::new(at, shade(c))
}
fn point(x: f32, y: f32) -> sk::Point {
    sk::Point::from_xy(x, y)
}

/// Lengkung elips dari sudut `from` sejauh `turn`, memakai kurva Bezier tiap seperempat putaran.
fn arc(p: &mut sk::PathBuilder, (cx, cy): (f32, f32), (rx, ry): (f32, f32), tilt: f32, from: f32, turn: f32) {
    let n = (turn.abs() / (PI / 2.0) - 1e-4).ceil().max(1.0);
    let (step, (ts, tc)) = (turn / n, tilt.sin_cos());
    let pull = 4.0 / 3.0 * (step / 4.0).tan();
    let place = |x: f32, y: f32| (cx + x * rx * tc - y * ry * ts, cy + x * rx * ts + y * ry * tc);
    for i in 0..n as i32 {
        let (a, b) = (from + step * i as f32, from + step * (i + 1) as f32);
        let ((sa, ca), (sb, cb)) = (a.sin_cos(), b.sin_cos());
        let (q1, q2, q3) = (place(ca - pull * sa, sa + pull * ca), place(cb + pull * sb, sb - pull * cb), place(cb, sb));
        p.cubic_to(q1.0, q1.1, q2.0, q2.1, q3.0, q3.1);
    }
}
/// Lengkung bergaya SVG: dari `a` ke `b` lewat elips berjari-jari ini.
fn arc_to(p: &mut sk::PathBuilder, a: (f32, f32), b: (f32, f32), (mut rx, mut ry): (f32, f32), tilt: f32, large: bool, sweep: bool) {
    if a == b || rx <= 0.0 || ry <= 0.0 {
        return p.line_to(b.0, b.1);
    }
    let (s, c) = tilt.sin_cos();
    let (hx, hy) = ((a.0 - b.0) / 2.0, (a.1 - b.1) / 2.0);
    let (x, y) = (c * hx + s * hy, c * hy - s * hx);
    let over = x * x / (rx * rx) + y * y / (ry * ry);
    if over > 1.0 {
        (rx, ry) = (rx * over.sqrt(), ry * over.sqrt());
    }
    let (rx2, ry2) = (rx * rx, ry * ry);
    let root = ((rx2 * ry2 - rx2 * y * y - ry2 * x * x) / (rx2 * y * y + ry2 * x * x)).max(0.0).sqrt() * if large == sweep { -1.0 } else { 1.0 };
    let (ox, oy) = (root * rx * y / ry, -root * ry * x / rx);
    let mid = (c * ox - s * oy + (a.0 + b.0) / 2.0, s * ox + c * oy + (a.1 + b.1) / 2.0);
    let (from, to) = (((y - oy) / ry).atan2((x - ox) / rx), ((-y - oy) / ry).atan2((-x - ox) / rx));
    let mut turn = to - from;
    if sweep && turn < 0.0 {
        turn += TAU;
    } else if !sweep && turn > 0.0 {
        turn -= TAU;
    }
    arc(p, mid, (rx, ry), tilt, from, turn);
}
fn rounded(r: Rect, radius: f32) -> Option<sk::Path> {
    let (w, h) = (r.w.max(0.0), r.h.max(0.0));
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let c = radius.min(w / 2.0).min(h / 2.0);
    if c <= 0.01 {
        return sk::Rect::from_xywh(r.x, r.y, w, h).map(sk::PathBuilder::from_rect);
    }
    let (right, bottom, k) = (r.x + w, r.y + h, c * (1.0 - 0.552_284_8));
    let mut p = sk::PathBuilder::new();
    p.move_to(r.x + c, r.y);
    p.line_to(right - c, r.y);
    p.cubic_to(right - k, r.y, right, r.y + k, right, r.y + c);
    p.line_to(right, bottom - c);
    p.cubic_to(right, bottom - k, right - k, bottom, right - c, bottom);
    p.line_to(r.x + c, bottom);
    p.cubic_to(r.x + k, bottom, r.x, bottom - k, r.x, bottom - c);
    p.line_to(r.x, r.y + c);
    p.cubic_to(r.x, r.y + k, r.x + k, r.y, r.x + c, r.y);
    p.close();
    p.finish()
}
fn ellipse(x: f32, y: f32, rx: f32, ry: f32) -> Option<sk::Path> {
    sk::Rect::from_xywh(x - rx, y - ry, rx * 2.0, ry * 2.0).filter(|r| r.width() > 0.0 && r.height() > 0.0).and_then(sk::PathBuilder::from_oval)
}

/// Garis bentuk dari perintah bergaya SVG.
fn trace(d: &str, x: f32, y: f32, k: f32) -> Option<sk::Path> {
    let spaced: String = d.chars().flat_map(|c| if c.is_ascii_alphabetic() { vec![' ', c, ' '] } else if c == ',' { vec![' '] } else { vec![c] }).collect();
    let mut words = spaced.split_whitespace().peekable();
    let mut p = sk::PathBuilder::new();
    let (mut at, mut what) = ((0.0f32, 0.0f32), 'M');
    while let Some(word) = words.peek() {
        if let Some(c) = word.chars().next().filter(char::is_ascii_alphabetic) {
            what = c;
            words.next();
            if c == 'Z' {
                p.close();
            }
            continue;
        }
        let mut n = || words.next().and_then(|w| w.parse::<f32>().ok()).unwrap_or(0.0);
        let round = (what == 'A').then(|| (n(), n(), n(), n() != 0.0, n() != 0.0));
        let real = |q: (f32, f32)| (x + q.0 * k, y + q.1 * k);
        let mut bend = || real((n(), n()));
        let bends = match what {
            'C' => (Some(bend()), Some(bend())),
            'Q' => (Some(bend()), None),
            _ => (None, None),
        };
        let before = at;
        at = match what {
            'H' => (n(), at.1),
            'V' => (at.0, n()),
            _ => (n(), n()),
        };
        let to = real(at);
        match round {
            Some((rx, ry, turn, large, sweep)) => arc_to(&mut p, real(before), to, (rx * k, ry * k), turn.to_radians(), large, sweep),
            None if what == 'M' => {
                p.move_to(to.0, to.1);
                what = 'L';
            }
            None => match bends {
                (Some(a), Some(b)) => p.cubic_to(a.0, a.1, b.0, b.1, to.0, to.1),
                (Some(a), None) => p.quad_to(a.0, a.1, to.0, to.1),
                _ => p.line_to(to.0, to.1),
            },
        }
    }
    p.finish()
}

impl Gfx {
    pub fn new() -> Result<Gfx> {
        Ok(Gfx { squeeze: Cell::new(1.0), aids: Aids::default(), grid: Cell::new(0.0), canvas: RefCell::default(), grains: RefCell::default(), alpha: Cell::new(1.0), long: RefCell::default(), resized: Cell::new(false) })
    }

    pub fn begin(&self, s: &Surface) -> Result<()> {
        self.take(s)?;
        if let Some(l) = self.canvas.borrow_mut().layers.last_mut() {
            l.data_mut().fill(0);
        }
        Ok(())
    }
    fn take(&self, s: &Surface) -> Result<()> {
        let mut c = self.canvas.borrow_mut();
        let size = sk::IntSize::from_wh(s.w as u32, s.h as u32).ok_or_else(failed)?;
        let (target, px) = Target::take(s);
        let layer = sk::Pixmap::from_vec(px, size).ok_or_else(failed)?;
        *c = Canvas { layers: vec![layer], at: (1.0, 0.0, 0.0), target: Some(target), mask: c.mask.take(), ..Default::default() };
        self.alpha.set(1.0);
        self.grid.set(0.0);
        Ok(())
    }
    pub fn end(&self) -> Result<()> {
        let mut c = self.canvas.borrow_mut();
        c.layers.truncate(1);
        if let (Some(l), Some(t)) = (c.layers.pop(), c.target.take()) {
            t.give(l.take());
        }
        c.clips.clear();
        Ok(())
    }
    /// Melukis ulang sebagian saja (dalam piksel); sisanya tetap seperti gambar sebelumnya. Ditutup dengan `end_part`.
    pub fn begin_part(&self, s: &Surface, r: Rect) -> Result<()> {
        self.take(s)?;
        let mut c = self.canvas.borrow_mut();
        let all = c.whole();
        let e = meet(all, (r.x.round(), r.y.round(), r.right().round(), r.bottom().round()));
        c.clips.push(e);
        let wide = c.size().0 as usize;
        if let (Some(l), true) = (c.layers.last_mut(), e.2 > e.0) {
            for y in e.1 as usize..e.3.max(e.1) as usize {
                l.data_mut()[(y * wide + e.0 as usize) * 4..(y * wide + e.2 as usize) * 4].fill(0);
            }
        }
        Ok(())
    }
    pub fn end_part(&self) -> Result<()> {
        self.end()
    }

    /// Skala dan geseran yang sedang dipakai.
    pub fn base(&self) -> (f32, f32, f32) {
        self.canvas.borrow().at
    }
    /// Skala dan geseran untuk semua yang dilukis berikutnya.
    pub fn place(&self, scale: f32, x: f32, y: f32) {
        self.canvas.borrow_mut().at = (scale, x, y);
    }
    /// Menggambar sesuatu yang disusun dari (0, 0), diperkecil `k` kali dan dipindah ke (x, y).
    pub fn zoomed(&self, k: f32, x: f32, y: f32, draw: impl FnOnce()) {
        let before = self.base();
        self.place(before.0 * k, before.1 + x * before.0, before.2 + y * before.0);
        // Yang sedang membesar atau mengecil tidak dibulatkan, supaya gerakannya halus.
        let grid = self.grid.replace(0.0);
        draw();
        self.grid.set(grid);
        self.canvas.borrow_mut().at = before;
    }
    pub fn clip(&self, r: Rect) {
        let mut c = self.canvas.borrow_mut();
        let e = meet(c.clip(), c.edges(r));
        c.clips.push(e);
    }
    pub fn unclip(&self) {
        self.canvas.borrow_mut().clips.pop();
    }

    fn lit(&self, c: Color) -> Color {
        c.fade(self.alpha.get())
    }
    fn plain(&self, c: Color) -> sk::Paint<'static> {
        sk::Paint { shader: sk::Shader::SolidColor(shade(self.lit(c))), ..Default::default() }
    }
    /// Melukis bidang atau garis, dengan topeng hanya bila melewati potongannya.
    fn paint(&self, path: Option<sk::Path>, paint: &sk::Paint, stroke: Option<&sk::Stroke>, rule: sk::FillRule) {
        let Some(path) = path else { return };
        let mut guard = self.canvas.borrow_mut();
        let c = &mut *guard;
        let (k, x, y) = c.at;
        let down = k * self.squeeze.get();
        let (b, more) = (path.bounds(), stroke.map_or(0.0, |s| s.width / 2.0) * k + 1.0);
        let area = (b.left() * k + x - more, b.top() * down + y - more, b.right() * k + x + more, b.bottom() * down + y + more);
        let (clip, all) = (c.clip(), c.whole());
        let seen = meet(area, clip);
        if seen.2 <= seen.0 || seen.3 <= seen.1 {
            return;
        }
        // Yang melewati tepi kanvasnya saja tidak butuh topeng.
        let inner = meet(area, all);
        let cut = inner.0 < clip.0 || inner.1 < clip.1 || inner.2 > clip.2 || inner.3 > clip.3;
        if cut {
            c.mask_for(clip);
        }
        let (Some(layer), mask) = (c.layers.last_mut(), c.mask.as_ref().filter(|_| cut).map(|m| &m.1)) else { return };
        let t = sk::Transform::from_row(k, 0.0, 0.0, down, x, y);
        match stroke {
            Some(s) => layer.stroke_path(&path, paint, s, t, mask),
            None => layer.fill_path(&path, paint, rule, t, mask),
        }
    }
    fn solid(&self, path: Option<sk::Path>, c: Color) {
        self.paint(path, &self.plain(c), None, sk::FillRule::Winding);
    }
    fn outline(&self, path: Option<sk::Path>, c: Color, width: f32, round: bool) {
        let (line_cap, line_join) = if round { (sk::LineCap::Round, sk::LineJoin::Round) } else { (sk::LineCap::Butt, sk::LineJoin::Miter) };
        self.paint(path, &self.plain(c), Some(&sk::Stroke { width, line_cap, line_join, ..Default::default() }), sk::FillRule::Winding);
    }

    pub fn fill(&self, r: Rect, radius: f32, c: Color) {
        self.solid(rounded(r, radius), c);
    }
    pub fn frame(&self, r: Rect, radius: f32, c: Color, width: f32) {
        self.outline(rounded(r, radius), c, width, false);
    }
    pub fn dot(&self, x: f32, y: f32, radius: f32, c: Color) {
        self.solid(ellipse(x, y, radius, radius), c);
    }
    pub fn circle(&self, x: f32, y: f32, radius: f32, c: Color, width: f32) {
        self.outline(ellipse(x, y, radius, radius), c, width, false);
    }
    pub fn oval(&self, x: f32, y: f32, rx: f32, ry: f32, c: Color) {
        self.solid(ellipse(x, y, rx, ry), c);
    }
    pub fn oval_ring(&self, x: f32, y: f32, rx: f32, ry: f32, c: Color, width: f32) {
        self.outline(ellipse(x, y, rx, ry), c, width, false);
    }
    pub fn line(&self, a: (f32, f32), b: (f32, f32), c: Color, width: f32) {
        self.curve(&[a, b], c, width);
    }
    /// Cincin berisi nilai 0 sampai 1.
    pub fn ring(&self, r: Rect, value: f32, c: Color, track: Color) {
        let width = (r.w * 0.11).max(2.5);
        let radius = (r.w - width) / 2.0;
        self.circle(r.cx(), r.cy(), radius, track, width);
        let value = value.clamp(0.0, 1.0);
        if value >= 0.999 {
            self.circle(r.cx(), r.cy(), radius, c, width);
        } else if value > 0.0 {
            let mut p = sk::PathBuilder::new();
            p.move_to(r.cx(), r.cy() - radius);
            arc(&mut p, (r.cx(), r.cy()), (radius, radius), 0.0, -PI / 2.0, value * TAU);
            self.outline(p.finish(), c, width, true);
        }
    }
    fn joined(points: &[(f32, f32)], close: bool) -> Option<sk::Path> {
        let [first, rest @ ..] = points else { return None };
        let mut p = sk::PathBuilder::new();
        p.move_to(first.0, first.1);
        rest.iter().for_each(|q| p.line_to(q.0, q.1));
        if close {
            p.close();
        }
        p.finish()
    }
    /// Garis lengkung melalui titik-titik, misalnya lintasan matahari.
    pub fn curve(&self, points: &[(f32, f32)], c: Color, width: f32) {
        self.outline(Gfx::joined(points, false), c, width, true);
    }
    /// Bidang bersudut banyak, misalnya daerah di bawah garis grafik.
    pub fn polygon(&self, points: &[(f32, f32)], c: Color) {
        self.solid(Gfx::joined(points, true), c);
    }

    fn radial(&self, glow: Rect, from: (f32, f32), stops: Vec<sk::GradientStop>) -> Option<sk::Shader<'static>> {
        // Lingkarannya dihitung di ruang satu satuan, lalu ditarik menjadi elips.
        let t = sk::Transform::from_row(glow.w / 2.0, 0.0, 0.0, glow.h / 2.0, glow.cx(), glow.cy());
        sk::RadialGradient::new(point((from.0 - 0.5) * 2.0, (from.1 - 0.5) * 2.0), 0.0, point(0.0, 0.0), 1.0, stops, sk::SpreadMode::Pad, t)
    }
    fn shaded(&self, path: Option<sk::Path>, shader: Option<sk::Shader>) {
        if let Some(shader) = shader {
            self.paint(path, &sk::Paint { shader, ..Default::default() }, None, sk::FillRule::Winding);
        }
    }
    /// Bola dengan cahaya yang memusat di `from` (bagian dari `glow`, 0 sampai 1), misalnya wajah bulan.
    pub fn ball(&self, x: f32, y: f32, radius: f32, glow: Rect, from: (f32, f32), colors: [(f32, Color); 3]) {
        self.shaded(ellipse(x, y, radius, radius), self.radial(glow, from, colors.map(|(at, c)| stop(at, self.lit(c))).to_vec()));
    }
    /// Cahaya bulat yang memudar ke tepinya; `colors` warna di tengah, di 45% jalannya, dan di tepinya.
    pub fn halo(&self, x: f32, y: f32, rx: f32, ry: f32, colors: [Color; 3]) {
        let stops = [0.0, 0.45, 1.0].into_iter().zip(colors).map(|(at, c)| stop(at, self.lit(c))).collect();
        self.shaded(ellipse(x, y, rx, ry), self.radial(rect(x - rx, y - ry, rx * 2.0, ry * 2.0), (0.5, 0.5), stops));
    }
    fn gradient(&self, colors: &[Color], from: (f32, f32), to: (f32, f32)) -> Option<sk::Shader<'static>> {
        let last = (colors.len().max(2) - 1) as f32;
        let stops = colors.iter().enumerate().map(|(i, c)| stop(i as f32 / last, self.lit(*c))).collect();
        sk::LinearGradient::new(point(from.0, from.1), point(to.0, to.1), stops, sk::SpreadMode::Pad, sk::Transform::identity())
    }
    /// Kotak bersudut bulat dengan beberapa warna berjajar miring; sudutnya dalam derajat.
    pub fn sweep(&self, r: Rect, radius: f32, colors: &[Color], angle: f32) {
        let (sin, cos) = angle.to_radians().sin_cos();
        self.shaded(rounded(r, radius), self.gradient(colors, (r.x, r.y), (r.x + r.w * cos, r.y + r.h * sin)));
    }
    /// Gradasi lurus menurut sebuah kotak: `from` dan `to` adalah bagian dari lebar dan tingginya.
    fn slope(&self, r: Rect, stops: &[(f32, Color)], from: (f32, f32), to: (f32, f32)) -> Option<sk::Shader<'static>> {
        let at = |p: (f32, f32)| point(r.x + r.w * p.0, r.y + r.h * p.1);
        let stops = stops.iter().map(|(p, c)| stop(*p, self.lit(*c))).collect();
        sk::LinearGradient::new(at(from), at(to), stops, sk::SpreadMode::Pad, sk::Transform::identity())
    }
    /// Kotak bersudut bulat dengan warna di beberapa letak sepanjang garis `from` ke `to`.
    pub fn blend(&self, r: Rect, radius: f32, stops: &[(f32, Color)], from: (f32, f32), to: (f32, f32)) {
        self.shaded(rounded(r, radius), self.slope(r, stops, from, to));
    }
    /// Garis tepi di sisi dalam kotaknya, dengan gradasi dari atas ke bawah.
    pub fn rim(&self, r: Rect, radius: f32, top: Color, bottom: Color, width: f32) {
        if let Some(shader) = self.slope(r, &[(0.0, top), (1.0, bottom)], (0.0, 0.0), (0.0, 1.0)) {
            self.paint(rounded(r.inset(width / 2.0, width / 2.0), radius), &sk::Paint { shader, ..Default::default() }, Some(&sk::Stroke { width, ..Default::default() }), sk::FillRule::Winding);
        }
    }
    /// Garis tepi setebal satu yang warnanya `near` di dekat sisi atas, atau sisi bawah bila `below`, lalu berubah menjadi `far` agak ke dalam.
    /// Keduanya berisi jaraknya dari sisi itu.
    pub fn lifted(&self, r: Rect, radius: f32, below: bool, near: (f32, Color), far: (f32, Color)) {
        let at = |d: f32| (r.x, if below { r.bottom() - d } else { r.y + d });
        if let Some(shader) = self.gradient(&[near.1, far.1], at(near.0), at(far.0)) {
            self.paint(rounded(r.inset(0.5, 0.5), radius), &sk::Paint { shader, ..Default::default() }, Some(&sk::Stroke { width: 1.0, ..Default::default() }), sk::FillRule::Winding);
        }
    }
    /// Cahaya atau bayangan bulat di dalam kotak ini; warnanya menurut jaraknya dari pusat.
    pub fn shine(&self, r: Rect, center: (f32, f32), radius: (f32, f32), stops: &[(f32, Color)]) {
        let round = rect(center.0 - radius.0, center.1 - radius.1, radius.0 * 2.0, radius.1 * 2.0);
        self.shaded(rounded(r, 0.0), self.radial(round, (0.5, 0.5), stops.iter().map(|(at, c)| stop(*at, self.lit(*c))).collect()));
    }
    /// Kotak bersudut bulat dengan gradasi dari atas ke bawah.
    pub fn fade_fill(&self, r: Rect, radius: f32, top: Color, bottom: Color) {
        self.shaded(rounded(r, radius), self.gradient(&[top, bottom], (r.x, r.y), (r.x, r.bottom())));
    }

    /// Menggambar isi `draw` dengan kepekatan yang berubah dari atas ke bawah; `stops` berisi letak dan kepekatannya.
    pub fn mask(&self, r: Rect, stops: &[(f32, f32)], draw: impl FnOnce(&Gfx)) {
        self.masked(r, false, stops, draw);
    }
    /// Sama, tetapi dari kiri ke kanan.
    pub fn mask_across(&self, r: Rect, stops: &[(f32, f32)], draw: impl FnOnce(&Gfx)) {
        self.masked(r, true, stops, draw);
    }
    fn masked(&self, r: Rect, across: bool, stops: &[(f32, f32)], draw: impl FnOnce(&Gfx)) {
        let e = self.canvas.borrow().edges(r);
        let (from, long) = if across { (e.0, e.2 - e.0) } else { (e.1, e.3 - e.1) };
        let share = move |x: usize, y: usize| {
            let at = ((if across { x } else { y }) as f32 + 0.5 - from) / long.max(0.01);
            let at = at.clamp(0.0, 1.0);
            let i = stops.partition_point(|s| s.0 <= at);
            match (i.checked_sub(1).and_then(|i| stops.get(i)), stops.get(i)) {
                (Some(a), Some(b)) => a.1 + (b.1 - a.1) * (at - a.0) / (b.0 - a.0).max(1e-6),
                (Some(a), None) | (None, Some(a)) => a.1,
                _ => 1.0,
            }
        };
        self.sheet(r, if across { Share::Columns(&share) } else { Share::Rows(&share) }, draw);
    }
    /// Menggambar isi `draw` hanya di bagian terang bulan: setengah lingkaran di sisi kanan atau kirinya, dengan batas setengah elips yang
    /// menjorok sejauh `across` dari tengahnya.
    pub fn moonlit(&self, (x, y): (f32, f32), radius: f32, across: f32, right: bool, draw: impl FnOnce(&Gfx)) {
        let (top, bottom) = ((x, y - radius), (x, y + radius));
        let mut p = sk::PathBuilder::new();
        p.move_to(top.0, top.1);
        arc_to(&mut p, top, bottom, (radius, radius), 0.0, false, right);
        arc_to(&mut p, bottom, top, (across.abs().max(0.01), radius), 0.0, false, (across > 0.0) != right);
        p.close();
        self.within(rect(x - radius, y - radius, 2.0 * radius, 2.0 * radius), p.finish(), 1.0, draw);
    }
    /// Menggambar isi `draw` sebagai satu lapisan dengan kepekatan `share`, dipotong menurut kotak bersudut bulat ini.
    pub fn layer(&self, r: Rect, radius: f32, share: f32, draw: impl FnOnce(&Gfx)) {
        self.within(r, (radius > 0.0).then(|| rounded(r, radius)).flatten(), share, draw);
    }
    fn within(&self, r: Rect, shape: Option<sk::Path>, share: f32, draw: impl FnOnce(&Gfx)) {
        let ((k, x, y), size) = (self.base(), self.canvas.borrow().size());
        let shape = shape.and_then(|p| {
            let mut m = sk::Mask::new(size.0, size.1)?;
            m.fill_path(&p, sk::FillRule::Winding, true, sk::Transform::from_row(k, 0.0, 0.0, k, x, y));
            Some(m)
        });
        match shape {
            Some(m) => self.sheet(r, Share::Each(&|x, y| f32::from(m.data()[y * size.0 as usize + x]) / 255.0 * share), draw),
            None => self.sheet(r, Share::Rows(&|_, _| share), draw),
        }
    }
    /// Menggambar di lembar kosong, lalu menumpuknya dengan kepekatan menurut letak pikselnya.
    fn sheet(&self, r: Rect, share: Share, draw: impl FnOnce(&Gfx)) {
        self.clip(r);
        let size = self.canvas.borrow().size();
        let Some(fresh) = sk::Pixmap::new(size.0, size.1) else {
            draw(self);
            return self.unclip();
        };
        self.canvas.borrow_mut().layers.push(fresh);
        draw(self);
        {
            let mut c = self.canvas.borrow_mut();
            let seen = c.clip();
            if let Some(top) = c.layers.pop()
                && let Some(under) = c.layers.last_mut()
            {
                let (x0, x1) = (seen.0.floor().max(0.0) as usize, seen.2.ceil().clamp(0.0, size.0 as f32) as usize);
                let (y0, y1) = (seen.1.floor().max(0.0) as usize, seen.3.ceil().clamp(0.0, size.1 as f32) as usize);
                let row = size.0 as usize * 4;
                let of = |v: f32| (v * 256.0) as u32;
                let columns: Vec<u32> = if let Share::Columns(f) = share { (x0..x1.max(x0)).map(|x| of(f(x, 0))).collect() } else { vec![] };
                let (src, dst) = (top.data(), under.data_mut());
                for y in y0..y1.max(y0) {
                    let all = if let Share::Rows(f) = share { of(f(0, y)) } else { 0 };
                    for x in x0..x1 {
                        let i = y * row + x * 4;
                        if src[i + 3] == 0 {
                            continue;
                        }
                        let part = match share {
                            Share::Rows(_) => all,
                            Share::Columns(_) => columns[x - x0],
                            Share::Each(f) => of(f(x, y)),
                        };
                        over(&mut dst[i..i + 4], &src[i..i + 4], part);
                    }
                }
            }
        }
        self.unclip();
    }
    /// Seperti `zoomed`, tetapi lebar dan tingginya boleh diregangkan berbeda. Yang diregangkan hanya bentuknya, bukan tulisan.
    pub fn stretched(&self, r: Rect, from: (f32, f32), draw: impl FnOnce()) {
        let before = self.base();
        let (kx, ky) = (r.w / from.0, r.h / from.1);
        self.place(before.0 * kx, before.1 + r.x * before.0, before.2 + r.y * before.0);
        let squeeze = self.squeeze.replace(ky / kx);
        draw();
        self.squeeze.set(squeeze);
        self.canvas.borrow_mut().at = before;
    }

    /// Latar notch: kaca, warna, warna sampul, lalu butiran, semuanya dalam bentuk yang sama.
    pub fn notch(&self, r: Rect, progress: f32, skin: &Skin) {
        let lerp = |a: f32, b: f32| a + (b - a) * progress;
        let path = if skin.floating {
            rounded(r, lerp(skin.closed / 2.0, 30.0).max(0.0))
        } else {
            // Tepi atas menempel ke layar lewat lengkung cekung, sudut bawah membulat.
            let (shoulder, c) = (lerp(7.0, 14.0).min(r.h / 2.0), lerp(13.0, 28.0).min(r.h / 2.0));
            let mut p = sk::PathBuilder::new();
            p.move_to(r.x - shoulder, 0.0);
            p.quad_to(r.x, 0.0, r.x, shoulder);
            p.line_to(r.x, r.h - c);
            arc(&mut p, (r.x + c, r.h - c), (c, c), 0.0, PI, -PI / 2.0);
            p.line_to(r.right() - c, r.h);
            arc(&mut p, (r.right() - c, r.h - c), (c, c), 0.0, PI / 2.0, -PI / 2.0);
            p.line_to(r.right(), shoulder);
            p.quad_to(r.right(), 0.0, r.right() + shoulder, 0.0);
            p.close();
            p.finish()
        };
        if let Some((pic, at)) = skin.glass {
            self.brushed(path.clone(), pic, at);
        }
        if skin.top == skin.bottom {
            self.solid(path.clone(), skin.top);
        } else {
            self.shaded(path.clone(), self.gradient(&[skin.top, skin.bottom], (r.x + r.w * 0.35, r.y), (r.x + r.w * 0.65, r.bottom())));
        }
        if let Some(glow) = skin.glow {
            self.shaded(path.clone(), self.gradient(&[glow.fade(0.3), glow], (r.x + r.w * 0.3, r.y), (r.x + r.w * 0.7, r.bottom())));
        }
        if skin.grain > 0
            && let Some(g) = self.grain(skin.grain)
        {
            let shader = sk::Pattern::new((*g).as_ref(), sk::SpreadMode::Repeat, sk::FilterQuality::Bilinear, self.alpha.get(), sk::Transform::from_scale(0.8, 0.8));
            self.shaded(path.clone(), Some(shader));
        }
        if skin.glass.is_some() {
            self.shaded(path, self.gradient(&[theme::rgba(0xFFFFFF, 38), theme::rgba(0xFFFFFF, 12)], (r.x + r.w * 0.2, r.y), (r.x + r.w * 0.8, r.bottom())));
        }
    }

    /// Bidang dari perintah bergaya SVG (M, L, H, V, A, C, Q, Z, koordinat mutlak), digeser ke (x, y) lalu diskalakan `k`.
    pub fn shape(&self, d: &str, x: f32, y: f32, k: f32, c: Color) {
        self.paint(trace(d, x, y, k), &self.plain(c), None, sk::FillRule::EvenOdd);
    }
    /// Sama, tetapi diisi gradasi menurut kotak yang melingkupi bidangnya.
    pub fn blend_shape(&self, d: &str, stops: &[(f32, Color)], from: (f32, f32), to: (f32, f32)) {
        let Some(path) = trace(d, 0.0, 0.0, 1.0) else { return };
        let b = path.compute_tight_bounds().unwrap_or(path.bounds());
        if let Some(shader) = self.slope(rect(b.left(), b.top(), b.width(), b.height()), stops, from, to) {
            self.paint(Some(path), &sk::Paint { shader, ..Default::default() }, None, sk::FillRule::EvenOdd);
        }
    }
    /// Logo HanzDeck: huruf H dari tujuh ubin, selebar `w`.
    pub fn logo(&self, x: f32, y: f32, w: f32, c: Color) {
        let k = w / 20.0;
        for (column, row) in [(0, 0), (0, 1), (0, 2), (1, 1), (2, 0), (2, 1), (2, 2)] {
            self.fill(rect(x + column as f32 * 7.0 * k, y + row as f32 * 7.0 * k, 6.0 * k, 6.0 * k), 1.5 * k, c);
        }
    }

    /// Butiran halus; bintik terang dan gelapnya sama banyak, jadi warna latarnya tidak bergeser.
    fn grain(&self, percent: i32) -> Option<Rc<sk::Pixmap>> {
        const SIDE: u32 = 160;
        if let Some(g) = self.grains.borrow().get(&percent) {
            return Some(g.clone());
        }
        let mut seed = 0x9E37_79B9u32;
        let mut random = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f32 / u32::MAX as f32
        };
        let pixels: Vec<u8> = (0..SIDE * SIDE)
            .flat_map(|_| {
                let a = (random() * random() * 1.3 * percent as f32).min(255.0) as u8;
                let shade = if random() < 0.5 { a } else { 0 };
                [shade, shade, shade, a]
            })
            .collect();
        let made = Rc::new(sk::Pixmap::from_vec(pixels, sk::IntSize::from_wh(SIDE, SIDE)?)?);
        self.grains.borrow_mut().insert(percent, made.clone());
        Some(made)
    }
    /// Mengisi bentuknya dengan gambar yang memenuhi kotak `r`, dipotong di tengah bila perbandingannya berbeda.
    fn brushed(&self, path: Option<sk::Path>, pic: &Picture, r: Rect) {
        let Some(from) = sk::PixmapRef::from_bytes(&pic.pixels, pic.w, pic.h) else { return };
        let k = (r.w / pic.w as f32).max(r.h / pic.h as f32);
        let t = sk::Transform::from_row(k, 0.0, 0.0, k, r.cx() - pic.w as f32 * k / 2.0, r.cy() - pic.h as f32 * k / 2.0);
        self.shaded(path, Some(sk::Pattern::new(from, sk::SpreadMode::Pad, sk::FilterQuality::Bilinear, self.alpha.get(), t)));
    }
    /// Gambar bersudut bulat yang memenuhi kotaknya.
    pub fn picture(&self, pic: &Picture, r: Rect, radius: f32) {
        self.brushed(rounded(r, radius), pic, r);
    }
    /// Alas Dock, bar, dan widget: kaca dari wallpaper yang diburamkan, atau warna polos, dengan dua garis tipis di tepinya.
    /// `screen` letak layarnya menurut jendela ini, supaya kacanya tepat di atas wallpaper aslinya.
    pub fn plate(&self, r: Rect, radius: f32, glass: Option<(&Picture, Rect)>, tint: Color, light: bool, border: bool) {
        let radius = radius.min(r.h / 2.0);
        if let Some((pic, screen)) = glass {
            self.brushed(rounded(r, radius), pic, screen);
        }
        self.fill(r, radius, tint);
        if border {
            // Gelap di luar supaya lepas dari latar terang, terang di dalam seperti tepi kaca.
            if radius > 0.0 {
                self.frame(r.inset(-0.5, -0.5), radius + 0.5, theme::BLACK.fade(if light { 0.15 } else { 0.36 }), 1.0);
            }
            self.frame(r.inset(0.5, 0.5), (radius - 0.5).max(0.0), theme::WHITE.fade(if light { 0.55 } else { 0.18 }), 1.0);
        }
    }
    pub fn forget_pictures(&self) {}

    // ---------------------------------------------------------------- tulisan

    /// Menata teks dalam kotak. Yang tidak muat diakhiri elipsis, kecuali teks yang boleh turun baris.
    pub fn layout(&self, text: &str, t: &Txt, w: f32, h: f32) -> Result<Layout> {
        Ok(Layout::new(text, t, w, h))
    }
    pub fn text(&self, text: &str, r: Rect, t: Txt) {
        if text.is_empty() || r.w <= 0.0 {
            return;
        }
        let shaped = words::fonts().borrow_mut().quick(text, &t, r.w + self.spare(&t), r.h);
        let (x, y) = if self.grid.get() == 0.0 { (r.x, r.y) } else { self.nudge(shaped.frame(), r, &t) };
        self.write(&shaped, x, y, &Ink::Plain(t.color));
    }
    pub fn draw(&self, l: &Layout, x: f32, y: f32, c: Color) {
        self.write(&l.shaped(), x, y, &Ink::Plain(c));
    }
    /// Teks yang menyala bertahap dari kiri: penuh sampai `edge`, lalu meredup ke `rest` sejauh `soft`.
    pub fn sung(&self, l: &Layout, x: f32, y: f32, c: Color, edge: f32, soft: f32, rest: f32) {
        self.write(&l.shaped(), x, y, &Ink::Across(x + edge, x + edge + soft, c, c.fade(rest)));
    }
    /// Sama, untuk tulisan dari kanan ke kiri: menyala dari kanan sampai `edge`.
    pub fn sung_back(&self, l: &Layout, x: f32, y: f32, c: Color, edge: f32, soft: f32, rest: f32) {
        self.write(&l.shaped(), x, y, &Ink::Across(x + edge, x + edge + soft, c.fade(rest), c));
    }

    fn write(&self, s: &Shaped, x: f32, y: f32, ink: &Ink) {
        let alpha = self.alpha.get();
        let fonts = words::fonts();
        let mut lines: Vec<Rect> = vec![];
        {
            let mut guard = self.canvas.borrow_mut();
            let c = &mut *guard;
            let (k, dx, dy) = c.at;
            let clip = meet(c.clip(), c.whole());
            let wide = c.size().0 as usize;
            let Some(layer) = c.layers.last_mut() else { return };
            let px = layer.data_mut();
            let tint = |c: Color| [c.b, c.g, c.r, c.a * alpha].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u32);
            let ink = match ink {
                Ink::Plain(c) => (0.0, 0.0, tint(*c), tint(*c)),
                Ink::Across(a, b, from, to) => (a * k + dx, b * k + dx, tint(*from), tint(*to)),
            };
            let mut fonts = fonts.borrow_mut();
            for row in &s.rows {
                // Garis dasarnya tepat di batas piksel, supaya hurufnya tidak berbayang ke atas dan ke bawah.
                let base = ((y + row.top + row.base) * k + dy).round();
                let line = (y + row.top) * k + dy;
                if line > clip.3 || line + row.tall * k < clip.1 {
                    continue;
                }
                for g in &row.glyphs {
                    let at = (x + row.x + g.x + g.dx) * k + dx;
                    if at > clip.2 + g.size * k || at + g.w * k + g.size * k < clip.0 {
                        continue;
                    }
                    let quarter = (at * 4.0).round();
                    let (left, part) = ((quarter / 4.0).floor(), quarter.rem_euclid(4.0) as u8);
                    if let Some(stamp) = fonts.stamp(g, k, part) {
                        let (sx, sy) = (left as i32 + stamp.left, (base - g.dy * k).round() as i32 - stamp.top);
                        blit(px, wide, clip, &stamp, (sx, sy), &ink);
                    }
                    if g.under() {
                        // Garis bawah huruf yang bersebelahan disambung menjadi satu.
                        if let Some(l) = lines.last_mut().filter(|l: &&mut Rect| (l.right() - (x + row.x + g.x)).abs() < 0.5) {
                            l.w += g.w;
                            continue;
                        }
                        lines.push(rect(x + row.x + g.x, y + row.top + row.base + g.size * 0.09, g.w, (g.size * 0.055).max(0.8)));
                    }
                }
            }
        }
        let color = match ink {
            Ink::Plain(c) | Ink::Across(_, _, c, _) => *c,
        };
        lines.into_iter().for_each(|r| self.fill(r, 0.0, color));
    }

    /// Lebar dan tinggi yang dibutuhkan teks.
    pub fn measure(&self, text: &str, t: Txt, w: f32) -> (f32, f32) {
        words::fonts().borrow_mut().quick(text, &Txt { align: super::Align::Left, top: true, ..t }, w, 1e4).size()
    }
    /// Lebar teks satu baris setelah dipotong dengan elipsis supaya muat di `most`.
    pub fn fitted(&self, text: &str, t: Txt, most: f32) -> f32 {
        (words::fonts().borrow_mut().quick(text, &Txt { align: super::Align::Left, wrap: false, ..t }, most, 100.0).ink() + 0.1).min(most)
    }
    /// Lebar teks satu baris, dengan sedikit kelonggaran supaya tidak terpotong di kotak selebar ini.
    pub fn width(&self, text: &str, t: Txt) -> f32 {
        self.measure(text, Txt { wrap: false, ..t }, 10_000.0).0 + 0.1
    }
}

/// Menumpuk piksel `src` di atas `dst` dengan kepekatan `share` dari 256.
fn over(dst: &mut [u8], src: &[u8], share: u32) {
    let keep = 255 - u32::from(src[3]) * share / 256;
    for (d, s) in dst.iter_mut().zip(src) {
        *d = (u32::from(*s) * share / 256 + (u32::from(*d) * keep + 127) / 255).min(255) as u8;
    }
}

fn blit(px: &mut [u8], wide: usize, clip: Edges, s: &words::Stamp, (x, y): (i32, i32), ink: &(f32, f32, [u32; 4], [u32; 4])) {
    // Bagian piksel yang masih di dalam potongan, untuk tepi potongan yang tidak bulat.
    let inside = |at: i32, a: f32, b: f32| ((at as f32 + 1.0).min(b) - (at as f32).max(a)).clamp(0.0, 1.0);
    let (x0, x1) = (x.max(clip.0.floor() as i32), (x + s.w).min(clip.2.ceil() as i32));
    let (y0, y1) = (y.max(clip.1.floor() as i32), (y + s.h).min(clip.3.ceil() as i32));
    for py in y0..y1 {
        let down = inside(py, clip.1, clip.3);
        for qx in x0..x1 {
            let (i, at) = (((py - y) * s.w + qx - x) as usize, (py as usize * wide + qx as usize) * 4);
            let part = (down * inside(qx, clip.0, clip.2) * 256.0) as u32;
            if s.color {
                over(&mut px[at..at + 4], &s.data[i * 4..i * 4 + 4], part * ink.2[3] / 255);
                continue;
            }
            let cover = u32::from(s.data[i]) * part / 256;
            if cover == 0 {
                continue;
            }
            let c = if ink.0 == ink.1 {
                ink.2
            } else {
                let t = (((qx as f32 + 0.5 - ink.0) / (ink.1 - ink.0)).clamp(0.0, 1.0) * 256.0) as u32;
                std::array::from_fn(|n| (ink.2[n] * (256 - t) + ink.3[n] * t) / 256)
            };
            let a = c[3] * cover / 255;
            for n in 0..3 {
                px[at + n] = ((c[n] * a + u32::from(px[at + n]) * (255 - a) + 127) / 255) as u8;
            }
            px[at + 3] = (a + (u32::from(px[at + 3]) * (255 - a) + 127) / 255).min(255) as u8;
        }
    }
}
