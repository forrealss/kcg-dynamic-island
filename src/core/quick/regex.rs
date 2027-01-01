//! Mesin pola kecil untuk membaca kalimat: bagian dari regex .NET yang dipakai aturan bahasanya, tanpa membedakan huruf besar.
//! Teksnya deretan huruf, jadi letaknya bisa dipakai langsung untuk memotong.
use std::rc::Rc;

const NONE: u32 = u32::MAX;
/// Langkah paling banyak untuk satu pencarian, supaya pola yang buruk tidak pernah menahan aplikasinya.
const MOST: usize = 20_000_000;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Class {
    Space,
    Word,
    Digit,
    Letter,
    Number,
    Currency,
}

fn word(c: char) -> bool {
    c.is_alphabetic() || c.is_ascii_digit() || c == '_' || matches!(c, '\u{300}'..='\u{36F}' | '\u{200C}' | '\u{200D}')
}

impl Class {
    fn has(self, c: char) -> bool {
        match self {
            Class::Space => c.is_whitespace(),
            Class::Word => word(c),
            Class::Digit => c.is_ascii_digit(),
            Class::Letter => c.is_alphabetic(),
            Class::Number => c.is_numeric(),
            Class::Currency => matches!(c, '$' | '¢'..='¥' | '\u{58F}' | '\u{60B}' | '\u{9F2}' | '\u{9F3}' | '\u{E3F}' | '\u{20A0}'..='\u{20CF}' | '\u{FDFC}' | '\u{FE69}' | '\u{FF04}' | '\u{FFE0}' | '\u{FFE1}' | '\u{FFE5}' | '\u{FFE6}'),
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
enum Item {
    Range(char, char),
    Class(Class, bool),
}

#[derive(Clone, PartialEq, Debug, Default)]
struct Set {
    not: bool,
    items: Vec<Item>,
}

impl Set {
    fn has(&self, c: char) -> bool {
        let low = fold(c);
        self.not
            != self.items.iter().any(|i| match i {
                Item::Range(a, b) => (*a..=*b).contains(&low),
                Item::Class(k, not) => k.has(c) != *not,
            })
    }
}

/// Huruf kecilnya, bila bentuknya tetap satu huruf.
fn fold(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    let mut all = c.to_lowercase();
    match (all.next(), all.next()) {
        (Some(l), None) => l,
        _ => c,
    }
}

enum Node {
    Empty,
    Char(char),
    Any,
    Set(Set),
    Ref(u16),
    Begin,
    End,
    /// \G: tepat di tempat pencarian dimulai.
    Last,
    /// \b dan \B.
    Edge(bool),
    Seq(Vec<Node>),
    Alt(Vec<Node>),
    Repeat { node: Box<Node>, min: u32, max: u32, lazy: bool },
    Group(u16, Box<Node>),
    Look { ahead: bool, not: bool, node: Box<Node> },
    If(u16, Box<Node>, Box<Node>),
}

impl Node {
    /// Panjang paling pendek dan paling panjang.
    fn size(&self) -> (u32, u32) {
        match self {
            Node::Char(_) | Node::Any | Node::Set(_) => (1, 1),
            Node::Ref(_) => (0, NONE),
            Node::Seq(all) => all.iter().map(Node::size).fold((0, 0), |a, b| (a.0 + b.0, a.1.saturating_add(b.1))),
            Node::Alt(all) => all.iter().map(Node::size).fold((NONE, 0), |a, b| (a.0.min(b.0), a.1.max(b.1))),
            Node::Repeat { node, min, max, .. } => {
                let (a, b) = node.size();
                (a * min, if *max == NONE && b > 0 { NONE } else { b.saturating_mul(*max) })
            }
            Node::Group(_, n) => n.size(),
            Node::If(_, a, b) => (a.size().0.min(b.size().0), a.size().1.max(b.size().1)),
            _ => (0, 0),
        }
    }
    /// Huruf yang pasti mengawalinya, untuk melewati pilihan yang tidak mungkin cocok.
    fn first(&self) -> Option<char> {
        match self {
            Node::Char(c) => Some(*c),
            Node::Group(_, n) => n.first(),
            Node::Repeat { node, min, .. } if *min > 0 => node.first(),
            Node::Seq(all) => all.iter().find(|n| !matches!(n, Node::Look { .. } | Node::Begin | Node::End | Node::Last | Node::Edge(_) | Node::Empty)).and_then(Node::first),
            _ => None,
        }
    }
}

struct Parser<'a> {
    text: Vec<char>,
    at: usize,
    names: &'a mut Vec<String>,
}

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.text.get(self.at).copied()
    }
    fn take(&mut self, s: &str) -> bool {
        let n = s.chars().count();
        let same = self.text.get(self.at..self.at + n).is_some_and(|t| t.iter().copied().eq(s.chars()));
        self.at += if same { n } else { 0 };
        same
    }
    fn name(&mut self, end: char) -> u16 {
        let from = self.at;
        while self.peek().is_some_and(|c| c != end) {
            self.at += 1;
        }
        let name: String = self.text[from..self.at].iter().collect();
        self.at += 1;
        let at = self.names.iter().position(|n| *n == name).unwrap_or_else(|| {
            self.names.push(name);
            self.names.len() - 1
        });
        at as u16
    }
    fn alternatives(&mut self) -> Node {
        let mut all = vec![self.sequence()];
        while self.take("|") {
            all.push(self.sequence());
        }
        if all.len() == 1 { all.remove(0) } else { Node::Alt(all) }
    }
    fn sequence(&mut self) -> Node {
        let mut all = vec![];
        while let Some(c) = self.peek().filter(|c| !matches!(c, '|' | ')')) {
            self.at += 1;
            let node = self.atom(c);
            all.push(self.repeated(node));
        }
        match all.len() {
            0 => Node::Empty,
            1 => all.remove(0),
            _ => Node::Seq(all),
        }
    }
    fn repeated(&mut self, mut node: Node) -> Node {
        loop {
            let (min, max) = match self.peek() {
                Some('*') => (0, NONE),
                Some('+') => (1, NONE),
                Some('?') => (0, 1),
                Some('{') => match self.bounds() {
                    Some(b) => b,
                    None => return node,
                },
                _ => return node,
            };
            self.at += 1;
            let lazy = self.take("?");
            node = Node::Repeat { node: Box::new(node), min, max, lazy };
        }
    }
    /// Isi {2} atau {1,3}; berhenti tepat di kurung tutupnya.
    fn bounds(&mut self) -> Option<(u32, u32)> {
        let end = self.text[self.at..].iter().position(|c| *c == '}')? + self.at;
        let inner: String = self.text[self.at + 1..end].iter().collect();
        let (a, b) = inner.split_once(',').unwrap_or((&inner, &inner));
        let min = a.parse().ok()?;
        let max = if b.is_empty() { NONE } else { b.parse().ok()? };
        self.at = end;
        Some((min, max))
    }
    fn atom(&mut self, c: char) -> Node {
        match c {
            '(' => self.group(),
            '[' => Node::Set(self.set()),
            '.' => Node::Any,
            '^' => Node::Begin,
            '$' => Node::End,
            '\\' => self.escape(),
            _ => Node::Char(fold(c)),
        }
    }
    fn group(&mut self) -> Node {
        if self.take("?:") {
            return self.close();
        }
        for (sign, ahead, not) in [("?=", true, false), ("?!", true, true), ("?<=", false, false), ("?<!", false, true)] {
            if self.take(sign) {
                return Node::Look { ahead, not, node: Box::new(self.close()) };
            }
        }
        if self.take("?<") {
            let n = self.name('>');
            return Node::Group(n, Box::new(self.close()));
        }
        // (?(nama)ya|tidak)
        if self.take("?(") {
            let n = self.name(')');
            let yes = self.sequence();
            let no = if self.take("|") { self.sequence() } else { Node::Empty };
            self.take(")");
            return Node::If(n, Box::new(yes), Box::new(no));
        }
        self.close()
    }
    fn close(&mut self) -> Node {
        let n = self.alternatives();
        self.take(")");
        n
    }
    fn class(&mut self, c: char) -> Option<Item> {
        Some(match c {
            's' => Item::Class(Class::Space, false),
            'S' => Item::Class(Class::Space, true),
            'w' => Item::Class(Class::Word, false),
            'W' => Item::Class(Class::Word, true),
            'd' => Item::Class(Class::Digit, false),
            'D' => Item::Class(Class::Digit, true),
            'p' => {
                self.take("{");
                let from = self.at;
                while self.peek().is_some_and(|c| c != '}') {
                    self.at += 1;
                }
                let name: String = self.text[from..self.at].iter().collect();
                self.at += 1;
                Item::Class(
                    match name.as_str() {
                        "L" => Class::Letter,
                        "N" => Class::Number,
                        _ => Class::Currency,
                    },
                    false,
                )
            }
            _ => return None,
        })
    }
    /// Huruf yang ditulis dengan garis miring, misalnya \u00A0.
    fn letter(&mut self, c: char) -> char {
        if c == 'u' {
            let hex: String = self.text.iter().skip(self.at).take(4).collect();
            self.at += 4;
            return u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32).unwrap_or(c);
        }
        match c {
            't' => '\t',
            'n' => '\n',
            'r' => '\r',
            _ => fold(c),
        }
    }
    fn escape(&mut self) -> Node {
        let c = self.peek().unwrap_or('\\');
        self.at += 1;
        match c {
            'b' => return Node::Edge(true),
            'B' => return Node::Edge(false),
            'G' => return Node::Last,
            'k' => {
                self.take("<");
                return Node::Ref(self.name('>'));
            }
            _ => {}
        }
        match self.class(c) {
            Some(i) => Node::Set(Set { not: false, items: vec![i] }),
            None => Node::Char(self.letter(c)),
        }
    }
    fn set(&mut self) -> Set {
        let mut s = Set { not: self.take("^"), items: vec![] };
        let mut first = true;
        while let Some(c) = self.peek() {
            self.at += 1;
            if c == ']' && !first {
                break;
            }
            first = false;
            let from = if c == '\\' {
                let e = self.peek().unwrap_or('\\');
                self.at += 1;
                if let Some(i) = self.class(e) {
                    s.items.push(i);
                    continue;
                }
                self.letter(e)
            } else {
                fold(c)
            };
            let ranged = self.peek() == Some('-') && self.text.get(self.at + 1).is_some_and(|c| *c != ']');
            let to = if ranged {
                self.at += 1;
                let c = self.peek().unwrap_or(from);
                self.at += 1;
                if c == '\\' {
                    let e = self.peek().unwrap_or('\\');
                    self.at += 1;
                    self.letter(e)
                } else {
                    fold(c)
                }
            } else {
                from
            };
            s.items.push(Item::Range(from, to));
        }
        s
    }
}

