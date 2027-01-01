//! Pengulangan dan jam-jamnya untuk pengingat.
use super::{
    QuickReminder,
    grammar::*,
    regex::{NEVER, Regex, Values, any},
    tasks::{Hour, NEVER_AT, resolve},
};
use crate::{
    clock::DAY,
    core::repeat::{Repeat, Unit, WORKDAYS},
};

pub struct ReminderRules {
    every_date: Regex,
    every_workday: Regex,
    every_weekend: Regex,
    every_days: Regex,
    times_a_day: Regex,
    repeats: Regex,
    daily: Regex,
    every: Regex,
    again: Regex,
    joint: Regex,
    bare_hour: Regex,
    is_week: Regex,
    days_through: Regex,
    days_and: Regex,
    times: Values,
    minutes: Values,
    months: Values,
}

impl ReminderRules {
    pub fn new(p: &Pieces) -> ReminderRules {
        let w = &p.w;
        let (times, minutes, months) = (Values::new("ta", w.times_a_day.0.clone()), Values::new("rm", w.repeats.0.clone()), Values::new("ro", w.repeat_months.0.clone()));
        // "c/8 horas" menempel pada garis miringnya.
        let every = format!(r"{}(?:\s+|(?<=/)\s*)", any(&w.every));
        let again = format!(r"(?:{every}|{}\s+)", any(&w.weekly));
        let and = format!(r"(?:\s*(?:[,/+]|{}{END})\s*)+", p.and);
        let names = if w.weekdays.is_empty() {
            NEVER.into()
        } else {
            let all: Vec<String> = w
                .weekdays
                .iter()
                .enumerate()
                .map(|(i, x)| {
                    let short = w.short_days.get(i).map_or(vec![], |s| choices(s));
                    format!("(?<d{}>{})", i + 1, any(choices(x).into_iter().chain(short)))
                })
                .collect();
            format!("(?:{})", all.join("|"))
        };
        let day = format!(r"(?<lead>{}\s+)*(?:(?<eve>{})\s+)?{names}", any(&w.day_lead), any(&w.eve));
        let days = format!(r"{day}(?:(?:{and}|{})(?:{again})?{day})*(?:\s+{})?", p.range, any(&w.day_tail));
        let dates = any(w.every_date.iter().map(|t| t.replace("{d}", r"(?<d>\d{1,2})")));
        let ranges = any(w.every_days.iter().map(|t| t.replace("{d}", &days).replace("{r}", &format!("(?<loose>){day}{}{day}", p.range))));
        let count = format!(r"(?:(?<n>\d{{1,2}})|{})", p.numbers.pattern(""));
        let tail = any(&w.every_tail);
        ReminderRules {
            every_date: new(format!("{START}{dates}{END}")),
            every_workday: new(format!("{START}{}{END}", any(&w.every_workday))),
            every_weekend: new(format!("{START}{}{END}", any(&w.every_weekend))),
            every_days: new(format!("{START}(?:{again}{days}|{ranges}){END}")),
            times_a_day: new(format!("{START}{}{END}", times.filled("", |t| t.replace("{n}", &count)))),
            repeats: new(format!("{START}(?:{}|{}){END}", minutes.pattern(""), months.pattern(""))),
            daily: new(format!(r"{START}(?:{}|{every}{part}(?:{and}(?:{every})?{part})*|{}(?=\s+{}\s*\d)){END}", any(&w.daily), any(&w.every), p.at, part = p.part(""))),
            every: new(format!(
                r"{START}(?:{every}(?:(?:{})?{}(?:\s*,?\s*(?:{}\s+)?{}{})?|{})(?:\s+{tail})?|{}\s+{tail}){END}",
                p.number(""),
                p.unit(""),
                p.and,
                p.number("b"),
                p.unit("b"),
                p.span(""),
                p.length
            )),
            again: new(format!("{START}{again}")),
            joint: new(format!(r"\G[\s{MARK}]*(?:(?:[,;/+]|{}{END})\s*)+", p.and)),
            bare_hour: new(format!(r"{MARK}\s*(?<h>\d{{1,2}})(?![\w.:,/-])")),
            is_week: new(format!("^{}$", any(&w.week))),
            days_through: new(format!("^{}", p.range)),
            days_and: new(format!(r"^\s*(?:[,/+]|{}{END})", p.and)),
            times,
            minutes,
            months,
        }
    }
}

/// Seberapa sering sesuatu berulang, dan letaknya di kalimat.
#[derive(Clone, Debug, Default)]
pub struct Often {
    pub from: usize,
    pub len: usize,
    /// Jaraknya dalam menit, bila bukan hari atau tanggal tertentu.
    pub minutes: f64,
    pub months: i32,
    pub weekdays: u8,
    pub month_day: i32,
    /// Berapa kali sehari, bila jamnya tidak ditulis.
    pub times: i32,
    pub parts: String,
}

