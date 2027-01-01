//! Libur Indonesia dan pilihan hari peringatan PBB. Peringatan bukan hari libur.
use crate::clock::date;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    National,
    Leave,
    International,
}
impl Kind {
    pub const ALL: [Kind; 3] = [Kind::National, Kind::Leave, Kind::International];
    pub fn name(self) -> &'static str {
        match self {
            Kind::National => "Libur nasional",
            Kind::Leave => "Cuti bersama",
            Kind::International => "Internasional",
        }
    }
}

// SKB tiga menteri, termasuk cuti bersama.
// https://www.kemenkopmk.go.id/pemerintah-tetapkan-17-hari-libur-nasional-dan-8-hari-cuti-bersama-tahun-2026
// https://data-jdih.menpan.go.id/dokumen/2026skb002.pdf
const FIXED: [(i64, &str); 5] = [(101, "Tahun Baru"), (501, "Hari Buruh Internasional"), (601, "Hari Lahir Pancasila"), (817, "Hari Kemerdekaan RI"), (1225, "Natal")];

const NATIONAL: [(i64, &str); 25] = [
    (20260116, "Isra Mikraj"),
    (20260217, "Tahun Baru Imlek"),
    (20260319, "Nyepi"),
    (20260321, "Idulfitri"),
    (20260322, "Idulfitri"),
    (20260403, "Wafat Yesus Kristus"),
    (20260405, "Paskah"),
    (20260514, "Kenaikan Yesus Kristus"),
    (20260527, "Iduladha"),
    (20260531, "Waisak"),
    (20260616, "Tahun Baru Islam"),
    (20260825, "Maulid Nabi Muhammad"),
    (20270105, "Isra Mikraj"),
    (20270206, "Tahun Baru Imlek"),
    (20270308, "Nyepi"),
    (20270310, "Idulfitri"),
    (20270311, "Idulfitri"),
    (20270326, "Wafat Yesus Kristus"),
    (20270328, "Paskah"),
    (20270506, "Kenaikan Yesus Kristus"),
    (20270517, "Iduladha"),
    (20270520, "Waisak"),
    (20270606, "Tahun Baru Islam"),
    (20270815, "Maulid Nabi Muhammad"),
    (20271226, "Isra Mikraj"),
];

const LEAVE: [(i64, &str); 16] = [
    (20260216, "Tahun Baru Imlek"),
    (20260318, "Nyepi"),
    (20260320, "Idulfitri"),
    (20260323, "Idulfitri"),
    (20260324, "Idulfitri"),
    (20260515, "Kenaikan Yesus Kristus"),
    (20260528, "Iduladha"),
    (20261224, "Natal"),
    (20270205, "Tahun Baru Imlek"),
    (20270309, "Idulfitri"),
    (20270312, "Idulfitri"),
    (20270315, "Idulfitri"),
    (20270325, "Wafat Yesus Kristus"),
    (20270518, "Iduladha"),
    (20270519, "Waisak"),
    (20271224, "Natal"),
];

// https://www.un.org/en/observances/list-days-weeks
const OBSERVANCES: [(i64, &str); 24] = [
    (124, "Hari Pendidikan Internasional"),
    (204, "Hari Persaudaraan Manusia Internasional"),
    (221, "Hari Bahasa Ibu Internasional"),
    (308, "Hari Perempuan Internasional"),
    (320, "Hari Kebahagiaan Internasional"),
    (322, "Hari Air Sedunia"),
    (407, "Hari Kesehatan Sedunia"),
    (422, "Hari Bumi"),
    (423, "Hari Buku dan Hak Cipta Sedunia"),
    (515, "Hari Keluarga Internasional"),
    (605, "Hari Lingkungan Hidup Sedunia"),
    (608, "Hari Laut Sedunia"),
    (711, "Hari Kependudukan Sedunia"),
    (730, "Hari Persahabatan Internasional"),
    (812, "Hari Pemuda Internasional"),
    (908, "Hari Aksara Internasional"),
    (921, "Hari Perdamaian Internasional"),
    (1005, "Hari Guru Sedunia"),
    (1016, "Hari Pangan Sedunia"),
    (1024, "Hari PBB"),
    (1120, "Hari Anak Sedunia"),
    (1201, "Hari AIDS Sedunia"),
    (1203, "Hari Disabilitas Internasional"),
    (1210, "Hari Hak Asasi Manusia"),
];

/// Nama dan jenis libur pada hari ini (hari sejak 1970).
pub fn on(day: i64, indonesia: bool, international: bool) -> Vec<(&'static str, Kind)> {
    let (y, m, d) = date(day);
    let (md, ymd) = (m * 100 + d, y * 10_000 + m * 100 + d);
    let find = |list: &[(i64, &'static str)], key: i64| list.iter().find(|h| h.0 == key).map(|h| h.1);
    let mut all = vec![];
    if indonesia {
        all.extend(find(&FIXED, md).or_else(|| find(&NATIONAL, ymd)).map(|n| (n, Kind::National)));
        all.extend(find(&LEAVE, ymd).map(|n| (n, Kind::Leave)));
    }
    if international {
        all.extend(find(&OBSERVANCES, md).map(|n| (n, Kind::International)));
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::days;

    #[test]
    fn cocok_dengan_keputusan_bersama() {
        for (year, national) in [(2026, 17), (2027, 18)] {
            let marks: Vec<_> = (days(year, 1, 1)..days(year + 1, 1, 1)).flat_map(|d| on(d, true, true)).collect();
            let count = |k: Kind| marks.iter().filter(|m| m.1 == k).count();
            assert_eq!((count(Kind::National), count(Kind::Leave)), (national, 8), "{year}");
        }
    }

    #[test]
    fn peringatan_tidak_menggantikan_hari_libur() {
        let kinds = |d: i64, a: bool, b: bool| on(d, a, b).iter().map(|m| m.1).collect::<Vec<_>>();
        let day = days(2026, 3, 22);
        assert_eq!(kinds(day, true, true), [Kind::National, Kind::International]);
        assert_eq!(kinds(day, false, true), [Kind::International]);
        assert!(kinds(day, false, false).is_empty() && kinds(days(2028, 3, 21), true, true).is_empty());
        assert_eq!(kinds(days(2027, 12, 24), true, true), [Kind::Leave]);
        assert_eq!(kinds(days(2028, 8, 17), true, true), [Kind::National]);
    }
}
