//! Waktu salat, dihitung di komputer ini dari posisi matahari tanpa internet.
//! Metode Kemenag dicocokkan dengan jadwal resmi.
use crate::{
    clock::{DAY, days},
    lang::t,
    settings::{CustomTime, Place, PrayerMethod},
    win::time,
};

pub const NAMES: [&str; 7] = ["Imsak", "Subuh", "Terbit", "Zuhur", "Asar", "Magrib", "Isya"];
/// Imsak dan terbit hanya informasi, jadi tanpa pengingat.
pub const ALERTS: [bool; 7] = [false, true, false, true, true, true, true];

fn sin(d: f64) -> f64 {
    d.to_radians().sin()
}
fn cos(d: f64) -> f64 {
    d.to_radians().cos()
}

/// Deklinasi matahari dan persamaan waktu, ringkasan dari Astronomical Almanac.
fn sun(d: f64) -> (f64, f64) {
    let (g, q) = (357.529 + 0.98560028 * d, 280.459 + 0.98564736 * d);
    let (l, e) = (q + 1.915 * sin(g) + 0.020 * sin(2.0 * g), 23.439 - 0.00000036 * d);
    let ascension = (cos(e) * sin(l)).atan2(cos(l)).to_degrees() / 15.0;
    let eq = (q / 15.0 - ascension) % 24.0;
    ((sin(e) * sin(l)).asin().to_degrees(), if eq > 12.0 { eq - 24.0 } else if eq < -12.0 { eq + 24.0 } else { eq })
}

/// Selisih UTC (detik) untuk zona yang tidak mengenal jam musim panas; None bila tidak dikenal.
pub fn fixed_offset(zone: &str) -> Option<i64> {
    let hours = match zone {
        "Asia/Jakarta" | "Asia/Pontianak" | "Asia/Bangkok" | "Asia/Ho_Chi_Minh" => 7.0,
        "Asia/Makassar" | "Asia/Singapore" | "Asia/Kuala_Lumpur" | "Asia/Kuching" | "Asia/Brunei" | "Asia/Manila" | "Asia/Shanghai" | "Asia/Hong_Kong" | "Asia/Taipei" | "Australia/Perth" => 8.0,
        "Asia/Jayapura" | "Asia/Tokyo" | "Asia/Seoul" | "Asia/Dili" => 9.0,
        "Asia/Riyadh" | "Asia/Qatar" | "Asia/Kuwait" | "Asia/Baghdad" | "Europe/Istanbul" => 3.0,
        "Asia/Dubai" | "Asia/Muscat" => 4.0,
        "Asia/Karachi" | "Asia/Tashkent" => 5.0,
        "Asia/Kolkata" => 5.5,
        "Asia/Dhaka" => 6.0,
        "Asia/Yangon" => 6.5,
        _ => return None,
    };
    Some((hours * 3600.0) as i64)
}

pub fn method_name(m: PrayerMethod) -> &'static str {
    match m {
        PrayerMethod::Kemenag => "Kemenag RI",
        PrayerMethod::Jakim => "JAKIM Malaysia",
        PrayerMethod::Muis => "MUIS Singapura",
        PrayerMethod::MuslimWorldLeague => "Muslim World League",
        PrayerMethod::Egypt => "Otoritas Survei Mesir",
        PrayerMethod::Karachi => "Karachi, Pakistan",
        PrayerMethod::UmmAlQura => "Umm al-Qura",
        PrayerMethod::NorthAmerica => "ISNA",
        PrayerMethod::Turkey => "Diyanet Turki",
    }
}

/// Cara menghitung: metode, mazhab Asar, dan koreksi menit.
#[derive(Clone, Copy)]
pub struct Rules<'a> {
    pub method: PrayerMethod,
    pub hanafi: bool,
    pub corrections: &'a [i32],
}

