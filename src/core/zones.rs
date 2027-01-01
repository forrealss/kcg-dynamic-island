//! Zona waktu. Aturan jam musim panasnya disusun dari data IANA, dikelompokkan menurut aturannya, dan juga mengenal nama zona Windows.
use crate::clock::{DAY, date, day_of, days, weekday};
use windows::Win32::{
    Foundation::SYSTEMTIME,
    System::Time::{SystemTimeToTzSpecificLocalTime, TzSpecificLocalTimeToSystemTime},
};

/// Tiap baris: selisih menit dari UTC, lalu bila ada jam musim panas: selisihnya, mulai, dan akhirnya
/// sebagai bulan.pekan.hari/menit (pekan 5 berarti yang terakhir), lalu nama-nama zonanya.
const TABLE: &str = include_str!("../../aset/zona.txt");

/// Hari dan jam setempat saat selisihnya berganti.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Change {
    pub month: i64,
    /// Pekan ke berapa; 5 berarti yang terakhir.
    pub week: i64,
    /// 0 Minggu.
    pub day: i64,
    /// Detik sejak tengah malam hari itu; bisa lewat dari sehari.
    pub at: i64,
}

impl Change {
    /// Jam dinding saat pergantiannya pada tahun ini.
    fn local(self, y: i64) -> i64 {
        let first = days(y, self.month, 1);
        let to = (self.day - weekday(first) as i64).rem_euclid(7) + (self.week - 1) * 7;
        let next = if self.month == 12 { days(y + 1, 1, 1) } else { days(y, self.month + 1, 1) };
        let day = if first + to >= next { first + to - 7 } else { first + to };
        day * DAY + self.at
    }
}

/// Selisih dari UTC dalam detik.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Zone {
    pub plain: i64,
    /// Selisih jam musim panas, beserta mulai dan akhirnya.
    pub summer: Option<(i64, Change, Change)>,
}

impl Zone {
    pub const UTC: Zone = Zone { plain: 0, summer: None };

    fn in_summer(&self, t: i64, from: i64, to: i64) -> bool {
        // Di belahan bumi selatan, musim panasnya melewati pergantian tahun.
        if from < to { (from..to).contains(&t) } else { t >= from || t < to }
    }
    /// Selisih pada saat ini (detik UTC).
    pub fn offset(&self, utc: i64) -> i64 {
        let Some((summer, from, to)) = self.summer else { return self.plain };
        let y = date(day_of(utc + self.plain)).0;
        if self.in_summer(utc, from.local(y) - self.plain, to.local(y) - summer) { summer } else { self.plain }
    }
    /// Jam dinding di zona ini menjadi detik UTC.
    pub fn to_utc(&self, local: i64) -> i64 {
        let Some((summer, from, to)) = self.summer else { return local - self.plain };
        let y = date(day_of(local)).0;
        // Jam yang terulang saat jamnya dimundurkan berarti yang pertama.
        local - if self.in_summer(local, from.local(y), to.local(y)) { summer } else { self.plain }
    }
}

fn parse(rule: &str) -> Option<Zone> {
    let mut parts = rule.split(';');
    let mut minutes = || parts.next()?.parse::<i64>().ok().map(|m| m * 60);
    let plain = minutes()?;
    let Some(summer) = minutes() else { return Some(Zone { plain, summer: None }) };
    let mut change = || {
        let (when, at) = parts.next()?.split_once('/')?;
        let mut n = when.split('.').map(|n| n.parse::<i64>().unwrap_or(0));
        Some(Change { month: n.next()?, week: n.next()?, day: n.next()?, at: at.parse::<i64>().ok()? * 60 })
    };
    Some(Zone { plain, summer: Some((summer, change()?, change()?)) })
}

/// Zona bernama IANA, misalnya "Asia/Jakarta", atau nama Windows, misalnya "SE Asia Standard Time".
pub fn find(name: &str) -> Option<Zone> {
    let name = name.trim();
    TABLE.lines().filter_map(|l| l.split_once('|')).find(|l| l.1.split(',').any(|n| n.eq_ignore_ascii_case(name))).and_then(|l| parse(l.0))
}

