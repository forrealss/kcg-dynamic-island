//! Konversi mata uang di kotak cari, misalnya "100usd to idr" atau "Rp 50rb ke ringgit".
use super::{
    calculator,
    decimal::{Dec, Style},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// `from` kosong berarti mata uang pengguna sendiri, begitu juga `to`.
#[derive(Clone, Debug)]
pub struct Ask {
    pub amount: Dec,
    pub from: String,
    pub to: String,
}

/// Kurs terhadap dolar Amerika. Angkanya disimpan sebagai teks supaya tidak bergeser.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rates {
    /// Kapan kursnya dibuat, detik sejak 1970 (UTC).
    pub at: i64,
    pub per_dollar: BTreeMap<String, String>,
}

impl Rates {
    /// None bila isinya bukan kurs.
    pub fn read(json: &[u8]) -> Option<Rates> {
        let v: Value = serde_json::from_slice(json).ok()?;
        if v.get("base_code")?.as_str()? != "USD" {
            return None;
        }
        let per_dollar: BTreeMap<String, String> = v.get("rates")?.as_object()?.iter().filter(|(_, r)| r.as_f64().is_some_and(|r| r > 0.0)).map(|(code, r)| (code.clone(), plain(r))).collect();
        (!per_dollar.is_empty()).then(|| Rates { at: v.get("time_last_update_unix").and_then(Value::as_i64).unwrap_or(0), per_dollar })
    }
    pub fn convert(&self, amount: Dec, from: &str, to: &str) -> Option<Dec> {
        let rate = |code: &str| Dec::parse(self.per_dollar.get(code)?);
        amount.div(rate(from)?)?.mul(rate(to)?)
    }
}

/// Angka JSON tanpa pangkat, misalnya 0.0000625.
fn plain(v: &Value) -> String {
    let text = v.to_string();
    if text.contains(['e', 'E']) { format!("{:.20}", v.as_f64().unwrap_or(0.0)).trim_end_matches('0').to_owned() } else { text }
}

// Hanya yang umum: kode tiga huruf lain terlalu mirip kata biasa.
const CODES: [&str; 53] = [
    "USD", "EUR", "GBP", "JPY", "IDR", "MYR", "SGD", "AUD", "NZD", "CAD", "CHF", "CNY", "HKD", "TWD", "KRW", "THB", "VND", "PHP", "INR", "PKR", "BDT", "SAR", "AED", "QAR", "KWD", "BHD", "OMR", "JOD", "EGP", "TRY", "RUB", "UAH", "PLN", "CZK", "HUF", "RON", "SEK", "NOK", "DKK",
    "BRL", "MXN", "ARS", "CLP", "COP", "PEN", "ZAR", "NGN", "KES", "MAD", "ILS", "BND", "KZT", "UZS",
];

const NAMES: [(&str, &[&str]); 18] = [
    ("USD", &["$", "us$", "dolar", "dollar", "dollars", "dólar", "dólares", "доллар", "доллара", "долларов"]),
    ("IDR", &["rp", "rupiah"]),
    ("EUR", &["€", "euro", "euros", "евро"]),
    ("GBP", &["£", "pound", "pounds", "poundsterling"]),
    ("JPY", &["¥", "yen"]),
    ("MYR", &["rm", "ringgit"]),
    ("SAR", &["riyal"]),
    ("BRL", &["real", "reais"]),
    ("KRW", &["won", "₩"]),
    ("CNY", &["yuan", "rmb"]),
    ("THB", &["baht", "฿"]),
    ("VND", &["dong", "₫"]),
    ("INR", &["rupee", "rupees", "₹"]),
    ("TRY", &["lira", "₺"]),
    ("AED", &["dirham"]),
    ("SGD", &["s$"]),
    ("AUD", &["a$"]),
    ("RUB", &["₽", "rubel", "ruble", "rubles", "рубль", "рубля", "рублей"]),
];