/// Tujuh waktu pada hari itu (hari sejak 1970) sebagai detik UTC, urut menurut `NAMES`.
pub fn day(date: i64, place: &Place, rules: Rules) -> Option<[i64; 7]> {
    // Sudut Subuh, sudut Isya, dan menit Isya sesudah Magrib bila tidak memakai sudut.
    let (fajr_angle, isha_angle, isha_minutes) = match rules.method {
        PrayerMethod::Kemenag | PrayerMethod::Muis => (20.0, 18.0, 0.0),
        PrayerMethod::Jakim | PrayerMethod::Karachi => (18.0, 18.0, 0.0),
        PrayerMethod::MuslimWorldLeague | PrayerMethod::Turkey => (18.0, 17.0, 0.0),
        PrayerMethod::Egypt => (19.5, 17.5, 0.0),
        PrayerMethod::UmmAlQura => (18.5, 0.0, 90.0),
        PrayerMethod::NorthAmerica => (15.0, 15.0, 0.0),
    };
    let factor = if rules.hanafi { 2.0 } else { 1.0 };
    let (lat, lon) = (place.lat.clamp(-89.5, 89.5), place.lon);
    let base = (date - days(2000, 1, 1)) as f64 - 0.5 - lon / 360.0;
    let horizon = 0.833 + 0.0347 * place.elevation.clamp(0.0, 5000.0).sqrt();
    let at = |angle: f64, t: f64, morning: bool| {
        let (d, eq) = sun(base + t / 24.0);
        let h = ((-sin(angle) - sin(d) * sin(lat)) / (cos(d) * cos(lat))).acos().to_degrees() / 15.0;
        12.0 - eq + if morning { -h } else { h }
    };
    let shadow = |t: f64| {
        let d = sun(base + t / 24.0).0;
        at(-(1.0 / (factor + (lat - d).abs().to_radians().tan())).atan().to_degrees(), t, false)
    };
    let (mut fajr, mut rise, mut noon, mut asr, mut set, mut isha) = (5.0, 6.0, 12.0, 15.0, 18.0, 19.0);
    for _ in 0..3 {
        fajr = at(fajr_angle, fajr, true);
        rise = at(horizon, rise, true);
        noon = 12.0 - sun(base + noon / 24.0).1;
        asr = shadow(asr);
        set = at(horizon, set, false);
        isha = at(isha_angle, isha, false);
    }
    if (rise + set).is_nan() {
        return None; // siang atau malam terus-menerus
    }
    // Lintang tinggi: matahari bisa tidak pernah cukup rendah, jadi dipakai bagian malam sesuai sudutnya.
    let night = 24.0 - (set - rise);
    if fajr.is_nan() || rise - fajr > fajr_angle / 60.0 * night {
        fajr = rise - fajr_angle / 60.0 * night;
    }
    if isha_minutes > 0.0 {
        isha = set + isha_minutes / 60.0;
    } else if isha.is_nan() || isha - set > isha_angle / 60.0 * night {
        isha = set + isha_angle / 60.0 * night;
    }
    let hours = [fajr, fajr, rise, noon, asr, set, isha];
    Some(std::array::from_fn(|i| {
        let utc = (hours[i] - lon / 15.0) * 60.0;
        // Pembulatan dan ihtiyat menurut Kemenag.
        let minutes = match i {
            _ if rules.method != PrayerMethod::Kemenag => utc.round(),
            2 => utc.floor() - 2.0,
            3 => utc.ceil() + 3.0,
            _ => utc.ceil() + 2.0,
        } as i64;
        let fix = if i == 0 { -10 } else { 0 } + rules.corrections.get(i).copied().unwrap_or(0) as i64;
        date * DAY + (minutes + fix) * 60
    }))
}

/// Satu waktu dalam jadwal, baik hasil hitungan maupun jadwal kustom.
#[derive(Clone, PartialEq, Debug)]
pub struct Time {
    pub name: String,
    /// Detik UTC.
    pub at: i64,
    pub alerts: bool,
}

/// Dari mana jadwalnya berasal.
pub enum Source<'a> {
    Prayer(&'a Place, Rules<'a>),
    Custom(&'a [CustomTime]),
}

