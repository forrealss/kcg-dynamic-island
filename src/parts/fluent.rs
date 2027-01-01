//! Kontrol jendela biasa Windows 11: tombol, kotak centang, kolom ketik, dan daftar. Ukuran, warna, dan keadaannya mengikuti tema Fluent
//! bawaan WPF yang dipakai versi C#. Dipakai jendela yang bukan bagian notch: pengenalan, pemilih aplikasi, dan pemilih kota.
use super::flyout::TipLook;
use crate::{
    Act, Field, FieldId,
    app::{App, Board, View},
    geom::{Rect, rect},
    gfx::{Face, Gfx, Surface, Txt},
    theme::{BLACK, Color, WHITE, rgb, rgba},
    ui::{Drawn, Ui},
    win::{
        plain::{Kind, Plain},
        shell,
        window::{Pane, Shape, cursor_over},
    },
};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Tulisan jendela ini. Yang tidak disebut ukurannya di versi C# setinggi 12.
pub fn word(size: f32, c: Color) -> Txt {
    Txt { face: Face::Classic, ..Txt::new(size, c) }
}
/// Tinggi tombol, kotak centang, dan kolom ketiknya.
pub const BUTTON: f32 = 12.0 * 1.33 + 13.0;
pub const CHECK: f32 = 32.0;
pub const FIELD: f32 = 32.0;
/// Kotak dengan sisi yang tepat di piksel, seperti `SnapsToDevicePixels`.
fn sharp(g: &Gfx, r: Rect) -> Rect {
    let (k, ox, oy) = g.base();
    let (x, y) = (|v: f32| ((v * k + ox).round() - ox) / k, |v: f32| ((v * k + oy).round() - oy) / k);
    rect(x(r.x), y(r.y), x(r.right()) - x(r.x), y(r.bottom()) - y(r.y))
}

#[derive(Clone, Copy)]
pub struct Fluent {
    light: bool,
    pub accent: Color,
    /// Warna aksen pilihan pengguna yang sebenarnya, untuk baris terpilih dan tulisan yang disorot.
    strong: Color,
}

impl Fluent {
    pub fn of(light: bool) -> Fluent {
        Fluent { light, accent: shell::accent(light), strong: shell::accent_shade(3) }
    }
    fn pick(&self, dark: Color, pale: Color) -> Color {
        if self.light { pale } else { dark }
    }
    /// Putih di tema gelap dan hitam di tema terang, masing-masing sepekat ini.
    fn veil(&self, dark: u8, pale: u8) -> Color {
        self.pick(rgba(0xFFFFFF, dark), rgba(0, pale))
    }
    /// Latar jendela bila Windows tidak menyediakan Mica.
    pub fn back(&self) -> Color {
        self.pick(rgb(0x202020), rgb(0xFAFAFA))
    }
    pub fn ink(&self) -> Color {
        self.veil(0xFF, 0xE4)
    }
    fn soft(&self) -> Color {
        self.veil(0xC5, 0x9E)
    }
    fn off(&self) -> Color {
        self.veil(0x5D, 0x5C)
    }
    pub fn fill(&self, over: bool) -> Color {
        if over { self.pick(rgba(0xFFFFFF, 0x15), rgba(0xF9F9F9, 0x80)) } else { self.pick(rgba(0xFFFFFF, 0x0F), rgba(0xFFFFFF, 0xB3)) }
    }
    pub fn edge(&self) -> Color {
        self.veil(0x12, 0x0F)
    }
    pub fn strong_edge(&self) -> Color {
        self.veil(0x8B, 0x72)
    }
    fn faint_edge(&self) -> Color {
        self.veil(0x28, 0x37)
    }
    /// Petunjuk kecilnya.
    pub fn tip(&self) -> TipLook {
        TipLook { paper: self.pick(rgb(0x2C2C2C), rgb(0xF9F9F9)), edge: rgba(0, if self.light { 0x0F } else { 0x33 }), text: word(12.0, self.ink()), radius: 4.0, pad: [9.0, 6.0, 8.0], room: 300.0 }
    }

