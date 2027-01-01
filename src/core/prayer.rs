//! Waktu salat metode Kemenag, dihitung di komputer ini dari posisi matahari tanpa internet.
use crate::{
    clock::{DAY, days},
    settings::Place,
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

/// Tujuh waktu pada hari itu (hari sejak 1970) sebagai detik UTC, urut menurut `NAMES`.
pub fn day(date: i64, place: &Place) -> Option<[i64; 7]> {
    const FAJR: f64 = 20.0;
    const ISHA: f64 = 18.0;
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
        at(-(1.0 / (1.0 + (lat - d).abs().to_radians().tan())).atan().to_degrees(), t, false)
    };
    let (mut fajr, mut rise, mut noon, mut asr, mut set, mut isha) = (5.0, 6.0, 12.0, 15.0, 18.0, 19.0);
    for _ in 0..3 {
        fajr = at(FAJR, fajr, true);
        rise = at(horizon, rise, true);
        noon = 12.0 - sun(base + noon / 24.0).1;
        asr = shadow(asr);
        set = at(horizon, set, false);
        isha = at(ISHA, isha, false);
    }
    if (rise + set).is_nan() {
        return None; // siang atau malam terus-menerus
    }
    // Lintang tinggi: matahari bisa tidak pernah cukup rendah, jadi dipakai bagian malam sesuai sudutnya.
    let night = 24.0 - (set - rise);
    if fajr.is_nan() || rise - fajr > FAJR / 60.0 * night {
        fajr = rise - FAJR / 60.0 * night;
    }
    if isha.is_nan() || isha - set > ISHA / 60.0 * night {
        isha = set + ISHA / 60.0 * night;
    }
    let hours = [fajr, fajr, rise, noon, asr, set, isha];
    Some(std::array::from_fn(|i| {
        let utc = (hours[i] - lon / 15.0) * 60.0;
        // Pembulatan dan ihtiyat menurut Kemenag.
        let minutes = match i {
            0 => utc.ceil() + 2.0 - 10.0,
            2 => utc.floor() - 2.0,
            3 => utc.ceil() + 3.0,
            _ => utc.ceil() + 2.0,
        };
        date * DAY + minutes as i64 * 60
    }))
}

/// Jadwal di sekitar satu saat. `now` dalam detik UTC, `offset` selisih jam di kotanya.
pub struct Around {
    /// Jadwal yang ditampilkan: hari ini, atau besok setelah waktu terakhir hari ini.
    pub times: [i64; 7],
    pub tomorrow: bool,
    /// Nomor waktu berikutnya di `times`.
    pub next: usize,
}

pub fn around(place: &Place, now: i64, offset: i64) -> Option<Around> {
    let today = (now + offset).div_euclid(DAY);
    for (d, tomorrow) in [(today, false), (today + 1, true)] {
        let times = day(d, place)?;
        if let Some(next) = (0..7).find(|i| ALERTS[*i] && times[*i] > now) {
            return Some(Around { times, tomorrow, next });
        }
    }
    None
}

/// Waktu yang baru saja tiba di antara dua pemeriksaan: nomor waktunya, dan apakah itu pengingat awal.
pub fn due(place: &Place, offset: i64, from: i64, now: i64, early: i64) -> Vec<(usize, i64, bool)> {
    let mut all = vec![];
    let today = (now + offset).div_euclid(DAY);
    for d in [today, today + 1] {
        let Some(times) = day(d, place) else { continue };
        for i in (0..7).filter(|i| ALERTS[*i]) {
            for (at, soon) in [(times[i] - early * 60, true), (times[i], false)] {
                if (!soon || early > 0) && at > from && at <= now {
                    all.push((i, times[i], soon));
                }
            }
        }
    }
    all
}

/// Tanggal Hijriah; penetapan di Indonesia bisa berbeda satu hari, jadi ada koreksinya.
pub fn hijri(date: i64, correction: i64) -> String {
    const MONTHS: [&str; 12] = ["Muharam", "Safar", "Rabiulawal", "Rabiulakhir", "Jumadilawal", "Jumadilakhir", "Rajab", "Syakban", "Ramadan", "Syawal", "Zulkaidah", "Zulhijah"];
    if let Some((y, m, d)) = crate::clock::umm_al_qura(date + correction) {
        return format!("{d} {} {y} H", MONTHS[(m as usize - 1).min(11)]);
    }
    // Cadangan: perhitungan tabel. 1 Muharam 1 H = 16 Juli 622 (Julian), yaitu hari Julian 1948440.
    let n = date + correction + 2_440_588 - 1_948_440;
    let y = (30 * n + 10_646).div_euclid(10_631);
    let start = |y: i64, m: i64| (59 * (m - 1) + 1) / 2 + (y - 1) * 354 + (3 + 11 * y).div_euclid(30);
    let m = (1..=12).rev().find(|m| start(y, *m) <= n).unwrap_or(1);
    format!("{} {} {y} H", n - start(y, m) + 1, MONTHS[m as usize - 1])
}

#[cfg(test)]
mod tests {
    use super::*;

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
            let got = day(date, &place).unwrap();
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
        let t = day(date, &place).unwrap();
        let a = around(&place, t[3], 7 * 3600).unwrap();
        assert_eq!((a.next, a.tomorrow), (4, false));
        let a = around(&place, t[6], 7 * 3600).unwrap();
        assert_eq!((a.next, a.tomorrow), (1, true));
        assert_eq!(due(&place, 7 * 3600, t[4] - 1, t[4], 10), [(4, t[4], false)]);
        assert_eq!(due(&place, 7 * 3600, t[4] - 601, t[4] - 600, 10), [(4, t[4], true)]);
        assert!(due(&place, 7 * 3600, t[4], t[4] + 1, 10).is_empty());
        assert!(due(&place, 7 * 3600, t[2] - 1, t[2], 0).is_empty(), "terbit tanpa pengingat");
    }

    #[test]
    fn kutub_tanpa_jadwal() {
        let p = Place { name: "Longyearbyen".into(), lat: 78.2, lon: 15.6, zone: String::new(), elevation: 0.0, region: String::new() };
        assert!(day(days(2027, 6, 21), &p).is_none());
    }

    #[test]
    fn tanggal_hijriah() {
        assert_eq!(hijri(days(2026, 2, 18), 0), "1 Ramadan 1447 H");
        assert_eq!(hijri(days(2024, 7, 7), 0), "1 Muharam 1446 H");
        assert_ne!(hijri(days(2026, 2, 18), 1), hijri(days(2026, 2, 18), 0));
    }
}
