//! Angka desimal dengan ketelitian yang sama seperti di versi C#: 96 bit dan paling banyak 28 angka di belakang koma.
//! Dengan ini 0,1 + 0,2 tepat 0,3.

/// `n / 10^scale`, bertanda.
#[derive(Clone, Copy, Debug, Default)]
pub struct Dec {
    neg: bool,
    n: u128,
    scale: u32,
}

const MOST: u128 = (1 << 96) - 1;
const PLACES: u32 = 28;

/// Cara menulis angka: pemisah pecahan dan pemisah ribuan.
#[derive(Clone, PartialEq, Debug)]
pub struct Style {
    pub point: String,
    pub group: String,
}

#[cfg(test)]
impl Style {
    pub fn new(point: &str, group: &str) -> Style {
        Style { point: point.into(), group: group.into() }
    }
}

// Hasil kali dua angka 96 bit tidak muat di u128, jadi dihitung dalam dua bagian.
type Wide = (u128, u128);

fn times(a: u128, b: u128) -> Wide {
    let (low, mask) = (64, u64::MAX as u128);
    let (a1, a0, b1, b0) = (a >> low, a & mask, b >> low, b & mask);
    let (x, y) = (a1 * b0, a0 * b1);
    let (mid, over) = x.overflowing_add(y);
    let (lo, carry) = (a0 * b0).overflowing_add(mid << low);
    (a1 * b1 + (mid >> low) + (u128::from(over) << low) + u128::from(carry), lo)
}
fn divide((hi, lo): Wide, by: u128) -> (Wide, u128) {
    let (mut q, mut rest) = ((0u128, 0u128), 0u128);
    for i in (0..256).rev() {
        let bit = if i >= 128 { hi >> (i - 128) } else { lo >> i } & 1;
        rest = rest << 1 | bit;
        q = (q.0 << 1 | q.1 >> 127, q.1 << 1);
        if rest >= by {
            rest -= by;
            q.1 |= 1;
        }
    }
    (q, rest)
}
fn ten(power: u32) -> u128 {
    10u128.pow(power)
}

/// Membuang angka terakhir seperlunya sampai muat; tepat di tengah dibulatkan ke genap. None bila terlalu besar.
fn fit(neg: bool, v: Wide, scale: u32) -> Option<Dec> {
    let mut drop = scale.saturating_sub(PLACES);
    loop {
        if drop > scale || drop > 38 {
            return None;
        }
        let ((hi, lo), rest) = divide(v, ten(drop));
        let half = ten(drop) / 2;
        let up = drop > 0 && (rest > half || rest == half && lo & 1 == 1);
        if hi == 0 && lo <= MOST - u128::from(up) {
            return Some(Dec { neg, n: lo + u128::from(up), scale: scale - drop });
        }
        drop += 1;
    }
}

impl Dec {
    pub const ZERO: Dec = Dec { neg: false, n: 0, scale: 0 };

    pub fn whole(n: u64) -> Dec {
        Dec { n: n as u128, ..Dec::ZERO }
    }
    pub fn zero(self) -> bool {
        self.n == 0
    }
    pub fn negated(self) -> Dec {
        Dec { neg: !self.neg && self.n > 0, ..self }
    }
    /// Angka biasa dengan titik sebagai pemisah pecahan, misalnya "12.5".
    pub fn parse(text: &str) -> Option<Dec> {
        let (whole, part) = text.split_once('.').unwrap_or((text, ""));
        if whole.len() + part.len() == 0 || !whole.bytes().chain(part.bytes()).all(|b| b.is_ascii_digit()) {
            return None;
        }
        let (mut n, mut scale) = (0u128, 0);
        for b in whole.bytes() {
            n = n.checked_mul(10)? + (b - b'0') as u128;
            if n > MOST {
                return None;
            }
        }
        let mut rest = part.bytes();
        for b in rest.by_ref() {
            let next = n * 10 + (b - b'0') as u128;
            if scale == PLACES || next > MOST {
                n += u128::from(b >= b'5' && n < MOST);
                break;
            }
            (n, scale) = (next, scale + 1);
        }
        Some(Dec { neg: false, n, scale })
    }
    /// Lima belas angka penting, seperti saat .NET mengubah angka biner menjadi desimal.
    pub fn from_f64(v: f64) -> Option<Dec> {
        if !v.is_finite() {
            return None;
        }
        let text = format!("{:.14e}", v.abs());
        let (digits, power) = text.split_once('e')?;
        let (n, power): (u128, i32) = (digits.replace('.', "").parse().ok()?, power.parse().ok()?);
        let scale = 14 - power;
        let d = match scale {
            ..0 => fit(v < 0.0, times(n, 10u128.checked_pow(scale.unsigned_abs())?), 0)?,
            0..=38 => fit(v < 0.0, (0, n), scale as u32)?,
            _ => Dec::ZERO,
        };
        Some(d)
    }
    pub fn to_f64(self) -> f64 {
        let v = self.n as f64 / 10f64.powi(self.scale as i32);
        if self.neg { -v } else { v }
    }