pub fn code(name: &str) -> Option<&'static str> {
    let name = name.trim().trim_end_matches('.');
    let upper = name.to_uppercase();
    NAMES.iter().find(|n| n.1.contains(&name)).map(|n| n.0).or_else(|| CODES.iter().find(|c| **c == upper).copied())
}

const LINKS: [&str; 7] = ["dalam", "to", "ke", "in", "en", "a", "в"];
const SCALES: [&str; 4] = ["ribu", "juta", "rb", "jt"];

/// Huruf yang boleh menjadi nama mata uang.
fn named(c: char) -> bool {
    !c.is_numeric() && !c.is_whitespace() && !".,()+*/=-".contains(c)
}

/// None bila teksnya bukan konversi mata uang. `lang` bahasa tampilannya.
pub fn parse(text: &str, lang: &str, style: &Style) -> Option<Ask> {
    let t: Vec<char> = text.trim().to_lowercase().chars().collect();
    if t.len() > 80 {
        return None;
    }
    let skip = |mut i: usize| {
        while t.get(i).is_some_and(|c| c.is_whitespace()) {
            i += 1;
        }
        i
    };
    let run = |i: usize| t[i.min(t.len())..].iter().take_while(|c| named(**c)).count();
    let take = |a: usize, b: usize| t[a..b].iter().collect::<String>();
    let before = run(0);
    let start = skip(before);
    if before > 12 || !t.get(start)?.is_ascii_digit() {
        return None;
    }
    let plain = start + t[start..].iter().take_while(|c| c.is_ascii_digit() || matches!(c, '.' | ',')).count();
    // Kelipatannya ikut angkanya, kecuali masih diikuti huruf lain.
    let scaled = SCALES.iter().find_map(|s| {
        let (a, n) = (skip(plain), s.chars().count());
        (t.len() >= a + n && take(a, a + n) == *s && !t.get(a + n).is_some_and(char::is_ascii_lowercase)).then_some(a + n)
    });
    let closed = |i: usize| {
        let i = skip(i);
        skip(i + usize::from(t.get(i) == Some(&'='))) == t.len()
    };
    // Tujuannya setelah "=", "->", atau kata seperti "ke" yang diapit spasi.
    let target = |i: usize| -> Option<String> {
        let a = skip(i);
        let signs = [(1, t.get(a) == Some(&'=') || t.get(a) == Some(&'→')), (2, t.get(a) == Some(&'-') && t.get(a + 1) == Some(&'>'))].into_iter().filter(|s| s.1).map(|s| s.0);
        let words = LINKS.iter().map(|w| w.chars().count()).zip(LINKS).filter(|(n, w)| a > 0 && t[a - 1].is_whitespace() && t.len() > a + n && take(a, a + n) == *w && t[a + n].is_whitespace()).map(|w| w.0);
        signs.chain(words).find_map(|n| {
            let b = skip(a + n);
            (1..=run(b).min(12)).rev().find(|n| closed(b + n + usize::from(t.get(b + n) == Some(&'.')))).map(|n| take(b, b + n))
        })
    };
    let (amount, after, to) = scaled.into_iter().chain([plain]).find_map(|end| {
        let a = skip(end);
        (0..=run(a).min(12)).rev().find_map(|n| {
            let to = target(a + n).or_else(|| closed(a + n).then(String::new))?;
            Some((take(start, end), take(a, a + n), to))
        })
    })?;
    let before = take(0, before);
    // Satu nama saja, di depan atau di belakang angkanya. Tanpa nama, tujuannya harus disebut: "50rb ke ringgit".
    if !before.is_empty() && !after.is_empty() || before.len() + after.len() + to.len() == 0 {
        return None;
    }
    let name = before + &after;
    let from = if name.is_empty() { "" } else { code(&name)? };
    let amount = calculator::number(&amount, lang, style)?;
    if to.is_empty() {
        return Some(Ask { amount, from: from.into(), to: String::new() });
    }
    code(&to).filter(|t| *t != from).map(|to| Ask { amount, from: from.into(), to: to.into() })
}

