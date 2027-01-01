//! Desktop yang sedang dipakai, dan setelannya lewat gsettings.
use super::tools;
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Desktop {
    Gnome,
    Kde,
    Xfce,
    Cinnamon,
    Mate,
    Other,
}
pub use Desktop::*;

pub fn now() -> Desktop {
    static NOW: OnceLock<Desktop> = OnceLock::new();
    *NOW.get_or_init(|| of(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default()))
}
/// `XDG_CURRENT_DESKTOP` bisa memuat beberapa nama, misalnya "ubuntu:GNOME".
fn of(names: &str) -> Desktop {
    let names = names.to_lowercase();
    let known = [("gnome", Gnome), ("unity", Gnome), ("budgie", Gnome), ("pantheon", Gnome), ("kde", Kde), ("xfce", Xfce), ("cinnamon", Cinnamon), ("mate", Mate)];
    known.iter().find(|k| names.contains(k.0)).map_or(Other, |k| k.1)
}

/// Nilai satu setelan tanpa tanda kutipnya; None bila skemanya tidak ada.
pub fn setting(schema: &str, key: &str) -> Option<String> {
    tools::read("gsettings", &["get", schema, key]).map(|t| bare(&t))
}
pub fn set(schema: &str, key: &str, value: &str) -> bool {
    tools::run("gsettings", &["set", schema, key, value])
}
/// "'teks'" menjadi "teks".
pub fn bare(text: &str) -> String {
    let text = text.trim();
    let inside = ['\'', '"'].iter().find_map(|q| text.strip_prefix(*q)?.strip_suffix(*q));
    inside.map_or_else(|| text.to_owned(), |t| t.replace("\\'", "'").replace("\\\"", "\"").replace("\\\\", "\\"))
}
/// Teks di dalam daftar seperti "['a.desktop', 'b.desktop']".
pub fn items(text: &str) -> Vec<String> {
    let mut all = vec![];
    let mut rest = text;
    while let Some(at) = rest.find(['\'', '"']) {
        let quote = &rest[at..at + 1];
        let Some(end) = rest[at + 1..].find(quote) else { break };
        all.push(rest[at + 1..at + 1 + end].to_owned());
        rest = &rest[at + end + 2..];
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nama_desktop_dan_isi_setelannya() {
        assert_eq!([of("ubuntu:GNOME"), of("KDE"), of("X-Cinnamon"), of("XFCE"), of("sway")], [Gnome, Kde, Cinnamon, Xfce, Other]);
        assert_eq!([bare("'Yaru-dark'\n"), bare("true\n"), bare("\"it's\"")], ["Yaru-dark", "true", "it's"]);
        assert_eq!(items("['a.desktop', 'b c.desktop']"), ["a.desktop", "b c.desktop"]);
        assert!(items("@as []").is_empty());
    }
}
