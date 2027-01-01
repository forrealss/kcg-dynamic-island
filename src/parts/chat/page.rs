//! Halaman Tanya AI.
use super::{BOX, Chat, FIND, LIST, Listing, MODELS, Seen, rich};
use crate::{
    Act, Field, FieldId,
    app::App,
    core::chat::{self, Entry, Fault, PROVIDERS, State, from_right},
    geom::{Rect, rect},
    gfx::{Gfx, Txt},
    lang::{f, t},
    parts::kit,
    theme::{ORANGE, WHITE},
    ui::{Drawn, Ui},
};

/// Tinggi kolom pertanyaan yang masih satu baris, dan yang paling tinggi.
pub const LEAST: f32 = 44.0;
const MOST: f32 = 112.0;
const LEFT: f32 = 24.0;
const WIDE: f32 = 652.0;
/// Model yang ditampilkan sekaligus.
const MANY: usize = 40;
const TALL: f32 = 430.0;

pub const IDEAS: [&str; 4] = ["Buat ringkasan", "Jelaskan", "Perbaiki tulisannya", "Terjemahkan ke bahasa Inggris"];

fn act(what: &'static str) -> Act {
    act_n(what, 0)
}
fn act_n(what: &'static str, n: usize) -> Act {
    Act::Part("tanya", what, n as i64)
}

/// Teks yang terakhir disalin, dari fitur yang mencatat riwayat salinan.
pub fn last_copied(a: &App) -> Option<String> {
    a.parts.iter().flatten().find_map(|p| p.copied(a)).filter(|_| a.set.clipboard_enabled)
}
/// Ringkasan satu baris.
pub fn preview(text: &str) -> String {
    let line = text.chars().take(400).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() > 160 { line.chars().take(160).collect::<String>() + "…" } else { line }
}

/// Kolom ketik berbaris banyak. `text` daerah tulisannya di dalam kotak `whole`, misalnya untuk menyisakan tempat tombol.
pub fn typebox(a: &App, ui: &mut Ui, whole: Rect, text: Rect, id: FieldId, hint: &str) {
    let (g, focus, empty) = (ui.g, a.focus == Some(id), Field::default());
    let f = a.fields.get(&id).unwrap_or(&empty);
    g.fill(whole, 10.0, ui.th.soft);
    if focus {
        g.frame(whole.inset(0.75, 0.75), 10.0, ui.th.accent, 1.5);
    }
    ui.hit(whole, Act::Focus(id));
    // Jaraknya sama dengan yang dihitung `App` untuk kolom berbaris banyak.
    ui.fields.push(Drawn { id, area: rect(text.x - 13.0, text.y - 9.0, text.w + 26.0, text.h + 18.0), lines: true, size: 14.0, pad: 13.0, tail: 0.0 });
    if f.text.is_empty() {
        ui.text(hint, text, Txt { color: ui.th.faint, ..ui.plain(14.0).top() });
    }
    let Ok(l) = g.layout(&f.text, &ui.plain(14.0).wrap().top(), text.w, 100_000.0) else { return };
    let y = text.y - f.shift;
    g.clip(text.inset(-2.0, 0.0));
    if focus {
        for s in f.selected(&l) {
            g.fill(s.moved(text.x, y), 2.0, ui.th.accent.fade(0.4));
        }
    }
    g.draw(&l, text.x, y, ui.th.fg);
    if focus && a.caret_on() {
        let c = f.caret_box(&l);
        g.fill(rect(text.x + c.x, y + c.y, 1.5, c.h), 0.5, ui.th.accent);
    }
    g.unclip();
}

