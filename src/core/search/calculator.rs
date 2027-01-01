//! Hitungan singkat di kotak cari, misalnya "12.500 x 4" atau "15% dari 80rb".
use super::decimal::{Dec, Style};

/// "dari" pada "15% dari 80", dan kelipatannya, dalam satu bahasa. Kata Inggris selalu ikut dikenali.
struct Words {
    of: &'static [&'static str],
    thousand: &'static [&'static str],
    million: &'static [&'static str],
    billion: &'static [&'static str],
}

const ENGLISH: Words = Words { of: &["of"], thousand: &["thousand", "grand", "k"], million: &["million", "mio", "mn"], billion: &["billion", "bn"] };

fn words(code: &str) -> Words {
    match code {
        "id" => Words { of: &["dari"], thousand: &["ribu", "rb"], million: &["juta", "jt"], billion: &["miliar", "milyar"] },
        "ms" => Words { of: &[], thousand: &["ribu", "rb"], million: &["juta", "jt"], billion: &["bilion"] },
        "ru" => Words {
            of: &[],
            thousand: &["тысяча", "тысячи", "тысячу", "тысяч", "тыс.", "тыс", "т.р.", "т. р.", "т.р", "т р.", "т р", "тр.", "тр"],
            million: &["миллиона", "миллионов", "миллион", "млн.", "млн", "ляма", "лямов", "лям"],
            billion: &["миллиарда", "миллиардов", "миллиард", "млрд.", "млрд"],
        },
        "es" => Words { of: &[], thousand: &["mil"], million: &["millones", "millónes", "millón", "millon", "mill"], billion: &["mil millones"] },
        _ => Words { of: &[], thousand: &[], million: &[], billion: &[] },
    }
}

/// Angka dari aksara lain dibaca sebagai angka biasa; tanda kendali dan tanda arah tulisan dibuang.
pub fn prepare(text: &str) -> String {
    const DIGITS: [u32; 19] = [0x660, 0x6F0, 0x7C0, 0x966, 0x9E6, 0xA66, 0xAE6, 0xB66, 0xBE6, 0xC66, 0xCE6, 0xD66, 0xE50, 0xED0, 0xF20, 0x1040, 0x17E0, 0x1810, 0xFF10];
    let clean: String = text
        .chars()
        .filter(|c| !matches!(c, '\u{200E}' | '\u{200F}' | '\u{61C}' | '\u{FEFF}' | '\u{AD}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'))
        .map(|c| match DIGITS.iter().find(|d| (**d..**d + 10).contains(&(c as u32))) {
            Some(d) => (b'0' + (c as u32 - d) as u8) as char,
            None if c.is_control() => ' ',
            None => c,
        })
        .collect();
    clean.trim().to_owned()
}

/// None bila teksnya bukan hitungan. `code` bahasa tampilannya.
pub fn evaluate(text: &str, code: &str, style: &Style) -> Option<Dec> {
    if text.chars().count() > 200 {
        return None; // juga membatasi kedalaman kurung
    }
    let mut p = open(text, code, style)?;
    let value = p.sum()?;
    (p.end() && p.operator).then_some(value)
}

/// Satu angka saja, misalnya "50rb" atau "1.250,5".
pub fn number(text: &str, code: &str, style: &Style) -> Option<Dec> {
    let mut p = open(text, code, style)?;
    let value = p.number()?;
    p.end().then_some(value)
}

pub fn format(value: Dec, style: &Style) -> String {
    value.round(8, true).show(0, 8, style, true)
}

fn open(text: &str, code: &str, style: &Style) -> Option<Parser> {
    let text: Vec<char> = prepare(text).replace('٫', ".").replace('٬', ",").replace('٪', "%").to_lowercase().chars().collect();
    text.iter().any(char::is_ascii_digit).then(|| Parser { text, at: 0, comma: style.point == ",", words: words(code), percent: false, operator: false })
}

struct Parser {
    text: Vec<char>,
    at: usize,
    /// Koma adalah pemisah pecahan.
    comma: bool,
    words: Words,
    /// Nilai yang baru dibaca adalah persentase murni.
    percent: bool,
    operator: bool,
}

