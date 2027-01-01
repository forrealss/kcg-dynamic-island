use super::{
    culture::{capital, clock, day_text, inline, typed_clock},
    quick::{QuickTask, start_word},
    repeat::Repeat,
};
use crate::{
    clock::{DAY, date, day_of},
    lang::{f, t},
};
use serde::{Deserialize, Deserializer, Serialize};

/// Semua waktu adalah jam setempat, detik sejak 1970.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Task {
    pub id: u64,
    pub title: String,
    #[serde(default)]
    pub start: Option<i64>,
    /// Rilis 0.1.0 menamainya "when".
    #[serde(default, alias = "when")]
    pub due: Option<i64>,
    pub all_day: bool,
    #[serde(default)]
    pub repeat: Option<Repeat>,
    #[serde(default)]
    pub created: i64,
    pub done: Option<i64>,
    /// Semua saat pengingat sampai waktu ini sudah dianggap terlewati.
    #[serde(deserialize_with = "alerted")]
    pub alerted: i64,
    #[serde(default)]
    pub snooze: Option<i64>,
}

/// Rilis 0.1.0 hanya mencatat apakah pengingatnya sudah tampil.
fn alerted<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Saved {
        At(i64),
        Shown(bool),
    }
    Ok(match Saved::deserialize(d)? {
        Saved::At(t) => t,
        Saved::Shown(true) => i64::MAX,
        Saved::Shown(false) => 0,
    })
}

#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
pub enum Group {
    Overdue,
    Today,
    Tomorrow,
    Later,
    Someday,
    Done,
}

impl Group {
    pub const ALL: [(Group, &str); 6] =
        [(Group::Overdue, "Terlambat"), (Group::Today, "Hari ini"), (Group::Tomorrow, "Besok"), (Group::Later, "Mendatang"), (Group::Someday, "Tanpa jadwal"), (Group::Done, "Selesai")];
}

/// Yang selesai disimpan secukupnya untuk kalender; halaman tugas hanya menampilkan beberapa yang terakhir.
const KEPT_DONE: usize = 500;
pub const SHOWN_DONE: usize = 5;

impl Task {
    pub fn when(&self) -> Option<i64> {
        self.start.or(self.due)
    }
    pub fn group(&self, now: i64) -> Group {
        if self.done.is_some() {
            return Group::Done;
        }
        let Some(when) = self.when() else { return Group::Someday };
        let end = self.due.unwrap_or(when);
        if if self.all_day { day_of(end) < day_of(now) } else { end < now } {
            return Group::Overdue;
        }
        match day_of(when) - day_of(now) {
            ..=0 => Group::Today,
            1 => Group::Tomorrow,
            _ => Group::Later,
        }
    }
    pub fn schedule(&self, now: i64) -> String {
        schedule(self.start, self.due, self.all_day, now)
    }
    /// Jadwal berikutnya dari tugas yang berulang: setelah yang ini, dan yang belum lewat.
    fn following(&self, now: i64) -> Option<QuickTask> {
        let (rule, when) = (self.repeat?, self.when()?);
        let after = if self.all_day { (day_of(now) - 1) * DAY } else { now };
        let shift = rule.next(when, after.max(when)) - when;
        (shift > 0).then(|| QuickTask { title: self.title.clone(), start: self.start.map(|t| t + shift), due: self.due.map(|t| t + shift), all_day: self.all_day, repeat: self.repeat })
    }
    /// Apakah terjadwal pada hari itu (hari sejak 1970). Yang beberapa hari terlihat di setiap harinya.
    pub fn on(&self, day: i64) -> bool {
        let Some(when) = self.when() else { return false };
        day_of(when) == day || when < day * DAY && self.due.is_some_and(|end| if self.all_day { day_of(end) >= day } else { end > day * DAY })
    }
    /// Jam mulainya pada hari itu; kosong untuk seharian dan untuk hari-hari sesudah yang pertama.
    pub fn time_on(&self, day: i64) -> String {
        self.when().filter(|w| !self.all_day && day_of(*w) == day).map_or(String::new(), clock)
    }
    /// Saat pengingat berikutnya; `morning` jam pengingat untuk tugas seharian.
    fn next_alert(&self, morning: i32) -> Option<i64> {
        if self.done.is_some() {
            return None;
        }
        let at = |t: i64| if self.all_day { day_of(t) * DAY + morning as i64 * 3600 } else { t };
        [self.start, self.due].into_iter().flatten().map(at).filter(|m| *m > self.alerted).chain(self.snooze).min()
    }

