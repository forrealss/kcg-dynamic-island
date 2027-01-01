//! Menata tulisan tanpa DirectWrite: letak tiap huruf, lipatan baris, elipsis, dan gambar hurufnya.
use super::{Align, Change, Face, Line, RISE, TALL, Txt};
use crate::geom::{Rect, rect};
use cosmic_text::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping, Style, Weight, Wrap, fontdb};
use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::{HashMap, HashSet},
    ops::Range,
    rc::Rc,
    sync::Arc,
};
use swash::scale::{Render, ScaleContext, Source, StrikeWith, image::Content};

/// Huruf bebas yang ikut di dalam program; selain itu dicari di komputernya.
static FILES: [&[u8]; 6] = [
    include_bytes!("../../huruf/HanzDeckSans-Regular.ttf"),
    include_bytes!("../../huruf/HanzDeckSans-Semibold.ttf"),
    include_bytes!("../../huruf/HanzDeckSans-Bold.ttf"),
    include_bytes!("../../huruf/HanzDeckSans-Light.ttf"),
    include_bytes!("../../huruf/HanzDeckIkon.ttf"),
    include_bytes!("../../huruf/HanzDeckTulis.ttf"),
];
/// Gambar huruf yang disimpan sebelum semuanya dibuang dan dimulai lagi.
const MOST_STAMPS: usize = 6000;
const MOST_RECENT: usize = 800;
// Dititipkan di tiap huruf: ditebalkan sendiri karena hurufnya tidak punya versi tebal, dan digarisbawahi.
const THICK: usize = 1;
const UNDER: usize = 2;

pub(super) struct Glyph {
    pub x: f32,
    pub w: f32,
    from: usize,
    to: usize,
    back: bool,
    font: fontdb::ID,
    weight: fontdb::Weight,
    id: u16,
    pub size: f32,
    pub dx: f32,
    pub dy: f32,
    slant: bool,
    mark: usize,
}
impl Glyph {
    pub fn under(&self) -> bool {
        self.mark & UNDER != 0
    }
}

pub(super) struct Row {
    from: usize,
    to: usize,
    pub x: f32,
    pub top: f32,
    pub tall: f32,
    /// Letak garis dasar dari tepi atas barisnya.
    pub base: f32,
    w: f32,
    /// Lebar tanpa spasi di ujungnya.
    ink: f32,
    back: bool,
    pub glyphs: Vec<Glyph>,
}
#[derive(Default)]
pub(super) struct Shaped {
    pub rows: Vec<Row>,
    w: f32,
    ink: f32,
    tall: f32,
}

impl Shaped {
    pub fn size(&self) -> (f32, f32) {
        (self.w, self.tall)
    }
    pub fn ink(&self) -> f32 {
        self.ink
    }
    /// Kotak tulisannya di dalam tempatnya: kiri, atas, lebar tanpa spasi di ujungnya, dan tinggi.
    pub fn frame(&self) -> [f32; 4] {
        let left = self.rows.iter().map(|r| r.x).fold(f32::MAX, f32::min);
        [if self.rows.is_empty() { 0.0 } else { left }, self.rows.first().map_or(0.0, |r| r.top), self.ink, self.tall]
    }
}

/// Gambar satu huruf: letak sudut kirinya dari titik tulis, ukurannya, dan kepekatan atau warnanya (BGRA).
pub(super) struct Stamp {
    pub left: i32,
    pub top: i32,
    pub w: i32,
    pub h: i32,
    pub color: bool,
    pub data: Vec<u8>,
}
type Key = (fontdb::ID, u16, u32, u8, bool, bool, u16);

pub(super) struct Fonts {
    system: FontSystem,
    /// Huruf yang ada di huruf bawaan; yang lain membutuhkan huruf dari komputernya.
    own: HashSet<char>,
    whole: bool,
    /// Nama huruf berjarak tetap yang ditemukan di komputernya.
    mono: String,
    /// Ketebalan yang benar-benar dimilikinya.
    mono_weights: Vec<u16>,
    /// Tinggi di atas dan di bawah garis dasar, sebagai kelipatan ukurannya.
    talls: HashMap<fontdb::ID, (f32, f32)>,
    scaler: ScaleContext,
    stamps: HashMap<Key, Option<Rc<Stamp>>>,
    recent: HashMap<Memo, Rc<Shaped>>,
}
type Memo = (String, [u32; 4], bool, bool, u8, u8, [u32; 2]);