/// Tombol pilihan kecil; mengembalikan tepi kanannya.
pub fn chip(ui: &mut Ui, x: f32, y: f32, label: &str, chosen: bool, act: Act) -> f32 {
    let style = if chosen { ui.strong(13.0) } else { ui.dim(13.0) };
    let r = rect(x, y, ui.g.width(label, style) + 20.0, 27.0);
    ui.row(r, chosen, act);
    ui.text(label, r, style.center());
    r.right()
}
pub fn soft(ui: &mut Ui, x: f32, y: f32, label: &str, act: Act) -> f32 {
    let r = rect(x, y, ui.g.width(label, ui.plain(13.0)) + 28.0, 31.0);
    ui.soft_button(r, label, act, true);
    r.right()
}
pub fn primary(ui: &mut Ui, x: f32, y: f32, label: &str, act: Act) -> f32 {
    let r = rect(x, y, ui.g.width(label, ui.strong(13.0)) + 32.0, 31.0);
    ui.primary_button(r, label, act);
    r.right()
}

/// Daerah tulisan di dalam kolom pertanyaan; di kanannya ada tombol kirim.
fn room(composer: Rect) -> Rect {
    rect(composer.x + 13.0, composer.y + 12.5, composer.w - 13.0 - 48.0, composer.h - 25.0)
}
fn wrapped(g: &Gfx, text: &str, size: f32, w: f32) -> f32 {
    g.measure(text, Txt::new(size, WHITE).wrap(), w).1
}

impl Chat {
    fn talking(&self) -> bool {
        !self.talk.entries.is_empty()
    }
    /// Menunggu kata pertamanya, dan tulisannya berdenyut.
    pub(super) fn thinking(&self) -> bool {
        self.lively && self.talk.last().is_some_and(|e| e.state == State::Waiting)
    }

    /// Menyesuaikan tinggi kolom pertanyaan dengan isinya.
    pub(super) fn fit(&mut self, a: &mut App) {
        let text = a.field(BOX).to_owned();
        let r = room(rect(0.0, 0.0, WIDE, 0.0));
        let Ok(l) = a.gfx().layout(&text, &Txt::new(14.0, WHITE).wrap().top(), r.w, 100_000.0) else { return };
        let tall = a.gfx().measure(&text, Txt::new(14.0, WHITE).wrap(), r.w).1;
        self.box_h = (tall + 25.0).ceil().clamp(LEAST, MOST);
        if let Some(f) = a.fields.get_mut(&BOX) {
            let view = self.box_h - 25.0;
            f.shift = f.shift.min((tall - view).max(0.0));
            f.follow(&l, r.w, view, true);
        }
    }

    pub(super) fn page_height(&self, a: &App) -> f32 {
        if self.choosing {
            if self.long_list(a) {
                return 424.0;
            }
            let g = a.gfx();
            let p = chat::provider(a.set.chat_provider);
            let list = if !self.ready(&a.set) {
                6.0 + wrapped(g, &f("Belum ada API key untuk {0}.", &[&p.name]), 14.0, WIDE - 4.0) + 12.0 + 31.0
            } else if let Listing::Ready(_) = self.lists[p.id as usize] {
                self.found(a).len() as f32 * 38.0
            } else {
                6.0 + wrapped(g, &self.list_note(a), 13.0, WIDE - 4.0)
            };
            return (50.0 + 2.0 + 40.0 + 35.0 + list + 14.0).clamp(208.0, 424.0).ceil();
        }
        if self.talking() {
            return TALL;
        }
        if !self.ready(&a.set) {
            return 218.0;
        }
        50.0 + 2.0 + 40.0 + if last_copied(a).is_some() { 126.0 } else { 28.0 } + 10.0 + self.box_h.max(45.0) + 14.0
    }

