//! Membaca acara dari berkas iCalendar, termasuk acara berulang dan zona waktu.
use super::{
    repeat::month_length,
    zones::{self, Change, Zone},
};
use crate::{
    clock::{DAY, date, day_of, days, weekday},
    lang::t,
};
use std::collections::HashMap;

/// Satu acara dalam jam setempat, detik sejak 1970.
#[derive(Clone, PartialEq, Debug)]
pub struct Event {
    pub title: String,
    pub start: i64,
    /// Tidak termasuk; acara seharian tanggal 5 berakhir tanggal 6 pukul 00.00.
    pub end: i64,
    pub all_day: bool,
    /// Nomor kalendernya.
    pub source: String,
    pub place: String,
    pub link: String,
}

impl Event {
    /// `day` hari sejak 1970.
    pub fn on(&self, day: i64) -> bool {
        self.start < (day + 1) * DAY && (self.end > day * DAY || self.start >= day * DAY)
    }
}

pub fn looks_valid(text: &str) -> bool {
    let start = text.trim_start_matches(['\u{FEFF}', ' ', '\r', '\n']);
    start.get(..15).is_some_and(|s| s.eq_ignore_ascii_case("BEGIN:VCALENDAR"))
}

/// Nama yang diberikan pembuat kalendernya.
pub fn name(text: &str) -> Option<String> {
    let line = text.lines().take(60).find(|l| l.get(..12).is_some_and(|s| s.eq_ignore_ascii_case("X-WR-CALNAME")))?;
    Some(line.split_once(':')?.1.trim().replace("\\,", ",")).filter(|n| !n.is_empty())
}

/// 42 hari yang mencakup bulan ini, dimulai dari hari pertama pekan pilihan (0 Minggu).
pub fn month_days(day: i64, first: usize) -> [i64; 42] {
    let (y, m, _) = date(day);
    let start = week_start(days(y, m, 1), first);
    std::array::from_fn(|i| start + i as i64)
}
pub fn week_start(day: i64, first: usize) -> i64 {
    day - (weekday(day) + 7 - first) as i64 % 7
}

// ---------------------------------------------------------------- waktu

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Date,
    /// Jam dinding tanpa zona: sama di mana pun dibuka.
    Floating,
    Zone(Zone),
}

/// Jam dinding di zonanya, detik sejak 1970.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Stamp {
    at: i64,
    kind: Kind,
}

impl Stamp {
    fn utc(self) -> i64 {
        match self.kind {
            Kind::Zone(z) => z.to_utc(self.at),
            _ => self.at,
        }
    }
    /// Jam di komputer ini.
    fn here(self) -> i64 {
        match self.kind {
            Kind::Zone(z) => zones::local(z.to_utc(self.at)),
            _ => self.at,
        }
    }
    /// Waktu yang sama, ditulis sebagai jam dinding di zona lain.
    fn in_zone(self, kind: Kind) -> i64 {
        match (self.kind, kind) {
            (Kind::Zone(_), Kind::Zone(to)) => {
                let utc = self.utc();
                utc + to.offset(utc)
            }
            _ => self.at,
        }
    }
}

/// "20261224T030000Z", "20261224T100000", atau "20261224".
fn stamp(value: &str, zone: Option<Zone>) -> Option<Stamp> {
    let n = |a: usize, b: usize| value.get(a..b)?.parse::<i64>().ok();
    let (y, m, d) = (n(0, 4)?, n(4, 6)?, n(6, 8)?);
    if !(1..=12).contains(&m) || !(1..=month_length(y, m)).contains(&d) {
        return None;
    }
    let day = days(y, m, d) * DAY;
    if value.len() < 15 {
        return Some(Stamp { at: day, kind: Kind::Date });
    }
    let at = day + n(9, 11)? * 3600 + n(11, 13)? * 60 + n(13, 15)?;
    let kind = if value.ends_with(['Z', 'z']) { Kind::Zone(Zone::UTC) } else { zone.map_or(Kind::Floating, Kind::Zone) };
    Some(Stamp { at, kind })
}

/// "P1DT2H30M", "PT45M", "P2W" sebagai detik.
fn duration(value: &str) -> Option<i64> {
    let (sign, rest) = if let Some(r) = value.strip_prefix('-') { (-1, r) } else { (1, value.trim_start_matches('+')) };
    let (mut total, mut n) = (0, String::new());
    for c in rest.strip_prefix(['P', 'p'])?.chars() {
        if c.is_ascii_digit() {
            n.push(c);
            continue;
        }
        let unit = match c.to_ascii_uppercase() {
            'T' => continue,
            'W' => 7 * DAY,
            'D' => DAY,
            'H' => 3600,
            'M' => 60,
            'S' => 1,
            _ => return None,
        };
        total = std::mem::take(&mut n).parse::<i64>().ok()?.checked_mul(unit)?.checked_add(total)?;
    }
    // Seabad sudah lebih dari cukup untuk satu acara.
    Some(sign * total.min(36_525 * DAY))
}

// ---------------------------------------------------------------- pengulangan

#[derive(Clone, Copy, PartialEq, Debug)]
enum Often {
    Second,
    Minute,
    Hour,
    Day,
    Week,
    Month,
    Year,
}

#[derive(Clone, Debug)]
struct Rule {
    often: Often,
    interval: i64,
    count: Option<usize>,
    until: Option<Stamp>,
    /// Urutan dan harinya: -1 Jumat berarti Jumat terakhir, 0 berarti setiap.
    week_days: Vec<(i64, usize)>,
    week_start: usize,
    seconds: Vec<i64>,
    minutes: Vec<i64>,
    hours: Vec<i64>,
    month_days: Vec<i64>,
    year_days: Vec<i64>,
    weeks: Vec<i64>,
    months: Vec<i64>,
    places: Vec<i64>,
}

fn day_code(s: &str) -> Option<usize> {
    ["SU", "MO", "TU", "WE", "TH", "FR", "SA"].iter().position(|d| d.eq_ignore_ascii_case(s))
}