#[derive(Debug)]
enum Op {
    Char(char),
    Any,
    Set(u16),
    Ref(u16),
    Begin,
    End,
    Last,
    Edge(bool),
    /// Mencoba yang pertama, lalu yang kedua.
    Split(u32, u32),
    /// Melompat bila huruf berikutnya bukan ini.
    Unless(char, u32),
    Jump(u32),
    Open(u16),
    Close(u16, u16),
    /// Mencatat letak awal satu putaran, lalu keluar bila putarannya kosong.
    Mark(u16),
    Moved(u16, u32),
    If(u16, u32),
    /// Satu huruf di depan atau di belakang tempat ini.
    Near { ahead: bool, not: bool, set: u16 },
    /// Isinya mulai dari perintah berikutnya dan berakhir sebelum `end`.
    Look { ahead: bool, not: bool, end: u32, min: u32, max: u32 },
    Done,
}

/// Yang perlu dikembalikan saat sebuah percobaan gagal.
enum Step {
    Branch(u32, u32),
    Slot(u16, u32),
    Capture,
}

#[derive(Default)]
struct Machine {
    stack: Vec<Step>,
    slots: Vec<u32>,
    caps: Vec<(u16, u32, u32)>,
    last: usize,
    steps: usize,
}

impl Machine {
    /// Membatalkan langkah sampai cabang terakhir di atas `base`.
    fn back(&mut self, base: usize) -> Option<(usize, usize)> {
        while self.stack.len() > base {
            match self.stack.pop() {
                Some(Step::Branch(pc, at)) => return Some((pc as usize, at as usize)),
                Some(Step::Slot(s, old)) => self.slots[s as usize] = old,
                _ => drop(self.caps.pop()),
            }
        }
        None
    }
    fn undo(&mut self, base: usize) {
        while self.back(base).is_some() {}
    }
}