    /// Garis di sekeliling yang sedang dituju keyboard.
    pub fn ring(&self, g: &Gfx, r: Rect) {
        g.frame(r.inset(-2.0, -2.0), 4.0, self.veil(0x87, 0xBE), 2.0);
    }
    pub fn button_width(g: &Gfx, label: &str) -> f32 {
        g.measure(label, word(12.0, WHITE), 10_000.0).0 + 24.0
    }
    /// `main` tombol utamanya, berwarna aksen.
    pub fn button(&self, ui: &mut Ui, r: Rect, label: &str, act: Act, on: bool, main: bool) {
        let g = ui.g;
        let over = on && ui.over(r);
        let down = over && ui.pressed.as_ref() == Some(&act);
        let (back, ink) = match main {
            true if !on => (self.faint_edge(), self.pick(rgba(0xFFFFFF, 0x87), WHITE)),
            true if down => (self.accent.fade(0.8), self.pick(rgba(0, 0x80), rgba(0xFFFFFF, 0xB3))),
            true => (self.accent.fade(if over { 0.9 } else { 1.0 }), self.pick(BLACK, WHITE)),
            false if !on => (self.pick(rgba(0xFFFFFF, 0x0B), rgba(0xF9F9F9, 0x4D)), self.off()),
            false if down => (self.pick(rgba(0xFFFFFF, 0x08), rgba(0xF9F9F9, 0x4D)), self.soft()),
            false => (self.fill(over), self.ink()),
        };
        let b = sharp(g, r);
        g.fill(b.inset(1.0, 1.0), 3.5, back);
        // Tepinya sedikit lebih tegas di sisi yang menghadap atau membelakangi cahaya; selama ditekan atau mati, rata.
        match main {
            _ if main && (!on || down) => {}
            true => g.lifted(b, 4.0, true, (1.0, rgba(0, if self.light { 0x66 } else { 0x23 })), (3.0, rgba(0xFFFFFF, 0x14))),
            false if !on || down => g.frame(b.inset(0.5, 0.5), 4.0, self.edge(), 1.0),
            false => g.lifted(b, 4.0, self.light, (1.0, self.veil(0x18, 0x29)), (3.0, self.edge())),
        }
        ui.text(label, rect(r.x, r.y + 6.0, r.w, r.h - 13.0), word(12.0, ink).center());
        if on {
            ui.hit(r, act);
        }
    }
    /// Kotak centang beserta tulisannya; mengembalikan daerahnya.
    pub fn check(&self, ui: &mut Ui, x: f32, y: f32, label: &str, checked: bool, act: Act, on: bool) -> Rect {
        let g = ui.g;
        let whole = rect(x, y, (g.measure(label, word(12.0, WHITE), 10_000.0).0 + 30.0).max(120.0), CHECK);
        let over = on && ui.over(whole);
        let down = over && ui.pressed.as_ref() == Some(&act);
        let b = sharp(g, rect(x + 1.0, y + 6.0, 20.0, 20.0));
        let (back, edge) = match checked {
            _ if !on => (WHITE.fade(0.0), self.faint_edge()),
            true => (self.accent.fade(if down { 0.8 } else if over { 0.9 } else { 1.0 }), self.accent.fade(if down { 0.8 } else if over { 0.9 } else { 1.0 })),
            false if down => (self.veil(0x12, 0x18), self.faint_edge()),
            false if over => (self.veil(0x0B, 0x0F), self.strong_edge()),
            false => (rgba(0, if self.light { 0x06 } else { 0x19 }), self.strong_edge()),
        };
        g.fill(b, 4.0, back);
        g.frame(b.inset(0.5, 0.5), 4.0, edge, 1.0);
        if checked {
            let ink = if !on { self.off() } else if down { self.pick(rgba(0, 0x80), rgba(0xFFFFFF, 0xB3)) } else { self.pick(BLACK, WHITE) };
            g.text("\u{E73E}", b, Txt { weight: 700, ..Txt::icon(14.0, ink) });
        }
        ui.text(label, rect(x + 29.0, y + 6.0, whole.w, 12.0 * 1.33), word(12.0, if on { self.ink() } else { self.off() }).top());
        if on {
            ui.hit(whole, act);
        }
        whole
    }

