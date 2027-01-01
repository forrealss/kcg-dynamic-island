//! Berkas Markdown dengan format sederhana: judul, daftar, kutipan, kode, garis, tabel, dan tautan.
use super::text::{boxes, from_right, mono, whole};
use crate::{
    Act,
    geom::{Rect, rect},
    gfx::{Gfx, Line, Txt},
    parts::kit,
    theme::WHITE,
    ui::Ui,
};
use windows::Win32::Graphics::DirectWrite::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Paragraph,
    Heading,
    Bullet,
    Number,
    Quote,
    Code,
    Rule,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Block {
    pub kind: Kind,
    pub text: String,
    /// Tingkat judul, atau kedalaman daftar mulai dari 0.
    pub level: usize,
    /// Nomor pada daftar bernomor, atau bahasa pada blok kode.
    pub mark: String,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub link: Option<String>,
}

pub fn parse(text: &str) -> Vec<Block> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = text.split('\n').collect();
    let (mut all, mut paragraph, mut i): (Vec<Block>, String, usize) = (vec![], String::new(), 0);
    fn flush(all: &mut Vec<Block>, p: &mut String) {
        if !p.is_empty() {
            all.push(Block { kind: Kind::Paragraph, text: std::mem::take(p), level: 0, mark: String::new() });
        }
    }
    fn add(all: &mut Vec<Block>, p: &mut String, kind: Kind, text: &str, level: usize, mark: String) {
        flush(all, p);
        all.push(Block { kind, text: text.into(), level, mark });
    }
    while i < lines.len() {
        let line = lines[i].trim_end();
        let trimmed = line.trim_start();
        let indent = line.chars().count() - trimmed.chars().count();
        let depth = (indent / 2).min(3);
        let fence = ['`', '~'].into_iter().find(|c| trimmed.chars().take_while(|t| t == c).count() >= 3).filter(|c| !trimmed.trim_start_matches(*c).contains('`'));
        if let Some(c) = fence {
            let count = trimmed.chars().take_while(|t| *t == c).count();
            let language = trimmed.trim_start_matches(c).trim().to_owned();
            let mut code: Vec<String> = vec![];
            i += 1;
            while i < lines.len() {
                let end = lines[i].trim();
                if end.chars().count() >= count && end.chars().all(|e| e == c) {
                    break;
                }
                let own = lines[i].trim_end();
                let lead = own.len() - own.trim_start().len();
                code.push(own.get(indent.min(lead)..).unwrap_or(own).to_owned());
                i += 1;
            }
            add(&mut all, &mut paragraph, Kind::Code, &code.join("\n"), 0, language);
        } else if trimmed.is_empty() {
            flush(&mut all, &mut paragraph);
        } else if is_rule(trimmed) {
            add(&mut all, &mut paragraph, Kind::Rule, "", 0, String::new());
        } else if let Some((level, text)) = heading(trimmed) {
            add(&mut all, &mut paragraph, Kind::Heading, text, level, String::new());
        } else if let Some(text) = ["- ", "* ", "+ ", "• ", "-\t", "*\t"].iter().find_map(|b| trimmed.strip_prefix(b)) {
            add(&mut all, &mut paragraph, Kind::Bullet, text.trim_start(), depth, String::new());
        } else if let Some((number, text)) = numbered(trimmed) {
            add(&mut all, &mut paragraph, Kind::Number, text, depth, format!("{number}."));
        } else if let Some(quote) = trimmed.strip_prefix('>') {
            let quote = quote.trim_start();
            match all.last_mut().filter(|b| b.kind == Kind::Quote && paragraph.is_empty()) {
                Some(last) => last.text = format!("{}\n{quote}", last.text),
                None => add(&mut all, &mut paragraph, Kind::Quote, quote, 0, String::new()),
            }
        } else if trimmed.starts_with('|') {
            let rows: Vec<&str> = lines[i..].iter().map(|l| l.trim()).take_while(|l| l.starts_with('|')).collect();
            i += rows.len() - 1;
            add(&mut all, &mut paragraph, Kind::Code, &table(&rows), 0, String::new());
        } else if let Some(item) = all.last_mut().filter(|b| matches!(b.kind, Kind::Bullet | Kind::Number) && indent >= 2 && paragraph.is_empty() && i > 0 && !lines[i - 1].trim().is_empty()) {
            // Baris menjorok tepat di bawah butir daftar masih bagian dari butir itu.
            item.text = format!("{}\n{trimmed}", item.text);
        } else {
            if !paragraph.is_empty() {
                paragraph.push('\n');
            }
            paragraph.push_str(trimmed);
        }
        i += 1;
    }
    flush(&mut all, &mut paragraph);
    all
}

