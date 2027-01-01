//! Membaca jadwal, pengulangan, dan uang dari kalimat biasa dalam bahasa tampilan atau bahasa Inggris.
mod grammar;
mod money;
mod regex;
mod reminders;
mod tasks;
mod words;

use super::{
    culture::{self, Habits},
    repeat::Repeat,
};
use crate::clock::{DAY, day_of};
use grammar::Grammar;
pub use money::UNIT;
use std::{cell::RefCell, rc::Rc};

/// Semua waktu adalah jam setempat, detik sejak 1970.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct QuickTask {
    pub title: String,
    pub start: Option<i64>,
    pub due: Option<i64>,
    pub all_day: bool,
    /// Aturan pengulangannya; jadwalnya adalah kejadian yang pertama.
    pub repeat: Option<Repeat>,
}

impl QuickTask {
    pub fn when(&self) -> Option<i64> {
        self.start.or(self.due)
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct QuickReminder {
    pub text: String,
    /// Jarak pengulangan; nol bila jamnya tetap.
    pub minutes: i64,
    /// Jam tetap sebagai detik sejak tengah malam, setiap hari atau menurut `repeat`.
    pub times: Vec<i64>,
    pub repeat: Option<Repeat>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct QuickMoney {
    /// Dalam perseribu; pengeluaran bernilai negatif.
    pub amount: i64,
    pub category: String,
    pub note: String,
}

thread_local! {
    static GRAMMAR: RefCell<Option<Rc<Grammar>>> = const { RefCell::new(None) };
}

/// Aturan bahasa yang dipakai sekarang. Disusun saat pertama dibutuhkan.
fn grammar() -> Rc<Grammar> {
    now(crate::lang::code(), culture::habits())
}
fn now(code: &'static str, habits: Habits) -> Rc<Grammar> {
    GRAMMAR.with_borrow_mut(|g| match g {
        Some(g) if g.code == code && g.habits == habits => g.clone(),
        _ => g.insert(Rc::new(Grammar::new(code, habits))).clone(),
    })
}
/// Melepas aturannya; dipanggil saat halaman yang memakainya ditutup.
pub fn forget() {
    GRAMMAR.set(None);
}

/// "rapat besok jam 10 sampai 11", "bayar pajak 28 des", "angkat jemuran 10 menit lagi", "buang sampah setiap senin dan kamis".
pub fn task(text: &str, now: i64) -> QuickTask {
    grammar().read_task(text, now)
}
/// Tugas yang ditulis di halaman kalender; tanpa tanggal berarti tanggal yang sedang dipilih.
pub fn task_on(text: &str, day: i64, now: i64) -> QuickTask {
    grammar().read_task_on(text, day, now)
}
/// "minum obat setiap 2 jam", "jurnal setiap hari 21.00", "futsal setiap rabu jam 7 malam".
pub fn reminder(text: &str) -> Option<QuickReminder> {
    grammar().read_reminder(text)
}
/// "kopi 25rb", "+5jt gaji", "makan siang 32.000 #kantor".
pub fn money(text: &str, decimals: u32) -> Option<QuickMoney> {
    grammar().read_money(text, decimals)
}
/// Kata untuk menulis waktu mulai yang bisa dibaca kembali.
pub fn start_word() -> String {
    grammar().start_word().to_owned()
}

impl Grammar {
    fn read_task_on(&self, text: &str, day: i64, now: i64) -> QuickTask {
        let (day, same, dated) = (day_of(day) * DAY, day_of(day) == day_of(now), self.has_date(text, now));
        if !same && !dated && self.repeats(text) {
            return self.read_task(text, day);
        }
        let task = self.read_task(text, if same || dated { now } else { day - 1 });
        if task.when().is_none() { QuickTask { due: Some(day), all_day: true, ..task } } else { task }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::{date, days};
    use serde_json::Value;

    /// Kamis, 24 Desember 2026 pukul 14.05.
    fn now() -> i64 {
        days(2026, 12, 24) * DAY + 14 * 3600 + 300
    }
    fn show(t: Option<i64>, all_day: bool) -> String {
        let Some(t) = t else { return String::new() };
        let ((y, m, d), s) = (date(day_of(t)), t.rem_euclid(DAY));
        if all_day { format!("{y}-{m:02}-{d:02}") } else { format!("{y}-{m:02}-{d:02} {:02}:{:02}", s / 3600, s / 60 % 60) }
    }

    /// Kalimat contoh yang sama dengan tes versi C#.
    #[test]
    fn kalimat_biasa_terbaca_dalam_semua_bahasa() {
        let mut wrong = vec![];
        for code in ["id", "en", "ms", "ru", "es"] {
            let _bahasa = crate::lang::only(code);
            let g = Grammar::new(code, Habits::of(code));
            let all: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(format!("tests/data/kalimat.{code}.json")).unwrap()).unwrap();
            for x in all {
                let read = |name: &str| x[name].as_str().unwrap_or_default().to_owned();
                let whole = |name: &str| x[name].as_i64().unwrap_or(0);
                let text = read("text");
                let (want, got) = match read("type").as_str() {
                    "task" => {
                        let t = g.read_task(&text, now());
                        (
                            format!("{}|{}|{}|{}", read("title"), read("start"), read("due"), read("repeat")),
                            format!("{}|{}|{}|{}", t.title, show(t.start, t.all_day), show(t.due, t.all_day), t.repeat.map_or(String::new(), Repeat::text)),
                        )
                    }
                    "reminder" => {
                        let want = if x["title"].is_null() {
                            "tidak ada".into()
                        } else {
                            format!("{}|{} menit|{} bulan|hari {}|tanggal {}|{}", read("title"), whole("every"), whole("months"), read("days"), whole("date"), read("at"))
                        };
                        let got = g.read_reminder(&text).map_or("tidak ada".into(), |r| {
                            use crate::core::repeat::Unit;
                            // Aturannya diuraikan lagi: beberapa hari atau pekan sekali menjadi menit, sisanya bulan, hari, atau tanggal.
                            let u = r.repeat.unwrap_or(Repeat::new(Unit::Day, 0, 0, 0));
                            let span = if u.unit == Unit::Day { u.every * 1440 } else if u.unit == Unit::Week && u.days == 0 { u.every * 10_080 } else { 0 };
                            let days: String = (1..=7).filter(|d| u.days >> (d % 7) & 1 == 1).map(|d| d.to_string()).collect();
                            let times: Vec<String> = r.times.iter().map(|t| format!("{:02}:{:02}", t / 3600, t / 60 % 60)).collect();
                            format!("{}|{} menit|{} bulan|hari {days}|tanggal {}|{}", r.text, r.minutes + span as i64, if u.unit == Unit::Month && u.date == 0 { u.every } else { 0 }, u.date, times.join(", "))
                        });
                        (want, got)
                    }
                    _ => {
                        let want = x["amount"].as_f64().map_or("tidak ada".into(), |a| format!("{}|{}|{}", (a * 1000.0).round() as i64, read("category"), read("note")));
                        let got = g.read_money(&text, x["decimals"].as_u64().unwrap_or(2) as u32).map_or("tidak ada".into(), |m| format!("{}|{}|{}", m.amount, m.category, m.note));
                        (want, got)
                    }
                };
                if want != got {
                    wrong.push(format!("[{code}] {text}\n    harus {want}\n    dapat {got}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{} salah\n{}", wrong.len(), wrong.join("\n"));
    }

    /// Kalimat dibaca di setiap ketikan, jadi yang setengah jadi atau tidak masuk akal pun tidak boleh menggagalkan apa-apa.
    #[test]
    fn kalimat_acak_tidak_pernah_menggagalkan() {
        const ODD: &str = "1 12 31 29 24 00 99 2027 1/2 31.12 29.02.2027 2027-02-30 9.30 25:61 24:00 0930 - – , . ( ) / : @ + % 1.000 0,5 99999999999999999999 ½ ٣ İ";
        let mut seed = 24_122_026u32;
        let mut random = |most: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as usize % most
        };
        for code in ["id", "ru"] {
            let _bahasa = crate::lang::only(code);
            let g = Grammar::new(code, Habits::of(code));
            let all: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(format!("tests/data/kalimat.{code}.json")).unwrap()).unwrap();
            let words: Vec<&str> = all.iter().filter_map(|x| x["text"].as_str()).flat_map(|t| t.split(' ')).chain(ODD.split(' ')).collect();
            for _ in 0..400 {
                let text = (0..=random(10)).map(|_| words[random(words.len())]).collect::<Vec<_>>().join(" ");
                let now = [now(), days(2027, 1, 31) * DAY + 86_399, days(2028, 2, 29) * DAY][random(3)];
                let task = g.read_task(&text, now);
                assert!(task.start.is_none_or(|a| task.due.is_none_or(|b| a <= b)), "{text}: selesai sebelum mulai");
                assert!(!task.title.contains('\u{1}'), "{text}");
                g.read_task_on(&text, now + 40 * DAY, now);
                g.read_money(&text, 3);
                if let Some(r) = g.read_reminder(&text) {
                    let item = crate::core::reminders::Reminder::new(r, 1, now);
                    assert!(item.next() > now && !item.interval().is_empty(), "{text}");
                }
            }
        }
    }

    #[test]
    fn jam_dengan_zona_waktu_diubah_ke_waktu_setempat() {
        let _bahasa = crate::lang::only("id");
        let (g, day) = (Grammar::new("id", Habits::of("id")), days(2026, 12, 25) * DAY);
        let here = crate::core::zones::here(day);
        assert_eq!(g.read_task("rapat besok pukul 19.00 WIB", now()).due, Some(day + 12 * 3600 + here));
        assert_eq!(g.read_task("rapat besok jam 10 pagi wit", now()).due, Some(day + 3600 + here));
    }

    #[test]
    fn tugas_di_hari_kalender_yang_dipilih() {
        let _bahasa = crate::lang::only("id");
        let day = days(2026, 12, 28) * DAY;
        for (text, due, all_day) in [
            ("rapat jam 10", day + 10 * 3600, false),
            ("beli kado", day, true),
            ("rapat besok jam 10", day - 3 * DAY + 10 * 3600, false),
            ("jemput adik jumat", day - 3 * DAY, true),
            ("siram tanaman setiap hari", day, true),
            ("lari setiap hari jam 7", day + 7 * 3600, false),
        ] {
            let t = task_on(text, day, now());
            assert_eq!((t.due, t.all_day), (Some(due), all_day), "{text}");
        }
        forget();
    }
}
