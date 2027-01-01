//! Membaca arsip zip, untuk dokumen Word dan paket pembaruan.

/// Membuka data deflate. `most` membatasi besarnya, supaya arsip jahat tidak menghabiskan memori.
pub fn inflate(data: &[u8], most: usize) -> Option<Vec<u8>> {
    let mut b = Bits { data, at: 0, hold: 0, n: 0 };
    let mut out = Vec::new();
    loop {
        let last = b.take(1)?;
        match b.take(2)? {
            0 => {
                (b.hold, b.n) = (0, 0);
                let len = u16::from_le_bytes([*data.get(b.at)?, *data.get(b.at + 1)?]) as usize;
                out.extend_from_slice(data.get(b.at + 4..b.at + 4 + len)?);
                b.at += 4 + len;
            }
            1 => {
                let lens: Vec<u8> = (0..288).map(|i| match i { 0..144 => 8, 144..256 => 9, 256..280 => 7, _ => 8 }).collect();
                block(&mut b, &mut out, &Tree::new(&lens), &Tree::new(&[5; 30]), most)?;
            }
            2 => {
                let (lit, dist, count) = (b.take(5)? as usize + 257, b.take(5)? as usize + 1, b.take(4)? as usize + 4);
                let mut lens = [0u8; 19];
                for i in &[16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15][..count] {
                    lens[*i as usize] = b.take(3)? as u8;
                }
                let (tree, mut all) = (Tree::new(&lens), vec![]);
                while all.len() < lit + dist {
                    let (v, n) = match tree.read(&mut b)? {
                        16 => (*all.last()?, 3 + b.take(2)?),
                        17 => (0, 3 + b.take(3)?),
                        18 => (0, 11 + b.take(7)?),
                        s => (s as u8, 1),
                    };
                    all.extend(std::iter::repeat_n(v, n as usize));
                }
                block(&mut b, &mut out, &Tree::new(&all[..lit]), &Tree::new(&all[lit..]), most)?;
            }
            _ => return None,
        }
        if out.len() > most {
            return None;
        }
        if last == 1 {
            return Some(out);
        }
    }
}

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    hold: u32,
    n: u32,
}
impl Bits<'_> {
    fn take(&mut self, n: u32) -> Option<u32> {
        while self.n < n {
            self.hold |= (*self.data.get(self.at)? as u32) << self.n;
            self.at += 1;
            self.n += 8;
        }
        let v = self.hold & ((1 << n) - 1);
        self.hold >>= n;
        self.n -= n;
        Some(v)
    }
}