impl Often {
    /// Aturan menurut kalender, atau None bila jaraknya kurang dari sehari atau bukan kelipatannya.
    pub fn rule(&self) -> Option<Repeat> {
        if self.weekdays != 0 {
            return Some(Repeat::new(Unit::Week, 1, self.weekdays, 0));
        }
        if self.month_day != 0 {
            return Some(Repeat::new(Unit::Month, 1, 0, self.month_day));
        }
        if self.months > 0 {
            return (self.months <= 120).then(|| Repeat::new(Unit::Month, self.months, 0, 0));
        }
        if !(1440.0..=1440.0 * 120.0).contains(&self.minutes) || self.minutes % 1440.0 != 0.0 {
            return None;
        }
        let n = self.minutes as i32;
        Some(if n % 10_080 == 0 { Repeat::new(Unit::Week, n / 10_080, 0, 0) } else { Repeat::new(Unit::Day, n / 1440, 0, 0) })
    }
}

impl Grammar {
    /// "minum obat tiap hari jam 8"; None bila kalimatnya tidak memuat pengulangan.
    pub fn read_reminder(&self, s: &str) -> Option<QuickReminder> {
        let text = prepare(s);
        let every = self.find_often(&text, false)?;
        let rule = every.rule();
        let mut text = cut(&text, every.from, every.len);
        let mut parts = every.parts.clone();
        if parts.is_empty()
            && let Some(m) = self.task.part_after.find(&text)
        {
            (parts, text) = (part_of(&m, "").to_string(), cut_match(&text, &m));
        }
        let by_day = every.weekdays != 0 || every.month_day != 0;
        let daily = by_day || every.minutes == 1440.0;
        let close = every.minutes > 0.0 && every.minutes < 1440.0;
        let (mut times, window) = self.read_times(&mut text, &parts, close.then_some(every.minutes));
        let name = title(&self.clean(&text).0);
        if name.is_empty() || every.minutes < 0.0 || every.minutes > 1440.0 * 366.0 || every.months > 120 {
            return None;
        }
        if times.is_empty() && (by_day || every.months > 0 || every.times > 0) {
            times = if every.times > 1 { spread(every.times) } else { vec![hour_of('m') * 3600] };
        }
        if !times.is_empty() && (window || daily || rule.is_some()) {
            return Some(QuickReminder { text: name, minutes: 0, times, repeat: rule.filter(|_| !daily || by_day) });
        }
        Some(QuickReminder { text: name, minutes: every.minutes.round_ties_even() as i64, times: vec![], repeat: None })
    }

