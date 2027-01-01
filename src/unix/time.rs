//! Jam, zona waktu, dan kalender Hijriah. Waktu dinding dihitung sebagai detik sejak 1970 menurut jam setempat.
use crate::clock::unix_ms;

unsafe extern "C" {
    fn tzset();
}

/// Selisih zona waktu komputer ini dari UTC pada saat itu, dalam detik.
fn shift(utc: i64) -> i64 {
    let mut out = unsafe { std::mem::zeroed::<libc::tm>() };
    let at = utc as libc::time_t;
    unsafe {
        tzset();
        libc::localtime_r(&at, &mut out);
    }
    out.tm_gmtoff as i64
}

/// Jam dinding sekarang.
pub fn local() -> i64 {
    let now = unix_ms().div_euclid(1000);
    now + shift(now)
}
/// Selisih jam setempat dari UTC sekarang, dalam detik.
pub fn offset() -> i64 {
    shift(unix_ms().div_euclid(1000))
}
pub fn to_local(utc: i64) -> Option<i64> {
    Some(utc + shift(utc))
}
/// Jam yang terulang saat jamnya dimundurkan berarti yang pertama; yang terlewat saat dimajukan dihitung dengan selisih sebelumnya.
pub fn to_utc(local: i64) -> Option<i64> {
    let (before, after) = (shift(local - 86_400), shift(local + 86_400));
    Some([before, after].map(|o| local - o).into_iter().filter(|t| t + shift(*t) == local).min().unwrap_or(local - before))
}

/// Hari pertama tahun 1318 H.
const FIRST: i64 = -25_448;
/// Panjang tiap bulan dari 1318 sampai 1500 H menurut Umm al-Qura: bit ke-n menyala bila bulan ke-n panjangnya 30 hari.
const YEARS: [u16; 183] = [
    0x2ea, 0x6e9, 0xed2, 0xea4, 0xd4a, 0xa96, 0x536, 0xab5, 0xdaa, 0xba4, 0xb49, 0xa93,
    0x52b, 0xa57, 0x4b6, 0xab5, 0x5aa, 0xd55, 0xd2a, 0xa56, 0x4ae, 0x95d, 0x2ec, 0x6d5,
    0x6aa, 0x555, 0x4ab, 0x95b, 0x2ba, 0x575, 0xbb2, 0x764, 0x749, 0x655, 0x2ab, 0x55b,
    0xada, 0x6d4, 0xec9, 0xd92, 0xd25, 0xa4d, 0x2ad, 0x56d, 0xb6a, 0xb52, 0xaa5, 0xa4b,
    0x497, 0x937, 0x2b6, 0x575, 0xd6a, 0xd52, 0xa96, 0x92d, 0x25d, 0x4dd, 0xada, 0x5d4,
    0xda9, 0xd52, 0xaaa, 0x4d6, 0x9b6, 0x374, 0x769, 0x752, 0x6a5, 0x54b, 0xaab, 0x55a,
    0xad5, 0xdd2, 0xda4, 0xd49, 0xa95, 0x52d, 0xa5d, 0x55a, 0xad5, 0x6aa, 0x695, 0x52b,
    0xa57, 0x4ae, 0x976, 0x56c, 0xb55, 0xaaa, 0xa55, 0x4ad, 0x95d, 0x2da, 0x5d9, 0xdb2,
    0xba4, 0xb4a, 0xa55, 0x2b5, 0x575, 0xb6a, 0xbd2, 0xbc4, 0xb89, 0xa95, 0x52d, 0x5ad,
    0xb6a, 0x6d4, 0xdc9, 0xd92, 0xaa6, 0x956, 0x2ae, 0x56d, 0x36a, 0xb55, 0xaaa, 0x94d,
    0x49d, 0x95d, 0x2ba, 0x5b5, 0x5aa, 0xd55, 0xa9a, 0x92e, 0x26e, 0x55d, 0xada, 0x6d4,
    0x6a5, 0x54b, 0xa97, 0x54e, 0xaae, 0x5ac, 0xba9, 0xd92, 0xb25, 0x64b, 0xcab, 0x55a,
    0xb55, 0x6d2, 0xea5, 0xe4a, 0xa95, 0x52d, 0xaad, 0x36c, 0x759, 0x6d2, 0x695, 0x52d,
    0xa5b, 0x4ba, 0x9ba, 0x3b4, 0xb69, 0xb52, 0xaa6, 0x4b6, 0x96d, 0x2ec, 0x6d9, 0xeb2,
    0xd54, 0xd2a, 0xa56, 0x4ae, 0x96d, 0xd6a, 0xb54, 0xb29, 0xa93, 0x52b, 0xa57, 0x536,
    0xab5, 0x6aa, 0x693,
];

/// Tahun, bulan, tanggal Hijriah menurut kalender Umm al-Qura, yang dipakai Arab Saudi.
pub fn umm_al_qura(day: i64) -> Option<(i64, i64, i64)> {
    let mut left = day.checked_sub(FIRST).filter(|d| *d >= 0)?;
    for (y, months) in YEARS.iter().enumerate() {
        for m in 0..12 {
            let long = 29 + i64::from(months >> m & 1);
            if left < long {
                return Some((1318 + y as i64, m + 1, left + 1));
            }
            left -= long;
        }
    }
    None
}

/// Jam ditulis 12 jam di pengaturan wilayahnya.
pub fn half_day() -> bool {
    super::locale::half_day()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::days;

    #[test]
    fn umm_al_qura_sama_dengan_windows() {
        assert_eq!(umm_al_qura(days(1900, 4, 30)), Some((1318, 1, 1)));
        assert_eq!(umm_al_qura(days(2027, 1, 1)), Some((1448, 7, 23)));
        assert_eq!(umm_al_qura(days(2077, 11, 16)), Some((1500, 12, 30)));
        assert_eq!((umm_al_qura(days(1900, 4, 29)), umm_al_qura(days(2077, 11, 17))), (None, None));
    }

    #[test]
    fn jam_setempat_bolak_balik() {
        for day in [days(2027, 1, 15), days(2027, 7, 15)] {
            let utc = day * 86_400 + 12 * 3600;
            assert_eq!(to_utc(to_local(utc).unwrap()), Some(utc));
        }
        assert!((local() - unix_ms() / 1000 - offset()).abs() <= 1);
    }
}