impl Source<'_> {
    /// Jadwal satu hari; `offset` selisih jam di tempat itu.
    pub fn day(&self, date: i64, offset: i64) -> Option<Vec<Time>> {
        let all: Vec<Time> = match self {
            Source::Prayer(place, rules) => day(date, place, *rules)?.iter().enumerate().map(|(i, at)| Time { name: NAMES[i].into(), at: *at, alerts: ALERTS[i] }).collect(),
            Source::Custom(times) => {
                let mut all: Vec<Time> = times.iter().map(|t| Time { name: t.name.clone(), at: date * DAY + t.minutes() * 60 - offset, alerts: true }).collect();
                all.sort_by_key(|t| t.at);
                all
            }
        };
        (!all.is_empty()).then_some(all)
    }

    pub fn around(&self, now: i64, offset: i64) -> Option<Around> {
        let today = (now + offset).div_euclid(DAY);
        for (d, tomorrow) in [(today, false), (today + 1, true)] {
            let times = self.day(d, offset)?;
            if let Some(next) = times.iter().position(|t| t.alerts && t.at > now) {
                let before = times[..next].iter().rev().find(|t| t.alerts).map(|t| t.at).or_else(|| self.day(d - 1, offset)?.iter().rev().find(|t| t.alerts).map(|t| t.at));
                return Some(Around { before: before.unwrap_or(times[next].at - 6 * 3600), times, tomorrow, next });
            }
        }
        None
    }

    /// Waktu yang baru saja tiba di antara dua pemeriksaan, dan apakah itu pengingat awal.
    pub fn due(&self, offset: i64, from: i64, now: i64, early: i64) -> Vec<(Time, bool)> {
        let today = (now + offset).div_euclid(DAY);
        let mut all = vec![];
        for t in [today, today + 1].into_iter().filter_map(|d| self.day(d, offset)).flatten().filter(|t| t.alerts) {
            for (at, soon) in [(t.at - early * 60, true), (t.at, false)] {
                if (!soon || early > 0) && at > from && at <= now {
                    all.push((t.clone(), soon));
                }
            }
        }
        all
    }
}

/// Jadwal di sekitar satu saat.
pub struct Around {
    /// Jadwal yang ditampilkan: hari ini, atau besok setelah waktu terakhir hari ini.
    pub times: Vec<Time>,
    pub tomorrow: bool,
    /// Nomor waktu berikutnya di `times`.
    pub next: usize,
    /// Waktu sebelumnya, untuk cincin hitung mundur.
    pub before: i64,
}

/// Tanggal Hijriah; penetapan di Indonesia bisa berbeda satu hari, jadi ada koreksinya.
pub fn hijri(date: i64, correction: i64) -> String {
    const MONTHS: [&str; 12] = ["Muharam", "Safar", "Rabiulawal", "Rabiulakhir", "Jumadilawal", "Jumadilakhir", "Rajab", "Syakban", "Ramadan", "Syawal", "Zulkaidah", "Zulhijah"];
    if let Some((y, m, d)) = time::umm_al_qura(date + correction) {
        return format!("{d} {} {y} H", t(MONTHS[(m as usize - 1).min(11)]));
    }
    // Cadangan: perhitungan tabel. 1 Muharam 1 H = 16 Juli 622 (Julian), yaitu hari Julian 1948440.
    let n = date + correction + 2_440_588 - 1_948_440;
    let y = (30 * n + 10_646).div_euclid(10_631);
    let start = |y: i64, m: i64| (59 * (m - 1) + 1) / 2 + (y - 1) * 354 + (3 + 11 * y).div_euclid(30);
    let m = (1..=12).rev().find(|m| start(y, *m) <= n).unwrap_or(1);
    format!("{} {} {y} H", n - start(y, m) + 1, t(MONTHS[m as usize - 1]))
}

#[cfg(test)]
mod tests {
    use super::*;
    const PLAIN: Rules = Rules { method: PrayerMethod::Kemenag, hanafi: false, corrections: &[] };

    fn rows() -> Vec<(Place, i64, [i64; 6])> {
        include_str!("../../tests/data/jadwal-kemenag.csv")
            .lines()
            .skip(1)
            .filter(|l| !l.trim().is_empty())
            .map(|l| {
                let c: Vec<&str> = l.trim().split(',').collect();
                let d: Vec<i64> = c[5].split('-').map(|n| n.parse().unwrap()).collect();
                let place = Place { name: c[0].into(), lat: c[1].parse().unwrap(), lon: c[2].parse().unwrap(), zone: c[3].into(), elevation: c[4].parse().unwrap(), region: String::new() };
                let t = std::array::from_fn(|i| {
                    let (h, m) = c[6 + i].split_once(':').unwrap();
                    h.parse::<i64>().unwrap() * 60 + m.parse::<i64>().unwrap()
                });
                (place, days(d[0], d[1], d[2]), t)
            })
            .collect()
    }