thread_local! {
    static FONTS: Rc<RefCell<Fonts>> = Rc::new(RefCell::new(Fonts::new()));
}
pub(super) fn fonts() -> Rc<RefCell<Fonts>> {
    FONTS.with(Rc::clone)
}

impl Fonts {
    fn new() -> Fonts {
        let mut db = fontdb::Database::new();
        for f in FILES {
            db.load_font_source(fontdb::Source::Binary(Arc::new(f)));
        }
        let mut own = HashSet::new();
        for f in &FILES[..1] {
            if let Some(f) = swash::FontRef::from_index(f, 0) {
                f.charmap().enumerate(|c, _| own.extend(char::from_u32(c)));
            }
        }
        Fonts { system: FontSystem::new_with_locale_and_db("id".into(), db), own, whole: false, mono: "monospace".into(), mono_weights: vec![400], talls: HashMap::new(), scaler: ScaleContext::new(), stamps: HashMap::new(), recent: HashMap::new() }
    }
    /// Huruf yang tidak ada di huruf bawaan, misalnya Arab, diambil dari komputernya; daftarnya baru dibaca saat diperlukan.
    fn prepare(&mut self, text: &str, t: &Txt, changes: &[(Range<usize>, Change)]) {
        let mono = t.face == Face::Mono || changes.iter().any(|c| matches!(c.1, Change::Face(Face::Mono)));
        if self.whole || t.icon || !mono && text.chars().all(|c| c <= ' ' || self.own.contains(&c)) {
            return;
        }
        self.whole = true;
        let db = self.system.db_mut();
        db.load_system_fonts();
        let has = |name: &str| db.faces().any(|f| f.families.iter().any(|n| n.0 == name));
        if let Some(name) = ["Cascadia Mono", "JetBrains Mono", "SF Mono", "Menlo", "DejaVu Sans Mono", "Ubuntu Mono", "Noto Sans Mono", "Liberation Mono", "Courier New"].into_iter().find(|n| has(n)) {
            self.mono = name.into();
            self.mono_weights = db.faces().filter(|f| f.style == fontdb::Style::Normal && f.families.iter().any(|n| n.0 == name)).map(|f| f.weight.0).collect();
        }
    }
    fn tall(&mut self, font: fontdb::ID, weight: fontdb::Weight) -> (f32, f32) {
        if let Some(t) = self.talls.get(&font) {
            return *t;
        }
        let t = self.system.get_font(font, weight).map_or((RISE, TALL - RISE), |f| {
            let m = f.as_swash().metrics(&[]);
            let em = f32::from(m.units_per_em).max(1.0);
            (m.ascent / em, (m.descent + m.leading) / em)
        });
        self.talls.insert(font, t);
        t
    }

    /// Gambar hurufnya; `part` bagian piksel dari letaknya, dalam seperempat.
    pub fn stamp(&mut self, g: &Glyph, scale: f32, part: u8) -> Option<Rc<Stamp>> {
        let size = g.size * scale;
        let thick = g.mark & THICK != 0;
        let key = (g.font, g.id, size.to_bits(), part, thick, g.slant, g.weight.0);
        if let Some(s) = self.stamps.get(&key) {
            return s.clone();
        }
        if self.stamps.len() >= MOST_STAMPS {
            self.stamps.clear();
        }
        let font = self.system.get_font(g.font, g.weight)?;
        let face = font.as_swash();
        let mut builder = self.scaler.builder(face).size(size).hint(false);
        if let Some(v) = face.variations().find_by_tag(swash::tag_from_bytes(b"wght")) {
            let weight = f32::from(g.weight.0).clamp(v.min_value(), v.max_value());
            builder = builder.variations(&[("wght", weight)]);
        }
        let mut scaler = builder.build();
        let sources = [Source::ColorOutline(0), Source::ColorBitmap(StrikeWith::BestFit), Source::Outline];
        let mut render = Render::new(&sources);
        render.offset(swash::zeno::Vector::new(f32::from(part) / 4.0, 0.0));
        if thick {
            render.embolden(size * 0.022);
        }
        if g.slant {
            render.transform(Some(swash::zeno::Transform::skew(swash::zeno::Angle::from_degrees(12.0), swash::zeno::Angle::from_degrees(0.0))));
        }
        let made = render.render(&mut scaler, g.id).filter(|i| i.placement.width > 0 && i.placement.height > 0).map(|i| {
            let (p, color) = (i.placement, i.content == Content::Color);
            // Warnanya dikalikan kepekatannya, dan urutannya menjadi BGRA.
            let data = if color { i.data.chunks_exact(4).flat_map(|c| { let a = u32::from(c[3]); [2, 1, 0].map(|n: usize| (u32::from(c[n]) * a / 255) as u8).into_iter().chain([c[3]]) }).collect() } else { i.data };
            Rc::new(Stamp { left: p.left, top: p.top, w: p.width as i32, h: p.height as i32, color, data })
        });
        self.stamps.insert(key, made.clone());
        made
    }