    /// Kolom ketik satu baris. Tombol silangnya mengosongkannya lewat `clear`.
    pub fn field(&self, a: &App, ui: &mut Ui, r: Rect, id: FieldId, clear: Act) {
        let (g, empty) = (ui.g, Field::default());
        let (f, focus) = (a.field_of(id).unwrap_or(&empty), a.focused(id));
        let b = sharp(g, r);
        if focus {
            g.fill(rect(b.x + 1.0, b.y + 1.0, b.w - 2.0, b.h - 3.0), 3.5, self.pick(rgba(0x1E1E1E, 0xB3), WHITE));
            g.clip(rect(b.x, b.y, b.w, b.h - 2.0));
            g.frame(b.inset(0.5, 0.5), 4.0, self.edge(), 1.0);
            g.unclip();
            g.clip(rect(b.x, b.bottom() - 2.0, b.w, 2.0));
            g.fill(b, 4.5, self.accent);
            g.unclip();
        } else {
            g.fill(b.inset(1.0, 1.0), 3.5, self.fill(ui.over(r)));
            g.lifted(b, 4.0, true, (1.0, self.strong_edge()), (2.0, self.edge()));
        }
        ui.hit(r, Act::Focus(id));
        // Silangnya memakan tempat di kanan selama ada isinya.
        let tail = if focus && !f.text.is_empty() { 30.0 } else { -4.0 };
        let d = Drawn { id, area: r, lines: false, size: 12.0, pad: 13.0, rise: 0.0, tail, face: Face::Classic };
        ui.fields.push(d);
        let (room, ink) = (d.room(), word(12.0, self.ink()));
        let Ok(l) = g.layout(&f.text, &ink.top(), 100_000.0, 100.0) else { return };
        let (x, y) = (room.x - f.shift, r.y + 6.0);
        g.clip(rect(room.x - 2.0, r.y + 2.0, room.w + 4.0, r.h - 4.0));
        if focus {
            for s in f.selected(&l) {
                g.fill(s.moved(x, y), 0.0, self.strong.fade(0.4));
            }
        }
        g.draw(&l, x, y, ink.color);
        if focus && a.caret_on() {
            let c = f.caret_box(&l);
            g.fill(rect(x + c.x, y + c.y, 1.0, c.h), 0.0, ink.color);
        }
        g.unclip();
        if tail > 0.0 {
            let b = rect(r.right() - 34.0, r.y + 4.0, 30.0, 24.0);
            let (over, down) = (ui.over(b), ui.over(b) && ui.pressed.as_ref() == Some(&clear));
            if over {
                g.fill(b, 4.0, if down { self.veil(0x0A, 0x06) } else { self.veil(0x0F, 0x09) });
            }
            ui.glyph("\u{E894}", b, 12.0, if down { self.veil(0x87, 0x72) } else { self.soft() });
            ui.hit(b, clear);
        }
    }
}

/// Daftar yang bergulir per baris, jadi baris teratasnya selalu utuh.
#[derive(Default)]
pub struct List {
    /// Jumlah barisnya, yang terpilih, dan yang paling atas.
    pub count: usize,
    pub chosen: usize,
    top: usize,
    /// Jarak mouse dari ujung atas pegangan batang gulir yang sedang ditarik.
    grab: Option<f32>,
}

/// Lebar batang gulir, dan ruang tombol panah di kedua ujungnya.
const BAR: f32 = 12.0;
const ARROW: f32 = 14.0;

