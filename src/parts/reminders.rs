//! Pengingat berulang. Saat berbunyi, halamannya terbuka di notch beserta gambarnya.
use super::{Part, kit};
use crate::{
    Act, FieldId, Page, ScrollId,
    app::{Alert, App},
    clock::{day_of, local},
    core::{
        culture::clock,
        quick,
        reminders::{Reminder, Reminders},
        tasks::day_inline,
    },
    geom::{Rect, rect},
    lang::{f, t},
    news::News,
    pages::TASK,
    settings::Store,
    ui::Ui,
    win::{icons, shell},
};
use std::{any::Any, path::Path};

const NEW: FieldId = FieldId::Part("pengingat.baru");
const SNOOZE: i64 = 10;
const ROW: f32 = 47.0;

pub struct Reminding {
    book: Reminders,
    /// Nomor yang ditunda dan sampai kapan.
    snoozed: Vec<(u64, i64)>,
    /// Yang baru dihapus, untuk diurungkan.
    gone: Option<Reminder>,
    /// Pengingat yang gambarnya masih ada di disk.
    pictured: Vec<u64>,
}

fn act(what: &'static str, n: u64) -> Act {
    Act::Part("pengingat", what, n as i64)
}

impl Reminding {
    pub fn new(store: &Store) -> Reminding {
        Reminding { book: store.load("pengingat.json"), snoozed: vec![], gone: None, pictured: vec![] }
    }
    fn save(&self, a: &App) {
        a.store().save("pengingat.json", &self.book);
    }
    /// Diperiksa di latar, karena gambarnya bisa berada di disk jaringan.
    fn check_pictures(&self, a: &App) {
        let all: Vec<(u64, String)> = self.book.items.iter().filter_map(|r| Some((r.id, r.image.clone()?))).collect();
        if !all.is_empty() {
            let link = a.link();
            std::thread::spawn(move || {
                let found: Vec<u64> = all.into_iter().filter(|(_, path)| Path::new(path).is_file()).map(|r| r.0).collect();
                link.send(News::Part("pengingat", Box::new(found)));
            });
        }
    }
    fn ring(a: &mut App, r: &Reminder, now: f64) {
        a.announce(
            Alert { page: Some(Page::Reminders), persistent: true, actions: vec![(f("Tunda {0} menit", &[&SNOOZE]), ("pengingat", "tunda", r.id as i64))], ..Alert::new("\u{EA8F}", r.text.clone(), r.interval()) },
            now,
        );
    }

    /// Pengingat yang sedang berbunyi menempati seluruh halaman.
    fn paint_ringing(&self, a: &App, ui: &mut Ui, alert: &Alert, r: Rect) {
        let r = rect(26.0, r.y + 6.0, 648.0, 150.0);
        let p = rect(r.x, r.y, 150.0, 150.0);
        ui.g.fill(p, 16.0, ui.th.soft);
        let id = alert.actions.first().map_or(0, |x| x.1.2) as u64;
        let path = self.book.items.iter().find(|x| x.id == id).and_then(|x| x.image.as_deref());
        match path.and_then(|path| icons::get(&a.link(), "pengingat", path, 320)) {
            Some(pic) => ui.g.picture(&pic, p, 16.0),
            None => ui.glyph("\u{EA8F}", p, 46.0, ui.th.accent_text),
        }
        let side = rect(p.right() + 24.0, r.y, r.w - 174.0, r.h);
        let title = ui.strong(22.0).wrap().top();
        let tall = ui.g.measure(&alert.title, title, side.w).1.min(92.0);
        let y = side.cy() - (tall + 5.0 + 17.3 + 16.0 + 31.0) / 2.0;
        ui.g.paragraph(&alert.title, rect(side.x, y, side.w, tall), title);
        let y = kit::line(ui, &alert.text, side.x, y + tall + 5.0, side.w, ui.dim(13.0)) + 16.0;
        let mut x = kit::primary(ui, side.x, y, &t("Selesai"), Act::Dismiss);
        for (i, (label, _)) in alert.actions.iter().enumerate() {
            x = kit::soft(ui, x + 8.0, y, label, 14.0, Act::Answer(i));
        }
    }
}

/// "Setiap 2 jam, berikutnya 16.05", "Setiap Rabu, 19.00, berikutnya besok 19.00".
pub fn describe(r: &Reminder, now: i64) -> String {
    let next = r.next();
    let when = if day_of(next) == day_of(now) { clock(next) } else { format!("{} {}", day_inline(next, now), clock(next)) };
    f("{0}, berikutnya {1}", &[&r.interval(), &when])
}

impl App {
    /// Menambah pengingat dari luar halamannya, misalnya dari Spotlight.
    pub fn remind(&mut self, q: quick::QuickReminder) {
        self.with::<Reminding>(|r, a| {
            r.book.add(q, local());
            r.save(a);
        });
    }
}