    /// Teks yang sering ditulis ulang tidak perlu ditata lagi.
    pub fn quick(&mut self, text: &str, t: &Txt, w: f32, h: f32) -> Rc<Shaped> {
        let (line, tall) = match t.line {
            Line::Natural => (0, 0.0),
            Line::Block(v) => (1, v),
            Line::Least(v) => (2, v),
        };
        let key: Memo = (text.to_owned(), [t.size.to_bits(), t.weight as u32, tall.to_bits(), t.face as u32], t.icon, t.wrap, line + if t.top { 8 } else { 0 } + if t.back { 16 } else { 0 }, t.align as u8, [w.to_bits(), h.to_bits()]);
        if let Some(s) = self.recent.get(&key) {
            return s.clone();
        }
        if self.recent.len() >= MOST_RECENT {
            self.recent.clear();
        }
        let made = Rc::new(self.shape(text, t, (w, h), &[], None, false, !t.wrap && !t.icon));
        self.recent.insert(key, made.clone());
        made
    }

    fn attrs<'a>(t: &Txt, mono: &'a str) -> Attrs<'a> {
        let (family, weight) = match (t.icon, t.face) {
            (true, _) => (Family::Name("HanzDeck Ikon"), 400),
            (_, Face::Script) => (Family::Name("HanzDeck Tulis"), 400),
            (_, Face::Mono) => (Family::Name(mono), t.weight),
            _ => (Family::Name("HanzDeck Sans"), t.weight),
        };
        Attrs::new().family(family).weight(Weight(weight)).metadata(if t.icon && t.weight >= 600 { THICK } else { 0 })
    }

    #[allow(clippy::too_many_arguments)]
    fn shape(&mut self, text: &str, t: &Txt, room: (f32, f32), changes: &[(Range<usize>, Change)], spacing: Option<(f32, f32)>, back: bool, trim: bool) -> Shaped {
        self.prepare(text, t, changes);
        let (mono_name, weights) = (self.mono.clone(), self.mono_weights.clone());
        let plain = Fonts::attrs(t, &mono_name);
        let mut cuts: Vec<usize> = changes.iter().flat_map(|c| [c.0.start.min(text.len()), c.0.end.min(text.len())]).chain([0, text.len()]).collect();
        cuts.sort_unstable();
        cuts.dedup();
        let spans = cuts.windows(2).map(|c| {
            let mut a = plain.clone();
            let mut style = *t;
            for (r, change) in changes.iter().filter(|x| x.0.start <= c[0] && c[1] <= x.0.end.min(text.len())) {
                let _ = r;
                match change {
                    Change::Weight(w) => a.weight = Weight(*w),
                    Change::Italic => a.style = Style::Italic,
                    Change::Underline => a.metadata |= UNDER,
                    Change::Size(s) => a = a.metrics(Metrics::new(*s, *s * TALL)),
                    Change::Face(f) => {
                        style.face = *f;
                        a.family = Fonts::attrs(&style, &mono_name).family;
                    }
                }
            }
            if style.face == Face::Mono && !t.icon {
                // Ketebalan yang tidak ada membuat huruf lain yang terpilih, jadi dipakai yang terdekat lalu ditebalkan sendiri.
                let near = weights.iter().copied().min_by_key(|w| w.abs_diff(a.weight.0)).unwrap_or(400);
                if a.weight.0 >= 600 && near < 600 {
                    a.metadata |= THICK;
                }
                a.weight = Weight(near);
            }
            (&text[c[0]..c[1]], a)
        });
        let mut b = Buffer::new_empty(Metrics::new(t.size, t.size * TALL));
        b.set_wrap(if t.wrap { Wrap::WordOrGlyph } else { Wrap::None });
        b.set_size(t.wrap.then_some(room.0.max(1.0)), None);
        b.set_rich_text(spans, &plain, Shaping::Advanced, Some(cosmic_text::Align::Left));
        b.shape_until_scroll(&mut self.system, false);

        // Awal tiap paragraf di dalam teks utuhnya.
        let mut starts = vec![0];
        starts.extend(text.match_indices('\n').map(|m| m.0 + 1));
        let end_of = |i: usize| starts.get(i + 1).map_or(text.len(), |s| s - 1);
        let (mut rows, mut y): (Vec<Row>, f32) = (vec![], 0.0);
        for run in b.layout_runs() {
            let start = starts.get(run.line_i).copied().unwrap_or(text.len());
            let (mut rise, mut drop) = (0f32, 0f32);
            let glyphs: Vec<Glyph> = run
                .glyphs
                .iter()
                .map(|g| {
                    let (a, d) = self.tall(g.font_id, g.font_weight);
                    (rise, drop) = (rise.max(a * g.font_size), drop.max(d * g.font_size));
                    let slant = g.cache_key_flags.contains(cosmic_text::CacheKeyFlags::FAKE_ITALIC);
                    Glyph { x: g.x, w: g.w, from: start + g.start, to: start + g.end, back: g.level.is_rtl(), font: g.font_id, weight: g.font_weight, id: g.glyph_id, size: g.font_size, dx: g.x_offset * g.font_size, dy: g.y_offset * g.font_size, slant, mark: g.metadata }
                })
                .collect();
            if glyphs.is_empty() || !t.icon && t.face != Face::Script && t.face != Face::Mono {
                // Huruf pengganti yang lebih tinggi tidak boleh menggeser barisnya.
                let size = glyphs.iter().map(|g| g.size).fold(if glyphs.is_empty() { t.size } else { 0.0 }, f32::max);
                let mono = changes.iter().any(|c| matches!(c.1, Change::Face(Face::Mono)) && c.0.start == 0 && c.0.end >= text.len());
                if !mono {
                    (rise, drop) = (size * RISE, size * (TALL - RISE));
                }
            }
            let (from, to) = (glyphs.iter().map(|g| g.from).min().unwrap_or(start), glyphs.iter().map(|g| g.to).max().unwrap_or(start));
            let w = glyphs.iter().map(|g| g.x + g.w).fold(0.0, f32::max);
            let ink = glyphs.iter().filter(|g| !text[g.from..g.to].trim().is_empty()).map(|g| g.x + g.w).fold(0.0, f32::max);
            if let Some(last) = rows.last_mut().filter(|r: &&mut Row| r.to > start || r.from >= start && from > r.to) {
                last.to = last.to.max(from); // spasi yang hilang di ujung lipatan
            }
            let (tall, base) = match (spacing, t.line) {
                (Some(s), _) => s,
                (_, Line::Block(h)) => (h, h * rise / (rise + drop).max(0.1)),
                (_, Line::Least(h)) => (h.max(rise + drop), rise),
                _ => (rise + drop, rise),
            };
            rows.push(Row { from, to: if run.line_i + 1 >= starts.len() && glyphs.is_empty() { from } else { to }, x: 0.0, top: y, tall, base, w, ink, back: run.rtl || back, glyphs });
            y += tall;
        }
        // Spasi di ujung paragraf tetap bisa ditempati kursor.
        for i in 0..rows.len() {
            let paragraph = starts.partition_point(|s| *s <= rows[i].from) - 1;
            if rows.get(i + 1).is_none_or(|n| n.from > end_of(paragraph)) {
                rows[i].to = end_of(paragraph).max(rows[i].from);
            }
        }
        let mut made = Shaped { w: rows.iter().map(|r| r.w).fold(0.0, f32::max), ink: rows.iter().map(|r| r.ink).fold(0.0, f32::max), tall: y, rows };
        if trim {
            self.trim(&mut made, t, room);
        }
        let down = if t.top { 0.0 } else { (room.1 - made.tall) / 2.0 };
        for r in &mut made.rows {
            let free = room.0 - r.ink.min(r.w);
            // Tulisan milik pengguna tetap di sisi yang sama walau dibaca dari kanan.
            r.x = match (t.align, r.back && !t.back) {
                (Align::Center, _) => free / 2.0,
                (Align::Right, false) | (Align::Left, true) => free,
                _ => 0.0,
            };
            r.top += down;
        }
        made
    }
    /// Yang tidak muat diakhiri elipsis: di ujung baris, dan di baris terakhir yang masih muat tingginya.
    fn trim(&mut self, s: &mut Shaped, t: &Txt, room: (f32, f32)) {
        let fits = if t.wrap { s.rows.iter().take_while(|r| r.top + r.tall <= room.1 + 0.6).count().max(1) } else { s.rows.len() };
        let more = fits < s.rows.len();
        s.rows.truncate(fits);
        let n = s.rows.len();
        if !more && s.rows.iter().all(|r| r.ink <= room.0 + 0.05) {
            return;
        }
        let mut dots = self.shape("…", &Txt { wrap: false, align: Align::Left, top: true, ..*t }, (1e4, 1e4), &[], None, false, false);
        let Some(dots) = dots.rows.pop() else { return };
        for (i, r) in s.rows.iter_mut().enumerate() {
            if r.ink <= room.0 + 0.05 && !(more && i + 1 == n) {
                continue;
            }
            let most = (room.0 - dots.w).max(0.0);
            if r.back {
                let cut = (r.w - most).max(0.0);
                r.glyphs.retain(|g| g.x >= cut - 0.01);
                let left = r.glyphs.iter().map(|g| g.x).fold(f32::MAX, f32::min);
                let shift = dots.w - if left == f32::MAX { 0.0 } else { left };
                r.glyphs.iter_mut().for_each(|g| g.x += shift);
            } else {
                r.glyphs.retain(|g| g.x + g.w <= most + 0.01);
            }
            let end = if r.back { 0.0 } else { r.glyphs.iter().map(|g| g.x + g.w).fold(0.0, f32::max) };
            r.glyphs.extend(dots.glyphs.iter().map(|g| Glyph { x: end + g.x, from: r.to, to: r.to, ..*g }));
            r.w = r.glyphs.iter().map(|g| g.x + g.w).fold(0.0, f32::max);
            r.ink = r.w;
        }
        s.w = s.rows.iter().map(|r| r.w).fold(0.0, f32::max);
        s.ink = s.rows.iter().map(|r| r.ink).fold(0.0, f32::max);
        s.tall = s.rows.iter().map(|r| r.tall).sum();
    }
}