pub struct Regex {
    code: Vec<Op>,
    sets: Vec<Set>,
    names: Rc<Vec<String>>,
    slots: u16,
    /// Huruf yang pasti mengawali cocoknya.
    first: Option<char>,
}

/// Bagian teks yang cocok, beserta semua tangkapannya menurut urutan kejadiannya.
pub struct Match {
    pub start: usize,
    pub end: usize,
    names: Rc<Vec<String>>,
    caps: Vec<(u16, u32, u32)>,
}

impl Match {
    fn id(&self, name: &str) -> Option<u16> {
        self.names.iter().position(|n| n == name).map(|i| i as u16)
    }
    pub fn has(&self, name: &str) -> bool {
        self.get(name).is_some()
    }
    /// Letak tangkapan terakhir.
    pub fn get(&self, name: &str) -> Option<(usize, usize)> {
        let id = self.id(name)?;
        self.caps.iter().rev().find(|c| c.0 == id).map(|c| (c.1 as usize, c.2 as usize))
    }
    /// Semua tangkapan dengan nama ini, juga dari putaran sebelumnya.
    pub fn each(&self, name: &str) -> Vec<(usize, usize)> {
        self.id(name).map_or(vec![], |id| self.caps.iter().filter(|c| c.0 == id).map(|c| (c.1 as usize, c.2 as usize)).collect())
    }
    pub fn len(&self) -> usize {
        self.end - self.start
    }
    /// Nomor terkecil dari kelompok bernama "awalan_nomor" yang tertangkap.
    pub fn numbered(&self, prefix: &str) -> Option<usize> {
        self.caps.iter().filter_map(|c| self.names[c.0 as usize].strip_prefix(prefix)?.strip_prefix('_')?.parse().ok()).min()
    }
}

