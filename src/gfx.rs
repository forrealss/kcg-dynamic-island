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
    pub fn new(size: f32, color: Color) -> Txt {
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

/// Bitmap di memori yang dikirim ke layar.
pub struct Surface {
    pub dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    pub w: i32,
    pub h: i32,
    #[cfg_attr(not(test), allow(dead_code))]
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

    /// Isi pikselnya (BGRA), untuk pemeriksaan tampilan.
    #[cfg(test)]
    pub fn pixels(&self) -> &[u8] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts(self.bits, (self.w * self.h * 4) as usize)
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
    picture: RefCell<Option<(u64, ID2D1Bitmap)>>,
    /// Kepekatan untuk semua yang dilukis berikutnya.
    pub alpha: Cell<f32>,
}

impl Gfx {
    pub fn new() -> Result<Gfx> {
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
                picture: Default::default(),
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

    /// Skala dan geseran untuk semua yang dilukis berikutnya.
    pub fn place(&self, scale: f32, x: f32, y: f32) {
        unsafe { self.target.SetTransform(&Matrix3x2 { m11: scale, m12: 0.0, m21: 0.0, m22: scale, m31: x, m32: y }) }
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

    /// Bentuk notch yang menempel ke tepi atas lewat lengkung cekung, dengan sudut bawah membulat.
    /// Warnanya bergradasi dari atas ke bawah bila `glow` diisi.
    pub fn notch(&self, r: Rect, progress: f32, surface: Color, glow: Option<Color>) {
        let lerp = |a: f32, b: f32| a + (b - a) * progress;
        let (shoulder, c) = (lerp(7.0, 14.0).min(r.h / 2.0), lerp(13.0, 28.0).min(r.h / 2.0));
        let corner = |x: f32, y: f32| D2D1_ARC_SEGMENT {
            point: v(x, y),
            size: D2D_SIZE_F { width: c, height: c },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        };
        let _ = self.path(
            |p| unsafe {
                p.BeginFigure(v(r.x - shoulder, 0.0), D2D1_FIGURE_BEGIN_FILLED);
                p.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: v(r.x, 0.0), point2: v(r.x, shoulder) });
                p.AddLine(v(r.x, r.h - c));
                p.AddArc(&corner(r.x + c, r.h));
                p.AddLine(v(r.right() - c, r.h));
                p.AddArc(&corner(r.right(), r.h - c));
                p.AddLine(v(r.right(), shoulder));
                p.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: v(r.right(), 0.0), point2: v(r.right() + shoulder, 0.0) });
                p.EndFigure(D2D1_FIGURE_END_CLOSED);
            },
            |path| unsafe {
                self.target.FillGeometry(path, self.ink(surface), None);
                if let Some(glow) = glow {
                    let at = |position: f32, share: f32| D2D1_GRADIENT_STOP { position, color: D2D1_COLOR_F { r: glow.r, g: glow.g, b: glow.b, a: glow.a * share } };
                    let Ok(stops) = self.target.CreateGradientStopCollection(&[at(0.0, 0.3), at(1.0, 1.0)], D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) else { return };
                    let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: v(r.x + r.w * 0.3, 0.0), endPoint: v(r.x + r.w * 0.7, r.h) };
                    if let Ok(brush) = self.target.CreateLinearGradientBrush(&line, None, &stops) {
                        self.target.FillGeometry(path, &brush, None);
                    }
                }
            },
        );
    }

    /// Gambar bersudut bulat yang memenuhi kotaknya. Hanya satu yang disimpan, yaitu sampul lagu sekarang.
    pub fn picture(&self, pic: &Picture, r: Rect, radius: f32) {
        let mut kept = self.picture.borrow_mut();
        if kept.as_ref().is_none_or(|k| k.0 != pic.id) {
            let props = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0 };
            let size = D2D_SIZE_U { width: pic.w, height: pic.h };
            *kept = unsafe { self.target.CreateBitmap(size, Some(pic.pixels.as_ptr().cast()), pic.w * 4, &props) }.ok().map(|b| (pic.id, b));
        }
        let Some((_, bitmap)) = kept.as_ref() else { return };
        let k = (r.w / pic.w as f32).max(r.h / pic.h as f32);
        unsafe {
            let Ok(brush) = self.target.CreateBitmapBrush(bitmap, None, None) else { return };
            brush.SetInterpolationMode(D2D1_BITMAP_INTERPOLATION_MODE_LINEAR);
            brush.SetTransform(&Matrix3x2 { m11: k, m12: 0.0, m21: 0.0, m22: k, m31: r.cx() - pic.w as f32 * k / 2.0, m32: r.cy() - pic.h as f32 * k / 2.0 });
            brush.SetOpacity(self.alpha.get());
            self.target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: area(r), radiusX: radius, radiusY: radius }, &brush);
        }
    }
    pub fn forget_picture(&self) {
        *self.picture.borrow_mut() = None;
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
