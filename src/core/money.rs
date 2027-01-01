//! Catatan uang masuk dan keluar. Jumlah disimpan dalam perseribu, cukup untuk dinar dan rial yang punya tiga angka di belakang koma.
use super::{
    culture::{grouped, habits},
    quick::{QuickMoney, UNIT},
};
use crate::{
    clock::{DAY, date, day_of, days},
    lang::t,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub id: u64,
    /// Jam setempat, detik sejak 1970.
    pub at: i64,
    /// Pengeluaran bernilai negatif.
    pub amount: i64,
    pub category: String,
    pub note: String,
}

#[derive(Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Money {
    last: u64,
    items: Vec<Entry>,
}

pub struct Month<'a> {
    pub income: i64,
    pub spent: i64,
    /// Pengeluaran per kategori, yang terbesar lebih dulu.
    pub spending: Vec<(&'a str, i64)>,
    /// Yang terbaru lebih dulu.
    pub entries: Vec<&'a Entry>,
}

impl Money {
    pub fn add(&mut self, m: QuickMoney, at: i64) {
        self.last += 1;
        self.items.push(Entry { id: self.last, at, amount: m.amount, category: m.category, note: m.note });
    }
    pub fn remove(&mut self, id: u64) -> Option<Entry> {
        self.items.iter().position(|e| e.id == id).map(|i| self.items.remove(i))
    }
    pub fn restore(&mut self, e: Entry) {
        if self.items.iter().all(|x| x.id != e.id) {
            self.items.push(e);
        }
    }
    /// Semua catatan pada bulan yang memuat hari ini.
    pub fn month(&self, at: i64) -> Month<'_> {
        let (y, m, _) = date(day_of(at));
        let from = days(y, m, 1) * DAY;
        let to = if m == 12 { days(y + 1, 1, 1) } else { days(y, m + 1, 1) } * DAY;
        let mut entries: Vec<&Entry> = self.items.iter().filter(|e| (from..to).contains(&e.at)).collect();
        entries.sort_by_key(|e| std::cmp::Reverse((e.at, e.id)));
        let mut spending: Vec<(&str, i64)> = vec![];
        for e in entries.iter().filter(|e| e.amount < 0) {
            match spending.iter_mut().find(|s| s.0 == e.category) {
                Some(s) => s.1 -= e.amount,
                None => spending.push((&e.category, -e.amount)),
            }
        }
        spending.sort_by_key(|s| std::cmp::Reverse(s.1));
        Month { income: entries.iter().map(|e| e.amount.max(0)).sum(), spent: spending.iter().map(|s| s.1).sum(), spending, entries }
    }

    /// CSV yang aman dibuka di Excel; teks yang tampak seperti rumus dinetralkan.
    pub fn csv(&self) -> String {
        let cell = |s: &str| format!("\"{}{}\"", if s.starts_with(['=', '+', '-', '@', '\t']) { "'" } else { "" }, s.replace('"', "\"\""));
        let mut text = ["Tanggal", "Kategori", "Catatan", "Jumlah"].map(|h| cell(&t(h))).join(",") + "\r\n";
        let mut all: Vec<&Entry> = self.items.iter().collect();
        all.sort_by_key(|e| (e.at, e.id));
        for e in all {
            let ((y, m, d), s) = (date(day_of(e.at)), e.at.rem_euclid(DAY));
            text += &format!("{y:04}-{m:02}-{d:02} {:02}:{:02},{},{},{}\r\n", s / 3600, s / 60 % 60, cell(&e.category), cell(&e.note), plain(e.amount));
        }
        text
    }
}

/// Angka dengan titik dan tanpa nol yang tidak perlu, untuk CSV.
fn plain(n: i64) -> String {
    let a = n.unsigned_abs() as i64;
    let text = format!("{}.{:03}", a / UNIT, a % UNIT);
    format!("{}{}", if n < 0 { "-" } else { "" }, text.trim_end_matches('0').trim_end_matches('.'))
}

/// Banyaknya angka di belakang koma. Dinar di Kuwait, Bahrain, Yordania, Libya, dan Tunisia serta rial di Oman dibagi seribu, bukan seratus.
pub fn decimals(symbol: &str) -> u32 {
    const THOUSANDTHS: [&str; 18] = ["KWD", "KD", "BHD", "BD", "JOD", "JD", "LYD", "LD", "TND", "DT", "OMR", "RO", "دك", "دب", "دا", "دأ", "دل", "دت"];
    let letters: String = symbol.chars().filter(|c| c.is_alphabetic()).collect();
    if THOUSANDTHS.iter().any(|s| s.eq_ignore_ascii_case(&letters)) || letters == "رع" { 3 } else { 2 }
}

