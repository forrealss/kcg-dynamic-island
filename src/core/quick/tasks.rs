//! Jadwal dan pengulangan untuk tugas.
use super::{
    QuickTask,
    grammar::*,
    regex::{Match, NEVER, Regex, Values, any},
    reminders::Often,
};
use crate::{
    clock::{DAY, date, day_of, days, weekday},
    core::repeat::{Repeat, add_months, month_length},
};

/// Sebelum semua tanggal, seperti DateTime.MinValue.
pub const NEVER_AT: i64 = -62_135_596_800;

pub struct TaskRules {
    relative: Regex,
    day_of_next_week: Regex,
    near: Regex,
    calendar: Regex,
    day_number: Regex,
    weekday_number: Regex,
    weekday: Regex,
    weekend: Regex,
    next_weekend: Regex,
    pub month_end: Regex,
    clock: Regex,
    moment: Regex,
    through: Regex,
    also: Regex,
    through_moment: Regex,
    first_day: Regex,
    last_day: Regex,
    pub part_after: Regex,
    part_before: Regex,
    part_word: Regex,
    hint_word: Regex,
    unit_next: Regex,
    lasting: Regex,
    lasting_days: Regex,
    pub lead: Regex,
    pub tail: Regex,
    pub begin: Regex,
    pub opening: Regex,
    both: Regex,
    hints: Values,
    day_words: Values,
    zones: Values,
    pub empty_brackets: Regex,
    pub final_stop: Regex,
    pub before_comma: Regex,
    mark_ahead: Regex,
    mark_behind: Regex,
}

/// Tiap isi daftar menjadi kelompok bernomor mulai 1.
fn named(prefix: &str, words: &[String]) -> String {
    if words.is_empty() {
        return NEVER.into();
    }
    let all: Vec<String> = words.iter().enumerate().map(|(i, x)| format!("(?<{prefix}{}>{})", i + 1, any(choices(x)))).collect();
    format!("(?:{})", all.join("|"))
}

