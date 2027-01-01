//! Warna dalam ruang OKLab, yang jaraknya sesuai dengan beda warna yang dilihat mata, dan nama warna sehari-hari.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lab {
    pub l: f64,
    pub a: f64,
    pub b: f64,
}

fn linear(v: u8) -> f64 {
    let x = v as f64 / 255.0;
    if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
}

#[allow(dead_code)]
impl Lab {
    pub const fn new(l: f64, a: f64, b: f64) -> Lab {
        Lab { l, a, b }
    }
    pub fn from_rgb(r: u8, g: u8, b: u8) -> Lab {
        let (r, g, b) = (linear(r), linear(g), linear(b));
        let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
        let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
        let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
        Lab { l: 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s, a: 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s, b: 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s }
    }
    pub fn from_hex(hex: u32) -> Lab {
        Lab::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
    }
    /// Merah, hijau, biru dalam cahaya linear, bisa sedikit di luar 0 sampai 1.
    pub fn to_linear(self) -> [f64; 3] {
        let l = (self.l + 0.3963377774 * self.a + 0.2158037573 * self.b).powi(3);
        let m = (self.l - 0.1055613458 * self.a - 0.0638541728 * self.b).powi(3);
        let s = (self.l - 0.0894841775 * self.a - 1.2914855480 * self.b).powi(3);
        [4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s, -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s, -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s]
    }
    pub fn mix(self, o: Lab, t: f64) -> Lab {
        Lab { l: self.l + (o.l - self.l) * t, a: self.a + (o.a - self.a) * t, b: self.b + (o.b - self.b) * t }
    }
}

const KNOWN: [(&str, u32); 49] = [
    ("Hitam", 0x0C0C0D), ("Hitam", 0x1E1E20), ("Abu-abu tua", 0x4A4A4C), ("Abu-abu", 0x808080), ("Abu-abu muda", 0xBDBDBF), ("Putih", 0xFFFFFF), ("Putih", 0xEDEDED),
    ("Putih gading", 0xF6F0DC), ("Krem", 0xEBD9B0), ("Merah", 0xE3201B), ("Merah", 0xC4161C), ("Merah marun", 0x7A1016), ("Merah bata", 0xA8432D),
    ("Merah muda", 0xFFB3C1), ("Merah muda", 0xF587A6), ("Merah jambu", 0xE84A86), ("Salem", 0xFA8A76), ("Jingga", 0xFF8A00), ("Jingga tua", 0xD25A0A),
    ("Persik", 0xFFCBA0), ("Cokelat", 0x7A4A22), ("Cokelat muda", 0xB48560), ("Cokelat tua", 0x40261A), ("Kuning", 0xFFDE00), ("Kuning", 0xF5C518), ("Kuning muda", 0xFFF3A0),
    ("Kuning mustar", 0xC99A1E), ("Hijau limau", 0xA6D23A), ("Hijau", 0x2FA043), ("Hijau", 0x00B84A), ("Hijau", 0x0A7A2A), ("Hijau tua", 0x174D2C), ("Hijau muda", 0xA5E3A5),
    ("Hijau zaitun", 0x6C7430), ("Hijau lumut", 0x8A9A5B), ("Toska", 0x17A398), ("Toska muda", 0x86E0D3), ("Toska tua", 0x0B5C5C), ("Biru langit", 0x6FC3F2),
    ("Biru muda", 0xB5DCF0), ("Biru", 0x1B6FE0), ("Biru", 0x1530F0), ("Biru tua", 0x143A85), ("Biru dongker", 0x0E1B45), ("Biru keabuan", 0x6B86A3),
    ("Ungu", 0x7E3FC9), ("Ungu muda", 0xC3A6EE), ("Ungu tua", 0x40206B), ("Magenta", 0xD426A6),
];

/// Nama warna terdekat. Beda rona lebih menentukan daripada beda terang: bayangan pada benda merah tetap merah.
pub fn name(r: u8, g: u8, b: u8) -> &'static str {
    let c = Lab::from_rgb(r, g, b);
    let far = |k: Lab| 0.55 * (k.l - c.l).powi(2) + 1.6 * ((k.a - c.a).powi(2) + (k.b - c.b).powi(2));
    KNOWN.iter().min_by(|x, y| far(Lab::from_hex(x.1)).total_cmp(&far(Lab::from_hex(y.1)))).map_or("", |k| k.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nama_warna() {
        for (hex, wanted) in [(0xE01010, "Merah"), (0x0A0A0A, "Hitam"), (0xFAFAFA, "Putih"), (0x1E90FF, "Biru"), (0x00C853, "Hijau"), (0xFFD700, "Kuning"), (0x8B4513, "Cokelat")] {
            assert_eq!(name((hex >> 16) as u8, (hex >> 8) as u8, hex as u8), wanted, "{hex:06X}");
        }
    }

    #[test]
    fn bolak_balik_lab() {
        let [r, g, b] = Lab::from_hex(0x3366CC).to_linear();
        assert!((r - linear(0x33)).abs() < 1e-4 && (g - linear(0x66)).abs() < 1e-4 && (b - linear(0xCC)).abs() < 1e-4);
    }
}