/// Mata uang yang kecil nilainya ditulis tanpa pecahan, dan yang sangat kecil dengan lebih banyak angka.
pub fn format(value: Dec, code: &str, style: &Style) -> String {
    let (least, most) = if !value.under(1000) && ["IDR", "JPY", "KRW", "VND"].contains(&code) {
        (0, 0)
    } else if !value.under(1) || value.zero() {
        (2, 2)
    } else {
        (2, 6)
    };
    format!("{} {code}", value.show(least, most, style, least != 2 || most != 6))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id() -> Style {
        Style::new(",", ".")
    }

    #[test]
    fn konversi_dikenali() {
        for (text, amount, from, to) in [
            ("100usd to idr", "100", "USD", "IDR"),
            ("100 usd", "100", "USD", ""),
            ("$100", "100", "USD", ""),
            ("Rp 50rb ke ringgit", "50.000", "IDR", "MYR"),
            ("50rb ke ringgit", "50.000", "", "MYR"),
            ("1,5 juta rupiah dalam dolar", "1.500.000", "IDR", "USD"),
            ("12.500 yen = idr", "12.500", "JPY", "IDR"),
            ("20 € en dólares", "20", "EUR", "USD"),
            ("100 рублей в евро", "100", "RUB", "EUR"),
            ("100usd->idr", "100", "USD", "IDR"),
            ("100 usd =", "100", "USD", ""),
        ] {
            let a = parse(text, "id", &id()).unwrap_or_else(|| panic!("{text}"));
            assert_eq!((calculator::format(a.amount, &id()).as_str(), a.from.as_str(), a.to.as_str()), (amount, from, to), "{text}");
        }
    }

    #[test]
    fn yang_bukan_konversi_diabaikan() {
        for text in ["kalkulator", "50rb", "100 x 4", "15% dari 80rb", "3 apel", "usd", "100 usd to usd", "rp 100 usd", "jam 10", ""] {
            assert!(parse(text, "id", &id()).is_none(), "{text}");
        }
    }

    #[test]
    fn kurs_dibaca_dan_dihitung_lewat_dolar() {
        let r = Rates::read(br#"{"result":"success","time_last_update_unix":1798156951,"base_code":"USD","rates":{"USD":1,"IDR":16000,"MYR":4,"X":"y","NOL":0,"KWD":0.3066}}"#).unwrap();
        let text = |v: Option<Dec>| v.map(|v| calculator::format(v, &id()));
        assert_eq!(text(r.convert(Dec::whole(50_000), "IDR", "MYR")).as_deref(), Some("12,5"));
        assert_eq!(text(r.convert(Dec::whole(10), "USD", "KWD")).as_deref(), Some("3,066"));
        assert!(r.convert(Dec::whole(1), "USD", "NOL").is_none() && r.at == 1_798_156_951);
        for bad in [&br#"{"base_code":"EUR","rates":{"USD":1}}"#[..], b"[]", b"<html>"] {
            assert!(Rates::read(bad).is_none());
        }
        let again: Rates = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        assert_eq!(again, r);
    }

    #[test]
    fn uang_ditulis_menurut_kebiasaan() {
        let en = Style::new(".", ",");
        let d = |s: &str| Dec::parse(s).unwrap();
        assert_eq!(format(d("1625000.4"), "IDR", &id()), "1.625.000 IDR");
        assert_eq!(format(d("12.5"), "USD", &en), "12.50 USD");
        assert_eq!(format(d("0.0000615"), "USD", &en), "0.000062 USD");
        assert_eq!(format(d("1234.5"), "USD", &en), "1,234.50 USD");
        assert_eq!(format(Dec::ZERO, "USD", &en), "0.00 USD");
    }
}
