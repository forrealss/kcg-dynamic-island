//! Aturan baca yang disusun dari kata-kata satu bahasa. Ikuti susunan versi C#, supaya kalimat yang sama terbaca sama.
use super::{
    money::MoneyRules,
    regex::{Match, Regex, Values, any},
    reminders::ReminderRules,
    tasks::TaskRules,
    words::Words,
};
use crate::core::culture::{Habits, capital};

/// Teks sebagai deretan huruf, jadi bisa dipotong menurut letaknya.
pub type Text = Vec<char>;

/// Bekas bagian yang sudah dibaca. Kata seperti "pada" atau "sebelum" hanya dibuang bila menempel di sini.
pub const MARK: char = '\u{1}';
pub const START: &str = r"(?<!\w)";
pub const END: &str = r"(?!\w)";
pub const DASH: &str = "[-–—‑−]";
/// Panjang bekas yang disisipkan `cut`.
pub const TRACE: usize = 3;

pub struct Grammar {
    pub code: &'static str,
    pub habits: Habits,
    pub words: Pieces,
    pub task: TaskRules,
    pub remind: ReminderRules,
    pub money: MoneyRules,
}

/// Pilihan dalam satu isian, dipisah garis tegak di luar kurung.
pub fn choices(all: &str) -> Vec<String> {
    let (mut out, mut now, mut depth, mut skip) = (vec![], String::new(), 0, false);
    for c in all.chars() {
        match c {
            _ if skip => skip = false,
            '\\' => skip = true,
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            '|' if depth == 0 => {
                out.push(std::mem::take(&mut now));
                continue;
            }
            _ => {}
        }
        now.push(c);
    }
    out.push(now);
    out
}

/// Potongan pola yang dipakai bersama.
pub struct Pieces {
    pub w: Words,
    pub numbers: Values,
    pub hours: Values,
    pub before: Values,
    pub after: Values,
    pub moments: Values,
    pub at: String,
    pub to: String,
    pub and: String,
    pub range: String,
    pub link: String,
    pub day_lead: String,
    pub date_link: String,
    pub ending: String,
    pub measure: String,
    pub units: String,
    pub unit_after: String,
    pub any_part: String,
    pub length: String,
    minutes: Values,
    spans: Values,
    month_spans: Values,
}

pub fn many(lists: &[&[String]]) -> String {
    any(lists.iter().flat_map(|l| l.iter()))
}

impl Pieces {
    fn new(w: Words) -> Pieces {
        let small = |most: i32| w.numbers.0.iter().filter(move |n| n.1 <= most).cloned();
        let hours: Vec<_> = if w.hours.0.is_empty() { small(12).collect() } else { w.hours.0.clone() };
        let fixed = |list: &[String], v: i32| list.iter().map(|h| (h.clone(), v)).collect::<Vec<_>>();
        let before = [fixed(&w.half_to, -30), fixed(&w.half_past, 30), w.before_hour.0.clone()].concat();
        let after = [fixed(&w.half_after, 30), w.after_hour.0.clone()].concat();
        let (to, and) = (any(&w.to), format!("(?:&|{})", any(&w.and)));
        let units = many(&[&w.minute, &w.hour, &w.day, &w.week, &w.month, &w.year]);
        let mut p = Pieces {
            numbers: Values::new("nw", w.numbers.0.clone()),
            hours: Values::new("hw", hours),
            before: Values::new("qb", before),
            after: Values::new("qa", after),
            moments: Values::new("mm", w.moments.0.clone()),
            minutes: Values::new("qw", small(59)),
            spans: Values::new("sp", w.spans.0.clone()),
            month_spans: Values::new("sm", w.month_spans.0.clone()),
            at: any(&w.at),
            range: format!(r"\s*(?:{DASH}|{to})\s*"),
            link: format!(r"(?:{}\s+)?", any(&w.part_link)),
            day_lead: format!(r"(?:{}\s+)*", any(&w.day_lead)),
            date_link: format!(r"(?:{}\s+)?", any(&w.date_link)),
            ending: format!("(?:st|nd|rd|th|[ºª°.]|{})?", any(&w.day_ending)),
            // "28 jam 10": jamnya milik angka sesudahnya.
            unit_after: format!(r"\s*{units}{END}(?!\s*\d)"),
            any_part: many(&[&w.morning, &w.noon, &w.afternoon, &w.night]),
            measure: format!(r"\s*(?:%|(?:kgs?|gr?|mg|km|cm|mm|m|ml|cl|lt?|lbs?|oz|x|[kmgt]b|{}){END})", any(&w.measure)),
            units,
            to,
            and,
            length: String::new(),
            w,
        };
        p.length = format!(r"(?:{}(?:\s*,?\s*(?:{}\s+)?{}{})?)", p.one(""), p.and, p.number("b"), p.unit("b"));
        p
    }

