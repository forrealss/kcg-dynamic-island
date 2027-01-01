//! Penulisan tanggal, jam, dan angka menurut bahasa tampilan. Namanya sama dengan yang dipakai versi C#.
use crate::{
    clock::{DAY, date, day_of, raw_hm, weekday},
    lang::{self, t},
};
use std::sync::OnceLock;

/// Nama-nama satu bahasa, dipisah koma; `days` mulai Minggu.
struct Names {
    code: &'static str,
    days: &'static str,
    short_days: &'static str,
    months: &'static str,
    /// Bentuk nama bulan setelah tanggal, bila berbeda.
    of_months: &'static str,
    short_months: &'static str,
    half: [&'static str; 2],
}

const NAMES: [Names; 5] = [
    Names {
        code: "id",
        days: "Minggu,Senin,Selasa,Rabu,Kamis,Jumat,Sabtu",
        short_days: "Min,Sen,Sel,Rab,Kam,Jum,Sab",
        months: "Januari,Februari,Maret,April,Mei,Juni,Juli,Agustus,September,Oktober,November,Desember",
        of_months: "",
        short_months: "Jan,Feb,Mar,Apr,Mei,Jun,Jul,Agu,Sep,Okt,Nov,Des",
        half: ["AM", "PM"],
    },
    Names {
        code: "en",
        days: "Sunday,Monday,Tuesday,Wednesday,Thursday,Friday,Saturday",
        short_days: "Sun,Mon,Tue,Wed,Thu,Fri,Sat",
        months: "January,February,March,April,May,June,July,August,September,October,November,December",
        of_months: "",
        short_months: "Jan,Feb,Mar,Apr,May,Jun,Jul,Aug,Sep,Oct,Nov,Dec",
        half: ["AM", "PM"],
    },
    Names {
        code: "ms",
        days: "Ahad,Isnin,Selasa,Rabu,Khamis,Jumaat,Sabtu",
        short_days: "Ahd,Isn,Sel,Rab,Kha,Jum,Sab",
        months: "Januari,Februari,Mac,April,Mei,Jun,Julai,Ogos,September,Oktober,November,Disember",
        of_months: "",
        short_months: "Jan,Feb,Mac,Apr,Mei,Jun,Jul,Ogo,Sep,Okt,Nov,Dis",
        half: ["PG", "PTG"],
    },
    Names {
        code: "ru",
        days: "воскресенье,понедельник,вторник,среда,четверг,пятница,суббота",
        short_days: "вс,пн,вт,ср,чт,пт,сб",
        months: "январь,февраль,март,апрель,май,июнь,июль,август,сентябрь,октябрь,ноябрь,декабрь",
        of_months: "января,февраля,марта,апреля,мая,июня,июля,августа,сентября,октября,ноября,декабря",
        short_months: "янв.,февр.,мар.,апр.,мая,июн.,июл.,авг.,сент.,окт.,нояб.,дек.",
        half: ["AM", "PM"],
    },
    Names {
        code: "es",
        days: "domingo,lunes,martes,miércoles,jueves,viernes,sábado",
        short_days: "dom,lun,mar,mié,jue,vie,sáb",
        months: "enero,febrero,marzo,abril,mayo,junio,julio,agosto,septiembre,octubre,noviembre,diciembre",
        of_months: "",
        short_months: "ene,feb,mar,abr,may,jun,jul,ago,sept,oct,nov,dic",
        half: ["a. m.", "p. m."],
    },
];

fn names() -> &'static Names {
    let code = lang::code();
    NAMES.iter().find(|n| n.code == code).unwrap_or(&NAMES[0])
}
fn pick(list: &'static str, i: usize) -> &'static str {
    list.split(',').nth(i).unwrap_or_default()
}

/// Kebiasaan menulis tanggal dan angka.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Habits {
    /// 12/25 berarti 25 Desember.
    pub month_first: bool,
    /// "24 December", bukan "December 24".
    pub day_first: bool,
    pub group: char,
    pub decimal: char,
    /// Simbol mata uang ditulis di belakang angkanya.
    pub symbol_last: bool,
}

