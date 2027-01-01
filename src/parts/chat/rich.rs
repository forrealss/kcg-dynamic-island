//! Teks dengan format Markdown sederhana. Saat jawabannya bertambah, hanya blok yang berubah yang ditata ulang.
use crate::{
    Act,
    core::chat::{
        from_right,
        markdown::{self, Block, Kind, Span},
    },
    geom::{Rect, rect},
    gfx::{Change, Face, Gfx, Layout, Line, Txt},
    parts::kit,
    theme::{Color, WHITE},
    ui::Ui,
};
const LINE: f32 = 21.0;
const CODE_HEAD: f32 = 32.0;

/// Teks yang sudah ditata dengan tinggi baris tetap.
pub struct Laid {
    layout: Layout,
    pub w: f32,
    pub h: f32,
    /// Latar potongan kode, dan tautan beserta letaknya.
    code: Vec<Rect>,
    links: Vec<(Rect, String)>,
}

/// Menata potongan-potongan teks selebar `w`; `most` tinggi terbanyaknya, sisanya elipsis.
pub fn lay(g: &Gfx, spans: &[Span], t: Txt, line: Line, w: f32, most: Option<f32>, rtl: bool) -> Option<Laid> {
    let text: String = spans.iter().map(|s| s.text.as_str()).collect();
    let layout = g.layout(&text, &t.wrap().top(), w, most.unwrap_or(1e6)).ok()?;
    let (mut from, mut marked, mut linked) = (0, vec![], vec![]);
    if rtl {
        layout.from_right();
    }
    for s in spans {
        let r = from..from + s.text.len();
        from = r.end;
        if s.bold {
            layout.change(r.clone(), Change::Weight(600));
        }
        if s.italic {
            layout.change(r.clone(), Change::Italic);
        }
        if s.code {
            layout.change(r.clone(), Change::Face(Face::Mono));
            layout.change(r.clone(), Change::Size(t.size * 13.0 / 14.0));
            marked.push(r.clone());
        }
        if let Some(to) = &s.link {
            layout.change(r.clone(), Change::Underline);
            linked.push((r, to));
        }
    }
    let (tall, rise) = layout.first();
    let (line, rise) = match line {
        Line::Natural => (tall, rise),
        Line::Block(line) => (line, line * rise / tall),
        Line::Least(line) => (line.max(tall), rise),
    };
    layout.space(line, rise);
    let (w, all) = (layout.wide(), layout.size().1);
    let h = layout.lines().max(1) as f32 * line;
    let h = most.map_or(h, |most| h.min((most / line).floor() * line));
    if most.is_some_and(|most| all > most) {
        layout.trim_at(h);
    }
    // Latar kodenya setinggi hurufnya, bukan setinggi barisnya.
    let places = |r: &std::ops::Range<usize>| layout.boxes(r.clone()).into_iter().filter(|r| r.w > 0.0);
    let code = marked.iter().flat_map(places).map(|r| rect(r.x, r.y + rise - 12.1, r.w, 15.1)).collect();
    let links = linked.iter().flat_map(|(r, to)| places(r).map(|p| (p, (*to).clone()))).collect();
    Some(Laid { w, h, code, links, layout })
}

impl Laid {
    pub fn paint(&self, ui: &mut Ui, x: f32, y: f32, c: Color, mut link: impl FnMut(usize) -> Act) {
        for r in &self.code {
            ui.g.fill(r.moved(x, y), 0.0, ui.th.soft);
        }
        ui.g.draw(&self.layout, x, y, c);
        for (i, (r, address)) in self.links.iter().enumerate() {
            ui.tip(r.moved(x, y), address, false);
            ui.hit(r.moved(x, y), link(i));
        }
    }
}

pub fn plain(text: &str) -> [Span; 1] {
    [Span { text: text.into(), ..Default::default() }]
}

struct Placed {
    block: Block,
    /// Letak atasnya di dalam jawaban, dan tingginya.
    y: f32,
    h: f32,
    /// Tanda butir atau nomornya, dan letak isinya.
    mark: Option<Laid>,
    x: f32,
    body: Option<Laid>,
}

/// Satu jawaban.
#[derive(Default)]
pub struct Rich {
    blocks: Vec<Placed>,
    w: f32,
    rtl: bool,
    pub tall: f32,
}

