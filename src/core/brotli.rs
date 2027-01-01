//! Membaca dan membuat data Brotli (RFC 7932), supaya kode setelan bisa dipertukarkan dengan HanzDeck versi C#.
//! Windows tidak menyediakannya untuk dipakai sendiri, jadi pembacanya lengkap dan pembuatnya secukupnya untuk teks pendek.
use super::zip::inflate;
use std::{cmp::Reverse, collections::{BinaryHeap, HashMap}};

/// Panjang yang disisipkan dan yang disalin: angka terkecil dan banyaknya bit tambahan.
const INSERT: [(usize, u32); 24] = [(0, 0), (1, 0), (2, 0), (3, 0), (4, 0), (5, 0), (6, 1), (8, 1), (10, 2), (14, 2), (18, 3), (26, 3), (34, 4), (50, 4), (66, 5), (98, 5), (130, 6), (194, 7), (322, 8), (578, 9), (1090, 10), (2114, 12), (6210, 14), (22594, 24)];
const COPY: [(usize, u32); 24] = [(2, 0), (3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0), (10, 1), (12, 1), (14, 2), (18, 2), (22, 3), (30, 3), (38, 4), (54, 4), (70, 5), (102, 5), (134, 6), (198, 7), (326, 8), (582, 9), (1094, 10), (2118, 24)];
const COUNT: [(usize, u32); 26] = [(1, 2), (5, 2), (9, 2), (13, 2), (17, 3), (25, 3), (33, 3), (41, 3), (49, 4), (65, 4), (81, 4), (97, 4), (113, 5), (145, 5), (177, 5), (209, 5), (241, 6), (305, 6), (369, 7), (497, 8), (753, 9), (1265, 10), (2289, 11), (4337, 12), (8433, 13), (16625, 24)];
/// Kelompok kode sisip dan salin untuk tiap 64 simbol perintah.
const CELLS: [(usize, usize); 11] = [(0, 0), (0, 8), (0, 0), (0, 8), (8, 0), (8, 8), (0, 16), (16, 0), (8, 16), (16, 8), (16, 16)];
/// Jarak yang dihitung dari empat jarak terakhir: yang ke berapa, dan selisihnya.
const NEAR: [(usize, isize); 16] = [(0, 0), (1, 0), (2, 0), (3, 0), (0, -1), (0, 1), (0, -2), (0, 2), (0, -3), (0, 3), (1, -1), (1, 1), (1, -2), (1, 2), (1, -3), (1, 3)];
const FIRST_RING: [usize; 4] = [4, 11, 15, 16];
const ORDER: [usize; 18] = [1, 2, 3, 4, 0, 5, 17, 6, 16, 7, 8, 9, 10, 11, 12, 13, 14, 15];

/// Daftar kata bawaan Brotli, 122.784 byte yang dimampatkan. Dibuka hanya selama dipakai.
static WORDS: &[u8] = include_bytes!("../../aset/kata-brotli.bin");
/// Banyaknya kata menurut panjangnya, sebagai pangkat dua; 0 berarti tidak ada.
const SHELF: [u32; 25] = [0, 0, 0, 0, 10, 10, 11, 11, 10, 10, 10, 10, 10, 9, 9, 8, 7, 7, 8, 7, 7, 6, 6, 5, 5];
/// Cara memakai satu kata: awalan, perubahannya, dan akhiran. 1-9 memotong akhir, 10 huruf pertama kapital, 11 semua kapital, 12-20 memotong awal.
#[rustfmt::skip]
const TURNS: [(&str, usize, &str); 121] = [
    ("", 0, ""), ("", 0, " "), (" ", 0, " "), ("", 12, ""), ("", 10, " "), ("", 0, " the "), (" ", 0, ""), ("s ", 0, " "), ("", 0, " of "), ("", 10, ""), ("", 0, " and "), ("", 13, ""), ("", 1, ""), (", ", 0, " "), ("", 0, ", "),
    (" ", 10, " "), ("", 0, " in "), ("", 0, " to "), ("e ", 0, " "), ("", 0, "\""), ("", 0, "."), ("", 0, "\">"), ("", 0, "\n"), ("", 3, ""), ("", 0, "]"), ("", 0, " for "), ("", 14, ""), ("", 2, ""), ("", 0, " a "), ("", 0, " that "),
    (" ", 10, ""), ("", 0, ". "), (".", 0, ""), (" ", 0, ", "), ("", 15, ""), ("", 0, " with "), ("", 0, "'"), ("", 0, " from "), ("", 0, " by "), ("", 16, ""), ("", 17, ""), (" the ", 0, ""), ("", 4, ""), ("", 0, ". The "), ("", 11, ""),
    ("", 0, " on "), ("", 0, " as "), ("", 0, " is "), ("", 7, ""), ("", 1, "ing "), ("", 0, "\n\t"), ("", 0, ":"), (" ", 0, ". "), ("", 0, "ed "), ("", 20, ""), ("", 18, ""), ("", 6, ""), ("", 0, "("), ("", 10, ", "), ("", 8, ""), ("", 0, " at "),
    ("", 0, "ly "), (" the ", 0, " of "), ("", 5, ""), ("", 9, ""), (" ", 10, ", "), ("", 10, "\""), (".", 0, "("), ("", 11, " "), ("", 10, "\">"), ("", 0, "=\""), (" ", 0, "."), (".com/", 0, ""), (" the ", 0, " of the "), ("", 10, "'"),
    ("", 0, ". This "), ("", 0, ","), (".", 0, " "), ("", 10, "("), ("", 10, "."), ("", 0, " not "), (" ", 0, "=\""), ("", 0, "er "), (" ", 11, " "), ("", 0, "al "), (" ", 11, ""), ("", 0, "='"), ("", 11, "\""), ("", 10, ". "), (" ", 0, "("),
    ("", 0, "ful "), (" ", 10, ". "), ("", 0, "ive "), ("", 0, "less "), ("", 11, "'"), ("", 0, "est "), (" ", 10, "."), ("", 11, "\">"), (" ", 0, "='"), ("", 10, ","), ("", 0, "ize "), ("", 11, "."), ("\u{a0}", 0, ""), (" ", 0, ","), ("", 10, "=\""),
    ("", 11, "=\""), ("", 0, "ous "), ("", 11, ", "), ("", 10, "='"), (" ", 10, ","), (" ", 11, "=\""), (" ", 11, ", "), ("", 11, ","), ("", 11, "("), ("", 11, ". "), (" ", 11, "."), ("", 11, "='"), (" ", 11, ". "), (" ", 10, "=\""), (" ", 11, "='"), (" ", 10, "='"),
];

