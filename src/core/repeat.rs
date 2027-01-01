//! Aturan pengulangan menurut kalender, misalnya setiap Senin dan Kamis atau setiap tanggal 5.
use super::culture::day_name;
use crate::{
    clock::{DAY, date, day_of, days, weekday},
    lang::{f, t},
};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Unit {
    Day,
    Week,
    Month,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Repeat {
    pub unit: Unit,
    /// Jaraknya: 2 dengan satuan pekan berarti dua pekan sekali.
    pub every: i32,
    /// Hari dalam sepekan sebagai bit, mulai Minggu; 0 berarti sama dengan hari pertamanya.
    pub days: u8,
    /// Tanggal dalam sebulan; 0 berarti sama dengan tanggal pertamanya. Di bulan yang lebih pendek jatuh pada hari terakhirnya.
    pub date: i32,
}

pub const WORKDAYS: u8 = 0b0111110;
const ALL_DAYS: u8 = 0b1111111;

pub fn month_length(y: i64, m: i64) -> i64 {
    if m == 12 { 31 } else { days(y, m + 1, 1) - days(y, m, 1) }
}
/// Hari yang sama `n` bulan kemudian; tanggal yang tidak ada menjadi hari terakhir bulannya.
pub fn add_months(t: i64, n: i64) -> i64 {
    let (y, m, d) = date(day_of(t));
    let all = y * 12 + m - 1 + n;
    let (y, m) = (all.div_euclid(12), all.rem_euclid(12) + 1);
    days(y, m, d.min(month_length(y, m))) * DAY + t.rem_euclid(DAY)
}

impl Repeat {
    pub fn new(unit: Unit, every: i32, days: u8, date: i32) -> Repeat {
        Repeat { unit, every, days, date }
    }
    /// Menetapkan hari atau tanggalnya dari kejadian pertama, supaya tidak bergeser sesudahnya.
    pub fn from(self, first: i64) -> Repeat {
        let d = day_of(first);
        match self.unit {
            Unit::Week if self.days == 0 => Repeat { days: 1 << weekday(d), ..self },
            Unit::Month if self.date == 0 => Repeat { date: date(d).2 as i32, ..self },
            _ => self,
        }
    }

    /// Kejadian berikutnya setelah `after`, pada jam yang sama dengan `anchor`: kejadian yang sudah diketahui,
    /// tempat pengulangan dua pekan sekali dihitung.
    pub fn next(self, anchor: i64, after: i64) -> i64 {
        let (rule, first, time) = (self.from(anchor), day_of(anchor), anchor.rem_euclid(DAY));
        let start = day_of(after).max(first);
        let most = self.step() * 31 + 62;
        (start..=start + most).find(|d| d * DAY + time > after && rule.falls(first, *d)).map_or(anchor, |d| d * DAY + time)
    }
    fn step(self) -> i64 {
        self.every.clamp(1, 120) as i64
    }
    fn falls(self, anchor: i64, day: i64) -> bool {
        let every = self.step();
        // Pekan dihitung mulai Senin; hari ke-4 sejak 1970 adalah Senin.
        let week = |d: i64| (d - 4).div_euclid(7);
        match self.unit {
            Unit::Day => (day - anchor) % every == 0,
            Unit::Week => self.days >> weekday(day) & 1 == 1 && (week(day) - week(anchor)) % every == 0,
            Unit::Month => {
                let ((y, m, d), (y0, m0, _)) = (date(day), date(anchor));
                d == (self.date as i64).min(month_length(y, m)) && ((y - y0) * 12 + m - m0) % every == 0
            }
        }
    }

    /// "Setiap Senin, Kamis", "Setiap bulan, tanggal 5".
    pub fn text(self) -> String {
        match (self.unit, self.every) {
            (Unit::Day, 1) => t("Setiap hari"),
            (Unit::Day, n) => f("Setiap {0} hari", &[&n]),
            (Unit::Week, n) if n > 1 => f("Setiap {0} minggu", &[&n]) + &if self.days == 0 { String::new() } else { format!(", {}", self.names()) },
            (Unit::Week, _) => match self.days {
                0 => f("Setiap {0} minggu", &[&1]),
                ALL_DAYS => t("Setiap hari"),
                WORKDAYS => t("Setiap hari kerja"),
                _ => f("Setiap {0}", &[&self.names()]),
            },
            (Unit::Month, 12) => t("Setiap tahun"),
            (Unit::Month, n) if n > 1 => f("Setiap {0} bulan", &[&n]),
            (Unit::Month, _) if self.date == 0 => t("Setiap bulan"),
            (Unit::Month, _) => f("Setiap bulan, tanggal {0}", &[&self.date]),
        }
    }
    /// "Senin, Kamis", atau "Sabtu - Senin" bila tiga hari atau lebih berurutan.
    fn names(self) -> String {
        let has = |d: usize| self.days >> (d % 7) & 1 == 1;
        let all: Vec<usize> = (1..=7).map(|i| i % 7).filter(|d| has(*d)).collect();
        let firsts: Vec<usize> = all.iter().copied().filter(|d| !has(d + 6)).collect();
        if let (3..7, [first]) = (all.len(), &firsts[..]) {
            return format!("{} - {}", day_name(*first), day_name(first + all.len() - 1));
        }
        all.into_iter().map(day_name).collect::<Vec<_>>().join(", ")
    }

    /// Bentuk yang disimpan: "Week|1|32|0".
    pub fn code(self) -> String {
        format!("{:?}|{}|{}|{}", self.unit, self.every, self.days, self.date)
    }
    /// None bila kosong atau bukan aturan yang dikenal, misalnya dari versi yang lebih baru.
    pub fn parse(code: &str) -> Option<Repeat> {
        let mut parts = code.split('|');
        let unit = match parts.next()? {
            "Day" => Unit::Day,
            "Week" => Unit::Week,
            "Month" => Unit::Month,
            _ => return None,
        };
        let mut n = || parts.next()?.parse::<i32>().ok();
        let (every, days, date) = (n()?, n()?, n()?);
        ((1..=120).contains(&every) && (0..=ALL_DAYS as i32).contains(&days) && (0..=31).contains(&date) && parts.next().is_none()).then_some(Repeat { unit, every, days: days as u8, date })
    }
}

impl Serialize for Repeat {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.code())
    }
}
/// Rilis 0.1.0 menyimpannya sebagai "Daily", {"Weekly": hari}, atau {"Monthly": tanggal}.
#[derive(Deserialize)]
#[serde(untagged)]
enum Saved {
    Code(String),
    Weekly {
        #[serde(rename = "Weekly")]
        days: u8,
    },
    Monthly {
        #[serde(rename = "Monthly")]
        date: i32,
    },
}
impl<'de> Deserialize<'de> for Repeat {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(match Saved::deserialize(d)? {
            Saved::Code(c) => Repeat::parse(&c).unwrap_or(Repeat::new(Unit::Day, 1, 0, 0)),
            Saved::Weekly { days } => Repeat::new(Unit::Week, 1, days & ALL_DAYS, 0),
            Saved::Monthly { date } => Repeat::new(Unit::Month, 1, 0, date.clamp(1, 31)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang;

    fn at(y: i64, m: i64, d: i64, h: i64) -> i64 {
        days(y, m, d) * DAY + h * 3600
    }

    #[test]
    fn tanggal_31_jatuh_di_hari_terakhir_bulan_pendek_dan_kembali_lagi() {
        let (rule, mut t, mut seen) = (Repeat::new(Unit::Month, 1, 0, 31), at(2026, 12, 31, 9), vec![]);
        for _ in 0..4 {
            t = rule.next(t, t);
            seen.push((date(day_of(t)).2, date(day_of(t)).1));
        }
        assert_eq!(seen, [(31, 1), (28, 2), (31, 3), (30, 4)]);
    }

    #[test]
    fn setahun_sekali_dan_dua_pekan_sekali() {
        let birthday = at(2027, 3, 3, 0);
        assert_eq!(Repeat::new(Unit::Month, 12, 0, 3).next(birthday, birthday), at(2028, 3, 3, 0));
        let (friday, rule) = (at(2026, 12, 25, 0), Repeat::new(Unit::Week, 2, 1 << 5, 0));
        assert_eq!(rule.next(friday, friday), friday + 14 * DAY);
        assert_eq!(rule.next(friday, friday + 15 * DAY), friday + 28 * DAY);
    }

    #[test]
    fn disimpan_dan_yang_tidak_dikenal_diabaikan() {
        let rule = Repeat::new(Unit::Week, 2, 18, 0);
        assert_eq!(Repeat::parse(&rule.code()), Some(rule));
        for bad in ["", "Week", "Week|0|1|0", "Week|1|999|0", "Year|1|0|0", "9|1|0|0", "Month|1|0|40"] {
            assert_eq!(Repeat::parse(bad), None, "{bad}");
        }
        let old: Vec<Repeat> = serde_json::from_str(r#"["Daily",{"Weekly":18},{"Monthly":5},"Week|1|32|0"]"#).unwrap();
        assert_eq!(old, [Repeat::new(Unit::Day, 1, 0, 0), Repeat::new(Unit::Week, 1, 18, 0), Repeat::new(Unit::Month, 1, 0, 5), Repeat::new(Unit::Week, 1, 32, 0)]);
    }

    #[test]
    fn ditulis_dengan_kata() {
        let _bahasa = lang::only("id");
        let text = |u, e, d, n| Repeat::new(u, e, d, n).text();
        assert_eq!(text(Unit::Week, 1, 0b0010010, 0), "Setiap Senin, Kamis");
        assert_eq!(text(Unit::Week, 1, 0b1000011, 0), "Setiap Sabtu - Senin");
        assert_eq!(text(Unit::Week, 2, 1 << 6, 0), "Setiap 2 minggu, Sabtu");
        assert_eq!((text(Unit::Month, 1, 0, 5), text(Unit::Month, 12, 0, 3), text(Unit::Week, 1, WORKDAYS, 0)), ("Setiap bulan, tanggal 5".into(), "Setiap tahun".into(), "Setiap hari kerja".into()));
    }

    #[test]
    fn menambah_bulan() {
        assert_eq!(add_months(at(2027, 1, 31, 5), 1), at(2027, 2, 28, 5));
        assert_eq!(add_months(at(2027, 1, 31, 5), -2), at(2026, 11, 30, 5));
    }
}