impl Parser {
    fn skip(&mut self) {
        while self.text.get(self.at) == Some(&' ') {
            self.at += 1;
        }
    }
    fn end(&mut self) -> bool {
        self.skip();
        self.at == self.text.len()
    }
    fn take(&mut self, c: char) -> bool {
        self.skip();
        let found = self.text.get(self.at) == Some(&c);
        self.at += usize::from(found);
        found
    }
    /// Satu kata utuh dari daftar ini; kata yang lebih panjang harus lebih dulu.
    fn word(&mut self, all: &[&str]) -> bool {
        self.skip();
        let rest = &self.text[self.at..];
        let found = all.iter().map(|w| w.chars().count()).zip(all).find(|(n, w)| rest.len() >= *n && w.chars().eq(rest[..*n].iter().copied()) && !rest.get(*n).is_some_and(|c| c.is_alphanumeric() || *c == '_'));
        self.at += found.map_or(0, |f| f.0);
        found.is_some()
    }

    fn sum(&mut self) -> Option<Dec> {
        let mut left = self.product()?;
        loop {
            let minus = if self.take('+') { false } else if self.take('-') || self.take('−') { true } else { return Some(left) };
            self.operator = true;
            let mut right = self.product()?;
            // "200rb - 10%" berarti dikurangi sepuluh persen dari 200rb.
            if std::mem::take(&mut self.percent) {
                right = left.mul(right)?;
            }
            left = left.add(if minus { right.negated() } else { right })?;
        }
    }
    fn product(&mut self) -> Option<Dec> {
        let mut left = self.power()?;
        loop {
            if self.take('*') || self.take('×') || self.take('x') || self.word(self.words.of) || self.word(ENGLISH.of) {
                left = left.mul(self.power()?)?;
            } else if self.take('/') || self.take('÷') || self.take(':') {
                left = left.div(self.power()?)?;
            } else {
                return Some(left);
            }
            (self.operator, self.percent) = (true, false);
        }
    }
    fn power(&mut self) -> Option<Dec> {
        if self.take('-') || self.take('−') {
            return Some(self.power()?.negated());
        }
        let value = self.atom()?;
        if !self.take('^') {
            return Some(value);
        }
        self.operator = true;
        let exponent = self.power()?;
        self.percent = false;
        Dec::from_f64(value.to_f64().powf(exponent.to_f64()))
    }
    fn atom(&mut self) -> Option<Dec> {
        self.percent = false;
        let value = if self.take('(') {
            let v = self.sum()?;
            if !self.take(')') {
                return None;
            }
            self.percent = false;
            v
        } else if self.take('%') {
            let v = self.number()?; // "%15" di Turki
            return self.hundredth(v);
        } else {
            self.number()?
        };
        if self.take('%') { self.hundredth(value) } else { Some(value) }
    }
    fn hundredth(&mut self, v: Dec) -> Option<Dec> {
        (self.operator, self.percent) = (true, true);
        v.div(Dec::whole(100))
    }

    fn number(&mut self) -> Option<Dec> {
        self.skip();
        let raw = self.digits();
        if !raw.bytes().any(|b| b.is_ascii_digit()) {
            return None;
        }
        let plain = if raw.contains(|c: char| c.is_whitespace()) { raw.replace(char::is_whitespace, "").replace(',', ".") } else { self.plain(&raw) };
        let value = Dec::parse(&plain)?;
        // "5к" dan "5т" hanya berarti ribu bila menempel pada angkanya.
        let short: &[&str] = if self.words.thousand.contains(&"тыс") && !matches!(self.text.get(self.at), Some(' ')) { &["к", "т"] } else { &[] };
        let scale = if self.word(self.words.thousand) || self.word(ENGLISH.thousand) || self.word(short) {
            1_000
        } else if self.word(self.words.million) || self.word(ENGLISH.million) {
            1_000_000
        } else if self.word(self.words.billion) || self.word(ENGLISH.billion) {
            1_000_000_000
        } else {
            return Some(value);
        };
        value.mul(Dec::whole(scale))
    }