impl Habits {
    /// Kebiasaan bawaan sebuah bahasa.
    pub fn of(code: &str) -> Habits {
        match code {
            "en" => Habits { month_first: true, day_first: false, group: ',', decimal: '.', symbol_last: false },
            "ms" => Habits { month_first: false, day_first: true, group: ',', decimal: '.', symbol_last: false },
            "ru" => Habits { month_first: false, day_first: true, group: '\u{A0}', decimal: ',', symbol_last: true },
            "es" => Habits { month_first: false, day_first: true, group: '.', decimal: ',', symbol_last: true },
            _ => Habits { month_first: false, day_first: true, group: '.', decimal: ',', symbol_last: false },
        }
    }
}

/// Format wilayah Windows, beserta kode bahasanya.
fn region() -> &'static (String, Habits) {
    static REGION: OnceLock<(String, Habits)> = OnceLock::new();
    REGION.get_or_init(|| {
        use windows::Win32::Globalization::*;
        let read = |what: u32| {
            let mut text = [0u16; 85];
            let n = unsafe { GetLocaleInfoEx(None, what, Some(&mut text)) };
            String::from_utf16_lossy(&text[..(n.max(1) - 1) as usize])
        };
        let first = |what: u32, other: char| read(what).chars().next().unwrap_or(other);
        let habits = Habits {
            month_first: read(LOCALE_SSHORTDATE).starts_with('M'),
            day_first: read(LOCALE_SMONTHDAY).starts_with('d'),
            group: first(LOCALE_STHOUSAND, '.'),
            decimal: first(LOCALE_SDECIMAL, ','),
            symbol_last: matches!(read(LOCALE_ICURRENCY).as_str(), "1" | "3"),
        };
        (read(LOCALE_SISO639LANGNAME), habits)
    })
}

/// Kebiasaan yang berlaku: pilihan pengguna di Windows bila bahasanya sama, selain itu bawaan bahasanya.
pub fn habits() -> Habits {
    let code = lang::code();
    if !cfg!(test) && region().0 == code { region().1 } else { Habits::of(code) }
}

/// Tanggal menurut pola seperti "dddd, d MMMM"; `t` jam setempat.
fn written(t: i64, pattern: &str) -> String {
    let (n, d) = (names(), day_of(t));
    let (y, m, day) = date(d);
    let month = m as usize - 1;
    let after = !n.of_months.is_empty() && pattern.replace("ddd", "").contains('d');
    let all: Vec<char> = pattern.chars().collect();
    let (mut out, mut i) = (String::new(), 0);
    while i < all.len() {
        let c = all[i];
        if c == '\'' {
            let end = all[i + 1..].iter().position(|x| *x == '\'').map_or(all.len(), |e| i + 1 + e);
            out.extend(&all[i + 1..end]);
            i = end + 1;
            continue;
        }
        let run = all[i..].iter().take_while(|x| **x == c).count();
        match (c, run) {
            ('d', 1) => out.push_str(&day.to_string()),
            ('d', 2) => out.push_str(&format!("{day:02}")),
            ('d', 3) => out.push_str(pick(n.short_days, weekday(d))),
            ('d', _) => out.push_str(pick(n.days, weekday(d))),
            ('M', 1) => out.push_str(&m.to_string()),
            ('M', 2) => out.push_str(&format!("{m:02}")),
            ('M', 3) => out.push_str(pick(n.short_months, month)),
            ('M', _) => out.push_str(pick(if after { n.of_months } else { n.months }, month)),
            ('y', _) => out.push_str(&format!("{y:04}")),
            _ => out.extend(std::iter::repeat_n(c, run)),
        }
        i += run;
    }
    out
}

/// Tanggal menurut urutan bahasanya; pola Indonesia menjadi kunci terjemahan, misalnya "dddd, d MMMM" menjadi "dddd, MMMM d".
pub fn day_text(at: i64, pattern: &str) -> String {
    let own = lang::code() == "en" && habits().day_first;
    written(at, &if own { pattern.to_owned() } else { t(pattern) })
}
/// Tanggal dengan pola yang sama di semua bahasa.
pub fn plain_day(at: i64, pattern: &str) -> String {
    written(at, pattern)
}
/// Nama hari untuk kolom sempit.
pub fn short_day(at: i64) -> String {
    pick(names().short_days, weekday(day_of(at))).chars().take(3).collect()
}
/// Nama hari menurut nomornya; 0 Minggu.
pub fn day_name(day: usize) -> &'static str {
    pick(names().days, day % 7)
}

