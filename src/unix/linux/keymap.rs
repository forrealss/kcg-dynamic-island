//! Dari tombol fisik ke kode tombol dan hurufnya, menurut tata letak papan ketik yang sedang dipakai.
use super::x11::Server;
use crate::win::keys::*;
use x11rb::{connection::Connection, protocol::xproto::ConnectionExt as _};

#[derive(Default)]
pub struct Keymap {
    first: u8,
    per: usize,
    symbols: Vec<u32>,
    /// Tanda baca mati yang menunggu huruf berikutnya.
    dead: Option<u32>,
}

/// Penanda tombol pengubah di tiap kejadian.
pub const SHIFT: u16 = 1;
pub const CAPS: u16 = 2;
pub const CONTROL: u16 = 4;
pub const ALT: u16 = 8;
pub const NUM: u16 = 16;
pub const SUPER: u16 = 64;
pub const ALT_GR: u16 = 128;

impl Keymap {
    pub fn read(x: &Server) -> Keymap {
        let (first, last) = (x.conn.setup().min_keycode, x.conn.setup().max_keycode);
        let found = x.conn.get_keyboard_mapping(first, last - first + 1).ok().and_then(|c| c.reply().ok());
        found.map_or_else(Keymap::default, |r| Keymap { first, per: r.keysyms_per_keycode as usize, symbols: r.keysyms, dead: None })
    }
    fn row(&self, code: u8) -> &[u32] {
        let from = code.saturating_sub(self.first) as usize * self.per;
        self.symbols.get(from..from + self.per).unwrap_or_default()
    }
    /// Kode tombolnya; tombol huruf di tata letak non-Latin mengikuti letaknya di papan ketik biasa.
    pub fn key(&self, code: u8) -> VIRTUAL_KEY {
        let row = self.row(code);
        let known = row.iter().take(1).chain(row.iter().skip(2)).find_map(|s| of_symbol(*s));
        known.or_else(|| of_place(code)).unwrap_or_default()
    }
    /// Tombol fisik yang menghasilkan kode ini.
    pub fn codes(&self, key: VIRTUAL_KEY) -> Vec<u8> {
        if self.per == 0 {
            return vec![];
        }
        (0..self.symbols.len() / self.per).map(|i| self.first + i as u8).filter(|c| self.key(*c) == key).collect()
    }
    /// Simbol yang dihasilkan tombol ini bersama tombol pengubahnya.
    fn symbol(&self, code: u8, state: u16) -> u32 {
        let row = self.row(code);
        let at = |i: usize| row.get(i).copied().unwrap_or(0);
        let group = (state >> 13 & 3) as usize;
        let base = if group == 1 && (at(2) != 0 || at(3) != 0) { 2 } else { 0 } + if state & ALT_GR != 0 && (at(4) != 0 || at(5) != 0) { 4 } else { 0 };
        let (plain, mut shifted) = (at(base), at(base + 1));
        if shifted == 0 {
            shifted = plain;
        }
        let shift = state & SHIFT != 0;
        // Angka di papan angka kebalikannya: Num Lock menyalakannya, Shift mematikannya.
        if (0xFF80..=0xFFBD).contains(&shifted) {
            return if (state & NUM != 0) != shift { shifted } else { plain };
        }
        let letter = xkeysym::Keysym::from(plain).key_char().is_some_and(|c| c.is_lowercase() && c.to_uppercase().next() != Some(c));
        if shift != (letter && state & CAPS != 0) { shifted } else { plain }
    }
    /// Huruf yang diketik, dengan tanda baca mati yang menunggu sudah digabungkan.
    pub fn typed(&mut self, code: u8, state: u16) -> Vec<char> {
        if state & (CONTROL | SUPER) != 0 || state & ALT != 0 && state & ALT_GR == 0 {
            return vec![];
        }
        let symbol = self.symbol(code, state);
        if (0xFE50..=0xFE6F).contains(&symbol) {
            return match self.dead.replace(symbol) {
                // Ditekan dua kali berarti tanda bacanya sendiri.
                Some(before) if before == symbol => {
                    self.dead = None;
                    mark(symbol).into_iter().collect()
                }
                _ => vec![],
            };
        }
        let Some(c) = xkeysym::Keysym::from(symbol).key_char().filter(|c| !c.is_control()) else { return vec![] };
        match self.dead.take() {
            None => vec![c],
            Some(d) => match combine(d, c) {
                Some(one) => vec![one],
                None if c == ' ' => mark(d).into_iter().collect(),
                None => mark(d).into_iter().chain([c]).collect(),
            },
        }
    }
}