    pub fn part(&self, id: &str) -> String {
        let w = &self.w;
        format!("(?:(?<mo{id}>{})|(?<no{id}>{})|(?<af{id}>{})|(?<ni{id}>{}))", any(&w.morning), any(&w.noon), any(&w.afternoon), any(&w.night))
    }
    pub fn number(&self, id: &str) -> String {
        format!(r"(?:(?<n{id}>\d{{1,3}}(?:[.,]\d{{1,2}})?)\s*|{}\s+)", self.numbers.pattern(id))
    }
    pub fn unit(&self, id: &str) -> String {
        let w = &self.w;
        format!("(?:(?<um{id}>{})|(?<uh{id}>{})|(?<ud{id}>{})|(?<uw{id}>{})|(?<uo{id}>{})|(?<uy{id}>{}))", any(&w.minute), any(&w.hour), any(&w.day), any(&w.week), any(&w.month), any(&w.year))
    }
    /// Jarak yang angkanya tidak ditulis: "sejam", "sebulan".
    pub fn span(&self, id: &str) -> String {
        format!("(?:{}|{})", self.spans.pattern(id), self.month_spans.pattern(id))
    }
    fn one(&self, id: &str) -> String {
        format!("(?:{}{}|{})", self.number(id), self.unit(id), self.span(id))
    }

    /// Jarak waktu dalam bulan dan menit; "1 jam 30 menit" dijumlahkan.
    pub fn read_length(&self, text: &[char], m: &Match) -> (i32, f64) {
        let (a, b) = (self.read(text, m, ""), self.read(text, m, "b"));
        (a.0 + b.0, a.1 + b.1)
    }
    fn read(&self, text: &[char], m: &Match, id: &str) -> (i32, f64) {
        if let Some(minutes) = self.spans.read(m, id) {
            return (0, minutes as f64);
        }
        if let Some(months) = self.month_spans.read(m, id) {
            return (months, 0.0);
        }
        let has = |unit: &str| m.has(&format!("{unit}{id}"));
        let n = match m.get(&format!("n{id}")) {
            Some(at) => of(text, at).replace(',', ".").parse().unwrap_or(0.0),
            None => self.numbers.read(m, id).unwrap_or(1) as f64,
        };
        if has("uo") {
            return (n.round_ties_even() as i32, 0.0);
        }
        if has("uy") {
            return ((n * 12.0).round_ties_even() as i32, 0.0);
        }
        (0, n * if has("uw") { 10_080.0 } else if has("ud") { 1440.0 } else if has("uh") { 60.0 } else if has("um") { 1.0 } else { 0.0 })
    }

    /// Isi {m} dalam tambahan menit: angka atau kata.
    pub fn with_minutes(&self, values: &Values, id: &str) -> String {
        let m = format!(r"(?:(?<q{id}>\d{{1,2}})|{})", self.minutes.pattern(id));
        values.filled(id, |w| w.replace("{m}", &m))
    }
    /// Tambahan menit pada jamnya, dari "setengah", "quarter to", atau "lewat 10".
    pub fn shift(&self, text: &[char], m: &Match, id: &str) -> i64 {
        let times = match m.get(&format!("q{id}")) {
            Some(at) => number(text, at),
            None => self.minutes.read(m, id).unwrap_or(1) as i64,
        };
        (self.before.read(m, id).unwrap_or(0) + self.after.read(m, id).unwrap_or(0)) as i64 * times
    }
}

/// Pembaca lamanya saja: "10 menit", "1 jam 30 menit", atau angka polos yang dibaca sebagai menit.
pub struct Length {
    pub code: &'static str,
    pieces: Pieces,
    shape: Regex,
}
impl Length {
    pub fn new(code: &'static str) -> Length {
        let pieces = Pieces::new(Words::of(code));
        Length { code, shape: new(format!("^{}$", pieces.length)), pieces }
    }
    /// Dalam milidetik, paling lama sehari.
    pub fn read(&self, s: &str) -> Option<i64> {
        let text = prepare(s);
        let read = self.shape.find(&text).map(|m| self.pieces.read_length(&text, &m)).filter(|l| l.0 == 0).map(|l| l.1);
        let minutes = read.or_else(|| text.iter().all(char::is_ascii_digit).then(|| string(&text).parse().ok()).flatten())?;
        (minutes > 0.0 && minutes <= 1440.0).then_some((minutes * 60_000.0).round() as i64)
    }
}

impl Grammar {
    pub fn new(code: &'static str, habits: Habits) -> Grammar {
        let words = Pieces::new(Words::of(code));
        Grammar { task: TaskRules::new(&words), remind: ReminderRules::new(&words), money: MoneyRules::new(&words, habits), words, code, habits }
    }
    pub fn start_word(&self) -> &str {
        &self.words.w.start_text
    }

