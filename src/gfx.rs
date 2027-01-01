//! Menggambar dengan Direct2D perangkat lunak ke bitmap di memori.
//! Kartu grafis sengaja tidak dipakai: drivernya sendiri memakan puluhan MB di setiap proses yang membukanya.
use crate::{geom::Rect, theme::Color};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::*,
        },
    },
    core::*,
};
use windows_numerics::{Matrix3x2, Vector2};

pub const fn v(x: f32, y: f32) -> Vector2 {
    Vector2 { x, y }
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
/// Jenis huruf: untuk layar besar seperti notch, untuk tulisan kecil seperti di jendela pengaturan, Segoe UI biasa, dan tulisan tangan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    Display,
    Text,
    Classic,
    Script,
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
    pub fn flush(self) -> Txt {
        Txt { flush: true, ..self }
    }
    /// Arah bacanya menurut isinya, untuk tulisan milik pengguna seperti judul lagu dan catatan.
    pub fn own(self, text: &str) -> Txt {
        Txt { back: crate::core::chat::from_right(text), ..self }
    }
    /// Angka besar seperti jam di Beranda: sama lebar, setengah tebal, dengan tinggi baris sendiri.
    pub fn clock(size: f32, line: f32, color: Color) -> Txt {
        Txt { weight: 600, digits: true, line: Line::Block(line), ..Txt::new(size, color) }
    }
    pub fn line(self, line: Line) -> Txt {
        Txt { line, ..self }
    }
    /// Memakai Segoe UI Variable Text, huruf isi jendela biasa.
    pub const fn small(self) -> Txt {
        Txt { face: Face::Text, ..self }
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

/// Bitmap di memori yang dikirim ke layar.
pub struct Surface {
    pub dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    pub w: i32,
    pub h: i32,
    bits: *mut u8,
}

impl Surface {
    pub fn new(w: i32, h: i32) -> Result<Surface> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let old = SelectObject(dc, bitmap.into());
            Ok(Surface { dc, bitmap, old, w, h, bits: bits.cast() })
        }
    }

    /// Isi pikselnya (BGRA), baris atas lebih dulu.
    pub fn pixels(&self) -> &[u8] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts(self.bits, self.w as usize * self.h as usize * 4)
        }
    }
    pub fn pixels_mut(&mut self) -> &mut [u8] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, self.w as usize * self.h as usize * 4)
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

type Format = (IDWriteTextFormat, IDWriteInlineObject);
/// Nomor gambar, salinannya di sasaran, dan besarnya dalam byte.
type Kept = (u64, ID2D1Bitmap, usize);
/// Batas semua salinan gambar yang dipertahankan: cukup untuk semua ikon Dock sekaligus.
const KEPT: usize = 3_000_000;

pub struct Gfx {
    factory: ID2D1Factory,
    write: IDWriteFactory,
    target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    round: ID2D1StrokeStyle,
    tabular: IDWriteTypography,
    fonts: [HSTRING; 4],
    icon_font: HSTRING,
    formats: RefCell<HashMap<(bool, Face, u16, u32), Format>>,
    pictures: RefCell<Vec<Kept>>,
    /// Bayangan yang sudah dibuat, menurut ukuran kotak, lengkung, dan pudarnya.
    shadows: RefCell<HashMap<[u32; 4], Picture>>,
    /// Gambar yang sudah dikecilkan, beserta nomor gambar aslinya.
    shrunk: RefCell<Vec<(u64, std::sync::Arc<Picture>)>>,
    /// Kepekatan untuk semua yang dilukis berikutnya.
    pub alpha: Cell<f32>,
    /// Piksel tiap satuan untuk membulatkan letak tulisan dan ikon, seperti di jendela versi C# yang memakai `UseLayoutRounding`: semua
    /// jendela selain notch, Dock, dan panel kecil. 0 berarti tidak dibulatkan; setiap `begin` mengembalikannya ke 0.
    pub grid: Cell<f32>,
    /// Daftar yang isinya lebih tinggi dari tempatnya pada gambar terakhir, dan apakah ada yang baru berubah.
    pub long: RefCell<Vec<crate::ScrollId>>,
    pub resized: Cell<bool>,
}

fn lines_of(l: &IDWriteTextLayout) -> Vec<DWRITE_LINE_METRICS> {
    let mut n = 0;
    let _ = unsafe { l.GetLineMetrics(None, &mut n) };
    let mut all = vec![DWRITE_LINE_METRICS::default(); n as usize];
    let _ = unsafe { l.GetLineMetrics(Some(&mut all), &mut n) };
    all
}
/// Jumlah baris yang utuh di tempat setinggi `most`, paling sedikit satu.
fn rows_in(lines: &[DWRITE_LINE_METRICS], most: f32) -> usize {
    let mut room = most + 0.1;
    let fit = lines.iter().take_while(|m| {
        room -= m.height;
        room >= 0.0
    });
    fit.count().clamp(lines.len().min(1), lines.len())
}