impl Regex {
    pub fn new(pattern: &str) -> Regex {
        let mut names = vec![];
        let node = {
            let mut p = Parser { text: pattern.chars().collect(), at: 0, names: &mut names };
            p.alternatives()
        };
        let mut r = Regex { code: vec![], sets: vec![], names: Rc::new(vec![]), slots: 0, first: node.first() };
        r.write(&node);
        r.code.push(Op::Done);
        r.names = Rc::new(names);
        r.code.shrink_to_fit();
        r
    }

    fn add(&mut self, op: Op) -> usize {
        self.code.push(op);
        self.code.len() - 1
    }
    fn here(&self) -> u32 {
        self.code.len() as u32
    }
    fn set(&mut self, s: &Set) -> u16 {
        let at = self.sets.iter().position(|x| x == s).unwrap_or_else(|| {
            self.sets.push(s.clone());
            self.sets.len() - 1
        });
        at as u16
    }
    fn slot(&mut self) -> u16 {
        self.slots += 1;
        self.slots - 1
    }

    fn write(&mut self, n: &Node) {
        match n {
            Node::Empty => {}
            Node::Char(c) => drop(self.add(Op::Char(*c))),
            Node::Any => drop(self.add(Op::Any)),
            Node::Set(s) => {
                let s = self.set(s);
                self.add(Op::Set(s));
            }
            Node::Ref(g) => drop(self.add(Op::Ref(*g))),
            Node::Begin => drop(self.add(Op::Begin)),
            Node::End => drop(self.add(Op::End)),
            Node::Last => drop(self.add(Op::Last)),
            Node::Edge(on) => drop(self.add(Op::Edge(*on))),
            Node::Seq(all) => all.iter().for_each(|n| self.write(n)),
            Node::Alt(all) => {
                let mut ends = vec![];
                for (i, n) in all.iter().enumerate() {
                    let last = i + 1 == all.len();
                    let skip = n.first().filter(|_| !last).map(|c| self.add(Op::Unless(c, 0)));
                    let split = (!last).then(|| self.add(Op::Split(0, 0)));
                    let from = self.here();
                    self.write(n);
                    if let Some(split) = split {
                        ends.push(self.add(Op::Jump(0)));
                        let next = self.here();
                        self.code[split] = Op::Split(from, next);
                        if let (Some(at), Some(c)) = (skip, n.first()) {
                            self.code[at] = Op::Unless(c, next);
                        }
                    }
                }
                let end = self.here();
                ends.into_iter().for_each(|e| self.code[e] = Op::Jump(end));
            }
            Node::Repeat { node, min, max, lazy } => {
                (0..*min).for_each(|_| self.write(node));
                let order = |a: u32, b: u32| if *lazy { Op::Split(b, a) } else { Op::Split(a, b) };
                if *max != NONE {
                    let splits: Vec<usize> = (*min..*max)
                        .map(|_| {
                            let s = self.add(Op::Done);
                            self.write(node);
                            s
                        })
                        .collect();
                    let end = self.here();
                    splits.into_iter().for_each(|s| self.code[s] = order(s as u32 + 1, end));
                    return;
                }
                let empty = (node.size().0 == 0).then(|| self.slot());
                let start = self.add(Op::Done);
                if let Some(s) = empty {
                    self.add(Op::Mark(s));
                }
                self.write(node);
                let check = empty.map(|_| self.add(Op::Done));
                self.add(Op::Jump(start as u32));
                let end = self.here();
                self.code[start] = order(start as u32 + 1, end);
                if let (Some(at), Some(s)) = (check, empty) {
                    self.code[at] = Op::Moved(s, end);
                }
            }
            Node::Group(g, n) => {
                let s = self.slot();
                self.add(Op::Open(s));
                self.write(n);
                self.add(Op::Close(s, *g));
            }
            Node::Look { ahead, not, node } => {
                if let Node::Set(s) = &**node {
                    let set = self.set(s);
                    self.add(Op::Near { ahead: *ahead, not: *not, set });
                    return;
                }
                let at = self.add(Op::Done);
                self.write(node);
                self.add(Op::Done);
                let (min, max) = node.size();
                let end = self.here();
                self.code[at] = Op::Look { ahead: *ahead, not: *not, end, min, max };
            }
            Node::If(g, yes, no) => {
                let at = self.add(Op::Done);
                self.write(yes);
                let jump = self.add(Op::Done);
                let other = self.here();
                self.write(no);
                let end = self.here();
                self.code[at] = Op::If(*g, other);
                self.code[jump] = Op::Jump(end);
            }
        }
    }