impl Part for Reminding {
    fn name(&self) -> &'static str {
        "pengingat"
    }
    fn page(&self) -> Option<Page> {
        Some(Page::Reminders)
    }
    fn height(&self, a: &App) -> f32 {
        if a.alert.as_ref().is_some_and(|x| x.page == Some(Page::Reminders)) {
            226.0
        } else if self.book.items.is_empty() {
            236.0
        } else {
            (50.0 + 6.0 + 42.0 + 26.0 + self.book.items.len() as f32 * ROW + 14.0).clamp(200.0, 340.0)
        }
    }
    fn spare(&self, a: &App) -> f32 {
        if a.alert.as_ref().is_some_and(|x| x.page == Some(Page::Reminders)) { 6.0 } else if self.book.items.is_empty() { 0.0 } else { 10.0 }
    }

    fn paint(&self, a: &App, ui: &mut Ui, r: Rect) {
        if let Some(alert) = a.alert.as_ref().filter(|x| x.page == Some(Page::Reminders)) {
            return self.paint_ringing(a, ui, alert, r);
        }
        let now = local();
        a.paint_entry(ui, TASK, NEW, &t("Tambah pengingat, misalnya: minum obat setiap 2 jam"), act("tambah", 0));
        let typed = a.field(NEW);
        if !typed.trim().is_empty() {
            let (text, style) = match quick::reminder(typed) {
                Some(q) => (describe(&Reminder::new(q, 0, now), now), ui.plain(13.0)),
                None => (t("Tambahkan jaraknya, misalnya: setiap 2 jam"), ui.dim(13.0)),
            };
            ui.text(&text, rect(TASK.x + 13.0, TASK.bottom() + 4.0, TASK.w - 26.0, 18.0), style);
        }
        let list = rect(TASK.x, TASK.bottom() + 26.0, TASK.w, r.bottom() - TASK.bottom() - 26.0 - 14.0);
        if self.book.items.is_empty() {
            ui.empty(list, &t("Belum ada pengingat berulang"), &t("Tulis pesan dan jaraknya, misalnya setiap 30 menit, setiap hari 21.00, atau setiap senin jam 8."), 16.0);
            return;
        }
        ui.scroll(list, ScrollId::Part("pengingat"), |ui, r| {
            for (i, x) in self.book.items.iter().enumerate() {
                let row = rect(r.x, r.y + i as f32 * ROW, r.w, ROW);
                if ui.over(row) {
                    ui.g.fill(row, 10.0, ui.th.hover);
                }
                let mut at = row.inset(10.0, 0.0);
                kit::switch(ui, at.cut_left(36.0), x.enabled, act("aktif", x.id));
                at.cut_left(12.0);
                kit::icon(ui, at.cut_right(34.0).center(34.0, 30.0), "\u{E74D}", 15.0, &t("Hapus pengingat"), act("hapus", x.id), true);
                let b = at.cut_right(34.0).center(34.0, 30.0);
                let has = self.pictured.contains(&x.id);
                let c = if has { ui.th.accent } else { ui.th.fg };
                ui.icon_button(b, if has { "\u{E8B9}" } else { "\u{EB9F}" }, 15.0, c, &t(if has { "Lepas gambar" } else { "Tambah gambar" }), act("gambar", x.id), true);
                let note = if x.enabled { describe(x, now) } else { f("{0}, mati", &[&x.interval()]) };
                let faded = |t: crate::gfx::Txt| crate::gfx::Txt { color: t.color.fade(if x.enabled { 1.0 } else { 0.6 }), ..t };
                let y = kit::line(ui, &x.text, at.x, row.cy() - 17.6, at.w, faded(ui.plain(14.0)));
                kit::line(ui, &note, at.x, y, at.w, faded(ui.dim(12.5)));
            }
            self.book.items.len() as f32 * ROW
        });
    }

    fn opened(&mut self, a: &mut App, _now: f64) {
        self.check_pictures(a);
    }
    fn closed(&mut self, _a: &mut App, _now: f64) {
        quick::forget();
    }
    fn submit(&mut self, a: &mut App, _field: FieldId, now: f64) {
        self.act(a, "tambah", 0, now);
    }

    fn act(&mut self, a: &mut App, what: &str, n: i64, now: f64) {
        let (id, at) = (n as u64, local());
        match what {
            "tambah" => {
                let Some(q) = quick::reminder(a.field(NEW)) else { return };
                a.set_field(NEW, "");
                self.book.add(q, at);
            }
            "aktif" => {
                let Some(r) = self.book.find(id) else { return };
                (r.enabled, r.last) = (!r.enabled, at);
            }
            "gambar" => {
                let chosen = if self.pictured.contains(&id) {
                    None
                } else {
                    a.hold(true, now);
                    let path = shell::pick_kinds(a.hwnd(), &t("Pilih gambar"), &[(&t("Gambar"), "*.png;*.jpg;*.jpeg;*.bmp")]);
                    let now = a.now();
                    a.release(now);
                    if path.is_none() {
                        return;
                    }
                    path
                };
                self.pictured.retain(|x| *x != id);
                if chosen.is_some() {
                    self.pictured.push(id);
                }
                let Some(r) = self.book.find(id) else { return };
                r.image = chosen;
            }
            "hapus" => {
                let Some(i) = self.book.items.iter().position(|r| r.id == id) else { return };
                let r = self.book.items.remove(i);
                a.offer_undo(f("Dihapus: {0}", &[&r.text]), ("pengingat", "kembalikan", 0), now);
                self.gone = Some(r);
            }
            "kembalikan" => {
                let Some(r) = self.gone.take() else { return };
                self.book.items.push(r);
            }
            "tunda" => {
                self.snoozed.retain(|s| s.0 != id);
                return self.snoozed.push((id, at + SNOOZE * 60));
            }
            _ => return,
        }
        self.save(a);
    }

    fn second(&mut self, a: &mut App, now: f64) {
        let at = local();
        let mut due = self.book.take(at);
        if !due.is_empty() {
            self.save(a);
        }
        let back: Vec<u64> = self.snoozed.iter().filter(|s| s.1 <= at).map(|s| s.0).collect();
        self.snoozed.retain(|s| s.1 > at);
        due.extend(back.into_iter().filter(|id| due.iter().all(|r| r.id != *id)).filter_map(|id| self.book.items.iter().find(|r| r.id == id).cloned()).collect::<Vec<_>>());
        for r in due {
            Reminding::ring(a, &r, now);
        }
    }

    fn heard(&mut self, _a: &mut App, news: Box<dyn Any + Send>, _now: f64) {
        if let Ok(found) = news.downcast::<Vec<u64>>() {
            self.pictured = *found;
        }
    }
}