    pub(super) fn paint_page(&self, a: &App, ui: &mut Ui, r: Rect) {
        let (ready, fg) = (self.ready(&a.set), ui.th.fg);
        let top = rect(LEFT - 8.0, r.y + 2.0, WIDE + 14.0, 34.0);
        let name = if ready { chat::model(&a.set).name } else { chat::provider(a.set.chat_provider).name.into() };
        let w = ui.g.width(&name, ui.strong(14.0)).min(380.0);
        let picker = rect(top.x, top.y, w + 39.0, 34.0);
        ui.row(picker, false, act("pilih"));
        ui.tip(picker, t("Ganti penyedia atau model"), false);
        ui.text(&name, rect(picker.x + 10.0, picker.y, w + 1.0, 34.0), ui.strong(14.0));
        ui.glyph(if self.choosing { "\u{E70E}" } else { "\u{E70D}" }, rect(picker.right() - 20.0, picker.y + 2.0, 10.0, 32.0), 10.0, fg);
        if self.talking() && !self.choosing {
            ui.icon_button(rect(top.right() - 34.0, top.y + 2.0, 34.0, 30.0), "\u{E710}", 15.0, fg, &t("Obrolan baru"), act("baru"), true);
        }

        let mut body = rect(LEFT, r.y + 42.0, WIDE, r.h - 42.0 - 14.0);
        if self.choosing {
            return self.paint_models(a, ui, body);
        }
        if ready {
            let composer = body.cut_bottom(self.box_h);
            body.cut_bottom(10.0);
            typebox(a, ui, composer, room(composer), BOX, &t("Tulis pertanyaan"));
            let (busy, accent) = (self.talk.busy(), ui.th.accent);
            let send = rect(composer.right() - 40.0, composer.bottom() - 37.0, 34.0, 30.0);
            ui.icon_button(send, if busy { "\u{EE95}" } else { "\u{E724}" }, 15.0, accent, &t(if busy { "Hentikan jawaban" } else { "Kirim" }), act("kirim"), busy || !a.field(BOX).trim().is_empty());
        }
        if self.talking() {
            // Batang gulirnya berada di sebelah isinya.
            ui.scroll(rect(body.x, body.y, body.w + 12.0, body.h), LIST, |ui, r| self.list(a, ui.g, Some((ui, body)), rect(r.x, r.y, WIDE, r.h)));
        } else if ready {
            self.paint_start(a, ui, body);
        } else {
            self.paint_no_key(a, ui, body);
        }
    }

    fn paint_start(&self, a: &App, ui: &mut Ui, r: Rect) {
        let about = t("Tanya apa saja. Obrolan ini hanya ada di memori dan hilang saat HanzDeck ditutup.");
        let (x, w, dim) = (r.x + 2.0, r.w - 2.0, ui.dim(13.0));
        let tall = wrapped(ui.g, &about, 13.0, w);
        ui.text(&about, rect(x, r.y + 2.0, w, tall), dim.wrap().top());
        let Some(copied) = last_copied(a) else { return };
        let y = r.y + 2.0 + tall + 14.0;
        ui.text(&t("Dengan teks yang terakhir disalin:"), rect(x, y, w, 18.0), dim);
        ui.text(&preview(&copied), rect(x, y + 20.0, w, 18.0), ui.plain(13.0));
        let (mut at, mut y) = (x, y + 47.0);
        for (i, idea) in IDEAS.into_iter().enumerate() {
            let label = t(idea);
            if at > x && at + ui.g.width(&label, ui.plain(13.0)) + 28.0 > r.right() {
                (at, y) = (x, y + 37.0);
            }
            at = soft(ui, at, y, &label, act_n("gagasan", i)) + 8.0;
        }
    }
    fn paint_no_key(&self, a: &App, ui: &mut Ui, r: Rect) {
        let name = chat::provider(a.set.chat_provider).name;
        let (x, w) = (r.x + 2.0, r.w - 2.0);
        let about = t("Buat kuncinya di situs penyedia, lalu tempel di pengaturan. Pemakaian ditagih penyedia ke akun Anda.");
        let tall = wrapped(ui.g, &about, 13.0, w);
        let y = r.cy() - (20.0 + 5.0 + tall + 14.0 + 31.0) / 2.0;
        ui.text(&f("Tanya AI butuh API key {0}", &[&name]), rect(x, y, w, 20.0), ui.strong(15.0));
        ui.text(&about, rect(x, y + 25.0, w, tall), ui.dim(13.0).wrap().top());
        let y = y + 25.0 + tall + 14.0;
        let at = primary(ui, x, y, &t("Masukkan API key"), act("pengaturan"));
        soft(ui, at + 8.0, y, &f("Buka situs {0}", &[&name]), act("buat-kunci"));
    }

    // ---------------------------------------------------------------- penyedia dan model