impl Rule {
    fn parse(value: &str) -> Option<Rule> {
        let mut r = Rule {
            often: Often::Day,
            interval: 1,
            count: None,
            until: None,
            week_days: vec![],
            week_start: 1,
            seconds: vec![],
            minutes: vec![],
            hours: vec![],
            month_days: vec![],
            year_days: vec![],
            weeks: vec![],
            months: vec![],
            places: vec![],
        };
        let mut known = false;
        for (key, v) in value.split(';').filter_map(|p| p.split_once('=')) {
            // Nomor hari dalam setahun adalah yang terbesar; selebihnya tidak masuk akal.
            let sane = |n: &i64| (-366..=366).contains(n);
            let numbers = || v.split(',').filter_map(|n| n.trim().parse::<i64>().ok()).filter(sane).collect::<Vec<_>>();
            match key.trim().to_ascii_uppercase().as_str() {
                "FREQ" => {
                    known = true;
                    r.often = match v.trim().to_ascii_uppercase().as_str() {
                        "SECONDLY" => Often::Second,
                        "MINUTELY" => Often::Minute,
                        "HOURLY" => Often::Hour,
                        "DAILY" => Often::Day,
                        "WEEKLY" => Often::Week,
                        "MONTHLY" => Often::Month,
                        "YEARLY" => Often::Year,
                        _ => return None,
                    }
                }
                "INTERVAL" => r.interval = v.trim().parse().unwrap_or(1).clamp(1, 100_000),
                "COUNT" => r.count = v.trim().parse().ok(),
                "UNTIL" => r.until = stamp(v.trim(), None),
                "WKST" => r.week_start = day_code(v.trim()).unwrap_or(1),
                "BYDAY" => {
                    r.week_days = v
                        .split(',')
                        .filter_map(|d| {
                            let d = d.trim();
                            let at = d.len().checked_sub(2)?;
                            let n = d.get(..at)?;
                            Some((if n.is_empty() { 0 } else { n.parse().ok().filter(sane)? }, day_code(d.get(at..)?)?))
                        })
                        .collect()
                }
                "BYSECOND" => r.seconds = numbers(),
                "BYMINUTE" => r.minutes = numbers(),
                "BYHOUR" => r.hours = numbers(),
                "BYMONTHDAY" => r.month_days = numbers(),
                "BYYEARDAY" => r.year_days = numbers(),
                "BYWEEKNO" => r.weeks = numbers(),
                "BYMONTH" => r.months = numbers(),
                "BYSETPOS" => r.places = numbers(),
                _ => {}
            }
        }
        known.then_some(r)
    }

    fn on_week_day(&self, d: i64) -> bool {
        self.week_days.is_empty() || self.week_days.iter().any(|w| w.1 == weekday(d))
    }
    fn in_month(&self, d: i64) -> bool {
        self.months.is_empty() || self.months.contains(&date(d).1)
    }
    fn on_month_day(&self, d: i64) -> bool {
        let (y, m, n) = date(d);
        self.month_days.is_empty() || self.month_days.iter().any(|x| if *x > 0 { *x == n } else { month_length(y, m) + x + 1 == n })
    }
    fn on_year_day(&self, d: i64) -> bool {
        let y = date(d).0;
        let (n, all) = (d - days(y, 1, 1) + 1, days(y + 1, 1, 1) - days(y, 1, 1));
        self.year_days.is_empty() || self.year_days.iter().any(|x| if *x > 0 { *x == n } else { all + x + 1 == n })
    }
    /// Hari-hari yang disebut BYDAY di dalam rentang ini, urutannya dihitung dari rentangnya.
    fn nth_days(&self, from: i64, to: i64, out: &mut Vec<i64>) {
        for (n, w) in &self.week_days {
            let first = from + (*w as i64 - weekday(from) as i64).rem_euclid(7);
            let last = to - 1 - (weekday(to - 1) as i64 - *w as i64).rem_euclid(7);
            match n {
                0 => out.extend((first..to).step_by(7)),
                n if *n > 0 => out.extend(Some(first + (n - 1) * 7).filter(|d| *d < to)),
                n => out.extend(Some(last + (n + 1) * 7).filter(|d| *d >= from)),
            }
        }
    }
    fn days_in_month(&self, y: i64, m: i64, usual: i64, out: &mut Vec<i64>) {
        let (from, all) = (days(y, m, 1), month_length(y, m));
        if !self.month_days.is_empty() {
            out.extend((from..from + all).filter(|d| self.on_month_day(*d) && self.on_week_day(*d)));
        } else if !self.week_days.is_empty() {
            self.nth_days(from, from + all, out);
        } else if usual <= all {
            out.push(from + usual - 1);
        }
    }
    /// Hari pertama pekan nomor 1, yaitu pekan pertama yang punya sedikitnya empat hari di tahun itu.
    fn first_week(&self, y: i64) -> i64 {
        let start = week_start(days(y, 1, 1), self.week_start);
        if days(y, 1, 1) - start <= 3 { start } else { start + 7 }
    }

    /// Hari-hari pada putaran ke-`k`, dan hari pertama putaran itu.
    fn period(&self, first: i64, k: i64) -> (i64, Vec<i64>) {
        let (y0, m0, d0) = date(first);
        let mut out = vec![];
        let start = match self.often {
            Often::Year => {
                let y = y0 + k * self.interval;
                let (start, end) = (days(y, 1, 1), days(y + 1, 1, 1));
                if !self.weeks.is_empty() {
                    let (one, next) = (self.first_week(y), self.first_week(y + 1));
                    for w in &self.weeks {
                        let week = if *w > 0 { one + (w - 1) * 7 } else { next + w * 7 };
                        let wanted = |d: i64| if self.week_days.is_empty() { weekday(d) == weekday(first) } else { self.on_week_day(d) };
                        out.extend((week..week + 7).filter(|d| (one..next).contains(d) && wanted(*d) && self.in_month(*d)));
                    }
                } else if !self.year_days.is_empty() {
                    out.extend((start..end).filter(|d| self.on_year_day(*d) && self.in_month(*d) && self.on_month_day(*d) && self.on_week_day(*d)));
                } else if self.months.is_empty() && self.month_days.is_empty() && !self.week_days.is_empty() {
                    self.nth_days(start, end, &mut out);
                } else {
                    let all: Vec<i64> = if !self.months.is_empty() { self.months.clone() } else if self.month_days.is_empty() { vec![m0] } else { (1..=12).collect() };
                    for m in all.into_iter().filter(|m| (1..=12).contains(m)) {
                        self.days_in_month(y, m, d0, &mut out);
                    }
                }
                start
            }
            Often::Month => {
                let n = y0 * 12 + m0 - 1 + k * self.interval;
                let (y, m) = (n.div_euclid(12), n.rem_euclid(12) + 1);
                let start = days(y, m, 1);
                if self.in_month(start) {
                    self.days_in_month(y, m, d0, &mut out);
                }
                start
            }
            Often::Week => {
                let start = week_start(first, self.week_start) + k * self.interval * 7;
                let wanted = |d: i64| if self.week_days.is_empty() { weekday(d) == weekday(first) } else { self.on_week_day(d) };
                out.extend((start..start + 7).filter(|d| wanted(*d) && self.in_month(*d)));
                start
            }
            _ => {
                let day = first + k * self.interval;
                out.extend(Some(day).filter(|d| self.in_month(*d) && self.on_year_day(*d) && self.on_month_day(*d) && self.on_week_day(*d)));
                day
            }
        };
        out.sort_unstable();
        out.dedup();
        (start, out)
    }