    pub fn add(self, o: Dec) -> Option<Dec> {
        let scale = self.scale.max(o.scale);
        let (a, b) = (times(self.n, ten(scale - self.scale)), times(o.n, ten(scale - o.scale)));
        if self.neg == o.neg {
            let (lo, carry) = a.1.overflowing_add(b.1);
            return fit(self.neg, (a.0 + b.0 + u128::from(carry), lo), scale);
        }
        let (neg, big, small) = if a >= b { (self.neg, a, b) } else { (o.neg, b, a) };
        let (lo, borrow) = big.1.overflowing_sub(small.1);
        fit(neg, (big.0 - small.0 - u128::from(borrow), lo), scale)
    }
    pub fn mul(self, o: Dec) -> Option<Dec> {
        fit(self.neg != o.neg, times(self.n, o.n), self.scale + o.scale)
    }
    /// None juga bila pembaginya nol.
    pub fn div(self, o: Dec) -> Option<Dec> {
        let (mut q, mut rest) = (self.n.checked_div(o.n)?, self.n.checked_rem(o.n)?);
        let mut scale = self.scale as i32 - o.scale as i32;
        while scale < 0 || rest > 0 && scale < PLACES as i32 {
            let next = q * 10 + rest * 10 / o.n;
            if next > MOST {
                break;
            }
            (q, rest, scale) = (next, rest * 10 % o.n, scale + 1);
        }
        let up = rest * 2 > o.n || rest * 2 == o.n && q & 1 == 1;
        fit(self.neg != o.neg, (0, q + u128::from(up)), u32::try_from(scale).ok()?)
    }

    /// Dibulatkan ke sekian angka di belakang koma. `even` membulatkan yang tepat di tengah ke angka genap, selain itu menjauhi nol.
    pub fn round(self, places: u32, even: bool) -> Dec {
        if self.scale <= places {
            return self;
        }
        let by = ten(self.scale - places);
        let (n, rest) = (self.n / by, self.n % by);
        let up = rest * 2 > by || rest * 2 == by && (!even || n & 1 == 1);
        Dec { n: n + u128::from(up), scale: places, ..self }
    }

    /// Ditulis dengan paling sedikit `least` dan paling banyak `most` angka di belakang koma.
    pub fn show(self, least: u32, most: u32, style: &Style, grouped: bool) -> String {
        let d = self.round(most, false);
        let digits = format!("{:0>1$}", d.n, d.scale as usize + 1);
        let (whole, part) = digits.split_at(digits.len() - d.scale as usize);
        let mut part = part.trim_end_matches('0').to_owned();
        while part.len() < least as usize {
            part.push('0');
        }
        let mut text = if d.neg && d.n > 0 { "-".to_owned() } else { String::new() };
        for (i, c) in whole.chars().enumerate() {
            if grouped && i > 0 && (whole.len() - i) % 3 == 0 {
                text.push_str(&style.group);
            }
            text.push(c);
        }
        if !part.is_empty() {
            text.push_str(&style.point);
            text.push_str(&part);
        }
        text
    }
    /// Lebih kecil dari `n`, tanpa memandang tandanya.
    pub fn under(self, n: u64) -> bool {
        self.n / ten(self.scale) < n as u128
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Dec {
        let v = Dec::parse(s.trim_start_matches('-')).unwrap();
        if s.starts_with('-') { v.negated() } else { v }
    }
    fn text(v: Option<Dec>) -> String {
        v.unwrap().show(0, 28, &Style::new(".", ""), false)
    }

    #[test]
    fn tepat_seperti_decimal_di_dotnet() {
        assert_eq!(text(d("0.1").add(d("0.2"))), "0.3");
        assert_eq!(text(d("123456789012345678901234567").add(d("1"))), "123456789012345678901234568");
        assert_eq!(text(d("1").div(d("3"))), "0.3333333333333333333333333333");
        assert_eq!(text(d("2").div(d("3"))), "0.6666666666666666666666666667");
        assert_eq!(text(d("10").div(d("0.00004"))), "250000");
        assert_eq!(text(d("99999999999999").mul(d("99999999999999"))), "9999999999999800000000000001");
        assert_eq!(text(d("1.23456789012345678").mul(d("1.23456789012345678"))), "1.5241578753238836527968299765");
        assert_eq!(text(d("5").add(d("-7.25"))), "-2.25");
        assert!(d("79228162514264337593543950335").add(d("1")).is_none(), "terlalu besar");
        assert!(d("79228162514264337593543950335").mul(d("10")).is_none());
        assert!(d("1").div(Dec::ZERO).is_none());
        assert!(Dec::parse("1.2.3").is_none() && Dec::parse(".").is_none() && Dec::parse("").is_none());
    }

    #[test]
    fn pangkat_dibulatkan_ke_lima_belas_angka() {
        assert_eq!(text(Dec::from_f64(2f64.powi(60))), "1152921504606850000");
        assert_eq!(text(Dec::from_f64(2f64.sqrt())), "1.4142135623731");
        assert_eq!(text(Dec::from_f64(-0.125)), "-0.125");
        assert!(Dec::from_f64(1e29).is_none() && Dec::from_f64(f64::NAN).is_none());
        assert!((d("12.5").to_f64() - 12.5).abs() < 1e-12);
    }

    #[test]
    fn dibulatkan_dan_ditulis() {
        let id = Style::new(",", ".");
        assert_eq!(d("1234567.891").show(0, 8, &id, true), "1.234.567,891");
        assert_eq!(d("0.5").show(0, 0, &id, true), "1", "menjauhi nol");
        assert_eq!(d("2.5").round(0, true).show(0, 0, &id, true), "2", "ke genap");
        assert_eq!(d("12.5").show(2, 2, &id, true), "12,50");
        assert_eq!(d("-1000").show(0, 2, &id, true), "-1.000");
        assert_eq!(d("999").show(2, 2, &id, false), "999,00");
        assert!(d("999.9").under(1000) && !d("-1000").under(1000));
    }
}