impl List {
    pub fn reset(&mut self, count: usize) {
        *self = List { count, ..Default::default() };
    }
    fn fit(r: Rect, row: f32) -> usize {
        ((r.h / row) as usize).max(1)
    }
    fn go(&mut self, r: Rect, row: f32, top: i64) {
        self.top = top.clamp(0, self.count.saturating_sub(List::fit(r, row)) as i64) as usize;
    }
    /// Memilih baris sebelum atau sesudahnya, dan menggulir bila perlu.
    pub fn step(&mut self, r: Rect, row: f32, by: i64) {
        self.chosen = (self.chosen as i64 + by).clamp(0, self.count.max(1) as i64 - 1) as usize;
        let fit = List::fit(r, row);
        let top = self.top.min(self.chosen).max((self.chosen + 1).saturating_sub(fit));
        self.go(r, row, top as i64);
    }
    /// Roda mouse menggeser tiga baris sekali putar.
    pub fn wheel(&mut self, r: Rect, row: f32, by: f32) {
        self.go(r, row, self.top as i64 - (by * 3.0).round() as i64);
    }
    /// Jalur dan pegangan batang gulirnya, bila barisnya tidak muat.
    fn bar(&self, r: Rect, row: f32) -> Option<(Rect, Rect)> {
        let (fit, lane) = (List::fit(r, row), rect(r.right() - BAR, r.y + ARROW, BAR, r.h - 2.0 * ARROW));
        (self.count > fit).then(|| {
            let long = (lane.h * fit as f32 / self.count as f32).max(8.5);
            (lane, rect(lane.x, lane.y + (lane.h - long) * self.top as f32 / (self.count - fit) as f32, BAR, long))
        })
    }
    /// Tekanan di batang gulirnya; benar bila memang di sana.
    pub fn press(&mut self, r: Rect, row: f32, (x, y): (f32, f32)) -> bool {
        let Some((lane, thumb)) = self.bar(r, row).filter(|_| r.has((x, y)) && x >= r.right() - BAR) else { return false };
        let page = List::fit(r, row) as i64;
        let by = if y < lane.y { -1 } else if y >= lane.bottom() { 1 } else if y < thumb.y { -page } else if y >= thumb.bottom() { page } else { 0 };
        if by == 0 { self.grab = Some(y - thumb.y) } else { self.go(r, row, self.top as i64 + by) }
        true
    }
    pub fn drag(&mut self, r: Rect, row: f32, y: f32) -> bool {
        let (Some(held), Some((lane, thumb))) = (self.grab, self.bar(r, row)) else { return false };
        let share = (y - held - lane.y) / (lane.h - thumb.h).max(1.0);
        self.go(r, row, (share * (self.count - List::fit(r, row)) as f32).round() as i64);
        true
    }
    pub fn release(&mut self) -> bool {
        self.grab.take().is_some()
    }
    /// Baris di titik ini.
    pub fn at(&self, r: Rect, row: f32, (x, y): (f32, f32)) -> Option<usize> {
        let inside = r.has((x, y)) && (self.bar(r, row).is_none() || x < r.right() - BAR);
        Some(self.top + ((y - r.y) / row) as usize).filter(|i| inside && *i < self.count)
    }
    /// `draw` mengisi baris ke sekian di kotaknya.
    pub fn draw(&self, ui: &mut Ui, look: &Fluent, r: Rect, row: f32, act: impl Fn(usize) -> Act, draw: impl Fn(&mut Ui, usize, Rect)) {
        let g = ui.g;
        let bar = self.bar(r, row);
        let wide = r.w - if bar.is_some() { BAR } else { 0.0 };
        g.clip(r);
        for i in self.top..self.count {
            let b = rect(r.x, r.y + (i - self.top) as f32 * row, wide, row);
            if b.y >= r.bottom() {
                break;
            }
            let over = ui.over(b) && r.has(ui.mouse.unwrap_or_default());
            let back = match i == self.chosen {
                true => look.strong.fade(if look.light { 0.4 } else { 0.6 } + if over { 0.2 } else { 0.0 }),
                false => if over { look.veil(0x0B, 0x0F) } else { WHITE.fade(0.0) },
            };
            g.fill(sharp(g, b.inset(1.0, 1.0)), 0.0, back);
            draw(ui, i, b);
            ui.hit(b.cross(&r), act(i));
        }
        g.unclip();
        let Some((lane, thumb)) = bar else { return };
        // Batangnya menebal dan panahnya muncul selama ditunjuk.
        let whole = rect(lane.x, r.y, BAR, r.h);
        let wide = if ui.over(whole) || self.grab.is_some() { 6.0 } else { 2.0 };
        if wide > 2.0 {
            g.fill(whole, 6.0, look.pick(rgb(0x2C2C2C), rgb(0xF9F9F9)));
            for (glyph, y) in [("\u{EDDB}", r.y), ("\u{EDDC}", r.bottom() - ARROW)] {
                ui.glyph(glyph, rect(lane.x, y, BAR, ARROW), 8.0, look.strong_edge());
            }
        }
        g.fill(rect(thumb.cx() - wide / 2.0, thumb.y + 1.0, wide, thumb.h - 2.0), wide / 2.0, look.strong_edge());
    }
}

/// Jendela pemilih: kolom cari di atas, daftar di tengah, dan tombol di bawah. Ukurannya boleh diubah.
pub struct Sheet {
    window: Option<Plain>,
    board: Board,
    pub list: List,
    look: Option<Fluent>,
    field: FieldId,
    /// Tinggi baris daftarnya.
    row: f32,
    pub stale: bool,
    drawn: f64,
}
/// Yang diminta pengguna lewat masukan terakhirnya.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Told {
    Nothing,
    Close,
    Accept,
}
/// Letak isinya: kolom cari, petunjuknya, daftarnya, dan tepi atas tombol-tombolnya.
pub struct Plan {
    pub search: Rect,
    pub hint: Rect,
    pub list: Rect,
    pub foot: f32,
}