    /// Semua kejadian sebelum `to` yang tidak lebih awal dari `from`, sebagai jam dinding di zona acaranya.
    fn expand(&self, first: Stamp, from: i64, to: i64) -> Vec<i64> {
        const MOST: i64 = 200_000;
        let (day0, time0) = (day_of(first.at), first.at.rem_euclid(DAY));
        let until = self.until.map(|u| if u.kind == Kind::Date && first.kind != Kind::Date { u.at + DAY - 1 } else { u.in_zone(first.kind) });
        let or = |list: &[i64], usual: i64| if list.is_empty() { vec![usual] } else { list.to_vec() };
        let (mut out, mut seen) = (vec![], 0usize);
        // Mengembalikan salah bila pengulangannya sudah berakhir.
        let mut add = |at: i64| {
            if at < first.at {
                return true;
            }
            if until.is_some_and(|u| at > u) || at >= to || self.count.is_some_and(|c| seen >= c) {
                return false;
            }
            seen += 1;
            if at >= from {
                out.push(at);
            }
            true
        };
        if let step @ 1.. = match self.often {
            Often::Second => 1,
            Often::Minute => 60,
            Often::Hour => 3600,
            _ => 0,
        } {
            let step = step * self.interval;
            // Tanpa batas banyaknya, yang sudah lama lewat tidak perlu dihitung satu per satu.
            let skip = if self.count.is_none() { ((from - first.at) / step - 1).max(0) } else { 0 };
            for k in skip..skip + MOST {
                let at = first.at + k * step;
                let (d, s) = (day_of(at), at.rem_euclid(DAY));
                let fits = |list: &[i64], n: i64| list.is_empty() || list.contains(&n);
                let ok = self.in_month(d) && self.on_year_day(d) && self.on_month_day(d) && self.on_week_day(d) && fits(&self.hours, s / 3600);
                let (minutes, seconds) = (if self.often == Often::Hour { or(&self.minutes, s / 60 % 60) } else { vec![s / 60 % 60] }, if self.often == Often::Second { vec![s % 60] } else { or(&self.seconds, s % 60) });
                let ok = ok && (self.often == Often::Hour || fits(&self.minutes, s / 60 % 60)) && (self.often != Often::Second || fits(&self.seconds, s % 60));
                let hour = d * DAY + s / 3600 * 3600;
                let all = minutes.iter().flat_map(|m| seconds.iter().map(move |x| hour + m * 60 + x));
                if ok && !all.into_iter().all(&mut add) || at >= to {
                    break;
                }
            }
            return out;
        }
        let mut times: Vec<i64> = vec![];
        for h in or(&self.hours, time0 / 3600) {
            for m in or(&self.minutes, time0 / 60 % 60) {
                times.extend(or(&self.seconds, time0 % 60).iter().map(|s| h * 3600 + m * 60 + s));
            }
        }
        times.sort_unstable();
        let skip = if self.count.is_some() {
            0
        } else {
            let gone = (day_of(from) - day0).max(0);
            gone / (self.interval * match self.often { Often::Year => 366, Often::Month => 31, Often::Week => 7, _ => 1 }) - 1
        };
        for k in skip.max(0)..skip.max(0) + MOST {
            let (start, all) = self.period(day0, k);
            let mut all: Vec<i64> = all.iter().flat_map(|d| times.iter().map(move |t| d * DAY + t)).collect();
            if !self.places.is_empty() {
                let n = all.len() as i64;
                let mut picked: Vec<i64> = self.places.iter().filter_map(|p| all.get(usize::try_from(if *p > 0 { p - 1 } else { n + p }).ok()?).copied()).collect();
                picked.sort_unstable();
                picked.dedup();
                all = picked;
            }
            if !all.into_iter().all(&mut add) || start * DAY >= to {
                break;
            }
        }
        out
    }
}

// ---------------------------------------------------------------- berkasnya

/// Satu baris isi: nama, keterangannya, dan nilainya.
struct Line<'a> {
    name: &'a str,
    params: &'a str,
    value: &'a str,
}

impl<'a> Line<'a> {
    fn parse(line: &'a str) -> Option<Line<'a>> {
        let mut quoted = false;
        let colon = line.char_indices().find(|(_, c)| {
            quoted ^= *c == '"';
            *c == ':' && !quoted
        })?;
        let (head, value) = (&line[..colon.0], &line[colon.0 + 1..]);
        let (name, params) = head.split_once(';').unwrap_or((head, ""));
        Some(Line { name, params, value })
    }
    fn param(&self, name: &str) -> Option<&'a str> {
        let (mut quoted, mut from) = (false, 0);
        let mut all = vec![];
        for (i, c) in self.params.char_indices() {
            quoted ^= c == '"';
            if c == ';' && !quoted {
                all.push(&self.params[from..i]);
                from = i + 1;
            }
        }
        all.push(&self.params[from..]);
        all.into_iter().filter_map(|p| p.split_once('=')).find(|p| p.0.eq_ignore_ascii_case(name)).map(|p| p.1.trim_matches('"'))
    }
}

