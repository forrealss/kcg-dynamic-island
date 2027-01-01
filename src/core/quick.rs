//! Membaca jadwal dari kalimat biasa, misalnya "rapat besok jam 10" atau "buang sampah setiap senin".
use crate::clock::{DAY, date, day_of, days, weekday};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Repeat {
    Daily,
    /// Bit 0 = Minggu.
    Weekly(u8),
    Monthly(u8),
}

impl Repeat {
    pub fn text(self) -> String {
        match self {
            Repeat::Daily => "setiap hari".into(),
            Repeat::Weekly(0b0111110) => "setiap hari kerja".into(),
            Repeat::Weekly(set) => {
                let names: Vec<_> = (0..7).filter(|i| set >> i & 1 == 1).map(|i| crate::clock::DAYS[i]).collect();
                format!("setiap {}", names.join(", "))
            }
            Repeat::Monthly(d) => format!("setiap tanggal {d}"),
        }
    }
    /// Kejadian pertama sesudah `after`, pada jam yang sama dengan `when`.
    pub fn next(self, when: i64, after: i64) -> i64 {
        let time = when.rem_euclid(DAY);
        let mut d = day_of(after);
        loop {
            if self.on(d) && d * DAY + time > after {
                return d * DAY + time;
            }
            d += 1;
        }
    }
    fn on(self, d: i64) -> bool {
        match self {
            Repeat::Daily => true,
            Repeat::Weekly(set) => set >> weekday(d) & 1 == 1,
            Repeat::Monthly(n) => {
                let (y, m, today) = date(d);
                // Bulan yang lebih pendek memakai hari terakhirnya.
                today == (n as i64).min(month_length(y, m))
            }
        }
    }
}

fn month_length(y: i64, m: i64) -> i64 {
    if m == 12 { 31 } else { days(y, m + 1, 1) - days(y, m, 1) }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Quick {
    pub title: String,
    pub when: Option<i64>,
    pub all_day: bool,
    pub repeat: Option<Repeat>,
}

const SHORT: [&[&str]; 7] = [&["minggu", "ahad"], &["senin"], &["selasa"], &["rabu"], &["kamis"], &["jumat", "jum'at"], &["sabtu"]];
const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "mei", "jun", "jul", "ag", "sep", "okt", "nov", "des"];

fn month(w: &str) -> Option<i64> {
    let full = crate::clock::MONTHS.iter().position(|m| m.eq_ignore_ascii_case(w));
    let short = || MONTHS.iter().position(|m| w == *m || *m == "ag" && ["agu", "agt", "ags"].contains(&w));
    full.or_else(short).map(|i| i as i64 + 1)
}

/// "10", "10.30", "07:15" menjadi detik dalam sehari.
fn time(w: &str) -> Option<i64> {
    let (h, m) = w.split_once(['.', ':']).unwrap_or((w, "0"));
    if h.is_empty() || h.len() > 2 || m.is_empty() || m.len() > 2 || !w.bytes().all(|b| b.is_ascii_digit() || b == b'.' || b == b':') {
        return None;
    }
    let (h, m): (i64, i64) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 3600 + m * 60)
}