fn system(t: i64) -> SYSTEMTIME {
    let ((y, m, d), s) = (date(day_of(t)), t.rem_euclid(DAY));
    SYSTEMTIME { wYear: y as u16, wMonth: m as u16, wDay: d as u16, wHour: (s / 3600) as u16, wMinute: (s / 60 % 60) as u16, wSecond: (s % 60) as u16, ..Default::default() }
}
fn seconds(s: SYSTEMTIME) -> i64 {
    days(s.wYear as i64, s.wMonth as i64, s.wDay as i64) * DAY + s.wHour as i64 * 3600 + s.wMinute as i64 * 60 + s.wSecond as i64
}
/// Saat ini (detik UTC) sebagai jam dinding komputer ini.
pub fn local(utc: i64) -> i64 {
    let mut out = SYSTEMTIME::default();
    match unsafe { SystemTimeToTzSpecificLocalTime(None, &system(utc), &mut out) } {
        Ok(()) => seconds(out),
        Err(_) => utc + crate::clock::offset(),
    }
}
/// Selisih UTC komputer ini pada jam dinding tersebut.
pub fn here(at: i64) -> i64 {
    let mut out = SYSTEMTIME::default();
    match unsafe { TzSpecificLocalTimeToSystemTime(None, &system(at), &mut out) } {
        Ok(()) => at - seconds(out),
        Err(_) => crate::clock::offset(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(y: i64, m: i64, d: i64, h: i64, min: i64) -> i64 {
        days(y, m, d) * DAY + h * 3600 + min * 60
    }

    #[test]
    fn selisih_dan_jam_musim_panas() {
        let hours = |name: &str, t: i64| find(name).unwrap().offset(t) as f64 / 3600.0;
        let (winter, summer) = (at(2027, 1, 15, 12, 0), at(2027, 7, 15, 12, 0));
        for (name, a, b) in [
            ("Asia/Jakarta", 7.0, 7.0),
            ("SE Asia Standard Time", 7.0, 7.0),
            ("America/New_York", -5.0, -4.0),
            ("europe/london", 0.0, 1.0),
            ("Asia/Kolkata", 5.5, 5.5),
            ("Australia/Sydney", 11.0, 10.0),
            ("America/Santiago", -3.0, -4.0),
            ("Asia/Kathmandu", 5.75, 5.75),
            ("UTC", 0.0, 0.0),
        ] {
            assert_eq!((hours(name, winter), hours(name, summer)), (a, b), "{name}");
        }
        assert!(find("Bulan/Kawah").is_none());
    }

    #[test]
    fn tepat_saat_jamnya_berganti() {
        // New York maju pada 14 Maret 2027 pukul 02.00, dan mundur pada 7 November 2027.
        let z = find("America/New_York").unwrap();
        let change = at(2027, 3, 14, 7, 0);
        assert_eq!((z.offset(change - 1), z.offset(change)), (-5 * 3600, -4 * 3600));
        let back = at(2027, 11, 7, 6, 0);
        assert_eq!((z.offset(back - 1), z.offset(back)), (-4 * 3600, -5 * 3600));
        assert_eq!(z.to_utc(at(2027, 7, 1, 9, 0)), at(2027, 7, 1, 13, 0));
        for t in (at(2027, 1, 1, 0, 0)..at(2028, 1, 1, 0, 0)).step_by(3 * 3600) {
            for name in ["America/New_York", "Australia/Sydney", "America/Nuuk", "Asia/Jerusalem"] {
                let z = find(name).unwrap();
                let there = t + z.offset(t);
                assert!((z.to_utc(there) - t).abs() <= 3600, "{name} {t}");
            }
        }
    }

    #[test]
    fn semua_baris_terbaca() {
        for l in TABLE.lines() {
            assert!(l.split_once('|').and_then(|l| parse(l.0)).is_some(), "{l}");
        }
        let now = crate::clock::unix_ms() / 1000;
        assert_eq!(local(now), now + here(local(now)));
    }
}