    /// Keterangan saat tidak ada model yang bisa ditampilkan.
    fn list_note(&self, a: &App) -> String {
        match &self.lists[a.set.chat_provider as usize] {
            Listing::Ready(_) => t("Tidak ada model dengan nama itu."),
            Listing::Failed(fault) => chat::explain(*fault, chat::provider(a.set.chat_provider).name, ""),
            _ => t("Mengambil daftar model."),
        }
    }
    fn paint_models(&self, a: &App, ui: &mut Ui, mut r: Rect) {
        let now = chat::provider(a.set.chat_provider);
        let mut x = r.x - 2.0;
        for (i, p) in PROVIDERS.iter().enumerate() {
            x = chip(ui, x, r.y, p.name, p.id == now.id, act_n("penyedia", i));
        }
        r.cut_top(35.0);
        if !self.ready(&a.set) {
            let text = f("Belum ada API key untuk {0}.", &[&now.name]);
            let tall = wrapped(ui.g, &text, 14.0, r.w - 4.0);
            ui.text(&text, rect(r.x + 2.0, r.y + 6.0, r.w - 4.0, tall), ui.plain(14.0).wrap().top());
            primary(ui, r.x, r.y + 18.0 + tall, &t("Masukkan API key"), act("pengaturan"));
            return;
        }
        if self.long_list(a) {
            a.paint_field(ui, r.cut_top(38.0), FIND, &t("Cari model"), false);
            r.cut_top(6.0);
        }
        let found = self.found(a);
        if found.is_empty() {
            let note = self.list_note(a);
            return ui.text(&note, rect(r.x + 2.0, r.y + 6.0, r.w - 4.0, r.h - 6.0), ui.dim(13.0).wrap().top());
        }
        let current = chat::model(&a.set).id;
        ui.scroll(rect(r.x, r.y, r.w + 12.0, r.h), MODELS, |ui, r| {
            let mut y = r.y;
            for (i, m) in found.iter().take(MANY).enumerate() {
                let row = rect(r.x, y, WIDE, 38.0);
                ui.row(row, false, act_n("model", i));
                let mut inside = rect(row.x + 10.0, row.y, row.w - 20.0, row.h);
                let tick = inside.cut_right(15.0);
                inside.cut_right(12.0);
                if m.id == current {
                    ui.glyph("\u{E73E}", rect(tick.x, tick.y, 13.0, tick.h), 13.0, ui.th.accent);
                }
                if m.id != m.name {
                    let w = ui.g.width(&m.id, ui.dim(12.0)).min(240.0);
                    ui.text(&m.id, inside.cut_right(w + 1.0), ui.dim(12.0));
                    inside.cut_right(12.0);
                }
                ui.text(&m.name, inside, ui.plain(14.0));
                y += 38.0;
            }
            if found.len() > MANY {
                ui.text(&f("{0} model lain. Ketik untuk mencari.", &[&(found.len() - MANY)]), rect(r.x + 10.0, y + 8.0, WIDE - 20.0, 17.0), ui.dim(12.0));
                y += 29.0;
            }
            y - r.y
        });
    }

    // ---------------------------------------------------------------- percakapan

    /// Menata yang belum ditata; jawaban yang bertambah hanya ditata ulang bagian akhirnya.
    fn lay(&self, g: &Gfx) {
        let mut seen = self.seen.borrow_mut();
        seen.truncate(self.talk.entries.len());
        for (i, e) in self.talk.entries.iter().enumerate() {
            if seen.get(i).is_none_or(|s| s.id != e.id) {
                seen.truncate(i);
                let question = rich::lay(g, &rich::plain(&e.question), Txt::new(14.0, WHITE), 20.0, 434.0, Some(200.0), from_right(&e.question));
                seen.push(Seen { id: e.id, long: 0, question, answer: rich::Rich::default() });
            }
            let s = &mut seen[i];
            if s.long != e.answer.len() {
                s.answer.update(g, &e.answer, WIDE);
                s.long = e.answer.len();
            }
        }
    }

