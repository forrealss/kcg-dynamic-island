//! Menyaring berkas SVG dari internet sebelum digambar: skrip, gambar luar, dan alamat luar dibuang.
//! Gaya CSS sederhana dipindahkan ke atribut elemennya, karena Direct2D tidak membaca `<style>`.

/// Elemen beserta atribut dan isinya. Teks biasa namanya kosong.
#[derive(Clone, Debug, Default)]
struct Node {
    name: String,
    attrs: Vec<(String, String)>,
    inside: Vec<Node>,
    text: String,
}

const BLOCKED: [&str; 7] = ["script", "foreignObject", "image", "a", "iframe", "audio", "video"];
/// Sifat CSS yang juga atribut di SVG.
const STYLES: [&str; 21] = [
    "fill", "fill-opacity", "fill-rule", "stroke", "stroke-width", "stroke-opacity", "stroke-linecap", "stroke-linejoin", "stroke-miterlimit", "stroke-dasharray", "stroke-dashoffset", "opacity", "stop-color", "stop-opacity", "clip-path", "clip-rule", "color", "display", "visibility",
    "overflow", "transform",
];
const LONGEST: usize = 4_000_000;
const DEEPEST: usize = 200;

/// Bagian sesudah titik dua: "xlink:href" menjadi "href".
fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

