//! Tata letak dan gambar jendela Pengaturan. Jaraknya mengikuti `SettingsWindow.xaml` dan `SettingsPair.cs` versi C#.
use super::{look::*, *};

const FIND: &str = if cfg!(target_os = "macos") { "\u{2318}F" } else { "Ctrl+F" };
/// Jarak isi kartu dari garis tepinya: samping, lalu atas dan bawah.
const PAD: (f32, f32) = (17.0, 4.0);
/// Jarak paling sedikit antara nama dan kontrolnya.
const GAP: f32 = 18.0;
const BAR: f32 = 10.0;
const COMBO: f32 = 33.0;
/// Lebar kolom rahasia, dan lebar terbanyak keterangan di depan tombol.
const SECRET: f32 = 196.0;
const SAID: f32 = 190.0;
const CHOSEN: f32 = 200.0;
/// Jarak tulisan dari tepi kolom ketik, termasuk garis tepinya.
const INSET: (f32, f32) = (13.0, 7.0);

/// Tempat satu baris, dihitung dari sudut kiri atas halamannya.
struct Spot {
    at: Rect,
    /// Garis pemisah di atasnya.
    line: bool,
    /// Kartu yang dibuka judul ini.
    sheet: Rect,
    cap: Cap,
    edit: Rect,
}
/// Nama sebuah baris dan keterangan di bawahnya: kotaknya, lebar yang di depannya, lalu tinggi nama dan keterangannya.
#[derive(Default, Clone, Copy)]
struct Cap {
    at: Rect,
    lead: f32,
    name: f32,
    note: f32,
}

/// Lebar isi halaman di ruang selebar ini.
fn page(w: f32) -> f32 {
    (w - 52.0).min(836.0)
}

/// Menaruh bagian-bagian dari kiri ke kanan dan turun baris bila tidak muat, seperti `WrapPanel`.
/// Tiap bagian berisi jarak di kirinya, lebar, jarak di kanannya, dan tinggi.
fn flow(px: Grid, parts: &[[f32; 4]], room: f32) -> (Vec<Rect>, (f32, f32)) {
    let mut all: Vec<Rect> = vec![];
    let (mut x, mut y, mut tall, mut wide, mut from) = (0.0, 0.0, 0.0f32, 0.0f32, 0);
    for [left, w, right, h] in parts.iter().copied() {
        if x > 0.0 && x + left + w + right > room {
            all[from..].iter_mut().for_each(|r| r.y = y + px.mid(tall, r.h));
            (x, y, tall, from) = (0.0, y + tall, 0.0, all.len());
        }
        all.push(rect(x + left, 0.0, w, h));
        x += left + w + right;
        (tall, wide) = (tall.max(h), wide.max(x));
    }
    all[from..].iter_mut().for_each(|r| r.y = y + px.mid(tall, r.h));
    (all, (wide, y + tall))
}