fn words() -> Vec<u8> {
    inflate(WORDS, 200_000).unwrap_or_default()
}
/// Letak kata pertama yang sepanjang ini.
fn shelf(length: usize) -> usize {
    (4..length).map(|l| l << SHELF[l]).sum()
}
/// Kapital menurut aturan Brotli: huruf Latin dibalik, huruf lain diubah bitnya saja. Mengembalikan panjang satu hurufnya.
fn raise(w: &mut [u8]) -> usize {
    match w {
        [c, ..] if *c < 192 => {
            if c.is_ascii_lowercase() {
                *c ^= 32;
            }
            1
        }
        [c, rest @ ..] => {
            let (size, bit) = if *c < 224 { (2, 32) } else { (3, 5) };
            if let Some(b) = rest.get_mut(size - 2) {
                *b ^= bit;
            }
            size
        }
        [] => 1,
    }
}
/// Satu kata dari daftar bawaan dengan perubahannya.
fn word(words: &[u8], length: usize, id: usize) -> Option<Vec<u8>> {
    let bits = *SHELF.get(length).filter(|b| **b > 0)?;
    let (before, how, after) = TURNS.get(id >> bits)?;
    let at = shelf(length) + (id & ((1 << bits) - 1)) * length;
    let mut w = words.get(at..at + length)?.to_vec();
    match how {
        1..=9 => w.truncate(length.saturating_sub(*how)),
        10 => drop(raise(&mut w)),
        11 => {
            let mut i = 0;
            while i < w.len() {
                i += raise(&mut w[i..]);
            }
        }
        12..=20 => drop(w.drain(..(how - 11).min(length))),
        _ => {}
    }
    Some([before.as_bytes(), &w, after.as_bytes()].concat())
}

// ---------------------------------------------------------------- membaca

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}
impl Bits<'_> {
    fn peek(&self, n: u32) -> u32 {
        let whole = (0..5).fold(0u64, |w, i| w | (self.data.get(self.at / 8 + i).copied().unwrap_or(0) as u64) << (8 * i));
        ((whole >> (self.at % 8)) & ((1 << n) - 1)) as u32
    }
    fn take(&mut self, n: u32) -> Option<u32> {
        let v = self.peek(n);
        self.at += n as usize;
        (self.at <= self.data.len() * 8).then_some(v)
    }
    fn number(&mut self, n: u32) -> Option<usize> {
        self.take(n).map(|v| v as usize)
    }
    /// 1 sampai 256, ditulis sependek mungkin.
    fn many(&mut self) -> Option<usize> {
        if self.take(1)? == 0 {
            return Some(1);
        }
        let n = self.take(3)?;
        Some((1 << n) + 1 + self.number(n)?)
    }
    /// Byte utuh sesudah posisi sekarang.
    fn bytes(&mut self, n: usize) -> Option<&[u8]> {
        let from = self.at.div_ceil(8);
        self.at = (from + n) * 8;
        self.data.get(from..from + n)
    }
}