    /// Menjalankan pola dari `pc` di letak `at`; `must` letak akhir yang diwajibkan.
    fn run(&self, m: &mut Machine, text: &[char], pc: usize, at: usize, must: Option<usize>) -> Option<usize> {
        let base = m.stack.len();
        let (mut pc, mut at) = (pc, at);
        loop {
            m.steps += 1;
            if m.steps > MOST {
                m.undo(base);
                return None;
            }
            let ok = match &self.code[pc] {
                Op::Char(c) => match text.get(at) {
                    Some(t) if t == c || fold(*t) == *c => {
                        at += 1;
                        true
                    }
                    _ => false,
                },
                Op::Any => match text.get(at) {
                    Some(t) if *t != '\n' => {
                        at += 1;
                        true
                    }
                    _ => false,
                },
                Op::Set(s) => match text.get(at) {
                    Some(t) if self.sets[*s as usize].has(*t) => {
                        at += 1;
                        true
                    }
                    _ => false,
                },
                Op::Ref(g) => match m.caps.iter().rev().find(|c| c.0 == *g) {
                    Some((_, a, b)) => {
                        let (a, b) = (*a as usize, *b as usize);
                        let same = text.get(at..at + b - a).is_some_and(|t| t.iter().zip(&text[a..b]).all(|(x, y)| fold(*x) == fold(*y)));
                        at += if same { b - a } else { 0 };
                        same
                    }
                    None => false,
                },
                Op::Begin => at == 0,
                Op::End => at == text.len() || at + 1 == text.len() && text[at] == '\n',
                Op::Last => at == m.last,
                Op::Edge(on) => ((at > 0 && word(text[at - 1])) != text.get(at).is_some_and(|c| word(*c))) == *on,
                Op::Split(a, b) => {
                    m.stack.push(Step::Branch(*b, at as u32));
                    pc = *a as usize;
                    continue;
                }
                Op::Unless(c, other) => {
                    if text.get(at).is_none_or(|t| t != c && fold(*t) != *c) {
                        pc = *other as usize;
                        continue;
                    }
                    true
                }
                Op::Jump(to) => {
                    pc = *to as usize;
                    continue;
                }
                Op::Open(s) | Op::Mark(s) => {
                    let old = std::mem::replace(&mut m.slots[*s as usize], at as u32);
                    m.stack.push(Step::Slot(*s, old));
                    true
                }
                Op::Close(s, g) => {
                    m.caps.push((*g, m.slots[*s as usize], at as u32));
                    m.stack.push(Step::Capture);
                    true
                }
                Op::Moved(s, out) => {
                    if m.slots[*s as usize] == at as u32 {
                        pc = *out as usize;
                        continue;
                    }
                    true
                }
                Op::If(g, other) => {
                    if !m.caps.iter().any(|c| c.0 == *g) {
                        pc = *other as usize;
                        continue;
                    }
                    true
                }
                Op::Near { ahead, not, set } => {
                    let c = if *ahead { text.get(at) } else { at.checked_sub(1).and_then(|i| text.get(i)) };
                    c.is_some_and(|c| self.sets[*set as usize].has(*c)) != *not
                }
                Op::Look { ahead, not, end, min, max } => {
                    let mark = m.stack.len();
                    let found = if *ahead {
                        self.run(m, text, pc + 1, at, None).is_some()
                    } else {
                        let most = (*max as usize).min(at);
                        (*min as usize..=most).any(|n| self.run(m, text, pc + 1, at - n, Some(at)).is_some())
                    };
                    if found && !*not {
                        // Tidak dicoba lagi dengan cara lain, tetapi tangkapannya tetap bisa dibatalkan.
                        let mut i = mark;
                        while i < m.stack.len() {
                            if matches!(m.stack[i], Step::Branch(..)) { drop(m.stack.remove(i)) } else { i += 1 }
                        }
                    } else {
                        m.undo(mark);
                    }
                    if found != *not {
                        pc = *end as usize;
                        continue;
                    }
                    false
                }
                Op::Done => {
                    if must.is_none_or(|e| e == at) {
                        return Some(at);
                    }
                    false
                }
            };
            if ok {
                pc += 1;
            } else {
                (pc, at) = m.back(base)?;
            }
        }
    }