impl Sheet {
    pub fn new(field: FieldId, row: f32) -> Sheet {
        Sheet { window: None, board: Board::default(), list: List::default(), look: None, field, row, stale: false, drawn: 0.0 }
    }
    /// Membuka jendelanya; yang sudah terbuka hanya dibawa ke depan. `size` ukuran isinya dan `least` ukuran terkecil seluruh jendelanya.
    pub fn open(&mut self, a: &mut App, title: &str, size: (f32, f32), least: (u16, u16)) -> bool {
        if let Some(w) = &self.window {
            w.front();
            return false;
        }
        let look = Fluent::of(a.light);
        let Ok(window) = Plain::new(&Kind { title, size, least: Some(least), dialog: Some(a.options_hwnd()), back: look.back(), dark: !a.light }) else { return false };
        a.set_field(self.field, "");
        *self = Sheet { window: Some(window), look: Some(look), ..Sheet::new(self.field, self.row) };
        self.board.set_focus(Some(self.field));
        self.board.set_tip(look.tip());
        true
    }
    pub fn front(&self) {
        if let Some(w) = &self.window {
            w.front();
        }
    }
    pub fn close(&mut self) {
        *self = Sheet::new(self.field, self.row);
    }
    pub fn is_open(&self) -> bool {
        self.window.is_some()
    }
    pub fn id(&self) -> Option<isize> {
        self.window.as_ref().map(Plain::id)
    }
    pub fn look(&self, a: &App) -> Fluent {
        self.look.unwrap_or_else(|| Fluent::of(a.light))
    }
    /// Setelah tema Windows berganti.
    pub fn dress(&mut self, a: &App) {
        let look = Fluent::of(a.light);
        if let Some(w) = &mut self.window {
            w.dress(look.back(), !a.light);
            self.board.set_tip(look.tip());
            (self.look, self.stale) = (Some(look), true);
        }
    }
    /// Susunan untuk ukuran jendelanya sekarang; `hint` tinggi petunjuk di bawah kolom carinya.
    pub fn plan(&self, hint: f32) -> Plan {
        let (size, k) = self.window.as_ref().map_or(((0, 0), 1.0), |w| (w.size(), w.scale()));
        Plan::of((size.0 as f32 / k, size.1 as f32 / k), hint)
    }

    /// Mengolah masukan jendelanya. `list` tempat daftarnya.
    pub fn input(&mut self, a: &mut App, pane: Pane, list: Rect) -> Told {
        let Some(window) = self.window.take() else { return Told::Nothing };
        let (view, row): (View, f32) = ((window.scale(), 0.0, 0.0), self.row);
        let at = |x: i32, y: i32| (x as f32 / view.0, y as f32 / view.0);
        let (mut told, mut rest) = (Told::Nothing, None);
        match pane {
            Pane::Close => told = Told::Close,
            Pane::Key(k) if VIRTUAL_KEY(k) == VK_ESCAPE => told = Told::Close,
            Pane::Key(k) if VIRTUAL_KEY(k) == VK_RETURN => told = Told::Accept,
            Pane::Key(k) if matches!(VIRTUAL_KEY(k), VK_UP | VK_DOWN) => self.list.step(list, row, if VIRTUAL_KEY(k) == VK_UP { -1 } else { 1 }),
            Pane::Wheel(by) => self.list.wheel(list, row, by),
            Pane::Down(x, y) if self.list.press(list, row, at(x, y)) => {}
            Pane::Move(_, y) if self.list.drag(list, row, at(0, y).1) => {}
            Pane::Up(..) if self.list.release() => {}
            Pane::Double(x, y) => match self.list.at(list, row, at(x, y)) {
                Some(i) => (self.list.chosen, told) = (i, Told::Accept),
                None => rest = Some(pane),
            },
            Pane::Paint | Pane::Blur => {}
            _ => rest = Some(pane),
        }
        if let Some(pane) = rest {
            let board = &mut self.board;
            a.board_pane(board, view, pane);
            board.set_focus(Some(self.field));
            if let Pane::Move(x, y) = pane {
                window.track();
                cursor_over(window.hwnd, if matches!(board.act_at(view, x, y), Some(Act::Focus(_))) { Shape::Text } else { Shape::Arrow });
            }
        }
        (self.window, self.stale) = (Some(window), true);
        told
    }
    /// Kapan kursornya berkedip lagi, atau sekarang bila ada yang berubah.
    pub fn wake(&self, now: f64) -> Option<f64> {
        self.window.as_ref().map(|_| if self.stale { now } else { self.drawn + 266.0 })
    }
    pub fn due(&self, now: f64) -> bool {
        self.window.is_some() && (self.stale || now - self.drawn > 265.0)
    }
}
impl Plan {
    fn of((w, h): (f32, f32), hint: f32) -> Plan {
        let r = rect(16.0, 16.0, w - 32.0, h - 32.0);
        let (search, foot) = (rect(r.x, r.y, r.w, FIELD), r.bottom() - BUTTON);
        let hint = rect(r.x + 2.0, search.bottom() + 6.0, r.w - 2.0, hint);
        let top = hint.bottom() + 10.0;
        Plan { search, hint, list: rect(r.x, top, r.w, foot - 14.0 - top), foot }
    }
}