#[cfg(test)]
impl Reminding {
    pub fn sample(&mut self) {
        let _bahasa = crate::lang::only("id");
        let now = local();
        self.book = Reminders::default();
        for s in ["Berdiri dan regangkan badan setiap 30 menit", "Minum vitamin setiap hari jam 7 pagi", "Cek pesan masuk setiap 2 jam", "senam setiap jumat jam 6", "les piano setiap senin dan kamis jam 4 sore", "minum obat 3 kali sehari"] {
            self.book.add(quick::reminder(s).unwrap(), now);
        }
        self.book.items[2].enabled = false;
        self.pictured = vec![2];
    }
    pub fn empty(&mut self) {
        self.book = Reminders::default();
    }
    pub fn texts(&self) -> Vec<String> {
        self.book.items.iter().map(|r| r.text.clone()).collect()
    }
    /// Peringatan untuk pengingat ke-`i`.
    pub fn alert(&self, a: &mut App, i: usize) {
        Reminding::ring(a, &self.book.items[i], f64::from(1u32 << 20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ditambah_dimatikan_dihapus_dan_diurungkan() {
        let mut a = App::trial("pengingat");
        let items = |a: &App| a.part::<Reminding>().unwrap().book.items.iter().map(|r| (r.text.clone(), r.enabled)).collect::<Vec<_>>();
        a.set_field(NEW, "minum obat");
        a.order(("pengingat", "tambah", 0));
        assert!(items(&a).is_empty() && a.field(NEW) == "minum obat", "tanpa jarak belum bisa disimpan");
        a.set_field(NEW, "minum obat tiap hari jam 8");
        a.with_part("pengingat", |p, a| p.submit(a, NEW, 0.0));
        assert!(items(&a) == [("Minum obat".into(), true)] && a.field(NEW).is_empty());
        a.order(("pengingat", "aktif", 1));
        assert_eq!(items(&a), [("Minum obat".into(), false)]);
        a.order(("pengingat", "hapus", 1));
        assert!(items(&a).is_empty());
        a.order(("pengingat", "kembalikan", 0));
        assert_eq!(items(&a), [("Minum obat".into(), false)]);
        assert_eq!(Reminding::new(a.store()).book.items.len(), 1, "tersimpan di disk");
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn berbunyi_di_halamannya_lalu_ditunda() {
        let mut a = App::trial("pengingat-bunyi");
        let at = local();
        a.with::<Reminding>(|p, a| {
            p.book.add(quick::reminder("berdiri setiap 30 menit").unwrap(), at - 31 * 60);
            p.second(a, 0.0);
            p.second(a, 0.0);
        });
        let alert = a.alert.clone().unwrap();
        assert_eq!((alert.title.as_str(), alert.text.as_str(), alert.page), ("Berdiri", "Setiap 30 menit", Some(Page::Reminders)));
        assert!(a.page == Page::Reminders && a.card().is_none() && a.page_part(Page::Reminders).unwrap().height(&a) == 226.0);
        a.order(alert.actions[0].1);
        a.with::<Reminding>(|p, _| {
            assert!(p.snoozed[0].1 >= at + 600);
            p.snoozed[0].1 = at - 1;
        });
        a.alert = None;
        a.with::<Reminding>(|p, a| p.second(a, 0.0));
        assert!(a.alert.is_some() && a.part::<Reminding>().unwrap().snoozed.is_empty(), "berbunyi lagi setelah ditunda");
        let _ = std::fs::remove_dir_all(a.folder());
    }
}
