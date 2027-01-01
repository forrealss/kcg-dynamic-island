//! Kombinasi tombol untuk pintasan, ditulis seperti "Ctrl+Alt+N".
use crate::lang::t;

/// Urutan bitnya sama dengan yang dipakai Windows untuk pintasan global.
pub const ALT: u32 = 1;
pub const CTRL: u32 = 2;
pub const SHIFT: u32 = 4;
pub const WIN: u32 = 8;
const NAMED: [(u32, &str); 4] = [(CTRL, "Ctrl"), (ALT, "Alt"), (SHIFT, "Shift"), (WIN, "Win")];

const SPACE: u16 = 0x20;
const KEYS: [(u16, &str); 26] = [
    (SPACE, "Space"),
    (0x09, "Tab"),
    (0x0D, "Enter"),
    (0x08, "Backspace"),
    (0x2D, "Insert"),
    (0x2E, "Delete"),
    (0x24, "Home"),
    (0x23, "End"),
    (0x21, "PageUp"),
    (0x22, "PageDown"),
    (0x25, "Left"),
    (0x26, "Up"),
    (0x27, "Right"),
    (0x28, "Down"),
    (0x2C, "PrintScreen"),
    (0xBA, ";"),
    (0xBB, "="),
    (0xBC, ","),
    (0xBD, "-"),
    (0xBE, "."),
    (0xBF, "/"),
    (0xC0, "`"),
    (0xDB, "["),
    (0xDC, "\\"),
    (0xDD, "]"),
    (0xDE, "'"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Combo {
    pub held: u32,
    /// Kode tombol virtual Windows.
    pub key: u16,
}

fn name(key: u16) -> Option<String> {
    match key {
        0x30..=0x39 | 0x41..=0x5A => Some((key as u8 as char).to_string()),
        0x70..=0x87 => Some(format!("F{}", key - 0x6F)),
        _ => KEYS.iter().find(|k| k.0 == key).map(|k| k.1.to_owned()),
    }
}
fn code(text: &str) -> Option<u16> {
    (1..=0xFF).find(|k| name(*k).is_some_and(|n| n.eq_ignore_ascii_case(text)))
}

impl Combo {
    /// None bila kosong atau tidak dikenali.
    pub fn parse(text: &str) -> Option<Combo> {
        let (mut held, mut key) = (0, None);
        for part in text.split('+').map(str::trim).filter(|p| !p.is_empty()) {
            match (NAMED.iter().find(|n| n.1.eq_ignore_ascii_case(part)), key) {
                (Some(m), _) => held |= m.0,
                (None, None) => key = Some(code(part)?),
                (None, Some(_)) => return None,
            }
        }
        key.map(|key| Combo { held, key })
    }
    /// Tanpa Ctrl, Alt, atau Win, hanya tombol fungsi dan Print Screen yang aman dipakai sebagai pintasan global.
    pub fn usable(&self) -> bool {
        name(self.key).is_some() && (self.held & (CTRL | ALT | WIN) != 0 || matches!(self.key, 0x70..=0x87 | 0x2C))
    }
    pub fn text(&self) -> String {
        self.join(&name(self.key).unwrap_or("?".into()))
    }
    /// Untuk ditampilkan, dengan nama tombol dalam bahasa pengguna.
    pub fn shown(&self) -> String {
        let text = if self.key == SPACE { self.join(&t("Spasi")) } else { self.text() };
        if cfg!(all(target_os = "macos", not(test))) { text.replace("Ctrl+", "Control+").replace("Alt+", "Option+").replace("Win+", "Command+") } else { text }
    }
    fn join(&self, key: &str) -> String {
        NAMED.iter().filter(|n| self.held & n.0 != 0).map(|n| n.1).chain([key]).collect::<Vec<_>>().join("+")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dibaca_dan_ditulis_lagi() {
        for (text, held, key) in [("Ctrl+Alt+N", CTRL | ALT, 0x4E), ("alt + space", ALT, 0x20), ("Win+Shift+F12", WIN | SHIFT, 0x7B), ("PrintScreen", 0, 0x2C), ("Ctrl+;", CTRL, 0xBA), ("Ctrl+Shift+3", CTRL | SHIFT, 0x33)] {
            let c = Combo::parse(text).unwrap();
            assert_eq!(c, Combo { held, key }, "{text}");
            assert_eq!(Combo::parse(&c.text()), Some(c));
        }
        assert_eq!(Combo::parse("shift+ctrl+a").unwrap().text(), "Ctrl+Shift+A");
        for broken in ["", "   ", "Ctrl", "Ctrl+Alt", "Ctrl+Ngawur", "A+B", "Hyper+A"] {
            assert_eq!(Combo::parse(broken), None, "{broken}");
        }
    }

    #[test]
    fn huruf_saja_bukan_pintasan() {
        assert!(!Combo::parse("Shift+A").unwrap().usable() && !Combo::parse("Space").unwrap().usable());
        assert!(Combo::parse("PrintScreen").unwrap().usable() && Combo::parse("F5").unwrap().usable() && Combo::parse("Win+Tab").unwrap().usable());
        assert_eq!(Combo::parse("Alt+Space").unwrap().shown(), "Alt+Spasi");
    }
}