    /// Hari-hari tugas seharian untuk di tengah kalimat: "besok", "hari ini - Min, 27 Des".
    pub fn days_inline(&self, now: i64) -> String {
        let first = day_inline(self.when().unwrap_or(now), now);
        match (self.start, self.due) {
            (Some(a), Some(b)) if day_of(a) != day_of(b) => format!("{first} - {}", day_inline(b, now)),
            (Some(_), None) => f("mulai {0}", &[&first]),
            _ => first,
        }
    }
    /// Bentuk yang bisa diketik ulang, untuk mengubah tugas.
    pub fn editable(&self) -> String {
        let Some(first) = self.when() else { return self.title.clone() };
        let day = |t: i64| day_text(t, "d MMM yyyy");
        let text = format!("{} {}", self.title, day(first));
        match (self.start, self.due) {
            (Some(_), Some(end)) if self.all_day => if day_of(end) == day_of(first) { text } else { format!("{text} - {}", day(end)) },
            // Lewat tengah malam masih bisa ditulis singkat, asalkan tidak terbaca sebagai siang harinya: "22.00-02.00".
            (Some(_), Some(end)) if day_of(end) == day_of(first) || end - first < 12 * 3600 => format!("{text} {}-{}", typed_clock(first), typed_clock(end)),
            (Some(_), Some(end)) => format!("{text} {} - {} {}", typed_clock(first), day(end), typed_clock(end)),
            (None, _) if self.all_day => text,
            (Some(_), _) if self.all_day => format!("{} {} {}", self.title, start_word(), day(first)),
            (Some(_), _) => format!("{text} {} {}", start_word(), typed_clock(first)),
            _ => format!("{text} {}", typed_clock(first)),
        }
    }
}

/// "Besok, 10.00", "Jum, 25 Des", "10.00 - 11.00".
pub fn schedule(start: Option<i64>, due: Option<i64>, all_day: bool, now: i64) -> String {
    let Some(first) = start.or(due) else { return String::new() };
    let day = day(first, now);
    if all_day {
        return match (start, due) {
            (Some(_), Some(last)) if day_of(last) != day_of(first) => format!("{day} - {}", self::day(last, now)),
            (Some(_), None) => f("Mulai {0}", &[&day_inline(first, now)]),
            _ => day,
        };
    }
    let time = match (start, due) {
        (Some(_), Some(end)) if day_of(end) == day_of(first) => format!("{} - {}", clock(first), clock(end)),
        (Some(_), Some(end)) => format!("{} - {} {}", clock(first), self::day(end, now), clock(end)),
        (Some(_), None) => f("mulai {0}", &[&clock(first)]),
        _ => clock(first),
    };
    if day_of(first) == day_of(now) { time } else { format!("{day}, {time}") }
}
pub fn day(at: i64, now: i64) -> String {
    capital(&day_inline(at, now))
}
/// Untuk di tengah kalimat: "besok", tetapi nama hari mengikuti aturan bahasanya.
pub fn day_inline(at: i64, now: i64) -> String {
    match day_of(at) - day_of(now) {
        0 => inline(&t("Hari ini")),
        1 => inline(&t("Besok")),
        -1 => inline(&t("Kemarin")),
        _ => day_text(at, if date(day_of(at)).0 == date(day_of(now)).0 { "ddd, d MMM" } else { "ddd, d MMM yyyy" }),
    }
}

#[derive(Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Tasks {
    last: u64,
    pub items: Vec<Task>,
}

