//! Pengingat berulang.
use super::{
    culture::clock,
    quick::QuickReminder,
    repeat::Repeat,
};
use crate::{
    clock::{DAY, day_of},
    lang::{f, t},
};
use serde::{Deserialize, Serialize};

/// Semua waktu adalah jam setempat, detik sejak 1970.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Reminder {
    pub id: u64,
    pub text: String,
    /// Jarak pengulangan dalam menit, dipakai bila `times` kosong.
    pub minutes: i64,
    /// Jam tetap sebagai detik sejak tengah malam, setiap hari atau menurut `repeat`.
    #[serde(default)]
    pub times: Vec<i64>,
    #[serde(default)]
    pub repeat: Option<Repeat>,
    /// Bunyi terakhir, atau saat dibuat.
    pub last: i64,
    pub enabled: bool,
    #[serde(default)]
    pub image: Option<String>,
}

impl Reminder {
    pub fn new(r: QuickReminder, id: u64, now: i64) -> Reminder {
        Reminder { id, text: r.text, minutes: r.minutes, times: r.times, repeat: r.repeat.map(|u| u.from(now)), last: now, enabled: true, image: None }
    }
    pub fn next(&self) -> i64 {
        let day = day_of(self.last) * DAY;
        let first = |at: &i64| {
            let today = day + at;
            match self.repeat {
                Some(r) => r.next(today, self.last),
                None if today > self.last => today,
                None => today + DAY,
            }
        };
        self.times.iter().map(first).min().unwrap_or(self.last + self.minutes.max(1) * 60)
    }
    /// Sudah berbunyi. Jarak pendek dihitung dari saat ini; jarak beberapa hari ke atas tetap pada iramanya walau berbunyinya terlambat.
    fn rang(&self, now: i64) -> Reminder {
        if self.minutes < 1440 && self.repeat.is_none_or(|r| r.every == 1) {
            return Reminder { last: now, ..self.clone() };
        }
        let mut item = Reminder { last: self.next(), ..self.clone() };
        loop {
            let next = item.next();
            if next > now {
                return item;
            }
            item.last = next;
        }
    }
    /// "Setiap 2 jam", "Setiap hari 08.00, 20.00", atau "Setiap Senin, Kamis, 16.00".
    pub fn interval(&self) -> String {
        let (times, m) = (&self.times, self.minutes);
        if let ([first, .., last], n @ 5..) = (&times[..], times.len()) {
            return self.with_clock(format!("{} - {} ({n}×)", clock(*first), clock(*last)));
        }
        if !times.is_empty() {
            return self.with_clock(times.iter().map(|t| clock(*t)).collect::<Vec<_>>().join(", "));
        }
        match m {
            1440 => t("Setiap hari"),
            60 => t("Setiap jam"),
            _ if m % 1440 == 0 => f("Setiap {0} hari", &[&(m / 1440)]),
            _ if m % 60 == 0 => f("Setiap {0} jam", &[&(m / 60)]),
            _ => f("Setiap {0} menit", &[&m]),
        }
    }
    fn with_clock(&self, clock: String) -> String {
        match self.repeat {
            Some(r) => format!("{}, {clock}", r.text()),
            None => f("Setiap hari {0}", &[&clock]),
        }
    }
}

#[derive(Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Reminders {
    pub items: Vec<Reminder>,
}