fn of_symbol(s: u32) -> Option<VIRTUAL_KEY> {
    let code = match s {
        0x61..=0x7A => s as u16 - 0x20,
        0x30..=0x39 | 0x41..=0x5A => s as u16,
        0xFFB0..=0xFFB9 => (s - 0xFFB0) as u16 + 0x30,
        0xFFBE..=0xFFD5 => (s - 0xFFBE) as u16 + 0x70,
        _ => {
            return Some(match s {
                0x20 | 0xFF80 => VK_SPACE,
                0xFF08 => VK_BACK,
                0xFF09 | 0xFE20 => VK_TAB,
                0xFF0D | 0xFF8D => VK_RETURN,
                0xFF1B => VK_ESCAPE,
                0xFF50 | 0xFF95 => VK_HOME,
                0xFF51 | 0xFF96 => VK_LEFT,
                0xFF52 | 0xFF97 => VK_UP,
                0xFF53 | 0xFF98 => VK_RIGHT,
                0xFF54 | 0xFF99 => VK_DOWN,
                0xFF55 | 0xFF9A => VK_PRIOR,
                0xFF56 | 0xFF9B => VK_NEXT,
                0xFF57 | 0xFF9C => VK_END,
                0xFF61 => VK_SNAPSHOT,
                0xFF63 | 0xFF9E => VK_INSERT,
                0xFFFF | 0xFF9F => VK_DELETE,
                0xFF67 => VK_APPS,
                0xFFE1 => VK_LSHIFT,
                0xFFE2 => VK_RSHIFT,
                0xFFE3 => VK_LCONTROL,
                0xFFE4 => VK_RCONTROL,
                0xFFE5 => VK_CAPITAL,
                0xFFE7 | 0xFFE9 => VK_LMENU,
                0xFFE8 | 0xFFEA | 0xFE03 => VK_RMENU,
                0xFFEB => VK_LWIN,
                0xFFEC => VK_RWIN,
                0x1008_FF11 => VK_VOLUME_DOWN,
                0x1008_FF12 => VK_VOLUME_MUTE,
                0x1008_FF13 => VK_VOLUME_UP,
                0x3B | 0x3A => VIRTUAL_KEY(0xBA),
                0x3D | 0x2B => VIRTUAL_KEY(0xBB),
                0x2C => VIRTUAL_KEY(0xBC),
                0x2D => VIRTUAL_KEY(0xBD),
                0x2E => VIRTUAL_KEY(0xBE),
                0x2F => VIRTUAL_KEY(0xBF),
                0x60 => VIRTUAL_KEY(0xC0),
                0x5B => VIRTUAL_KEY(0xDB),
                0x5C => VIRTUAL_KEY(0xDC),
                0x5D => VIRTUAL_KEY(0xDD),
                0x27 => VIRTUAL_KEY(0xDE),
                _ => return None,
            });
        }
    };
    Some(VIRTUAL_KEY(code))
}
/// Letak huruf di papan ketik biasa, menurut nomor tombol evdev yang dipakai semua desktop Linux sekarang.
fn of_place(code: u8) -> Option<VIRTUAL_KEY> {
    let rows: [(u8, &[u8]); 4] = [(10, b"1234567890"), (24, b"QWERTYUIOP"), (38, b"ASDFGHJKL"), (52, b"ZXCVBNM")];
    rows.iter().find_map(|(from, keys)| keys.get(code.checked_sub(*from)? as usize)).map(|k| VIRTUAL_KEY(u16::from(*k)))
}