impl Tasks {
    fn find(&mut self, id: u64) -> Option<&mut Task> {
        self.items.iter_mut().find(|t| t.id == id)
    }
    pub fn add(&mut self, q: QuickTask, now: i64) -> u64 {
        self.last += 1;
        self.items.push(Task { id: self.last, title: q.title, start: q.start, due: q.due, all_day: q.all_day, repeat: q.repeat, created: now, done: None, alerted: now, snooze: None });
        self.sort();
        self.last
    }
    /// Pengulangannya tetap, kecuali kalimat barunya menyebut yang lain atau jadwalnya dihapus.
    pub fn update(&mut self, id: u64, q: QuickTask, now: i64) {
        if let Some(t) = self.find(id) {
            let repeat = q.repeat.or(t.repeat).filter(|_| q.when().is_some());
            (t.title, t.start, t.due, t.all_day, t.repeat, t.alerted, t.snooze) = (q.title, q.start, q.due, q.all_day, repeat, now, None);
        }
        self.sort();
    }
    /// Tugas yang berulang langsung dijadwalkan lagi untuk berikutnya; yang selesai tercatat sebagai tugas biasa.
    pub fn set_done(&mut self, id: u64, done: bool, now: i64) {
        let Some(t) = self.find(id) else { return };
        let next = if done && t.done.is_none() { t.following(now) } else { None };
        (t.done, t.snooze, t.alerted) = (done.then_some(now), None, now);
        if done {
            t.repeat = None;
        }
        if let Some(q) = next {
            self.add(q, now);
        }
        self.sort();
        let mut seen = 0;
        self.items.retain(|t| {
            seen += usize::from(t.done.is_some());
            t.done.is_none() || seen <= KEPT_DONE
        });
    }
    pub fn stop_repeating(&mut self, id: u64) -> Option<Repeat> {
        self.find(id)?.repeat.take()
    }
    pub fn snooze(&mut self, id: u64, until: i64) {
        if let Some(t) = self.find(id) {
            t.snooze = Some(until);
        }
    }
    pub fn remove(&mut self, id: u64) -> Option<Task> {
        self.items.iter().position(|t| t.id == id).map(|i| self.items.remove(i))
    }
    pub fn restore(&mut self, t: Task) {
        self.items.retain(|x| x.id != t.id);
        self.items.push(t);
        self.sort();
    }
    /// Yang belum selesai, menurut jadwalnya.
    pub fn open(&self) -> impl Iterator<Item = &Task> {
        self.items.iter().filter(|t| t.done.is_none())
    }
    /// Tugas berjadwal dalam rentang hari ini sampai sebelum `to`, termasuk yang sudah selesai, untuk kalender.
    pub fn between(&self, from: i64, to: i64) -> Vec<&Task> {
        let mut all: Vec<&Task> = self.items.iter().filter(|t| t.when().is_some_and(|w| w < to * DAY && t.due.unwrap_or(w) >= from * DAY)).collect();
        all.sort_by_key(|t| (t.when(), t.id));
        all
    }
    /// Yang harus dikerjakan hari ini, termasuk yang terlambat.
    pub fn left_today(&self, now: i64) -> usize {
        self.open().filter(|t| matches!(t.group(now), Group::Overdue | Group::Today)).count()
    }
    /// Tugas yang waktunya diingatkan sekarang; masing-masing hanya sekali.
    pub fn due(&mut self, now: i64, morning: i32) -> Vec<Task> {
        let mut all = vec![];
        for t in &mut self.items {
            if t.next_alert(morning).is_some_and(|a| a <= now) {
                all.push(t.clone());
                (t.alerted, t.snooze) = (now, None);
            }
        }
        all
    }
    pub fn done_today(&self, now: i64) -> usize {
        self.items.iter().filter(|t| t.done.is_some_and(|d| day_of(d) == day_of(now))).count()
    }
    /// Bagian yang sudah selesai hari ini dibanding semua tugas, 0 sampai 1.
    pub fn progress(&self, now: i64) -> f32 {
        let done = self.done_today(now);
        let all = done + self.open().count();
        if all == 0 { 0.0 } else { done as f32 / all as f32 }
    }
    fn sort(&mut self) {
        self.items.sort_by_key(|t| (t.done.is_some(), t.done.map_or(0, |d| -d), t.when().is_none(), t.when(), t.created, t.id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{clock::days, core::quick, lang};

    /// Kamis, 24 Desember 2026 pukul 14.05.
    fn now() -> i64 {
        days(2026, 12, 24) * DAY + 14 * 3600 + 300
    }
    fn book(all: &[&str]) -> Tasks {
        let mut b = Tasks::default();
        for s in all {
            b.add(quick::task(s, now()), now());
        }
        b
    }
    fn day(december: i64) -> i64 {
        days(2026, 12, 1) + december - 1
    }

    #[test]
    fn kelompok_dan_urutan() {
        let _bahasa = lang::only("id");
        let (mut b, now) = (book(&["tanpa jadwal", "minggu depan rapat", "besok kirim", "hari ini cek"]), now());
        b.add(QuickTask { title: "Terlambat".into(), due: Some(now - 7200), ..Default::default() }, now);
        let mut groups: Vec<Group> = b.open().map(|t| t.group(now)).collect();
        groups.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(groups, [Group::Overdue, Group::Today, Group::Tomorrow, Group::Later, Group::Someday]);
        assert_eq!((b.left_today(now), b.between(day(24), day(25)).len()), (2, 2));
        let first = b.remove(b.items[0].id).unwrap();
        assert_eq!(b.items.len(), 4);
        b.restore(first.clone());
        assert!(b.items.contains(&first));
    }

    #[test]
    fn beberapa_hari_terlihat_dan_diingatkan_pada_harinya() {
        let _bahasa = lang::only("id");
        let mut b = book(&["cuti 28 des sampai 2 jan", "kemping besok jam 5 sore sampai minggu jam 8 malam"]);
        let trip = b.items.iter().find(|t| t.all_day).unwrap().clone();
        let camp = b.items.iter().find(|t| !t.all_day).unwrap().clone();
        assert_eq!([27, 28, 33, 34].map(|d| trip.on(day(d))), [false, true, true, false]);
        assert_eq!([24, 25, 26, 27, 28].map(|d| camp.on(day(d))), [false, true, true, true, false]);
        assert_eq!([25, 26, 27].map(|d| camp.time_on(day(d))), ["17.00", "", ""]);
        assert_eq!((trip.schedule(now()), camp.schedule(now())), ("Sen, 28 Des - Sab, 2 Jan 2027".into(), "Besok, 17.00 - Min, 27 Des 20.00".into()));
        assert_eq!([now(), day(28) * DAY, day(33) * DAY, day(34) * DAY].map(|t| trip.group(t)), [Group::Later, Group::Today, Group::Today, Group::Overdue]);
        b.set_done(camp.id, true, now());
        let mut due = |d: i64, h: i64| b.due(day(d) * DAY + h * 3600, 8).len();
        assert_eq!([due(28, 7), due(28, 8), due(30, 8), due(33, 8)], [0, 1, 0, 1]);
        let q = quick::task("mulai diet besok", now());
        assert_eq!(schedule(q.start, q.due, q.all_day, now()), "Mulai besok");
        let night = book(&["ronda besok jam 10 malam sampai tengah malam"]);
        assert!(night.items[0].on(day(25)) && !night.items[0].on(day(26)));
    }

    #[test]
    fn pengingat_hanya_sekali_dan_bisa_ditunda() {
        let _bahasa = lang::only("id");
        let (mut b, now) = (book(&["rapat 15.00-16.00"]), now());
        let id = b.items[0].id;
        let mut due = |m: i64| b.due(now + m * 60, 8).len();
        assert_eq!([due(54), due(55), due(56)], [0, 1, 0]);
        b.snooze(id, now + 61 * 60);
        let mut due = |m: i64| b.due(now + m * 60, 8).len();
        assert_eq!([due(60), due(61), due(116)], [0, 1, 1]);
        b.set_done(id, true, now);
        assert!(b.due(now + DAY, 8).is_empty());

        let mut b = book(&["bayar pajak besok"]);
        b.add(QuickTask { title: "Sudah lewat".into(), due: Some(now - 3 * 3600), ..Default::default() }, now);
        assert!(b.due(now + 17 * 3600 + 3200, 8).is_empty());
        assert_eq!(b.due(now + 18 * 3600, 8)[0].title, "Bayar pajak");
    }

    #[test]
    fn tugas_berulang_dijadwalkan_lagi_sekali() {
        let _bahasa = lang::only("id");
        let (mut b, friday) = (book(&["rapat setiap jumat 10.00-11.00"]), day(25) * DAY);
        let id = b.items[0].id;
        b.set_done(id, true, friday + 11 * 3600 + 1800);
        let next = b.open().next().unwrap().clone();
        assert_eq!((next.start, next.due, next.repeat.unwrap().text()), (Some(friday + 7 * DAY + 10 * 3600), Some(friday + 7 * DAY + 11 * 3600), "Setiap Jumat".into()));
        // Batal menyelesaikan mengembalikan yang tadi sebagai tugas biasa, tanpa menggandakan jadwal berikutnya.
        b.set_done(id, false, friday + 12 * 3600);
        assert!(b.open().count() == 2 && b.open().find(|t| t.id == id).unwrap().repeat.is_none());
        b.set_done(id, true, friday + 12 * 3600);
        assert_eq!(b.open().map(|t| t.id).collect::<Vec<_>>(), [next.id]);
    }

    #[test]
    fn yang_lama_terlewat_tidak_menumpuk() {
        let _bahasa = lang::only("id");
        let mut b = book(&["vitamin setiap hari jam 8", "siram setiap hari"]);
        let later = day(34) * DAY + 7 * 3600;
        for id in [1, 2] {
            b.set_done(id, true, later);
        }
        assert_eq!(b.open().map(|t| t.when().unwrap()).collect::<Vec<_>>(), [day(34) * DAY, day(34) * DAY + 8 * 3600]);
        // Diselesaikan lebih awal: yang berikutnya tetap setelah jadwalnya sendiri.
        b.set_done(b.items[0].id, true, later);
        assert!(b.open().any(|t| t.when() == Some(day(35) * DAY)));
    }

    #[test]
    fn mengubah_menjaga_pengulangannya() {
        let _bahasa = lang::only("id");
        let (mut b, now) = (book(&["senam setiap jumat jam 6"]), now());
        let item = b.items[0].clone();
        b.update(item.id, quick::task(&item.editable().replace("Senam", "Yoga"), now), now);
        assert_eq!((b.items[0].title.as_str(), b.items[0].repeat, b.items[0].due), ("Yoga", item.repeat, item.due));
        b.update(item.id, quick::task("yoga setiap senin", now), now);
        assert_eq!(b.items[0].repeat.unwrap().text(), "Setiap Senin");
        b.stop_repeating(item.id);
        b.set_done(item.id, true, now);
        assert_eq!(b.open().count(), 0);
    }

    /// Yang ditulis sendiri harus terbaca lagi dengan jadwal yang sama, di semua bahasa.
    #[test]
    fn bentuk_yang_bisa_diketik_ulang() {
        for code in ["id", "en", "ms", "ru", "es"] {
            let _bahasa = lang::only(code);
            for month in 1..=12 {
                let due = days(2027, month, 15) * DAY + 9 * 3600 + 1800;
                let date = due - due.rem_euclid(DAY);
                for (start, end, all_day) in [
                    (None, Some(date), true),
                    (None, Some(due), false),
                    (Some(due), None, false),
                    (Some(due), Some(due + 75 * 60), false),
                    (Some(due), Some(due + 16 * 3600 + 1800), false),
                    (Some(due + 12 * 3600 + 1800), Some(due + 16 * 3600 + 1800), false),
                    (Some(date), Some(date + 20 * DAY), true),
                    (Some(date), None, true),
                    (Some(due), Some(due + 20 * DAY + 3600), false),
                ] {
                    let t = Task { id: 1, title: "Abc".into(), start, due: end, all_day, repeat: None, created: 0, done: None, alerted: 0, snooze: None };
                    assert_eq!(quick::task(&t.editable(), now()), QuickTask { title: "Abc".into(), start, due: end, all_day, repeat: None }, "{code}: {}", t.editable());
                }
            }
            for d in 25..=31 {
                let text = format!("Abc {}", crate::core::culture::plain_day(day(d) * DAY, "dddd"));
                assert_eq!(quick::task(&text, now()), QuickTask { title: "Abc".into(), due: Some(day(d) * DAY), all_day: true, ..Default::default() }, "{code}: {text}");
            }
        }
    }

    #[test]
    fn berkas_rilis_pertama_tetap_terbaca() {
        let old = r#"{"last":3,"items":[{"id":1,"title":"Rapat","when":1798797600,"all_day":false,"repeat":null,"done":null,"alerted":false},
            {"id":2,"title":"Sampah","when":1798797600,"all_day":false,"repeat":{"Weekly":18},"done":null,"alerted":true},
            {"id":3,"title":"Beli","when":null,"all_day":false,"repeat":null,"done":1798797000,"alerted":false}]}"#;
        let mut b: Tasks = serde_json::from_str(old).unwrap();
        assert_eq!((b.items[0].due, b.items[1].repeat.map(|r| r.days), b.items[2].done), (Some(1_798_797_600), Some(18), Some(1_798_797_000)));
        assert_eq!(b.due(1_798_797_600, 8).iter().map(|t| t.id).collect::<Vec<_>>(), [1], "yang sudah pernah diingatkan tidak berbunyi lagi");
        let again: Tasks = serde_json::from_str(&serde_json::to_string(&b).unwrap()).unwrap();
        assert_eq!(again.items, b.items);
    }

    #[test]
    fn bagian_yang_selesai() {
        let (mut b, now) = (Tasks::default(), now());
        assert_eq!(b.progress(now), 0.0);
        let add = |b: &mut Tasks| b.add(QuickTask { title: "x".into(), ..Default::default() }, now);
        let first = add(&mut b);
        b.set_done(first, true, now);
        assert_eq!(b.progress(now), 1.0);
        add(&mut b);
        assert_eq!((b.progress(now), b.progress(now + DAY)), (0.5, 0.0));
    }
}
