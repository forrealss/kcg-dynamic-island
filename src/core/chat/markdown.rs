//! Pembaca Markdown sederhana untuk jawaban AI; aman dipakai pada teks yang belum selesai ditulis.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Paragraph,
    /// Tingkat judulnya.
    Heading(u8),
    /// Kedalamannya, mulai dari 0.
    Bullet(u8),
    Number(u8),
    Quote,
    Code,
    Rule,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Block {
    pub kind: Kind,
    pub text: String,
    /// Nomor pada daftar bernomor, atau bahasa pada blok kode.
    pub mark: String,
}

impl Block {
    fn new(kind: Kind, text: impl Into<String>) -> Block {
        Block { kind, text: text.into(), mark: String::new() }
    }
    pub fn in_list(&self) -> bool {
        matches!(self.kind, Kind::Bullet(_) | Kind::Number(_))
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub link: Option<String>,
}

/// Tanda pembuka blok kode dan bahasanya.
fn fence(line: &str) -> Option<(&str, &str)> {
    let c = line.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let long = line.len() - line.trim_start_matches(c).len();
    let (mark, rest) = line.split_at(long);
    (long >= 3 && !rest.contains('`')).then_some((mark, rest.trim()))
}
fn rule(line: &str) -> bool {
    let c = line.chars().next().unwrap_or(' ');
    matches!(c, '-' | '*' | '_') && line.chars().filter(|x| *x == c).count() >= 3 && line.chars().all(|x| x == c || x.is_whitespace())
}
/// Isi sesudah tanda di awal baris, yang harus dipisahkan spasi.
fn after(line: &str, mark: usize) -> Option<&str> {
    let rest = &line[mark..];
    rest.starts_with(char::is_whitespace).then(|| rest.trim_start())
}
fn heading(line: &str) -> Option<(u8, &str)> {
    let level = line.len() - line.trim_start_matches('#').len();
    let text = after(line, level).filter(|t| !t.is_empty() && (1..=6).contains(&level))?;
    Some((level as u8, text.trim_end_matches(['#', ' '])))
}
fn bullet(line: &str) -> Option<&str> {
    let c = line.chars().next().filter(|c| "-*+•".contains(*c))?;
    after(line, c.len_utf8())
}
fn number(line: &str) -> Option<(&str, &str)> {
    let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if !(1..=3).contains(&digits) || !line[digits..].starts_with(['.', ')']) {
        return None;
    }
    Some((&line[..digits], after(line, digits + 1)?))
}

#[derive(Default)]
struct Reader {
    blocks: Vec<Block>,
    paragraph: String,
}

impl Reader {
    fn flush(&mut self) {
        if !self.paragraph.is_empty() {
            self.blocks.push(Block::new(Kind::Paragraph, std::mem::take(&mut self.paragraph)));
        }
    }
    fn add(&mut self, kind: Kind, text: &str, mark: &str) {
        self.flush();
        self.blocks.push(Block { mark: mark.into(), ..Block::new(kind, text) });
    }
    /// Blok terakhir bila masih bisa disambung, yaitu belum ada paragraf sesudahnya.
    fn open(&mut self, fits: impl Fn(&Block) -> bool) -> Option<&mut Block> {
        self.blocks.last_mut().filter(|b| self.paragraph.is_empty() && fits(b))
    }
}

pub fn parse(text: &str) -> Vec<Block> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = text.split('\n').collect();
    let (mut out, mut i) = (Reader::default(), 0);
    while i < lines.len() {
        let line = lines[i].trim_end();
        let trimmed = line.trim_start();
        let indent = line.chars().count() - trimmed.chars().count();
        let depth = (indent / 2).min(3) as u8;
        // Baris menjorok tepat di bawah butir daftar masih bagian dari butir itu.
        let inside = indent >= 2 && i > 0 && !lines[i - 1].trim().is_empty();
        if let Some((mark, language)) = fence(trimmed) {
            let (c, mut code) = (trimmed.chars().next().unwrap_or('`'), vec![]);
            i += 1;
            while i < lines.len() && !(lines[i].trim().starts_with(mark) && lines[i].trim().trim_matches(c).is_empty()) {
                let line = lines[i].trim_end();
                let own = line.chars().take_while(|c| c.is_whitespace()).count().min(indent);
                let line: String = line.chars().skip(own).collect();
                // Baris kosong di awal blok tidak ikut, sama seperti versi C#.
                if !(code.is_empty() && line.is_empty()) {
                    code.push(line);
                }
                i += 1;
            }
            out.add(Kind::Code, &code.join("\n"), language);
        } else if trimmed.is_empty() {
            out.flush();
        } else if rule(trimmed) {
            out.add(Kind::Rule, "", "");
        } else if let Some((level, text)) = heading(trimmed) {
            out.add(Kind::Heading(level), text, "");
        } else if let Some(text) = bullet(trimmed) {
            out.add(Kind::Bullet(depth), text, "");
        } else if let Some((n, text)) = number(trimmed) {
            out.add(Kind::Number(depth), text, &format!("{n}."));
        } else if let Some(quote) = trimmed.strip_prefix('>').map(str::trim_start) {
            match out.open(|b| b.kind == Kind::Quote) {
                Some(last) => last.text = format!("{}\n{quote}", last.text),
                None => out.add(Kind::Quote, quote, ""),
            }
        } else if trimmed.starts_with('|') {
            let long = lines[i..].iter().take_while(|l| l.trim_start().starts_with('|')).count();
            out.add(Kind::Code, &table(&lines[i..i + long]), "");
            i += long - 1;
        } else if let Some(item) = out.open(|b| inside && b.in_list()) {
            item.text = format!("{}\n{trimmed}", item.text);
        } else {
            if !out.paragraph.is_empty() {
                out.paragraph.push('\n');
            }
            out.paragraph.push_str(trimmed);
        }
        i += 1;
    }
    out.flush();
    out.blocks
}