/// Melukis jendela pemilih milik sebuah fitur; `sheet` mengambilnya dari fitur itu.
pub fn paint<T>(a: &mut App, part: &mut T, sheet: fn(&mut T) -> &mut Sheet, draw: impl Fn(&T, &App, &mut Ui)) {
    let s = sheet(part);
    (s.stale, s.drawn) = (false, a.now());
    let Some(mut window) = s.window.take() else { return };
    let (size, view, glass) = (window.size(), (window.scale(), 0.0, 0.0), window.glass);
    if let Some(surface) = window.take() {
        // Ukurannya masih dibaca dari jendelanya selama isinya digambar.
        sheet(part).window = Some(window);
        draw_on(a, part, sheet, &surface, view, if glass { None } else { Some(size) }, draw);
        window = match sheet(part).window.take() {
            Some(w) => w,
            None => return,
        };
        window.present(surface, None);
    }
    sheet(part).window = Some(window);
}
/// `solid` ukuran jendelanya bila latarnya harus diwarnai sendiri.
fn draw_on<T>(a: &mut App, part: &mut T, sheet: fn(&mut T) -> &mut Sheet, surface: &Surface, view: View, solid: Option<(i32, i32)>, draw: impl Fn(&T, &App, &mut Ui)) {
    let (look, mut board, th) = (sheet(part).look(a), std::mem::take(&mut sheet(part).board), a.th);
    a.draw_board(&mut board, view, surface, th, |a, ui| {
        // Jendela ini tidak membulatkan letak isinya.
        ui.g.grid.set(0.0);
        if let Some((w, h)) = solid {
            ui.g.fill(rect(0.0, 0.0, w as f32 / view.0, h as f32 / view.0), 0.0, look.back());
        }
        draw(part, a, ui);
    });
    sheet(part).board = board;
}
/// Memotret jendela pemilihnya pada skala ini, tanpa menampilkannya.
#[cfg(test)]
pub fn photo<T>(a: &mut App, part: &mut T, sheet: fn(&mut T) -> &mut Sheet, k: f32, draw: impl Fn(&T, &App, &mut Ui)) -> Option<Surface> {
    let w = sheet(part).window.as_ref()?;
    let (size, own) = (w.size(), w.scale());
    let whole = ((size.0 as f32 / own * k).round() as i32, (size.1 as f32 / own * k).round() as i32);
    let s = Surface::new(whole.0, whole.1).ok()?;
    draw_on(a, part, sheet, &s, (k, 0.0, 0.0), Some(whole), draw);
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daftar_digulir_per_baris() {
        let (r, mut l) = (rect(0.0, 10.0, 200.0, 250.0), List::default());
        l.reset(12);
        for _ in 0..5 {
            l.step(r, 50.0, 1);
        }
        assert_eq!((l.chosen, l.top), (5, 1), "baris terpilih selalu terlihat utuh");
        l.wheel(r, 50.0, -1.0);
        assert_eq!((l.top, l.at(r, 50.0, (20.0, 61.0))), (4, Some(5)));
        l.wheel(r, 50.0, -9.0);
        assert_eq!(l.top, 7, "berhenti di baris terakhir");
        // Pegangannya ditarik dari bawah sampai ke atas.
        let (lane, thumb) = l.bar(r, 50.0).unwrap();
        assert!((thumb.bottom() - lane.bottom()).abs() < 0.01);
        assert!(l.press(r, 50.0, (195.0, thumb.y + 3.0)) && l.drag(r, 50.0, lane.y));
        assert_eq!((l.top, l.release(), l.release()), (0, true, false));
        assert!(l.press(r, 50.0, (195.0, lane.bottom() - 1.0)) && l.top == 5, "sehalaman");
        l.reset(5);
        assert!(l.bar(r, 50.0).is_none() && !l.press(r, 50.0, (195.0, 20.0)));
    }
}
