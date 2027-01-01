//! Jam, zona waktu, dan kalender Hijriah milik Windows. Waktu dinding dihitung sebagai detik sejak 1970 menurut jam setempat.
use crate::clock::{DAY, date, day_of, days};
use windows::{
    Win32::{
        Foundation::SYSTEMTIME,
        Globalization::{ENUM_DATE_FORMATS_FLAGS, GetDateFormatEx, GetLocaleInfoEx, LOCALE_SSHORTTIME},
        System::{
            SystemInformation::GetLocalTime,
            Time::{GetTimeZoneInformation, SystemTimeToTzSpecificLocalTime, TIME_ZONE_INFORMATION, TzSpecificLocalTimeToSystemTime},
        },
    },
    core::w,
};

fn system(t: i64) -> SYSTEMTIME {
    let ((y, m, d), s) = (date(day_of(t)), t.rem_euclid(DAY));
    SYSTEMTIME { wYear: y as u16, wMonth: m as u16, wDay: d as u16, wHour: (s / 3600) as u16, wMinute: (s / 60 % 60) as u16, wSecond: (s % 60) as u16, ..Default::default() }
}
fn seconds(s: SYSTEMTIME) -> i64 {
    days(s.wYear as i64, s.wMonth as i64, s.wDay as i64) * DAY + s.wHour as i64 * 3600 + s.wMinute as i64 * 60 + s.wSecond as i64
}

/// Jam dinding sekarang.
pub fn local() -> i64 {
    seconds(unsafe { GetLocalTime() })
}
/// Selisih jam setempat dari UTC sekarang, dalam detik.
pub fn offset() -> i64 {
    let mut z = TIME_ZONE_INFORMATION::default();
    let kind = unsafe { GetTimeZoneInformation(&mut z) };
    -60 * (z.Bias + if kind == 2 { z.DaylightBias } else if kind == 1 { z.StandardBias } else { 0 }) as i64
}
pub fn to_local(utc: i64) -> Option<i64> {
    let mut out = SYSTEMTIME::default();
    unsafe { SystemTimeToTzSpecificLocalTime(None, &system(utc), &mut out) }.ok().map(|()| seconds(out))
}
pub fn to_utc(local: i64) -> Option<i64> {
    let mut out = SYSTEMTIME::default();
    unsafe { TzSpecificLocalTimeToSystemTime(None, &system(local), &mut out) }.ok().map(|()| seconds(out))
}

/// Tahun, bulan, tanggal Hijriah menurut kalender Umm al-Qura, yang dipakai Arab Saudi.
pub fn umm_al_qura(day: i64) -> Option<(i64, i64, i64)> {
    let (t, mut text) = (system(day * DAY), [0u16; 32]);
    let t = SYSTEMTIME { wHour: 0, ..t };
    let n = unsafe { GetDateFormatEx(w!("ar-SA"), ENUM_DATE_FORMATS_FLAGS(0), Some(&t), w!("yyyy-MM-dd"), Some(&mut text), None) };
    let text = String::from_utf16_lossy(&text[..(n as usize).saturating_sub(1)]);
    let mut parts = text.split('-').map(|p| p.trim_matches(|c: char| !c.is_ascii_digit()).parse::<i64>().ok());
    let found = (parts.next()??, parts.next()??, parts.next()??);
    // Windows yang kalender Arabnya diubah ke Masehi tidak memberi tahun Hijriah.
    (1300..1700).contains(&found.0).then_some(found)
}

/// Jam ditulis 12 jam di pengaturan wilayahnya.
pub fn half_day() -> bool {
    let mut text = [0u16; 80];
    let n = unsafe { GetLocaleInfoEx(None, LOCALE_SSHORTTIME, Some(&mut text)) };
    String::from_utf16_lossy(&text[..n.max(0) as usize]).contains('h')
}