    /// Pada tugas, "senin sampai jumat" adalah lamanya, bukan pengulangan, kecuali didahului "setiap".
    pub fn find_often(&self, text: &[char], task: bool) -> Option<Often> {
        let r = &self.remind;
        let stated = |from: usize, to: usize| !task || r.again.has(&text[from..to]);
        // "By the end of the month" pada tugas adalah tenggat sekali saja.
        if let Some(m) = r.every_date.all(text).into_iter().find(|m| stated(m.start, m.end) || !self.task.month_end.has(&text[m.start..m.end])) {
            let day = m.get("d").map_or(31, |at| number(text, at)) as i32;
            return (1..=31).contains(&day).then(|| Often { from: m.start, len: m.len(), month_day: day, ..Default::default() });
        }
        if let Some(m) = r.every_workday.all(text).into_iter().find(|m| stated(m.start, m.end)) {
            return Some(Often { from: m.start, len: m.len(), weekdays: WORKDAYS, ..Default::default() });
        }
        if let Some(m) = r.every_weekend.find(text) {
            return Some(Often { from: m.start, len: m.len(), weekdays: 0b1000001, ..Default::default() });
        }
        if let Some(m) = r.every_days.all(text).into_iter().find(|m| !m.has("loose") || stated(m.start, m.end)) {
            let at = Often { from: m.start, len: m.len(), ..Default::default() };
            let mut named: Vec<(usize, usize, usize)> = (1..=7).flat_map(|d| m.each(&format!("d{d}")).into_iter().map(move |c| (d, c.0, c.1))).collect();
            named.sort_by_key(|n| n.1);
            // "setiap minggu" berarti sepekan sekali; harinya ditulis "setiap hari minggu".
            if let [(_, from, to)] = named[..]
                && !m.has("lead")
                && r.is_week.has(&text[from..to])
            {
                return Some(Often { minutes: 10_080.0, ..at });
            }
            let mut mask = 0u8;
            for (i, (day, from, _)) in named.iter().enumerate() {
                if let Some((last, _, to)) = i.checked_sub(1).map(|i| named[i]) {
                    let between = &text[to.min(*from)..*from];
                    if !between.is_empty() && !r.days_and.has(between) && r.days_through.has(between) {
                        let mut d = last;
                        while d != *day {
                            mask |= 1 << (d % 7);
                            d = d % 7 + 1;
                        }
                    }
                }
                mask |= 1 << (day % 7);
            }
            let eve = m.has("eve");
            return Some(Often { weekdays: if eve { (mask >> 1 | mask << 6) & 127 } else { mask }, parts: if eve { "n".into() } else { String::new() }, ..at });
        }
        if let Some(m) = r.times_a_day.find(text) {
            let n = match r.times.read(&m, "") {
                Some(n) if n > 0 => n,
                _ => m.get("n").map(|at| number(text, at) as i32).or_else(|| self.words.numbers.read(&m, "")).unwrap_or(0),
            };
            return (1..=12).contains(&n).then(|| Often { from: m.start, len: m.len(), minutes: 1440.0, times: n, ..Default::default() });
        }
        if let Some(m) = r.repeats.find(text) {
            return Some(Often { from: m.start, len: m.len(), minutes: r.minutes.read(&m, "").unwrap_or(0) as f64, months: r.months.read(&m, "").unwrap_or(0), ..Default::default() });
        }
        if let Some(m) = r.daily.find(text) {
            let parts = [('m', "mo"), ('s', "no"), ('a', "af"), ('n', "ni")].into_iter().filter(|p| m.has(p.1)).map(|p| p.0).collect();
            return Some(Often { from: m.start, len: m.len(), minutes: 1440.0, parts, ..Default::default() });
        }
        let m = r.every.find(text)?;
        let (months, minutes) = self.words.read_length(text, &m);
        Some(Often { from: m.start, len: m.len(), minutes: if minutes == 0.0 && months == 0 { -1.0 } else { minutes }, months, ..Default::default() })
    }

    /// Jam-jam dalam sehari sebagai detik sejak tengah malam, diurutkan, dan apakah berasal dari sebuah rentang.
    /// `step` jarak dalam menit untuk "setiap jam dari 9 sampai 17", yang menjadi jam-jam tetap.
    fn read_times(&self, text: &mut Text, parts: &str, step: Option<f64>) -> (Vec<i64>, bool) {
        let part = if parts.chars().count() == 1 { parts.chars().next().unwrap_or(' ') } else { ' ' };
        let mut times = vec![];
        if let Some(clock) = self.find_clock(text, Some(0), part, NEVER_AT, self.hint_of(text), None) {
            if let Some(minutes) = step {
                // Jam tunggal pada pengulangan yang rapat, seperti "setiap 2 jam mulai jam 8", belum bisa diikuti.
                let Some(last) = clock.end.filter(|e| (e - clock.begin) as f64 / 60.0 / minutes <= 200.0) else { return (times, false) };
                let mut at = clock.begin as f64;
                while at <= last as f64 {
                    times.push((at as i64).rem_euclid(DAY));
                    at += minutes * 60.0;
                }
                *text = cut(text, clock.from, clock.len);
                return (times, true);
            }
            let mut next = Some(clock);
            while let Some(c) = next {
                times.push(c.begin.rem_euclid(DAY));
                if let (true, Some(second)) = (c.both, c.end) {
                    times.push(second.rem_euclid(DAY));
                }
                *text = cut(text, c.from, c.len);
                let from = c.from + TRACE;
                next = self.remind.joint.from(text, from).and_then(|j| self.find_clock(text, Some(0), ' ', NEVER_AT, None, Some(j.end)));
                if let Some(more) = &next {
                    text[from..more.from].fill(' ');
                }
            }
        } else if step.is_none()
            && let Some(m) = self.remind.bare_hour.find(text)
            && let Some(h) = m.get("h").map(|at| number(text, at)).filter(|h| *h <= 24)
        {
            times.push((resolve(Hour { h, m: 0, half: ' ', part, exact: false }, None, None).0 * 60).rem_euclid(DAY));
            *text = cut_match(text, &m);
        } else if step.is_none() {
            times.extend(parts.chars().map(|c| hour_of(c) * 3600));
        }
        times.sort_unstable();
        times.dedup();
        (times, false)
    }
}

/// "3 kali sehari": dibagi rata dari pukul 08.00 sampai 20.00.
fn spread(times: i32) -> Vec<i64> {
    (0..times).map(|i| 8 * 3600 + ((i * 720) as f64 / (times - 1) as f64 / 5.0).round_ties_even() as i64 * 300).collect()
}