/// None untuk entitas yang tidak dikenal; berkasnya dianggap tidak sah.
fn decode(text: &str) -> Option<String> {
    let (mut out, mut rest) = (String::with_capacity(text.len()), text);
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let (entity, after) = rest[at + 1..].split_once(';')?;
        out.push(match entity {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => {
                let n = entity.strip_prefix('#')?;
                char::from_u32(n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())?)?
            }
        });
        rest = after;
    }
    out.push_str(rest);
    Some(out)
}
fn encode(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Membaca susunan XML-nya; None bila tidak sah.
fn parse(text: &str) -> Option<Node> {
    let mut rest = text.trim_start_matches('\u{FEFF}');
    if rest.len() > LONGEST {
        return None;
    }
    let mut open = vec![Node::default()];
    while !rest.is_empty() {
        let Some(at) = rest.find('<') else {
            rest = if rest.trim().is_empty() { "" } else { return None };
            continue;
        };
        let words = decode(&rest[..at])?;
        if !words.trim().is_empty() {
            open.last_mut()?.inside.push(Node { text: words, ..Default::default() });
        }
        rest = &rest[at..];
        if let Some(r) = rest.strip_prefix("<!--") {
            rest = r.split_once("-->")?.1;
        } else if let Some(r) = rest.strip_prefix("<?") {
            rest = r.split_once("?>")?.1;
        } else if let Some(r) = rest.strip_prefix("<![CDATA[") {
            let (words, after) = r.split_once("]]>")?;
            open.last_mut()?.inside.push(Node { text: words.into(), ..Default::default() });
            rest = after;
        } else if rest.starts_with("<!") {
            // DOCTYPE, bisa dengan daftar di dalam kurung siku.
            let mut depth = 0;
            let end = rest.char_indices().find(|(_, c)| {
                depth += match c {
                    '[' => 1,
                    ']' => -1,
                    _ => 0,
                };
                *c == '>' && depth == 0
            })?;
            rest = &rest[end.0 + 1..];
        } else if let Some(r) = rest.strip_prefix("</") {
            let (name, after) = r.split_once('>')?;
            let done = open.pop()?;
            if done.name != name.trim() {
                return None;
            }
            open.last_mut()?.inside.push(done);
            rest = after;
        } else {
            let (node, after, closed) = element(&rest[1..])?;
            rest = after;
            if closed {
                open.last_mut()?.inside.push(node);
            } else if open.len() > DEEPEST {
                return None;
            } else {
                open.push(node);
            }
        }
    }
    let top = open.pop().filter(|_| open.is_empty())?;
    top.inside.into_iter().find(|n| !n.name.is_empty())
}

/// Nama dan atribut setelah "<"; juga apakah elemennya langsung ditutup.
fn element(text: &str) -> Option<(Node, &str, bool)> {
    let ends = |c: char| c.is_whitespace() || matches!(c, '>' | '/' | '=');
    let at = text.find(ends)?;
    let (mut node, mut rest) = (Node { name: text[..at].into(), ..Default::default() }, text[at..].trim_start());
    if node.name.is_empty() {
        return None;
    }
    loop {
        if let Some(after) = rest.strip_prefix("/>") {
            return Some((node, after, true));
        }
        if let Some(after) = rest.strip_prefix('>') {
            return Some((node, after, false));
        }
        let at = rest.find(ends).filter(|at| *at > 0)?;
        let name = rest[..at].to_owned();
        let value = rest[at..].trim_start().strip_prefix('=')?.trim_start();
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let (value, after) = value[1..].split_once(quote)?;
        node.attrs.push((name, decode(value)?));
        rest = after.trim_start();
    }
}

fn outside(value: &str) -> bool {
    let low = value.to_lowercase();
    low.contains("@import") || low.contains("://") || low.contains("url(") && !low.replace([' ', '"', '\''], "").contains("url(#")
}

/// Aturan CSS dengan pemilih sederhana: nama, kelas, atau nomor. Kekuatannya dihitung seperti di peramban.
struct Rule {
    tag: String,
    classes: Vec<String>,
    id: String,
    strength: u32,
    sets: Vec<(String, String)>,
}
fn declared(text: &str) -> Vec<(String, String)> {
    text.split(';').filter_map(|d| d.split_once(':')).map(|(k, v)| (k.trim().to_lowercase(), v.replace("!important", "").trim().to_owned())).filter(|(k, v)| STYLES.contains(&k.as_str()) && !v.is_empty()).collect()
}
fn rules(css: &str) -> Vec<Rule> {
    let mut plain = String::new();
    let mut rest = css;
    while let Some((before, after)) = rest.split_once("/*") {
        plain.push_str(before);
        rest = after.split_once("*/").map_or("", |r| r.1);
    }
    plain.push_str(rest);
    let (mut out, mut rest) = (vec![], plain.as_str());
    while let Some((heads, after)) = rest.split_once('{') {
        if heads.trim_start().starts_with('@') {
            // Aturan bersarang seperti @media dilewati sampai kurungnya seimbang.
            let mut depth = 1;
            let end = after.char_indices().find(|(_, c)| {
                depth += match c {
                    '{' => 1,
                    '}' => -1,
                    _ => 0,
                };
                depth == 0
            });
            rest = end.map_or("", |e| &after[e.0 + 1..]);
            continue;
        }
        let (body, after) = after.split_once('}').unwrap_or((after, ""));
        let sets = declared(body);
        for head in heads.split(',').map(str::trim).filter(|h| !h.is_empty() && !h.contains([' ', '>', '+', '~', ':', '['])) {
            let mut rule = Rule { tag: String::new(), classes: vec![], id: String::new(), strength: 0, sets: sets.clone() };
            let (mut kind, mut word) = (' ', String::new());
            for c in head.chars().chain(['.']) {
                if matches!(c, '.' | '#') {
                    let word = std::mem::take(&mut word);
                    match kind {
                        '.' => rule.classes.push(word),
                        '#' => rule.id = word,
                        _ if word != "*" => rule.tag = word,
                        _ => {}
                    }
                    kind = c;
                } else {
                    word.push(c);
                }
            }
            rule.strength = u32::from(!rule.tag.is_empty()) + 10 * rule.classes.len() as u32 + if rule.id.is_empty() { 0 } else { 100 };
            out.push(rule);
        }
        rest = after;
    }
    out.sort_by_key(|r| r.strength);
    out
}

impl Node {
    fn get(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|a| a.0 == name).map(|a| a.1.as_str())
    }
    fn put(&mut self, name: &str, value: String) {
        self.attrs.retain(|a| a.0 != name);
        self.attrs.push((name.into(), value));
    }
    fn words(&self) -> String {
        self.text.clone() + &self.inside.iter().map(Node::words).collect::<String>()
    }
    fn clean(&mut self, css: &mut String) {
        let mut kept = vec![];
        for mut n in std::mem::take(&mut self.inside) {
            n.clean(css);
            let name = local(&n.name).to_owned();
            if n.name.is_empty() {
                // Teks hanya berguna di dalam <style>, yang dibaca induknya.
                if local(&self.name) == "style" {
                    kept.push(n);
                }
            } else if name == "a" {
                // Isi tautan dipertahankan; hanya tautannya yang hilang.
                kept.append(&mut n.inside);
            } else if name == "style" {
                let words = n.words();
                if !outside(&words) {
                    css.push_str(&words);
                }
            } else if !BLOCKED.contains(&name.as_str()) && (!n.name.contains(':') || n.name.starts_with("svg:")) {
                n.name = name;
                kept.push(n);
            }
        }
        self.inside = kept;
        self.attrs.retain(|(name, value)| {
            let (prefix, own) = name.split_once(':').unwrap_or(("", name));
            if prefix == "xmlns" || name == "xmlns" {
                return true;
            }
            matches!(prefix, "" | "xlink" | "xml") && !own.to_lowercase().starts_with("on") && if own == "href" { value.trim_start().starts_with('#') } else { !outside(value) }
        });
    }
    fn dress(&mut self, rules: &[Rule]) {
        let classes: Vec<String> = self.get("class").unwrap_or("").split_whitespace().map(str::to_owned).collect();
        let id = self.get("id").unwrap_or("").to_owned();
        let fits = |r: &&Rule| (r.tag.is_empty() || r.tag == self.name) && (r.id.is_empty() || r.id == id) && r.classes.iter().all(|c| classes.contains(c));
        let own = declared(self.get("style").unwrap_or(""));
        let sets: Vec<(String, String)> = rules.iter().filter(fits).flat_map(|r| r.sets.clone()).chain(own).collect();
        for (name, value) in sets {
            self.put(&name, value);
        }
        self.attrs.retain(|a| a.0 != "style" && a.0 != "class");
        self.inside.iter_mut().for_each(|n| n.dress(rules));
    }
    fn write(&self, out: &mut String) {
        out.push('<');
        out.push_str(&self.name);
        for (name, value) in &self.attrs {
            out.push_str(&format!(" {name}=\"{}\"", encode(value)));
        }
        if self.inside.is_empty() {
            return out.push_str("/>");
        }
        out.push('>');
        self.inside.iter().for_each(|n| n.write(out));
        out.push_str(&format!("</{}>", self.name));
    }
}