pub fn capital(text: &str) -> String {
    let mut all = text.chars();
    all.next().map_or(String::new(), |c| c.to_uppercase().collect::<String>() + all.as_str())
}
/// Untuk di tengah kalimat, dengan huruf pertama kecil; singkatan seperti "AC" dibiarkan.
pub fn inline(text: &str) -> String {
    let mut all = text.chars();
    match (all.next(), all.clone().next()) {
        (Some(a), Some(b)) if !b.is_uppercase() => a.to_lowercase().collect::<String>() + all.as_str(),
        _ => text.to_owned(),
    }
}

/// Jam menurut pilihan pengguna: "14.05", "14:05", atau "2:05 PM".
pub fn clock(at: i64) -> String {
    let (time, half) = big_clock(at);
    if half.is_empty() { time } else { format!("{time} {half}") }
}
/// Jam tanpa AM/PM untuk angka besar, dan keterangannya.
pub fn big_clock(at: i64) -> (String, String) {
    let text = raw_hm(at);
    let (time, half) = text.split_once(' ').unwrap_or((&text, ""));
    let time = if lang::code() == "id" { time.to_owned() } else { time.replacen('.', ":", 1) };
    (time, if half.is_empty() { String::new() } else { names().half[usize::from(half == "PM")].into() })
}
/// Jam yang bisa diketik ulang dan selalu bisa dibaca kembali, apa pun formatnya.
pub fn typed_clock(at: i64) -> String {
    let (s, dot) = (at.rem_euclid(DAY), if lang::code() == "id" { '.' } else { ':' });
    format!("{:02}{dot}{:02}", s / 3600, s / 60 % 60)
}

/// "1 jam 12 menit", "8 menit"; dibulatkan ke atas.
pub fn left(seconds: i64) -> String {
    let m = (seconds.max(0) + 59) / 60;
    match (m / 60, m % 60) {
        (0, m) => lang::f("{0} menit", &[&m]),
        (h, 0) => lang::f("{0} jam", &[&h]),
        (h, m) => lang::f("{0} jam {1} menit", &[&h, &m]),
    }
}

/// Angka bulat dengan pemisah ribuan.
pub fn grouped(n: i64, mark: char) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::from(if n < 0 { "-" } else { "" });
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(mark);
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::days;

    #[test]
    fn tanggal_dalam_lima_bahasa() {
        let at = days(2026, 12, 24) * DAY + 14 * 3600 + 300;
        for (code, long, short, month, near, time) in [
            ("id", "Kamis, 24 Desember", "24 Des", "Desember 2026", "Kam, 24 Des", "14.05"),
            ("en", "Thursday, December 24", "Dec 24", "December 2026", "Thu, Dec 24", "14:05"),
            ("ms", "Khamis, 24 Disember", "24 Dis", "Disember 2026", "Kha, 24 Dis", "14:05"),
            ("ru", "четверг, 24 декабря", "24 дек.", "декабрь 2026", "чт, 24 дек.", "14:05"),
            ("es", "jueves, 24 de diciembre", "24 dic", "diciembre de 2026", "jue, 24 dic", "14:05"),
        ] {
            let _bahasa = lang::only(code);
            let got = [day_text(at, "dddd, d MMMM"), day_text(at, "d MMM"), day_text(at, "MMMM yyyy"), day_text(at, "ddd, d MMM"), clock(at)];
            assert_eq!(got, [long, short, month, near, time], "{code}");
        }
    }

    #[test]
    fn teks_dan_angka() {
        let _bahasa = lang::only("id");
        assert_eq!((inline("Hari ini"), inline("AC"), capital("besok")), ("hari ini".into(), "AC".into(), "Besok".into()));
        assert_eq!((grouped(-1_250_500, '.'), grouped(999, '.')), ("-1.250.500".into(), "999".into()));
        assert_eq!((typed_clock(9 * 3600), left(4321), short_day(0)), ("09.00".into(), "1 jam 13 menit".into(), "Kam".into()));
    }
}