/// Teks yang garis miringnya sudah dibaca.
fn plain(value: &str) -> String {
    let (mut out, mut chars) = (String::with_capacity(value.len()), value.chars());
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n' | 'N') => out.push('\n'),
                Some(c) => out.push(c),
                None => {}
            },
            c => out.push(c),
        }
    }
    out.trim().to_owned()
}

#[derive(Default)]
struct Draft {
    uid: String,
    start: Option<Stamp>,
    end: Option<Stamp>,
    lasts: Option<i64>,
    rules: Vec<Rule>,
    more: Vec<(Stamp, Option<i64>)>,
    except: Vec<Stamp>,
    /// Kejadian mana yang digantikan acara ini.
    replaces: Option<Stamp>,
    cancelled: bool,
    title: String,
    place: String,
    link: String,
}

/// Aturan satu bagian VTIMEZONE: mulainya, selisihnya, dan aturan pengulangannya.
#[derive(Clone, Default)]
struct Shift {
    summer: bool,
    start: i64,
    offset: i64,
    rule: Option<Rule>,
}

fn zone_of(shifts: &[Shift]) -> Option<Zone> {
    let last = |summer: bool| shifts.iter().filter(|s| s.summer == summer).max_by_key(|s| s.start);
    let change = |s: &Shift| {
        let r = s.rule.as_ref()?;
        let (n, day) = *r.week_days.first()?;
        // "8 sampai 14 yang Minggu" sama dengan Minggu kedua.
        let week = match (n, r.month_days.first()) {
            (0, Some(d)) if *d > 0 => (d - 1) / 7 + 1,
            (..=0, _) => 5,
            (n, _) => n,
        };
        Some(Change { month: *r.months.first()?, week, day: day as i64, at: s.start.rem_euclid(DAY) })
    };
    let plain = last(false).or(last(true))?;
    let summer = last(true).and_then(|s| Some((s.offset, change(s)?, change(last(false)?)?)));
    Some(Zone { plain: plain.offset, summer })
}

fn offset(value: &str) -> Option<i64> {
    let (sign, v) = if let Some(v) = value.strip_prefix('-') { (-1, v) } else { (1, value.trim_start_matches('+')) };
    let n = |a: usize, b: usize| v.get(a..b)?.parse::<i64>().ok();
    Some(sign * (n(0, 2)? * 3600 + n(2, 4)? * 60 + n(4, 6).unwrap_or(0)))
}

/// Zona yang dikenal, juga bila ditulis dengan awalan seperti "/mozilla.org/20050126_1/Europe/Berlin".
fn known_zone(name: &str) -> Option<Zone> {
    let parts: Vec<&str> = name.split('/').collect();
    zones::find(name).or_else(|| zones::find(&parts.get(parts.len().checked_sub(2)?..)?.join("/")))
}