fn parts(p: &Paper, item: &Item) -> Vec<[f32; 4]> {
    let said = |text: &str, t: Txt, most: f32, right: f32| {
        let (w, h) = p.size(text, t, 0.0);
        [0.0, w.min(most), right, h]
    };
    let mut all = match &item.value {
        Some(Value::Chosen(text)) => vec![said(text, word(14.0, WHITE), CHOSEN, 10.0)],
        Some(Value::State(text)) => vec![said(text, word(12.5, WHITE), f32::MAX, 12.0)],
        None => vec![],
    };
    let buttons: &[(&'static str, Action)] = match &item.editor {
        Editor::Press { label, .. } => {
            all.push([0.0, p.wide(label), 0.0, TALL]);
            &[]
        }
        Editor::Said(text, buttons) => {
            all.push(said(text, word(14.0, WHITE), SAID, 10.0));
            buttons
        }
        Editor::Secret { buttons, .. } => {
            all.push([0.0, SECRET, 8.0, COMBO]);
            buttons
        }
        Editor::Listed { .. } => {
            all.extend([[4.0, p.wide(TRASH), 0.0, TALL], [12.0, SWITCH.0, 0.0, SWITCH.1]]);
            &[]
        }
        Editor::Buttons(buttons) => buttons,
        _ => &[],
    };
    all.extend(buttons.iter().enumerate().map(|(n, (label, _))| [if *label == TRASH { 4.0 } else if n > 0 { 8.0 } else { 0.0 }, p.wide(label), 0.0, TALL]));
    all
}

/// Lebar tulisan nilai penggeser. Tetap selama digeser, supaya penggesernya tidak ikut bergerak.
fn value_width(p: &Paper, (min, max, value): (i32, i32, i32), show: fn(i32) -> String, least: f32) -> f32 {
    let widest = [min, max, value].iter().map(|v| p.g.measure(&show(*v), word(13.0, WHITE), 1000.0).0).fold(0.0, f32::max) + 10.0;
    p.px.at(widest.max(least).max(62.0))
}

fn editor_size(p: &Paper, item: &Item, room: f32) -> (f32, f32) {
    match &item.editor {
        Editor::Switch { .. } | Editor::Turn { .. } | Editor::Startup(_) => SWITCH,
        Editor::Choice { options, now } => {
            let text = now.and_then(|n| options.get(n)).map_or("", |o| &o.0);
            let (w, h) = p.size(text, word(13.5, WHITE).wrap(), room.min(320.0) - 43.0);
            ((w + 43.0).clamp(222.0, 320.0), (h + 12.0).max(COMBO))
        }
        Editor::Range { min, max, value, show, least, .. } => (SLIDER.0 + 6.0 + value_width(p, (*min, *max, *value), *show, *least), SWITCH.1),
        Editor::Accent(_) => (200.0, 34.0),
        Editor::Color { .. } => {
            let (_, (w, h)) = swatches(p, room);
            (w, h + 6.0 + COMBO)
        }
        Editor::Entry { .. } => (260.0, COMBO),
        Editor::Drawn { wide, tall, .. } => (*wide, tall(p, *wide)),
        // Tempat kontrolnya diisi tulisan kosong, yang tetap setinggi satu baris.
        Editor::None => (0.0, p.size("", word(14.0, WHITE), 0.0).1),
        _ => flow(p.px, &parts(p, item), room).1,
    }
}
fn swatches(p: &Paper, room: f32) -> (Vec<Rect>, (f32, f32)) {
    flow(p.px, &[[0.0, 42.0, 2.0, 34.0]; BACK.len()], room.min(356.0))
}

fn caption(p: &Paper, item: &Item, room: f32) -> Cap {
    let (lead, tall) = if item.grip.is_some() { (23.0, 26.0) } else if item.icon.is_some() { (42.0, 32.0) } else if item.dot.is_some() { (20.0, 10.0) } else { (0.0, 0.0) };
    let (about, name) = (item.about(), word(14.0, WHITE).wrap());
    let name = p.size(&item.label, if about.is_some() { name.bold() } else { name }, room - lead).1;
    let note = about.map_or(0.0, |n| p.size(n, word(12.5, WHITE).wrap(), room - lead).1 + 2.0);
    Cap { at: rect(0.0, 0.0, room, (name + note).max(tall)), lead, name, note }
}

/// Nama di kiri dan kontrol di kanan. Kontrol yang lebar pindah ke bawah namanya di jendela yang sempit.
fn pair(p: &Paper, item: &Item, w: f32) -> (f32, Cap, Rect) {
    let (ew, eh) = editor_size(p, item, w);
    let stack = ew > w - 155.0 && ew > w * 0.55;
    let mut cap = caption(p, item, if stack { w } else { (w - ew - GAP).max(0.0) });
    let tall = if stack { cap.at.h + 27.0 + eh } else { (cap.at.h + 18.0).max(eh + 14.0) }.max(48.0);
    cap.at.y = if stack { 9.0 } else { p.px.mid(tall, cap.at.h) };
    let edit = if stack { rect(0.0, 16.0 + cap.at.h, ew, eh) } else { rect((w - ew).max(0.0), p.px.mid(tall, eh), ew, eh) };
    (tall, cap, edit)
}

impl Options {
    /// Tempat semua baris di halaman selebar ini, dan tinggi seluruhnya.
    fn plan(&self, p: &Paper, rows: &[Row], w: f32) -> (Vec<Spot>, f32) {
        let line = p.line();
        let (x, inner) = (PAD.0 + line, w - (PAD.0 + line) * 2.0);
        let (mut all, mut y, mut open, mut filled): (Vec<Spot>, f32, Option<usize>, bool) = (vec![], 0.0, None, false);
        let close = |all: &mut Vec<Spot>, open: Option<usize>, y: &mut f32| {
            if let Some(n) = open {
                *y += PAD.1 + line;
                all[n].sheet.h = *y - all[n].sheet.y;
            }
        };
        for (i, row) in rows.iter().enumerate() {
            let mut spot = Spot { at: rect(x, y, inner, 0.0), line: false, sheet: Rect::default(), cap: Cap::default(), edit: Rect::default() };
            let wrapped = |text: &str, size: f32, room: f32| p.size(text, word(size, WHITE).wrap(), room).1;
            match row {
                Row::Preview => {
                    spot.at = rect(0.0, y, w, 106.0);
                    y += 122.0;
                }
                Row::Header(title) => {
                    let first = open.is_none();
                    close(&mut all, open, &mut y);
                    spot.at = rect(3.0, y, w - 3.0, 0.0);
                    // Judul pertama yang sama dengan judul halamannya tidak perlu diulang.
                    if !first || *title != SECTIONS[self.section].title {
                        spot.at.y += if first { 0.0 } else { 22.0 };
                        spot.at.h = p.size(&t(title), word(16.0, WHITE).bold().wrap(), w - 3.0).1;
                        y = spot.at.bottom() + 9.0;
                    }
                    spot.sheet = rect(0.0, y, w, 0.0);
                    y += line + PAD.1;
                    (open, filled) = (Some(i), false);
                }
                Row::Note(text) => {
                    let top = if filled { 0.0 } else { 9.0 };
                    spot.at = rect(x, y + top, inner.min(620.0), wrapped(text, 12.5, inner.min(620.0)));
                    y = spot.at.bottom() + 11.0;
                }
                Row::Reply(text) if text.is_empty() => {}
                // Keduanya sedikit masuk ke baris di atasnya.
                Row::Warn(text) | Row::Reply(text) => {
                    let up = if matches!(row, Row::Warn(_)) { 6.0 } else { 4.0 };
                    spot.at = rect(x, y - up, inner, wrapped(text, 12.5, inner));
                    y = spot.at.bottom() + 8.0;
                }
                Row::Plain(text) => {
                    spot.at.h = wrapped(&t(text), 14.0, inner);
                    y = spot.at.bottom();
                }
                Row::Item(item) => {
                    // Isi kolomnya selagi diketik, yang tingginya mengikuti isinya.
                    let live = |now: &str| (self.typing == Some(Typing::Row(i))).then(|| self.field.text.clone()).unwrap_or_else(|| now.to_owned());
                    let box_tall = |now: &str| (p.g.measure(&live(now), entry_text(WHITE, true), inner - INSET.0 * 2.0).1 + INSET.1 * 2.0).ceil();
                    match &item.editor {
                        Editor::Lines { now, .. } => spot.at.h = box_tall(now).max(130.0),
                        Editor::Text { now, .. } => {
                            let name = wrapped(&item.label, 14.0, inner);
                            spot.cap.name = name;
                            spot.edit = rect(0.0, name + 10.0, inner, box_tall(now).clamp(74.0, 160.0));
                            spot.at.h = spot.edit.bottom() + 10.0;
                        }
                        Editor::Ask { said, .. } => {
                            spot.cap.note = wrapped(said, 12.5, inner);
                            spot.at.h = 10.0 + COMBO + 6.0 + spot.cap.note + 4.0;
                        }
                        Editor::Drawn { wide, tall, .. } if *wide == 0.0 => spot.at.h = tall(p, inner),
                        // Isi daftar pendek tanpa garis pemisah.
                        _ if item.plain => {
                            let (w, h) = flow(p.px, &parts(p, item), inner).1;
                            spot.at.h = 40.0;
                            spot.cap.name = p.size(&item.label, word(14.0, WHITE), 0.0).1;
                            spot.cap.at = rect(0.0, p.px.mid(40.0, spot.cap.name), inner - w, spot.cap.name);
                            spot.edit = rect(inner - w, p.px.mid(40.0, h), w, h);
                        }
                        _ => {
                            spot.line = filled;
                            spot.at.y += item.gap + if filled { line } else { 0.0 };
                            (spot.at.h, spot.cap, spot.edit) = pair(p, item, inner);
                        }
                    }
                    y = spot.at.bottom() + item.gap;
                }
            }
            filled |= !matches!(row, Row::Preview | Row::Header(_));
            all.push(spot);
        }
        close(&mut all, open, &mut y);
        (all, y + 24.0)
    }

    // ---------------------------------------------------------------- jendela

    /// `k` skala layarnya.
    pub(super) fn draw(&mut self, app: &App, s: &Surface, k: f32, now: f64) -> crate::gfx::Result<()> {
        let g = app.gfx();
        let look = Look::of(&app.th, hex(&app.set.accent));
        g.begin(s)?;
        g.place(k, 0.0, 0.0);
        self.hits.clear();
        self.entries.clear();
        self.watch.borrow_mut().clear();
        (self.again, self.gaze) = (f64::MAX, None);
        self.wide = s.w as f32 / k;
        let all = rect(0.0, 0.0, self.wide, s.h as f32 / k);
        let busy = self.menu.is_some() || self.sort.is_some() || self.pulled.is_some();
        let p = Paper { mouse: self.mouse.filter(|_| !busy), ..self.paper(g, &look, k, all) };
        g.sweep(all, 0.0, &[look.desk.0, look.desk.1], 65.0);
        let mut main = all;
        let side = main.cut_left(self.rail_width());
        self.draw_side(app, &p, side, now);
        g.shine(main, (main.x + main.w * 0.84, main.h * -0.08), (main.w * 0.68, main.h * 0.5), &[(0.0, look.shine), (1.0, look.shine.fade(0.0))]);

        // Tingginya diperlukan lebih dulu, tetapi tombolnya dituju keyboard sesudah isi halamannya.
        let before = self.hits.len();
        self.draw_status(app, &p, &mut main);
        let status = self.hits.split_off(before);
        let head = main.w.min(888.0);
        let title = Txt::new(27.0, look.ink).bold().wrap();
        let name = t(SECTIONS[self.section].title);
        let tall = p.size(&name, title, head - 55.0).1;
        p.write(&name, main.x + p.px.mid(main.w, head) + 29.0, 17.0, head - 55.0, title);
        main.cut_top(17.0 + tall + 16.0);
        let main = p.px.snap(main);
        let rows = sections::build(app, self.section);
        self.draw_page(app, &p, &rows, main, now);
        self.hits.extend(status);
        self.plan_menu(&p, &rows, all);
        if self.bounds.is_none() {
            self.draw_menu(&self.paper(g, &look, k, all));
        }
        self.tip = p.tip.into_inner();
        g.end()
    }

    /// Menggambar ulang mata di pratinjau notch saja, karena bergerak jauh lebih sering dari isi jendela lainnya.
    pub(super) fn draw_eyes(&mut self, app: &App, s: &Surface, k: f32, now: f64) -> crate::gfx::Result<()> {
        let Some(z) = self.gaze.take() else { return Ok(()) };
        let (g, look, again) = (app.gfx(), Look::of(&app.th, hex(&app.set.accent)), self.again);
        g.begin_part(s, z.part)?;
        g.place(k, 0.0, 0.0);
        self.draw_preview(app, &self.paper(g, &look, k, z.view), z.row, now);
        // Jamnya tetap menunggu gilirannya, dan kegiatan yang baru saja menggantikan matanya butuh tempat yang lebih lebar.
        (self.again, self.dirty) = (again, self.gaze.is_none());
        g.end_part()
    }

    fn draw_side(&mut self, app: &App, p: &Paper, r: Rect, now: f64) {
        let (g, look, px, line) = (p.g, p.look, p.px, p.line());
        g.blend(rect(r.x, r.y, r.w - line, r.h), 0.0, &look.side, (0.1, 0.0), (0.55, 1.0));
        p.edge(rect(r.right() - line, r.y, line, r.h));
        let icon = px.snap(rect(20.0, 16.0, 36.0, 36.0));
        g.blend(icon.inset(line, line), 10.0 - line / 2.0, &[(0.0, rgb(0x444650)), (1.0, rgb(0x101116))], (0.0, 0.0), (0.4, 1.0));
        g.frame(icon.inset(line / 2.0, line / 2.0), 10.0, rgba(0xFFFFFF, 0x36), line);
        g.logo(icon.x + 7.0, icon.y + 7.0, 22.0, look.accent);
        let name = Txt::new(23.0, look.ink).bold();
        p.write("KCG Notch", 67.0, icon.y + px.mid(icon.h, p.size("KCG Notch", name, 0.0).1), r.w - 76.0, name);
        self.draw_find(p, rect(15.0, 68.0, r.w - 31.0, 36.0), now);

        let view = px.snap(rect(13.0, 116.0 + line, r.w - 23.0 - line, r.h - 126.0 - line * 2.0));
        let lines = self.tabs(app);
        // Batang gulirnya mempersempit daftarnya, dan nama yang panjang bisa turun baris.
        let lay = |w: f32| -> Vec<(f32, f32, f32, f32)> {
            let mut y = 0.0;
            lines.iter().map(|x| {
                let (name, hint) = match x {
                    Tab::Group(text) => (p.size(text, word(12.0, WHITE).bold().wrap(), w - 31.0).1, 0.0),
                    Tab::Item { name, hint, chosen, .. } => {
                        let as_chosen = |t: Txt| if *chosen { t.bold().wrap() } else { t.wrap() };
                        (p.size(name, as_chosen(word(13.5, WHITE)), w - 64.0).1, hint.as_ref().map_or(0.0, |h| p.size(h, as_chosen(word(12.0, WHITE)), w - 64.0).1))
                    }
                };
                let tall = if matches!(x, Tab::Group(_)) { name + 18.0 } else { (name + hint).max(23.0) + 12.0 } + line * 2.0 + 2.0;
                y += tall;
                (y - tall, tall, name, hint)
            })
            .collect()
        };
        let whole = |all: &[(f32, f32, f32, f32)]| all.last().map_or(0.0, |x| x.0 + x.1);
        let (mut wide, mut places) = (view.w, lay(view.w));
        if whole(&places) > view.h {
            wide -= BAR;
            places = lay(wide);
        }
        self.rail_most = (whole(&places) - view.h).max(0.0);
        // Bagian yang baru dibuka digulir sampai terlihat, secukupnya saja.
        if std::mem::take(&mut self.reveal)
            && let Some((y, tall, ..)) = lines.iter().position(|x| matches!(x, Tab::Item { chosen: true, .. })).map(|i| places[i])
        {
            self.rail = self.rail.clamp((y + tall - view.h).max(0.0), y);
        }
        self.rail = self.rail.clamp(0.0, self.rail_most);

        g.clip(view);
        p.view.set(view);
        let (before, top) = (self.hits.len(), view.y - px.at(self.rail));
        for (x, (y, tall, name_tall, hint_tall)) in lines.iter().zip(places) {
            let b = rect(view.x, top + y + 1.0, wide - 9.0, tall - 2.0);
            let (x0, y0) = (b.x + line + 10.0, b.y + line);
            match x {
                Tab::Group(text) => p.write(text, x0, y0 + 14.0, b.w - 22.0, word(12.0, look.ink.fade(0.75)).bold().wrap()),
                Tab::Item { name, hint, icon, hit, chosen } => {
                    p.tab(b, *chosen);
                    let inner = b.h - line * 2.0 - 12.0;
                    p.tile(rect(x0, y0 + 6.0 + px.mid(inner, 23.0), 23.0, 23.0), *icon);
                    let y = y0 + 6.0 + px.mid(inner, name_tall + hint_tall);
                    let as_chosen = |t: Txt| if *chosen { t.bold().wrap() } else { t.wrap() };
                    p.write(name, x0 + 33.0, y, wide - 64.0, as_chosen(word(13.5, look.ink)));
                    if let Some(hint) = hint {
                        p.write(hint, x0 + 33.0, y + name_tall, wide - 64.0, as_chosen(word(12.0, look.muted)));
                    }
                    self.hits.push((b, *hit));
                }
            }
        }
        self.ring(p, before);
        self.hits[before..].iter_mut().for_each(|h| h.0 = h.0.cross(&view));
        if let Some(r) = self.at_rect.take_if(|_| matches!(self.at, Some(Hit::Section(_) | Hit::Found(_)))).filter(|_| std::mem::take(&mut self.seek)) {
            let to = if r.y < view.y { self.rail + r.y - view.y } else { self.rail + (r.bottom() - view.bottom()).max(0.0) };
            (self.dirty, self.rail) = (self.dirty || to != self.rail, to);
        }
        g.unclip();
        self.draw_bar(p, Bar::Rail, rect(view.right() - BAR, view.y, BAR, view.h));
        p.view.set(rect(0.0, 0.0, f32::MAX, f32::MAX));
    }

    /// Isi daftar kiri: bagian-bagiannya, atau hasil pencarian.
    fn tabs(&self, app: &App) -> Vec<Tab> {
        let mut all = vec![];
        if let Some(found) = &self.found {
            for (i, (section, row)) in found.iter().enumerate() {
                let (s, chosen) = (&SECTIONS[*section], self.picked == Some(i));
                let title = t(s.title);
                let (name, hint) = match row {
                    Some(row) => (row.clone(), Some(title)),
                    None => (title, None),
                };
                all.push(Tab::Item { name, hint, icon: s.icon, hit: Hit::Found(i), chosen });
            }
            if found.is_empty() {
                all.push(Tab::Group(t("Tidak ada yang cocok.")));
            }
            return all;
        }
        let mut group = "";
        for (i, s) in SECTIONS.iter().enumerate().filter(|s| sections::filled(app, s.1.title)) {
            if s.group != std::mem::replace(&mut group, s.group) {
                all.push(Tab::Group(t(s.group)));
            }
            all.push(Tab::Item { name: t(s.title), hint: None, icon: s.icon, hit: Hit::Section(i), chosen: i == self.section });
        }
        all
    }

    fn draw_find(&mut self, p: &Paper, r: Rect, now: f64) {
        let (look, px, line) = (p.look, p.px, p.line());
        let typing = self.typing == Some(Typing::Find);
        p.face(r, 10.0, Back::Flat(look.field), typing.then_some(look.mark));
        let inner = r.inset(line, line);
        let glass = Txt { align: crate::gfx::Align::Left, ..Txt::icon(14.0, look.muted) };
        let (w, h) = p.size("\u{E721}", glass, 0.0);
        p.write("\u{E721}", inner.x + 11.0, inner.y + px.mid(inner.h, h), w, glass);
        self.hits.push((r, Hit::Find));
        let (x, mut end) = (inner.x + 11.0 + w + 7.0 + 3.0, inner.right());
        let plain = word(13.0, look.muted);
        let tall = p.size("", plain, 0.0).1;
        let y = inner.y + px.mid(inner.h, tall);
        if self.find.text.is_empty() {
            if self.rail_width() > 220.0 {
                let keys = word(11.0, look.muted);
                let (w, h) = p.size(FIND, keys, 0.0);
                end -= 10.0 + w + 3.0;
                p.write(FIND, end + 3.0, inner.y + px.mid(inner.h, h), w, keys);
            }
            p.write(&t("Cari pengaturan"), x, y, end - x, plain);
        } else {
            let w = p.wide("\u{E711}");
            let clear = rect(end - 2.0 - w, inner.y + 2.0 + px.mid(inner.h - 4.0, TALL), w, TALL);
            if p.over(clear) {
                p.wash(clear, 8.0);
            }
            p.glyph("\u{E711}", clear, Txt { weight: 600, ..Txt::icon(12.0, look.ink) });
            self.hits.push((clear, Hit::ClearFind));
            p.tip(clear, t("Bersihkan"));
            end = clear.x;
        }
        let text = rect(x, y, end - x - 3.0, tall);
        self.entries.push(Entry { row: None, at: text, lines: false });
        draw_field(p, &self.find, text, word(13.0, look.ink), false, typing.then_some(now - self.typed));
    }

    /// Kaki jendela; tingginya mengikuti kabarnya, dan diambil dari bawah `main`.
    fn draw_status(&mut self, app: &App, p: &Paper, main: &mut Rect) {
        let (g, look, px, line) = (p.g, p.look, p.px, p.line());
        let wide = (main.w - 48.0).min(840.0);
        let failed = app.unsaved;
        let text = match &self.said {
            _ if failed => t("Pengaturan berlaku, tetapi gagal disimpan. Periksa ruang disk atau izin folder."),
            Some((s, _)) => s.clone(),
            None => t("Perubahan langsung berlaku dan tersimpan otomatis."),
        };
        let (mark, icon) = (if failed { "\u{E7BA}" } else { "\u{E73E}" }, Txt { align: crate::gfx::Align::Left, ..Txt::icon(15.0, if failed { look.ink } else { look.mark }) });
        let (mw, mh) = p.size(mark, icon, 0.0);
        let (reset, undo) = (p.wide("Pulihkan bawaan"), if self.undo.is_some() { p.wide("Urungkan") + 8.0 } else { 0.0 });
        let (said, room) = (word(12.5, look.muted).wrap(), wide - reset - undo - mw - 9.0 - 14.0);
        let th = p.size(&text, said, room).1;
        let tall = th.max(TALL);
        let bar = main.cut_bottom(line + 12.0 + tall + 13.0);
        let bar = px.snap(bar);
        p.hair(bar.x, bar.y, bar.w);
        g.fill(rect(bar.x, bar.y + line, bar.w, bar.h - line), 0.0, look.status);
        let (x, y) = (bar.x + 24.0 + px.mid(bar.w - 48.0, wide), bar.y + line + 12.0);
        p.write(mark, x, y + px.mid(tall, mh), mw, icon);
        p.write(&text, x + mw + 9.0, y + px.mid(tall, th), room, said);
        let before = self.hits.len();
        let at = |right: f32, w: f32| rect(x + wide - right - w, y + px.mid(tall, TALL), w, TALL);
        self.button(p, at(0.0, reset), "Pulihkan bawaan", Hit::Reset, true);
        if self.undo.is_some() {
            self.button(p, at(reset + 8.0, undo - 8.0), "Urungkan", Hit::Undo, true);
        }
        self.ring(p, before);
    }

    fn button(&mut self, p: &Paper, r: Rect, label: &str, hit: Hit, on: bool) {
        p.press(r, label, on, hit);
        if on {
            self.hits.push((r, hit));
        }
    }

    /// Batang gulir, bila isinya memang bisa digulir.
    fn draw_bar(&mut self, p: &Paper, which: Bar, r: Rect) {
        let (scroll, most) = self.rolled(which);
        if most <= 0.0 {
            return;
        }
        p.bar(r, scroll, most, self.pulled.is_some_and(|x| x.0 == which));
        self.hits.push((r, Hit::Bar(which)));
    }

    // ---------------------------------------------------------------- halaman

    fn draw_page(&mut self, app: &App, p: &Paper, rows: &[Row], view: Rect, now: f64) {
        let g = p.g;
        // Batang gulir mempersempit halamannya, jadi hanya dipasang bila isinya memang tidak muat tanpa itu.
        let mut room = view.w - BAR;
        let (mut spots, mut tall) = self.plan(p, rows, page(room));
        if tall < view.h + 150.0 {
            let wide = self.plan(p, rows, page(view.w));
            if wide.1 <= view.h {
                (room, (spots, tall)) = (view.w, wide);
            }
        }
        self.most = (tall - view.h).max(0.0);
        self.room = (view.y, view.bottom());
        // Yang dipilih dari pencarian digulir ke atas, sekali saja.
        if let Some(m) = self.mark.as_mut().filter(|m| !m.reached) {
            m.reached = true;
            if let Some(i) = rows.iter().position(|r| names(r, &m.row)) {
                self.scroll = spots[i].at.y - if spots[i].line { p.line() } else { 0.0 } - 32.0;
            }
        }
        self.scroll = self.scroll.clamp(0.0, self.most);
        let (x, y) = (view.x + 26.0 + p.px.mid(room - 52.0, page(room)), view.y - p.px.at(self.scroll) + self.slide.at(now));
        for s in &mut spots {
            (s.at, s.sheet) = (s.at.moved(x, y), s.sheet.moved(x, y));
        }
        self.rows_at = spots.iter().map(|s| s.at).collect();

        g.clip(view);
        p.view.set(view);
        let before = self.hits.len();
        for s in spots.iter().filter(|s| s.sheet.h > 0.0 && p.seen(s.sheet)) {
            let (r, line) = (p.px.snap(s.sheet), p.line());
            g.sweep(r.inset(line, line), 15.0 - line / 2.0, &[p.look.sheet.0, p.look.sheet.1], 80.0);
            g.rim(r, 15.0, p.look.rim.0, p.look.rim.1, line);
        }
        let held = self.sort.as_ref().filter(|s| s.lifted).map(|s| s.row);
        for (i, (row, s)) in rows.iter().zip(&spots).enumerate() {
            if held == Some(i) {
                continue;
            }
            let by = self.sort.as_ref().map_or(0.0, |s| s.shift(i, now));
            self.draw_row(app, p, i, row, s, by, now);
        }
        // Baris yang sedang dipindah berada di atas yang lain.
        if let Some((i, Row::Item(item))) = held.and_then(|i| Some((i, rows.get(i)?))) {
            self.draw_lifted(app, p, i, item, &spots[i], now);
        }
        self.ring(p, before);
        // Yang tergulir keluar tidak bisa diklik.
        self.whole = self.hits[before..].to_vec();
        self.hits[before..].iter_mut().for_each(|h| h.0 = h.0.cross(&view));
        g.unclip();
        self.follow(view);
        self.draw_bar(p, Bar::Page, rect(view.right() - BAR, view.y, BAR, view.h));
    }

    fn draw_row(&mut self, app: &App, p: &Paper, i: usize, row: &Row, s: &Spot, by: f32, now: f64) {
        let (g, look, at) = (p.g, p.look, s.at.moved(0.0, by));
        if let Some(share) = self.mark.as_ref().filter(|m| names(row, &m.row)).map(|m| m.share(now)) {
            g.fill(at, 0.0, look.accent.fade(0.25 * share));
        }
        match row {
            Row::Preview => self.draw_preview(app, p, at, now),
            Row::Header(title) if at.h > 0.0 => p.write(&t(title), at.x, at.y, at.w, word(16.0, look.ink).bold().wrap()),
            Row::Note(text) => p.write(text, at.x, at.y, at.w, word(12.5, look.muted).wrap()),
            Row::Warn(text) => p.write(text, at.x, at.y, at.w, word(12.5, ORANGE).wrap()),
            Row::Reply(text) => p.write(text, at.x, at.y, at.w, word(12.5, look.ink).wrap()),
            Row::Plain(text) => p.write(&t(text), at.x, at.y, at.w, word(14.0, look.ink.fade(0.72)).wrap()),
            Row::Item(item) => {
                if s.line {
                    p.hair(at.x, at.y - p.line(), at.w);
                }
                self.draw_item(app, p, i, item, s, at, now);
            }
            Row::Header(_) => {}
        }
    }

    /// Baris yang sedang dipindah: sedikit membesar, dengan latar dan bayangan sendiri.
    fn draw_lifted(&mut self, app: &App, p: &Paper, i: usize, item: &Item, s: &Spot, now: f64) {
        let Some(sort) = &self.sort else { return };
        let (at, (kx, ky)) = (s.at.moved(0.0, sort.shift(i, now)), sort.size(now));
        let (g, b) = (p.g, rect(at.x - 10.0, at.y - if s.line { p.line() } else { 0.0 }, at.w + 20.0, at.h + if s.line { p.line() } else { 0.0 }));
        let big = rect(b.cx() - b.w * kx / 2.0, b.cy() - b.h * ky / 2.0, b.w * kx, b.h * ky);
        // Bayangannya dari beberapa lapis tipis yang makin lebar.
        for n in (0..9).rev() {
            let far = n as f32 * 2.0 - 7.0;
            g.fill(big.moved(0.0, 4.0).inset(-far, -far), 10.0 + far.max(-6.0), BLACK.fade(0.05));
        }
        g.stretched(big, (b.w, b.h), || {
            g.fill(rect(0.0, 0.0, b.w, b.h), 10.0, p.look.menu);
            let inside = rect(at.x - b.x, at.y - b.y, at.w, at.h);
            self.draw_item(app, p, i, item, s, inside, now);
        });
    }

    fn draw_item(&mut self, app: &App, p: &Paper, i: usize, item: &Item, s: &Spot, at: Rect, now: f64) {
        let (g, look, px) = (p.g, p.look, p.px);
        let edit = s.edit.moved(at.x, at.y);
        match &item.editor {
            Editor::Drawn { part, what, wide, .. } => {
                let b = if *wide > 0.0 { edit } else { at };
                let spots = app.parts.iter().flatten().find(|x| x.name() == *part).map_or(vec![], |x| x.drawn(app, p, what, b));
                self.hits.extend(spots.into_iter().map(|(r, call)| (r, Hit::Call(call))));
                if *wide == 0.0 {
                    return;
                }
            }
            Editor::Lines { now: text, .. } => return self.draw_entry(p, i, text, "", at, true, now),
            Editor::Text { now: text, .. } => {
                p.write(&item.label, at.x, at.y + 4.0, at.w, word(14.0, look.ink).wrap());
                return self.draw_entry(p, i, text, "", edit, true, now);
            }
            Editor::Ask { now: text, enabled, button, said, .. } => {
                let (w, y) = (p.wide(button.0), at.y + 10.0);
                let hits = self.hits.len();
                let field = rect(at.x, y, at.w - w - 8.0, COMBO);
                p.fade(field, if *enabled { 1.0 } else { 0.5 }, || self.draw_entry(p, i, text, "", field, false, now));
                if !enabled {
                    self.hits.truncate(hits);
                }
                self.button(p, rect(at.right() - w, y + px.mid(COMBO, TALL), w, TALL), button.0, Hit::Button(i, 0), *enabled);
                return p.write(said, at.x, y + COMBO + 6.0, at.w, word(12.5, look.ink.fade(0.85)).wrap());
            }
            _ => {}
        }
        self.draw_caption(p, i, item, &s.cap, at);
        let at = |r: &Rect| r.moved(edit.x, edit.y);
        match &item.editor {
            Editor::Switch { on, enabled, .. } | Editor::Turn { on, enabled, .. } => self.draw_switch(app, p, i, item, edit, *on, *enabled, now),
            Editor::Startup(on) => self.draw_switch(app, p, i, item, edit, *on, true, now),
            Editor::Listed { on, .. } => {
                let places = flow(px, &parts(p, item), f32::MAX).0;
                self.draw_trash(p, at(&places[0]), Hit::Button(i, 0));
                self.draw_switch(app, p, i, item, at(&places[1]), *on, true, now);
            }
            Editor::Choice { options, now } => {
                p.combo(edit, now.and_then(|n| options.get(n)).map_or("", |o| &o.0), self.menu.as_ref().is_some_and(|m| m.row == i), Hit::Open(i));
                self.hits.push((edit, Hit::Open(i)));
            }
            Editor::Range { min, max, value, show, enabled, .. } => {
                let line = rect(edit.x, edit.y, SLIDER.0, edit.h);
                let size = self.grown(Hit::Slide(i), now);
                p.slider(line, (*value - min) as f32 / (max - min).max(1) as f32, size, *enabled, Hit::Slide(i));
                // Nilainya tidak ikut pudar saat penggesernya mati.
                let t = word(13.0, look.ink).bold().digits().right().top();
                let text = show(*value);
                g.text(&text, rect(line.right() + 6.0, edit.y + px.mid(edit.h, p.size(&text, t, 0.0).1), edit.w - line.w - 6.0, edit.h), t);
                if *enabled {
                    self.hits.push((line, Hit::Slide(i)));
                }
            }
            Editor::Accent(now) => {
                for (n, (c, name)) in crate::settings::ACCENTS.iter().enumerate() {
                    let b = rect(edit.x + n as f32 * 40.0 + 6.0, edit.y, 34.0, 34.0);
                    p.accent(b, hex(c), n == *now);
                    self.hits.push((b, Hit::Accent(i, n)));
                    p.tip(b, t(name));
                }
            }
            Editor::Color { now: text, .. } => {
                let (places, (_, tall)) = swatches(p, self.rows_at[i].w);
                for (n, ((name, c), b)) in BACK.iter().zip(&places).enumerate() {
                    let b = at(b);
                    p.swatch(b, &[hex(c), hex(c)], c.eq_ignore_ascii_case(text), p.focus == Some(Hit::Swatch(i, n)));
                    self.hits.push((b, Hit::Swatch(i, n)));
                    p.tip(b, t(name));
                }
                let b = rect(edit.x, edit.y + tall + 6.0, 96.0, COMBO);
                self.draw_entry(p, i, text, "", b, false, now);
                p.tip(b, t("Kode warna, misalnya #16213A"));
            }
            Editor::Entry { now: text, hint, .. } => self.draw_entry(p, i, text, &t(hint), edit, false, now),
            Editor::Press { .. } | Editor::Buttons(_) | Editor::Said(..) | Editor::Secret { .. } => self.draw_buttons(p, i, item, edit, now),
            Editor::Lines { .. } | Editor::Text { .. } | Editor::Ask { .. } | Editor::Drawn { .. } | Editor::None => {}
        }
    }

    /// Pegangan, ikon, atau titik di depan, lalu nama dan keterangannya.
    fn draw_caption(&mut self, p: &Paper, i: usize, item: &Item, cap: &Cap, row: Rect) {
        let (look, px, c) = (p.look, p.px, cap.at.moved(row.x, row.y));
        if let Some((_, index)) = item.grip
            && index.is_some()
        {
            // Sela di antara tulisan juga bisa dipegang; kontrol di baris ini dicatat sesudahnya, jadi tetap bisa ditekan.
            self.hits.push((row, Hit::Row(i)));
            let b = rect(c.x - 4.0, c.y + px.mid(c.h, 26.0), 18.0, 26.0);
            p.grip(b);
            self.hits.push((b, Hit::Grip(i)));
            p.tip(b, t("Tahan lalu geser untuk mengurutkan. Dengan keyboard, tekan panah atas atau bawah."));
        }
        if let Some(icon) = item.icon {
            p.tile(rect(c.x, c.y + px.mid(c.h, 32.0), 32.0, 32.0), icon);
        }
        if let Some(color) = item.dot {
            p.g.dot(c.x + 5.0, c.y + px.mid(c.h, 10.0) + 5.0, 5.0, color);
        }
        let (x, y, w) = (c.x + cap.lead, c.y + px.mid(c.h, cap.name + cap.note), c.w - cap.lead);
        let name = word(14.0, look.ink);
        match item.about() {
            None => p.write(&item.label, x, y, w, if item.plain { name } else { name.wrap() }),
            Some(note) => {
                p.write(&item.label, x, y, w, name.bold().wrap());
                p.write(note, x, y + cap.name + 2.0, w, word(12.5, look.muted).wrap());
            }
        }
    }

    fn draw_buttons(&mut self, p: &Paper, i: usize, item: &Item, edit: Rect, now: f64) {
        let look = p.look;
        let places = flow(p.px, &parts(p, item), self.rows_at[i].w).0;
        let mut places = places.iter().map(|r| r.moved(edit.x, edit.y));
        let mut next = || places.next().unwrap_or_default();
        let plain = word(14.0, look.ink.fade(0.72));
        let value = item.value.as_ref().map(|v| match v {
            Value::Chosen(text) => (text, plain),
            Value::State(text) => (text, word(12.5, look.dim)),
        });
        for (text, t) in value.into_iter().chain(if let Editor::Said(text, _) = &item.editor { Some((text, plain)) } else { None }) {
            let b = next();
            p.write(text, b.x, b.y, b.w, t);
            self.tell_of(p, item, VALUE, b);
        }
        match &item.editor {
            Editor::Press { label, on, .. } => self.button(p, next(), label, Hit::Button(i, 0), *on),
            Editor::Buttons(all) | Editor::Said(_, all) | Editor::Secret { buttons: all, .. } => {
                let (mut on, mut filled) = (true, true);
                if let Editor::Secret { long, enabled, .. } = &item.editor {
                    filled = if self.typing == Some(Typing::Row(i)) { !self.field.text.is_empty() } else { *long > 0 };
                    on = *enabled;
                    let (b, hits) = (next(), self.hits.len());
                    p.fade(b, if on { 1.0 } else { 0.5 }, || self.draw_entry(p, i, &"●".repeat(*long), "", b, false, now));
                    if !on {
                        self.hits.truncate(hits);
                    }
                }
                for (n, (label, _)) in all.iter().enumerate() {
                    let b = next();
                    self.tell_of(p, item, n, b);
                    if *label == TRASH { self.draw_trash(p, b, Hit::Button(i, n)) } else { self.button(p, b, label, Hit::Button(i, n), on && (n > 0 || filled)) }
                }
            }
            _ => {}
        }
    }
    fn draw_trash(&mut self, p: &Paper, r: Rect, hit: Hit) {
        self.button(p, r, TRASH, hit, true);
        p.tip(r, t("Hapus"));
    }
    fn tell_of(&mut self, p: &Paper, item: &Item, n: usize, r: Rect) {
        if let Some((_, text)) = item.tips.iter().find(|x| x.0 == n).filter(|x| !x.1.is_empty()) {
            p.tip(r, text.clone());
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_switch(&mut self, app: &App, p: &Paper, i: usize, item: &Item, r: Rect, on: bool, enabled: bool, now: f64) {
        let hit = Hit::Switch(i);
        let (ball, light) = self.flip(app, i, &item.label, on, now);
        p.switch_at(r, (ball, light), self.grown(hit, now), enabled, hit);
        if enabled {
            self.hits.push((r, hit));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_entry(&mut self, p: &Paper, i: usize, text: &str, hint: &str, r: Rect, lines: bool, now: f64) {
        let typing = self.typing == Some(Typing::Row(i));
        p.face(r, 8.0, Back::Flat(p.look.field), typing.then_some(p.look.mark));
        self.hits.push((r, Hit::Type(i)));
        let mut shown = Field::default();
        if !typing {
            shown.set(text);
        }
        let masked = (typing && self.hidden).then(|| self.field.masked());
        let f = if typing { masked.as_ref().unwrap_or(&self.field) } else { &shown };
        let ink = entry_text(p.look.ink, lines);
        let mut inner = r.inset(INSET.0, INSET.1);
        // Isi kolom jadwal berada di tengah kolomnya, seperti isi satu baris.
        if lines && matches!(self.rows_at.get(i), Some(at) if at.h == r.h) {
            let tall = p.g.measure(&f.text, ink, inner.w).1;
            inner.y += p.px.at((inner.h - tall).max(0.0) / 2.0);
        }
        if f.text.is_empty() {
            let ghost = word(14.0, p.look.ink.fade(0.55));
            p.write(hint, r.x + 12.0, r.y + p.px.mid(r.h, p.size("", ghost, 0.0).1), r.w - 24.0, ghost);
        }
        draw_field(p, f, inner, ink, lines, typing.then_some(now - self.typed));
        self.entries.push(Entry { row: Some(i), at: inner, lines });
    }

    // ---------------------------------------------------------------- menu dan pratinjau

    /// Menghitung letak menu pilihan di bawah kotaknya, atau di atasnya bila layarnya tidak cukup.
    fn plan_menu(&mut self, p: &Paper, rows: &[Row], all: Rect) {
        let Some(menu) = &mut self.menu else { return };
        let Some(Row::Item(Item { editor: Editor::Choice { options, now }, .. })) = rows.get(menu.row) else {
            self.menu = None;
            return;
        };
        let row = menu.row;
        let Some(from) = self.hits.iter().find(|h| h.1 == Hit::Open(row)).map(|h| h.0) else { return };
        menu.now = *now;
        let sizes: Vec<(f32, f32)> = options.iter().enumerate().map(|(n, o)| p.size(&o.0, choice_text(WHITE, *now == Some(n)), 365.0)).collect();
        let (edge, mut tops, mut whole) = (4.0 + p.line(), vec![], 0.0);
        for (_, h) in &sizes {
            tops.push(whole);
            whole += h + 14.0;
        }
        let tall = (whole + edge * 2.0).min(MENU_MOST);
        menu.most = (whole + edge * 2.0 - tall).max(0.0);
        let bar = if menu.most > 0.0 { BAR } else { 0.0 };
        let w = (sizes.iter().map(|s| s.0).fold(0.0, f32::max) + 20.0 + edge * 2.0 + bar).max(from.w);
        let room = self.bounds.unwrap_or(all);
        let y = if from.bottom() + 4.0 + tall > room.bottom() && from.y - 4.0 - tall >= room.y { from.y - 4.0 - tall } else { (from.bottom() + 4.0).min(room.bottom() - tall).max(room.y) };
        menu.at = p.px.snap(rect(from.x.min(room.right() - w).max(room.x), y, w, tall));
        let view = menu.at.inset(edge, edge);
        // Saat baru dibuka, yang terpilih digulir sampai terlihat dan tersorot.
        if !std::mem::replace(&mut menu.settled, true) {
            menu.lit = *now;
            if let Some(n) = *now {
                menu.scroll = menu.scroll.clamp((tops[n] + sizes[n].1 + 14.0 - view.h).max(0.0), tops[n]);
            }
        }
        menu.scroll = menu.scroll.clamp(0.0, menu.most);
        let place = |n: usize| rect(view.x, view.y + tops[n] - p.px.at(menu.scroll), view.w - bar, sizes[n].1 + 14.0);
        menu.items = options.iter().enumerate().map(|(n, o)| (o.0.clone(), place(n))).collect();
        // Seluruh jendela di belakangnya hanya menutupnya.
        self.hits.extend([(all, Hit::Away), (menu.at, Hit::Lid)]);
        for (n, (_, r)) in menu.items.iter().enumerate() {
            let r = r.cross(&view);
            if self.pulled.is_none() && self.mouse.is_some_and(|m| r.has(m)) {
                menu.lit = Some(n);
            }
            self.hits.push((r, Hit::Pick(row, n)));
        }
        if menu.most > 0.0 {
            self.hits.push((rect(view.right() - BAR, view.y, BAR, view.h), Hit::Bar(Bar::Menu)));
        }
    }
    fn draw_menu(&self, p: &Paper) {
        let Some(menu) = &self.menu else { return };
        p.face(menu.at, 11.0, Back::Flat(p.look.menu), None);
        let view = menu.at.inset(4.0 + p.line(), 4.0 + p.line());
        p.g.clip(view);
        for (n, (label, r)) in menu.items.iter().enumerate() {
            if menu.lit == Some(n) {
                p.wash(*r, 6.0);
            } else if menu.now == Some(n) {
                p.chosen(*r, 6.0);
            }
            p.write(label, r.x + 10.0, r.y + 7.0, 365.0, choice_text(p.look.ink, menu.now == Some(n)));
        }
        p.g.unclip();
        if menu.most > 0.0 {
            p.bar(rect(view.right() - BAR, view.y, BAR, view.h), menu.scroll, menu.most, self.pulled.is_some_and(|x| x.0 == Bar::Menu));
        }
    }
    /// Menampilkan menunya di jendelanya sendiri, di atas jendela Pengaturan.
    pub(super) fn show_menu(&mut self, app: &App, k: f32) {
        let Some(mut menu) = self.menu.take() else { return };
        if menu.layer.is_none() {
            menu.layer = Popup::new(&self.frame).ok();
        }
        let (at, g, look) = (menu.at, app.gfx(), Look::of(&app.th, hex(&app.set.accent)));
        let surface = menu.layer.as_mut().and_then(|l| l.0.take((at.w * k).round() as i32, (at.h * k).round() as i32));
        self.menu = Some(menu);
        let Some(s) = surface.filter(|s| g.begin(s).is_ok()) else { return };
        g.place(k, -at.x * k, -at.y * k);
        self.draw_menu(&self.paper(g, &look, k, at));
        let drawn = g.end().is_ok();
        let (x, y) = self.frame.corner();
        if let (true, Some(layer)) = (drawn, self.menu.as_mut().and_then(|m| m.layer.as_mut())) {
            layer.0.present(s, x + (at.x * k).round() as i32, y + (at.y * k).round() as i32, 1.0);
            layer.0.show(true);
        }
    }
    fn paper<'a>(&self, g: &'a Gfx, look: &'a Look, k: f32, view: Rect) -> Paper<'a> {
        Paper { g, look, px: Grid(k), mouse: self.mouse, pressed: self.pressed, focus: self.at.filter(|_| !self.quiet), view: Cell::new(view), tip: RefCell::default(), watch: self.watch.clone() }
    }

    /// Bentuk dan isi notch tertutup yang sebenarnya, di atas lengkung layar.
    fn draw_preview(&mut self, app: &App, p: &Paper, r: Rect, now: f64) {
        if !p.seen(r) {
            return;
        }
        let sings = app.set.lyrics_in_bar && app.track.as_ref().is_some_and(|t| t.playing) && matches!(app.lyrics, crate::core::lyrics::Found::Ready(_));
        // Liriknya menyala sehalus mungkin tanpa menggambar ulang seluruh jendela 30 kali sedetik.
        (self.again, self.sample) = if sings { (now + 66.0, String::new()) } else { (now + 1000.0, app.sample_sign()) };
        let g = p.g;
        g.layer(r, 15.0, 1.0, |g| {
            g.stretched(r, (700.0, 110.0), || {
                for (d, stops, from, to) in &SKY {
                    g.blend_shape(d, &stops.iter().map(|(at, c)| (*at, rgb(*c))).collect::<Vec<_>>(), *from, *to);
                }
            });
        });
        let k = p.px.0;
        let (w, h) = (app.idle_width(), app.closed_height());
        let z = app.k() / app.dpi();
        let (room, wide) = (r.w - 28.0, (w + 18.0) * z);
        let fit = (room / wide).min(1.0);
        let top = if app.floating() { p.px.at(app.set.top_margin as f32 * z) } else { 0.0 };
        let (zoom, x, y) = (k * z * fit, (r.x + 14.0 + p.px.mid(room, wide * fit) + wide * fit / 2.0) * k, (r.y + top) * k);
        g.clip(r);
        g.place(zoom, x, y);
        let shape = rect(-w / 2.0, 0.0, w, h);
        let mut skin = app.skin(None);
        skin.glass = skin.glass.map(|(p, _)| (p, rect(-r.w / 2.0 / z, 0.0, r.w / z, r.w * 0.6 / z)));
        g.notch(shape, 0.0, &skin);
        if app.shows_eyes() {
            let (mid, (cx, cy), view) = ((x as i32, (y + h / 2.0 * zoom) as i32), self.frame.corner(), p.view.get());
            app.glance_from(&mut self.eyes, (cx + mid.0, cy + mid.1), now);
            // Selebar lirikan terjauhnya, berikut sinar di sekelilingnya.
            let (left, right) = ((x - 42.0 * zoom).max(view.x * k).floor(), (x + 42.0 * zoom).min(view.right() * k).ceil());
            let (up, down) = (y.max(view.y * k).floor(), (y + h * zoom).min(view.bottom() * k).ceil());
            self.gaze = (app.ms(1.0) > 0.0 && right > left && down > up).then_some(Gaze { row: r, view, part: rect(left, up, right - left, down - up), mid });
        }
        // Pesan singkat dan sapaan hanya untuk notch aslinya.
        app.paint_idle(g, shape, if app.replaced(now) { now + 1e7 } else { now }, &self.eyes);
        g.place(k, 0.0, 0.0);
        g.unclip();
    }
}

/// Satu baris di daftar kiri.
enum Tab {
    Group(String),
    Item { name: String, hint: Option<String>, icon: (&'static str, &'static str), hit: Hit, chosen: bool },
}

/// Baris atau judul dengan nama ini, untuk disorot setelah dipilih dari pencarian.
fn names(r: &Row, name: &str) -> bool {
    matches!(r, Row::Item(i) if i.label == name) || matches!(r, Row::Header(h) if *h == name)
}

fn choice_text(c: Color, chosen: bool) -> Txt {
    let t = word(13.5, c).wrap();
    if chosen { t.bold() } else { t }
}

fn draw_field(p: &Paper, f: &Field, r: Rect, ink: Txt, lines: bool, caret: Option<f64>) {
    let g = p.g;
    let Ok(l) = g.layout(&f.text, &Txt { wrap: true, top: true, ..ink }, if lines { r.w } else { 100_000.0 }, 100_000.0) else { return };
    let (x, y) = if lines { (r.x, r.y - f.shift) } else { (r.x - f.shift, r.y) };
    g.clip(r.inset(-2.0, -1.0));
    if caret.is_some() {
        for s in f.selected(&l) {
            g.fill(s.moved(x, y), 0.0, p.look.accent.fade(0.4));
        }
    }
    g.draw(&l, x, y, ink.color);
    if caret.is_some_and(|t| (t / 530.0) as i64 % 2 == 0) {
        let c = f.caret_box(&l);
        g.fill(rect(p.px.at(x + c.x), y + c.y, p.line(), c.h), 0.0, p.look.ink);
    }
    g.unclip();
}

/// Lengkung layar di belakang pratinjau notch, di bidang 700 x 110: bentuk, warna, serta arah gradasinya.
type Hill = (&'static str, &'static [(f32, u32)], (f32, f32), (f32, f32));
const SKY: [Hill; 4] = [
    ("M0,0 H700 V110 H0 Z", &[(0.0, 0x272451), (0.4, 0x5469C4), (0.77, 0x7DC0DD), (1.0, 0x397CA1)], (0.0, 0.3), (1.0, 0.55)),
    ("M0,10 C172,158 341,83 477,32 Q620,-24 700,25 V110 H0 Z", &[(0.0, 0x96B6FF), (0.6, 0x7562CD), (1.0, 0x38377D)], (0.3, 0.0), (0.3, 1.0)),
    ("M0,25 C192,185 360,30 501,59 Q612,85 700,0 V110 H0 Z", &[(0.0, 0xA3E3F5), (0.38, 0x3D84D9), (1.0, 0x263977)], (0.7, 0.25), (0.7, 1.0)),
    ("M0,90 C219,33 357,165 700,48 V110 H0 Z", &[(0.0, 0x282054), (0.35, 0x485FB9), (1.0, 0x68C9DE)], (0.0, 0.4), (1.0, 0.55)),
];