fn is_rule(s: &str) -> bool {
    s.starts_with(['-', '*', '_']) && s.chars().filter(|c| !c.is_whitespace()).count() >= 3 && s.chars().all(|c| c.is_whitespace() || s.starts_with(c))
}
fn heading(s: &str) -> Option<(usize, &str)> {
    let level = s.chars().take_while(|c| *c == '#').count();
    let rest = &s[level..];
    ((1..=6).contains(&level) && rest.starts_with(char::is_whitespace) && !rest.trim().is_empty()).then(|| (level, rest.trim_start().trim_end_matches(['#', ' '])))
}
fn numbered(s: &str) -> Option<(&str, &str)> {
    let n = s.bytes().take_while(u8::is_ascii_digit).count();
    let rest = s[n..].strip_prefix(['.', ')'])?;
    ((1..=3).contains(&n) && rest.starts_with(char::is_whitespace)).then(|| (&s[..n], rest.trim_start()))
}

/// Tabel ditampilkan sebagai teks berjarak tetap dengan kolom yang diluruskan.
fn table(rows: &[&str]) -> String {
    let divider = |r: &str| r.contains('-') && r.chars().all(|c| c.is_whitespace() || ":|-".contains(c));
    let cells: Vec<Vec<String>> = rows.iter().filter(|r| !divider(r)).map(|r| r.trim_matches('|').split('|').map(|c| spans(c.trim()).into_iter().map(|s| s.text).collect()).collect()).collect();
    let count = cells.iter().map(Vec::len).max().unwrap_or(0);
    let wide: Vec<usize> = (0..count).map(|n| cells.iter().filter_map(|c| c.get(n)).map(|c| c.chars().count()).max().unwrap_or(0)).collect();
    cells.iter().map(|row| row.iter().enumerate().map(|(n, c)| format!("{c:<0$}", wide[n])).collect::<Vec<_>>().join("  ").trim_end().to_owned()).collect::<Vec<_>>().join("\n")
}

/// Bagian teks dengan gayanya masing-masing.
pub fn spans(text: &str) -> Vec<Span> {
    fn read(t: &[char], style: &Span, out: &mut Vec<Span>) {
        let (mut from, mut i) = (0, 0);
        let plain = |a: usize, b: usize| Span { text: t[a..b].iter().collect(), ..style.clone() };
        while i < t.len() {
            let Some((end, found)) = mark(t, i, style) else {
                i += 1;
                continue;
            };
            if i > from {
                out.push(plain(from, i));
            }
            match found {
                Ok(span) => out.push(span),
                Err((a, b, style)) => read(&t[a..b], &style, out),
            }
            (i, from) = (end, end);
        }
        if from < t.len() {
            out.push(plain(from, t.len()));
        }
    }
    let mut out = vec![];
    read(&text.chars().collect::<Vec<_>>(), &Span::default(), &mut out);
    out
}

type Found = Result<Span, (usize, usize, Span)>;