impl Rich {
    pub fn wide(&self) -> f32 {
        self.w
    }
    pub fn update(&mut self, g: &Gfx, text: &str, w: f32) {
        let (next, rtl) = (markdown::parse(text), from_right(text));
        if (self.w, self.rtl) != (w, rtl) {
            self.blocks.clear();
            (self.w, self.rtl) = (w, rtl);
        }
        let same = self.blocks.iter().zip(&next).take_while(|(a, b)| a.block == **b).count();
        self.blocks.truncate(same);
        self.tall = self.blocks.last().map_or(0.0, |b| b.y + b.h);
        for block in next.into_iter().skip(same) {
            let list = block.in_list() && self.blocks.last().is_some_and(|b| b.block.in_list());
            let y = self.tall + if self.blocks.is_empty() { 0.0 } else if list { 4.0 } else { 10.0 };
            let body = |size: f32, bold: bool, x: f32| {
                let t = Txt::new(size, WHITE);
                lay(g, &markdown::inline(&block.text), if bold { t.bold() } else { t }, Line::Block(LINE), w - x, None, rtl)
            };
            let sign = |text: &str| lay(g, &plain(text), Txt::new(14.0, WHITE), Line::Block(LINE), 60.0, None, rtl);
            let (mark, x, body) = match block.kind {
                Kind::Rule => (None, 0.0, None),
                Kind::Code => {
                    let span = [Span { code: true, ..plain(&block.text)[0].clone() }];
                    (None, 12.0, lay(g, &span, Txt::new(12.5 * 14.0 / 13.0, WHITE), Line::Least(18.0), w - 24.0, None, false))
                }
                Kind::Bullet(level) => {
                    let x = 20.0 + level as f32 * 18.0;
                    (sign("•"), x, body(14.0, false, x))
                }
                Kind::Number(level) => {
                    let mark = sign(&block.mark);
                    let x = 10.0 + mark.as_ref().map_or(18.0, |m| m.w.max(18.0)) + level as f32 * 18.0;
                    (mark, x, body(14.0, false, x))
                }
                Kind::Heading(level) => (None, 0.0, body(if level <= 2 { 17.0 } else { 15.0 }, true, 0.0)),
                Kind::Quote => (None, 16.0, body(14.0, false, 16.0)),
                Kind::Paragraph => (None, 0.0, body(14.0, false, 0.0)),
            };
            let h = match block.kind {
                Kind::Rule => 1.0,
                Kind::Code => CODE_HEAD + body.as_ref().map_or(0.0, |b| b.h) + 10.0,
                _ => body.as_ref().map_or(LINE, |b| b.h),
            };
            self.tall = y + h;
            self.blocks.push(Placed { block, y, h, mark, x, body });
        }
    }

    /// Isi blok kode ini, untuk disalin.
    pub fn code(&self, block: usize) -> Option<&str> {
        self.blocks.get(block).filter(|b| b.block.kind == Kind::Code).map(|b| b.block.text.as_str())
    }
    pub fn link(&self, block: usize, link: usize) -> Option<&str> {
        self.blocks.get(block)?.body.as_ref()?.links.get(link).map(|l| l.1.as_str())
    }

    /// `view` daerah yang terlihat. `copy` dan `link` memberi perintah untuk blok ini; `done` benar bila kodenya baru disalin.
    pub fn paint(&self, ui: &mut Ui, x: f32, y: f32, view: Rect, copy: impl Fn(usize) -> Act, link: impl Fn(usize, usize) -> Act, done: impl Fn(usize) -> bool) {
        for (i, b) in self.blocks.iter().enumerate() {
            let all = rect(x, y + b.y, self.w, b.h);
            if all.bottom() < view.y || all.y > view.bottom() {
                continue;
            }
            match b.block.kind {
                Kind::Rule => ui.g.fill(all, 0.0, ui.th.track),
                Kind::Code => {
                    ui.card(all);
                    ui.text(&b.block.mark, rect(all.x + 12.0, all.y + 4.0, all.w - 60.0, 28.0), ui.dim(12.0));
                    let fg = ui.th.fg;
                    kit::copy(ui, rect(all.right() - 31.0, all.y + 5.0, 26.0, 26.0), 11.0, fg, done(i), copy(i), true);
                    if let Some(l) = &b.body {
                        // Latarnya sudah digambar untuk seluruh bloknya.
                        ui.g.draw(&l.layout, all.x + 12.0, all.y + CODE_HEAD, ui.th.fg);
                    }
                }
                kind => {
                    if let Some(m) = &b.mark {
                        let lead = if let Kind::Bullet(_) = kind { 16.0 } else { m.w.max(18.0) + 6.0 };
                        // Teks kanan ke kiri menempel di tepi kanan kotak tatanannya, yang selebar 60.
                        ui.g.draw(&m.layout, if self.rtl { all.right() - b.x + lead - 60.0 } else { all.x + b.x - lead }, all.y, ui.th.dim);
                    }
                    if let Some(l) = &b.body {
                        l.paint(ui, if self.rtl { all.x } else { all.x + b.x }, all.y, if kind == Kind::Quote { ui.th.dim } else { ui.th.fg }, |n| link(i, n));
                    }
                }
            }
        }
    }
}