impl TaskRules {
    pub fn new(p: &Pieces) -> TaskRules {
        let w = &p.w;
        let (hints, day_words, zones) = (Values::new("hi", w.hints.0.clone()), Values::new("dw", w.day_words.0.clone()), Values::new("zo", w.zones.0.clone()));
        let after = format!(r"(?:\s+{}{})?", p.link, p.part(""));
        // "8 malam besok": bagian harinya milik jamnya
        let before = if w.part_first { format!(r"(?:(?<!\d\s*){}\s+{})?", p.part(""), p.link) } else { String::new() };
        let near = format!("(?:(?<today>{})|(?<tomorrow>{})|(?<later>{})|(?<week>{})|(?<month>{}))", any(&w.today), any(&w.tomorrow), any(&w.after_tomorrow), any(&w.next_week), any(&w.next_month));
        let months = named("m", &w.months);
        let front = if w.month_first { months.clone() } else { named("m", &w.front_months) };
        let date_lead = format!(r"(?:{}\s+)?", any(&w.date_lead));
        // Singkatan seperti "sun" hanya hari bila didahului "on", atau diikuti jam, tanggal, bagian hari, atau hari lain.
        let any_day = any(w.weekdays.iter().chain(&w.short_days).flat_map(|x| choices(x)));
        let join = format!(r"\s*(?:{DASH}|{}|{})\s*", p.to, p.and);
        let days: Vec<String> = if w.short_days.len() != w.weekdays.len() {
            w.weekdays.clone()
        } else {
            w.weekdays
                .iter()
                .zip(&w.short_days)
                .map(|(full, brief)| {
                    let brief = any(choices(brief));
                    format!(
                        r"{full}|(?<={START}{}\s+|{START}{any_day}{join}|{MARK}\s*){brief}\.?|{brief}\.?(?=[\s,]*(?:{}\s*)?\d|\s+{}{END}|{join}{any_day}{END})",
                        any(&w.day_lead),
                        p.at,
                        p.any_part
                    )
                })
                .collect()
        };
        let days = named("d", &days);
        let day = format!("{}{days}", p.day_lead);
        let next_week = many(&[&w.next_week, &w.next_day]);

        let year = format!(r"(?:,?\s+{}(?<y>\d{{4}}))?", p.date_link);
        let tail = format!(r"(?:\s*{}(?!\w))?", any(&w.year_tail));
        let size = format!("(?!{})", p.measure);
        let calendar = [
            format!(r"{START}{date_lead}(?:(?<d>\d{{1,2}}){}|{})\s+{}{months}\.?{year}{tail}{END}", p.ending, day_words.pattern(""), p.date_link),
            format!(r"{START}{date_lead}{front}\.?\s+(?<d>\d{{1,2}}){}{year}(?![\w%/]|[.:]\d){size}", p.ending),
            r"(?<![\w/.-])(?<y>\d{4})(?<sep>[-/.])(?<b>\d{1,2})\k<sep>(?<d>\d{1,2})(?![\w/-]|\.\d)".into(),
            format!(r"(?<![\w/.,-])(?!24/7(?!/))(?<a>\d{{1,2}})/(?<b>\d{{1,2}})(?:/(?<y>\d{{4}}|\d{{2}}))?{tail}(?![\w/]){size}"),
            format!(r"(?<![\w-])(?<a>\d{{1,2}})-(?<b>\d{{1,2}})-(?<y>\d{{4}}){tail}(?![\w-])"),
            format!(r"(?<![\w.,])(?<d>\d{{1,2}})\.(?<b>\d{{1,2}})\.(?<y>\d{{4}}|\d{{2}}){tail}(?!\w|\.\d)"),
            if w.dot_dates { format!(r"(?<![\w.,])(?<!{START}{}\s+)(?<d>\d{{1,2}})\.(?<b>0?[1-9]|1[0-2])\.?(?!\w|[.,]\d){size}", any(&w.at_clock)) } else { NEVER.into() },
        ]
        .join("|");
        let day_numbers = any(w.day_number.iter().map(|t| t.replace("{d}", r"(?<d>\d{1,2})")));
        let next_month = any(&w.next_month);

        let separator = if w.clock_separator.is_empty() { "[.:]".into() } else { any(&w.clock_separator) };
        let half = |i: &str| format!(r"\s*(?:(?<am{i}>{})|(?<pm{i}>{})){END}", any(&w.am), any(&w.pm));
        // Angka, angka rapat seperti "0930", atau kata; didahului dan diikuti "setengah" atau "lewat 10".
        let hour = |i: &str, edge: &str| {
            format!(r"(?:{START}{}\s*|{edge})", p.with_minutes(&p.before, i))
                + &format!(r"(?:(?<h{i}>\d{{1,2}})(?:(?<s{i}>{separator})(?<t{i}>\d{{2}})(?!\d))?|(?<h{i}>\d{{1,2}})(?<t{i}>[0-5]\d)(?<solid{i}>)(?!\d)|{}{END})", p.hours.pattern(i))
                + &format!(
                    r"(?:{})?(?:\s*(?:(?<mark{i}>{})|{}){END})?(?:\s+{}{END}(?:{})?)?(?:\s+{}{}{END})?",
                    half(i),
                    any(&w.clock_mark),
                    any(&w.clock_tail),
                    p.with_minutes(&p.after, i),
                    half(i),
                    p.link,
                    p.part(i)
                )
        };
        let first = |id: &str, start: &str| if w.part_first { format!(r"(?:{start}{}\s+{})?", p.part(id), p.link) } else { String::new() };
        let clock = format!(r"(?:{START}(?<lead>{})\s+)?{}(?:(?<=^|[\s{MARK}])(?<k>{})\s*)?(?:(?<={MARK}[\s,]*)(?<beside>))?", any(&w.range_lead), first("0", START), p.at)
            + &hour("", r"(?<![\d.,:/-])(?(k)|(?<!\p{L}))")
            + &format!(r"(?:(?<link>{}){}(?:{}\s*)?{})?(?:\s*{}{END})?", p.range, first("3", ""), p.at, hour("2", ""), zones.pattern(""))
            + &format!(r"(?!\d|[.,:/-]\d|{}|\s*{}{END})", p.measure, many(&[&w.thousand, &w.million]));

        let through = format!(r"\G[\s,{MARK}]*(?:{DASH}|{}{END})\s*", p.to);
        let lasting = format!(r"{}\s+{}{END}", any(&w.lasting), p.length);
        TaskRules {
            both: new(format!(r"^\s*{}\s*$", p.and)),
            relative: new(format!(r"{START}(?:{in_}\s+)?{}\s+{}{END}|{START}{in_}\s+{}{END}", p.length, any(&w.later), p.length, in_ = any(&w.r#in))),
            day_of_next_week: new(format!(r"{START}(?:{before}{}{next_week}[\s,]+{day}|{before}{day}[\s,]+{}{next_week}){after}{END}", p.day_lead, p.date_link)),
            near: new(format!(r"{START}(?:{before}{near}{after}|{}|(?<ni>{})){END}", any(w.this_part.iter().map(|t| t.replace("{p}", &p.part("")))), any(&w.tonight))),
            weekday: new(format!(r"{START}(?:{before}{}(?:(?<eve>{})\s+)?{days}(?:\s+{})?{after}){END}", p.day_lead, any(&w.eve), any(&w.day_tail))),
            weekend: new(format!("{START}{}{}{END}", p.day_lead, any(&w.weekend))),
            next_weekend: new(format!("{START}{}{}{END}", p.day_lead, any(&w.next_weekend))),
            month_end: new(format!("{START}{}{END}", any(&w.month_end))),
            calendar: new(calendar),
            day_number: new(format!(r"{START}(?:{day_numbers}(?:\s+{link}(?<next>{next_month}))?|{date_lead}(?<d>\d{{1,2}}){}\s+{link}(?<next>{next_month})){END}", p.ending, link = p.date_link)),
            // "Senin 28": tanggal, asalkan hari itu memang Senin.
            weekday_number: new(format!(
                r"{START}{day}[\s,]+{date_lead}(?<d>\d{{1,2}}){}(?![\w%/]|[.,:-]\d|{DASH}\d|\s*(?:{}|{}){END}|{}){size}",
                p.ending,
                many(&[&w.am, &w.pm]),
                p.any_part,
                p.unit_after
            )),
            clock: new(clock),
            moment: new(format!(r"{START}(?:{}\s+)?{}{END}", p.at, p.moments.pattern(""))),
            // "sabtu minggu", "hari ini dan besok": dua hari yang berurutan.
            also: new(format!(r"\G[\s,]*(?:{}{END})?\s*(?!$)", p.and)),
            through_moment: new(format!(r"{through}(?:{}\s+)?{}{END}", p.at, p.moments.pattern(""))),
            through: new(through),
            first_day: new(format!(r"(?:{START}(?:{}\s+)?{date_lead})?(?<![\w.,/:]|\d-)(?<d>\d{{1,2}}){}(?:{}|\s*(?<also>{})\s*)$", any(&w.range_lead), p.ending, p.range, p.and)),
            last_day: new(format!(r"\G{}(?<d>\d{{1,2}}){}(?![\w%]|[.,:/-]\d|{}|{}){size}", p.range, p.ending, half(""), p.unit_after)),
            part_after: new(format!(r"(?<={MARK}[\s,]*){}{}{END}", p.link, p.part(""))),
            part_before: new(if w.part_first { format!(r"{START}{}(?=\s+{}{MARK})", p.part(""), p.link) } else { NEVER.into() }),
            part_word: new(format!("{START}{}{END}", p.part(""))),
            hint_word: new(format!("{START}{}{END}", hints.pattern(""))),
            unit_next: new(format!(r"\G\s*{}{END}", p.units)),
            lasting: new(format!(r"\G[\s,{MARK}]*{lasting}")),
            lasting_days: new(format!(r"(?<={MARK}[\s,)]*){lasting}")),
            lead: new(format!(r"{START}(?:(?<start>{})|{}|{}|{}|{})\s*(?={MARK})", many(&[&w.from, &w.begin]), any(&w.by), p.to, any(&w.loose), any(&w.range_lead))),
            tail: new(format!(r"(?<={MARK}\s*)(?:(?<start>{})|{}){END}", any(&w.from_after), any(&w.by_after))),
            begin: new(format!(r"^\s*{}{END}", any(&w.begin))),
            opening: new(format!(r"^[\s,{MARK}]*{}{END}(?=.*\w)", any(&w.opening))),
            empty_brackets: new(r"[(\[]\s*\u0001[\s,\u0001]*[)\]]"),
            final_stop: new(r"(?<=\u0001[\s,\u0001]*)[.!…]+\s*$"),
            before_comma: new(r"\s*\u0001[\s\u0001]*(?=[,;.!?])"),
            mark_ahead: new(r"^[\s,()]*\u0001"),
            mark_behind: new(r"\u0001[\s,()]*$"),
            hints,
            day_words,
            zones,
        }
    }
}

struct Day {
    from: usize,
    len: usize,
    /// Detik pada awal harinya.
    at: i64,
    part: char,
    /// Ditulis dengan angka tanggal, jadi bisa menjadi ujung rentang seperti "4-6 Jan".
    dated: bool,
    /// Banyaknya hari, untuk akhir pekan.
    days: i64,
}
#[derive(Clone, Copy)]
pub struct Hour {
    pub h: i64,
    pub m: i64,
    /// 'a' untuk AM, 'p' untuk PM.
    pub half: char,
    pub part: char,
    pub exact: bool,
}
pub struct Clock {
    pub begin: i64,
    pub end: Option<i64>,
    pub from: usize,
    pub len: usize,
    /// Dua jam yang disambung "dan", bukan rentang.
    pub both: bool,
}

fn start_of(t: i64) -> i64 {
    day_of(t) * DAY
}
/// Hari dalam sepekan dengan Senin 1 sampai Minggu 7, seperti nomor kelompoknya.
fn week_day(t: i64) -> i64 {
    weekday(day_of(t)) as i64
}

/// Menit sejak tengah malam, panjang rentangnya, dan apakah pagi atau sorenya hanya dugaan.
pub fn resolve(a: Hour, b: Option<Hour>, hint: Option<i64>) -> (i64, Option<i64>, bool) {
    fn in_part(h: i64, part: char) -> i64 {
        match part {
            'n' if h == 12 => 24,
            'n' if (5..12).contains(&h) => h + 12,
            's' if (1..=4).contains(&h) => h + 12,
            'a' if h < 12 => h + 12,
            _ => h,
        }
    }
    fn options(x: Hour) -> Vec<i64> {
        let hours = if x.half != ' ' {
            vec![x.h % 12 + if x.half == 'p' { 12 } else { 0 }]
        } else if x.part != ' ' {
            vec![in_part(x.h, x.part)]
        } else if x.exact || x.h == 0 || x.h > 12 {
            vec![x.h]
        } else {
            vec![x.h, x.h + 12]
        };
        hours.into_iter().map(|h| h * 60 + x.m).collect()
    }
    // Tanpa petunjuk, "jam 3" hampir selalu berarti sore.
    let pick = |all: &[i64]| match (all, hint) {
        ([one], _) => *one,
        (_, Some(h)) => {
            let far = |o: i64| (o - h * 60).abs().min(1440 - (o - h * 60).abs());
            all.iter().copied().min_by_key(|o| far(*o)).unwrap_or(0)
        }
        _ => all[usize::from(a.h <= 5)],
    };
    let guess = a.half == ' ' && a.part == ' ' && !a.exact && (1..=12).contains(&a.h);
    let mut begins = options(a);
    let Some(to) = b else { return (pick(&begins), None, guess && hint.is_none()) };
    let known = to.half != ' ' || to.part != ' ' || to.h > 12;
    if !guess || !known {
        begins = vec![pick(&begins)];
    }
    let ends = if known { options(to) } else if a.h > 12 { vec![to.h * 60 + to.m] } else { options(Hour { exact: false, ..to }) };
    // "9 sampai 5" dan "7 sampai 9 malam": rentang terpendek yang mungkin.
    let best = begins
        .iter()
        .flat_map(|x| ends.iter().map(move |y| (*x, match (y - x).rem_euclid(1440) { 0 => 1440, n => n })))
        .min_by_key(|r| r.1)
        .unwrap_or((0, 1440));
    (best.0, Some(best.1), guess && !known && hint.is_none())
}

impl Grammar {
    pub fn has_date(&self, s: &str, now: i64) -> bool {
        let t = prepare(s);
        self.task.relative.has(&t) || self.find_day(&t, now).is_some()
    }
    /// Kalimatnya memuat pengulangan yang bisa dipakai tugas.
    pub fn repeats(&self, s: &str) -> bool {
        self.find_repeat(&prepare(s)).is_some()
    }
    /// Pengulangan untuk tugas: paling sering sekali sehari.
    fn find_repeat(&self, t: &[char]) -> Option<(Often, Repeat)> {
        let every = self.find_often(t, true).filter(|e| e.times <= 1 && e.parts.len() <= 1)?;
        let rule = every.rule()?;
        Some((every, rule))
    }

    pub fn read_task(&self, s: &str, now: i64) -> QuickTask {
        let original = prepare(s);
        let Some((every, rule)) = self.find_repeat(&original) else { return self.plain(&original, original.clone(), now, None, ' ') };
        let rest = cut(&original, every.from, every.len);
        let mut plain = self.plain(&original, rest, now, Some(start_of(now)), every.parts.chars().next().unwrap_or(' '));
        let Some(when) = plain.when() else { return plain }; // hanya jadwal, tanpa judul
        if plain.all_day && plain.due.is_none() {
            (plain.start, plain.due) = (None, Some(when));
        }
        // Yang pertama: hari yang cocok mulai dari tanggal yang ditulis, dan jamnya belum lewat.
        let first = rule.next(when, if plain.all_day || day_of(when) > day_of(now) { start_of(when) - 1 } else { now });
        let shift = first - when;
        QuickTask { start: plain.start.map(|t| t + shift), due: plain.due.map(|t| t + shift), repeat: Some(rule.from(first)), ..plain }
    }

    /// `original` kalimat utuh, dipakai sebagai judul bila tidak ada sisa selain jadwalnya. `basis` hari untuk tugas berulang
    /// yang tanggalnya tidak ditulis; jamnya lalu dibaca seperti pada hari biasa: "setiap senin jam 9" berarti pagi, walau sekarang sudah siang.
    fn plain(&self, original: &[char], mut rest: Text, now: i64, basis: Option<i64>, mut part: char) -> QuickTask {
        let t = &self.task;
        let done = |rest: &[char], start: Option<i64>, due: Option<i64>, all_day: bool, name: Option<String>| {
            let name = name.unwrap_or_else(|| self.clean(rest).0);
            if name.is_empty() { QuickTask { title: title(&string(original)), ..Default::default() } } else { QuickTask { title: title(&name), start, due, all_day, repeat: None } }
        };
        let today = start_of(now);
        let (mut from, mut to) = (None, None);
        if let Some(m) = t.relative.find(&rest) {
            let (months, minutes) = self.words.read_length(&rest, &m);
            rest = cut_match(&rest, &m);
            let seconds = (minutes * 60.0).round() as i64;
            if months == 0 && minutes % 1440.0 != 0.0 {
                let at = now + seconds;
                return done(&rest, None, Some(at - at.rem_euclid(60)), false, None);
            }
            from = Some(add_months(today, months as i64) + seconds);
        } else if let Some(day) = self.find_day(&rest, now) {
            let (mut begin, mut end) = (day.from, day.from + day.len);
            let mut at = day.at;
            if day.part != ' ' {
                part = day.part;
            }
            let (_, _, n) = date(day_of(day.at));
            let length = {
                let (y, m, _) = date(day_of(day.at));
                month_length(y, m)
            };
            if day.days > 1 {
                to = Some(day.at + (day.days - 1) * DAY);
            } else if let Some(last) = t.through.from(&rest, end).filter(|m| m.start >= end).and_then(|m| self.day_at(&rest, m.end, now, day.at)) {
                (to, end, part) = (Some(last.0), last.1, ' ');
            } else if let Some((m, d)) = t.last_day.from(&rest, end).filter(|_| day.dated).and_then(|m| m.get("d").map(|at| (m.end, number(&rest, at)))).filter(|x| x.1 > n && x.1 <= length) {
                (to, end) = (Some(day.at + (d - n) * DAY), m);
            } else if let Some((m, d)) = t
                .first_day
                .find(&rest[..begin])
                .filter(|_| day.dated)
                .and_then(|m| m.get("d").map(|at| (m.start, number(&rest, at), m.has("also"))))
                .filter(|x| x.1 > 0 && x.1 < n && (!x.2 || x.1 == n - 1))
                .map(|x| (x.0, x.1))
            {
                (at, to, begin) = (day.at + (d - n) * DAY, Some(day.at), m);
            } else if part == ' '
                && let Some(next) = t.also.from(&rest, end).and_then(|m| self.day_at(&rest, m.end, now, day.at)).filter(|d| d.0 == day.at + DAY)
            {
                (to, end) = (Some(next.0), next.1);
            }
            from = Some(at);
            rest = cut(&rest, begin, end - begin);
            // "Kamis, 31 Desember" dan "besok (25/12)": penyebutan kedua untuk hari yang sama ikut dibuang.
            for m in t.weekday.all(&rest).into_iter().chain(t.calendar.all(&rest)) {
                let same = match numbered(&m, "d", 7) {
                    0 => self.read_date(&rest, &m, now) == from,
                    n => n % 7 == week_day(at),
                };
                if !self.beside(&rest, &m) || !same {
                    continue;
                }
                if part == ' ' && to.is_none() {
                    part = part_of(&m, "");
                }
                rest = cut_match(&rest, &m);
                break;
            }
        }
        from = from.or(basis);
        if from.is_some()
            && to.is_none()
            && part == ' '
            && let Some(m) = t.part_after.find(&rest).or_else(|| t.part_before.find(&rest))
        {
            (part, rest) = (part_of(&m, ""), cut_match(&rest, &m));
        }

        if let Some(clock) = self.find_clock(&rest, from, part, if basis.is_none() { now } else { NEVER_AT }, self.hint_of(original), None) {
            rest = cut(&rest, clock.from, clock.len);
            let mut end = clock.end.or_else(|| self.read_end(&mut rest, clock.from + TRACE, clock.begin, now));
            if let Some(last) = to {
                end = Some(last + end.unwrap_or(clock.begin).rem_euclid(DAY));
            }
            let (name, starts) = self.clean(&rest);
            return match end {
                Some(_) => done(&rest, Some(clock.begin), end, false, Some(name)),
                None if starts => done(&rest, Some(clock.begin), None, false, Some(name)),
                None => done(&rest, None, Some(clock.begin), false, Some(name)),
            };
        }
        let Some(from) = from else {
            let name = string(&t.opening.replace(original, "", |_| ())).trim().to_owned();
            return done(&rest, None, None, false, Some(name));
        };
        if to.is_none()
            && let Some(m) = t.lasting_days.find(&rest)
            && let (0, minutes) = self.words.read_length(&rest, &m)
            && minutes >= 1440.0
            && minutes % 1440.0 == 0.0
        {
            (to, rest) = (Some(from + (minutes as i64 / 1440 - 1) * DAY), cut_match(&rest, &m));
        }
        if part != ' ' && to.is_none() {
            return done(&rest, None, Some(from + hour_of(part) * 3600), false, None);
        }
        let (name, starts) = self.clean(&rest);
        match to {
            Some(_) => done(&rest, Some(from), to, true, Some(name)),
            None if starts => done(&rest, Some(from), None, true, Some(name)),
            None => done(&rest, None, Some(from), true, Some(name)),
        }
    }

    fn find_day(&self, text: &[char], now: i64) -> Option<Day> {
        let t = &self.task;
        let today = start_of(now);
        let found = |m: &Match, at: i64, part: char, dated: bool, days: i64| Some(Day { from: m.start, len: m.len(), at, part, dated, days });
        // Pekan depan dihitung mulai hari Senin.
        let monday = today - (week_day(now) + 6) % 7 * DAY;
        let weekend = monday + 5 * DAY;
        if let Some(m) = t.day_of_next_week.find(text) {
            return found(&m, monday + (6 + numbered(&m, "d", 7)) * DAY, part_of(&m, ""), false, 1);
        }
        let numbers = t.day_number.all(text);
        for m in numbers.iter().filter(|m| m.has("next")) {
            if let Some(at) = self.read_date(text, m, now) {
                return found(m, at, ' ', true, 1);
            }
        }
        if let Some(m) = t.next_weekend.find(text) {
            return found(&m, weekend + 7 * DAY, ' ', false, 2);
        }
        if let Some(m) = t.near.find(text) {
            let at = if m.has("tomorrow") {
                today + DAY
            } else if m.has("later") {
                today + 2 * DAY
            } else if m.has("week") {
                today + 7 * DAY
            } else if m.has("month") {
                add_months(today, 1)
            } else {
                today
            };
            return found(&m, at, part_of(&m, ""), false, 1);
        }
        for m in t.calendar.all(text).iter().chain(&numbers) {
            if let Some(at) = self.read_date(text, m, now) {
                return found(m, at, ' ', true, 1);
            }
        }
        for m in t.weekday_number.all(text) {
            // "Senin 4" bisa berarti pukul 4, kecuali disambung hari lain: "Senin 11 sampai Jumat 15".
            let follows = || t.through.from(text, m.end).is_some_and(|to| t.weekday_number.from(text, to.end).is_some_and(|second| second.start == to.end));
            if let Some(at) = self.read_date(text, &m, now)
                && week_day(at) == numbered(&m, "d", 7) % 7
                && (date(day_of(at)).2 > 12 || follows())
            {
                return found(&m, at, ' ', true, 1);
            }
        }
        if let Some(m) = t.month_end.find(text) {
            let (y, n, _) = date(day_of(now));
            return found(&m, days(y, n, month_length(y, n)) * DAY, ' ', false, 1);
        }
        if let Some(m) = t.weekend.find(text) {
            return if today > weekend { found(&m, today, ' ', false, 1) } else { found(&m, weekend, ' ', false, 2) };
        }
        let m = t.weekday.find(text)?;
        let ahead = (numbered(&m, "d", 7) % 7 - week_day(now) + 7) % 7;
        if m.has("eve") {
            return found(&m, today + (ahead + 6) % 7 * DAY, 'n', false, 1);
        }
        found(&m, today + if ahead == 0 { 7 } else { ahead } * DAY, part_of(&m, ""), false, 1)
    }

    /// Hari yang ditulis tepat di tempat ini, untuk ujung sebuah rentang yang mulai pada `after`, dan letak akhirnya.
    fn day_at(&self, text: &[char], from: usize, now: i64, after: i64) -> Option<(i64, usize)> {
        // Bekas di depannya menandai bahwa di sini memang diharapkan sebuah hari, jadi singkatannya boleh dibaca.
        let tail: Text = std::iter::once(MARK).chain(text[from..].iter().copied()).collect();
        for today in [now, after] {
            let day = self.find_day(&tail, today)?;
            // "Rabu 7 Jan": nama harinya mendahului tanggalnya.
            let lead = string(&tail[1.min(day.from)..day.from]);
            let lead: Text = lead.trim_matches([' ', ',']).chars().collect();
            if !lead.is_empty() && !self.task.weekday.find(&lead).is_some_and(|m| m.start == 0 && m.end == lead.len()) {
                return None;
            }
            if day.at > after && day.at < add_months(after, 12) {
                return Some((day.at, from + day.from + day.len - 1));
            }
        }
        None
    }

    /// `part` bagian hari yang sudah terbaca di tempat lain; `at` letak yang diwajibkan.
    pub fn find_clock(&self, text: &[char], day: Option<i64>, part: char, now: i64, hint: Option<i64>, at: Option<usize>) -> Option<Clock> {
        let (t, p) = (&self.task, &self.words);
        let all = match at {
            Some(place) => t.clock.from(text, place).into_iter().collect(),
            None => t.clock.all(text),
        };
        for m in all {
            if at.is_some_and(|a| m.start != a) {
                break;
            }
            let has = |name: &str| m.has(name);
            let Some(first) = self.read_hour(text, &m, "", "0") else { continue };
            // "9.00 - 7 jan": yang kedua tanggal, bukan jam.
            let link = m.get("link");
            let is_date = |i: usize| t.calendar.from(text, i).is_some_and(|d| d.start == i && self.read_date(text, &d, now).is_some());
            let second = link.filter(|l| !is_date(l.1)).and_then(|_| self.read_hour(text, &m, "2", "3"));
            let (ranged, digits, solid) = (second.is_some(), has("h"), has("solid"));
            let written = m.get("s").is_some_and(|s| of(text, s) != "." || m.get("h").is_some_and(|h| h.1 - h.0 == 2));
            let sure = at.is_some()
                || has("k")
                || has("mark")
                || has("mark2")
                || first.half != ' '
                || second.is_some_and(|s| s.half != ' ')
                || has("lead") && ranged
                || p.before.read(&m, "").is_some()
                || digits && (first.part != ' ' || second.is_some_and(|s| s.part != ' '))
                || digits && !solid && (written || p.after.read(&m, "").is_some() && !has("q"))
                || digits && !solid && has("beside") && (ranged || has("t")) && t.unit_next.from(text, m.end).is_none();
            if !sure {
                continue; // "beli 2 buku" bukan jam
            }

            let (begin, length, guess) = resolve(if first.part == ' ' { Hour { part, ..first } } else { first }, second, hint);
            let today = start_of(now);
            let base = day.unwrap_or(today);
            // "Besok malam jam 1" sudah lewat tengah malam; "besok jam 1 malam" tetap besok.
            let mut start = base + (begin + if part == 'n' && first.part == ' ' && begin < 300 { 1440 } else { 0 }) * 60;
            let mut end = length.map(|n| start + n * 60);
            if start <= now && base == today {
                // Jam yang sudah lewat hari ini berarti malamnya, atau besok bila harinya tidak disebut.
                let hour = start.rem_euclid(DAY) / 3600;
                let mut shift = 0;
                if guess && (1..12).contains(&hour) && start + 12 * 3600 > now && end.is_none_or(|e| e + 12 * 3600 <= base + DAY) {
                    shift = 12 * 3600;
                } else if day.is_none() || hour < 5 && first.part == 'n' {
                    shift = DAY;
                }
                (start, end) = (start + shift, end.map(|e| e + shift));
            }
            if let Some(zone) = t.zones.read(&m, "") {
                let shift = crate::core::zones::here(start) - zone as i64 * 3600;
                (start, end) = (start + shift, end.map(|e| e + shift));
            }
            // Kata seperti "de" atau "from" hanya bagian dari jamnya bila yang ditulis rentang.
            let from = m.get("lead").filter(|_| !ranged).map_or(m.start, |l| l.1);
            let to = link.filter(|_| !ranged).map_or(m.end, |l| l.0);
            return Some(Clock { begin: start, end, from, len: to - from, both: ranged && link.is_some_and(|l| t.both.has(&text[l.0..l.1])) });
        }
        if at.is_none()
            && let Some(m) = t.moment.find(text)
        {
            let when = day.unwrap_or(start_of(now)) + self.moment_of(&m) * 60;
            return Some(Clock { begin: if day.is_none() && when <= now { when + DAY } else { when }, end: None, from: m.start, len: m.len(), both: false });
        }
        None
    }

    /// Menit sejak tengah malam untuk saat yang punya nama.
    fn moment_of(&self, m: &Match) -> i64 {
        match self.words.moments.read(m, "").unwrap_or(0) as i64 {
            v @ ..100 => v * 60,
            v => v / 100 * 60 + v % 100,
        }
    }

    fn read_hour(&self, text: &[char], m: &Match, id: &str, lead: &str) -> Option<Hour> {
        let (h, t) = (m.get(&format!("h{id}")), m.get(&format!("t{id}")));
        let hour = h.map(|at| number(text, at)).or_else(|| self.words.hours.read(m, id).map(i64::from))?;
        let minute = t.map_or(0, |at| number(text, at));
        if hour > 24 || minute > 59 {
            return None;
        }
        let part = part_of(m, id);
        Some(Hour {
            h: hour,
            m: minute + self.words.shift(text, m, id),
            half: if m.has(&format!("am{id}")) { 'a' } else if m.has(&format!("pm{id}")) { 'p' } else { ' ' },
            part: if part != ' ' { part } else { part_of(m, lead) },
            exact: t.is_some() && (h.is_some_and(|h| h.1 - h.0 == 2) || self.words.w.written_clock),
        })
    }

    /// Jam kira-kira dari kata di judulnya, misalnya "makan malam" atau "lunch".
    pub fn hint_of(&self, text: &[char]) -> Option<i64> {
        let t = &self.task;
        let one = |mut all: Vec<i64>| {
            all.sort_unstable();
            all.dedup();
            (all.len() == 1).then(|| all[0])
        };
        let hints: Vec<i64> = t.hint_word.all(text).iter().filter_map(|m| t.hints.read(m, "").map(i64::from)).collect();
        if !hints.is_empty() {
            return one(hints);
        }
        one(t.part_word
            .all(text)
            .iter()
            .map(|m| match part_of(m, "") {
                'm' => 9,
                's' => 13,
                'a' => 16,
                _ => 22,
            })
            .collect())
    }

    /// Waktu selesai yang ditulis terpisah: "sampai tengah malam", "sampai minggu jam 8", atau "selama 2 jam".
    fn read_end(&self, text: &mut Text, from: usize, begin: i64, now: i64) -> Option<i64> {
        let t = &self.task;
        if let Some(m) = t.through_moment.from(text, from) {
            let end = start_of(begin) + self.moment_of(&m) * 60;
            *text = cut_match(text, &m);
            return Some(if end > begin { end } else { end + DAY });
        }
        if let Some(m) = t.lasting.from(text, from) {
            let (months, minutes) = self.words.read_length(text, &m);
            *text = cut_match(text, &m);
            return Some(add_months(begin, months as i64) + (minutes * 60.0).round() as i64);
        }
        let at = t.through.from(text, from)?.end;
        if let Some((day, end)) = self.day_at(text, at, now, start_of(begin)) {
            let next = end + text[end..].iter().take_while(|c| matches!(c, ' ' | ',')).count();
            let time = self.find_clock(text, Some(day), ' ', now, None, Some(next));
            *text = cut(text, from, time.as_ref().map_or(end, |c| c.from + c.len) - from);
            return Some(time.map_or(day + begin.rem_euclid(DAY), |c| c.begin));
        }
        let clock = self.find_clock(text, Some(start_of(begin)), ' ', begin, None, Some(at))?;
        let after = clock.from + clock.len;
        let late = self.day_at(text, after, now, start_of(begin));
        *text = cut(text, from, late.map_or(after, |l| l.1) - from);
        Some(match late {
            Some((day, _)) => day + clock.begin.rem_euclid(DAY),
            None if clock.begin > begin => clock.begin,
            None => clock.begin + DAY,
        })
    }

    fn beside(&self, text: &[char], m: &Match) -> bool {
        self.task.mark_ahead.has(&text[m.end..]) || self.task.mark_behind.has(&text[..m.start])
    }

    fn read_date(&self, text: &[char], m: &Match, now: i64) -> Option<i64> {
        let read = |name: &str| m.get(name).map(|at| number(text, at));
        let (this_year, this_month, _) = date(day_of(now));
        let named = numbered(m, "m", 12);
        let mut day = read("d").or_else(|| self.task.day_words.read(m, "").map(i64::from)).unwrap_or(0);
        let (mut month, mut monthly) = (named, false);
        if named == 0 {
            if let (Some(a), b) = (read("a"), read("b").unwrap_or(0)) {
                // Urutannya mengikuti kebiasaan bahasanya, kecuali bila hanya satu yang mungkin.
                (day, month) = if self.habits.month_first { (b, a) } else { (a, b) };
                if month > 12 && day <= 12 {
                    (day, month) = (month, day);
                }
            } else if let Some(b) = read("b") {
                month = b;
            } else {
                let next = m.has("next");
                (month, monthly) = (if next { this_month % 12 + 1 } else { this_month }, !next);
            }
        }
        if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
            return None;
        }
        if let Some(y) = read("y") {
            let y = if y < 100 { 2000 + y } else { y };
            return ((1..=9998).contains(&y) && day <= month_length(y, month)).then(|| days(y, month, day) * DAY);
        }
        // Tanpa tahun atau bulan: yang terdekat mulai hari ini, dan hanya bulan yang memang punya tanggal itu.
        let mut first = days(this_year, month, 1) * DAY;
        for _ in 0..9 {
            let (y, n, _) = date(day_of(first));
            if day <= month_length(y, n) && first + (day - 1) * DAY >= start_of(now) {
                return Some(first + (day - 1) * DAY);
            }
            first = add_months(first, if monthly { 1 } else { 12 });
        }
        None
    }
}
