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
}

impl Txt {
    pub const fn new(size: f32, color: Color) -> Txt {
        Txt { size, weight: 400, color, align: Align::Left, wrap: false, icon: false, top: false }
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
    text_font: HSTRING,
    icon_font: HSTRING,
    formats: RefCell<HashMap<(bool, u16, u32), Format>>,
    pictures: RefCell<Vec<Kept>>,
    /// Kepekatan untuk semua yang dilukis berikutnya.
    pub alpha: Cell<f32>,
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
                text_font: pick(["Segoe UI Variable Display", "Segoe UI"]),
                icon_font: pick(["Segoe Fluent Icons", "Segoe MDL2 Assets"]),
                factory,
                write,
                target,
                brush,
                round,
                tabular,
                formats: Default::default(),
                pictures: Default::default(),
                alpha: Cell::new(1.0),
            })
        }
    }

    pub fn begin(&self, s: &Surface) -> Result<()> {
        unsafe {
            self.target.BindDC(s.dc, &RECT { left: 0, top: 0, right: s.w, bottom: s.h })?;
            self.target.BeginDraw();
            self.target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            self.target.Clear(Some(&D2D1_COLOR_F::default()));
            self.alpha.set(1.0);
        }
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
            self.alpha.set(1.0);
        }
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
    /// Teks yang menyala bertahap dari kiri: penuh sampai `edge`, lalu meredup ke `rest` sejauh `soft`.
    pub fn sung(&self, l: &IDWriteTextLayout, x: f32, y: f32, c: Color, edge: f32, soft: f32, rest: f32) {
        if let Some(b) = self.gradient(c, c.fade(rest), (x + edge, 0.0), (x + edge + soft, 0.0)) {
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
        draw();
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
        let stops: Vec<_> = stops.iter().map(|s| D2D1_GRADIENT_STOP { position: s.0, color: D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: s.1 } }).collect();
        self.clip(r);
        unsafe {
            let brush = self.target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).and_then(|s| {
                self.target.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: v(r.x, r.y), endPoint: v(r.x, r.bottom()) }, None, &s)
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
    pub fn halo(&self, x: f32, y: f32, rx: f32, ry: f32, c: Color) {
        let at = |position: f32, share: f32| D2D1_GRADIENT_STOP { position, color: D2D1_COLOR_F { r: c.r, g: c.g, b: c.b, a: c.a * share * self.alpha.get() } };
        unsafe {
            let Ok(stops) = self.target.CreateGradientStopCollection(&[at(0.0, 1.0), at(0.45, 0.56), at(1.0, 0.0)], D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) else { return };
            let round = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: v(x, y), gradientOriginOffset: v(0.0, 0.0), radiusX: rx, radiusY: ry };
            if let Ok(brush) = self.target.CreateRadialGradientBrush(&round, None, &stops) {
                self.target.FillEllipse(&D2D1_ELLIPSE { point: v(x, y), radiusX: rx, radiusY: ry }, &brush);
            }
        }
    }
    pub fn oval(&self, x: f32, y: f32, rx: f32, ry: f32, c: Color) {
        unsafe { self.target.FillEllipse(&D2D1_ELLIPSE { point: v(x, y), radiusX: rx, radiusY: ry }, self.ink(c)) }
    }

    /// Bidang dari perintah bergaya SVG (M, L, H, V, A, Z, koordinat mutlak), digeser ke (x, y) lalu diskalakan `k`.
    pub fn shape(&self, d: &str, x: f32, y: f32, k: f32, c: Color) {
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
                        None => p.AddLine(to),
                    }
                }
                if open {
                    p.EndFigure(D2D1_FIGURE_END_CLOSED);
                }
            },
            |path| unsafe { self.target.FillGeometry(path, self.ink(c), None) },
        );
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
        let key = (t.icon, t.weight, (t.size * 100.0) as u32);
        if let Some(f) = self.formats.borrow().get(&key) {
            return Ok(f.clone());
        }
        let font = if t.icon { &self.icon_font } else { &self.text_font };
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
            l.SetTextAlignment(match t.align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            })?;
            l.SetParagraphAlignment(if t.top { DWRITE_PARAGRAPH_ALIGNMENT_NEAR } else { DWRITE_PARAGRAPH_ALIGNMENT_CENTER })?;
            l.SetWordWrapping(if t.wrap { DWRITE_WORD_WRAPPING_WRAP } else { DWRITE_WORD_WRAPPING_NO_WRAP })?;
            if !t.icon {
                if !t.wrap {
                    l.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &sign)?;
                }
                l.SetTypography(&self.tabular, all)?;
            }
            Ok(l)
        }
    }

    pub fn text(&self, text: &str, r: Rect, t: Txt) {
        if text.is_empty() || r.w <= 0.0 {
            return;
        }
        if let Ok(l) = self.layout(text, &t, r.w, r.h) {
            self.draw(&l, r.x, r.y, t.color);
        }
    }
    /// Teks beberapa baris; baris terakhir yang muat diakhiri elipsis bila masih ada lanjutannya.
    pub fn paragraph(&self, text: &str, r: Rect, t: Txt) {
        if let (Ok(l), Ok((_, sign))) = (self.layout(text, &Txt { wrap: true, ..t }, r.w, r.h), self.format(&t)) {
            let _ = unsafe { l.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &sign) };
            self.draw(&l, r.x, r.y, t.color);
        }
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
    pub fn width(&self, text: &str, t: Txt) -> f32 {
        self.measure(text, Txt { wrap: false, ..t }, 10_000.0).0.ceil()
    }
}

fn area(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F { left: r.x, top: r.y, right: r.right(), bottom: r.bottom() }
}
