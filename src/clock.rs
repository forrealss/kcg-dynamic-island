//! Waktu dan tanggal. Waktu dinding disimpan sebagai detik sejak 1970 menurut jam setempat.
use crate::settings::ClockStyle;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
use windows::{
    Win32::{
        Foundation::SYSTEMTIME,
        Globalization::{ENUM_DATE_FORMATS_FLAGS, GetDateFormatEx, GetLocaleInfoEx, LOCALE_SSHORTTIME},
        System::{
            SystemInformation::GetLocalTime,
            Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION},
        },
    },
    core::w,
};

pub const DAY: i64 = 86_400;
pub const DAYS: [&str; 7] = ["Minggu", "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu"];
pub const MONTHS: [&str; 12] = ["Januari", "Februari", "Maret", "April", "Mei", "Juni", "Juli", "Agustus", "September", "Oktober", "November", "Desember"];

/// Milidetik sejak 1970 (UTC).
pub fn unix_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Jam dinding komputer ini.
pub fn local() -> i64 {
    let t = unsafe { GetLocalTime() };
    days(t.wYear as i64, t.wMonth as i64, t.wDay as i64) * DAY + t.wHour as i64 * 3600 + t.wMinute as i64 * 60 + t.wSecond as i64
}

/// Selisih jam setempat dari UTC, dalam detik.
pub fn offset() -> i64 {
    let mut z = TIME_ZONE_INFORMATION::default();
    let kind = unsafe { GetTimeZoneInformation(&mut z) };
    -60 * (z.Bias + if kind == 2 { z.DaylightBias } else if kind == 1 { z.StandardBias } else { 0 }) as i64
}

/// Hari sejak 1970 untuk tanggal Masehi.
pub fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// Tahun, bulan (1-12), tanggal.
pub fn date(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, doy - (153 * mp + 2) / 5 + 1)
}

/// Tahun, bulan, tanggal Hijriah menurut kalender Umm al-Qura bawaan Windows, yang dipakai Arab Saudi.
pub fn umm_al_qura(days: i64) -> Option<(i64, i64, i64)> {
    let (y, m, d) = date(days);
    let t = SYSTEMTIME { wYear: y as u16, wMonth: m as u16, wDay: d as u16, ..Default::default() };
    let mut text = [0u16; 32];
    let n = unsafe { GetDateFormatEx(w!("ar-SA"), ENUM_DATE_FORMATS_FLAGS(0), Some(&t), w!("yyyy-MM-dd"), Some(&mut text), None) };
    let text = String::from_utf16_lossy(&text[..(n as usize).saturating_sub(1)]);
    let mut parts = text.split('-').map(|p| p.trim_matches(|c: char| !c.is_ascii_digit()).parse::<i64>().ok());
    let found = (parts.next()??, parts.next()??, parts.next()??);
    // Windows yang kalender Arabnya diubah ke Masehi tidak memberi tahun Hijriah.
    (1300..1700).contains(&found.0).then_some(found)
}

/// 0 = Minggu.
pub fn weekday(days: i64) -> usize {
    (days + 4).rem_euclid(7) as usize
}
pub fn day_of(t: i64) -> i64 {
    t.div_euclid(DAY)
}

static HALF: AtomicBool = AtomicBool::new(false);

/// Jam ditulis 12 atau 24 jam di seluruh aplikasi.
pub fn set_style(style: ClockStyle) {
    let half = match style {
        ClockStyle::Hours12 => true,
        ClockStyle::Hours24 => false,
        // Tes berjalan bersamaan dan tidak boleh bergantung pada format jam laptop ini.
        ClockStyle::Auto if cfg!(test) => false,
        ClockStyle::Auto => {
            let mut text = [0u16; 80];
            let n = unsafe { GetLocaleInfoEx(None, LOCALE_SSHORTTIME, Some(&mut text)) };
            String::from_utf16_lossy(&text[..n.max(0) as usize]).contains('h')
        }
    };
    HALF.store(half, Ordering::Relaxed);
}

/// "14.05" atau "2.05 PM", gaya Indonesia.
pub fn hm(t: i64) -> String {
    let s = t.rem_euclid(DAY);
    if HALF.load(Ordering::Relaxed) {
        let h = s / 3600;
        return format!("{}.{:02} {}", (h + 11) % 12 + 1, s / 60 % 60, if h < 12 { "AM" } else { "PM" });
    }
    format!("{:02}.{:02}", s / 3600, s / 60 % 60)
}
/// "Jumat, 1 Januari 2027"
pub fn long_date(t: i64) -> String {
    let d = day_of(t);
    let (y, m, n) = date(d);
    format!("{}, {n} {} {y}", DAYS[weekday(d)], MONTHS[m as usize - 1])
}
/// "Jum, 1 Jan"
pub fn short_date(t: i64) -> String {
    let d = day_of(t);
    let (_, m, n) = date(d);
    format!("{}, {n} {}", &DAYS[weekday(d)][..3], &MONTHS[m as usize - 1][..3])
}
/// "Hari ini", "Besok", "Kemarin", atau tanggal pendek.
pub fn near_date(t: i64, now: i64) -> String {
    match day_of(t) - day_of(now) {
        0 => "Hari ini".into(),
        1 => "Besok".into(),
        -1 => "Kemarin".into(),
        _ => short_date(t),
    }
}
/// "1 jam 12 menit", "8 menit"; dibulatkan ke atas.
pub fn left(seconds: i64) -> String {
    let m = (seconds.max(0) + 59) / 60;
    match (m / 60, m % 60) {
        (0, m) => format!("{m} menit"),
        (h, 0) => format!("{h} jam"),
        (h, m) => format!("{h} jam {m} menit"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tanggal_bolak_balik() {
        assert_eq!(days(1970, 1, 1), 0);
        assert_eq!(days(2000, 2, 29), 11_016);
        for d in (-200_000..200_000).step_by(97) {
            let (y, m, n) = date(d);
            assert_eq!(days(y, m, n), d);
        }
    }

    #[test]
    fn nama_hari_dan_bulan() {
        let t = days(2027, 1, 1) * DAY + 14 * 3600 + 5 * 60;
        assert_eq!(long_date(t), "Jumat, 1 Januari 2027");
        assert_eq!(short_date(t), "Jum, 1 Jan");
        assert_eq!(hm(t), "14.05");
        assert_eq!(near_date(t + DAY, t), "Besok");
    }

    #[test]
    fn sisa_waktu() {
        assert_eq!(left(59), "1 menit");
        assert_eq!(left(3600), "1 jam");
        assert_eq!(left(4321), "1 jam 13 menit");
    }

    #[test]
    fn selisih_utc_cocok_dengan_jam_dinding() {
        assert!((unix_ms() / 1000 + offset() - local()).abs() <= 2);
    }
}