/// Tanda yang mulai di huruf ke-`i`: akhirnya, dan potongan jadinya atau isi yang masih harus dibaca.
fn mark(t: &[char], i: usize, style: &Span) -> Option<(usize, Found)> {
    let word = |c: Option<&char>| c.is_some_and(|c| c.is_alphanumeric() || *c == '_');
    let space = |c: &char| c.is_whitespace();
    let before = i.checked_sub(1).and_then(|p| t.get(p));
    let text = |a: usize, b: usize| t[a..b].iter().collect::<String>();
    let c = t[i];
    if c == '`' {
        let n = t[i..].iter().take_while(|c| **c == '`').count();
        let mut j = i + n + 1;
        while j < t.len() {
            let run = t[j..].iter().take_while(|c| **c == '`').count();
            if run == n && t[j - 1] != '`' {
                return Some((j + n, Ok(Span { text: text(i + n, j).trim_matches(' ').into(), code: true, ..style.clone() })));
            }
            j += run.max(1);
        }
        return None;
    }
    if (c == '*' || c == '_') && t.get(i + 1) == Some(&c) && t.get(i + 2).is_some_and(|n| !space(n)) {
        let end = (i + 3..t.len().saturating_sub(1)).find(|j| t[*j] == c && t[*j + 1] == c && !space(&t[*j - 1]));
        if let Some(j) = end {
            return Some((j + 2, Err((i + 2, j, Span { bold: true, ..style.clone() }))));
        }
    }
    if (c == '*' || c == '_') && !word(before) && before != Some(&'*') && t.get(i + 1).is_some_and(|n| !space(n) && *n != '*') {
        let end = (i + 2..t.len()).find(|j| t[*j] == c).filter(|j| !space(&t[*j - 1]) && !word(t.get(j + 1)));
        if let Some(j) = end {
            return Some((j + 1, Err((i + 1, j, Span { italic: true, ..style.clone() }))));
        }
    }
    let starts = |at: usize, s: &str| s.chars().enumerate().all(|(n, c)| t.get(at + n) == Some(&c));
    let web = |at: usize| starts(at, "https://") || starts(at, "http://");
    if c == '['
        && let Some(close) = (i + 1..t.len()).find(|j| matches!(t[*j], ']' | '\n')).filter(|j| t[*j] == ']' && *j > i + 1)
        && t.get(close + 1) == Some(&'(')
        && web(close + 2)
        && let Some(end) = (close + 2..t.len()).find(|j| t[*j] == ')' || space(&t[*j])).filter(|j| t[*j] == ')')
    {
        return Some((end + 1, Ok(Span { text: text(i + 1, close), link: Some(text(close + 2, end)), ..style.clone() })));
    }
    if c == 'h' && web(i) {
        let mut end = i + t[i..].iter().take_while(|c| !space(c) && !"<>()[]".contains(**c)).count();
        while ".,;:!?'\"*".contains(t[end - 1]) {
            end -= 1;
        }
        return Some((end, Ok(Span { text: text(i, end), link: Some(text(i, end)), ..style.clone() })));
    }
    None
}

/// Satu blok beserta letaknya; dihitung di thread latar.
struct Placed {
    block: Block,
    spans: Vec<Span>,
    y: f32,
    h: f32,
    /// Jarak teksnya dari tepi kiri bloknya.
    x: f32,
}

pub struct Document {
    blocks: Vec<Placed>,
    tall: f32,
    /// Semua alamat tautan, menurut nomor yang dikirim saat diklik.
    pub links: Vec<String>,
}

const MARGIN: f32 = 26.0;
const LINE: f32 = 21.0;
const CODE_LINE: f32 = 18.0;
/// Letak garis dasar di baris setinggi `LINE`.
const RISE: f32 = LINE * 0.8113;

/// Lebar tempat butir atau nomornya, termasuk jaraknya ke teksnya.
fn sign(g: &Gfx, b: &Block) -> f32 {
    match b.kind {
        Kind::Bullet => 16.0,
        Kind::Number => g.measure(&b.mark, Txt::new(14.0, WHITE), 1e4).0.max(18.0) + 6.0,
        _ => 0.0,
    }
}
fn lead(g: &Gfx, b: &Block) -> f32 {
    match b.kind {
        Kind::Bullet | Kind::Number => 4.0 + b.level as f32 * 18.0 + sign(g, b),
        Kind::Quote => 16.0,
        Kind::Code => 12.0,
        _ => 0.0,
    }
}

/// Menata isi satu blok selebar `w`, lengkap dengan gaya tiap potongannya.
fn layout(g: &Gfx, b: &Block, spans: &[Span], w: f32) -> Option<IDWriteTextLayout> {
    let code = b.kind == Kind::Code;
    let size = match b.kind {
        Kind::Code => 12.5,
        Kind::Heading if b.level <= 2 => 17.0,
        Kind::Heading => 15.0,
        _ => 14.0,
    };
    let text: String = if code { b.text.clone() } else { spans.iter().map(|s| s.text.as_str()).collect() };
    let style = Txt { weight: if b.kind == Kind::Heading { 600 } else { 400 }, ..Txt::new(size, WHITE) }.wrap().top();
    let l = g.layout(&text, &style, w, 1e6).ok()?;
    unsafe {
        if code {
            // Garis dasarnya tetap milik hurufnya; sisa tinggi barisnya berada di bawahnya.
            let _ = l.SetFontFamilyName(mono(), whole());
            let (tall, rise) = first_line(&l);
            let _ = l.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, CODE_LINE.max(tall), rise);
            return Some(l);
        }
        let _ = l.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, LINE, RISE);
        if from_right(&text) {
            let _ = l.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT);
        }
        let mut at = 0;
        for s in spans {
            let r = DWRITE_TEXT_RANGE { startPosition: at, length: s.text.encode_utf16().count() as u32 };
            at += r.length;
            if s.code {
                let _ = l.SetFontFamilyName(mono(), r);
                let _ = l.SetFontSize(size - 1.0, r);
            }
            if s.bold {
                let _ = l.SetFontWeight(DWRITE_FONT_WEIGHT_SEMI_BOLD, r);
            }
            if s.italic {
                let _ = l.SetFontStyle(DWRITE_FONT_STYLE_ITALIC, r);
            }
            if s.link.is_some() {
                let _ = l.SetUnderline(true, r);
            }
        }
    }
    Some(l)
}