/// Kode Huffman kanonis: jumlah kode tiap panjang, dan simbolnya menurut urutan kode. Satu simbol saja tidak memakai bit.
struct Tree {
    counts: [u16; 16],
    symbols: Vec<u16>,
}
impl Tree {
    fn new(lens: &[u8]) -> Tree {
        let mut counts = [0u16; 16];
        lens.iter().for_each(|l| counts[*l as usize] += 1);
        counts[0] = 0;
        Tree { counts, symbols: (1..16u8).flat_map(|n| lens.iter().enumerate().filter(move |l| *l.1 == n).map(|l| l.0 as u16)).collect() }
    }
    fn only(symbol: usize) -> Tree {
        Tree { counts: [0; 16], symbols: vec![symbol as u16] }
    }
    fn read(&self, b: &mut Bits) -> Option<usize> {
        if let [one] = self.symbols[..] {
            return Some(one as usize);
        }
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for count in &self.counts[1..] {
            let count = *count as i32;
            code |= b.take(1)? as i32;
            if code - count < first {
                return self.symbols.get((index + code - first) as usize).map(|s| *s as usize);
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        None
    }
}
fn tree(b: &mut Bits, size: usize) -> Option<Tree> {
    let (skip, mut lens) = (b.number(2)?, vec![0u8; size]);
    if skip == 1 {
        let (n, wide) = (b.number(2)? + 1, usize::BITS - (size - 1).leading_zeros());
        let mut all = vec![];
        for _ in 0..n {
            let s = b.number(wide)?;
            if s >= size || all.contains(&s) {
                return None;
            }
            all.push(s);
        }
        let shape: &[u8] = match n {
            1 => return Some(Tree::only(all[0])),
            2 => &[1, 1],
            3 => &[1, 2, 2],
            _ if b.take(1)? == 0 => &[2, 2, 2, 2],
            _ => &[1, 2, 3, 3],
        };
        all.iter().zip(shape).for_each(|(s, l)| lens[*s] = *l);
        return Some(Tree::new(&lens));
    }
    // Panjang kodenya sendiri ditulis dengan kode Huffman kecil.
    let (mut small, mut room) = ([0u8; 18], 32i32);
    for i in &ORDER[skip..] {
        let p = b.peek(4);
        let (v, n) = match p & 3 {
            0 => (0, 2),
            1 => (4, 2),
            2 => (3, 2),
            _ if p & 4 == 0 => (2, 3),
            _ if p & 8 == 0 => (1, 4),
            _ => (5, 4),
        };
        b.take(n)?;
        small[*i] = v;
        room -= if v > 0 { 32 >> v } else { 0 };
        if room <= 0 {
            break;
        }
    }
    let used = small.iter().filter(|l| **l > 0).count();
    let small = match used {
        1 => Tree::only(small.iter().position(|l| *l > 0)?),
        _ if room == 0 => Tree::new(&small),
        _ => return None,
    };
    let (mut room, mut at, mut before, mut repeated, mut times) = (32768i32, 0, 8u8, 0u8, 0usize);
    while at < size && room > 0 {
        let c = small.read(b)? as u8;
        if c < 16 {
            (lens[at], times) = (c, 0);
            at += 1;
            if c > 0 {
                before = c;
                room -= 32768 >> c;
            }
            continue;
        }
        let (extra, value) = if c == 16 { (2, before) } else { (3, 0) };
        if value != repeated {
            (repeated, times) = (value, 0);
        }
        // Pengulangan yang beruntun melanjutkan angka sebelumnya.
        let old = times;
        times = (if times > 0 { (times - 2) << extra } else { 0 }) + b.number(extra)? + 3;
        let n = times - old;
        lens.get_mut(at..at + n)?.fill(value);
        at += n;
        room -= if value > 0 { (n as i32) << (15 - value) } else { 0 };
    }
    (room == 0).then(|| Tree::new(&lens))
}

/// Giliran jenis isi: beberapa jenis bergantian, masing-masing dengan kodenya sendiri.
struct Turn {
    kinds: usize,
    trees: Option<(Tree, Tree)>,
    now: usize,
    before: usize,
    left: usize,
}
impl Turn {
    fn read(b: &mut Bits) -> Option<Turn> {
        let kinds = b.many()?;
        let mut t = Turn { kinds, trees: None, now: 0, before: 1, left: usize::MAX };
        if kinds > 1 {
            t.trees = Some((tree(b, kinds + 2)?, tree(b, 26)?));
            t.left = t.count(b)?;
        }
        Some(t)
    }
    fn count(&self, b: &mut Bits) -> Option<usize> {
        let (least, extra) = *COUNT.get(self.trees.as_ref()?.1.read(b)?)?;
        Some(least + b.number(extra)?)
    }
    fn next(&mut self, b: &mut Bits) -> Option<usize> {
        if self.left == 0 {
            let to = match self.trees.as_ref()?.0.read(b)? {
                0 => self.before,
                1 => (self.now + 1) % self.kinds,
                c => c - 2,
            };
            (self.before, self.now) = (self.now, to);
            self.left = self.count(b)?;
        }
        self.left -= 1;
        Some(self.now)
    }
}

/// Kode mana yang dipakai untuk tiap keadaan.
fn map(b: &mut Bits, size: usize, trees: usize) -> Option<Vec<u8>> {
    let mut all = vec![0u8; size];
    if trees < 2 {
        return Some(all);
    }
    let runs = if b.take(1)? == 0 { 0 } else { b.number(4)? + 1 };
    let (t, mut at) = (tree(b, trees + runs)?, 0);
    while at < size {
        match t.read(b)? {
            0 => at += 1,
            s if s <= runs => at += (1 << s) + b.number(s as u32)?,
            s => {
                all[at] = (s - runs) as u8;
                at += 1;
            }
        }
    }
    if at > size {
        return None;
    }
    if b.take(1)? == 1 {
        let mut order: Vec<u8> = (0..=255).collect();
        for v in &mut all {
            let i = *v as usize;
            *v = order[i];
            order[..=i].rotate_right(1);
        }
    }
    Some(all)
}

/// Keadaan untuk memilih kode satu huruf, dari dua huruf sebelumnya.
fn context(mode: u32, p1: u8, p2: u8) -> usize {
    let first = |c: u8| match c {
        b'\t' | b'\n' | b'\r' => 4,
        0..32 | 127 => 0,
        b' ' => 8,
        b'"' | b'\'' => 16,
        b'%' => 20,
        b'(' | b'<' | b'[' | b'{' => 24,
        b')' | b'>' | b']' | b'}' => 28,
        b',' | b':' | b';' => 32,
        b'.' => 36,
        b'=' => 40,
        b'0'..=b'9' => 44,
        b'A' | b'E' | b'I' | b'O' | b'U' => 48,
        b'A'..=b'Z' => 52,
        b'a' | b'e' | b'i' | b'o' | b'u' => 56,
        b'a'..=b'z' => 60,
        ..128 => 12,
        128..192 => c & 1,
        _ => 2 | c & 1,
    };
    let second = |c: u8| match c {
        0..=32 | 127..224 => 0,
        b'a'..=b'z' => 3,
        b'0'..=b'9' | b'A'..=b'Z' | 224.. => 2,
        _ => 1,
    };
    let sign = |c: u8| match c {
        0 => 0,
        1..16 => 1,
        16..64 => 2,
        64..128 => 3,
        128..192 => 4,
        192..240 => 5,
        240..255 => 6,
        255 => 7,
    };
    (match mode {
        0 => p1 & 63,
        1 => p1 >> 2,
        2 => first(p1) | second(p2),
        _ => sign(p1) << 3 | sign(p2),
    }) as usize
}

/// Membuka data Brotli. `most` membatasi besarnya, supaya data jahat tidak menghabiskan memori.
pub fn unpack(data: &[u8], most: usize) -> Option<Vec<u8>> {
    let (mut b, words) = (Bits { data, at: 0 }, words());
    let window = if b.take(1)? == 0 {
        16
    } else {
        match b.take(3)? {
            0 => match b.take(3)? {
                0 => 17,
                1 => return None,
                n => 8 + n,
            },
            n => 17 + n,
        }
    };
    let (mut out, mut ring) = (vec![], FIRST_RING);
    loop {
        let last = b.take(1)? == 1;
        if last && b.take(1)? == 1 {
            return Some(out);
        }
        let nibbles = b.take(2)?;
        if nibbles == 3 {
            // Catatan untuk pembaca lain, dilewati.
            if b.take(1)? == 1 {
                return None;
            }
            let wide = b.take(2)? * 8;
            let skip = if wide == 0 { 0 } else { b.number(wide)? + 1 };
            b.bytes(skip)?;
            if last {
                return Some(out);
            }
            continue;
        }
        let end = out.len() + b.number(16 + 4 * nibbles)? + 1;
        if end > most {
            return None;
        }
        if !last && b.take(1)? == 1 {
            out.extend_from_slice(b.bytes(end - out.len())?);
            continue;
        }
        block(&mut b, &words, (1 << window) - 16, &mut out, end, &mut ring)?;
        if last {
            return Some(out);
        }
    }
}
fn block(b: &mut Bits, words: &[u8], window: usize, out: &mut Vec<u8>, end: usize, ring: &mut [usize; 4]) -> Option<()> {
    let (mut letter, mut order, mut far) = (Turn::read(b)?, Turn::read(b)?, Turn::read(b)?);
    let post = b.take(2)?;
    let direct = b.number(4)? << post;
    let modes = (0..letter.kinds).map(|_| b.take(2)).collect::<Option<Vec<_>>>()?;
    let letter_trees = b.many()?;
    let letter_map = map(b, 64 * letter.kinds, letter_trees)?;
    let far_trees = b.many()?;
    let far_map = map(b, 4 * far.kinds, far_trees)?;
    let mut trees = |n: usize, size: usize| (0..n).map(|_| tree(b, size)).collect::<Option<Vec<_>>>();
    let (letters, orders, fars) = (trees(letter_trees, 256)?, trees(order.kinds, 704)?, trees(far_trees, 16 + direct + (48 << post))?);
    while out.len() < end {
        let now = order.next(b)?;
        let s = orders[now].read(b)?;
        let cell = CELLS[s >> 6];
        let ((insert, a), (copy, c)) = (INSERT[cell.0 + (s >> 3 & 7)], COPY[cell.1 + (s & 7)]);
        let insert = insert + b.number(a)?;
        let copy = copy + b.number(c)?;
        if insert > end - out.len() {
            return None;
        }
        for _ in 0..insert {
            let now = letter.next(b)?;
            let before = |n: usize| out.len().checked_sub(n).map_or(0, |i| out[i]);
            let t = letter_map[64 * now + context(modes[now], before(1), before(2))];
            let c = letters.get(t as usize)?.read(b)?;
            out.push(c as u8);
        }
        if out.len() >= end {
            break;
        }
        let code = if s < 128 {
            0
        } else {
            let now = far.next(b)?;
            fars.get(far_map[4 * now + copy.min(5) - 2] as usize)?.read(b)?
        };
        let back = match code {
            0..16 => ring[NEAR[code].0].checked_add_signed(NEAR[code].1).filter(|d| *d > 0)?,
            _ if code - 16 < direct => code - 15,
            _ => {
                let x = code - 16 - direct;
                let (high, low) = (x >> post, x & ((1 << post) - 1));
                let n = 1 + (high >> 1) as u32;
                ((((2 + (high & 1)) << n) - 4 + b.number(n)?) << post) + low + direct + 1
            }
        };
        let room = out.len().min(window);
        if back > room {
            out.extend(word(words, copy, back - room - 1)?);
        } else {
            if code != 0 {
                *ring = [back, ring[0], ring[1], ring[2]];
            }
            if copy > end - out.len() {
                return None;
            }
            for _ in 0..copy {
                out.push(out[out.len() - back]);
            }
        }
    }
    (out.len() == end).then_some(())
}

// ---------------------------------------------------------------- membuat

#[derive(Default)]
struct Out {
    data: Vec<u8>,
    n: u32,
}
impl Out {
    fn put(&mut self, v: usize, n: u32) {
        for i in 0..n {
            if self.n.is_multiple_of(8) {
                self.data.push(0);
            }
            if let Some(last) = self.data.last_mut() {
                *last |= ((v >> i & 1) as u8) << (self.n % 8);
            }
            self.n += 1;
        }
    }
    fn code(&mut self, codes: &[(usize, u32)], s: usize) {
        self.put(codes[s].0, codes[s].1);
    }
}

/// Panjang kode Huffman yang paling panjang `most` bit.
fn lengths(counts: &[u32], most: u8) -> Vec<u8> {
    let mut least = 1;
    loop {
        // Simpul dalam dibuat sesudah daunnya, jadi kedalamannya dihitung dari belakang.
        let mut heap: BinaryHeap<_> = counts.iter().enumerate().filter(|c| *c.1 > 0).map(|(i, c)| Reverse(((*c).max(least), i))).collect();
        let (mut parent, mut next) = (vec![0usize; counts.len() * 2], counts.len());
        while heap.len() > 1 {
            if let (Some(Reverse(a)), Some(Reverse(b))) = (heap.pop(), heap.pop()) {
                (parent[a.1], parent[b.1]) = (next, next);
                heap.push(Reverse((a.0 + b.0, next)));
                next += 1;
            }
        }
        let mut depth = vec![0u8; next.max(1)];
        for i in (counts.len()..next.saturating_sub(1)).rev() {
            depth[i] = depth[parent[i]] + 1;
        }
        let lens: Vec<u8> = counts.iter().enumerate().map(|(i, c)| if *c > 0 && next > counts.len() { depth[parent[i]] + 1 } else { 0 }).collect();
        if lens.iter().all(|l| *l <= most) {
            return lens;
        }
        least *= 2;
    }
}
/// Kode tiap simbol, sudah dibalik supaya bit pertamanya ditulis lebih dulu.
fn codes(lens: &[u8]) -> Vec<(usize, u32)> {
    let (mut next, mut all) = (0usize, vec![(0, 0); lens.len()]);
    for n in 1..16u8 {
        for s in (0..lens.len()).filter(|s| lens[*s] == n) {
            all[s] = (next.reverse_bits() >> (usize::BITS - n as u32), n as u32);
            next += 1;
        }
        next <<= 1;
    }
    all
}
/// Menulis kodenya, lalu mengembalikannya untuk dipakai.
fn put_tree(o: &mut Out, counts: &[u32], size: usize) -> Vec<(usize, u32)> {
    let lens = lengths(counts, 15);
    let mut used: Vec<usize> = (0..lens.len()).filter(|s| counts[*s] > 0).collect();
    if used.len() <= 4 {
        let wide = usize::BITS - (size - 1).leading_zeros();
        used.sort_by_key(|s| lens[*s]);
        if used.is_empty() {
            used.push(0);
        }
        o.put(1, 2);
        o.put(used.len() - 1, 2);
        used.iter().for_each(|s| o.put(*s, wide));
        if used.len() == 4 {
            o.put(usize::from(lens[used[0]] == 1), 1);
        }
        return codes(&lens);
    }
    // Panjang yang berulang diringkas bila memang lebih pendek.
    let end = used.last().map_or(0, |l| l + 1);
    let short = [true, false].map(|repeat| {
        let mut tokens: Vec<(usize, usize, u32)> = vec![];
        let (mut i, mut before) = (0, 8);
        while i < end {
            let (v, run) = (lens[i], lens[i..end].iter().take_while(|l| **l == lens[i]).count());
            let (code, extra, lead) = if v == 0 { (17, 3, 0) } else { (16, 2, usize::from(v != before)) };
            let more = run - lead;
            (0..lead).for_each(|_| tokens.push((v as usize, 0, 0)));
            if more < 3 || v > 0 && !repeat {
                (0..more).for_each(|_| tokens.push((v as usize, 0, 0)));
            } else {
                let (mut digits, mut n) = (vec![], more - 3);
                loop {
                    digits.push((code, n & ((1 << extra) - 1), extra));
                    n >>= extra;
                    if n == 0 {
                        break;
                    }
                    n -= 1;
                }
                tokens.extend(digits.into_iter().rev());
            }
            i += run;
            before = if v > 0 { v } else { before };
        }
        let mut o = Out::default();
        put_lengths(&mut o, &tokens);
        o
    });
    let [a, b] = short;
    let best = if a.n <= b.n { a } else { b };
    (0..best.n).for_each(|i| o.put((best.data[i as usize / 8] >> (i % 8) & 1) as usize, 1));
    codes(&lens)
}
fn put_lengths(o: &mut Out, tokens: &[(usize, usize, u32)]) {
    let mut counts = [0u32; 18];
    tokens.iter().for_each(|t| counts[t.0] += 1);
    let lens = lengths(&counts, 5);
    let one = counts.iter().filter(|c| **c > 0).count() == 1;
    let shown: Vec<usize> = ORDER.iter().map(|i| if one { usize::from(counts[*i] > 0) * 3 } else { lens[*i] as usize }).collect();
    let skip = match shown.iter().take_while(|l| **l == 0).count() {
        0 | 1 => 0,
        2 => 2,
        _ => 3,
    };
    o.put(skip, 2);
    let end = if one { 18 } else { shown.iter().rposition(|l| *l > 0).map_or(0, |i| i + 1) };
    for l in &shown[skip..end.max(skip)] {
        let (v, n) = [(0, 2), (7, 4), (3, 3), (2, 2), (1, 2), (15, 4)][*l];
        o.put(v, n);
    }
    let codes = codes(&lens);
    for (c, extra, n) in tokens {
        o.code(&codes, *c);
        o.put(*extra, *n);
    }
}

/// Satu langkah: huruf yang ditulis apa adanya, lalu salinan dari yang sudah ditulis atau dari daftar kata.
#[derive(Clone, Copy, Default)]
struct Step {
    /// Letak huruf pertama yang ditulis apa adanya, dan letak salinannya mulai.
    from: usize,
    at: usize,
    /// Panjang yang dihasilkan, dan panjang yang ditulis sebagai kodenya.
    long: usize,
    copy: usize,
    /// Simbol jaraknya; `None` bila sama dengan jarak terakhir dan muat di simbol perintahnya.
    far: Option<usize>,
    /// Bit tambahan jaraknya: nilai dan banyaknya.
    extra: (usize, u32),
}
fn code_of(table: &[(usize, u32); 24], v: usize) -> usize {
    table.partition_point(|t| t.0 <= v) - 1
}
impl Step {
    /// Simbol perintahnya, lalu bit tambahan panjang sisipan dan salinannya.
    fn order(&self) -> (usize, [(usize, u32); 2]) {
        let insert = self.at - self.from;
        let (i, c) = (code_of(&INSERT, insert), code_of(&COPY, self.copy));
        let cell = if self.far.is_none() { c / 8 } else { [[2, 3, 6], [4, 5, 8], [7, 9, 10]][i / 8][c / 8] };
        (cell * 64 + (i % 8) * 8 + c % 8, [(insert - INSERT[i].0, INSERT[i].1), (self.copy - COPY[c].0, COPY[c].1)])
    }
}
/// Simbol dan bit tambahan untuk jarak ini.
fn far_code(back: usize) -> (usize, (usize, u32)) {
    let x = back + 3;
    let n = x.ilog2() - 1;
    (14 + 2 * n as usize + (x >> n & 1), (x & ((1 << n) - 1), n))
}

/// Salinan yang mungkin dari satu letak: panjang hasilnya, panjang kodenya, dan jaraknya.
struct Found {
    long: usize,
    copy: usize,
    back: usize,
}
const WINDOW: usize = (1 << 16) - 16;

fn same(data: &[u8], at: usize, back: usize) -> usize {
    data[at..].iter().zip(&data[at - back..]).take_while(|(a, b)| a == b).count()
}
/// Semua salinan yang layak dipertimbangkan, menurut letaknya.
fn candidates(data: &[u8], words: &[u8]) -> Vec<Vec<Found>> {
    let mut list: HashMap<&[u8], usize> = HashMap::new();
    for l in 4..25 {
        for (i, w) in words[shelf(l)..shelf(l) + (l << SHELF[l])].chunks_exact(l).enumerate() {
            list.entry(w).or_insert(i);
        }
    }
    // Kata yang cocok di tiap letak: apa adanya, berawalan kapital, dan semuanya kapital.
    let low: Vec<u8> = data.to_ascii_lowercase();
    let seen: Vec<[Vec<(usize, usize)>; 3]> = (0..data.len())
        .map(|i| {
            let find = |change: &dyn Fn(&[u8]) -> Option<Vec<u8>>| (4..25).filter_map(|l| Some((l, *list.get(&change(data.get(i..i + l)?)?[..])?))).collect();
            [
                find(&|w| Some(w.to_vec())),
                if data[i].is_ascii_uppercase() { find(&|w| Some([&low[i..i + 1], &w[1..]].concat())) } else { vec![] },
                if data[i].is_ascii_uppercase() { find(&|w| (w.is_ascii() && !w.iter().any(u8::is_ascii_lowercase)).then(|| w.to_ascii_lowercase())) } else { vec![] },
            ]
        })
        .collect();
    let mut last: HashMap<&[u8], Vec<usize>> = HashMap::new();
    let mut all = vec![];
    for i in 0..data.len() {
        let mut here: Vec<Found> = vec![];
        if let Some(key) = data.get(i..i + 4) {
            let (mut most, before) = (3, last.entry(key).or_default());
            for from in before.iter().rev().take_while(|p| i - **p <= WINDOW).take(96) {
                let long = same(data, i, i - from);
                here.extend((most + 1..=long).filter(|l| *l < 48 || *l == long || COPY.iter().any(|c| c.0 == *l)).map(|long| Found { long, copy: long, back: i - from }));
                most = most.max(long);
            }
            before.push(i);
        }
        for (t, (before, how, after)) in TURNS.iter().enumerate() {
            let (kind, at) = (match how { 0 => 0, 10 => 1, 11 => 2, _ => continue }, i + before.len());
            if data[i..].starts_with(before.as_bytes()) && at < data.len() {
                for (l, word) in &seen[at][kind] {
                    if data[at + l..].starts_with(after.as_bytes()) {
                        here.push(Found { long: before.len() + l + after.len(), copy: *l, back: i.min(WINDOW) + 1 + (word | t << SHELF[*l]) });
                    }
                }
            }
        }
        all.push(here);
    }
    all
}

/// Biaya tiap simbol dalam bit, menurut kode yang terakhir dipakai.
struct Price {
    letters: Vec<f32>,
    orders: Vec<f32>,
    fars: Vec<f32>,
}
impl Price {
    fn of(counts: &[u32], unseen: f32) -> Vec<f32> {
        let total = counts.iter().sum::<u32>().max(1) as f32;
        counts.iter().map(|c| if *c == 0 { total.log2() + unseen } else { (total / *c as f32).log2() }).collect()
    }
}

/// Urutan langkah yang paling murah untuk biaya ini.
fn plan(data: &[u8], found: &[Vec<Found>], p: &Price) -> Vec<Step> {
    let n = data.len();
    let mut sum = vec![0f32; n + 1];
    (0..n).for_each(|i| sum[i + 1] = sum[i] + p.letters[data[i] as usize]);
    let mut nodes: Vec<(f32, Step, [usize; 4])> = vec![(f32::MAX, Step::default(), FIRST_RING); n + 1];
    nodes[0].0 = 0.0;
    let mut starts: Vec<usize> = vec![];
    let price = |s: &Step| {
        let (order, extra) = s.order();
        p.orders[order] + (extra[0].1 + extra[1].1 + s.extra.1) as f32 + s.far.map_or(0.0, |f| p.fars[f])
    };
    for i in 0..n {
        if nodes[i].0 < f32::MAX {
            starts.push(i);
            starts.sort_by(|a, b| (nodes[*a].0 - sum[*a]).total_cmp(&(nodes[*b].0 - sum[*b])));
            starts.truncate(5);
        }
        for (rank, from) in starts.clone().into_iter().enumerate() {
            let (base, ring) = (nodes[from].0 + sum[i] - sum[from], nodes[from].2);
            let mut offer = |long: usize, copy: usize, far: Option<usize>, extra: (usize, u32), ring: [usize; 4]| {
                let s = Step { from, at: i, long, copy, far, extra };
                let cost = base + price(&s);
                if cost < nodes[i + long].0 {
                    nodes[i + long] = (cost, s, ring);
                }
            };
            for (code, (which, add)) in NEAR.iter().enumerate() {
                let Some(back) = ring[*which].checked_add_signed(*add).filter(|b| (1..=i.min(WINDOW)).contains(b)) else { continue };
                let most = same(data, i, back);
                for long in (2..=most).filter(|l| *l < 48 || *l == most || COPY.iter().any(|c| c.0 == *l)) {
                    let next = if code == 0 { ring } else { [back, ring[0], ring[1], ring[2]] };
                    if code == 0 && code_of(&INSERT, i - from) < 8 && code_of(&COPY, long) < 16 {
                        offer(long, long, None, (0, 0), next);
                    }
                    offer(long, long, Some(code), (0, 0), next);
                }
            }
            if rank < 3 {
                for f in &found[i] {
                    let (code, extra) = far_code(f.back);
                    offer(f.long, f.copy, Some(code), extra, if f.back <= i.min(WINDOW) { [f.back, ring[0], ring[1], ring[2]] } else { ring });
                }
            }
        }
    }
    // Sisanya ditulis apa adanya; panjang salinan pada langkah terakhir itu tidak pernah dibaca.
    let tail = |from: usize| Step { from, at: n, long: 0, copy: 4, far: Some(16), extra: (0, 0) };
    let cost = |from: usize| nodes[from].0 + sum[n] - sum[from] + if from < n { p.orders[tail(from).order().0] + INSERT[code_of(&INSERT, n - from)].1 as f32 } else { 0.0 };
    let mut at = (0..=n).filter(|i| nodes[*i].0 < f32::MAX).min_by(|a, b| cost(*a).total_cmp(&cost(*b))).unwrap_or(0);
    let mut steps = if at < n { vec![tail(at)] } else { vec![] };
    while at > 0 {
        steps.push(nodes[at].1);
        at = nodes[at].1.from;
    }
    steps.reverse();
    steps
}
fn count(data: &[u8], steps: &[Step]) -> [Vec<u32>; 3] {
    let mut c = [vec![0u32; 256], vec![0u32; 704], vec![0u32; 64]];
    for s in steps {
        data[s.from..s.at].iter().for_each(|l| c[0][*l as usize] += 1);
        c[1][s.order().0] += 1;
        if let Some(f) = s.far.filter(|_| s.long > 0) {
            c[2][f] += 1;
        }
    }
    c
}
fn write(data: &[u8], steps: &[Step], counts: &[Vec<u32>; 3]) -> Out {
    let (mut o, last) = (Out::default(), data.len() - 1);
    let nibbles = (4..6).find(|n| last >> (4 * n) == 0).unwrap_or(6);
    o.put(0b10, 1 + 1 + 1); // jendela 64 KB, potongan terakhir, tidak kosong
    o.put(nibbles - 4, 2);
    o.put(last, 4 * nibbles as u32);
    o.put(0, 3 + 2 + 4 + 2 + 1 + 1); // satu jenis isi, jarak tanpa pengaturan khusus, satu kode untuk setiap keperluan
    let [letters, orders, fars] = [(&counts[0], 256), (&counts[1], 704), (&counts[2], 64)].map(|(c, size)| put_tree(&mut o, c, size));
    for s in steps {
        let (order, extra) = s.order();
        o.code(&orders, order);
        extra.iter().for_each(|e| o.put(e.0, e.1));
        data[s.from..s.at].iter().for_each(|l| o.code(&letters, *l as usize));
        if let Some(f) = s.far.filter(|_| s.long > 0) {
            o.code(&fars, f);
            o.put(s.extra.0, s.extra.1);
        }
    }
    o
}

/// Memampatkan teks pendek sekecil mungkin; `data` tidak boleh kosong dan paling besar 16 MB.
pub fn pack(data: &[u8]) -> Vec<u8> {
    let (words, mut counts) = (words(), [vec![0u32; 256], vec![1u32; 704], vec![1u32; 64]]);
    let found = candidates(data, &words);
    data.iter().for_each(|c| counts[0][*c as usize] += 1);
    let (mut best, mut round, mut last): (Option<Out>, _, _) = (None, 0, 0);
    // Biayanya baru diketahui setelah kodenya ada, jadi diulang dengan biaya dari hasil sebelumnya selama masih memendek.
    while round < 12 && round - last < 4 {
        let unseen = if round % 2 == 0 { 2.0 } else { 4.0 };
        let price = Price { letters: Price::of(&counts[0], unseen), orders: Price::of(&counts[1], unseen), fars: Price::of(&counts[2], unseen) };
        let steps = plan(data, &found, &price);
        counts = count(data, &steps);
        let made = write(data, &steps, &counts);
        if best.as_ref().is_none_or(|b| made.n < b.n) {
            (best, last) = (Some(made), round);
        }
        round += 1;
    }
    best.map(|b| b.data).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bolak_balik() {
        for text in ["{}", "a", "ab", "aaaaaaaaaaaaaaaaaaaaaaaa", r##"{"DockOn":true,"Accent":"#0A84FF","Pages":["Home","Timer"]}"##, "\u{1F600} teks é dengan huruf lain: Привет, مرحبا, 你好"] {
            assert_eq!(unpack(&pack(text.as_bytes()), 1000).as_deref(), Some(text.as_bytes()), "{text}");
        }
    }
}