/// Tabel ditampilkan sebagai teks berjarak tetap dengan kolom yang diluruskan.
fn table(rows: &[&str]) -> String {
    let divider = |r: &str| r.contains('-') && r.chars().all(|c| c.is_whitespace() || ":|-".contains(c));
    let cells: Vec<Vec<String>> = rows.iter().map(|r| r.trim()).filter(|r| !divider(r)).map(|r| r.trim_matches('|').split('|').map(|c| inline(c.trim()).into_iter().map(|s| s.text).collect()).collect()).collect();
    let widest = |n: usize| cells.iter().filter_map(|c| c.get(n)).map(|c| c.chars().count()).max().unwrap_or(0);
    let row = |c: &Vec<String>| c.iter().enumerate().map(|(n, cell)| format!("{cell:<0$}", widest(n))).collect::<Vec<_>>().join("  ").trim_end().to_owned();
    cells.iter().map(row).collect::<Vec<_>>().join("\n")
}

/// Bagian tebal, miring, kode, dan tautan di dalam satu blok.
pub fn inline(text: &str) -> Vec<Span> {
    let mut spans = vec![];
    read(text, &Span::default(), &mut spans);
    spans
}

/// Satu tanda yang ditemukan: panjang keseluruhannya dan isinya.
enum Found<'a> {
    Code(&'a str),
    Bold(&'a str),
    Italic(&'a str),
    Link(&'a str, &'a str),
}

fn read(part: &str, style: &Span, out: &mut Vec<Span>) {
    let (mut plain, mut at) = (0, 0);
    while let Some(c) = part[at..].chars().next() {
        let Some((long, found)) = mark(part, at) else {
            at += c.len_utf8();
            continue;
        };
        if at > plain {
            out.push(Span { text: part[plain..at].into(), ..style.clone() });
        }
        match found {
            Found::Code(s) => out.push(Span { text: s.trim_matches(' ').into(), code: true, ..style.clone() }),
            Found::Bold(s) => read(s, &Span { bold: true, ..style.clone() }, out),
            Found::Italic(s) => read(s, &Span { italic: true, ..style.clone() }, out),
            Found::Link(s, to) => out.push(Span { text: s.into(), link: Some(to.into()), ..style.clone() }),
        }
        at += long;
        plain = at;
    }
    if plain < part.len() {
        out.push(Span { text: part[plain..].into(), ..style.clone() });
    }
}

fn mark(all: &str, at: usize) -> Option<(usize, Found<'_>)> {
    let s = &all[at..];
    let before = all[..at].chars().next_back();
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let ends_solid = |s: &str| s.chars().next_back().is_some_and(|c| !c.is_whitespace());
    let starts_solid = |s: &str| s.chars().next().is_some_and(|c| !c.is_whitespace());
    if s.starts_with('`') {
        let run = s.len() - s.trim_start_matches('`').len();
        for n in (1..=run).rev() {
            let (open, mut from) = (&s[..n], n + s[n..].chars().next().map_or(0, char::len_utf8));
            while let Some(i) = s.get(from..).and_then(|r| r.find(open)) {
                let end = from + i;
                if !s[..end].ends_with('`') && !s[end + n..].starts_with('`') {
                    return Some((end + n, Found::Code(&s[n..end])));
                }
                from = end + 1;
            }
        }
        return None;
    }
    for pair in ["**", "__"] {
        let Some(body) = s.strip_prefix(pair).filter(|b| starts_solid(b)) else { continue };
        let mut from = body.chars().next().map_or(0, char::len_utf8);
        while let Some(i) = body.get(from..).and_then(|r| r.find(pair)) {
            if ends_solid(&body[..from + i]) {
                return Some((from + i + 4, Found::Bold(&body[..from + i])));
            }
            from += i + 1;
        }
    }
    for (c, pair) in [('*', "*"), ('_', "_")] {
        let Some(body) = s.strip_prefix(c).filter(|b| starts_solid(b) && !b.starts_with(c) && !word(before) && before != Some(c)) else { continue };
        if let Some(i) = body.find(pair)
            && ends_solid(&body[..i])
            && !word(body[i + 1..].chars().next())
        {
            return Some((i + 2, Found::Italic(&body[..i])));
        }
    }
    let web = |s: &str| ["http://", "https://"].iter().find(|p| s.starts_with(**p)).map(|p| p.len());
    if let Some(body) = s.strip_prefix('[')
        && let Some(i) = body.find([']', '\n']).filter(|i| *i > 0)
        && let Some(to) = body[i..].strip_prefix("](")
        && let Some(head) = web(to)
        && let Some(end) = to.find(|c: char| c == ')' || c.is_whitespace()).filter(|e| *e > head)
        && to[end..].starts_with(')')
    {
        return Some((1 + i + 2 + end + 1, Found::Link(&body[..i], &to[..end])));
    }
    let head = web(s)?;
    let end = head + s[head..].find(|c: char| c.is_whitespace() || "<>()[]".contains(c)).unwrap_or(s.len() - head);
    let link = s[..end].trim_end_matches(|c| ".,;:!?'\"*".contains(c));
    (link.len() > head).then_some((link.len(), Found::Link(link, link)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(kind: Kind, text: &str, mark: &str) -> Block {
        Block { kind, text: text.into(), mark: mark.into() }
    }

    #[test]
    fn blok_dibaca_baris_demi_baris() {
        let got = parse("## Judul ##\nBaris satu\nbaris dua\n\n- butir **tebal**\n  lanjutan\n  - anak\n1. pertama\n2) kedua\n> kutipan\n> lagi\n---\n```csharp\nvar x = 1;\n\n  y();\n```\nselesai");
        assert_eq!(
            got,
            [
                block(Kind::Heading(2), "Judul", ""),
                block(Kind::Paragraph, "Baris satu\nbaris dua", ""),
                block(Kind::Bullet(0), "butir **tebal**\nlanjutan", ""),
                block(Kind::Bullet(1), "anak", ""),
                block(Kind::Number(0), "pertama", "1."),
                block(Kind::Number(0), "kedua", "2."),
                block(Kind::Quote, "kutipan\nlagi", ""),
                block(Kind::Rule, "", ""),
                block(Kind::Code, "var x = 1;\n\n  y();", "csharp"),
                block(Kind::Paragraph, "selesai", ""),
            ]
        );
    }

    #[test]
    fn teks_yang_belum_selesai_atau_aneh_tetap_terbaca() {
        for (text, kind, content) in [
            ("```js\nlet a", Kind::Code, "let a"),
            ("**tebal belum", Kind::Paragraph, "**tebal belum"),
            ("| A | B |\n|---|---|\n| 1 | dua |", Kind::Code, "A  B\n1  dua"),
            ("-5 derajat", Kind::Paragraph, "-5 derajat"),
            ("1234. bukan daftar", Kind::Paragraph, "1234. bukan daftar"),
            ("#tagar", Kind::Paragraph, "#tagar"),
            ("~~~\n  menjorok\n~~~", Kind::Code, "  menjorok"),
            ("  ```\n    dalam\n  ```", Kind::Code, "  dalam"),
            ("| é | panjang sekali |", Kind::Code, "é  panjang sekali"),
        ] {
            let all = parse(text);
            assert_eq!(all.len(), 1, "{text}");
            assert_eq!((all[0].kind, all[0].text.as_str()), (kind, content), "{text}");
        }
        assert!(parse("").is_empty() && parse("\r\n\r\n").is_empty());
    }

    fn plain(text: &str) -> Span {
        Span { text: text.into(), ..Default::default() }
    }
    fn link(text: &str, to: &str) -> Span {
        Span { link: Some(to.into()), ..plain(text) }
    }

    #[test]
    fn tebal_miring_kode_dan_tautan() {
        assert_eq!(
            inline("Pakai `a_b_c`, **penting `x()`** dan *miring*."),
            [
                plain("Pakai "),
                Span { code: true, ..plain("a_b_c") },
                plain(", "),
                Span { bold: true, ..plain("penting ") },
                Span { bold: true, code: true, ..plain("x()") },
                plain(" dan "),
                Span { italic: true, ..plain("miring") },
                plain("."),
            ]
        );
        assert_eq!(
            inline("Lihat [situs](https://contoh.id/a?b=1) atau https://contoh.id/x."),
            [plain("Lihat "), link("situs", "https://contoh.id/a?b=1"), plain(" atau "), link("https://contoh.id/x", "https://contoh.id/x"), plain(".")]
        );
        for same in ["2 * 3 * 4 dan nama_file_ini", "[x](javascript:alert(1))", "** kosong **", "`belum", "a*b*c", "https://", "é _ ü"] {
            assert_eq!(inline(same), [plain(same)], "{same}");
        }
        assert_eq!(inline("``a`b`` _é_ __ü__"), [Span { code: true, ..plain("a`b") }, plain(" "), Span { italic: true, ..plain("é") }, plain(" "), Span { bold: true, ..plain("ü") }]);
        assert_eq!(inline("***dua***")[0].text, "*dua");
    }
}