    #[test]
    fn cocok_dengan_jadwal_resmi_kemenag() {
        let (rows, mut same, mut all) = (rows(), 0, 0);
        assert_eq!(rows.len(), 20);
        for (place, date, want) in rows {
            let off = fixed_offset(&place.zone).unwrap();
            let got = day(date, &place, PLAIN).unwrap();
            for i in 0..6 {
                let diff = (got[i + 1] + off).rem_euclid(DAY) / 60 - want[i];
                let most = if i == 1 && place.elevation > 500.0 { 2 } else { 1 };
                assert!(diff.abs() <= most, "{} {}: selisih {diff} menit", place.name, NAMES[i + 1]);
                all += 1;
                same += i32::from(diff == 0);
            }
        }
        assert!(same * 10 >= all * 8, "{same}/{all} persis sama");
    }

    #[test]
    fn berikutnya_dan_pengingat() {
        let (place, date, _) = rows().remove(0);
        let (t, s, off) = (day(date, &place, PLAIN).unwrap(), Source::Prayer(&place, PLAIN), 7 * 3600);
        let a = s.around(t[3], off).unwrap();
        assert_eq!((a.next, a.tomorrow, a.before), (4, false, t[3]));
        let a = s.around(t[6], off).unwrap();
        assert_eq!((a.next, a.tomorrow, a.before), (1, true, t[6]));
        let due = |from, now, early| s.due(off, from, now, early).into_iter().map(|(t, soon)| (t.name, soon)).collect::<Vec<_>>();
        assert_eq!(due(t[4] - 1, t[4], 10), [("Asar".to_string(), false)]);
        assert_eq!(due(t[4] - 601, t[4] - 600, 10), [("Asar".to_string(), true)]);
        assert!(due(t[4], t[4] + 1, 10).is_empty());
        assert!(due(t[2] - 1, t[2], 0).is_empty(), "terbit tanpa pengingat");
    }

    #[test]
    fn metode_mazhab_koreksi_dan_jadwal_kustom() {
        let (place, date, _) = rows().remove(0);
        let base = day(date, &place, PLAIN).unwrap();
        let moved = day(date, &place, Rules { corrections: &[0, 3, 0, 0, 0, -2, 0], ..PLAIN }).unwrap();
        assert_eq!((moved[1] - base[1], moved[5] - base[5], moved[3]), (180, -120, base[3]));
        assert!(day(date, &place, Rules { hanafi: true, ..PLAIN }).unwrap()[4] > base[4] + 1800);
        let mecca = day(date, &place, Rules { method: PrayerMethod::UmmAlQura, ..PLAIN }).unwrap();
        assert_eq!(mecca[6] - mecca[5], 90 * 60);
        for m in PrayerMethod::ALL {
            let t = day(date, &place, Rules { method: *m, ..PLAIN }).unwrap();
            assert!(t.windows(2).all(|w| w[0] < w[1]), "{m:?}");
        }
        let times = [CustomTime { name: "Malam".into(), at: "21:00:00".into() }, CustomTime { name: "Pagi".into(), at: "05:30:00".into() }];
        let s = Source::Custom(&times);
        let a = s.around(date * DAY - 7 * 3600 + 6 * 3600, 7 * 3600).unwrap();
        assert_eq!((a.times[a.next].name.as_str(), a.next), ("Malam", 1));
    }

    #[test]
    fn kutub_tanpa_jadwal() {
        let p = Place { name: "Longyearbyen".into(), lat: 78.2, lon: 15.6, zone: String::new(), elevation: 0.0, region: String::new() };
        assert!(day(days(2027, 6, 21), &p, PLAIN).is_none());
    }

    #[test]
    fn tanggal_hijriah() {
        assert_eq!(hijri(days(2026, 2, 18), 0), "1 Ramadan 1447 H");
        assert_eq!(hijri(days(2024, 7, 7), 0), "1 Muharam 1446 H");
        assert_ne!(hijri(days(2026, 2, 18), 1), hijri(days(2026, 2, 18), 0));
    }
}