    /// Yang pertama cocok mulai dari letak ini; teks sebelumnya tetap terlihat.
    pub fn from(&self, text: &[char], start: usize) -> Option<Match> {
        let mut m = Machine { slots: vec![0; self.slots as usize], last: start, ..Default::default() };
        for at in start..=text.len() {
            if self.first.is_some_and(|c| text.get(at).is_none_or(|t| fold(*t) != c)) {
                continue;
            }
            m.stack.clear();
            m.caps.clear();
            if let Some(end) = self.run(&mut m, text, 0, at, None) {
                return Some(Match { start: at, end, names: self.names.clone(), caps: std::mem::take(&mut m.caps) });
            }
        }
        None
    }
    pub fn find(&self, text: &[char]) -> Option<Match> {
        self.from(text, 0)
    }
    pub fn has(&self, text: &[char]) -> bool {
        self.find(text).is_some()
    }
    pub fn all(&self, text: &[char]) -> Vec<Match> {
        let (mut all, mut at) = (vec![], 0);
        while at <= text.len() {
            let Some(m) = self.from(text, at) else { break };
            at = if m.end == m.start { m.end + 1 } else { m.end };
            all.push(m);
        }
        all
    }
    /// Mengganti semua yang cocok.
    pub fn replace(&self, text: &[char], by: &str, mut seen: impl FnMut(&Match)) -> Vec<char> {
        let (mut out, mut at) = (Vec::with_capacity(text.len()), 0);
        for m in self.all(text) {
            seen(&m);
            out.extend_from_slice(&text[at..m.start]);
            out.extend(by.chars());
            at = m.end;
        }
        out.extend_from_slice(&text[at..]);
        out
    }
}

/// Banyaknya perintah di semua pola, untuk memperkirakan memorinya.
#[cfg(test)]
pub fn weight(r: &Regex) -> usize {
    r.code.len()
}

/// Pilihan terpanjang lebih dulu; daftar kosong menjadi pola yang tidak pernah cocok.
pub fn any<S: AsRef<str>>(words: impl IntoIterator<Item = S>) -> String {
    let mut all: Vec<S> = words.into_iter().collect();
    if all.is_empty() {
        return NEVER.into();
    }
    all.sort_by_key(|w| std::cmp::Reverse(w.as_ref().chars().count()));
    format!("(?:{})", all.iter().map(|w| w.as_ref()).collect::<Vec<_>>().join("|"))
}
pub const NEVER: &str = "(?!)";

/// Kata yang masing-masing punya nilai. Yang cocok dikenali dari kelompoknya, jadi polanya boleh melihat kata di sekitarnya.
pub struct Values {
    prefix: &'static str,
    all: Vec<(String, i32)>,
}