    /// Deretan angka, titik, dan koma, atau angka yang ribuannya dipisah spasi: "12 500,5".
    fn digits(&mut self) -> String {
        let t = &self.text[self.at..];
        let digit = |i: usize| t.get(i).is_some_and(char::is_ascii_digit);
        let lead = (0..).take_while(|i| digit(*i)).count();
        let mut ends = vec![];
        let mut end = lead;
        while (1..=3).contains(&lead) && matches!(t.get(end), Some(' ' | '\u{A0}' | '\u{202F}')) && (1..=3).all(|i| digit(end + i)) {
            end += 4;
            ends.push(end);
        }
        ends.retain(|e| !digit(*e));
        let mut end = match ends.last() {
            Some(e) => *e,
            None => 0,
        };
        if end > 0 {
            if matches!(t.get(end), Some('.' | ',')) && digit(end + 1) {
                end += 1;
                while digit(end) {
                    end += 1;
                }
            }
        } else {
            end = t.iter().take_while(|c| c.is_ascii_digit() || matches!(c, '.' | ',')).count();
        }
        let raw = t[..end].iter().collect();
        self.at += end;
        raw
    }

    /// "1.500" bisa berarti seribu lima ratus atau satu setengah; ikuti kebiasaan bahasa pengguna.
    fn plain(&self, raw: &str) -> String {
        let mark = match (raw.rfind('.'), raw.rfind(',')) {
            (Some(dot), Some(comma)) => if dot > comma { '.' } else { ',' },
            (Some(_), None) => '.',
            _ => ',',
        };
        let grouping = raw.rfind(mark).is_some_and(|last| raw.matches(mark).count() > 1 || raw.len() - last - 1 == 3 && mark == if self.comma { '.' } else { ',' } && (1..=3).contains(&last));
        let digits = raw.replace(if mark == '.' { ',' } else { '.' }, "");
        digits.replace(mark, if grouping { "" } else { "." })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, code: &str) -> Option<String> {
        let style = if code == "en" { Style::new(".", ",") } else { Style::new(",", ".") };
        evaluate(text, code, &style).map(|v| format(v, &style))
    }

    #[test]
    fn mengikuti_angka_indonesia() {
        for (text, wanted) in [
            ("12.500 x 4", "50.000"),
            ("2,5 * 3", "7,5"),
            ("1.234,56 + 1", "1.235,56"),
            ("15% dari 80rb", "12.000"),
            ("200rb - 10%", "180.000"),
            ("(3 + 4) * -2", "-14"),
            ("2^10", "1.024"),
            ("-2^2", "-4"),
            ("10/4", "2,5"),
            ("1,5jt : 3", "500.000"),
            ("100 + 10% + 5", "115"),
            ("1/3", "0,33333333"),
            ("12 500 x 4", "50.000"),
            ("12 500,5 x 2", "25.001"),
            ("%15 x 80", "12"),
            ("200rb - %10", "180.000"),
            ("١٥٪ x ٨٠", "12"),
            ("15% of 80k", "12.000"),
            ("1,5 miliar / 2", "750.000.000"),
            ("0,1 + 0,2", "0,3"),
            ("2^60", "1.152.921.504.606.850.000"),
        ] {
            assert_eq!(run(text, "id").as_deref(), Some(wanted), "{text}");
        }
    }

    #[test]
    fn mengikuti_angka_inggris_dan_rusia() {
        assert_eq!(run("1,500 x 2", "en").as_deref(), Some("3,000"));
        assert_eq!(run("1.5 x 2", "en").as_deref(), Some("3"));
        assert_eq!(run("5к + 1", "ru").as_deref(), Some("5.001"));
        assert_eq!(run("2 тыс. + 1 млн", "ru").as_deref(), Some("1.002.000"));
        assert_eq!(run("5 к + 1", "ru"), None, "huruf yang terpisah bukan ribuan");
    }

    #[test]
    fn teks_biasa_bukan_hitungan() {
        for text in ["2026", "notepad", "10/0", "3 +", "7zip x64", "9^999", "((((1+2)", "", "50rb"] {
            assert_eq!(run(text, "id"), None, "{text}");
        }
        assert_eq!(run(&("(".repeat(5000) + "1"), "id"), None, "kurung yang dalam tidak membuat galat");
    }

    #[test]
    fn satu_angka() {
        let id = Style::new(",", ".");
        let n = |t: &str| number(t, "id", &id).map(|v| format(v, &id));
        assert_eq!(n("50rb").as_deref(), Some("50.000"));
        assert_eq!(n("1.250,5").as_deref(), Some("1.250,5"));
        assert_eq!(n("2 + 1"), None);
    }
}