pub fn read(text: &str, now: i64) -> Quick {
    let words: Vec<&str> = text.split_whitespace().collect();
    let low: Vec<String> = words.iter().map(|w| w.to_lowercase().trim_matches([',', '.', ';']).to_owned()).collect();
    let get = |i: usize| low.get(i).map_or("", String::as_str);
    let today = day_of(now);
    let (mut used, mut day, mut clock, mut exact, mut repeat) = (vec![false; words.len()], None, None, None, None);
    let mut i = 0;
    while i < words.len() {
        let w = get(i);
        // Banyaknya kata yang terpakai mulai dari sini.
        let n = match w {
            "besok" if day.is_none() => {
                day = Some(today + 1);
                1
            }
            "lusa" if day.is_none() => {
                day = Some(today + 2);
                1
            }
            "hari" if get(i + 1) == "ini" && day.is_none() => {
                day = Some(today);
                2
            }
            "nanti" | "malam" | "pagi" | "siang" | "sore" if get(i + 1) == "ini" && w != "nanti" && day.is_none() => {
                day = Some(today);
                clock = clock.or(Some(3600 * match w { "pagi" => 8, "siang" => 12, "sore" => 16, _ => 19 }));
                2
            }
            "minggu" if get(i + 1) == "depan" && day.is_none() => {
                day = Some(today + 7);
                2
            }
            "setiap" | "tiap" if repeat.is_none() => every(&low, i, &mut repeat),
            "jam" | "pukul" if clock.is_none() && time(get(i + 1)).is_some() => {
                let t = time(get(i + 1)).unwrap_or_default();
                let (part, n) = match get(i + 2) {
                    p @ ("pagi" | "siang" | "sore" | "petang" | "malam") => (p, 3),
                    _ => ("", 2),
                };
                clock = Some(half(t, part));
                n
            }
            "tanggal" | "tgl" if day.is_none() => match get(i + 1).parse::<i64>() {
                Ok(d @ 1..=31) => match dated(d, get(i + 2), get(i + 3), today) {
                    Some((at, n)) => {
                        day = Some(at);
                        n + 2
                    }
                    None => {
                        day = Some(Repeat::Monthly(d as u8).next(0, today * DAY - 1) / DAY);
                        2
                    }
                },
                _ => 0,
            },
            _ => {
                if let Ok(count @ 1..=1000) = w.parse::<i64>() {
                    let unit = match get(i + 1) {
                        "menit" | "mnt" => 60,
                        "jam" => 3600,
                        "hari" => DAY,
                        "minggu" => 7 * DAY,
                        _ => 0,
                    };
                    if unit > 0 && get(i + 2) == "lagi" && exact.is_none() && day.is_none() {
                        if unit >= DAY { day = Some(today + count * unit / DAY) } else { exact = Some(now + count * unit) }
                        3
                    } else if let (true, Some((at, n))) = (day.is_none(), dated(count, get(i + 1), get(i + 2), today)) {
                        day = Some(at);
                        n + 1
                    } else {
                        0
                    }
                } else if day.is_none() && repeat.is_none()
                    && let Some(d) = weekday_of(w)
                {
                    // "minggu" saja terlalu sering berarti "pekan", jadi butuh kata "hari" atau "depan" di dekatnya.
                    let marked = i > 0 && get(i - 1) == "hari";
                    if w == "minggu" && !marked {
                        0
                    } else {
                        let ahead = (d as i64 - weekday(today) as i64).rem_euclid(7);
                        let next = get(i + 1) == "depan";
                        day = Some(today + if ahead == 0 { 7 } else { ahead });
                        if marked {
                            used[i - 1] = true;
                        }
                        1 + usize::from(next)
                    }
                } else if w.contains([':', '.']) && clock.is_none() && time(w).is_some() {
                    clock = time(w);
                    1
                } else {
                    0
                }
            }
        };
        used[i..i + n].fill(true);
        i += n.max(1);
    }

    // Kata penghubung yang ditinggalkan jadwalnya ikut dibuang, misalnya "pada" dalam "rapat pada besok".
    for i in 0..words.len() {
        if !used[i] && ["pada", "di", "untuk"].contains(&get(i)) && used.get(i + 1) == Some(&true) {
            used[i] = true;
        }
    }
    let title: Vec<&str> = words.iter().zip(&used).filter(|(_, u)| !**u).map(|(w, _)| *w).collect();
    let mut title = title.join(" ").trim_matches([' ', ',', '-']).to_owned();
    if title.is_empty() {
        title = text.trim().to_owned();
    }

    let (when, all_day) = match (exact, day, clock) {
        (Some(t), ..) => (Some(t), false),
        (_, Some(d), Some(t)) => (Some(d * DAY + t), false),
        // Jam yang sudah lewat hari ini berarti besok.
        (_, None, Some(t)) if repeat.is_none() => (Some(today * DAY + t + if today * DAY + t <= now { DAY } else { 0 }), false),
        (_, Some(d), None) => (Some(d * DAY), true),
        _ => (None, false),
    };
    let (when, all_day) = match repeat {
        Some(r) => (Some(r.next(clock.unwrap_or(0), if clock.is_some() { now } else { today * DAY - 1 })), clock.is_none()),
        None => (when, all_day),
    };
    Quick { title, when, all_day, repeat }
}

fn weekday_of(w: &str) -> Option<usize> {
    SHORT.iter().position(|names| names.contains(&w))
}

/// "jam 7 malam" berarti 19.00, sedangkan "jam 12 malam" berarti 00.00.
fn half(t: i64, part: &str) -> i64 {
    let h = t / 3600;
    match part {
        "malam" if h == 12 => t - 12 * 3600,
        "siang" if (1..=5).contains(&h) => t + 12 * 3600,
        "sore" | "petang" | "malam" if (1..12).contains(&h) => t + 12 * 3600,
        _ => t,
    }
}

/// Tanggal "28 des" atau "28 desember 2027", beserta banyaknya kata sesudah tanggalnya.
fn dated(d: i64, name: &str, year: &str, today: i64) -> Option<(i64, usize)> {
    let m = month(name)?;
    let (now, ..) = date(today);
    let given = year.parse::<i64>().ok().filter(|y| (2000..2200).contains(y));
    let y = given.unwrap_or(now);
    if d < 1 || d > month_length(y, m) {
        return None;
    }
    let at = days(y, m, d);
    Some((if given.is_none() && at < today { days(y + 1, m, d.min(month_length(y + 1, m))) } else { at }, 1 + usize::from(given.is_some())))
}