impl Values {
    pub fn new(prefix: &'static str, words: impl IntoIterator<Item = (String, i32)>) -> Values {
        let mut all: Vec<_> = words.into_iter().collect();
        all.sort_by_key(|w| std::cmp::Reverse(w.0.chars().count()));
        Values { prefix, all }
    }
    /// `id` membedakan bila daftarnya dipakai lebih dari sekali dalam satu pola.
    pub fn pattern(&self, id: &str) -> String {
        self.filled(id, |w| w.to_owned())
    }
    pub fn filled(&self, id: &str, fill: impl Fn(&str) -> String) -> String {
        if self.all.is_empty() {
            return NEVER.into();
        }
        let all: Vec<String> = self.all.iter().enumerate().map(|(i, w)| format!("(?<{}{id}_{i}>{})", self.prefix, fill(&w.0))).collect();
        format!("(?:{})", all.join("|"))
    }
    pub fn read(&self, m: &Match, id: &str) -> Option<i32> {
        m.numbered(&format!("{}{id}", self.prefix)).and_then(|i| self.all.get(i)).map(|w| w.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(pattern: &str, text: &str, want: Option<&str>) {
        let t: Vec<char> = text.chars().collect();
        let got = Regex::new(pattern).find(&t).map(|m| t[m.start..m.end].iter().collect::<String>());
        assert_eq!(got.as_deref(), want, "{pattern} di {text}");
    }

    #[test]
    fn dasar() {
        check(r"(?<!\w)(?:jam|pukul)\s*\d{1,2}(?!\w)", "rapat Jam 10 pagi", Some("Jam 10"));
        check(r"a+?b", "aaab", Some("aaab"));
        check(r"(?<whole>\d{1,3}(?<sep>[.,])\d{3}(?:\k<sep>\d{3})*)", "x 1.250.000,5", Some("1.250.000"));
        check(r"(?<=(?:makan|pasar)\s+malam(?![a-z]).*)x", "makan malam di sini x", Some("x"));
        check(r"(?<!(?:makan|pasar)\s)malam", "makan malam, malam", Some("malam"));
        check(r"(?<k>at)?\s*(?(k)|(?<!\p{L}))\d", "at 5", Some("at 5"));
        check(r"(?<k>at )?(?(k)|(?<!\p{L}))\d", "a5 6", Some("6"));
        check(r"(?:a*)*b", "aac", None);
        check(r"(?:a|ab)(?:c|bcd)$", "abcd", Some("abcd"));
        check(r"[^\s,]+", " ,ab c", Some("ab"));
        check(r"(?!)", "apa saja", None);
        check(r"ПЯТНИЦ[АУЕЫ]", "в пятницу", Some("пятницу"));
        check(r"\bкг\b", "5 кг", Some("кг"));
        check(r"[-–—]\s*x", "a – x", Some("– x"));
    }

    #[test]
    fn tangkapan_berulang_dan_dibatalkan() {
        let t: Vec<char> = "senin, rabu dan jumat".chars().collect();
        let day = "(?:(?<d1>senin)|(?<d3>rabu)|(?<d5>jumat))";
        let m = Regex::new(&format!(r"{day}(?:(?:\s*,\s*|\s+dan\s+){day})*")).find(&t).unwrap();
        assert_eq!((m.each("d1").len(), m.each("d3"), m.each("d5"), m.has("d2")), (1, vec![(7, 11)], vec![(16, 21)], false));
        // Cabang yang gagal tidak meninggalkan tangkapan.
        let m = Regex::new(r"(?:(?<a>x)y|(?<b>x)z)").find(&['x', 'z']).unwrap();
        assert!(!m.has("a") && m.has("b"));
    }

    #[test]
    fn mulai_dari_letak_tertentu_dan_ganti() {
        let t: Vec<char> = "aa bb aa".chars().collect();
        assert!(Regex::new(r"\Gbb").from(&t, 3).is_some() && Regex::new(r"\Gbb").from(&t, 2).is_none());
        assert_eq!(Regex::new("(?<=a )b").from(&t, 3).unwrap().start, 3, "yang sebelum awalnya tetap terlihat");
        assert_eq!(Regex::new("a+").replace(&t, "-", |_| ()).iter().collect::<String>(), "- bb -");
        assert_eq!(Regex::new("x*").all(&t).len(), t.len() + 1);
        let v = Values::new("nw", [("satu".to_string(), 1), ("dua puluh".to_string(), 20)]);
        assert_eq!(v.read(&Regex::new(&v.pattern("b")).find(&"dua puluh".chars().collect::<Vec<_>>()).unwrap(), "b"), Some(20));
    }
}