/// Tanda baca mati yang berdiri sendiri.
fn mark(dead: u32) -> Option<char> {
    Some(match dead {
        0xFE50 => '`',
        0xFE51 => '´',
        0xFE52 => '^',
        0xFE53 => '~',
        0xFE54 => '¯',
        0xFE55 => '˘',
        0xFE56 => '˙',
        0xFE57 => '¨',
        0xFE58 => '°',
        0xFE59 => '˝',
        0xFE5A => 'ˇ',
        0xFE5B => '¸',
        0xFE5C => '˛',
        _ => return None,
    })
}
/// Huruf yang bertanda baca, misalnya ´ lalu e menjadi é.
fn combine(dead: u32, c: char) -> Option<char> {
    let (from, to) = match dead {
        0xFE50 => ("aeiounAEIOUN", "àèìòùǹÀÈÌÒÙǸ"),
        0xFE51 => ("aeiouyclnrszgkmpwAEIOUYCLNRSZGKMPW", "áéíóúýćĺńŕśźǵḱḿṕẃÁÉÍÓÚÝĆĹŃŔŚŹǴḰḾṔẂ"),
        0xFE52 => ("aeiouwyacghjszAEIOUWYCGHJSZ", "âêîôûŵŷâĉĝĥĵŝẑÂÊÎÔÛŴŶĈĜĤĴŜẐ"),
        0xFE53 => ("anoiuevyANOIUEVY", "ãñõĩũẽṽỹÃÑÕĨŨẼṼỸ"),
        0xFE54 => ("aeiougyAEIOUGY", "āēīōūḡȳĀĒĪŌŪḠȲ"),
        0xFE55 => ("aegiouAEGIOU", "ăĕğĭŏŭĂĔĞĬŎŬ"),
        0xFE56 => ("zcegaiZCEGAI", "żċėġȧıŻĊĖĠȦİ"),
        0xFE57 => ("aeiouyAEIOUY", "äëïöüÿÄËÏÖÜŸ"),
        0xFE58 => ("auAU", "åůÅŮ"),
        0xFE59 => ("ouOU", "őűŐŰ"),
        0xFE5A => ("cdelnrstzgCDELNRSTZG", "čďěľňřšťžǧČĎĚĽŇŘŠŤŽǦ"),
        0xFE5B => ("cstgklnrCSTGKLNR", "çşţģķļņŗÇŞŢĢĶĻŅŖ"),
        0xFE5C => ("aeiuoAEIUO", "ąęįųǫĄĘĮŲǪ"),
        _ => return None,
    };
    let at = from.chars().position(|f| f == c)?;
    to.chars().nth(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map() -> Keymap {
        // Tiga tombol: a, 1/!, dan é mati di tata letak dua kelompok.
        let rows: [[u32; 6]; 4] = [[0x61, 0x41, 0x6C6, 0x6E6, 0, 0], [0x31, 0x21, 0x31, 0x21, 0, 0], [0xFE51, 0xFE57, 0, 0, 0x40, 0], [0xFF9C, 0xFFB1, 0, 0, 0, 0]];
        Keymap { first: 38, per: 6, symbols: rows.concat(), dead: None }
    }

    #[test]
    fn huruf_menurut_shift_caps_dan_kelompoknya() {
        let mut m = map();
        assert_eq!((m.typed(38, 0), m.typed(38, SHIFT), m.typed(38, CAPS), m.typed(38, CAPS | SHIFT)), (vec!['a'], vec!['A'], vec!['A'], vec!['a']));
        assert_eq!((m.typed(39, SHIFT), m.typed(39, CAPS)), (vec!['!'], vec!['1']), "Caps Lock hanya untuk huruf");
        assert_eq!(m.typed(38, 1 << 13), vec!['ф'], "kelompok kedua");
        assert!(m.typed(38, CONTROL).is_empty());
        assert_eq!((m.typed(41, NUM), m.typed(41, 0)), (vec!['1'], vec![]), "papan angka");
    }

    #[test]
    fn tanda_baca_mati_digabung() {
        let mut m = map();
        assert!(m.typed(40, 0).is_empty());
        assert_eq!(m.typed(38, 0), vec!['á']);
        assert!(m.typed(40, 0).is_empty());
        assert_eq!(m.typed(39, 0), vec!['´', '1'], "yang tidak bisa digabung tetap ditulis");
        m.typed(40, 0);
        assert_eq!(m.typed(40, 0), vec!['´']);
    }

    #[test]
    fn kode_tombolnya_sama_dengan_windows() {
        let m = map();
        assert_eq!((m.key(38), m.key(39)), (VK_A, VIRTUAL_KEY(0x31)));
        assert_eq!(m.codes(VK_A), vec![38]);
        assert_eq!((of_symbol(0xFFBE), of_symbol(0xFF0D), of_place(54)), (Some(VK_F1), Some(VK_RETURN), Some(VK_C)));
    }
}
