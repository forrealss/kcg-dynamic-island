//! Keuangan: catatan uang masuk dan keluar per bulan.
use super::{Part, kit};
use crate::{
    Act, FieldId, Page, ScrollId,
    app::App,
    clock::{DAY, date, day_of, days, local},
    core::{
        culture::{capital, day_text},
        money::{Entry, Money, decimals, format, short},
        quick,
        repeat::add_months,
        tasks::day_inline,
    },
    geom::{Rect, rect},
    gfx::Txt,
    lang::{f, t},
    news::News,
    ui::Ui,
    win::shell,
};
use std::any::Any;
use windows::{
    Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK, MessageBoxW},
    },
    core::{HSTRING, w},
};

const NEW: FieldId = FieldId::Part("uang.baru");
const ROW: f32 = 42.6;
const MOST_BARS: usize = 5;

/// Bukunya hanya dimuat selama halamannya terbuka.
#[derive(Default)]
pub struct Wallet {
    book: Option<Money>,
    /// Bulan yang dilihat, sebagai selisih dari bulan ini.
    back: i32,
    gone: Option<Entry>,
}

fn act(what: &'static str, n: i64) -> Act {
    Act::Part("uang", what, n)
}

impl Wallet {
    fn load<'a>(&'a mut self, a: &App) -> &'a mut Money {
        self.book.get_or_insert_with(|| a.store().load("uang.json"))
    }
    /// Tanggal satu pada bulan yang dilihat.
    fn month(&self) -> i64 {
        let (y, m, _) = date(day_of(local()));
        add_months(days(y, m, 1) * DAY, -i64::from(self.back))
    }
    fn save_file(&mut self, a: &mut App, now: f64) {
        a.hold(true, now);
        let name = format!("{}.csv", t("Keuangan HanzDeck"));
        let path = shell::save_file(a.hwnd(), &t("Simpan semua sebagai CSV"), &name, ("CSV", "*.csv"));
        let now = a.now();
        a.release(now);
        let Some(path) = path else { return };
        let (text, link) = (format!("\u{FEFF}{}", self.load(a).csv()), a.link());
        std::thread::spawn(move || {
            if let Err(e) = std::fs::write(path, text) {
                link.send(News::Part("uang", Box::new(e.to_string())));
            }
        });
    }
}

/// Bagian dari keseluruhan, misalnya "12%".
fn share(part: i64, all: i64) -> String {
    let n = (part as f64 * 100.0 / all.max(1) as f64).round();
    format!("{n}{}%", if matches!(crate::lang::code(), "ru" | "es") { "\u{A0}" } else { "" })
}