    /// Membuang kata yang menempel pada waktu yang sudah dibaca, lalu merapikan sisanya. Juga apakah waktunya waktu mulai.
    pub fn clean(&self, text: &[char]) -> (String, bool) {
        let t = &self.task;
        let mut text = t.opening.replace(text, "", |_| ());
        let mut starts = t.begin.has(&text);
        if starts {
            text = t.begin.replace(&text, "", |_| ());
        }
        let trace: String = [' ', MARK, ' '].iter().collect();
        loop {
            let mut note = |m: &Match| starts |= m.has("start");
            let next = t.lead.replace(&text, "", &mut note);
            let next = t.tail.replace(&next, "", &mut note);
            let next = t.empty_brackets.replace(&next, &trace, |_| ());
            if next == text {
                break;
            }
            text = next;
        }
        let text = t.final_stop.replace(&text, "", |_| ());
        (tidy(&t.before_comma.replace(&text, "", |_| ())), starts)
    }
}

pub fn text(s: &str) -> Text {
    s.chars().collect()
}
pub fn string(t: &[char]) -> String {
    t.iter().collect()
}
pub fn of(text: &[char], (from, to): (usize, usize)) -> String {
    string(&text[from..to])
}
pub fn number(text: &[char], at: (usize, usize)) -> i64 {
    of(text, at).parse().unwrap_or(0)
}
pub fn title(text: &str) -> String {
    capital(text)
}

/// Angka dari aksara lain dibaca sebagai angka biasa; tanda kendali dan tanda arah tulisan dibuang.
pub fn prepare(s: &str) -> Text {
    const ZEROS: [u32; 36] = [
        0x660, 0x6F0, 0x7C0, 0x966, 0x9E6, 0xA66, 0xAE6, 0xB66, 0xBE6, 0xC66, 0xCE6, 0xD66, 0xDE6, 0xE50, 0xED0, 0xF20, 0x1040, 0x1090, 0x17E0, 0x1810, 0x1946, 0x19D0, 0x1A80, 0x1A90, 0x1B50, 0x1BB0, 0x1C40, 0x1C50, 0xA620, 0xA8D0, 0xA900, 0xA9D0, 0xA9F0, 0xAA50,
        0xABF0, 0xFF10,
    ];
    let clean: String = s
        .chars()
        .filter(|c| !matches!(c, '\u{200E}' | '\u{200F}' | '\u{61C}' | '\u{FEFF}' | '\u{AD}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'))
        .map(|c| {
            if c.is_control() {
                return ' ';
            }
            let digit = ZEROS.iter().find(|z| (**z..**z + 10).contains(&(c as u32))).map(|z| c as u32 - z);
            digit.and_then(|d| char::from_digit(d, 10)).unwrap_or(c)
        })
        .collect();
    text(clean.trim())
}

pub fn tidy(t: &[char]) -> String {
    let (mut out, mut gap) = (String::new(), vec![]);
    // Spasi yang berderet menjadi satu; yang sendirian dibiarkan apa adanya.
    for c in t.iter().map(|c| if *c == MARK { ' ' } else { *c }) {
        if c.is_whitespace() {
            gap.push(c);
            continue;
        }
        match gap[..] {
            [] => {}
            [one] => out.push(one),
            _ => out.push(' '),
        }
        gap.clear();
        out.push(c);
    }
    if !gap.is_empty() {
        out.push(' ');
    }
    out.trim_matches([' ', ',', '-', '–', '—', ':', ';', '،', '؛']).to_owned()
}

/// Mengganti sebagian teks dengan bekasnya.
pub fn cut(t: &[char], from: usize, len: usize) -> Text {
    let mut out = t[..from].to_vec();
    out.extend([' ', MARK, ' ']);
    out.extend_from_slice(&t[from + len..]);
    out
}
pub fn cut_match(t: &[char], m: &Match) -> Text {
    cut(t, m.start, m.len())
}

/// Nomor kelompok pertama yang tertangkap dari "awalan1" sampai "awalanN"; 0 bila tidak ada.
pub fn numbered(m: &Match, prefix: &str, count: i64) -> i64 {
    (1..=count).find(|i| m.has(&format!("{prefix}{i}"))).unwrap_or(0)
}

/// m = pagi, s = siang, a = sore, n = malam
pub fn part_of(m: &Match, id: &str) -> char {
    [("mo", 'm'), ("no", 's'), ("af", 'a'), ("ni", 'n')].into_iter().find(|p| m.has(&format!("{}{id}", p.0))).map_or(' ', |p| p.1)
}
pub fn hour_of(part: char) -> i64 {
    match part {
        'm' => 8,
        's' => 13,
        'a' => 16,
        _ => 19,
    }
}

pub fn new(pattern: impl AsRef<str>) -> Regex {
    Regex::new(pattern.as_ref())
}