/// Kode Huffman kanonis: jumlah kode tiap panjang, dan simbolnya menurut urutan kode.
struct Tree {
    counts: [u16; 16],
    symbols: Vec<u16>,
}
impl Tree {
    fn new(lens: &[u8]) -> Tree {
        let mut counts = [0u16; 16];
        for l in lens {
            counts[*l as usize & 15] += 1;
        }
        counts[0] = 0;
        let symbols = (1..16u8).flat_map(|n| lens.iter().enumerate().filter(move |l| *l.1 == n).map(|l| l.0 as u16)).collect();
        Tree { counts, symbols }
    }
    fn read(&self, b: &mut Bits) -> Option<u16> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for n in 1..16 {
            code |= b.take(1)? as i32;
            let count = self.counts[n] as i32;
            if code - count < first {
                return self.symbols.get((index + code - first) as usize).copied();
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        None
    }
}

fn block(b: &mut Bits, out: &mut Vec<u8>, lit: &Tree, dist: &Tree, most: usize) -> Option<()> {
    const LEN: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
    const LEN_BITS: [u32; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
    const DIST: [u16; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
    loop {
        match lit.read(b)? as usize {
            s @ 0..256 => out.push(s as u8),
            256 => return Some(()),
            s => {
                let len = *LEN.get(s - 257)? as usize + b.take(LEN_BITS[s - 257])? as usize;
                let d = dist.read(b)? as usize;
                let back = *DIST.get(d)? as usize + b.take(if d < 4 { 0 } else { d as u32 / 2 - 1 })? as usize;
                let from = out.len().checked_sub(back)?;
                for i in 0..len {
                    out.push(out[from + i]);
                }
            }
        }
        if out.len() > most {
            return None;
        }
    }
}

/// Satu berkas di dalam arsip.
pub struct Entry<'a> {
    pub name: String,
    method: u16,
    size: usize,
    data: &'a [u8],
}
impl Entry<'_> {
    pub fn read(&self, most: usize) -> Option<Vec<u8>> {
        match self.method {
            0 => Some(self.data.to_vec()),
            8 if self.size <= most => inflate(self.data, most),
            _ => None,
        }
    }
}

pub fn entries(zip: &[u8]) -> Option<Vec<Entry<'_>>> {
    let n16 = |at: usize| Some(u16::from_le_bytes(zip.get(at..at + 2)?.try_into().ok()?) as usize);
    let n32 = |at: usize| Some(u32::from_le_bytes(zip.get(at..at + 4)?.try_into().ok()?) as usize);
    let end = (0..=zip.len().checked_sub(22)?).rev().take(66_000).find(|i| zip[*i..].starts_with(b"PK\x05\x06"))?;
    let (count, mut at) = (n16(end + 10)?, n32(end + 16)?);
    let mut out = vec![];
    for _ in 0..count {
        if !zip.get(at..)?.starts_with(b"PK\x01\x02") {
            return None;
        }
        let (packed, name, extra, note, local) = (n32(at + 20)?, n16(at + 28)?, n16(at + 30)?, n16(at + 32)?, n32(at + 42)?);
        let start = local + 30 + n16(local + 26)? + n16(local + 28)?;
        out.push(Entry { name: String::from_utf8_lossy(zip.get(at + 46..at + 46 + name)?).replace('\\', "/"), method: n16(at + 10)? as u16, size: n32(at + 24)?, data: zip.get(start..start + packed)? });
        at += 46 + name + extra + note;
    }
    Some(out)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Arsip kecil tanpa pemampatan, untuk tes lain juga.
    pub fn plain(files: &[(&str, &[u8])]) -> Vec<u8> {
        let (mut out, mut list) = (vec![], vec![]);
        for (name, data) in files {
            let at = out.len() as u32;
            let sizes = [(data.len() as u32).to_le_bytes(), (data.len() as u32).to_le_bytes()].concat();
            let names = [(name.len() as u16).to_le_bytes(), [0, 0]].concat();
            out.extend([b"PK\x03\x04".as_slice(), &[0; 14], &sizes, &names, name.as_bytes(), data].concat());
            list.extend([b"PK\x01\x02".as_slice(), &[0; 16], &sizes, &names, &[0; 10], &at.to_le_bytes(), name.as_bytes()].concat());
        }
        let n = (files.len() as u16).to_le_bytes();
        let (at, size) = ((out.len() as u32).to_le_bytes(), (list.len() as u32).to_le_bytes());
        out.extend(list);
        out.extend([b"PK\x05\x06".as_slice(), &[0; 4], &n, &n, &size, &at, &[0, 0]].concat());
        out
    }

    #[test]
    fn deflate_tetap_dan_dinamis() {
        // Hasil zlib untuk teks berulang (kode tetap) dan teks panjang (kode dinamis).
        assert_eq!(inflate(&[0xCB, 0x48, 0xCD, 0xC9, 0xC9, 0x57, 0xC8, 0x40, 0x27, 0x01], 100).unwrap(), b"hello hello hello hello");
        assert!(inflate(&[0xCB, 0x48, 0xCD, 0xC9, 0xC9, 0x57, 0xC8, 0x40, 0x27, 0x01], 10).is_none(), "dibatasi");
        assert!(inflate(&[7, 1, 2, 3], 100).is_none());
        let hex = "dd8b410e83201444aff20fd07807a20b5dc842161aa28bc17e2d052c2249af5fbc46579399f746e27278514c9f1033277a5a8315943922974206df821d02273ce88d3205e45bc88814f8c09dbe580719bb22a122d12eb2d7b53f07113b336a37a9596c7b038d66dfc4ac26a747d345319cbed6bd5cdaff7b9062cf176cf503";
        let data: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap()).collect();
        let text = inflate(&data, 1000).unwrap();
        assert!(text.starts_with(b"Naskah prompter dibaca tepat") && text.ends_with(b" Selesai."));
        assert_eq!((text.len(), text.iter().map(|b| *b as u32).sum::<u32>()), (353, 31236));
    }

    #[test]
    fn isi_arsip() {
        let z = plain(&[("a.txt", b"satu"), ("b/c.txt", b"dua")]);
        let e = entries(&z).unwrap();
        assert_eq!(e.iter().map(|e| (e.name.as_str(), e.read(99).unwrap())).collect::<Vec<_>>(), [("a.txt", b"satu".to_vec()), ("b/c.txt", b"dua".to_vec())]);
        assert!(entries(b"bukan arsip sama sekali, sungguh").is_none());
    }
}
