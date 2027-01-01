//! Kebiasaan menulis angka, uang, dan tanggal menurut bahasa tampilannya.
use crate::{
    core::{culture, search::decimal::Style},
    lang,
};

pub fn numbers() -> Style {
    let h = culture::Habits::of(lang::code());
    Style { point: h.decimal.to_string(), group: h.group.to_string() }
}

/// Kode mata uang di wilayah ini, atau dolar bila tidak dikenal.
pub fn currency() -> String {
    super::home::currency(&super::home::code()).unwrap_or("USD").into()
}

/// Tanggal menurut urutan bahasanya; pola Indonesia menjadi kunci terjemahannya, misalnya "d MMM" menjadi "MMM d".
pub fn date(t: i64, pattern: &str) -> String {
    culture::day_text(t, pattern)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock;

    #[test]
    fn kebiasaan_indonesia() {
        assert_eq!(numbers(), Style::new(",", "."));
        assert_eq!(currency(), "IDR");
        let t = clock::days(2027, 1, 1) * clock::DAY + 3600;
        assert_eq!(date(t, "d MMM"), "1 Jan");
        assert_eq!(date(t, "dddd, d MMMM yyyy"), "Jumat, 1 Januari 2027");
        assert_eq!(date(t, "ddd, d MMM"), "Jum, 1 Jan");
    }
}