/// Teks yang sudah ditata di dalam kotak; gaya sebagian hurufnya masih bisa diubah.
pub struct Layout {
    text: String,
    style: Txt,
    room: Cell<(f32, f32)>,
    changes: RefCell<Vec<(Range<usize>, Change)>>,
    spacing: Cell<Option<(f32, f32)>>,
    back: Cell<bool>,
    trim: Cell<bool>,
    shaped: RefCell<OnceCell<Rc<Shaped>>>,
}

impl Layout {
    pub(super) fn new(text: &str, t: &Txt, w: f32, h: f32) -> Layout {
        Layout { text: text.to_owned(), style: *t, room: Cell::new((w.max(0.0), h.max(0.0))), changes: RefCell::default(), spacing: Cell::new(None), back: Cell::new(false), trim: Cell::new(!t.wrap && !t.icon), shaped: RefCell::default() }
    }
    pub(super) fn shaped(&self) -> Rc<Shaped> {
        self.shaped
            .borrow()
            .get_or_init(|| Rc::new(fonts().borrow_mut().shape(&self.text, &self.style, self.room.get(), &self.changes.borrow(), self.spacing.get(), self.back.get(), self.trim.get())))
            .clone()
    }
    fn stale(&self) {
        self.shaped.borrow_mut().take();
    }