    /// Menggambar percakapannya, atau hanya mengukurnya; mengembalikan tingginya. `view` daerah yang terlihat.
    fn list(&self, a: &App, g: &Gfx, mut ui: Option<(&mut Ui, Rect)>, r: Rect) -> f32 {
        self.lay(g);
        let seen = self.seen.borrow();
        let mut y = r.y;
        for (i, (e, s)) in self.talk.entries.iter().zip(seen.iter()).enumerate() {
            y += if i == 0 { 0.0 } else { 16.0 };
            let (w, h) = s.question.as_ref().map_or((0.0, 20.0), |q| (q.w, q.h));
            if let (Some((ui, _)), Some(q)) = (&mut ui, &s.question) {
                let bubble = rect(r.right() - w - 27.0, y, w + 27.0, h + 17.0);
                ui.g.fill(bubble, 14.0, ui.th.soft);
                // Tulisan dari kanan ke kiri menempel di tepi kanan kotak tatanannya, yang selebar 434.
                let x = if from_right(&e.question) { bubble.right() - 13.0 - 434.0 } else { bubble.x + 13.0 };
                q.paint(ui, x, bubble.y + 8.0, ui.th.fg, |_| act(""));
            }
            y += h + 17.0 + 12.0;
            if e.state == State::Waiting {
                if let Some((ui, _)) = &mut ui {
                    // Berdenyut pelan selama menunggu.
                    let t = ((a.now() - self.waiting) / 800.0) as f32 % 2.0;
                    let calm = if self.lively { 1.0 - 0.55 * if t < 1.0 { t } else { 2.0 - t } } else { 1.0 };
                    let style = ui.dim(13.0);
                    ui.text(&f("{0} sedang berpikir", &[&e.model]), rect(r.x, y, r.w, 18.0), Txt { color: style.color.fade(calm), ..style });
                }
                y += 18.0;
                continue;
            }
            if let Some((ui, view)) = &mut ui {
                let code = |block: usize| i * 1000 + block;
                let done = |block: usize| self.copied.is_some_and(|c| c.0 == -1 - code(block) as i64);
                s.answer.paint(ui, r.x, y, *view, |b| act_n("salin-kode", code(b)), |b, n| act_n("tautan", i * 1_000_000 + b * 1000 + n), done);
            }
            y += s.answer.tall;
            if e.state == State::Failed {
                y = self.problem(a, g, ui.as_mut().map(|u| &mut *u.0), e, rect(r.x, y + if e.answer.is_empty() { 0.0 } else { 10.0 }, r.w, 0.0));
            }
            if !e.busy() && !e.answer.is_empty() {
                if let Some((ui, _)) = &mut ui {
                    self.footer(ui, i, e, rect(r.x - 8.0, y + 4.0, r.w + 8.0, 26.0));
                }
                y += 30.0;
            }
        }
        y - r.y
    }

    fn footer(&self, ui: &mut Ui, i: usize, e: &Entry, mut r: Rect) {
        let fg = ui.th.fg;
        let done = self.copied.is_some_and(|c| c.0 == i as i64);
        kit::copy(ui, r.cut_left(26.0), 11.0, fg, done, act_n("salin", i), true);
        if i + 1 == self.talk.entries.len() && e.state != State::Failed {
            ui.icon_button(r.cut_left(26.0), "\u{E72C}", 11.0, fg, &t("Jawab ulang"), act("ulang"), true);
        }
        r.cut_left(6.0);
        let name = if e.state == State::Stopped { f("{0}, dihentikan", &[&e.model]) } else { e.model.clone() };
        ui.text(&name, r, ui.dim(12.0));
    }