/// Tinggi baris pertamanya dan letak garis dasarnya.
fn first_line(l: &IDWriteTextLayout) -> (f32, f32) {
    let (mut all, mut n) = (vec![DWRITE_LINE_METRICS::default()], 0);
    if unsafe { l.GetLineMetrics(Some(&mut all), &mut n) }.is_err() {
        all.resize(n.max(1) as usize, Default::default());
        let _ = unsafe { l.GetLineMetrics(Some(&mut all), &mut n) };
    }
    (all[0].height, all[0].baseline)
}

impl Document {
    /// `room` lebar dan tinggi tempatnya; yang tidak muat menyisakan tempat untuk batang gulirnya.
    pub fn new(g: &Gfx, text: &str, room: (f32, f32)) -> Document {
        let made = Document::laid(g, text, room.0);
        if made.tall > room.1 { Document::laid(g, text, room.0 - crate::ui::BAR) } else { made }
    }
    fn laid(g: &Gfx, text: &str, room: f32) -> Document {
        let w = room - MARGIN * 2.0;
        let (mut y, mut links, mut before) = (8.0, vec![], None);
        let blocks = parse(text)
            .into_iter()
            .map(|block| {
                let item = |k: Kind| matches!(k, Kind::Bullet | Kind::Number);
                y += match before {
                    None => 0.0,
                    Some(k) if item(k) && item(block.kind) => 4.0,
                    _ => 10.0,
                };
                before = Some(block.kind);
                let spans = if block.kind == Kind::Code { vec![] } else { spans(&block.text) };
                links.extend(spans.iter().filter_map(|s| s.link.clone()));
                let x = lead(g, &block);
                let inner = w - x - if block.kind == Kind::Code { 12.0 } else { 0.0 };
                let mut m = DWRITE_TEXT_METRICS::default();
                let text = layout(g, &block, &spans, inner).is_some_and(|l| unsafe { l.GetMetrics(&mut m) }.is_ok());
                let h = match block.kind {
                    Kind::Rule => 1.0,
                    Kind::Code => 32.0 + m.height + 10.0,
                    _ if text => m.height,
                    _ => LINE,
                };
                let at = y;
                y += h;
                Placed { block, spans, y: at, h, x }
            })
            .collect();
        Document { blocks, tall: y + 24.0, links }
    }
    pub fn tall(&self) -> f32 {
        self.tall
    }
    pub fn code(&self, i: usize) -> &str {
        self.blocks.get(i).map_or("", |b| &b.block.text)
    }

