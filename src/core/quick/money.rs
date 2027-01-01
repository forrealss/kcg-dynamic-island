//! Uang dari kalimat biasa: "kopi 25rb", "+5jt gaji", "makan siang 32.000 #kantor".
use super::{
    QuickMoney,
    grammar::*,
    regex::{Match, Regex, Values, any},
};
use crate::core::culture::Habits;

/// Jumlah disimpan dalam perseribu, cukup untuk dinar dan rial yang punya tiga angka di belakang koma.
pub const UNIT: i64 = 1000;
/// Seperjuta dipakai selama menghitung.
const FINE: i128 = 1_000_000;
const MOST: i128 = 1_000_000_000_000 * FINE;

pub struct MoneyRules {
    amount: Regex,
    income: Regex,
    link: Regex,
    each: Regex,
    measured: Regex,
    tag: Regex,
    sums: Values,
    categories: Vec<(String, Regex)>,
}

impl MoneyRules {
    pub fn new(p: &Pieces, habits: Habits) -> MoneyRules {
        let w = &p.w;
        let sums = Values::new("su", w.sums.0.clone());
        // Rusia dan Polandia memisahkan ribuan dengan spasi; di bahasa lain hanya bila mata uangnya ditulis.
        let spaced = if habits.group.is_whitespace() { " " } else { "" };
        let currency = format!(r"(?:\p{{Sc}}|r\$|rm|zł|tl|rp\.?|{})", any(&w.currency));
        let scale = format!("(?:(?<x3>{})|(?<x6>{})|(?<x9>{}))", any(&w.thousand), any(&w.million), any(&w.billion));
        let number = [
            format!(r"(?<whole>(?!0)\d{{1,3}}(?<sep>[.,'’\u00A0\u202F{spaced}])\d{{3}}(?:\k<sep>\d{{3}})*)(?:(?!\k<sep>)[.,](?<part>\d{{1,3}}))?(?!\d)"),
            format!(r"(?<whole>\d{{1,3}}(?: \d{{3}})+)(?:[.,](?<part>\d{{1,2}}))?(?=\s*{currency})"),
            r"(?<whole>\d{1,2}(?:,\d{2})+,\d{3})(?:\.(?<part>\d{1,2}))?(?!\d)".into(), // India: 1,50,000
            r"(?<whole>0)[.,](?<part>\d{1,3})(?!\d)".into(),
            r"(?<whole>\d+)(?:[.,'’´](?<part>\d{1,2}))?(?!\d)".into(),
        ]
        .join("|");
        let cents = format!(r"\s*(?:{}\s+)?(?<cents>\d{{1,2}})\s*{}{END}", p.and, any(&w.cents));
        let amount = format!(
            r"(?<![\w.,/:])(?:(?<times>\d{{1,2}})\s*[x×*]\s*)?(?<sign>[+\-−])?\s*(?:(?<cur>{currency})\s*)?(?:(?:{number})(?!\s*%|[/:]\d)|{}{END}|{}(?=\s+(?:{scale}|{currency}){END}))",
            sums.pattern(""),
            p.numbers.pattern("")
        ) + &format!(
            r"(?:\s*{scale})?(?:\s*(?<hundredth>{})|\s*(?<cur>{currency})(?:{cents}|\s+(?<cents>\d{{2}})(?!\d|[.,]\d|{}|\s*{currency}))?)?{END}",
            any(&w.cents),
            p.measure
        );
        let link = any(&w.money_link);
        MoneyRules {
            amount: new(amount),
            measured: new(format!(r"\G{}", p.measure)),
            income: new(format!("{START}{}{END}", any(&w.income))),
            link: new(format!(r"{START}{link}\s*(?={MARK})|(?<={MARK}\s*){link}{END}")),
            each: new(format!(r"(?<![\w.,/:])(?<count>\d{{1,3}})(?![\d.,/:])(?<item>.*?)(?<!\w){}\s*(?={MARK})", any(&w.each))),
            tag: new(r"(?<=^|\s)#(?<tag>[\p{L}\p{N}_-]+)"),
            categories: w.categories.0.iter().map(|c| (c.0.clone(), new(format!("{START}{}{END}", any(&c.1))))).collect(),
            sums,
        }
    }
}