impl Part for Wallet {
    fn name(&self) -> &'static str {
        "uang"
    }
    fn page(&self) -> Option<Page> {
        Some(Page::Money)
    }
    fn height(&self, _a: &App) -> f32 {
        358.0
    }

    fn paint(&self, a: &App, ui: &mut Ui, r: Rect) {
        let (blank, symbol, now) = (Money::default(), &a.set.currency, local());
        let at = self.month();
        let month = self.book.as_ref().unwrap_or(&blank).month(at);
        let r = rect(24.0, r.y + 4.0, 652.0, 358.0 - 14.0 - r.y - 4.0);

        let y = r.y + 4.0;
        kit::icon(ui, rect(r.x, y, 34.0, 30.0), "\u{E76B}", 15.0, &t("Bulan sebelumnya"), act("geser", 1), true);
        let name = capital(&day_text(at, "MMMM yyyy"));
        let wide = (ui.g.width(&name, ui.strong(15.0)) + 1.0).max(124.0);
        ui.text(&name, rect(r.x + 34.0, y, wide, 30.0), ui.strong(15.0).center());
        kit::icon(ui, rect(r.x + 34.0 + wide, y, 34.0, 30.0), "\u{E76C}", 15.0, &t("Bulan berikutnya"), act("geser", -1), self.back > 0);
        kit::icon(ui, rect(r.x + 68.0 + wide, y, 34.0, 30.0), "\u{E898}", 15.0, &t("Simpan semua sebagai CSV"), act("simpan", 0), true);
        let mut x = r.right();
        for (label, value) in [("Selisih", month.income - month.spent), ("Keluar", month.spent), ("Masuk", month.income)] {
            let (label, value) = (t(label), format(value, symbol, false));
            let w = ui.g.width(&label, ui.dim(12.5)).max(ui.g.width(&value, ui.strong(16.0))) + 1.0;
            let y = kit::line(ui, &label, x - w, r.y, w, ui.dim(12.5));
            kit::line(ui, &value, x - w, y, w, ui.strong(16.0));
            x -= w + 26.0;
        }

        let entry = rect(r.x, r.y + 49.9, 396.0, 42.0);
        a.paint_entry(ui, entry, NEW, &t("Catat, misalnya: kopi 25rb atau +5jt gaji"), act("catat", 0));
        let typed = a.field(NEW);
        if !typed.trim().is_empty() {
            let (text, style) = match quick::money(typed, decimals(symbol)) {
                Some(m) => (f(if m.amount > 0 { "Masuk {0}, kategori {1}" } else { "Keluar {0}, kategori {1}" }, &[&format(m.amount.abs(), symbol, false), &t(&m.category)]), ui.plain(13.0)),
                None => (t("Sertakan jumlahnya, misalnya 25rb"), ui.dim(13.0)),
            };
            ui.text(&text, rect(entry.x + 13.0, entry.bottom() + 4.0, entry.w - 13.0, 18.0), style);
        }

        let list = rect(r.x, entry.bottom() + 26.0, entry.w, r.bottom() - entry.bottom() - 26.0);
        if month.entries.is_empty() {
            ui.text(&t("Belum ada catatan bulan ini."), list, ui.dim(13.0).center());
        }
        ui.scroll(list, ScrollId::Part("uang"), |ui, r| {
            let all = &month.entries[..month.entries.len().min(100)];
            for (i, e) in all.iter().enumerate() {
                let row = rect(r.x, r.y + i as f32 * ROW, r.w, ROW);
                let mut at = row.inset(10.0, 0.0);
                if ui.over(row) {
                    ui.g.fill(row, 10.0, ui.th.hover);
                    let b = rect(at.right() - 20.0, row.cy() - 13.0, 26.0, 26.0);
                    kit::icon(ui, b, "\u{E74D}", 11.0, &t("Hapus transaksi"), act("hapus", e.id as i64), true);
                    at.cut_right(26.0);
                }
                let amount = format(e.amount, symbol, true);
                let style = if e.amount > 0 { ui.strong(14.0) } else { ui.plain(14.0) };
                let w = ui.g.width(&amount, style) + 1.0;
                ui.text(&amount, at.cut_right(w), style.right());
                at.cut_right(12.0);
                let y = kit::line(ui, if e.note.is_empty() { &e.category } else { &e.note }, at.x, row.y + 4.0, at.w, ui.plain(14.0));
                kit::line(ui, &format!("{}, {}", t(&e.category), day_inline(e.at, now)), at.x, y, at.w, ui.dim(12.0));
            }
            all.len() as f32 * ROW
        });

        // Pengeluaran per kategori; yang kecil-kecil digabung supaya tetap terbaca.
        let side = rect(entry.right() + 24.0, entry.y, 232.0, r.bottom() - entry.y);
        ui.text(&t("Pengeluaran per kategori"), rect(side.x, side.y + 2.0, side.w, 17.3), ui.dim(13.0));
        let mut bars: Vec<(String, i64)> = month.spending.iter().map(|s| (t(s.0), s.1)).collect();
        if bars.len() > MOST_BARS {
            let rest = bars.split_off(MOST_BARS - 1).iter().map(|b| b.1).sum();
            bars.push((t("Gabungan lain"), rest));
        }
        let most = bars.iter().map(|b| b.1).max().unwrap_or(1);
        const BAR: f32 = 36.2;
        let gap = ((side.h - 29.3 - BAR * bars.len() as f32) / (bars.len().max(2) - 1) as f32).min(9.0);
        let mut y = side.y + 29.3;
        for (name, amount) in &bars {
            ui.text(name, rect(side.x, y, side.w, 16.6), ui.dim(12.5));
            let bar = rect(side.x, y + 22.9, (*amount as f32 / most as f32 * (side.w - 64.0)).max(3.0), 10.0);
            let k = (bar.w - 1.0).min(4.0);
            ui.g.shape(&format!("M0,0 L{},0 A{k},{k} 0 0 1 {},{k} L{},{} A{k},{k} 0 0 1 {},10 L0,10 Z", bar.w - k, bar.w, bar.w, 10.0 - k, bar.w - k), bar.x, bar.y, 1.0, ui.th.accent);
            ui.text(&short(*amount), rect(bar.right() + 8.0, y + 19.6, side.right() - bar.right() - 8.0, 16.6), ui.plain(12.5));
            ui.tip(rect(side.x, y, side.w, BAR), format!("{name}: {}, {}", format(*amount, symbol, false), share(*amount, month.spent)), true);
            y += BAR + gap;
        }
    }

    fn opened(&mut self, a: &mut App, _now: f64) {
        self.load(a);
    }
    fn closed(&mut self, _a: &mut App, _now: f64) {
        self.book = None;
        quick::forget();
    }
    fn submit(&mut self, a: &mut App, _field: FieldId, now: f64) {
        self.act(a, "catat", 0, now);
    }

    fn act(&mut self, a: &mut App, what: &str, n: i64, now: f64) {
        match what {
            "geser" => return self.back = (self.back + n as i32).max(0),
            "simpan" => return self.save_file(a, now),
            "catat" => {
                let Some(m) = quick::money(a.field(NEW), decimals(&a.set.currency)) else { return };
                a.set_field(NEW, "");
                self.back = 0;
                self.load(a).add(m, local());
            }
            "hapus" => {
                let Some(e) = self.load(a).remove(n as u64) else { return };
                a.offer_undo(f("Dihapus: {0}", &[&if e.note.is_empty() { t(&e.category) } else { e.note.clone() }]), ("uang", "kembalikan", 0), now);
                self.gone = Some(e);
            }
            "kembalikan" => {
                let Some(e) = self.gone.take() else { return };
                self.load(a).restore(e);
            }
            _ => return,
        }
        a.store().save("uang.json", self.load(a));
    }

    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, _now: f64) {
        if let Ok(problem) = news.downcast::<String>() {
            let (owner, text) = (a.hwnd().0 as isize, HSTRING::from(format!("{}\n{problem}", t("Berkas tidak bisa disimpan."))));
            std::thread::spawn(move || unsafe { MessageBoxW(Some(HWND(owner as *mut _)), &text, w!("HanzDeck"), MB_OK | MB_ICONWARNING) });
        }
    }
}

