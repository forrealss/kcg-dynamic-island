//! Kecocokan nama dengan yang diketik di kotak cari, hitungan, mata uang, perintah, dan susunan hasilnya.
pub mod address;
pub mod calculator;
pub mod command;
pub mod currency;
pub mod decimal;
pub mod groups;
pub mod kinds;
pub mod pages;

/// Huruf kecil tanpa tanda baca di atas atau bawahnya, supaya "cafe" cocok dengan "Café".
pub fn fold(text: &str) -> Vec<char> {
    text.chars().flat_map(char::to_lowercase).filter(|c| !matches!(*c, '\u{300}'..='\u{36F}')).map(bare).collect()
}

fn bare(c: char) -> char {
    const ALL: [(char, &str); 24] = [
        ('a', "àáâãäåāăąǎạảấầẩẫậắằẳẵặ"),
        ('c', "çćĉċč"),
        ('d', "ďḍ"),
        ('e', "èéêëēĕėęěẹẻẽếềểễệ"),
        ('g', "ĝğġģǧ"),
        ('h', "ĥḥ"),
        ('i', "ìíîïĩīĭįıǐỉị"),
        ('j', "ĵ"),
        ('k', "ķ"),
        ('l', "ĺļľŀ"),
        ('n', "ñńņňŉ"),
        ('o', "òóôõöōŏőǒơọỏốồổỗộớờởỡợ"),
        ('r', "ŕŗř"),
        ('s', "śŝşšșṣ"),
        ('t', "ţťțṭ"),
        ('u', "ùúûüũūŭůűųǔưụủứừửữự"),
        ('w', "ŵ"),
        ('y', "ýÿŷỳỵỷỹ"),
        ('z', "źżžẓ"),
        ('е', "ёѐ"),
        ('и', "йѝ"),
        ('і', "ї"),
        ('г', "ѓ"),
        ('к', "ќ"),
    ];
    if c.is_ascii() { c } else { ALL.iter().find(|a| a.1.contains(c)).map_or(c, |a| a.0) }
}

/// 0 bila tidak cocok; makin besar makin cocok.
pub fn score(name: &str, query: &str) -> i32 {
    let query = query.trim();
    if query.is_empty() || name.is_empty() {
        return 0;
    }
    let (n, q) = (fold(name), fold(query));
    let extra = (n.len() as i32 - q.len() as i32).min(99);
    if n == q {
        return 1000;
    }
    if n.starts_with(&q) {
        return 900 - extra;
    }
    if n.iter().enumerate().any(|(i, c)| *c == ' ' && n[i + 1..].starts_with(&q)) {
        return 750 - extra;
    }
    // Setiap kata yang diketik adalah awal salah satu kata pada nama: "vis cod" cocok dengan Visual Studio Code.
    let words: Vec<&[char]> = n.split(|c| " -_.()".contains(*c)).filter(|w| !w.is_empty()).collect();
    let parts: Vec<&[char]> = q.split(|c| *c == ' ').filter(|p| !p.is_empty()).collect();
    if parts.len() > 1 && parts.iter().all(|p| words.iter().any(|w| w.starts_with(p))) {
        return 650 - extra;
    }
    if q.len() > 1 && words.len() >= q.len() && words.iter().map(|w| w[0]).take(q.len()).eq(q.iter().copied()) {
        return 550 - extra;
    }
    if q.len() > 1 && n.windows(q.len()).any(|w| w == q) {
        return 350 - extra;
    }
    let mut rest = q.iter().peekable();
    for c in &n {
        if rest.peek() == Some(&c) {
            rest.next();
        }
    }
    if q.len() >= 3 && rest.peek().is_none() { 150 - extra } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mendahulukan_aplikasi_yang_dimaksud() {
        for query in ["vs", "vis cod", "code", "visual studio code"] {
            let apps = ["Kalkulator", "Visual Studio Code", "Microsoft Edge", "Decoder", "Discord"];
            assert_eq!(apps.iter().max_by_key(|a| score(a, query)), Some(&"Visual Studio Code"), "{query}");
        }
    }

    #[test]
    fn tanpa_memandang_aksen() {
        assert!(score("Café Menu", "cafe") > score("My Cafe", "cafe") && score("My Cafe", "cafe") > 0);
        assert_eq!((score("Microsoft Edge", "photoshop"), score("Edge", ""), score("", "a")), (0, 0, 0));
        assert!(score("PowerPoint", "pwrp") > 0);
        assert!(score("Ёлка", "елка") == 1000);
    }

    #[test]
    fn urutan_kecocokan() {
        assert_eq!(score("Kalkulator", "kalkulator"), 1000);
        assert_eq!(score("Kalender", "kal"), 895);
        assert_eq!(score("Hari ini", "ini"), 745);
        assert_eq!(score("Tangkapan dan pencarian", "tang cari"), 136, "bukan awal kata, tetapi urutan hurufnya sama");
        assert_eq!(score("Laporan-akhir.txt", "akhir"), 338);
    }
}