    /// Lebar termasuk spasi di ujungnya, dan tinggi semua barisnya.
    pub fn size(&self) -> (f32, f32) {
        let s = self.shaped();
        (s.w, s.tall)
    }
    /// Lebar tanpa spasi di ujungnya.
    pub fn wide(&self) -> f32 {
        self.shaped().ink
    }
    pub fn lines(&self) -> usize {
        self.shaped().rows.len()
    }
    /// Tiap barisnya: byte akhirnya, dan tingginya.
    pub(super) fn rows(&self) -> Vec<(usize, f32)> {
        let s = self.shaped();
        // Spasi atau tanda baris baru di antara dua baris ikut ke baris sebelumnya.
        (0..s.rows.len()).map(|i| (s.rows.get(i + 1).map_or(self.text.len(), |n| n.from), s.rows[i].tall)).collect()
    }
    /// Kotak tulisannya di dalam tempatnya: kiri, atas, lebar tanpa spasi di ujungnya, dan tinggi.
    pub(super) fn frame(&self) -> [f32; 4] {
        self.shaped().frame()
    }
    /// Tinggi baris pertama dan letak garis dasarnya.
    pub fn first(&self) -> (f32, f32) {
        self.shaped().rows.first().map_or((self.style.size * TALL, self.style.size * RISE), |r| (r.tall, r.base))
    }
    /// Jarak baris tetap, dan letak garis dasar di dalamnya.
    pub fn space(&self, line: f32, rise: f32) {
        self.spacing.set(Some((line, rise)));
        self.stale();
    }
    pub fn change(&self, part: Range<usize>, to: Change) {
        self.changes.borrow_mut().push((part, to));
        self.stale();
    }
    /// Dibaca dari kanan ke kiri, jadi menempel di tepi kanan.
    pub fn from_right(&self) {
        self.back.set(true);
        self.stale();
    }
    /// Baris yang melewati tinggi ini dibuang, dan yang terakhir diakhiri elipsis.
    pub fn trim_at(&self, tall: f32) {
        self.room.set((self.room.get().0, tall));
        self.trim.set(true);
        self.stale();
    }