    /// Penjelasan dan jalan keluar untuk jawaban yang gagal; mengembalikan tepi bawahnya.
    fn problem(&self, a: &App, g: &Gfx, mut ui: Option<&mut Ui>, e: &Entry, r: Rect) -> f32 {
        let p = chat::provider(a.set.chat_provider);
        let (x, w, fault) = (r.x + 23.0, r.w - 23.0, e.failure.fault);
        let text = rich::lay(g, &rich::plain(&chat::explain(fault, p.name, &e.model)), Txt::new(14.0, WHITE), 20.0, w, None, false);
        if let (Some(ui), Some(text)) = (&mut ui, &text) {
            ui.glyph("\u{E7BA}", rect(r.x, r.y + 3.0, 14.0, 14.0), 14.0, ORANGE);
            text.paint(ui, x, r.y, ui.th.fg, |_| act(""));
        }
        let mut y = r.y + text.map_or(20.0, |t| t.h);
        if !e.failure.detail.is_empty() && matches!(fault, Fault::Unknown | Fault::Forbidden) {
            let h = wrapped(g, &e.failure.detail, 12.0, w).min(64.0);
            if let Some(ui) = &mut ui {
                let r = rect(x, y + 3.0, w, h);
                ui.g.clip(r);
                ui.text(&e.failure.detail, r, ui.dim(12.0).wrap().top());
                ui.g.unclip();
            }
            y += 3.0 + h;
        }
        if self.talk.last().is_none_or(|l| l.id != e.id) {
            return y;
        }
        let fix = match fault {
            Fault::BadKey => Some((t("Ganti API key"), "pengaturan")),
            Fault::NoCredit => Some((f("Buka situs {0}", &[&p.name]), "tagihan")),
            Fault::NoModel | Fault::Forbidden => Some((t("Pilih model"), "ganti-model")),
            Fault::TooLong => Some((t("Obrolan baru"), "hapus-obrolan")),
            _ => None,
        };
        if fix.is_none() && fault == Fault::CutOff {
            return y;
        }
        if let Some(ui) = &mut ui {
            let mut at = x;
            if let Some((label, what)) = fix {
                at = soft(ui, at, y + 9.0, &label, act(what)) + 8.0;
            }
            if fault != Fault::CutOff {
                soft(ui, at, y + 9.0, &t("Coba lagi"), act("ulang"));
            }
        }
        y + 40.0
    }

    /// Mengikuti jawaban yang bertambah, kecuali pengguna sedang menggulir ke atas.
    pub(super) fn scroll(&mut self, a: &mut App) {
        if !self.talking() {
            return;
        }
        let view = TALL - 50.0 - 42.0 - 14.0 - if self.ready(&a.set) { self.box_h + 10.0 } else { 0.0 };
        let most = (self.list(a, a.gfx(), None, rect(0.0, 0.0, WIDE, 0.0)) - view).max(0.0);
        let at = a.scrolled_to(LIST);
        if (at - self.at).abs() > 0.5 {
            self.follow = at >= most - 12.0;
        }
        self.at = if self.follow { most } else { at.min(most) };
        if (self.at - at).abs() > 0.5 {
            a.scroll_to(LIST, self.at);
        }
    }
}