impl Grammar {
    /// Pengeluaran bernilai negatif. `decimals` banyaknya angka di belakang koma pada mata uangnya; di Kuwait "1.250" berarti satu seperempat dinar.
    pub fn read_money(&self, s: &str, decimals: u32) -> Option<QuickMoney> {
        let r = &self.money;
        let text = text(&string(&prepare(s)).replace('٫', ".").replace('٬', ","));
        let amounts: Vec<(Match, i128)> = r.amount.all(&text).into_iter().map(|m| { let v = self.value(&text, &m, decimals); (m, v) }).filter(|x| x.1 > 0).collect();
        // "2 kopi 50rb": angka dengan satuan uang lebih meyakinkan daripada jumlah barang, lalu angka dengan pecahan: "99 speedmart 35.80".
        let sure = |m: &Match| ["x3", "x6", "x9", "cur", "sign", "hundredth"].iter().any(|g| m.has(g));
        let (m, mut value) = amounts
            .iter()
            .find(|x| sure(&x.0))
            .or_else(|| amounts.iter().find(|x| x.0.get("part").is_some_and(|p| p.1 - p.0 == 2)))
            .or_else(|| {
                let mut left: Vec<_> = amounts.iter().filter(|x| r.measured.from(&text, x.0.end).is_none_or(|m| m.start != x.0.end)).collect();
                left.sort_by_key(|x| std::cmp::Reverse(x.1));
                left.first().copied()
            })
            .map(|x| (&x.0, x.1))?;

        let (mut rest, mut category) = (cut_match(&text, m), String::new());
        if let Some(e) = r.each.find(&rest)
            && let (Some(count), Some((_, end))) = (e.get("count"), e.get("item"))
        {
            value = value.saturating_mul(number(&rest, count) as i128);
            rest = cut(&rest, end, e.end - end);
        }
        if let Some(t) = r.tag.find(&rest) {
            category = title(&t.get("tag").map_or(String::new(), |at| of(&rest, at)));
            rest = cut_match(&rest, &t);
        }
        if category.is_empty() {
            category = r.categories.iter().find(|c| c.1.has(&rest)).map_or("Lainnya".into(), |c| c.0.clone());
        }
        let sign = m.get("sign").map_or(String::new(), |at| of(&text, at));
        let note = title(&tidy(&r.link.replace(&rest, "", |_| ())));
        let income = sign == "+" || sign.is_empty() && r.income.has(&rest);
        (value > 0 && value <= MOST).then(|| {
            let step = FINE / UNIT as i128;
            // Dibulatkan ke perseribu terdekat, yang tepat di tengah ke angka genap.
            let (whole, left) = (value / step, value % step * 2);
            let amount = (whole + i128::from(left > step || left == step && whole % 2 == 1)) as i64;
            QuickMoney { amount: if income { amount } else { -amount }, category, note }
        })
    }

    fn value(&self, text: &[char], m: &Match, decimals: u32) -> i128 {
        let get = |name: &str| m.get(name).map_or(String::new(), |at| of(text, at));
        let (mut whole, mut part) = (get("whole"), get("part"));
        // Dinar dan rial di beberapa negara punya tiga angka di belakang koma.
        if decimals == 3 && part.is_empty() && matches!(get("sep").as_str(), "." | ",") && whole.chars().filter(|c| !c.is_ascii_digit()).count() == 1 {
            part = whole.split_off(whole.len() - 3);
            whole.pop();
        }
        let digits: String = whole.chars().filter(char::is_ascii_digit).collect();
        let mut value = if whole.is_empty() {
            self.money.sums.read(m, "").or_else(|| self.words.numbers.read(m, "")).unwrap_or(0) as i128 * FINE
        } else if digits.len() > 28 {
            0
        } else {
            let fine: i128 = format!("{part:0<6}").parse().unwrap_or(0);
            digits.parse::<i128>().unwrap_or(0) * FINE + fine
        };
        for (name, k) in [("x3", 1_000), ("x6", 1_000_000), ("x9", 1_000_000_000)] {
            if m.has(name) {
                value = value.saturating_mul(k);
                break;
            }
        }
        if m.has("hundredth") {
            value /= 100;
        }
        if let Some(at) = m.get("cents") {
            value += number(text, at) as i128 * FINE / 100;
        }
        if let Some(at) = m.get("times") {
            value = value.saturating_mul(number(text, at) as i128); // "2 x 15rb"
        }
        if value <= MOST { value } else { 0 }
    }
}