impl Gfx {
    pub fn new() -> Result<Gfx> {
        crate::win::keep_com();
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            })?;
            let brush = target.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?;
            let round = factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 1.0, ..Default::default() },
                None,
            )?;
            let tabular = write.CreateTypography()?;
            tabular.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, parameter: 1 })?;
            let mut fonts = None;
            write.GetSystemFontCollection(&mut fonts, false)?;
            let fonts = fonts.ok_or_else(Error::empty)?;
            let pick = |names: [&str; 2]| {
                let (mut at, mut found) = (0, FALSE);
                let first = HSTRING::from(names[0]);
                let _ = fonts.FindFamilyName(&first, &mut at, &mut found);
                if found.as_bool() { first } else { HSTRING::from(names[1]) }
            };
            Ok(Gfx {
                fonts: [pick(["Segoe UI Variable Display", "Segoe UI"]), pick(["Segoe UI Variable Text", "Segoe UI"]), HSTRING::from("Segoe UI"), pick(["Segoe Script", "Segoe UI"])],
                icon_font: pick(["Segoe Fluent Icons", "Segoe MDL2 Assets"]),
                factory,
                write,
                target,
                brush,
                round,
                tabular,
                formats: Default::default(),
                pictures: Default::default(),
                shadows: Default::default(),
                shrunk: Default::default(),
                alpha: Cell::new(1.0),
                grid: Cell::new(0.0),
                long: Default::default(),
                resized: Cell::new(false),
            })
        }
    }

    pub fn begin(&self, s: &Surface) -> Result<()> {
        unsafe {
            self.target.BindDC(s.dc, &RECT { left: 0, top: 0, right: s.w, bottom: s.h })?;
            self.target.BeginDraw();
            self.target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            self.target.Clear(Some(&D2D1_COLOR_F::default()));
        }
        self.alpha.set(1.0);
        self.grid.set(0.0);
        Ok(())
    }
    pub fn end(&self) -> Result<()> {
        unsafe { self.target.EndDraw(None, None) }
    }

    /// Melukis ulang sebagian saja (dalam piksel); sisanya tetap seperti gambar sebelumnya. Ditutup dengan `end_part`.
    pub fn begin_part(&self, s: &Surface, r: Rect) -> Result<()> {
        unsafe {
            self.target.BindDC(s.dc, &RECT { left: 0, top: 0, right: s.w, bottom: s.h })?;
            self.target.BeginDraw();
            self.target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            self.target.SetTransform(&Matrix3x2::identity());
            self.target.PushAxisAlignedClip(&area(r), D2D1_ANTIALIAS_MODE_ALIASED);
            self.target.Clear(Some(&D2D1_COLOR_F::default()));
        }
        self.alpha.set(1.0);
        self.grid.set(0.0);
        Ok(())
    }
    pub fn end_part(&self) -> Result<()> {
        self.unclip();
        self.end()
    }
    /// Skala dan geseran yang sedang dipakai.
    pub fn base(&self) -> (f32, f32, f32) {
        let mut m = Matrix3x2::identity();
        unsafe { self.target.GetTransform(&mut m) };
        (m.m11, m.m31, m.m32)
    }
    /// Dibulatkan ke piksel terdekat bila jendelanya memakai pembulatan.
    pub fn snap(&self, v: f32) -> f32 {
        match self.grid.get() {
            0.0 => v,
            k => (v * k).round_ties_even() / k,
        }
    }
    /// Kotak sebesar ini di tengah `r`, dengan letak yang dibulatkan bila perlu.
    pub fn middle(&self, r: Rect, w: f32, h: f32) -> Rect {
        crate::geom::rect(r.x + self.snap((r.w - self.snap(w)) / 2.0), r.y + self.snap((r.h - self.snap(h)) / 2.0), w, h)
    }
    /// Teks yang menyala bertahap dari kiri: penuh sampai `edge`, lalu meredup ke `rest` sejauh `soft`.
    pub fn sung(&self, l: &IDWriteTextLayout, x: f32, y: f32, c: Color, edge: f32, soft: f32, rest: f32) {
        if let Some(b) = self.gradient(c, c.fade(rest), (x + edge, 0.0), (x + edge + soft, 0.0)) {
            unsafe { self.target.DrawTextLayout(v(x, y), l, &b, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT) }
        }
    }

    /// Sama, untuk tulisan dari kanan ke kiri: menyala dari kanan sampai `edge`.
    pub fn sung_back(&self, l: &IDWriteTextLayout, x: f32, y: f32, c: Color, edge: f32, soft: f32, rest: f32) {
        if let Some(b) = self.gradient(c.fade(rest), c, (x + edge, 0.0), (x + edge + soft, 0.0)) {
            unsafe { self.target.DrawTextLayout(v(x, y), l, &b, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT) }
        }
    }

    /// Skala dan geseran untuk semua yang dilukis berikutnya.
    pub fn place(&self, scale: f32, x: f32, y: f32) {
        unsafe { self.target.SetTransform(&Matrix3x2 { m11: scale, m12: 0.0, m21: 0.0, m22: scale, m31: x, m32: y }) }
    }
    /// Menggambar sesuatu yang disusun dari (0, 0), diperkecil `k` kali dan dipindah ke (x, y).
    pub fn zoomed(&self, k: f32, x: f32, y: f32, draw: impl FnOnce()) {
        let mut m = Matrix3x2::default();
        unsafe { self.target.GetTransform(&mut m) };
        self.place(m.m11 * k, m.m31 + x * m.m11, m.m32 + y * m.m22);
        // Yang sedang membesar atau mengecil tidak dibulatkan, supaya gerakannya halus.
        let grid = self.grid.replace(0.0);
        draw();
        self.grid.set(grid);
        unsafe { self.target.SetTransform(&m) };
    }
    pub fn clip(&self, r: Rect) {
        unsafe { self.target.PushAxisAlignedClip(&area(r), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) }
    }
    pub fn unclip(&self) {
        unsafe { self.target.PopAxisAlignedClip() }
    }

    fn ink(&self, c: Color) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&D2D1_COLOR_F { r: c.r, g: c.g, b: c.b, a: c.a * self.alpha.get() }) };
        &self.brush
    }

    pub fn fill(&self, r: Rect, radius: f32, c: Color) {
        let radius = radius.min(r.w / 2.0).min(r.h / 2.0);
        unsafe { self.target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: area(r), radiusX: radius, radiusY: radius }, self.ink(c)) }
    }
    pub fn frame(&self, r: Rect, radius: f32, c: Color, width: f32) {
        unsafe { self.target.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: area(r), radiusX: radius, radiusY: radius }, self.ink(c), width, None) }
    }
    /// Kotak berbingkai tipis seperti `Border` di versi C#: latarnya hanya di dalam bingkainya, jadi bingkai yang tembus pandang
    /// memperlihatkan yang ada di belakang kotaknya.
    pub fn framed(&self, r: Rect, radius: f32, back: Color, edge: Color) {
        self.frame(r.inset(0.5, 0.5), radius, edge, 1.0);
        self.fill(r.inset(1.0, 1.0), radius - 0.5, back);
    }
    pub fn dot(&self, x: f32, y: f32, radius: f32, c: Color) {
        unsafe { self.target.FillEllipse(&D2D1_ELLIPSE { point: v(x, y), radiusX: radius, radiusY: radius }, self.ink(c)) }
    }
    pub fn circle(&self, x: f32, y: f32, radius: f32, c: Color, width: f32) {
        unsafe { self.target.DrawEllipse(&D2D1_ELLIPSE { point: v(x, y), radiusX: radius, radiusY: radius }, self.ink(c), width, None) }
    }
    pub fn line(&self, a: (f32, f32), b: (f32, f32), c: Color, width: f32) {
        unsafe { self.target.DrawLine(v(a.0, a.1), v(b.0, b.1), self.ink(c), width, &self.round) }
    }

    /// Cincin berisi nilai 0 sampai 1.
    pub fn ring(&self, r: Rect, value: f32, c: Color, track: Color) {
        let width = (r.w * 0.11).max(2.5);
        let radius = (r.w - width) / 2.0;
        self.circle(r.cx(), r.cy(), radius, track, width);
        let value = value.clamp(0.0, 1.0);
        if value <= 0.0 {
            return;
        }
        if value >= 0.999 {
            self.circle(r.cx(), r.cy(), radius, c, width);
            return;
        }
        let angle = value * std::f32::consts::TAU;
        let _ = self.path(
            |p| unsafe {
                p.BeginFigure(v(r.cx(), r.cy() - radius), D2D1_FIGURE_BEGIN_HOLLOW);
                p.AddArc(&D2D1_ARC_SEGMENT {
                    point: v(r.cx() + radius * angle.sin(), r.cy() - radius * angle.cos()),
                    size: D2D_SIZE_F { width: radius, height: radius },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: if value > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
                });
                p.EndFigure(D2D1_FIGURE_END_OPEN);
            },
            |path| unsafe { self.target.DrawGeometry(path, self.ink(c), width, &self.round) },
        );
    }

    /// Garis lengkung melalui titik-titik, misalnya lintasan matahari.
    pub fn curve(&self, points: &[(f32, f32)], c: Color, width: f32) {
        let [first, rest @ ..] = points else { return };
        let _ = self.path(
            |p| unsafe {
                p.BeginFigure(v(first.0, first.1), D2D1_FIGURE_BEGIN_HOLLOW);
                for q in rest {
                    p.AddLine(v(q.0, q.1));
                }
                p.EndFigure(D2D1_FIGURE_END_OPEN);
            },
            |path| unsafe { self.target.DrawGeometry(path, self.ink(c), width, &self.round) },
        );
    }

    /// Bidang bersudut banyak, misalnya daerah di bawah garis grafik.
    pub fn polygon(&self, points: &[(f32, f32)], c: Color) {
        let [first, rest @ ..] = points else { return };
        let _ = self.path(
            |p| unsafe {
                p.BeginFigure(v(first.0, first.1), D2D1_FIGURE_BEGIN_FILLED);
                for q in rest {
                    p.AddLine(v(q.0, q.1));
                }
                p.EndFigure(D2D1_FIGURE_END_CLOSED);
            },
            |path| unsafe { self.target.FillGeometry(path, self.ink(c), None) },
        );
    }
    /// Bola dengan cahaya yang memusat di `from` (bagian dari `glow`, 0 sampai 1), misalnya wajah bulan.
    pub fn ball(&self, x: f32, y: f32, radius: f32, glow: Rect, from: (f32, f32), colors: [(f32, Color); 3]) {
        let stops = colors.map(|(position, c)| D2D1_GRADIENT_STOP { position, color: D2D1_COLOR_F { r: c.r, g: c.g, b: c.b, a: c.a * self.alpha.get() } });
        unsafe {
            let Ok(stops) = self.target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) else { return };
            let offset = v((from.0 - 0.5) * glow.w, (from.1 - 0.5) * glow.h);
            let round = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: v(glow.cx(), glow.cy()), gradientOriginOffset: offset, radiusX: glow.w / 2.0, radiusY: glow.h / 2.0 };
            if let Ok(brush) = self.target.CreateRadialGradientBrush(&round, None, &stops) {
                self.target.FillEllipse(&D2D1_ELLIPSE { point: v(x, y), radiusX: radius, radiusY: radius }, &brush);
            }
        }
    }

    /// Menggambar isi `draw` hanya di bagian terang bulan: setengah lingkaran di sisi kanan atau kirinya, dengan batas setengah elips yang
    /// menjorok sejauh `across` dari tengahnya.
    pub fn moonlit(&self, (x, y): (f32, f32), radius: f32, across: f32, right: bool, draw: impl FnOnce(&Gfx)) {
        let arc = |to: f32, wide: f32, turn: bool| D2D1_ARC_SEGMENT {
            point: v(x, to),
            size: D2D_SIZE_F { width: wide.max(0.01), height: radius },
            rotationAngle: 0.0,
            sweepDirection: if turn { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE },
            arcSize: D2D1_ARC_SIZE_SMALL,
        };
        let _ = self.path(
            |p| unsafe {
                p.BeginFigure(v(x, y - radius), D2D1_FIGURE_BEGIN_FILLED);
                p.AddArc(&arc(y + radius, radius, right));
                p.AddArc(&arc(y - radius, across.abs(), (across > 0.0) != right));
                p.EndFigure(D2D1_FIGURE_END_CLOSED);
            },
            |path| unsafe {
                let Ok(layer) = self.target.CreateLayer(None) else { return };
                let mut with = D2D1_LAYER_PARAMETERS {
                    contentBounds: area(crate::geom::rect(x - radius, y - radius, 2.0 * radius, 2.0 * radius)),
                    geometricMask: std::mem::ManuallyDrop::new(path.cast().ok()),
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: Matrix3x2::identity(),
                    opacity: 1.0,
                    ..Default::default()
                };
                self.target.PushLayer(&with, &layer);
                draw(self);
                self.target.PopLayer();
                std::mem::ManuallyDrop::drop(&mut with.geometricMask);
            },
        );
    }

    fn path(&self, build: impl FnOnce(&ID2D1GeometrySink), draw: impl FnOnce(&ID2D1PathGeometry)) -> Result<()> {
        unsafe {
            let path = self.factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            build(&sink);
            sink.Close()?;
            draw(&path);
            Ok(())
        }
    }

    /// Menggambar isi `draw` dengan kepekatan yang berubah dari atas ke bawah; `stops` berisi letak dan kepekatannya.
    pub fn mask(&self, r: Rect, stops: &[(f32, f32)], draw: impl FnOnce(&Gfx)) {
        self.masked(r, (r.x, r.bottom()), stops, draw);
    }
    /// Sama, tetapi dari kiri ke kanan.
    pub fn mask_across(&self, r: Rect, stops: &[(f32, f32)], draw: impl FnOnce(&Gfx)) {
        self.masked(r, (r.right(), r.y), stops, draw);
    }
    fn masked(&self, r: Rect, end: (f32, f32), stops: &[(f32, f32)], draw: impl FnOnce(&Gfx)) {
        let stops: Vec<_> = stops.iter().map(|s| D2D1_GRADIENT_STOP { position: s.0, color: D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: s.1 } }).collect();
        self.clip(r);
        unsafe {
            let brush = self.target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).and_then(|s| {
                self.target.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: v(r.x, r.y), endPoint: v(end.0, end.1) }, None, &s)
            });
            let layer = self.target.CreateLayer(None);
            if let (Ok(brush), Ok(layer)) = (brush, layer) {
                let mut with = D2D1_LAYER_PARAMETERS {
                    contentBounds: area(r),
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: Matrix3x2::identity(),
                    opacity: 1.0,
                    opacityBrush: std::mem::ManuallyDrop::new(brush.cast().ok()),
                    ..Default::default()
                };
                self.target.PushLayer(&with, &layer);
                draw(self);
                self.target.PopLayer();
                std::mem::ManuallyDrop::drop(&mut with.opacityBrush);
            } else {
                draw(self);
            }
        }
        self.unclip();
    }

    /// Kotak bersudut bulat dengan beberapa warna berjajar miring; sudutnya dalam derajat.
    pub fn sweep(&self, r: Rect, radius: f32, colors: &[Color], angle: f32) {
        let last = (colors.len().max(2) - 1) as f32;
        let stops: Vec<D2D1_GRADIENT_STOP> = colors.iter().enumerate().map(|(i, c)| D2D1_GRADIENT_STOP { position: i as f32 / last, color: D2D1_COLOR_F { r: c.r, g: c.g, b: c.b, a: c.a * self.alpha.get() } }).collect();
        let (sin, cos) = angle.to_radians().sin_cos();
        let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: v(r.x, r.y), endPoint: v(r.x + r.w * cos, r.y + r.h * sin) };
        unsafe {
            if let Ok(stops) = self.target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                && let Ok(brush) = self.target.CreateLinearGradientBrush(&line, None, &stops)
            {
                self.target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: area(r), radiusX: radius, radiusY: radius }, &brush);
            }
        }
    }
    fn stops(&self, stops: &[(f32, Color)]) -> Result<ID2D1GradientStopCollection> {
        let stops: Vec<_> = stops.iter().map(|(position, c)| D2D1_GRADIENT_STOP { position: *position, color: D2D1_COLOR_F { r: c.r, g: c.g, b: c.b, a: c.a * self.alpha.get() } }).collect();
        unsafe { self.target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) }
    }
    /// Gradasi lurus menurut sebuah kotak: `from` dan `to` adalah bagian dari lebar dan tingginya.
    fn slope(&self, r: Rect, stops: &[(f32, Color)], from: (f32, f32), to: (f32, f32)) -> Result<ID2D1LinearGradientBrush> {
        let at = |p: (f32, f32)| v(r.x + r.w * p.0, r.y + r.h * p.1);
        let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: at(from), endPoint: at(to) };
        unsafe { self.target.CreateLinearGradientBrush(&line, None, &self.stops(stops)?) }
    }
    /// Kotak bersudut bulat dengan warna di beberapa letak sepanjang garis `from` ke `to`.
    pub fn blend(&self, r: Rect, radius: f32, stops: &[(f32, Color)], from: (f32, f32), to: (f32, f32)) {
        if let Ok(brush) = self.slope(r, stops, from, to) {
            unsafe { self.target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: area(r), radiusX: radius, radiusY: radius }, &brush) };
        }
    }
    /// Garis tepi di sisi dalam kotaknya, dengan gradasi dari atas ke bawah.
    pub fn rim(&self, r: Rect, radius: f32, top: Color, bottom: Color, width: f32) {
        if let Ok(brush) = self.slope(r, &[(0.0, top), (1.0, bottom)], (0.0, 0.0), (0.0, 1.0)) {
            unsafe { self.target.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: area(r.inset(width / 2.0, width / 2.0)), radiusX: radius, radiusY: radius }, &brush, width, None) };
        }
    }
    /// Garis tepi setebal satu yang warnanya `near` di dekat sisi atas, atau sisi bawah bila `below`, lalu berubah menjadi `far` agak ke dalam.
    /// Keduanya berisi jaraknya dari sisi itu.
    pub fn lifted(&self, r: Rect, radius: f32, below: bool, near: (f32, Color), far: (f32, Color)) {
        let at = |d: f32| if below { r.bottom() - d } else { r.y + d };
        let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: v(0.0, at(near.0)), endPoint: v(0.0, at(far.0)) };
        let brush = self.stops(&[(0.0, near.1), (1.0, far.1)]).and_then(|s| unsafe { self.target.CreateLinearGradientBrush(&line, None, &s) });
        if let Ok(brush) = brush {
            unsafe { self.target.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: area(r.inset(0.5, 0.5)), radiusX: radius, radiusY: radius }, &brush, 1.0, None) };
        }
    }
    /// Cahaya atau bayangan bulat di dalam kotak ini; warnanya menurut jaraknya dari pusat.
    pub fn shine(&self, r: Rect, center: (f32, f32), radius: (f32, f32), stops: &[(f32, Color)]) {
        let round = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: v(center.0, center.1), gradientOriginOffset: v(0.0, 0.0), radiusX: radius.0, radiusY: radius.1 };
        unsafe {
            if let Ok(stops) = self.stops(stops)
                && let Ok(brush) = self.target.CreateRadialGradientBrush(&round, None, &stops)
            {
                self.target.FillRectangle(&area(r), &brush);
            }
        }
    }
    /// Menggambar isi `draw` sebagai satu lapisan dengan kepekatan `share`, dipotong menurut kotak bersudut bulat ini.
    pub fn layer(&self, r: Rect, radius: f32, share: f32, draw: impl FnOnce(&Gfx)) {
        unsafe {
            let shape = (radius > 0.0).then(|| self.factory.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT { rect: area(r), radiusX: radius, radiusY: radius }).ok()).flatten();
            let Ok(layer) = self.target.CreateLayer(None) else { return draw(self) };
            let mut with = D2D1_LAYER_PARAMETERS {
                contentBounds: area(r),
                geometricMask: std::mem::ManuallyDrop::new(shape.and_then(|s| s.cast().ok())),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: share,
                ..Default::default()
            };
            self.target.PushLayer(&with, &layer);
            draw(self);
            self.target.PopLayer();
            std::mem::ManuallyDrop::drop(&mut with.geometricMask);
        }
    }
    /// Kotak bersudut bulat dengan gradasi dari atas ke bawah.
    pub fn fade_fill(&self, r: Rect, radius: f32, top: Color, bottom: Color) {
        let at = |position: f32, c: Color| D2D1_GRADIENT_STOP { position, color: D2D1_COLOR_F { r: c.r, g: c.g, b: c.b, a: c.a * self.alpha.get() } };
        unsafe {
            let Ok(stops) = self.target.CreateGradientStopCollection(&[at(0.0, top), at(1.0, bottom)], D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) else { return };
            let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: v(r.x, r.y), endPoint: v(r.x, r.bottom()) };
            if let Ok(brush) = self.target.CreateLinearGradientBrush(&line, None, &stops) {
                self.target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: area(r), radiusX: radius, radiusY: radius }, &brush);
            }
        }
    }

    /// Latar notch: kaca, warna, warna sampul, lalu butiran, semuanya dalam bentuk yang sama.
    pub fn notch(&self, r: Rect, progress: f32, skin: &Skin) {
        let lerp = |a: f32, b: f32| a + (b - a) * progress;
        let build = |p: &ID2D1GeometrySink| unsafe {
            let corner = |x: f32, y: f32, c: f32, sweep| D2D1_ARC_SEGMENT { point: v(x, y), size: D2D_SIZE_F { width: c, height: c }, rotationAngle: 0.0, sweepDirection: sweep, arcSize: D2D1_ARC_SIZE_SMALL };
            if skin.floating {
                let c = lerp(skin.closed / 2.0, 30.0).clamp(0.0, (r.h / 2.0).min(r.w / 2.0));
                let turn = D2D1_SWEEP_DIRECTION_CLOCKWISE;
                p.BeginFigure(v(r.x + c, r.y), D2D1_FIGURE_BEGIN_FILLED);
                p.AddLine(v(r.right() - c, r.y));
                p.AddArc(&corner(r.right(), r.y + c, c, turn));
                p.AddLine(v(r.right(), r.bottom() - c));
                p.AddArc(&corner(r.right() - c, r.bottom(), c, turn));
                p.AddLine(v(r.x + c, r.bottom()));
                p.AddArc(&corner(r.x, r.bottom() - c, c, turn));
                p.AddLine(v(r.x, r.y + c));
                p.AddArc(&corner(r.x + c, r.y, c, turn));
            } else {
                // Tepi atas menempel ke layar lewat lengkung cekung, sudut bawah membulat.
                let (shoulder, c) = (lerp(7.0, 14.0).min(r.h / 2.0), lerp(13.0, 28.0).min(r.h / 2.0));
                let turn = D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE;
                p.BeginFigure(v(r.x - shoulder, 0.0), D2D1_FIGURE_BEGIN_FILLED);
                p.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: v(r.x, 0.0), point2: v(r.x, shoulder) });
                p.AddLine(v(r.x, r.h - c));
                p.AddArc(&corner(r.x + c, r.h, c, turn));
                p.AddLine(v(r.right() - c, r.h));
                p.AddArc(&corner(r.right(), r.h - c, c, turn));
                p.AddLine(v(r.right(), shoulder));
                p.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: v(r.right(), 0.0), point2: v(r.right() + shoulder, 0.0) });
            }
            p.EndFigure(D2D1_FIGURE_END_CLOSED);
        };
        let _ = self.path(build, |path| unsafe {
            if let Some((pic, at)) = skin.glass
                && let Some(brush) = self.bitmap_brush(pic, at)
            {
                self.target.FillGeometry(path, &brush, None);
            }
            if skin.top == skin.bottom {
                self.target.FillGeometry(path, self.ink(skin.top), None);
            } else if let Some(b) = self.gradient(skin.top, skin.bottom, (r.x + r.w * 0.35, r.y), (r.x + r.w * 0.65, r.bottom())) {
                self.target.FillGeometry(path, &b, None);
            }
            if let Some(glow) = skin.glow
                && let Some(b) = self.gradient(glow.fade(0.3), glow, (r.x + r.w * 0.3, r.y), (r.x + r.w * 0.7, r.bottom()))
            {
                self.target.FillGeometry(path, &b, None);
            }
            if skin.grain > 0
                && let Some(b) = self.grain(skin.grain)
            {
                self.target.FillGeometry(path, &b, None);
            }
            if skin.glass.is_some()
                && let Some(b) = self.gradient(crate::theme::rgba(0xFFFFFF, 38), crate::theme::rgba(0xFFFFFF, 12), (r.x + r.w * 0.2, r.y), (r.x + r.w * 0.8, r.bottom()))
            {
                self.target.FillGeometry(path, &b, None);
            }
        });
    }

    fn gradient(&self, a: Color, b: Color, from: (f32, f32), to: (f32, f32)) -> Option<ID2D1LinearGradientBrush> {
        let at = |position: f32, c: Color| D2D1_GRADIENT_STOP { position, color: D2D1_COLOR_F { r: c.r, g: c.g, b: c.b, a: c.a * self.alpha.get() } };
        unsafe {
            let stops = self.target.CreateGradientStopCollection(&[at(0.0, a), at(1.0, b)], D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).ok()?;
            self.target.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: v(from.0, from.1), endPoint: v(to.0, to.1) }, None, &stops).ok()
        }
    }

    /// Cahaya bulat yang memudar ke tepinya.
    /// `colors` warna di tengah, di 45% jalannya, dan di tepinya.
    pub fn halo(&self, x: f32, y: f32, rx: f32, ry: f32, colors: [Color; 3]) {
        let at = |position: f32, c: Color| D2D1_GRADIENT_STOP { position, color: D2D1_COLOR_F { r: c.r, g: c.g, b: c.b, a: c.a * self.alpha.get() } };
        unsafe {
            let Ok(stops) = self.target.CreateGradientStopCollection(&[at(0.0, colors[0]), at(0.45, colors[1]), at(1.0, colors[2])], D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) else { return };
            let round = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: v(x, y), gradientOriginOffset: v(0.0, 0.0), radiusX: rx, radiusY: ry };
            if let Ok(brush) = self.target.CreateRadialGradientBrush(&round, None, &stops) {
                self.target.FillEllipse(&D2D1_ELLIPSE { point: v(x, y), radiusX: rx, radiusY: ry }, &brush);
            }
        }
    }
    pub fn oval(&self, x: f32, y: f32, rx: f32, ry: f32, c: Color) {
        unsafe { self.target.FillEllipse(&D2D1_ELLIPSE { point: v(x, y), radiusX: rx, radiusY: ry }, self.ink(c)) }
    }
    pub fn oval_ring(&self, x: f32, y: f32, rx: f32, ry: f32, c: Color, width: f32) {
        unsafe { self.target.DrawEllipse(&D2D1_ELLIPSE { point: v(x, y), radiusX: rx, radiusY: ry }, self.ink(c), width, None) }
    }

    /// Bidang dari perintah bergaya SVG (M, L, H, V, A, C, Q, Z, koordinat mutlak), digeser ke (x, y) lalu diskalakan `k`.
    pub fn shape(&self, d: &str, x: f32, y: f32, k: f32, c: Color) {
        self.trace(d, x, y, k, |path| unsafe { self.target.FillGeometry(path, self.ink(c), None) });
    }
    /// Sama, tetapi diisi gradasi menurut kotak yang melingkupi bidangnya.
    pub fn blend_shape(&self, d: &str, stops: &[(f32, Color)], from: (f32, f32), to: (f32, f32)) {
        self.trace(d, 0.0, 0.0, 1.0, |path| unsafe {
            if let Ok(b) = path.GetBounds(None)
                && let Ok(brush) = self.slope(crate::geom::rect(b.left, b.top, b.right - b.left, b.bottom - b.top), stops, from, to)
            {
                self.target.FillGeometry(path, &brush, None);
            }
        });
    }
    fn trace(&self, d: &str, x: f32, y: f32, k: f32, draw: impl FnOnce(&ID2D1PathGeometry)) {
        let spaced: String = d.chars().flat_map(|c| if c.is_ascii_alphabetic() { vec![' ', c, ' '] } else if c == ',' { vec![' '] } else { vec![c] }).collect();
        let mut words = spaced.split_whitespace().peekable();
        let _ = self.path(
            |p| unsafe {
                let (mut at, mut what, mut open) = ((0.0f32, 0.0f32), 'M', false);
                while let Some(word) = words.peek() {
                    if let Some(c) = word.chars().next().filter(char::is_ascii_alphabetic) {
                        what = c;
                        words.next();
                        if c == 'Z' && std::mem::take(&mut open) {
                            p.EndFigure(D2D1_FIGURE_END_CLOSED);
                        }
                        continue;
                    }
                    let mut n = || words.next().and_then(|w| w.parse::<f32>().ok()).unwrap_or(0.0);
                    let round = (what == 'A').then(|| (n(), n(), n(), n() != 0.0, n() != 0.0));
                    let mut bend = || v(x + n() * k, y + n() * k);
                    let bends = match what {
                        'C' => [Some(bend()), Some(bend())],
                        'Q' => [Some(bend()), None],
                        _ => [None; 2],
                    };
                    at = match what {
                        'H' => (n(), at.1),
                        'V' => (at.0, n()),
                        _ => (n(), n()),
                    };
                    let to = v(x + at.0 * k, y + at.1 * k);
                    match round {
                        Some((rx, ry, turn, large, sweep)) => p.AddArc(&D2D1_ARC_SEGMENT {
                            point: to,
                            size: D2D_SIZE_F { width: rx * k, height: ry * k },
                            rotationAngle: turn,
                            sweepDirection: if sweep { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE },
                            arcSize: if large { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
                        }),
                        None if what == 'M' => {
                            if std::mem::replace(&mut open, true) {
                                p.EndFigure(D2D1_FIGURE_END_OPEN);
                            }
                            p.BeginFigure(to, D2D1_FIGURE_BEGIN_FILLED);
                            what = 'L';
                        }
                        None => match bends {
                            [Some(a), Some(b)] => p.AddBezier(&D2D1_BEZIER_SEGMENT { point1: a, point2: b, point3: to }),
                            [Some(a), None] => p.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: a, point2: to }),
                            _ => p.AddLine(to),
                        },
                    }
                }
                if open {
                    p.EndFigure(D2D1_FIGURE_END_CLOSED);
                }
            },
            draw,
        );
    }
    /// Seperti `zoomed`, tetapi lebar dan tingginya boleh diregangkan berbeda.
    pub fn stretched(&self, r: Rect, from: (f32, f32), draw: impl FnOnce()) {
        let mut m = Matrix3x2::default();
        unsafe {
            self.target.GetTransform(&mut m);
            self.target.SetTransform(&Matrix3x2 { m11: m.m11 * r.w / from.0, m12: 0.0, m21: 0.0, m22: m.m22 * r.h / from.1, m31: m.m31 + r.x * m.m11, m32: m.m32 + r.y * m.m22 });
            draw();
            self.target.SetTransform(&m);
        }
    }

    /// Logo HanzDeck: huruf H dari tujuh ubin, selebar `w`.
    pub fn logo(&self, x: f32, y: f32, w: f32, c: Color) {
        let k = w / 20.0;
        for (column, row) in [(0, 0), (0, 1), (0, 2), (1, 1), (2, 0), (2, 1), (2, 2)] {
            self.fill(crate::geom::rect(x + column as f32 * 7.0 * k, y + row as f32 * 7.0 * k, 6.0 * k, 6.0 * k), 1.5 * k, c);
        }
    }

    /// Butiran halus; bintik terang dan gelapnya sama banyak, jadi warna latarnya tidak bergeser.
    fn grain(&self, percent: i32) -> Option<ID2D1BitmapBrush> {
        const SIDE: u32 = 160;
        let id = u64::MAX - percent as u64;
        if !self.pictures.borrow().iter().any(|p| p.0 == id) {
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
            self.keep(&Picture { w: SIDE, h: SIDE, pixels, id });
        }
        let all = self.pictures.borrow();
        let bitmap = &all.iter().find(|p| p.0 == id)?.1;
        unsafe {
            let brush = self.target.CreateBitmapBrush(bitmap, None, None).ok()?;
            brush.SetExtendModeX(D2D1_EXTEND_MODE_WRAP);
            brush.SetExtendModeY(D2D1_EXTEND_MODE_WRAP);
            brush.SetTransform(&Matrix3x2 { m11: 0.8, m12: 0.0, m21: 0.0, m22: 0.8, m31: 0.0, m32: 0.0 });
            brush.SetOpacity(self.alpha.get());
            Some(brush)
        }
    }

    /// Menyimpan gambar di sasaran; hanya beberapa yang terakhir dipakai yang dipertahankan.
    fn keep(&self, pic: &Picture) {
        let mut all = self.pictures.borrow_mut();
        if let Some(i) = all.iter().position(|p| p.0 == pic.id) {
            let p = all.remove(i);
            all.push(p);
            return;
        }
        let props = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0 };
        if let Ok(b) = unsafe { self.target.CreateBitmap(D2D_SIZE_U { width: pic.w, height: pic.h }, Some(pic.pixels.as_ptr().cast()), pic.w * 4, &props) } {
            let size = pic.pixels.len();
            while all.len() >= 4 && all.iter().map(|p| p.2).sum::<usize>() + size > KEPT {
                all.remove(0);
            }
            all.push((pic.id, b, size));
        }
    }

    /// Kuas dari gambar yang memenuhi kotak `r`, dipotong di tengah bila perbandingannya berbeda.
    fn bitmap_brush(&self, pic: &Picture, r: Rect) -> Option<ID2D1BitmapBrush> {
        self.keep(pic);
        let all = self.pictures.borrow();
        let bitmap = &all.iter().find(|p| p.0 == pic.id)?.1;
        let k = (r.w / pic.w as f32).max(r.h / pic.h as f32);
        unsafe {
            let brush = self.target.CreateBitmapBrush(bitmap, None, None).ok()?;
            brush.SetInterpolationMode(D2D1_BITMAP_INTERPOLATION_MODE_LINEAR);
            brush.SetTransform(&Matrix3x2 { m11: k, m12: 0.0, m21: 0.0, m22: k, m31: r.cx() - pic.w as f32 * k / 2.0, m32: r.cy() - pic.h as f32 * k / 2.0 });
            brush.SetOpacity(self.alpha.get());
            Some(brush)
        }
    }

    /// Gambar bersudut bulat yang memenuhi kotaknya.
    pub fn picture(&self, pic: &Picture, r: Rect, radius: f32) {
        if let Some(brush) = self.bitmap_brush(pic, r) {
            unsafe { self.target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: area(r), radiusX: radius, radiusY: radius }, &brush) };
        }
    }
    /// Gambar ini, atau salinannya yang sudah dikecilkan dengan merata-ratakan pikselnya bila `r`, tempat seluruh gambarnya, jauh lebih kecil.
    /// Tanpa itu garis-garis kecil di gambarnya bergerigi.
    pub fn shrunk(&self, pic: &std::sync::Arc<Picture>, r: Rect) -> std::sync::Arc<Picture> {
        // Ukurannya bertingkat, supaya tidak dibuat ulang terus selama kotaknya membesar atau mengecil.
        let w = ((r.w * self.base().0 / 16.0).ceil() as u32 * 16).max(16);
        if w * 5 >= pic.w * 4 {
            return pic.clone();
        }
        let mut all = self.shrunk.borrow_mut();
        if let Some(p) = all.iter().find(|p| p.0 == pic.id && p.1.w == w) {
            return p.1.clone();
        }
        let h = (w * pic.h / pic.w).max(1);
        let pixels = crate::core::pixels::shrink(&pic.pixels, (pic.w, pic.h), (w, h));
        let made = std::sync::Arc::new(Picture { w, h, pixels, id: pic.id ^ (w as u64) << 40 ^ 0x51 });
        all.truncate(23);
        all.insert(0, (pic.id, made.clone()));
        made
    }
    /// Bayangan hitam di bawah kotak bersudut bulat ini, seperti `DropShadowEffect` versi C# dengan `BlurRadius` sebesar `blur`.
    pub fn shadow(&self, r: Rect, radius: f32, blur: f32, share: f32) {
        let key = [r.w, r.h, radius, blur].map(|v| (v * 10.0).round() as u32);
        let mut all = self.shadows.borrow_mut();
        let pic = all.entry(key).or_insert_with(|| {
            let (w, h, pixels) = crate::core::pixels::soft_box((r.w, r.h), radius, blur);
            Picture { w, h, pixels, id: key.iter().fold(0x5AD0, |id, v| id << 12 ^ id >> 50 ^ *v as u64) }
        });
        let before = self.alpha.replace(self.alpha.get() * share);
        self.picture(pic, crate::geom::rect(r.x - blur, r.y - blur, pic.w as f32, pic.h as f32), 0.0);
        self.alpha.set(before);
    }
    /// Alas Dock, bar, dan widget: kaca dari wallpaper yang diburamkan, atau warna polos, dengan dua garis tipis di tepinya.
    /// `screen` letak layarnya menurut jendela ini, supaya kacanya tepat di atas wallpaper aslinya.
    pub fn plate(&self, r: Rect, radius: f32, glass: Option<(&Picture, Rect)>, tint: Color, light: bool, border: bool) {
        let radius = radius.min(r.h / 2.0);
        if let Some(brush) = glass.and_then(|(pic, screen)| self.bitmap_brush(pic, screen)) {
            unsafe { self.target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: area(r), radiusX: radius, radiusY: radius }, &brush) };
        }
        self.fill(r, radius, tint);
        if border {
            // Gelap di luar supaya lepas dari latar terang, terang di dalam seperti tepi kaca.
            if radius > 0.0 {
                self.frame(r.inset(-0.5, -0.5), radius + 0.5, crate::theme::BLACK.fade(if light { 0.15 } else { 0.36 }), 1.0);
            }
            self.frame(r.inset(0.5, 0.5), (radius - 0.5).max(0.0), crate::theme::WHITE.fade(if light { 0.55 } else { 0.18 }), 1.0);
        }
    }
    pub fn forget_pictures(&self) {
        self.pictures.borrow_mut().clear();
    }

    fn format(&self, t: &Txt) -> Result<Format> {
        let key = (t.icon, t.face, t.weight, (t.size * 100.0) as u32);
        if let Some(f) = self.formats.borrow().get(&key) {
            return Ok(f.clone());
        }
        let font = if t.icon { &self.icon_font } else { &self.fonts[t.face as usize] };
        let made = unsafe {
            let f = self.write.CreateTextFormat(font, None, DWRITE_FONT_WEIGHT(t.weight as i32), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, t.size, w!("id-ID"))?;
            let sign = self.write.CreateEllipsisTrimmingSign(&f)?;
            (f, sign)
        };
        self.formats.borrow_mut().insert(key, made.clone());
        Ok(made)
    }

    /// Tanda elipsis untuk teks bergaya ini.
    pub fn ellipsis(&self, t: &Txt) -> Option<IDWriteInlineObject> {
        self.format(t).ok().map(|f| f.1)
    }

    /// Menata teks dalam kotak. Yang tidak muat diakhiri elipsis, kecuali teks yang boleh turun baris.
    pub fn layout(&self, text: &str, t: &Txt, w: f32, h: f32) -> Result<IDWriteTextLayout> {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let all = DWRITE_TEXT_RANGE { startPosition: 0, length: wide.len() as u32 };
        unsafe {
            let (format, sign) = self.format(t)?;
            let l = self.write.CreateTextLayout(&wide, &format, w.max(0.0), h.max(0.0))?;
            let (left, right) = (DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING);
            l.SetTextAlignment(match t.align {
                Align::Left => if t.back { right } else { left },
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => if t.back { left } else { right },
            })?;
            if t.back {
                l.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)?;
            }
            l.SetParagraphAlignment(if t.top { DWRITE_PARAGRAPH_ALIGNMENT_NEAR } else { DWRITE_PARAGRAPH_ALIGNMENT_CENTER })?;
            l.SetWordWrapping(if t.wrap { DWRITE_WORD_WRAPPING_WRAP } else { DWRITE_WORD_WRAPPING_NO_WRAP })?;
            if !t.icon {
                if !t.wrap {
                    l.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &sign)?;
                }
                if t.digits {
                    l.SetTypography(&self.tabular, all)?;
                }
                match t.line {
                    Line::Block(tall) => l.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, tall, tall * RISE / TALL)?,
                    Line::Least(tall) if tall > t.size * TALL => l.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, tall, t.size * RISE)?,
                    _ => {}
                }
            }
            Ok(l)
        }
    }

    pub fn text(&self, text: &str, r: Rect, t: Txt) {
        if text.is_empty() || r.w <= 0.0 {
            return;
        }
        // Kotak yang lebarnya dibulatkan bisa sedikit lebih sempit dari tulisannya; itu belum alasan untuk memotongnya.
        let spare = if self.grid.get() > 0.0 && !t.wrap && !t.flush { 0.5 / self.grid.get() } else { 0.0 };
        if let Ok(l) = self.layout(text, &t, r.w + spare, r.h) {
            let (x, y) = self.nudge(&l, r, &t);
            self.draw(&l, x, y, t.color);
        }
    }
    /// Tempat melukis tulisannya. Di jendela yang membulatkan tata letak, ukuran tulisannya dibulatkan dulu, lalu letaknya, seperti di WPF.
    fn nudge(&self, l: &IDWriteTextLayout, r: Rect, t: &Txt) -> (f32, f32) {
        let mut m = DWRITE_TEXT_METRICS::default();
        if self.grid.get() == 0.0 || unsafe { l.GetMetrics(&mut m) }.is_err() {
            return (r.x, r.y);
        }
        let y = self.snap(r.y) + if t.top { 0.0 } else { self.snap((r.h - self.snap(m.height)) / 2.0) };
        let x = match t.align {
            Align::Center if !t.wrap && !t.flush => self.snap(r.x) + self.snap((r.w - self.snap(m.width)) / 2.0) - m.left,
            Align::Right if !t.wrap && !t.flush => self.snap(r.right()) - self.snap(m.width) - m.left,
            _ => self.snap(r.x),
        };
        (x, y - m.top)
    }
    /// Teks beberapa baris. Bila masih ada lanjutannya, baris terakhir yang muat diisi sampai ke tepinya lalu diakhiri elipsis, tidak berhenti
    /// di batas kata.
    pub fn paragraph(&self, text: &str, r: Rect, t: Txt) {
        let t = Txt { wrap: true, ..t };
        let Ok(l) = self.layout(text, &t, r.w, r.h) else { return };
        let lines = lines_of(&l);
        let shown = rows_in(&lines, r.h);
        if shown == lines.len() {
            let (x, y) = self.nudge(&l, r, &t);
            return self.draw(&l, x, y, t.color);
        }
        let (high, last) = (lines[..shown - 1].iter().map(|m| m.height).sum::<f32>(), lines[shown - 1].height);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let (head, rest) = wide.split_at(lines[..shown - 1].iter().map(|m| m.length as usize).sum::<usize>().min(wide.len()));
        let rest = String::from_utf16_lossy(rest);
        let y = self.snap(r.y) + if t.top { 0.0 } else { self.snap((r.h - self.snap(high + last)) / 2.0) };
        let (t, x) = (Txt { top: true, ..t }, self.snap(r.x));
        if let Ok(l) = self.layout(String::from_utf16_lossy(head).trim_end(), &t, r.w, high) {
            self.draw(&l, x, y, t.color);
        }
        if let Ok(l) = self.layout(rest.lines().next().unwrap_or_default(), &Txt { wrap: false, ..t }, r.w, last) {
            self.draw(&l, x, y + high, t.color);
        }
    }
    /// Tinggi baris-baris yang utuh di kotak setinggi `most`.
    pub fn rows_tall(&self, text: &str, t: Txt, w: f32, most: f32) -> f32 {
        self.layout(text, &Txt { wrap: true, ..t }, w, most).map_or(0.0, |l| {
            let lines = lines_of(&l);
            lines[..rows_in(&lines, most)].iter().map(|m| m.height).sum()
        })
    }
    pub fn draw(&self, l: &IDWriteTextLayout, x: f32, y: f32, c: Color) {
        unsafe { self.target.DrawTextLayout(v(x, y), l, self.ink(c), D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT) }
    }

    /// Lebar dan tinggi yang dibutuhkan teks.
    pub fn measure(&self, text: &str, t: Txt, w: f32) -> (f32, f32) {
        let mut m = DWRITE_TEXT_METRICS::default();
        match self.layout(text, &Txt { align: Align::Left, top: true, ..t }, w, 10_000.0) {
            Ok(l) if unsafe { l.GetMetrics(&mut m) }.is_ok() => (m.widthIncludingTrailingWhitespace, m.height),
            _ => (0.0, 0.0),
        }
    }
    /// Lebar teks satu baris setelah dipotong dengan elipsis supaya muat di `most`.
    pub fn fitted(&self, text: &str, t: Txt, most: f32) -> f32 {
        let mut m = DWRITE_TEXT_METRICS::default();
        match self.layout(text, &Txt { align: Align::Left, wrap: false, ..t }, most, 100.0) {
            Ok(l) if unsafe { l.GetMetrics(&mut m) }.is_ok() => (m.width + 0.1).min(most),
            _ => most,
        }
    }
    /// Lebar teks satu baris, dengan sedikit kelonggaran supaya tidak terpotong di kotak selebar ini.
    pub fn width(&self, text: &str, t: Txt) -> f32 {
        self.measure(text, Txt { wrap: false, ..t }, 10_000.0).0 + 0.1
    }
    /// Lebar batang gulir daftar ini sekarang; 0 bila isinya muat.
    pub fn bar(&self, id: crate::ScrollId) -> f32 {
        if self.long.borrow().contains(&id) { crate::ui::BAR } else { 0.0 }
    }
}

fn area(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F { left: r.x, top: r.y, right: r.right(), bottom: r.bottom() }
}
