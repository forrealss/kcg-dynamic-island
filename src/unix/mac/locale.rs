//! Bahasa dan wilayah pengguna.
use super::sys::ns;
use objc2::rc::autoreleasepool;
use objc2_foundation::{NSDateFormatter, NSLocale};

/// Dari "id_ID@calendar=gregorian" ke "id-ID".
fn plain(code: &str) -> String {
    code.split('@').next().unwrap_or_default().replace('_', "-")
}
/// Bahasa tampilannya, misalnya "id-ID".
pub fn display() -> String {
    if cfg!(test) {
        return "en".into();
    }
    autoreleasepool(|_| NSLocale::preferredLanguages().iter().next().map(|l| plain(&l.to_string()))).filter(|l| !l.is_empty()).unwrap_or_else(|| "en".into())
}
/// Bahasa format tanggal dan angkanya, misalnya "id-ID".
pub fn format() -> String {
    if cfg!(test) {
        return display();
    }
    autoreleasepool(|_| plain(&NSLocale::currentLocale().localeIdentifier().to_string()))
}
/// Kode negaranya, misalnya "ID".
pub fn country() -> Option<String> {
    if cfg!(test) {
        return None;
    }
    // Penggantinya baru ada di macOS 14.
    #[allow(deprecated)]
    autoreleasepool(|_| NSLocale::currentLocale().countryCode().map(|c| c.to_string().to_uppercase()))
}
/// Jamnya ditulis 12 jam, menurut kebiasaan wilayahnya atau pilihan pengguna sendiri.
pub fn half_day() -> bool {
    // "j" berarti jam dalam bentuk yang dipakai; "a" di hasilnya tanda pagi atau sore.
    !cfg!(test) && autoreleasepool(|_| NSDateFormatter::dateFormatFromTemplate_options_locale(&ns("j"), 0, Some(&NSLocale::currentLocale())).is_some_and(|f| f.to_string().contains('a')))
}

#[cfg(test)]
mod tests {
    #[test]
    fn kode_bahasa() {
        assert_eq!((super::plain("id_ID@calendar=gregorian"), super::plain("zh-Hans_CN")), ("id-ID".into(), "zh-Hans-CN".into()));
    }
}