/// Keadaan karangan untuk memotret halamannya, sama dengan contoh di versi C#.
#[cfg(test)]
pub const SHOTS: [(&str, crate::Page, fn(&mut App)); 11] = {
    use crate::Page::Chat as Ask;
    fn on(a: &mut App, f: impl FnOnce(&mut Chat, &mut App)) {
        a.with_part("tanya", |p, a| {
            if let Some(c) = (p as &mut dyn std::any::Any).downcast_mut::<Chat>() {
                c.sample(a);
                f(c, a);
            }
        });
    }
    [
        ("tanya-tanpa-kunci", Ask, |a| on(a, |c, _| c.has.set([Some(false); 4]))),
        ("tanya-mulai", Ask, |a| on(a, |_, _| {})),
        ("tanya-mengetik", Ask, |a| {
            on(a, |c, a| {
                a.set_field(BOX, "Pertanyaan pertama\nbaris kedua\nbaris ketiga");
                c.fit(a);
            });
        }),
        ("tanya-menunggu", Ask, |a| {
            on(a, |c, a| {
                a.set_field(BOX, "");
                c.fit(a);
                c.ask_sample();
            });
        }),
        ("tanya-jawaban", Ask, |a| {
            on(a, |c, _| {
                c.ask_sample();
                c.answer_sample();
            });
        }),
        ("tanya-gagal", Ask, |a| {
            on(a, |c, _| {
                c.ask_sample();
                c.answer_sample();
                c.talk.ask("Kalau berkasnya 10 GB?", "Claude Opus 5.6");
                c.talk.fail(Fault::NoCredit.into());
            });
        }),
        ("tanya-lain", Ask, |a| {
            on(a, |c, _| {
                c.talk.ask("Coba semua bentuknya", "Claude Opus 5.6");
                c.talk.append("## Judul *miring*\n> Kutipan yang agak panjang supaya terlihat turun barisnya, dan tetap menjorok di baris keduanya juga, seperti seharusnya.\n\n---\n\n12. Nomor dua angka\n  - anak butir dengan `kode`\n\nParagraf dengan **tebal**, *miring*, dan https://contoh.id/alamat-panjang.");
                c.talk.stop();
                c.talk.ask(&"Pertanyaan yang sangat panjang dan berulang. ".repeat(40), "Claude Opus 5.6");
                c.talk.fail(chat::Failure { fault: Fault::Unknown, detail: "max_tokens: 99999 > 64000, which is the maximum allowed number of output tokens".into() });
            });
        }),
        ("tanya-arab", Ask, |a| {
            on(a, |c, _| {
                c.talk.ask("ما هي القراءة؟", "Claude Opus 5.6");
                c.talk.append("القراءة مهارة أساسية **مهمة** جدًا.\n\n- أولًا: افتح الملف\n- ثانيًا: اقرأ كل سطر\n\n1. النهاية");
                c.talk.finish();
            });
        }),
        ("tanya-model", Ask, |a| on(a, |c, _| c.choosing = true)),
        ("tanya-model-banyak", Ask, |a| {
            a.set.chat_provider = crate::settings::ChatProvider::OpenRouter;
            on(a, |c, _| c.choosing = true);
        }),
        ("tanya-model-tanpa-kunci", Ask, |a| {
            a.set.chat_provider = crate::settings::ChatProvider::Gemini;
            on(a, |c, _| c.choosing = true);
            a.set.chat_provider = crate::settings::ChatProvider::Gemini;
        }),
    ]
};

#[cfg(test)]
impl Chat {
    /// Kembali kosong, dengan kunci dan daftar model karangan.
    pub fn sample(&mut self, a: &mut App) {
        let model = |id: String, name: String| chat::Model { id, name };
        self.has.set([Some(true), Some(false), Some(false), Some(true)]);
        self.lists[0] = Listing::Ready([("claude-fable-5-2", "Claude Fable 5.2"), ("claude-opus-5-6", "Claude Opus 5.6"), ("claude-sonnet-5-6", "Claude Sonnet 5.6"), ("claude-haiku-5-5", "Claude Haiku 5.5")].map(|m| model(m.0.into(), m.1.into())).into());
        self.lists[3] = Listing::Ready((0..60).map(|i| model(format!("contoh/model-{i}"), format!("Model Contoh {i}"))).collect());
        (self.choosing, self.lively, self.follow, self.at) = (false, false, true, 0.0);
        self.talk.clear();
        a.scroll_to(LIST, 0.0);
    }
    pub fn ask_sample(&mut self) {
        self.talk.ask("Bagaimana cara membaca berkas teks baris demi baris di C#? Jelaskan singkat.", "Claude Opus 5.6");
    }
    fn answer_sample(&mut self) {
        self.talk.append(
            "Pakai **`File.ReadLines`**. Berkas dibaca bertahap, jadi memori tetap hemat walau isinya besar.\n\n\
             ```csharp\nforeach (string baris in File.ReadLines(\"catatan.txt\"))\n    Console.WriteLine(baris);\n```\n\n\
             Pilihan lain:\n\n- `ReadAllLines` memuat semuanya sekaligus, cocok untuk berkas kecil.\n- `ReadLinesAsync` tidak menahan tampilan aplikasi.\n\
             1. Rinciannya ada di [dokumentasi .NET](https://learn.microsoft.com/dotnet).",
        );
        self.talk.finish();
    }
}