    fn row_of(s: &Shaped, byte: usize) -> Option<&Row> {
        s.rows.iter().rev().find(|r| r.from <= byte).or(s.rows.first())
    }
    /// Kotak kursor di depan byte ini.
    pub fn caret(&self, byte: usize) -> Rect {
        let s = self.shaped();
        let Some(r) = Layout::row_of(&s, byte) else { return rect(0.0, 0.0, 0.0, self.style.size * TALL) };
        rect(r.x + Layout::x_of(r, byte), r.top, 0.0, r.tall)
    }
    fn x_of(r: &Row, byte: usize) -> f32 {
        if let Some(g) = r.glyphs.iter().find(|g| g.from <= byte && byte < g.to) {
            let part = (byte - g.from) as f32 / (g.to - g.from) as f32;
            return if g.back { g.x + g.w * (1.0 - part) } else { g.x + g.w * part };
        }
        if byte <= r.from { if r.back { r.w } else { 0.0 } } else if r.back { r.glyphs.iter().map(|g| g.x).fold(r.w, f32::min) } else { r.w }
    }
    /// Kotak-kotak di belakang bagian teks ini.
    pub fn boxes(&self, part: Range<usize>) -> Vec<Rect> {
        let s = self.shaped();
        let mut all: Vec<Rect> = vec![];
        for r in s.rows.iter().filter(|r| r.from < part.end && part.start <= r.to) {
            let mut parts: Vec<(f32, f32)> = r.glyphs.iter().filter(|g| g.from < part.end && part.start < g.to).map(|g| (g.x, g.x + g.w)).collect();
            parts.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut joined: Vec<(f32, f32)> = vec![];
            for p in parts {
                match joined.last_mut() {
                    Some(l) if p.0 <= l.1 + 0.6 => l.1 = l.1.max(p.1),
                    _ => joined.push(p),
                }
            }
            if joined.is_empty() {
                joined.push((Layout::x_of(r, part.start), Layout::x_of(r, part.start)));
            }
            all.extend(joined.into_iter().map(|(a, b)| rect(r.x + a, r.top, b - a, r.tall)));
        }
        all
    }
    /// Byte yang paling dekat dengan titik ini, sebagai letak kursor.
    pub fn at(&self, x: f32, y: f32) -> usize {
        let s = self.shaped();
        let Some(r) = s.rows.iter().find(|r| y < r.top + r.tall).or(s.rows.last()) else { return 0 };
        let x = x - r.x;
        let Some(g) = r.glyphs.iter().min_by(|a, b| {
            let far = |g: &Glyph| if x < g.x { g.x - x } else if x > g.x + g.w { x - g.x - g.w } else { 0.0 };
            far(a).total_cmp(&far(b))
        }) else {
            return r.from;
        };
        let right = x >= g.x + g.w / 2.0;
        if right != g.back { g.to } else { g.from }
    }
}