/// Gambar SVG yang sudah aman.
pub struct Svg(Node);

impl Svg {
    /// None bila bukan SVG yang sah.
    pub fn read(text: &str) -> Option<Svg> {
        let mut root = parse(text)?;
        if local(&root.name) != "svg" {
            return None;
        }
        let mut css = String::new();
        root.clean(&mut css);
        root.name = "svg".into();
        root.dress(&rules(&css));
        if root.get("xmlns").is_none() {
            root.put("xmlns", "http://www.w3.org/2000/svg".into());
        }
        Some(Svg(root))
    }
    /// Daerah gambarnya: kiri, atas, lebar, tinggi.
    pub fn view(&self) -> [f32; 4] {
        let numbers = |text: &str| text.split([' ', ',']).filter(|n| !n.is_empty()).filter_map(|n| n.parse::<f32>().ok()).collect::<Vec<_>>();
        if let Some(v) = self.0.get("viewBox").map(numbers)
            && let [x, y, w, h] = v[..]
            && w > 0.0
            && h > 0.0
        {
            return [x, y, w, h];
        }
        let side = |name: &str| self.0.get(name).and_then(|v| v.trim_end_matches(|c: char| !c.is_ascii_digit() && c != '.').parse::<f32>().ok()).filter(|n| *n > 0.0);
        let (w, h) = (side("width"), side("height"));
        [0.0, 0.0, w.or(h).unwrap_or(100.0), h.or(w).unwrap_or(100.0)]
    }
    /// Dokumennya dengan daerah ini digambar sebesar `px`.
    pub fn document(&self, [x, y, w, h]: [f32; 4], px: u32) -> String {
        let mut root = self.0.clone();
        root.attrs.retain(|a| !matches!(a.0.as_str(), "x" | "y" | "preserveAspectRatio"));
        root.put("viewBox", format!("{x} {y} {w} {h}"));
        root.put("width", px.to_string());
        root.put("height", px.to_string());
        let mut out = String::new();
        root.write(&mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alamat_luar_dan_skrip_dibuang_gambarnya_tetap() {
        let svg = Svg::read(
            r##"
            <?xml version="1.0"?><!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd">
            <svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 10 10" onload="x()">
            <defs><linearGradient id="g"/></defs><script>jahat()</script><image href="https://jahat.id/a.png"/><style>@import url(https://jahat.id/a.css);</style>
            <a href="https://jahat.id"><path d="M0 0h10v10z" fill="url(#g)"/></a><use xlink:href="#g"/><use xlink:href="https&#58;//jahat.id/b.svg#x"/><rect width="4" fill="url(https://jahat.id/c.svg#y)"/></svg>
            "##,
        )
        .unwrap();
        let clean = svg.document(svg.view(), 32);
        assert!(!clean.contains("jahat") && !clean.contains("onload"), "{clean}");
        assert!(clean.contains("fill=\"url(#g)\"") && clean.contains("xlink:href=\"#g\"") && clean.contains("viewBox=\"0 0 10 10\"") && clean.contains("<path"));
    }

    #[test]
    fn bukan_svg_ditolak() {
        for text in ["bukan xml", "<html/>", "<svg>", "<svg></b>", "<svg a=1/>", "<svg>&lain;</svg>", ""] {
            assert!(Svg::read(text).is_none(), "{text}");
        }
        assert!(Svg::read(&("<svg>".to_owned() + &"<g>".repeat(5000))).is_none());
    }

    #[test]
    fn gaya_css_menjadi_atribut() {
        let svg = Svg::read(
            r#"<svg width="48px" height="24"><style type="text/css"><![CDATA[/* warna */ .a, rect { fill: #111; } .a.b{fill:#222} #c { fill:#333 !important; stroke : red } @media print { .a { fill: #999 } } g > .a { fill: #888 }]]></style>
            <rect/><path class="a"/><path class="b a" fill="blue"/><path id="c" class="a" style="fill:#444;foo:bar"/></svg>"#,
        )
        .unwrap();
        assert_eq!(svg.view(), [0.0, 0.0, 48.0, 24.0]);
        let found: Vec<&str> = svg.0.inside.iter().map(|n| n.get("fill").unwrap()).collect();
        assert_eq!(found, ["#111", "#111", "#222", "#444"]);
        assert!(svg.0.inside[3].get("stroke") == Some("red") && svg.0.inside[3].get("class").is_none() && !svg.document(svg.view(), 8).contains("foo"));
    }
}