#[cfg(test)]
impl Wallet {
    pub fn sample(&mut self, more: bool) {
        let _bahasa = crate::lang::only("id");
        let (mut book, now) = (Money::default(), self.month() + 3600);
        let all = ["+5jt gaji", "sewa kos 1,2jt", "belanja bulanan 486.500", "makan siang 32rb", "bensin 60rb", "kopi 25rb", "listrik 210rb", "nonton 50rb", "obat 78rb"];
        for (i, s) in all.iter().take(if more { 9 } else { 4 }).enumerate() {
            if let Some(m) = quick::money(s, 2) {
                book.add(m, now + i as i64 * 60);
            }
        }
        self.book = Some(book);
    }
    pub fn empty(&mut self) {
        self.book = Some(Money::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dicatat_dihapus_diurungkan_dan_dilepas_saat_ditutup() {
        let mut a = App::trial("uang");
        let month = |a: &mut App| {
            let mut got = (0, 0, 0);
            a.with::<Wallet>(|w, a| {
                let at = w.month();
                let m = w.load(a).month(at);
                got = (m.income, m.spent, m.entries.len());
            });
            got
        };
        a.set_field(NEW, "kopi");
        a.order(("uang", "catat", 0));
        assert_eq!(a.field(NEW), "kopi", "tanpa jumlah belum bisa dicatat");
        for text in ["kopi 25rb", "+5jt gaji"] {
            a.set_field(NEW, text);
            a.order(("uang", "catat", 0));
        }
        assert_eq!((month(&mut a), a.field(NEW)), ((5_000_000_000, 25_000_000, 2), ""));
        a.order(("uang", "hapus", 1));
        assert_eq!(month(&mut a), (5_000_000_000, 0, 1));
        a.with::<Wallet>(|w, a| w.closed(a, 0.0));
        assert!(a.part::<Wallet>().unwrap().book.is_none());
        a.order(("uang", "kembalikan", 0));
        assert_eq!(month(&mut a), (5_000_000_000, 25_000_000, 2), "bisa diurungkan walau halamannya sudah ditutup");
        a.order(("uang", "geser", 1));
        assert_eq!(month(&mut a).2, 0);
        a.order(("uang", "geser", -5));
        assert_eq!(a.part::<Wallet>().unwrap().back, 0, "bulan depan belum bisa dibuka");
        let _ = std::fs::remove_dir_all(a.folder());
    }
}