/// Semua acara yang menyentuh rentang hari ini, dalam jam setempat; `to` tidak termasuk.
pub fn read(text: &str, source: &str, from: i64, to: i64) -> Vec<Event> {
    let mut out = vec![];
    let (mut events, mut draft): (Vec<Draft>, Option<Draft>) = (vec![], None);
    let mut own: HashMap<String, Zone> = HashMap::new();
    let (mut zone, mut shifts, mut shift): (String, Vec<Shift>, Option<Shift>) = (String::new(), vec![], None);
    // Zona yang belum didefinisikan saat acaranya dibaca tetap dicari di data bawaan.
    let mut seen: HashMap<String, Option<Zone>> = HashMap::new();
    let mut inside: Vec<String> = vec![];
    let mut lines = text.lines().peekable();
    let mut joined = String::new();
    while let Some(first) = lines.next() {
        // Baris panjang dilipat; lanjutannya diawali spasi.
        let mut line = first.trim_end_matches('\r');
        if lines.peek().is_some_and(|l| l.starts_with([' ', '\t'])) {
            joined.clear();
            joined.push_str(line);
            while let Some(next) = lines.next_if(|l| l.starts_with([' ', '\t'])) {
                joined.push_str(next[1..].trim_end_matches('\r'));
            }
            line = &joined;
        }
        let Some(l) = Line::parse(line) else { continue };
        let name = l.name.trim().to_ascii_uppercase();
        if name == "BEGIN" {
            let what = l.value.trim().to_ascii_uppercase();
            match what.as_str() {
                "VEVENT" => draft = Some(Draft::default()),
                "VTIMEZONE" => (zone, shifts) = (String::new(), vec![]),
                "STANDARD" | "DAYLIGHT" => shift = Some(Shift { summer: what == "DAYLIGHT", ..Default::default() }),
                _ => {}
            }
            inside.push(what);
            continue;
        }
        if name == "END" {
            let what = inside.pop().unwrap_or_default();
            match what.as_str() {
                "VEVENT" => events.extend(draft.take()),
                "STANDARD" | "DAYLIGHT" => shifts.extend(shift.take()),
                "VTIMEZONE" => {
                    if let Some(z) = zone_of(&shifts) {
                        own.insert(std::mem::take(&mut zone), z);
                    }
                }
                "VCALENDAR" => {
                    collect(&events, source, from, to, &mut out);
                    events.clear();
                    own.clear();
                    seen.clear();
                }
                _ => {}
            }
            continue;
        }
        match (inside.last().map(String::as_str), &mut draft, &mut shift) {
            (Some("VTIMEZONE"), ..) if name == "TZID" => zone = l.value.trim().to_owned(),
            (Some("STANDARD" | "DAYLIGHT"), _, Some(s)) => match name.as_str() {
                "DTSTART" => s.start = stamp(l.value.trim(), None).map_or(0, |t| t.at),
                "TZOFFSETTO" => s.offset = offset(l.value.trim()).unwrap_or(0),
                "RRULE" => s.rule = Rule::parse(l.value),
                _ => {}
            },
            (Some("VEVENT"), Some(e), _) => {
                let tz = l.param("TZID").and_then(|n| *seen.entry(n.to_owned()).or_insert_with(|| known_zone(n).or_else(|| own.get(n).copied())));
                let one = || stamp(l.value.trim(), tz);
                match name.as_str() {
                    "UID" => e.uid = l.value.trim().to_owned(),
                    "DTSTART" => e.start = one(),
                    "DTEND" => e.end = one(),
                    "DURATION" => e.lasts = duration(l.value.trim()),
                    "RRULE" => e.rules.extend(Rule::parse(l.value)),
                    "RDATE" => e.more.extend(l.value.split(',').filter_map(|v| {
                        let (start, end) = v.trim().split_once('/').map_or((v.trim(), None), |p| (p.0, Some(p.1)));
                        let start = stamp(start, tz)?;
                        Some((start, end.and_then(|e| duration(e).or_else(|| stamp(e, tz).map(|e| e.utc() - start.utc())))))
                    })),
                    "EXDATE" => e.except.extend(l.value.split(',').filter_map(|v| stamp(v.trim(), tz))),
                    "RECURRENCE-ID" => e.replaces = one(),
                    "STATUS" => e.cancelled = l.value.trim().eq_ignore_ascii_case("CANCELLED"),
                    "SUMMARY" => e.title = plain(l.value).replace('\n', " "),
                    "LOCATION" => e.place = plain(l.value).replace('\n', " "),
                    "URL" => e.link = l.value.trim().to_owned(),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    collect(&events, source, from, to, &mut out);
    out.sort_by_key(|e| (e.start, !e.all_day));
    out
}

fn collect(events: &[Draft], source: &str, from: i64, to: i64, out: &mut Vec<Event>) {
    let (from, to) = (from * DAY, to * DAY);
    // Kejadian yang dipindahkan atau dibatalkan, menurut acara dan waktu aslinya.
    let mut moved: HashMap<&str, Vec<Stamp>> = HashMap::new();
    for e in events {
        if let Some(at) = e.replaces {
            moved.entry(&e.uid).or_default().push(at);
        }
    }
    for e in events.iter().filter(|e| !e.cancelled) {
        let Some(first) = e.start else { continue };
        let all_day = first.kind == Kind::Date;
        let lasts = match (e.end, e.lasts) {
            (Some(end), _) if end.kind == first.kind => end.at - first.at,
            (Some(end), _) => end.utc() - first.utc(),
            (None, Some(d)) => d,
            _ => 0,
        };
        let lasts = if all_day { lasts.max(DAY) } else { lasts.max(0) };
        // Mundur sejauh lamanya, supaya acara panjang yang sudah berjalan tetap ikut; dua hari untuk beda zona.
        let (early, late) = (from - lasts - 2 * DAY, to + 2 * DAY);
        let mut starts: Vec<(Stamp, i64)> = if e.rules.is_empty() { vec![(first, lasts)] } else { vec![] };
        if e.replaces.is_none() {
            starts.extend(e.rules.iter().flat_map(|r| r.expand(first, early, late)).map(|at| (Stamp { at, kind: first.kind }, lasts)));
        } else if starts.is_empty() {
            starts.push((first, lasts));
        }
        starts.extend(e.more.iter().map(|(s, d)| (*s, d.unwrap_or(lasts))));
        starts.sort_by_key(|s| s.0.utc());
        starts.dedup_by_key(|s| s.0.utc());
        for (s, lasts) in starts.into_iter().filter(|s| (early..late).contains(&s.0.at)) {
            // EXDATE yang hanya tanggal membatalkan semua kejadian pada hari itu.
            let skipped = e.except.iter().any(|x| if x.kind == Kind::Date { day_of(s.at) == day_of(x.at) } else { x.utc() == s.utc() });
            let gone = |at: &Stamp| if at.kind == Kind::Date { day_of(at.at) == day_of(s.at) } else { at.utc() == s.utc() };
            let replaced = e.replaces.is_none() && moved.get(e.uid.as_str()).is_some_and(|all| all.iter().any(gone));
            if skipped || replaced {
                continue;
            }
            let (start, end) = if all_day { (s.at, s.at + lasts) } else { (s.here(), Stamp { at: s.at + lasts, ..s }.here()) };
            if start >= to || end <= from && start < from {
                continue;
            }
            out.push(Event { title: if e.title.is_empty() { t("(Tanpa judul)") } else { e.title.clone() }, start, end, all_day, source: source.to_owned(), place: e.place.clone(), link: e.link.clone() });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang;

    fn calendar(events: &[&str]) -> String {
        let all: String = events.iter().enumerate().map(|(i, e)| format!("BEGIN:VEVENT\r\n{}{}\r\nEND:VEVENT\r\n", if e.starts_with("UID:") { String::new() } else { format!("UID:{i}\r\n") }, e.replace('\n', "\r\n"))).collect();
        format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//uji//ID\r\nX-WR-CALNAME:Kerja\\, tim\r\n{all}END:VCALENDAR\r\n")
    }
    fn day(s: &str) -> i64 {
        let n: Vec<i64> = s.split('-').map(|n| n.parse().unwrap()).collect();
        days(n[0], n[1], n[2])
    }
    fn show(t: i64) -> String {
        let ((_, m, d), s) = (date(day_of(t)), t.rem_euclid(DAY));
        format!("{d:02}/{m:02} {:02}:{:02}", s / 3600, s / 60 % 60)
    }
    fn list(ics: &str, from: &str, to: &str) -> Vec<String> {
        read(ics, "a", day(from), day(to)).iter().map(|e| format!("{} {} {}", show(e.start), show(e.end), e.title)).collect()
    }
    /// Jam UTC sebagai jam komputer ini.
    fn here(d: &str, h: i64, m: i64) -> String {
        show(zones::local(day(d) * DAY + h * 3600 + m * 60))
    }

    #[test]
    fn zona_waktu_menjadi_jam_setempat() {
        let ics = calendar(&[
            "DTSTART:20261224T030000Z\nDTEND:20261224T040000Z\nSUMMARY:UTC",
            "DTSTART;TZID=America/New_York:20261224T090000\nDTEND;TZID=America/New_York:20261224T093000\nSUMMARY:New York",
            "DTSTART;TZID=\"SE Asia Standard Time\":20261224T100000\nDURATION:PT45M\nSUMMARY:Nama Windows",
            "DTSTART;TZID=/mozilla.org/20050126_1/Europe/Berlin:20261224T100000\nSUMMARY:Awalan",
            "DTSTART:20261224T080000\nDTEND:20261224T083000\nSUMMARY:Mengambang",
        ]);
        let got = list(&ics, "2026-12-23", "2026-12-26");
        for want in [
            format!("{} {} UTC", here("2026-12-24", 3, 0), here("2026-12-24", 4, 0)),
            format!("{} {} New York", here("2026-12-24", 14, 0), here("2026-12-24", 14, 30)),
            format!("{} {} Nama Windows", here("2026-12-24", 3, 0), here("2026-12-24", 3, 45)),
            format!("{0} {0} Awalan", here("2026-12-24", 9, 0)),
            "24/12 08:00 24/12 08:30 Mengambang".into(),
        ] {
            assert!(got.contains(&want), "{want} di {got:?}");
        }
    }

    #[test]
    fn zona_buatan_sendiri_dari_berkasnya() {
        let zone = "BEGIN:VTIMEZONE\r\nTZID:Zona Kantor\r\nBEGIN:STANDARD\r\nDTSTART:16010101T030000\r\nTZOFFSETFROM:+0200\r\nTZOFFSETTO:+0100\r\nRRULE:FREQ=YEARLY;BYDAY=-1SU;BYMONTH=10\r\nEND:STANDARD\r\n\
                    BEGIN:DAYLIGHT\r\nDTSTART:16010101T020000\r\nTZOFFSETFROM:+0100\r\nTZOFFSETTO:+0200\r\nRRULE:FREQ=YEARLY;BYDAY=-1SU;BYMONTH=3\r\nEND:DAYLIGHT\r\nEND:VTIMEZONE\r\n";
        let ics = calendar(&["DTSTART;TZID=Zona Kantor:20270105T100000\nSUMMARY:Dingin", "DTSTART;TZID=Zona Kantor:20270705T100000\nSUMMARY:Panas"]).replacen("BEGIN:VEVENT", &format!("{zone}BEGIN:VEVENT"), 1);
        assert_eq!(list(&ics, "2027-01-01", "2027-12-01"), [format!("{0} {0} Dingin", here("2027-01-05", 9, 0)), format!("{0} {0} Panas", here("2027-07-05", 8, 0))]);
    }

    #[test]
    fn berulang_dengan_pengecualian_dan_yang_dipindah() {
        let ics = calendar(&[
            "UID:rapat\nDTSTART:20261207T090000\nDTEND:20261207T100000\nRRULE:FREQ=WEEKLY;COUNT=5\nEXDATE:20261221T090000\nSUMMARY:Rapat",
            "UID:rapat\nRECURRENCE-ID:20261228T090000\nDTSTART:20261229T130000\nDTEND:20261229T140000\nSUMMARY:Rapat pindah",
        ]);
        assert_eq!(
            list(&ics, "2026-12-01", "2027-02-01"),
            ["07/12 09:00 07/12 10:00 Rapat", "14/12 09:00 14/12 10:00 Rapat", "29/12 13:00 29/12 14:00 Rapat pindah", "04/01 09:00 04/01 10:00 Rapat"]
        );
        assert_eq!(list(&ics, "2026-12-14", "2026-12-15"), ["14/12 09:00 14/12 10:00 Rapat"]);
    }

    #[test]
    fn tanpa_akhir_dan_acara_panjang_dibatasi_rentangnya() {
        let _bahasa = lang::only("id");
        let ics = calendar(&[
            "DTSTART;VALUE=DATE:20200101\nRRULE:FREQ=YEARLY\nSUMMARY:Tahun baru",
            "DTSTART;VALUE=DATE:20261224\nDTEND;VALUE=DATE:20261227\nSUMMARY:Libur",
            "DTSTART:20261224T100000\nDTEND:20261224T110000\nSTATUS:CANCELLED\nSUMMARY:Batal",
            "DTSTART:20261225T100000",
        ]);
        let all = read(&ics, "a", day("2026-12-25"), day("2027-01-05"));
        assert_eq!(all.iter().map(|e| e.title.as_str()).collect::<Vec<_>>(), ["Libur", "(Tanpa judul)", "Tahun baru"]);
        assert!(all[0].all_day && all[0].on(day("2026-12-26")) && !all[0].on(day("2026-12-27")));
        assert!(all[1].on(day("2026-12-25")));
        assert_eq!(name(&ics).as_deref(), Some("Kerja, tim"));
    }

    #[test]
    fn kalender_libur_sungguhan() {
        let ics = std::fs::read_to_string("tests/data/libur.ics").unwrap();
        assert!(looks_valid(&ics) && !looks_valid("<!DOCTYPE html><html></html>"));
        assert_eq!(name(&ics).as_deref(), Some("Hari libur di Indonesia"));
        assert!(read(&ics, "libur", day("2026-08-01"), day("2026-09-01")).iter().any(|e| e.all_day && e.start == day("2026-08-17") * DAY));
    }

    /// Contoh dari RFC 5545, bagian 3.8.5.3; semuanya mulai 2 September 1997 pukul 09.00 kecuali ditulis lain.
    #[test]
    fn aturan_pengulangan_menurut_rfc() {
        let dates = |start: &str, rule: &str, to: &str| -> String {
            let ics = calendar(&[&format!("DTSTART:{start}\nRRULE:{rule}\nSUMMARY:x")]);
            read(&ics, "a", day("1997-09-01"), day(to)).iter().map(|e| { let (_, m, d) = date(day_of(e.start)); format!("{m}/{d}") }).collect::<Vec<_>>().join(" ")
        };
        let s = "19970902T090000";
        for (start, rule, to, want) in [
            (s, "FREQ=DAILY;COUNT=10", "1999-01-01", "9/2 9/3 9/4 9/5 9/6 9/7 9/8 9/9 9/10 9/11"),
            (s, "FREQ=DAILY;INTERVAL=10;COUNT=5", "1999-01-01", "9/2 9/12 9/22 10/2 10/12"),
            (s, "FREQ=WEEKLY;INTERVAL=2;WKST=SU", "1997-11-20", "9/2 9/16 9/30 10/14 10/28 11/11"),
            (s, "FREQ=WEEKLY;UNTIL=19971007T000000Z;WKST=SU;BYDAY=TU,TH", "1999-01-01", "9/2 9/4 9/9 9/11 9/16 9/18 9/23 9/25 9/30 10/2"),
            ("19970901T090000", "FREQ=WEEKLY;INTERVAL=2;UNTIL=19971224T000000Z;WKST=SU;BYDAY=MO,WE,FR", "1997-10-20", "9/1 9/3 9/5 9/15 9/17 9/19 9/29 10/1 10/3 10/13 10/15 10/17"),
            ("19970905T090000", "FREQ=MONTHLY;COUNT=10;BYDAY=1FR", "1998-03-01", "9/5 10/3 11/7 12/5 1/2 2/6"),
            ("19970907T090000", "FREQ=MONTHLY;INTERVAL=2;COUNT=10;BYDAY=1SU,-1SU", "1998-06-01", "9/7 9/28 11/2 11/30 1/4 1/25 3/1 3/29 5/3 5/31"),
            ("19970922T090000", "FREQ=MONTHLY;COUNT=6;BYDAY=-2MO", "1999-01-01", "9/22 10/20 11/17 12/22 1/19 2/16"),
            ("19970928T090000", "FREQ=MONTHLY;BYMONTHDAY=-3", "1998-03-01", "9/28 10/29 11/28 12/29 1/29 2/26"),
            (s, "FREQ=MONTHLY;COUNT=10;BYMONTHDAY=2,15", "1999-01-01", "9/2 9/15 10/2 10/15 11/2 11/15 12/2 12/15 1/2 1/15"),
            ("19970930T090000", "FREQ=MONTHLY;COUNT=10;BYMONTHDAY=1,-1", "1999-01-01", "9/30 10/1 10/31 11/1 11/30 12/1 12/31 1/1 1/31 2/1"),
            ("19970904T090000", "FREQ=MONTHLY;COUNT=3;BYDAY=TU,WE,TH;BYSETPOS=3", "1999-01-01", "9/4 10/7 11/6"),
            ("19970929T090000", "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-2", "1998-04-01", "9/29 10/30 11/27 12/30 1/29 2/26 3/30"),
            ("19970913T090000", "FREQ=MONTHLY;BYDAY=SA;BYMONTHDAY=7,8,9,10,11,12,13", "1998-07-01", "9/13 10/11 11/8 12/13 1/10 2/7 3/7 4/11 5/9 6/13"),
            (s, "FREQ=MONTHLY;BYDAY=FR;BYMONTHDAY=13", "2000-11-01", "2/13 3/13 11/13 8/13 10/13"),
            ("19970831T090000", "FREQ=MONTHLY;COUNT=4", "1999-01-01", "10/31 12/31 1/31"),
        ] {
            assert_eq!(dates(start, rule, to), want, "{rule}");
        }
        let far = |start: &str, rule: &str, from: &str, to: &str| -> String {
            let ics = calendar(&[&format!("DTSTART:{start}\nRRULE:{rule}\nSUMMARY:x")]);
            read(&ics, "a", day(from), day(to)).iter().map(|e| { let (y, m, d) = date(day_of(e.start)); format!("{y}/{m}/{d}") }).collect::<Vec<_>>().join(" ")
        };
        for (start, rule, from, to, want) in [
            ("19970610T090000", "FREQ=YEARLY;COUNT=10;BYMONTH=6,7", "1997-01-01", "1999-12-01", "1997/6/10 1997/7/10 1998/6/10 1998/7/10 1999/6/10 1999/7/10"),
            ("19970101T090000", "FREQ=YEARLY;INTERVAL=3;COUNT=10;BYYEARDAY=1,100,200", "1997-01-01", "2001-01-01", "1997/1/1 1997/4/10 1997/7/19 2000/1/1 2000/4/9 2000/7/18"),
            ("19970519T090000", "FREQ=YEARLY;BYDAY=20MO", "1997-01-01", "2000-01-01", "1997/5/19 1998/5/18 1999/5/17"),
            ("19970512T090000", "FREQ=YEARLY;BYWEEKNO=20;BYDAY=MO", "1997-01-01", "2000-01-01", "1997/5/12 1998/5/11 1999/5/17"),
            ("19970313T090000", "FREQ=YEARLY;BYMONTH=3;BYDAY=TH", "1997-01-01", "1998-03-10", "1997/3/13 1997/3/20 1997/3/27 1998/3/5"),
            ("19961105T090000", "FREQ=YEARLY;INTERVAL=4;BYMONTH=11;BYDAY=TU;BYMONTHDAY=2,3,4,5,6,7,8", "1996-01-01", "2005-01-01", "1996/11/5 2000/11/7 2004/11/2"),
            ("20000229T090000", "FREQ=YEARLY", "2000-01-01", "2009-01-01", "2000/2/29 2004/2/29 2008/2/29"),
            ("19900101T090000", "FREQ=DAILY;INTERVAL=7", "2026-12-01", "2026-12-20", "2026/12/7 2026/12/14"),
            ("19980101T090000", "FREQ=YEARLY;UNTIL=20000131T140000Z;BYMONTH=1;BYDAY=SU", "2000-01-01", "2001-01-01", "2000/1/2 2000/1/9 2000/1/16 2000/1/23 2000/1/30"),
        ] {
            assert_eq!(far(start, rule, from, to), want, "{rule}");
        }
        // Tiap tiga jam dari pukul 09.00 sampai 17.00.
        let ics = calendar(&["DTSTART:19970902T090000\nRRULE:FREQ=HOURLY;INTERVAL=3;UNTIL=19970902T170000\nSUMMARY:x", "DTSTART:19970902T090000\nRRULE:FREQ=MINUTELY;INTERVAL=90;COUNT=4\nSUMMARY:y"]);
        assert_eq!(list(&ics, "1997-09-01", "1997-09-10").iter().map(|l| format!("{} {}", &l[6..11], &l[24..])).collect::<Vec<_>>(), ["09:00 x", "09:00 y", "10:30 y", "12:00 x", "12:00 y", "13:30 y", "15:00 x"]);
    }

    #[test]
    fn tanggal_tambahan_dan_pengecualian_seharian() {
        let ics = calendar(&["DTSTART:20270104T090000\nDURATION:PT1H\nRRULE:FREQ=DAILY;UNTIL=20270107\nRDATE:20270110T090000,20270112T080000/PT30M\nEXDATE;VALUE=DATE:20270105\nSUMMARY:x"]);
        assert_eq!(
            list(&ics, "2027-01-01", "2027-02-01"),
            ["04/01 09:00 04/01 10:00 x", "06/01 09:00 06/01 10:00 x", "07/01 09:00 07/01 10:00 x", "10/01 09:00 10/01 10:00 x", "12/01 08:00 12/01 08:30 x"]
        );
    }

    #[test]
    fn baris_terlipat_dan_teks_khusus() {
        let ics = calendar(&["DTSTART;VALUE=DATE:20270104\nSUMMARY:Rapat\\, bagian\n  dua\\nlanjutan\nLOCATION:Ruang \\; A\nURL:https://contoh.test/a\nBEGIN:VALARM\nSUMMARY:Bukan ini\nEND:VALARM"]);
        let e = &read(&ics, "a", day("2027-01-01"), day("2027-02-01"))[0];
        assert_eq!((e.title.as_str(), e.place.as_str(), e.link.as_str()), ("Rapat, bagian dua lanjutan", "Ruang ; A", "https://contoh.test/a"));
    }

    #[test]
    fn kisi_bulan_mengikuti_hari_pertama_pekan() {
        let at = day("2026-12-24");
        assert_eq!((month_days(at, 1)[0], month_days(at, 0)[0], month_days(at, 1)[41]), (day("2026-11-30"), day("2026-11-29"), day("2027-01-10")));
    }

    /// Kalender kantor bisa berisi puluhan ribu acara; membacanya tidak boleh makan waktu lama.
    #[test]
    fn kalender_besar_tetap_cepat() {
        let mut ics = String::from("BEGIN:VCALENDAR\r\n");
        for i in 0..6000 {
            let d = 1 + i % 28;
            ics += &format!("BEGIN:VEVENT\r\nUID:{i}\r\nDTSTART;TZID=Europe/Berlin:2020{:02}{d:02}T090000\r\nDURATION:PT1H\r\nRRULE:FREQ=WEEKLY\r\nSUMMARY:Acara {i}\r\nDESCRIPTION:{}\r\nEND:VEVENT\r\n", 1 + i % 12, "x".repeat(300));
            ics += &format!("BEGIN:VEVENT\r\nUID:{i}\r\nRECURRENCE-ID;TZID=Europe/Berlin:20270104T090000\r\nDTSTART;TZID=Europe/Berlin:20270104T100000\r\nSUMMARY:Pindah\r\nEND:VEVENT\r\n");
        }
        ics += "END:VCALENDAR";
        let start = std::time::Instant::now();
        let all = read(&ics, "a", day("2026-12-01"), day("2027-04-01"));
        println!("{} bita menjadi {} acara dalam {:?}", ics.len(), all.len(), start.elapsed());
        assert!(all.len() > 50_000 && start.elapsed().as_secs() < 20);
    }

    /// Berkas yang dirusak secara acak: baris dibuang, digandakan, ditukar, dan angkanya diganti.
    #[test]
    fn berkas_yang_dirusak_acak_tidak_menggagalkan() {
        let base = calendar(&[
            "DTSTART;TZID=Europe/Berlin:20261207T090000\nDTEND;TZID=Europe/Berlin:20261207T100000\nRRULE:FREQ=WEEKLY;INTERVAL=2;COUNT=5;BYDAY=MO,-1FR;WKST=SU\nEXDATE:20261221T090000\nSUMMARY:Rapat",
            "DTSTART;VALUE=DATE:20270101\nDURATION:P1DT2H\nRRULE:FREQ=YEARLY;BYMONTH=1,2;BYWEEKNO=1,-1;BYYEARDAY=-1;UNTIL=20300101\nRDATE;VALUE=DATE:20270202,20270303\nSUMMARY:Libur",
            "DTSTART:20270101T000000Z\nRRULE:FREQ=MONTHLY;BYMONTHDAY=-31,31;BYSETPOS=-1;BYHOUR=1,23\nRECURRENCE-ID:20270101T000000Z\nSUMMARY:x",
        ]);
        let lines: Vec<&str> = base.lines().collect();
        const ODD: [&str; 14] = ["0", "-1", "99999999999999999999", "9223372036854775807", "-9223372036854775808", "1", "31", "366", "é", "", ";", "=", ":", "P9223372036854775807W"];
        let mut seed = 20_270_101u32;
        let mut random = |most: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as usize % most
        };
        for _ in 0..1500 {
            let mut all: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
            for _ in 0..=random(5) {
                let i = random(all.len());
                match random(4) {
                    0 => drop(all.remove(i)),
                    1 => all.insert(i, lines[random(lines.len())].into()),
                    2 => {
                        let j = random(all.len());
                        all.swap(i, j);
                    }
                    _ => {
                        // Satu potongan di antara tanda baca diganti isi yang aneh.
                        let parts: Vec<usize> = all[i].char_indices().filter(|c| ";=:,".contains(c.1)).map(|c| c.0 + 1).chain([all[i].len()]).collect();
                        let n = random(parts.len());
                        let (from, to) = (parts[n], parts.get(n + 1).map_or(all[i].len(), |p| p - 1));
                        let odd = ODD[random(ODD.len())];
                        if all[i].get(from.min(to)..to).is_some() {
                            all[i].replace_range(from.min(to)..to, odd);
                        }
                    }
                }
            }
            for e in read(&all.join("\r\n"), "a", day("2026-12-01"), day("2027-03-01")) {
                assert!(e.end >= e.start);
            }
        }
    }

    /// Isi dari luar tidak boleh menjatuhkan aplikasinya.
    #[test]
    fn berkas_rusak_tidak_menggagalkan() {
        for bad in ["", "BEGIN:VCALENDAR", "BEGIN:VEVENT\nDTSTART:2026\nEND:VEVENT", "DTSTART;TZID=\"x:20270101T000000\nRRULE:FREQ=\nEND:VEVENT\nEND:VCALENDAR", "BEGIN:VEVENT\nDTSTART:20270101T090000\nRRULE:FREQ=DAILY;INTERVAL=0;BYMONTH=13,-1;BYMONTHDAY=99\nDURATION:P\nEND:VEVENT", "BEGIN:VEVENT\nDTSTART:20270101T090000\nRRULE:FREQ=SECONDLY;BYSETPOS=0;BYWEEKNO=99\nEND:VEVENT\n é\n"] {
            read(bad, "a", day("2027-01-01"), day("2027-01-03"));
        }
    }
}