    /// `copied` nomor blok kode yang baru saja disalin.
    pub fn paint(&self, ui: &mut Ui, r: Rect, at: f32, copied: Option<usize>) {
        let (x, w) = (r.x + MARGIN, r.w - MARGIN * 2.0);
        let mut link = 0;
        ui.g.clip(r);
        for (i, p) in self.blocks.iter().enumerate() {
            let y = r.y + p.y - at;
            let mine = p.spans.iter().filter(|s| s.link.is_some()).count();
            if y + p.h < r.y || y > r.bottom() {
                link += mine;
                continue;
            }
            let (g, b) = (ui.g, &p.block);
            let (fg, dim) = (ui.th.fg, ui.th.dim);
            let mut text = rect(x + p.x, y, w - p.x, p.h);
            match b.kind {
                Kind::Rule => {
                    g.fill(rect(x, y, w, 1.0), 0.0, ui.th.track);
                    continue;
                }
                Kind::Code => {
                    g.fill(rect(x, y, w, p.h), 10.0, ui.th.soft);
                    g.text(&b.mark, rect(x + 12.0, y + 4.0, w - 60.0, 28.0), Txt::new(12.0, dim));
                    let done = copied == Some(i);
                    kit::copy(ui, rect(x + w - 31.0, y + 5.0, 26.0, 26.0), 11.0, fg, done, Act::Part("pratinjau", "salin-kode", i as i64), true);
                    text = rect(text.x, y + 32.0, text.w - 12.0, p.h - 42.0);
                }
                Kind::Bullet | Kind::Number => {
                    let mark = if b.kind == Kind::Bullet { "•" } else { &b.mark };
                    g.text(mark, rect(text.x - sign(g, b), y, 60.0, LINE), Txt::new(14.0, dim).top().line(Line::Block(LINE)));
                }
                _ => {}
            }
            let Some(l) = layout(g, b, &p.spans, text.w) else { continue };
            let mut from = 0;
            for s in &p.spans {
                let n = s.text.encode_utf16().count() as u32;
                if s.code {
                    // Latarnya setinggi hurufnya, bukan setinggi barisnya.
                    boxes(&l, from, n).into_iter().for_each(|b| g.fill(rect(text.x + b.x, text.y + b.y + RISE - 12.1, b.w, 15.1), 0.0, ui.th.soft));
                }
                if let Some(address) = &s.link {
                    for b in boxes(&l, from, n) {
                        ui.tip(b.moved(text.x, text.y).cross(&r), address, false);
                        ui.hit(b.moved(text.x, text.y).cross(&r), Act::Part("pratinjau", "tautan", link as i64));
                    }
                    link += 1;
                }
                from += n;
            }
            g.draw(&l, text.x, text.y, if b.kind == Kind::Quote { dim } else { fg });
        }
        ui.g.unclip();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blok_dikenali() {
        let b = parse("# Judul #\nisi satu\nlanjut\n\n- a\n  sambungan\n  - b\n2) dua\n> kutip\n> lagi\n---\n```rust\n  let x = 1;\n```\n| a | bb |\n|---|---|\n| ccc | **d** |\n");
        let seen: Vec<(Kind, &str, usize, &str)> = b.iter().map(|b| (b.kind, b.text.as_str(), b.level, b.mark.as_str())).collect();
        assert_eq!(
            seen,
            [
                (Kind::Heading, "Judul", 1, ""),
                (Kind::Paragraph, "isi satu\nlanjut", 0, ""),
                (Kind::Bullet, "a\nsambungan", 0, ""),
                (Kind::Bullet, "b", 1, ""),
                (Kind::Number, "dua", 0, "2."),
                (Kind::Quote, "kutip\nlagi", 0, ""),
                (Kind::Rule, "", 0, ""),
                (Kind::Code, "  let x = 1;", 0, "rust"),
                (Kind::Code, "a    bb\nccc  d", 0, ""),
            ]
        );
        assert_eq!(parse("```\nbelum ditutup")[0].text, "belum ditutup");
    }

    #[test]
    fn gaya_di_dalam_kalimat() {
        let s = |t: &str| spans(t).into_iter().map(|s| format!("{}{}{}{}{}", if s.bold { "B" } else { "" }, if s.italic { "I" } else { "" }, if s.code { "C" } else { "" }, s.link.map_or(String::new(), |l| format!("<{l}>")), s.text)).collect::<Vec<_>>();
        assert_eq!(s("a **tebal _miring_** dan `kode *x*`"), ["a ", "Btebal ", "BImiring", " dan ", "Ckode *x*"]);
        assert_eq!(s("[situs](https://a.id/b) https://c.id/d."), ["<https://a.id/b>situs", " ", "<https://c.id/d>https://c.id/d", "."]);
        assert_eq!(s("2 * 3 * 4 snake_case_name [x](javascript:1)"), ["2 * 3 * 4 snake_case_name [x](javascript:1)"]);
        assert_eq!(s("``a`b``"), ["Ca`b"]);
    }

    #[test]
    fn letak_blok_berurutan() {
        let g = Gfx::new().unwrap();
        let text = "# A\n\nteks [x](https://a.id)\n\n- satu\n- dua\n\nhttps://b.id";
        let d = Document::new(&g, text, (760.0, 900.0));
        assert!(d.blocks.windows(2).all(|w| w[1].y > w[0].y + w[0].h) && d.tall > 100.0);
        assert_eq!(d.links, ["https://a.id", "https://b.id"]);
        // Nomor yang panjang menggeser teksnya, dan batang gulir memakan tempat di kanan.
        let d = Document::new(&g, "1. satu\n123. seratus dua puluh tiga", (760.0, 900.0));
        assert!(d.blocks[0].x == 28.0 && d.blocks[1].x > 28.0);
        let long = "kata ".repeat(150);
        let (tall, short) = (Document::laid(&g, &long, 760.0 - crate::ui::BAR), Document::new(&g, &long, (760.0, 60.0)));
        assert_eq!(tall.tall, short.tall);
    }
}
