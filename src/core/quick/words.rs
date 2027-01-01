//! Kata-kata satu bahasa untuk membaca jadwal, pengulangan, dan uang dari kalimat biasa, disimpan di aset/bahasa/kata.*.json.
//! Setiap isinya potongan pola tanpa membedakan huruf besar.
use serde::{
    Deserialize, Deserializer,
    de::{MapAccess, Visitor},
};
use std::{fmt, marker::PhantomData};

/// Pasangan kata dan nilainya, menurut urutan di berkasnya.
#[derive(Clone, Debug)]
pub struct Pairs<T>(pub Vec<(String, T)>);

impl<T> Default for Pairs<T> {
    fn default() -> Self {
        Pairs(vec![])
    }
}
impl<'de, T: Deserialize<'de>> Deserialize<'de> for Pairs<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Read<T>(PhantomData<T>);
        impl<'de, T: Deserialize<'de>> Visitor<'de> for Read<T> {
            type Value = Pairs<T>;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("pasangan kata")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Pairs<T>, A::Error> {
                let mut all = vec![];
                while let Some(pair) = map.next_entry()? {
                    all.push(pair);
                }
                Ok(Pairs(all))
            }
        }
        d.deserialize_map(Read(PhantomData))
    }
}

/// Daftar semua isinya, supaya penggabungan dua bahasa tidak perlu ditulis satu per satu.
macro_rules! words {
    (lists { $($(#[$a:meta])* $list:ident),+ $(,)? } values { $($(#[$b:meta])* $value:ident),+ $(,)? }) => {
        #[derive(Clone, Debug, Default, Deserialize)]
        #[serde(rename_all = "camelCase", default)]
        pub struct Words {
            $($(#[$a])* pub $list: Vec<String>,)+
            $($(#[$b])* pub $value: Pairs<i32>,)+
            /// Tujuh isi, mulai Senin.
            pub weekdays: Vec<String>,
            /// Singkatan yang juga berarti lain, seperti "sun": hanya dibaca setelah "on" atau sebelum jam dan tanggal. Tidak ikut dipakai bahasa lain.
            pub short_days: Vec<String>,
            /// Dua belas isi, mulai Januari.
            pub months: Vec<String>,
            /// Nama bulan yang boleh di depan bila bahasanya sendiri tidak begitu: nama Inggris lengkap saja, karena "mar 29" di Spanyol berarti Selasa.
            #[serde(skip)]
            pub front_months: Vec<String>,
            /// Kategori bawaan, dengan nama Indonesianya sebagai kunci. Yang lebih dulu disebut menang.
            pub categories: Pairs<Vec<String>>,
            /// Bagian hari boleh ditulis di depan hari atau jamnya: "akşam 8'de".
            pub part_first: bool,
            /// Bulan boleh di depan: "Dec 25".
            pub month_first: bool,
            /// "25.12" berarti tanggal, bukan jam.
            pub dot_dates: bool,
            /// Jam dengan menit berarti persis seperti tertulis: "в 4:20" adalah dini hari.
            pub written_clock: bool,
            /// Kata biasa untuk menulis waktu mulai: "mulai", "from".
            pub start_text: String,
            /// Kata Inggris yang tidak ikut ditambahkan karena berarti lain di bahasa ini: "to" di Polandia.
            pub without: Vec<String>,
        }
        impl Words {
            /// Kata bahasa ini ditambah kata bahasa lain.
            fn with(mut self, other: &Words) -> Words {
                $(
                    let more: Vec<String> = other.$list.iter().filter(|w| !self.without.contains(w) && !self.$list.contains(w)).cloned().collect();
                    self.$list.extend(more);
                )+
                $(
                    let more: Vec<_> = other.$value.0.iter().filter(|w| !self.without.contains(&w.0) && !self.$value.0.iter().any(|x| x.0 == w.0)).cloned().collect();
                    self.$value.0.extend(more);
                )+
                for (own, theirs) in [(&mut self.weekdays, &other.weekdays), (&mut self.months, &other.months)] {
                    *own = if own.is_empty() { theirs.clone() } else { own.iter().zip(theirs).map(|(a, b)| format!("{a}|{b}")).collect() };
                }
                for (name, words) in &other.categories.0 {
                    match self.categories.0.iter_mut().find(|c| c.0 == *name) {
                        Some(c) => c.1.extend(words.iter().cloned()),
                        None => self.categories.0.push((name.clone(), words.clone())),
                    }
                }
                self.front_months = other.months.iter().filter_map(|m| m.split('|').next()).map(str::to_owned).collect();
                self
            }
        }
    };
}

words! {
    lists {
        today, tomorrow, after_tomorrow, next_week, next_month, weekend, next_weekend,
        /// Hari terakhir bulan ini: "akhir bulan".
        month_end,
        // Bagian hari: sekitar 08.00, 13.00, 16.00, dan 19.00
        morning, noon, afternoon, night, tonight,
        /// Bagian hari ini, dengan {p} sebagai tempat bagian harinya: "nanti {p}", "this {p}".
        this_part,
        /// Kata di antara hari atau jam dan bagian harinya: "in the", "por la".
        part_link,
        /// Malam sebelum hari yang disebut: "malam minggu".
        eve,
        day_lead, day_tail,
        /// Di depan atau di belakang nama hari, berarti harinya di pekan depan: "next Friday", "Jumat depan".
        next_day,
        /// Akhiran yang menempel pada angka tanggal: "25-го", "3hb".
        day_ending,
        /// Kata setelah tahun: "г.", "r.".
        year_tail,
        date_lead, date_link,
        /// Tanggal tanpa bulan, dengan {d} sebagai tempat angkanya: "tgl {d}".
        day_number,
        /// Satuan barang setelah angka, supaya "1/2 kg" bukan tanggal dan "2 orang" bukan jam.
        measure,
        at,
        /// Kata yang selalu diikuti jam, tidak pernah tanggal, supaya "в 23.10" bukan 23 Oktober.
        at_clock,
        /// Di antara jam dan menit; bawaannya titik atau titik dua.
        clock_separator,
        /// Kata setelah jam yang tidak menandakan apa-apa: "часов".
        clock_tail,
        /// Akhiran yang sudah cukup menandakan jam: "10h", "10'da".
        clock_mark,
        am, pm,
        /// "setengah 8" berarti 7.30.
        half_to,
        /// "half past 8" berarti 8.30.
        half_past,
        /// "8 y media" berarti 8.30.
        half_after,
        range_lead, to, and, minute, hour, day, week, month, year,
        r#in, later,
        /// Lamanya, setelah waktunya: "besok jam 10 selama 2 jam".
        lasting,
        from, from_after,
        /// Seperti `from`, juga dibaca di awal kalimat: "mulai kerja besok".
        begin,
        by, by_after, loose,
        /// Pembuka kalimat yang bukan bagian judulnya: "ingatkan saya untuk", "remind me to".
        opening,
        daily, every, every_tail,
        /// Kata di depan nama hari yang sudah berarti sepekan sekali: "los lunes", "по пятницам".
        weekly,
        /// Hari tertentu setiap pekan selain "setiap {d}", dengan {d} sebagai tempat nama harinya: "on {d}s", atau {r} untuk rentang seperti "senin-jumat".
        every_days,
        every_workday, every_weekend,
        /// Tanggal tertentu setiap bulan, dengan {d} sebagai tempat angkanya; tanpa {d} berarti hari terakhir.
        every_date,
        thousand, million, billion, currency,
        /// Pecahan perseratus: "sen", "cents".
        cents,
        /// Harga satuan: "2 kopi @15rb".
        each,
        /// Kata di antara jumlah dan keterangannya: "untuk", "for".
        money_link,
        income,
    }
    values {
        /// Kata di judul yang menunjukkan jam kira-kira, supaya "makan malam jam 7" berarti 19.00.
        hints,
        /// Tanggal yang ditulis dengan kata, hanya bersama nama bulannya: "doce de enero".
        day_words,
        /// Untuk jarak waktu, banyaknya, dan uang: "dua" 2, "lima belas" 15.
        numbers,
        /// Untuk jam, bila bentuknya lain dari `numbers`: "восьми" 8.
        hours,
        /// Zona waktu setelah jam, dalam jam dari UTC: "wib" 7. Jamnya diubah ke waktu setempat.
        zones,
        /// Tambahan menit di depan jamnya: "quarter to" -15. Dengan {m}, menitnya ikut ditulis dan nilainya 1 atau -1: "{m} past" 1.
        before_hour,
        /// Tambahan menit di belakang jamnya: "kurang seperempat" -15, "lewat {m}" 1.
        after_hour,
        /// Saat yang punya nama, dalam jam: tengah hari 12, tengah malam 24. Mulai 100 dibaca sebagai jam dan menit: 1230.
        moments,
        /// Jarak tanpa angka, dalam menit: "setengah jam" 30.
        spans,
        /// Jarak tanpa angka, dalam bulan: "sebulan" 1, "setahun" 12.
        month_spans,
        /// Berapa kali sehari: "twice a day" 2. Dengan {n}, angkanya ikut ditulis dan nilainya 0.
        times_a_day,
        /// Pengulangan yang tidak memakai "setiap", dalam menit: "hourly" 60, "every other day" 2880.
        repeats,
        /// Seperti `repeats`, dalam bulan: "monthly" 1.
        repeat_months,
        /// Jumlah tanpa angka: "sejuta" 1000000.
        sums,
    }
}

impl Words {
    fn load(code: &str) -> Words {
        let text = match code {
            "id" => include_str!("../../../aset/bahasa/kata.id.json"),
            "ms" => include_str!("../../../aset/bahasa/kata.ms.json"),
            "ru" => include_str!("../../../aset/bahasa/kata.ru.json"),
            "es" => include_str!("../../../aset/bahasa/kata.es.json"),
            _ => include_str!("../../../aset/bahasa/kata.en.json"),
        };
        serde_json::from_str(text).unwrap_or_default()
    }
    /// Kata bahasa ini ditambah kata Inggris, yang sering tercampur dalam bahasa apa pun.
    pub fn of(code: &str) -> Words {
        let english = Words::load("en");
        if code == "en" { english } else { Words::load(code).with(&english) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kata_semua_bahasa_terbaca_dan_digabung() {
        for code in ["id", "en", "ms", "ru", "es"] {
            let w = Words::of(code);
            assert!(w.weekdays.len() == 7 && w.months.len() == 12 && !w.numbers.0.is_empty() && !w.start_text.is_empty(), "{code}");
        }
        let w = Words::of("id");
        assert!(w.months[0].starts_with("januari|jan|january") && w.short_days.is_empty() && w.front_months[11] == "december");
        assert!(w.and.contains(&"dan".to_string()) && w.and.contains(&"and".to_string()));
        assert_eq!(w.categories.0[0].0, "Gaji");
    }
}