impl Reminders {
    pub fn add(&mut self, r: QuickReminder, now: i64) {
        let id = self.items.iter().map(|x| x.id).max().unwrap_or(0) + 1;
        self.items.push(Reminder::new(r, id, now));
    }
    pub fn find(&mut self, id: u64) -> Option<&mut Reminder> {
        self.items.iter_mut().find(|r| r.id == id)
    }
    /// Kapan yang berikutnya berbunyi.
    #[cfg(test)]
    pub fn next(&self) -> Option<i64> {
        self.items.iter().filter(|r| r.enabled).map(Reminder::next).min()
    }
    /// Yang berbunyi sekarang. Setelah laptop tidur lama, masing-masing cukup sekali.
    pub fn take(&mut self, now: i64) -> Vec<Reminder> {
        let mut due = vec![];
        for r in self.items.iter_mut().filter(|r| r.enabled && r.next() <= now) {
            due.push(r.clone());
            *r = r.rang(now);
        }
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{clock::days, core::quick, lang};

    /// "24/12/26 20.00" menjadi detik.
    fn at(s: &str) -> i64 {
        let n: Vec<i64> = s.split(['/', ' ', '.']).map(|n| n.parse().unwrap()).collect();
        days(2000 + n[2], n[1], n[0]) * DAY + n[3] * 3600 + n[4] * 60
    }
    fn now() -> i64 {
        at("24/12/26 14.05")
    }
    fn item(s: &str) -> Reminder {
        Reminder::new(quick::reminder(s).unwrap(), 1, now())
    }

    #[test]
    fn berbunyi_pada_harinya() {
        let _bahasa = lang::only("id");
        for (text, rings) in [
            ("futsal setiap rabu jam 7 malam", &["30/12/26 19.00", "06/01/27 19.00"][..]),
            ("bangun setiap hari kerja jam 6 pagi", &["25/12/26 06.00", "28/12/26 06.00", "29/12/26 06.00"]),
            ("minum obat 3 kali sehari", &["24/12/26 20.00", "25/12/26 08.00", "25/12/26 14.00"]),
            ("bayar kos setiap tanggal 5", &["05/01/27 08.00", "05/02/27 08.00"]),
            ("tutup buku setiap akhir bulan jam 4 sore", &["31/12/26 16.00", "31/01/27 16.00", "28/02/27 16.00", "31/03/27 16.00"]),
            ("siram tanaman setiap 3 hari jam 7 malam", &["24/12/26 19.00", "27/12/26 19.00", "30/12/26 19.00"]),
            ("ganti saringan setiap 3 bulan", &["24/03/27 08.00", "24/06/27 08.00"]),
            ("cek stok setiap minggu", &["31/12/26 14.05", "07/01/27 14.05"]),
            ("minum air setiap 2 jam", &["24/12/26 16.05", "24/12/26 18.05"]),
        ] {
            let mut r = item(text);
            for ring in rings {
                assert_eq!(r.next(), at(ring), "{text}: {ring}");
                r = r.rang(r.next());
            }
        }
    }

    #[test]
    fn cukup_sekali_setelah_laptop_tidur_lama() {
        let _bahasa = lang::only("id");
        for (text, awake, next) in [
            ("siram tanaman setiap 3 hari jam 7 pagi", "05/01/27 10.00", "08/01/27 07.00"), // iramanya tidak bergeser
            ("bayar iuran setiap bulan", "02/03/27 10.00", "24/03/27 08.00"),
            ("minum obat setiap hari jam 8 dan 20", "27/12/26 09.30", "27/12/26 20.00"),
            ("minum air setiap 2 jam", "26/12/26 08.00", "26/12/26 10.00"), // dihitung dari saat laptop menyala lagi
            ("rapat setiap 2 minggu jam 9 pagi", "10/01/27 12.00", "21/01/27 09.00"),
            ("minum obat setiap 3 hari jam 8 dan 20", "27/12/26 09.00", "27/12/26 20.00"),
        ] {
            let mut b = Reminders::default();
            b.add(quick::reminder(text).unwrap(), now());
            assert_eq!(b.take(at(awake)).len(), 1, "{text}");
            assert!(b.take(at(awake) + 60).is_empty(), "{text}");
            assert_eq!(b.next(), Some(at(next)), "{text}");
        }
    }

    #[test]
    fn jaraknya_ditulis_dengan_kata() {
        let _bahasa = lang::only("id");
        for (text, want) in [
            ("minum obat setiap 2 jam", "Setiap 2 jam"),
            ("berdiri setiap jam", "Setiap jam"),
            ("jurnal setiap hari", "Setiap hari"),
            ("jurnal setiap hari 21.00", "Setiap hari 21.00"),
            ("minum obat setiap hari jam 8 dan 20", "Setiap hari 08.00, 20.00"),
            ("les piano setiap senin dan kamis jam 4", "Setiap Senin, Kamis, 16.00"),
            ("lari setiap sabtu, minggu dan senin jam 6 pagi", "Setiap Sabtu - Senin, 06.00"),
            ("berdiri setiap jam dari jam 9 sampai 17", "Setiap hari 09.00 - 17.00 (9×)"),
            ("tutup buku setiap akhir bulan", "Setiap bulan, tanggal 31, 08.00"),
            ("bayar pajak setiap tahun", "Setiap tahun, 08.00"),
        ] {
            assert_eq!(item(text).interval(), want);
        }
    }

    #[test]
    fn yang_dimatikan_diam_dan_nomornya_tidak_terpakai_dua_kali() {
        let _bahasa = lang::only("id");
        let mut b = Reminders::default();
        for s in ["berdiri setiap 30 menit", "jurnal setiap hari 21.00", "mati setiap menit"] {
            b.add(quick::reminder(s).unwrap(), now());
        }
        b.find(3).unwrap().enabled = false;
        assert!(b.take(now() + 29 * 60).is_empty());
        assert_eq!(b.take(now() + 40 * 3600).iter().map(|r| r.text.as_str()).collect::<Vec<_>>(), ["Berdiri", "Jurnal"]);
        assert_eq!(b.items[1].next(), at("26/12/26 21.00"));
        let again: Reminders = serde_json::from_str(&serde_json::to_string(&b).unwrap()).unwrap();
        assert_eq!(again.items, b.items);
    }
}