/// "Rp 25.000", "$25", atau "25 zł": letak simbolnya mengikuti kebiasaan bahasanya. `plus` menulis pemasukan dengan tanda tambah.
pub fn format(amount: i64, symbol: &str, plus: bool) -> String {
    let h = habits();
    let sign = if amount < 0 { "-" } else if plus && amount > 0 { "+" } else { "" };
    let (n, places) = (amount.unsigned_abs() as i64, decimals(symbol));
    let number = if n % UNIT == 0 {
        grouped(n / UNIT, h.group)
    } else {
        let step = 10i64.pow(3 - places);
        let fine = (n + step / 2) / step;
        let whole = 10i64.pow(places);
        format!("{}{}{:0width$}", grouped(fine / whole, h.group), h.decimal, fine % whole, width = places as usize)
    };
    if h.symbol_last { format!("{sign}{number}\u{A0}{symbol}") } else { format!("{sign}{symbol}{}{number}", if symbol.chars().count() > 1 { " " } else { "" }) }
}

/// Bentuk pendek untuk ruang sempit: "1,2 jt", "350 rb".
pub fn short(amount: i64) -> String {
    let (a, sign) = (amount.unsigned_abs() as i64, if amount < 0 { "-" } else { "" });
    let (scale, unit) = match a / UNIT {
        1_000_000_000.. => (1_000_000_000, t(" M")),
        1_000_000.. => (1_000_000, t(" jt")),
        10_000.. => (1000, t(" rb")),
        _ => return format!("{sign}{}", grouped((a + UNIT / 2) / UNIT, habits().group)),
    };
    // Satu angka di belakang koma.
    let tenths = (a as i128 * 10 + (scale * UNIT) as i128 / 2) / (scale * UNIT) as i128;
    let rest = if tenths % 10 == 0 { String::new() } else { format!("{}{}", habits().decimal, tenths % 10) };
    format!("{sign}{}{rest}{unit}", tenths / 10)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{core::quick, lang};

    fn now() -> i64 {
        days(2026, 12, 24) * DAY + 14 * 3600 + 300
    }
    fn of(amount: i64, category: &str, note: &str) -> QuickMoney {
        QuickMoney { amount, category: category.into(), note: note.into() }
    }

    #[test]
    fn bulan_dikelompokkan_dan_csv_aman() {
        let _bahasa = lang::only("id");
        let (mut b, now) = (Money::default(), now());
        b.add(of(5_000_000_000, "Gaji", ""), now);
        b.add(of(-25_000_000, "Makan", "Kopi"), now);
        b.add(of(-12_500, "Makan", "=1+1"), now + 60);
        b.add(of(-99_000_000, "Belanja", "Bulan lalu"), now - 31 * DAY);
        let month = b.month(now);
        assert_eq!((month.income, month.spent, month.spending, month.entries.len()), (5_000_000_000, 25_012_500, vec![("Makan", 25_012_500)], 3));
        let csv = b.csv();
        assert!(csv.starts_with("\"Tanggal\",\"Kategori\",\"Catatan\",\"Jumlah\"\r\n2026-11-23 14:05,\"Belanja\",\"Bulan lalu\",-99000\r\n"), "{csv}");
        assert!(csv.contains("\"'=1+1\",-12.5\r\n"), "{csv}");
        let newest = b.month(now).entries[0].id;
        let gone = b.remove(newest).unwrap();
        assert_eq!(b.month(now).spent, 25_000_000);
        b.restore(gone.clone());
        b.restore(gone);
        assert_eq!(b.month(now).spent, 25_012_500);
    }

    #[test]
    fn jumlah_ditulis_menurut_kebiasaan_bahasanya() {
        for (code, symbol, amount, want) in [
            ("id", "Rp", -25_000_000, "-Rp 25.000"),
            ("id", "Rp", 1_250_500_750, "Rp 1.250.500,75"),
            ("id", "$", 1_250_500, "$1.250,50"),
            ("en", "$", 1_250_500, "$1,250.50"),
            ("ru", "₽", 1_250_500, "1\u{A0}250,50\u{A0}₽"),
            ("es", "€", 25_000, "25\u{A0}€"),
            ("en", "KD", 1_250_505, "KD 1,250.505"),
        ] {
            let _bahasa = lang::only(code);
            assert_eq!(format(amount, symbol, false), want);
        }
        let _bahasa = lang::only("id");
        assert_eq!(format(5_000_000_000, "Rp", true), "+Rp 5.000.000");
        assert_eq!([1_234_000_000, 350_000_000, -9_999_000, 2_000_000_000_000].map(short), ["1,2 jt", "350 rb", "-9.999", "2 M"]);
    }

    #[test]
    fn dinar_memakai_tiga_angka() {
        let _bahasa = lang::only("en");
        for (symbol, text, amount) in [("KD", "coffee 1.250", -1250), ("د.ك.", "coffee 0.125", -125), ("OMR", "rent 1,250.505", -1_250_505), ("$", "coffee 1.250", -1_250_000)] {
            assert_eq!(quick::money(text, decimals(symbol)).unwrap().amount, amount, "{symbol}");
        }
    }
}