/// "setiap hari", "setiap senin dan kamis", "setiap tanggal 5". Mengembalikan banyaknya kata yang terpakai.
fn every(low: &[String], i: usize, repeat: &mut Option<Repeat>) -> usize {
    let get = |k: usize| low.get(i + k).map_or("", String::as_str);
    match (get(1), get(2)) {
        ("hari", "kerja") => {
            *repeat = Some(Repeat::Weekly(0b0111110));
            return 3;
        }
        ("tanggal" | "tgl", d) => {
            if let Ok(d @ 1..=31) = d.parse::<u8>() {
                *repeat = Some(Repeat::Monthly(d));
                return 3;
            }
        }
        _ => {}
    }
    let (mut k, mut set, mut end) = (1 + usize::from(get(1) == "hari" && weekday_of(get(2)).is_some()), 0u8, 0);
    while let Some(d) = weekday_of(get(k)) {
        set |= 1 << d;
        end = k + 1;
        k += 1 + usize::from(["dan", "&"].contains(&get(k + 1)) && weekday_of(get(k + 2)).is_some());
    }
    if set != 0 {
        *repeat = Some(Repeat::Weekly(set));
        return end;
    }
    if ["hari", "pagi", "malam"].contains(&get(1)) {
        *repeat = Some(Repeat::Daily);
        return 1 + usize::from(get(1) == "hari");
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::{hm, long_date};

    /// Jumat, 1 Januari 2027, 14.00.
    fn now() -> i64 {
        days(2027, 1, 1) * DAY + 14 * 3600
    }
    fn check(text: &str, title: &str, when: &str) {
        let q = read(text, now());
        let got = q.when.map_or("-".into(), |t| if q.all_day { long_date(t) } else { format!("{} {}", long_date(t), hm(t)) });
        assert_eq!((q.title.as_str(), got.as_str()), (title, when), "{text}");
    }

    #[test]
    fn jadwal_sekali() {
        check("rapat besok jam 10", "rapat", "Sabtu, 2 Januari 2027 10.00");
        check("Rapat tim jam 7 malam", "Rapat tim", "Jumat, 1 Januari 2027 19.00");
        check("sarapan jam 7", "sarapan", "Sabtu, 2 Januari 2027 07.00");
        check("bayar pajak 28 des", "bayar pajak", "Selasa, 28 Desember 2027");
        check("perpanjang SIM tanggal 5 maret 2028", "perpanjang SIM", "Minggu, 5 Maret 2028");
        check("angkat jemuran 10 menit lagi", "angkat jemuran", "Jumat, 1 Januari 2027 14.10");
        check("telepon ibu lusa pukul 09.30", "telepon ibu", "Minggu, 3 Januari 2027 09.30");
        check("futsal hari minggu jam 4 sore", "futsal", "Minggu, 3 Januari 2027 16.00");
        check("servis motor senin depan", "servis motor", "Senin, 4 Januari 2027");
        check("nonton malam ini", "nonton", "Jumat, 1 Januari 2027 19.00");
    }

    #[test]
    fn angka_biasa_bukan_jadwal() {
        check("beli 2 susu", "beli 2 susu", "-");
        check("baca 10 halaman", "baca 10 halaman", "-");
        check("rencana minggu", "rencana minggu", "-");
        check("besok", "besok", "Sabtu, 2 Januari 2027");
        check("rapat 31 feb", "rapat 31 feb", "-");
    }

    #[test]
    fn berulang() {
        let q = read("buang sampah setiap senin dan kamis jam 6", now());
        assert_eq!((q.title.as_str(), q.repeat), ("buang sampah", Some(Repeat::Weekly(0b0010010))));
        assert_eq!(long_date(q.when.unwrap()), "Senin, 4 Januari 2027");
        let next = q.repeat.unwrap().next(q.when.unwrap(), q.when.unwrap());
        assert_eq!((long_date(next), hm(next)), ("Kamis, 7 Januari 2027".into(), "06.00".into()));

        let q = read("minum obat setiap hari jam 21.00", now());
        assert_eq!((q.title.as_str(), q.repeat, hm(q.when.unwrap())), ("minum obat", Some(Repeat::Daily), "21.00".into()));
        let q = read("bayar kos setiap tanggal 31", now());
        let after = days(2027, 2, 1) * DAY;
        assert_eq!(long_date(q.repeat.unwrap().next(0, after)), "Minggu, 28 Februari 2027");
        assert_eq!(read("lapor setiap hari kerja", now()).repeat.unwrap().text(), "setiap hari kerja");
    }
}
