//! Jendela Pengaturan. Susunan, nama, dan perilakunya mengikuti HanzDeck versi C#.
mod keyboard;
mod sections;
mod window;

use crate::{
    Field, FieldId,
    app::App,
    field::Go,
    geom::{Rect, rect},
    lang::t,
    gfx::{Gfx, Surface, Txt},
    parts::{Call, flyout::{Asked, TIP_WAIT}},
    settings::Settings,
    theme::{Color, ORANGE, WHITE, hex, rgb, rgba},
    win::{shell, window::{self as keys, Pane}},
};
pub use sections::{Rows, SECTIONS, filled};
use std::{borrow::Cow, cell::RefCell, rc::Rc};
use window::Frame;
pub use window::recording;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

pub type Set = Rc<dyn Fn(&mut Settings)>;
pub type SetNumber = Rc<dyn Fn(&mut Settings, i32)>;
pub type SetText = Rc<dyn Fn(&mut Settings, String)>;

/// Perintah yang butuh lebih dari sekadar mengubah setelan.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    Startup(bool),
    Preset(usize),
    Compact,
    Export,
    Import,
    DataFolder,
    /// Membuka catatan galat, dan lisensi pustaka yang dipakai.
    Errors,
    Licenses,
    /// Memilih kota untuk jadwal salat, atau kota khusus cuaca.
    City(bool),
    Center,
    TryAlert,
    TryTone,
    TryHud,
    AzanFile,
    FillTimes,
}

pub enum Editor {
    Switch { on: bool, enabled: bool, set: Set },
    /// Sakelar yang menjalankan perintah sebuah fitur, bukan mengubah setelan.
    Turn { on: bool, enabled: bool, call: Call },
    Startup(bool),
    Choice { options: Vec<(String, Set)>, now: Option<usize> },
    Range { min: i32, max: i32, step: i32, value: i32, show: fn(i32) -> String, set: SetNumber, enabled: bool },
    Buttons(Vec<(&'static str, Action)>),
    /// Satu tombol yang namanya berubah-ubah, dan mati selama pekerjaannya berjalan. Namanya sudah diterjemahkan.
    Press { label: String, on: bool, call: Call },
    Accent(usize),
    Color { now: String, set: SetText },
    Entry { now: String, hint: &'static str, set: SetText, valid: fn(&str) -> bool },
    /// Beberapa baris teks, memenuhi lebar barisnya.
    Lines { now: String, set: SetText },
    /// Beberapa baris teks dengan judul di atasnya; tingginya mengikuti isinya.
    Text { now: String, set: SetText },
    /// Keterangan singkat diikuti tombolnya, misalnya "Tersimpan" dan Hapus.
    Said(String, Vec<(&'static str, Action)>),
    /// Kolom rahasia: isinya tertutup, tidak bisa disalin, dan tidak pernah masuk setelan. Yang diketik disimpan di
    /// `App::fields`; Enter sama dengan menekan tombol pertamanya. `long` panjang isinya sekarang.
    Secret { id: FieldId, long: usize, enabled: bool, buttons: Vec<(&'static str, Action)> },
    /// Kolom selebar barisnya dengan tombol di ujungnya. Yang diketik disimpan di `App::fields`; Enter sama dengan tombolnya.
    Ask { id: FieldId, now: String, enabled: bool, button: (&'static str, Call) },
    /// Digambar sendiri oleh fiturnya lewat `Part::drawn`. Lebar 0 berarti selebar barisnya, tanpa nama; tingginya menurut lebar itu.
    Drawn { part: &'static str, what: &'static str, wide: f32, tall: fn(f32) -> f32 },
    /// Isi daftar yang bisa dimatikan dan dihapus.
    Listed { on: bool, switch: Call, remove: Call },
    None,
}

#[derive(Clone)]
pub enum Action {
    Set(Set),
    Do(Cmd),
    Part(Call),
}

/// Daftar yang isinya bisa diurutkan dengan pegangannya.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum List {
    Pages,
    Modules,
    Shortcuts,
    Pins,
    BarLeft,
    BarRight,
    Dock,
}

pub struct Item {
    pub label: String,
    pub note: Option<&'static str>,
    /// Keterangan redup di kiri tombolnya, misalnya nama folder yang dipilih.
    pub value: Option<String>,
    /// Keterangan yang isinya berubah-ubah, ditulis di tempat `note`.
    pub status: String,
    /// Titik berwarna di depan namanya.
    pub dot: Option<Color>,
    pub icon: Option<(&'static str, &'static str)>,
    /// Daftar dan nomornya; None di nomor berarti sedang disembunyikan.
    pub grip: Option<(List, Option<usize>)>,
    pub editor: Editor,
    /// Petunjuk tombol ke sekian; `VALUE` untuk keterangan di kirinya.
    pub tips: Vec<(usize, String)>,
}
/// Nomor petunjuk untuk `Item::value` dan tulisan `Editor::Said`.
pub const VALUE: usize = usize::MAX;

impl Item {
    /// Keterangan di bawah namanya.
    fn about(&self) -> Option<&str> {
        self.note.or((!self.status.is_empty()).then_some(self.status.as_str()))
    }
}

pub enum Row {
    Preview,
    Header(&'static str),
    Note(Cow<'static, str>),
    /// Masalah pada baris di atasnya; sudah diterjemahkan.
    Warn(String),
    Item(Item),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Section(usize),
    Found(usize),
    Find,
    ClearFind,
    Undo,
    Reset,
    Switch(usize),
    Open(usize),
    Pick(usize, usize),
    Slide(usize),
    Button(usize, usize),
    /// Tempat di baris `Editor::Drawn`.
    Call(Call),
    Accent(usize, usize),
    Swatch(usize, usize),
    Type(usize),
    Grip(usize),
    /// Latar di belakang menu.
    Away,
}

#[derive(Clone, Copy, PartialEq)]
enum Typing {
    Find,
    Row(usize),
}


pub struct Options {
    frame: Frame,
    surface: Option<Surface>,
    dirty: bool,
    section: usize,
    /// Hasil pencarian: nomor bagian dan barisnya.
    found: Option<Vec<(usize, Option<String>)>>,
    find: Field,
    field: Field,
    /// Baris yang terakhir diketik rahasia, jadi hanya tampak sebagai titik-titik.
    hidden: bool,
    /// Enter di kolom ini sama dengan menekan tombolnya.
    sends: bool,
    typing: Option<Typing>,
    typed: f64,
    scroll: f32,
    most: f32,
    rail: f32,
    rail_most: f32,
    /// Menu pilihan yang terbuka: nomor baris dan gulirannya.
    menu: Option<(usize, f32, f32)>,
    mouse: Option<(f32, f32)>,
    pressed: Option<Hit>,
    hits: Vec<(Rect, Hit)>,
    /// Baris yang sedang digeser urutannya, dan letak mouse-nya.
    sorting: Option<(usize, f32)>,
    /// Kotak tiap baris saat terakhir digambar.
    rows_at: Vec<Rect>,
    /// Kolom ketik tiap baris, juga bagian yang terpotong tepi jendela.
    entries: Vec<(usize, Rect)>,
    /// Bagian jendela tempat barisnya terlihat, dari atas ke bawah.
    room: (f32, f32),
    /// Petunjuk untuk yang sedang ditunjuk mouse, dan yang terakhir diminta.
    tip: Option<(Rect, String)>,
    asked: Asked,
    /// Tempat yang dituju dengan keyboard, letaknya saat terakhir digambar, dan apakah masih harus digulir ke sana.
    at: Option<Hit>,
    at_rect: Option<Rect>,
    seek: bool,
    undo: Option<Settings>,
    said: Option<(String, f64)>,
    /// Baris yang baru dituju dari pencarian, dan kapan sorotnya hilang.
    mark: Option<(String, f64)>,
}

/// Warna jendela, dengan kepekatan yang selalu cukup untuk dibaca.
pub struct Look {
    pub ink: Color,
    pub muted: Color,
    pub mark: Color,
    pub accent: Color,
    hair: Color,
    pub off: Color,
    pub field: Color,
    menu: Color,
    wash: Color,
    rim: Color,
    sheet: (Color, Color),
    button: (Color, Color),
    desk: (Color, Color),
    side: (Color, Color),
    chosen: Color,
    edge: Color,
}

impl Look {
    fn of(light: bool, accent: Color) -> Look {
        let pick = |dark: Color, pale: Color| if light { pale } else { dark };
        let ground = pick(rgb(0x30343C), rgb(0xECF0F5));
        let goal = pick(WHITE, rgb(0));
        let mut mark = accent;
        while mark.contrast(ground) < 4.5 {
            mark = mark.mix(goal, 0.1);
        }
        Look {
            ink: pick(rgb(0xF6F7FA), rgb(0x181C24)),
            muted: pick(rgb(0xB9BFCB), rgb(0x535D6D)),
            mark,
            accent,
            hair: pick(rgba(0xFFFFFF, 0x1B), rgba(0x15223B, 0x1C)),
            off: pick(rgb(0x696E79), rgb(0xA1A8B5)),
            field: pick(rgba(0x06070E, 0x58), rgba(0xFFFFFF, 0xB3)),
            menu: pick(rgb(0x30343D), rgb(0xFEFEFF)),
            wash: pick(rgba(0xFFFFFF, 0x15), rgba(0x091C38, 0x10)),
            rim: pick(rgba(0xFFFFFF, 0x26), rgba(0x162440, 0x25)),
            sheet: (pick(rgba(0xFFFFFF, 0x14), rgba(0xFFFFFF, 0xFC)), pick(rgba(0xFFFFFF, 0x0D), rgba(0xFFFFFF, 0xCF))),
            button: (pick(rgba(0xFFFFFF, 0x20), rgb(0xFFFFFF)), pick(rgba(0xFFFFFF, 0x15), rgba(0xF2F4F9, 0xEB))),
            desk: (pick(rgb(0x1D222B), rgb(0xE9EFF7)), pick(rgb(0x131418), rgb(0xF5F6F9))),
            side: (Color { a: 0.14, ..accent }, pick(rgba(0x3F4659, 0x46), rgba(0xE5EAF3, 0xB7))),
            chosen: Color { a: 0.2, ..accent },
            edge: Color { a: if light { 0.55 } else { 0.33 }, ..accent },
        }
    }
}

/// Alat untuk fitur yang menggambar barisnya sendiri.
pub struct Paper<'a> {
    pub g: &'a Gfx,
    pub look: &'a Look,
    mouse: Option<(f32, f32)>,
    pressed: Option<Hit>,
    /// Bagian jendela yang terlihat, dari atas ke bawah.
    room: (f32, f32),
    tip: RefCell<Option<(Rect, String)>>,
}
impl Paper<'_> {
    /// Petunjuk yang muncul bila mouse diam di daerah ini.
    pub fn tip(&self, r: Rect, text: impl Into<String>) {
        if self.over(r) {
            *self.tip.borrow_mut() = Some((r, text.into()));
        }
    }
    /// Salah bila daerah ini tergulir keluar, jadi tidak perlu digambar.
    pub fn seen(&self, r: Rect) -> bool {
        r.bottom() > self.room.0 && r.y < self.room.1
    }
    pub fn over(&self, r: Rect) -> bool {
        self.mouse.is_some_and(|m| r.has(m))
    }
    /// Lebar tombol dengan tulisan ini.
    pub fn wide(&self, label: &str) -> f32 {
        button_width(self.g, label)
    }
    /// Menggambar sakelar.
    pub fn switch(&self, r: Rect, on: bool, enabled: bool) {
        draw_switch(self.g, self.look, r, on, enabled);
    }
    /// Menggambar tombol; `call` perintahnya, supaya yang sedang ditekan tampak tertekan. `main` untuk tombol utama.
    pub fn button(&self, r: Rect, label: &str, on: bool, main: bool, call: Call) {
        let down = on && self.pressed == Some(Hit::Call(call)) && self.over(r);
        draw_button(self.g, self.look, r, label, on, down, on && self.over(r), main);
    }
}
fn draw_switch(g: &Gfx, look: &Look, r: Rect, on: bool, enabled: bool) {
    let share = if enabled { 1.0 } else { 0.4 };
    g.fill(r, 13.0, if on { look.accent } else { look.off }.fade(share));
    g.dot(if on { r.right() - 13.0 } else { r.x + 13.0 }, r.cy(), 11.0, WHITE.fade(share));
}
/// Tombol di jendela Pengaturan.
#[allow(clippy::too_many_arguments)]
fn draw_button(g: &Gfx, look: &Look, r: Rect, label: &str, on: bool, down: bool, over: bool, main: bool) {
    let label = &t(label);
    let share = if !on { 0.45 } else if down { 0.75 } else { 1.0 };
    let ink = if main {
        g.fill(r, 8.0, look.accent.fade(share));
        if look.accent.contrast(WHITE) >= 3.0 { WHITE } else { rgb(0x181C24) }
    } else {
        g.fade_fill(r, 8.0, look.button.0.fade(share), look.button.1.fade(share));
        g.frame(r.inset(0.5, 0.5), 8.0, look.rim, 1.0);
        look.ink
    };
    if over {
        g.fill(r, 8.0, look.wash);
    }
    g.text(label, r, if is_icon(label) { Txt::icon(12.0, ink.fade(share)) } else { Txt::new(13.0, ink.fade(share)).center() });
}

const BACK: [(&str, &str); 8] = [("Biru malam", "#16213A"), ("Arang", "#1E1F24"), ("Hutan", "#12291F"), ("Anggur", "#3A1626"), ("Kopi", "#2B1D14"), ("Ungu tua", "#2A1C4A"), ("Krem", "#F3E9D8"), ("Kabut", "#DDE3EA")];
const MENU_ROW: f32 = 33.0;
const MENU_MOST: f32 = 335.0;

impl App {
    /// Jendela Pengaturan, sebagai pemilik dialog.
    pub fn options_hwnd(&self) -> windows::Win32::Foundation::HWND {
        // Dialog yang dibuka jendela lain, misalnya pengenalan, mengikuti jendela itu.
        if !self.owner().is_invalid() { self.owner() } else { self.options.as_ref().map(|o| o.frame.hwnd).unwrap_or_default() }
    }

    /// Membuka jendela Pengaturan, atau memindahkan yang sudah terbuka ke bagian ini.
    pub fn open_options(&mut self, section: Option<&str>) {
        let at = section.and_then(|s| SECTIONS.iter().position(|x| x.title == s));
        self.close_notch();
        if let Some(o) = &mut self.options {
            if let Some(at) = at {
                (o.section, o.scroll, o.found) = (at, 0.0, None);
            }
            o.dirty = true;
            return o.frame.front();
        }
        let Ok(frame) = Frame::new(self.k_options()) else { return };
        self.options = Some(Options {
            frame,
            surface: None,
            dirty: true,
            section: at.unwrap_or(0),
            found: None,
            find: Field::default(),
            field: Field::default(),
            hidden: false,
            sends: false,
            typing: None,
            typed: 0.0,
            scroll: 0.0,
            most: 0.0,
            rail: 0.0,
            rail_most: 0.0,
            menu: None,
            tip: None,
            asked: Asked::default(),
            at: None,
            at_rect: None,
            seek: false,
            mouse: None,
            pressed: None,
            hits: vec![],
            sorting: None,
            rows_at: vec![],
            entries: vec![],
            room: (0.0, 0.0),
            undo: None,
            said: None,
            mark: None,
        });
    }

    fn k_options(&self) -> (i32, i32, i32, i32) {
        keys::monitor("").work
    }

    fn option_rows(&self) -> Vec<Row> {
        sections::build(self, self.options.as_ref().map_or(0, |o| o.section))
    }

    /// Mengubah setelan lewat satu baris di jendela ini.
    pub fn change(&mut self, f: impl FnOnce(&mut Settings)) {
        let mut next = self.set.clone();
        f(&mut next);
        self.use_settings(next);
        if let Some(o) = &mut self.options {
            o.dirty = true;
        }
    }
    /// Menggambar ulang jendela ini bila terbuka.
    pub fn repaint_options(&mut self) {
        if let Some(o) = &mut self.options {
            o.dirty = true;
        }
    }
    pub fn say(&mut self, text: impl Into<String>, undo: Option<Settings>) {
        let now = self.now();
        if let Some(o) = &mut self.options {
            // Kabar yang bisa diurungkan tetap tampil sampai ada perubahan lain.
            let until = now + if undo.is_some() { 1e12 } else { 4000.0 };
            (o.said, o.undo, o.dirty) = (Some((t(&text.into()), until)), undo, true);
        }
    }

    pub fn paint_options(&mut self) {
        let now = self.now();
        let Some(mut o) = self.options.take() else { return };
        o.tick(now);
        if o.dirty {
            o.dirty = false;
            let (w, h) = o.frame.size();
            if w > 0 && h > 0 {
                if o.surface.as_ref().is_none_or(|s| (s.w, s.h) != (w, h)) {
                    o.surface = None;
                    o.surface = Surface::new(w, h).ok();
                }
                if let Some(s) = o.surface.take() {
                    if o.draw(self, &s, now).is_ok() {
                        o.frame.present(&s);
                    }
                    let tip = o.tip.take().filter(|_| o.pressed.is_none() && o.menu.is_none());
                    o.asked.tell(self, tip.map(|(r, text)| (r, text, TIP_WAIT)), self.th);
                    o.surface = Some(s);
                }
            }
        }
        self.options = Some(o);
    }

    pub fn options_input(&mut self, p: Pane) {
        // Selama pintasan keyboard direkam, semua tombolnya ke perekam.
        if let Pane::Key(key) = p
            && self.record_key(key)
        {
            return;
        }
        if matches!(p, Pane::Blur) {
            self.stop_recording();
        }
        let now = self.now();
        let Some(o) = &mut self.options else { return };
        let k = o.frame.scale();
        let at = |x: i32, y: i32| (x as f32 / k, y as f32 / k);
        match p {
            Pane::Close => {
                self.commit();
                self.options = None;
                self.renew_gfx();
            }
            Pane::Paint => o.dirty = true,
            Pane::Double(..) | Pane::Right(..) | Pane::Middle(..) | Pane::Moved => {}
            Pane::Leave => (o.mouse, o.dirty) = (None, true),
            Pane::Blur => self.commit(),
            Pane::Move(x, y) => {
                o.frame.track();
                let m = at(x, y);
                (o.mouse, o.dirty) = (Some(m), true);
                keys::cursor_over(o.frame.hwnd, match o.hit(m) {
                    _ if o.sorting.is_some() => keys::Shape::UpDown,
                    Some(Hit::Grip(_)) => keys::Shape::UpDown,
                    Some(Hit::Type(_) | Hit::Find) => keys::Shape::Text,
                    Some(Hit::Swatch(..) | Hit::Call(("wallpaper", "palet", _))) => keys::Shape::Hand,
                    _ => keys::Shape::Arrow,
                });
                if let Some(Hit::Slide(row)) = o.pressed {
                    self.slide_option(row, m.0);
                } else if let Some((_, y)) = &mut o.sorting {
                    *y = m.1;
                } else if let (Some(Hit::Type(_) | Hit::Find), Some(_)) = (o.pressed, o.typing) {
                    self.point_option(m, true);
                }
            }
            Pane::Down(x, y) => {
                let m = at(x, y);
                let hit = o.hit(m);
                (o.mouse, o.pressed, o.dirty, o.at) = (Some(m), hit, true, None);
                let keep = matches!((hit, o.typing), (Some(Hit::Find), Some(Typing::Find))) || matches!((hit, o.typing), (Some(Hit::Type(a)), Some(Typing::Row(b))) if a == b);
                if !keep {
                    self.commit();
                }
                match hit {
                    Some(Hit::Slide(row)) => self.slide_option(row, m.0),
                    Some(Hit::Grip(row)) => {
                        if let Some(o) = &mut self.options {
                            o.sorting = Some((row, m.1));
                        }
                    }
                    Some(Hit::Type(_) | Hit::Find) => self.type_in(hit, m, now),
                    _ => {}
                }
            }
            Pane::Up(x, y) => {
                let m = at(x, y);
                let (hit, pressed) = (o.hit(m), o.pressed.take());
                o.dirty = true;
                if let Some((row, y)) = o.sorting.take() {
                    return self.drop_row(row, y);
                }
                if let (Some(a), Some(b)) = (pressed, hit)
                    && a == b
                {
                    self.run_option(a, now);
                }
            }
            Pane::Wheel(by) => o.wheel(by),
            Pane::Key(key) => self.option_key(VIRTUAL_KEY(key), now),
            Pane::Char(c) => {
                if c >= 32 && c != 127 && !keys::held(VK_CONTROL) {
                    let text = String::from_utf16_lossy(&[c]);
                    self.edit_option(|f| f.insert(&text, 2000), now);
                }
            }
        }
    }

    fn slide_option(&mut self, row: usize, x: f32) {
        let rows = self.option_rows();
        let Some(Row::Item(Item { editor: Editor::Range { min, max, step, value, set, .. }, .. })) = rows.get(row) else { return };
        let Some(o) = &self.options else { return };
        let Some((r, _)) = o.hits.iter().find(|h| h.1 == Hit::Slide(row)) else { return };
        let share = ((x - r.x - 9.0) / (r.w - 18.0)).clamp(0.0, 1.0);
        let n = *min + (((max - min) as f32 * share / *step as f32).round() as i32) * step;
        let n = n.clamp(*min, *max);
        if n != *value {
            let set = set.clone();
            self.change(|s| set(s, n));
        }
    }

    fn type_in(&mut self, hit: Option<Hit>, m: (f32, f32), now: f64) {
        let rows = self.option_rows();
        let Some(o) = &mut self.options else { return };
        let to = match hit {
            Some(Hit::Find) => Typing::Find,
            Some(Hit::Type(row)) => Typing::Row(row),
            _ => return,
        };
        if o.typing != Some(to) {
            if let (Typing::Row(row), true) = (to, true) {
                let text = match rows.get(row) {
                    Some(Row::Item(Item { editor: Editor::Entry { now, .. } | Editor::Lines { now, .. } | Editor::Text { now, .. } | Editor::Color { now, .. } | Editor::Ask { now, .. }, .. })) => now.clone(),
                    Some(Row::Item(Item { editor: Editor::Secret { id, .. }, .. })) => self.fields.get(id).map_or(String::new(), |f| f.text.clone()),
                    _ => return,
                };
                o.field.set(&text);
            }
            o.hidden = matches!(to, Typing::Row(r) if matches!(rows.get(r), Some(Row::Item(Item { editor: Editor::Secret { .. }, .. }))));
            o.sends = o.hidden || matches!(to, Typing::Row(r) if matches!(rows.get(r), Some(Row::Item(Item { editor: Editor::Ask { .. }, .. }))));
            o.typing = Some(to);
        }
        o.typed = now;
        self.point_option(m, keys::held(VK_SHIFT));
    }

    fn point_option(&mut self, m: (f32, f32), extend: bool) {
        let Some(mut o) = self.options.take() else { return };
        if let Some((r, lines)) = o.typing_box() {
            let hidden = o.covered();
            let text = o.active().map(|f| shown(&f.text, hidden).into_owned()).unwrap_or_default();
            if let Ok(l) = self.gfx().layout(&text, &entry_text(WHITE, lines), if lines { r.w - 20.0 } else { 100_000.0 }, 100_000.0)
                && let Some(f) = o.active()
            {
                let (x, y) = if lines { (m.0 - r.x - 10.0, m.1 - r.y - 8.0 + f.shift) } else { (m.0 - r.x - 10.0 + f.shift, 5.0) };
                f.point(&l, x, y, extend);
            }
        }
        self.options = Some(o);
    }

    fn edit_option(&mut self, f: impl FnOnce(&mut Field), now: f64) {
        let Some(mut o) = self.options.take() else { return };
        let (place, hidden) = (o.typing_box(), o.covered());
        if let Some(field) = o.active() {
            f(field);
            if let Some((r, lines)) = place
                && let Ok(l) = self.gfx().layout(&shown(&field.text, hidden), &entry_text(WHITE, lines), if lines { r.w - 20.0 } else { 100_000.0 }, 100_000.0)
            {
                field.follow(&l, r.w - 20.0, r.h - 16.0, lines);
            }
        }
        (o.typed, o.dirty) = (now, true);
        match o.typing {
            Some(Typing::Find) => {
                let words: Vec<String> = o.find.text.to_lowercase().split_whitespace().map(str::to_owned).collect();
                self.options = Some(o);
                let found = (!words.is_empty()).then(|| self.search(&words));
                if let Some(o) = &mut self.options {
                    (o.found, o.rail) = (found, 0.0);
                }
                return;
            }
            _ => {}
        }
        self.options = Some(o);
    }

    /// Semua baris di semua bagian yang memuat kata-katanya.
    fn search(&self, words: &[String]) -> Vec<(usize, Option<String>)> {
        let mut all: Vec<(usize, Option<String>)> = vec![];
        for (i, s) in SECTIONS.iter().enumerate().filter(|s| sections::filled(self, s.1.title)) {
            let fits = |row: &str| {
                let text = format!("{row} {}", t(s.title)).to_lowercase();
                words.iter().all(|w| text.contains(w.as_str()))
            };
            if fits("") {
                all.push((i, None));
            }
            for r in sections::build(self, i) {
                let label = match r {
                    Row::Header(h) if h != s.title => h.to_owned(),
                    Row::Item(x) if !x.label.is_empty() => x.label,
                    _ => continue,
                };
                if fits(&label) && !all.contains(&(i, Some(label.clone()))) {
                    all.push((i, Some(label)));
                }
            }
        }
        all.sort_by_key(|t| t.1.is_some());
        all.truncate(40);
        all
    }

    /// Menyimpan isi kolom ketik; isi yang tidak sah dikembalikan ke nilai sebelumnya.
    fn commit(&mut self) {
        let rows = self.option_rows();
        let Some(o) = &mut self.options else { return };
        let Some(typing) = o.typing.take() else { return };
        o.dirty = true;
        let Typing::Row(row) = typing else { return };
        let text = o.field.text.trim().to_owned();
        let Some(Row::Item(item)) = rows.into_iter().nth(row) else { return };
        // Ketikan rahasia tidak pernah disimpan ke baris lain, yang isinya masuk berkas setelan.
        if o.hidden != matches!(item.editor, Editor::Secret { .. }) {
            return;
        }
        match item.editor {
            Editor::Entry { now, set, valid, .. } if text != now && valid(&text) => self.change(|s| set(s, text)),
            Editor::Lines { now, set } | Editor::Text { now, set } if text != now => self.change(|s| set(s, text)),
            Editor::Secret { id, .. } => {
                o.field.set("");
                self.set_field(id, &text);
            }
            Editor::Ask { id, .. } => self.set_field(id, &text),
            Editor::Color { now, set } => {
                let text = if text.starts_with('#') { text } else { format!("#{text}") }.to_uppercase();
                if crate::settings::is_hex(&text) && !text.eq_ignore_ascii_case(&now) {
                    self.change(|s| set(s, text));
                }
            }
            _ => {}
        }
    }

    fn option_key(&mut self, k: VIRTUAL_KEY, now: f64) {
        if self.focus_key(k, now) {
            return;
        }
        let (ctrl, shift) = (keys::held(VK_CONTROL), keys::held(VK_SHIFT));
        let Some(o) = &mut self.options else { return };
        o.dirty = true;
        if ctrl && k == VK_F {
            self.commit();
            if let Some(o) = &mut self.options {
                (o.typing, o.typed) = (Some(Typing::Find), now);
                o.find.all();
            }
            return;
        }
        if k == VK_ESCAPE {
            if o.menu.take().is_some() {
                o.typing = None;
            } else if o.typing == Some(Typing::Find) && !o.find.text.is_empty() {
                o.find.set("");
                o.found = None;
            } else {
                o.typing = None;
            }
            return;
        }
        let lines = matches!(o.typing_box(), Some((_, true)));
        let hwnd = o.frame.hwnd;
        match k {
            VK_RETURN if o.typing == Some(Typing::Find) => {
                if o.found.as_ref().is_some_and(|f| !f.is_empty()) {
                    self.run_option(Hit::Found(0), now);
                }
            }
            VK_RETURN if !lines => {
                let pressed = o.typing.filter(|_| o.covered() || o.sends);
                self.commit();
                if let Some(Typing::Row(row)) = pressed {
                    self.run_option(Hit::Button(row, 0), now);
                }
            }
            VK_RETURN => self.edit_option(|f| f.insert("\n", 2000), now),
            VK_A if ctrl => self.edit_option(Field::all, now),
            VK_C | VK_X if ctrl && o.covered() => {}
            VK_C | VK_X if ctrl => {
                if let Some(f) = o.active().filter(|f| !f.chosen().is_empty()) {
                    shell::copy(hwnd, f.chosen());
                    if k == VK_X {
                        self.edit_option(|f| f.insert("", 2000), now);
                    }
                }
            }
            VK_V if ctrl => {
                let text = shell::paste(hwnd);
                let text = if lines { text } else { text.replace('\n', " ") };
                self.edit_option(|f| f.insert(&text, 2000), now);
            }
            VK_BACK => self.edit_option(|f| f.erase(if ctrl { Go::WordLeft } else { Go::Left }), now),
            VK_DELETE => self.edit_option(|f| f.erase(if ctrl { Go::WordRight } else { Go::Right }), now),
            VK_LEFT => self.edit_option(|f| f.go(if ctrl { Go::WordLeft } else { Go::Left }, shift), now),
            VK_RIGHT => self.edit_option(|f| f.go(if ctrl { Go::WordRight } else { Go::Right }, shift), now),
            VK_HOME => self.edit_option(|f| f.go(Go::Home, shift), now),
            VK_END => self.edit_option(|f| f.go(Go::End, shift), now),
            _ => {}
        }
    }

    fn run_option(&mut self, hit: Hit, now: f64) {
        let rows = self.option_rows();
        let Some(o) = &mut self.options else { return };
        o.dirty = true;
        let item = |row: usize| rows.get(row).and_then(|r| if let Row::Item(i) = r { Some(i) } else { None });
        match hit {
            Hit::Section(i) => (o.section, o.scroll, o.menu) = (i, 0.0, None),
            Hit::Found(i) => {
                let Some((section, row)) = o.found.as_ref().and_then(|f| f.get(i)).cloned() else { return };
                (o.section, o.scroll, o.menu) = (section, 0.0, None);
                o.mark = row.map(|r| (r, now + 1700.0));
            }
            Hit::ClearFind => {
                o.find.set("");
                o.found = None;
            }
            Hit::Away => (o.menu, o.typing) = (None, None),
            Hit::Undo => {
                if let Some(before) = o.undo.take() {
                    self.change(|s| *s = before);
                    self.say("Pengaturan sebelumnya kembali.", None);
                }
            }
            Hit::Reset => {
                let before = self.set.clone();
                self.change(|s| *s = s.fresh());
                self.say("Semua pengaturan kembali ke bawaan. Kalender, lokasi, dan catatan tidak dihapus.", Some(before));
            }
            Hit::Switch(row) => match item(row).map(|i| &i.editor) {
                Some(Editor::Switch { set, .. }) => {
                    let set = set.clone();
                    self.change(|s| set(s));
                }
                Some(Editor::Turn { call, .. }) => self.order(*call),
                Some(Editor::Startup(on)) => self.command(Cmd::Startup(!on), now),
                Some(Editor::Listed { switch, .. }) => self.order(*switch),
                _ => {}
            },
            Hit::Open(row) => o.menu = if o.menu.is_some_and(|m| m.0 == row) { None } else { Some((row, 0.0, 0.0)) },
            Hit::Pick(row, n) => {
                o.menu = None;
                if let Some(Editor::Choice { options, .. }) = item(row).map(|i| &i.editor)
                    && let Some((_, set)) = options.get(n)
                {
                    let (set, tone) = (set.clone(), item(row).is_some_and(|i| i.label == "Nada"));
                    let full = item(row).is_some_and(|i| i.label == crate::parts::dock::EXTRA) && self.set.dock_items.len() >= crate::parts::dock::MOST;
                    self.change(|s| set(s));
                    if full {
                        self.say(t("Dock sudah penuh, lepas isi lain dulu"), None);
                    }
                    if tone {
                        self.command(Cmd::TryTone, now);
                    }
                }
            }
            Hit::Accent(_, n) => self.change(|s| s.accent = crate::settings::ACCENTS[n].0.into()),
            Hit::Swatch(row, n) => {
                if let Some(Editor::Color { set, .. }) = item(row).map(|i| &i.editor) {
                    let set = set.clone();
                    self.change(|s| set(s, BACK[n].1.into()));
                }
            }
            Hit::Button(row, _) if matches!(item(row).map(|i| &i.editor), Some(Editor::Ask { .. } | Editor::Listed { .. } | Editor::Press { .. })) => {
                if let Some(Editor::Ask { button: (_, call), enabled: true, .. } | Editor::Listed { remove: call, .. } | Editor::Press { call, on: true, .. }) = item(row).map(|i| &i.editor) {
                    self.order(*call);
                }
            }
            Hit::Button(row, n) => {
                if let Some(Editor::Buttons(all) | Editor::Said(_, all) | Editor::Secret { buttons: all, .. }) = item(row).map(|i| &i.editor)
                    && let Some((_, act)) = all.get(n)
                {
                    match act.clone() {
                        Action::Set(set) => self.change(|s| set(s)),
                        Action::Do(c) => self.command(c, now),
                        Action::Part(c) => self.order(c),
                    }
                }
            }
            Hit::Call(c) => self.order(c),
            Hit::Find | Hit::Type(_) | Hit::Slide(_) | Hit::Grip(_) => {}
        }
    }

    /// Baris dilepas di tempat baru.
    fn drop_row(&mut self, row: usize, y: f32) {
        let rows = self.option_rows();
        let grip = |r: &Row| if let Row::Item(Item { grip: Some((l, Some(i))), .. }) = r { Some((*l, *i)) } else { None };
        let Some((list, from)) = rows.get(row).and_then(grip) else { return };
        let Some(o) = &self.options else { return };
        // Tempat barunya adalah baris terakhir yang titik tengahnya sudah dilewati.
        let to = rows.iter().zip(&o.rows_at).filter_map(|(r, at)| grip(r).filter(|g| g.0 == list).map(|g| (g.1, at.cy()))).filter(|(i, mid)| if *i < from { y < *mid } else { y > *mid }).map(|(i, _)| i);
        let to: Vec<usize> = to.collect();
        let to = to.iter().copied().filter(|i| *i < from).min().or_else(|| to.iter().copied().filter(|i| *i > from).max()).unwrap_or(from);
        if to != from {
            self.move_row(list, from, to);
        }
    }
    fn move_row(&mut self, list: List, from: usize, to: usize) {
        fn shift<T>(v: &mut Vec<T>, from: usize, to: usize) {
            let x = v.remove(from);
            v.insert(to, x);
        }
        self.change(|s| match list {
            List::Pages => shift(&mut s.pages, from, to),
            List::Modules => shift(&mut s.control_modules, from, to),
            List::Shortcuts => shift(&mut s.shortcuts, from, to),
            List::Pins => shift(&mut s.start_pins, from, to),
            List::BarLeft => shift(&mut s.bar_left, from, to),
            List::BarRight => shift(&mut s.bar_right, from, to),
            List::Dock => shift(&mut s.dock_items, from, to),
        });
    }
}

pub fn entry_text(c: Color, lines: bool) -> Txt {
    let t = Txt::new(13.5, c).wrap().top();
    if lines { t } else { Txt { wrap: true, ..t } }
}

impl Options {
    pub fn wake(&self, now: f64) -> Option<f64> {
        let caret = self.typing.map(|_| now + 530.0 - (now - self.typed) % 530.0);
        [caret, self.said.as_ref().map(|s| s.1), self.mark.as_ref().map(|m| m.1)].into_iter().flatten().reduce(f64::min)
    }
    fn tick(&mut self, now: f64) {
        if self.said.as_ref().is_some_and(|s| now >= s.1) {
            (self.said, self.dirty) = (None, true);
        }
        if self.mark.as_ref().is_some_and(|m| now >= m.1) {
            (self.mark, self.dirty) = (None, true);
        }
        self.dirty |= self.typing.is_some();
    }
    /// Setelan berubah dari tempat lain, misalnya notch yang digeser.
    pub fn stale(&mut self) {
        self.dirty = true;
    }
    fn hit(&self, m: (f32, f32)) -> Option<Hit> {
        self.hits.iter().rev().find(|h| h.0.has(m)).map(|h| h.1)
    }
    fn over(&self, r: Rect) -> bool {
        self.mouse.is_some_and(|m| r.has(m)) && self.menu.is_none()
    }
    fn active(&mut self) -> Option<&mut Field> {
        Some(if self.typing? == Typing::Find { &mut self.find } else { &mut self.field })
    }
    /// Yang sedang diketik rahasia.
    fn covered(&self) -> bool {
        self.hidden && matches!(self.typing, Some(Typing::Row(_)))
    }
    fn typing_box(&self) -> Option<(Rect, bool)> {
        let r = match self.typing? {
            Typing::Find => self.hits.iter().find(|h| h.1 == Hit::Find)?.0,
            Typing::Row(r) => self.entries.iter().find(|e| e.0 == r)?.1,
        };
        Some((r, r.h > 60.0))
    }
    fn wheel(&mut self, by: f32) {
        self.dirty = true;
        if let Some((_, at, most)) = &mut self.menu {
            *at = (*at - by * 66.0).clamp(0.0, *most);
        } else if self.mouse.is_some_and(|m| m.0 < self.rail_width()) {
            self.rail = (self.rail - by * 60.0).clamp(0.0, self.rail_most);
        } else {
            self.scroll = (self.scroll - by * 72.0).clamp(0.0, self.most);
        }
    }
    fn rail_width(&self) -> f32 {
        if self.frame.size().0 as f32 / self.frame.scale() < 840.0 { 213.0 } else { 252.0 }
    }

    // ---------------------------------------------------------------- menggambar

    fn draw(&mut self, app: &App, s: &Surface, now: f64) -> windows::core::Result<()> {
        let (g, k) = (app.gfx(), self.frame.scale());
        let look = Look::of(app.th.light, hex(&app.set.accent));
        g.begin(s)?;
        g.place(k, 0.0, 0.0);
        self.hits.clear();
        self.entries.clear();
        let all = rect(0.0, 0.0, s.w as f32 / k, s.h as f32 / k);
        g.fill(all, 0.0, look.desk.1);
        g.fade_fill(all, 0.0, look.desk.0, look.desk.1);
        let mut main = all;
        let side = main.cut_left(self.rail_width());
        self.draw_side(app, &look, side, now);

        let status = main.cut_bottom(56.0);
        let inner = main.w.min(888.0);
        let x = main.x + (main.w - inner) / 2.0;
        g.text(&t(SECTIONS[self.section].title), rect(x + 29.0, 15.0, inner - 55.0, 38.0), Txt::new(27.0, look.ink).bold());
        main.cut_top(68.0);
        let rows = sections::build(app, self.section);
        let width = (main.w - 52.0).min(836.0);
        let sheet = rect(main.x + (main.w - width) / 2.0, main.y, width, main.h);
        g.clip(main);
        let before = self.hits.len();
        self.room = (main.y, main.bottom());
        let tall = self.draw_rows(app, &look, &rows, rect(sheet.x, sheet.y - self.scroll, sheet.w, sheet.h), now);
        self.ring(g, &look, before);
        // Yang tergulir keluar tidak bisa diklik.
        for h in &mut self.hits[before..] {
            h.0 = h.0.cross(&main);
        }
        g.unclip();
        self.most = (tall + 24.0 - main.h).max(0.0);
        if self.scroll > self.most {
            (self.scroll, self.dirty) = (self.most, true);
        }
        self.follow(main);
        if let Some((label, _)) = &self.mark
            && let Some(at) = rows.iter().position(|r| matches!(r, Row::Item(i) if i.label == *label) || matches!(r, Row::Header(h) if h == label))
        {
            let r = self.rows_at[at];
            let want = (r.y + self.scroll - main.y - 32.0).clamp(0.0, self.most);
            if (want - self.scroll).abs() > 1.0 && (r.y < main.y || r.bottom() > main.bottom()) {
                (self.scroll, self.dirty) = (want, true);
            }
        }
        if self.most > 0.0 {
            let bar = (main.h * main.h / (main.h + self.most)).max(30.0);
            g.fill(rect(main.right() - 7.0, main.y + (main.h - bar) * self.scroll / self.most, 4.0, bar), 2.0, look.muted.fade(0.55));
        }
        let before = self.hits.len();
        self.draw_status(app, &look, status);
        self.ring(g, &look, before);
        self.draw_menu(g, &look, &rows, all);
        g.end()
    }

    fn draw_side(&mut self, app: &App, look: &Look, r: Rect, now: f64) {
        let g = app.gfx();
        g.fade_fill(r, 0.0, look.side.0, look.side.1);
        g.fill(rect(r.right() - 1.0, 0.0, 1.0, r.h), 0.0, look.hair);
        let icon = rect(20.0, 16.0, 36.0, 36.0);
        g.fade_fill(icon, 10.0, rgb(0x2A2D35), rgb(0x0E0F12));
        g.logo(icon.x + 7.0, icon.y + 7.0, 22.0, look.accent);
        g.text("HanzDeck", rect(67.0, 16.0, r.w - 70.0, 36.0), Txt::new(23.0, look.ink).bold());

        let find = rect(15.0, 68.0, r.w - 30.0, 36.0);
        let typing = self.typing == Some(Typing::Find);
        g.fill(find, 10.0, look.field);
        g.frame(find.inset(0.5, 0.5), 10.0, if typing { look.mark } else { look.rim }, 1.0);
        g.text("\u{E721}", rect(find.x + 10.0, find.y, 16.0, find.h), Txt::icon(14.0, look.muted));
        let inner = rect(find.x + 33.0, find.y, find.w - 66.0, find.h);
        self.hits.push((find, Hit::Find));
        if self.find.text.is_empty() {
            g.text(&t("Cari pengaturan"), inner, Txt::new(13.0, look.muted));
            if r.w > 220.0 && !typing {
                g.text("Ctrl+F", rect(find.right() - 50.0, find.y, 40.0, find.h), Txt::new(11.0, look.muted).right());
            }
        } else {
            let clear = rect(find.right() - 32.0, find.y + 3.0, 28.0, 30.0);
            g.text("\u{E711}", clear, Txt::icon(12.0, look.ink));
            self.hits.push((clear, Hit::ClearFind));
            self.tell(clear, || t("Bersihkan"));
        }
        let caret = typing.then_some(now - self.typed);
        draw_field(g, look, &self.find, inner, false, false, caret);

        let mut list = rect(12.0, 116.0, r.w - 21.0, r.h - 126.0);
        g.clip(list);
        let (top, view) = (list.y, list);
        list.y -= self.rail;
        let item = |this: &mut Options, y: f32, title: &str, hint: Option<&str>, icon: (&str, &str), chosen: bool, hit: Hit| -> f32 {
            let h = if hint.is_some() { 50.0 } else { 35.0 };
            let b = rect(list.x, y + 1.0, list.w - 9.0, h);
            if chosen {
                g.fill(b, 10.0, look.chosen);
                g.frame(b.inset(0.5, 0.5), 10.0, look.edge, 1.0);
            } else if this.over(b) {
                g.fill(b, 10.0, look.wash);
            }
            tile(g, rect(b.x + 10.0, b.cy() - 11.5, 23.0, 23.0), icon);
            let text = rect(b.x + 43.0, b.y, b.w - 50.0, b.h);
            match hint {
                Some(h) => {
                    g.text(title, rect(text.x, b.cy() - 19.0, text.w, 20.0), Txt::new(13.5, look.ink));
                    g.text(h, rect(text.x, b.cy() + 1.0, text.w, 17.0), Txt::new(12.0, look.muted));
                }
                None => g.text(title, text, Txt::new(13.5, look.ink)),
            }
            this.hits.push((b.cross(&view), hit));
            if this.at == Some(hit) && std::mem::take(&mut this.seek) && (b.y < view.y || b.bottom() > view.bottom()) {
                let to = if b.y < view.y { this.rail - (view.y + 8.0 - b.y) } else { this.rail + b.bottom() - view.bottom() + 8.0 };
                (this.rail, this.dirty) = (to.max(0.0), true);
            }
            y + h + 2.0
        };
        let mut y = list.y;
        match self.found.clone() {
            Some(found) => {
                if found.is_empty() {
                    g.text(&t("Tidak ada yang cocok."), rect(list.x + 10.0, y, list.w, 30.0), Txt::new(12.0, look.muted).bold());
                }
                for (i, (section, row)) in found.iter().enumerate() {
                    let s = &SECTIONS[*section];
                    let chosen = *section == self.section && self.mark.as_ref().map(|m| &m.0) == row.as_ref();
                    let title = t(s.title);
                    y = item(self, y, row.as_deref().unwrap_or(&title), row.as_ref().map(|_| title.as_str()), s.icon, chosen, Hit::Found(i));
                }
            }
            None => {
                let mut group = "";
                for (i, s) in SECTIONS.iter().enumerate().filter(|s| sections::filled(app, s.1.title)) {
                    if s.group != group {
                        group = s.group;
                        g.text(&t(group), rect(list.x + 11.0, y + 11.0, list.w - 20.0, 18.0), Txt::new(12.0, look.ink.fade(0.75)).bold());
                        y += 34.0;
                    }
                    y = item(self, y, &t(s.title), None, s.icon, i == self.section, Hit::Section(i));
                }
            }
        }
        self.rail_most = (y + self.rail - top - view.h).max(0.0);
        self.ring(g, look, 0);
        g.unclip();
    }

    fn draw_status(&mut self, app: &App, look: &Look, r: Rect) {
        let g = app.gfx();
        g.fill(rect(r.x, r.y, r.w, 1.0), 0.0, look.hair);
        let w = (r.w - 48.0).min(840.0);
        let mut line = rect(r.x + (r.w - w) / 2.0, r.y + 1.0, w, r.h - 1.0);
        let reset = line.cut_right(button_width(g, "Pulihkan bawaan")).center(button_width(g, "Pulihkan bawaan"), 31.0);
        self.button(g, look, reset, "Pulihkan bawaan", Hit::Reset, true);
        if self.undo.is_some() {
            line.cut_right(8.0);
            let w = button_width(g, "Urungkan");
            let b = line.cut_right(w).center(w, 31.0);
            self.button(g, look, b, "Urungkan", Hit::Undo, true);
        }
        let failed = app.unsaved;
        g.text(if failed { "\u{E7BA}" } else { "\u{E73E}" }, line.cut_left(18.0), Txt::icon(15.0, if failed { look.ink } else { look.mark }));
        line.cut_left(9.0);
        let text = match &self.said {
            _ if failed => t("Pengaturan berlaku, tetapi gagal disimpan. Periksa ruang disk atau izin folder."),
            Some((s, _)) => s.clone(),
            None => t("Perubahan langsung berlaku dan tersimpan otomatis."),
        };
        g.text(&text, line, Txt::new(12.5, look.muted).wrap());
    }

    fn button(&mut self, g: &Gfx, look: &Look, r: Rect, label: &str, hit: Hit, on: bool) {
        draw_button(g, look, r, label, on, on && self.pressed == Some(hit), on && self.over(r), false);
        if on {
            self.hits.push((r, hit));
        }
    }

    /// Menggambar semua baris dan mengembalikan tinggi isinya.
    fn draw_rows(&mut self, app: &App, look: &Look, rows: &[Row], r: Rect, now: f64) -> f32 {
        let g = app.gfx();
        let mut y = r.y;
        self.rows_at.clear();
        // Tinggi tiap lembar dihitung dulu, karena latarnya digambar sebelum isinya.
        let live = |i: usize| (self.typing == Some(Typing::Row(i))).then_some(self.field.text.as_str());
        let heights: Vec<f32> = rows.iter().enumerate().map(|(i, x)| row_height(g, x, r.w, live(i))).collect();
        let mut first = true;
        for (i, row) in rows.iter().enumerate() {
            match row {
                Row::Preview => {
                    self.draw_preview(app, rect(r.x, y, r.w, 106.0), now);
                    self.rows_at.push(rect(r.x, y, r.w, 106.0));
                    y += 122.0;
                }
                Row::Header(title) => {
                    // Judul pertama yang sama dengan judul halamannya tidak perlu diulang.
                    let shown = !first || *title != SECTIONS[self.section].title;
                    let at = y;
                    if !first {
                        y += 4.0;
                    }
                    if shown {
                        y += if first { 0.0 } else { 22.0 };
                        g.text(&t(title), rect(r.x + 3.0, y, r.w, 22.0), Txt::new(16.0, look.ink).bold());
                        y += 31.0;
                    } else if !first {
                        y += 12.0;
                    }
                    self.rows_at.push(rect(r.x, at, r.w, y - at));
                    first = false;
                    let tall: f32 = rows[i + 1..].iter().zip(&heights[i + 1..]).take_while(|(x, _)| !matches!(x, Row::Header(_))).map(|x| x.1).sum();
                    let sheet = rect(r.x, y, r.w, tall + 8.0);
                    g.fade_fill(sheet, 15.0, look.sheet.0, look.sheet.1);
                    g.frame(sheet.inset(0.5, 0.5), 15.0, look.rim, 1.0);
                    y += 4.0;
                }
                Row::Note(text) => {
                    let top = if matches!(rows.get(i.wrapping_sub(1)), Some(Row::Header(_))) { 9.0 } else { 0.0 };
                    g.text(text, rect(r.x + 17.0, y + top, (r.w - 34.0).min(620.0), heights[i]), Txt::new(12.5, look.muted).wrap().top());
                    self.rows_at.push(rect(r.x, y, r.w, heights[i]));
                    y += heights[i];
                }
                Row::Warn(text) => {
                    g.text(text, rect(r.x + 17.0, y - 6.0, r.w - 34.0, heights[i]), Txt::new(12.5, ORANGE).wrap().top());
                    self.rows_at.push(rect(r.x, y, r.w, heights[i]));
                    y += heights[i];
                }
                Row::Item(item) => {
                    let mut at = rect(r.x + 17.0, y, r.w - 34.0, heights[i]);
                    self.rows_at.push(at);
                    y += heights[i];
                    if at.bottom() < 0.0 || at.y > 4000.0 {
                        continue;
                    }
                    if let Some((_, y)) = self.sorting.filter(|s| s.0 == i) {
                        at.y = y - at.h / 2.0;
                        g.fill(at.inset(-8.0, 1.0), 10.0, look.menu);
                    } else if !matches!(rows.get(i.wrapping_sub(1)), Some(Row::Header(_))) && !matches!(item.editor, Editor::Text { .. }) {
                        g.fill(rect(at.x, at.y, at.w, 1.0), 0.0, look.hair);
                    }
                    if self.mark.as_ref().is_some_and(|m| m.0 == item.label) {
                        let left = ((self.mark.as_ref().map_or(0.0, |m| m.1) - now) / 1150.0).clamp(0.0, 1.0) as f32;
                        g.fill(at.inset(-8.0, 1.0), 10.0, look.accent.fade(0.25 * left));
                        self.dirty = true;
                    }
                    self.draw_item(app, look, i, item, at, now);
                }
            }
        }
        y - r.y + 4.0
    }

    fn draw_item(&mut self, app: &App, look: &Look, i: usize, item: &Item, mut at: Rect, now: f64) {
        let g = app.gfx();
        if let Editor::Drawn { part, what, wide, tall } = &item.editor {
            let b = if *wide > 0.0 { rect(at.right() - wide, at.y + 10.0, *wide, tall(*wide)) } else { at };
            let paper = Paper { g, look, mouse: self.mouse.filter(|_| self.menu.is_none()), pressed: self.pressed, room: self.room, tip: RefCell::default() };
            let spots = app.parts.iter().flatten().find(|p| p.name() == *part).map_or(vec![], |p| p.drawn(app, &paper, what, b));
            self.hits.extend(spots.into_iter().map(|(r, call)| (r, Hit::Call(call))));
            self.tip = paper.tip.into_inner().or(self.tip.take());
            at.w -= wide + 16.0;
            return g.text(&item.label, at, Txt::new(14.0, look.ink).wrap());
        }
        if let Editor::Lines { now: text, .. } = &item.editor {
            let b = at.inset(0.0, 8.0);
            return self.draw_entry(g, look, i, text, "", b, now);
        }
        if let Editor::Text { now: text, .. } = &item.editor {
            g.text(&item.label, at.cut_top(TITLE), Txt::new(14.0, look.ink));
            at.cut_bottom(10.0);
            return self.draw_entry(g, look, i, text, "", at, now);
        }
        if let Editor::Ask { now: text, enabled, button, .. } = &item.editor {
            let b = rect(at.x, at.y + 10.0, at.w, 33.0);
            let wide = button_width(g, button.0);
            self.draw_entry(g, look, i, text, "", rect(b.x, b.y, b.w - wide - 8.0, b.h), now);
            if !enabled {
                self.hits.pop();
            }
            return self.button(g, look, rect(b.right() - wide, b.y + 1.0, wide, 31.0), button.0, Hit::Button(i, 0), *enabled);
        }
        let side = editor_width(g, &item.editor, at.w);
        let editor = at.cut_right(side);
        if let Some(value) = &item.value {
            let w = g.width(value, Txt::new(13.0, look.muted)).min(200.0) + 1.0;
            at.cut_right(10.0);
            let b = at.cut_right(w);
            g.text(value, b, Txt::new(13.0, look.muted));
            self.tell_of(item, VALUE, b);
        }
        at.cut_right(16.0);
        if let Some((_, index)) = item.grip {
            let b = at.cut_left(26.0);
            if index.is_some() {
                g.text("\u{E76F}", rect(b.x - 2.0, b.y, 20.0, b.h), Txt::icon(13.0, look.muted));
                self.hits.push((b, Hit::Grip(i)));
                self.tell(b, || t("Tahan lalu geser untuk mengurutkan. Dengan keyboard, tekan panah atas atau bawah."));
            }
        }
        if let Some(icon) = item.icon {
            let b = at.cut_left(42.0);
            tile(g, rect(b.x, b.cy() - 16.0, 32.0, 32.0), icon);
        }
        if let Some(c) = item.dot {
            g.dot(at.x + 5.0, at.cy(), 5.0, c);
            at.cut_left(20.0);
        }
        let label = Txt::new(14.0, look.ink).wrap();
        match item.about() {
            None => g.text(&item.label, at, label),
            Some(note) => {
                let (a, b) = (g.measure(&item.label, label.bold(), at.w).1, g.measure(note, Txt::new(12.5, look.muted).wrap(), at.w).1);
                let top = at.cy() - (a + b + 2.0) / 2.0;
                g.text(&item.label, rect(at.x, top, at.w, a), label.bold().top());
                g.text(note, rect(at.x, top + a + 2.0, at.w, b), Txt::new(12.5, look.muted).wrap().top());
            }
        }
        let mid = editor.cy();
        match &item.editor {
            Editor::Switch { on, enabled, .. } | Editor::Turn { on, enabled, .. } => self.draw_switch(g, look, rect(editor.right() - 46.0, mid - 13.0, 46.0, 26.0), *on, *enabled, i),
            Editor::Startup(on) => self.draw_switch(g, look, rect(editor.right() - 46.0, mid - 13.0, 46.0, 26.0), *on, true, i),
            Editor::Listed { on, .. } => {
                let b = rect(editor.x, mid - 14.0, 30.0, 28.0);
                self.button(g, look, b, "", Hit::Button(i, 0), true);
                g.text("\u{E74D}", b, Txt::icon(12.0, look.ink));
                self.tell(b, || t("Hapus"));
                self.draw_switch(g, look, rect(editor.right() - 46.0, mid - 13.0, 46.0, 26.0), *on, true, i);
            }
            Editor::Choice { options, now } => {
                let b = rect(editor.x, mid - 16.5, editor.w, 33.0);
                g.fade_fill(b, 8.0, look.button.0, look.button.1);
                g.frame(b.inset(0.5, 0.5), 8.0, if self.menu.is_some_and(|m| m.0 == i) { look.mark } else { look.rim }, 1.0);
                if self.over(b) {
                    g.fill(b, 8.0, look.wash);
                }
                let text = now.and_then(|n| options.get(n)).map_or("", |o| &o.0);
                g.text(text, rect(b.x + 11.0, b.y, b.w - 40.0, b.h), Txt::new(13.5, look.ink));
                g.text("\u{E70D}", rect(b.right() - 28.0, b.y, 18.0, b.h), Txt::icon(10.0, look.muted));
                self.hits.push((b, Hit::Open(i)));
            }
            Editor::Range { min, max, value, show, enabled, .. } => {
                let share = if *enabled { 1.0 } else { 0.4 };
                let b = rect(editor.x, mid - 16.0, 160.0, 32.0);
                let line = b.inset(4.0, 13.5);
                let at = b.x + 9.0 + (b.w - 18.0) * (*value - min) as f32 / (max - min).max(1) as f32;
                g.fill(line, 2.5, look.off.fade(share));
                g.fill(rect(line.x, line.y, at - line.x, line.h), 2.5, look.accent.fade(share));
                let knob = if self.pressed == Some(Hit::Slide(i)) { 10.5 } else { 9.0 };
                g.dot(at, mid, knob, WHITE.mix(look.desk.1, 1.0 - share));
                g.circle(at, mid, knob, rgba(0, 0x38), 1.0);
                g.text(&show(*value), rect(b.right() + 6.0, b.y, editor.right() - b.right() - 6.0, b.h), Txt::new(13.0, look.ink.fade(share)).bold().right());
                if *enabled {
                    self.hits.push((b, Hit::Slide(i)));
                }
            }
            Editor::Press { label, on, .. } => self.button(g, look, rect(editor.x, mid - 15.5, editor.w, 31.0), label, Hit::Button(i, 0), *on),
            Editor::Buttons(all) => {
                let mut x = editor.x;
                for (n, (label, _)) in all.iter().enumerate() {
                    let w = button_width(g, label);
                    let b = rect(x, mid - 15.5, w, 31.0);
                    self.button(g, look, b, label, Hit::Button(i, n), true);
                    self.tell_of(item, n, b);
                    if *label == "\u{E74D}" {
                        self.tell(b, || t("Hapus"));
                    }
                    x += w + 8.0;
                }
            }
            Editor::Accent(now) => {
                for (n, (c, name)) in crate::settings::ACCENTS.iter().enumerate() {
                    let b = rect(editor.x + n as f32 * 40.0 + 6.0, mid - 17.0, 34.0, 34.0);
                    g.dot(b.cx(), b.cy(), 12.5, hex(c));
                    if n == *now {
                        g.circle(b.cx(), b.cy(), 15.5, look.ink, 2.0);
                    }
                    self.hits.push((b, Hit::Accent(i, n)));
                    self.tell(b, || t(name));
                }
            }
            Editor::Color { now: text, .. } => {
                for (n, (name, c)) in BACK.iter().enumerate() {
                    let b = rect(editor.x + n as f32 * 36.0, editor.y + 10.0, 32.0, 32.0);
                    g.fill(b, 9.0, hex(c));
                    g.frame(b.inset(0.5, 0.5), 9.0, look.rim, 1.0);
                    if c.eq_ignore_ascii_case(text) {
                        g.frame(b.inset(-2.0, -2.0), 11.0, look.mark, 2.0);
                    }
                    self.hits.push((b, Hit::Swatch(i, n)));
                    self.tell(b, || t(name));
                }
                let b = rect(editor.x, editor.y + 50.0, 96.0, 33.0);
                self.draw_entry(g, look, i, text, "", b, now);
                self.tell(b, || t("Kode warna, misalnya #16213A"));
            }
            Editor::Entry { now: text, hint, .. } => self.draw_entry(g, look, i, text, hint, rect(editor.x, mid - 16.5, editor.w, 33.0), now),
            Editor::Said(text, all) => {
                let mut x = editor.right() - all.iter().map(|b| button_width(g, b.0) + 8.0).sum::<f32>() + 8.0;
                let b = rect(editor.x, editor.y, x - 8.0 - editor.x, editor.h);
                g.text(text, b, Txt::new(13.5, look.ink.fade(0.72)));
                self.tell_of(item, VALUE, b);
                for (n, (label, _)) in all.iter().enumerate() {
                    let w = button_width(g, label);
                    let b = rect(x, mid - 15.5, w, 31.0);
                    self.tell_of(item, n, b);
                    self.button(g, look, b, label, Hit::Button(i, n), true);
                    x += w + 8.0;
                }
            }
            Editor::Secret { long, enabled, buttons, .. } => {
                let filled = if self.typing == Some(Typing::Row(i)) { !self.field.text.is_empty() } else { *long > 0 };
                self.draw_entry(g, look, i, &"●".repeat(*long), "", rect(editor.x, mid - 16.5, SECRET, 33.0), now);
                if !enabled {
                    self.hits.pop();
                }
                let mut x = editor.x + SECRET + 8.0;
                for (n, (label, _)) in buttons.iter().enumerate() {
                    let w = button_width(g, label);
                    let b = rect(x, mid - 15.5, w, 31.0);
                    self.tell_of(item, n, b);
                    self.button(g, look, b, label, Hit::Button(i, n), *enabled && (n > 0 || filled));
                    x += w + 8.0;
                }
            }
            Editor::Lines { .. } | Editor::Text { .. } | Editor::Ask { .. } | Editor::Drawn { .. } | Editor::None => {}
        }
    }

    /// Petunjuk yang muncul bila mouse diam di daerah ini.
    fn tell(&mut self, r: Rect, text: impl FnOnce() -> String) {
        let m = self.mouse.filter(|m| r.has(*m) && (r.x < self.rail_width() || m.1 > self.room.0 && m.1 < self.room.1));
        if m.is_some() {
            self.tip = Some((r, text()));
        }
    }
    fn tell_of(&mut self, item: &Item, n: usize, r: Rect) {
        if let Some((_, text)) = item.tips.iter().find(|x| x.0 == n).filter(|x| !x.1.is_empty()) {
            self.tell(r, || text.clone());
        }
    }
    fn draw_switch(&mut self, g: &Gfx, look: &Look, r: Rect, on: bool, enabled: bool, i: usize) {
        draw_switch(g, look, r, on, enabled);
        if enabled {
            self.hits.push((r.inset(-6.0, -4.0), Hit::Switch(i)));
        }
    }

    fn draw_entry(&mut self, g: &Gfx, look: &Look, i: usize, text: &str, hint: &str, r: Rect, now: f64) {
        let typing = self.typing == Some(Typing::Row(i));
        g.fill(r, 8.0, look.field);
        g.frame(r.inset(0.5, 0.5), 8.0, if typing { look.mark } else { look.rim }, 1.0);
        self.hits.push((r, Hit::Type(i)));
        self.entries.push((i, r));
        let lines = r.h > 60.0;
        let inner = if lines { r.inset(10.0, 8.0) } else { r.inset(10.0, 0.0) };
        let caret = typing.then_some(now - self.typed);
        let mut shown = Field::default();
        if !typing {
            shown.set(text);
        }
        let (f, hidden) = if typing { (&self.field, self.hidden) } else { (&shown, false) };
        if f.text.is_empty() {
            g.text(hint, inner, Txt::new(13.5, look.muted));
        }
        draw_field(g, look, f, inner, lines, hidden, caret);
    }

    fn draw_menu(&mut self, g: &Gfx, look: &Look, rows: &[Row], all: Rect) {
        let Some((row, at, _)) = self.menu else { return };
        let Some(Row::Item(Item { editor: Editor::Choice { options, now }, .. })) = rows.get(row) else {
            self.menu = None;
            return;
        };
        let Some(from) = self.hits.iter().find(|h| h.1 == Hit::Open(row)).map(|h| h.0) else { return };
        let whole = options.len() as f32 * MENU_ROW;
        let tall = whole.min(MENU_MOST) + 10.0;
        let w = options.iter().map(|o| g.width(&o.0, Txt::new(13.5, WHITE)) + 38.0).fold(from.w, f32::max).min(400.0);
        let y = if from.bottom() + 4.0 + tall > all.h { (from.y - 4.0 - tall).max(4.0) } else { from.bottom() + 4.0 };
        let b = rect((from.right() - w).max(4.0), y, w, tall);
        self.hits.push((all, Hit::Away));
        g.fill(b.moved(0.0, 3.0).inset(-3.0, -3.0), 14.0, rgba(0, 40));
        g.fill(b, 11.0, look.menu);
        g.frame(b.inset(0.5, 0.5), 11.0, look.rim, 1.0);
        let view = b.inset(5.0, 5.0);
        g.clip(view);
        for (n, (label, _)) in options.iter().enumerate() {
            let r = rect(view.x, view.y + n as f32 * MENU_ROW - at, view.w, MENU_ROW);
            if *now == Some(n) {
                g.fill(r.inset(0.0, 1.0), 6.0, look.chosen);
            }
            if self.mouse.is_some_and(|m| r.has(m) && view.has(m)) {
                g.fill(r.inset(0.0, 1.0), 6.0, look.wash);
            }
            g.text(label, rect(r.x + 10.0, r.y, r.w - 16.0, r.h), Txt::new(13.5, look.ink));
            self.hits.push((r.cross(&view), Hit::Pick(row, n)));
        }
        g.unclip();
        self.menu = Some((row, at.min((whole - view.h).max(0.0)), (whole - view.h).max(0.0)));
    }

    /// Bentuk dan isi notch tertutup yang sebenarnya, di atas langit kecil.
    fn draw_preview(&mut self, app: &App, r: Rect, now: f64) {
        let g = app.gfx();
        g.fade_fill(r, 15.0, rgb(0x31569C), rgb(0x8A6BB5));
        let k = self.frame.scale();
        let (w, h) = app.closed_size();
        let z = app.k() / app.dpi();
        let fit = (r.w - 28.0).min(w * z + 18.0) / (w * z + 18.0);
        let top = if app.floating() { app.set.top_margin as f32 * z } else { 0.0 };
        g.clip(r);
        g.place(k * z * fit, r.cx() * k, (r.y + top) * k);
        let shape = rect(-w / 2.0, 0.0, w, h);
        let mut skin = app.skin(None);
        skin.glass = skin.glass.map(|(p, _)| (p, rect(-r.w / 2.0 / z, 0.0, r.w / z, r.w * 0.6 / z)));
        g.notch(shape, 0.0, &skin);
        app.paint_closed(g, shape, now);
        g.place(k, 0.0, 0.0);
        g.unclip();
    }
}

fn tile(g: &Gfx, r: Rect, (glyph, color): (&str, &str)) {
    let c = hex(color);
    g.fade_fill(r, r.w * 0.28, c.mix(WHITE, 0.23), c);
    g.text(glyph, r, Txt::icon(r.w * 0.58, WHITE));
}

/// Isi kolom seperti yang terlihat. Yang tertutup sama banyak hurufnya, jadi letak kursornya tetap tepat.
fn shown(text: &str, hidden: bool) -> Cow<'_, str> {
    if hidden { "●".repeat(text.encode_utf16().count()).into() } else { text.into() }
}

fn draw_field(g: &Gfx, look: &Look, f: &Field, r: Rect, lines: bool, hidden: bool, caret: Option<f64>) {
    let t = entry_text(look.ink, lines);
    let Ok(l) = g.layout(&shown(&f.text, hidden), &t, if lines { r.w } else { 100_000.0 }, 100_000.0) else { return };
    let (x, y) = if lines { (r.x, r.y - f.shift) } else { (r.x - f.shift, r.cy() - 9.0) };
    g.clip(r.inset(-2.0, 0.0));
    if caret.is_some() {
        for s in f.selected(&l) {
            g.fill(s.moved(x, y), 2.0, look.accent.fade(0.4));
        }
    }
    g.draw(&l, x, y, look.ink);
    if caret.is_some_and(|t| (t / 530.0) as i64 % 2 == 0) {
        let c = f.caret_box(&l);
        g.fill(rect(x + c.x, y + c.y, 1.5, c.h), 0.5, look.mark);
    }
    g.unclip();
}

/// Tombol berisi huruf ikon Windows, bukan tulisan.
fn is_icon(label: &str) -> bool {
    label.starts_with(|c| ('\u{E000}'..='\u{F8FF}').contains(&c))
}
fn button_width(g: &Gfx, label: &str) -> f32 {
    let label = &t(label);
    if is_icon(label) { 32.0 } else { g.width(label, Txt::new(13.0, WHITE)) + 30.0 }
}

fn editor_width(g: &Gfx, e: &Editor, room: f32) -> f32 {
    match e {
        Editor::Switch { .. } | Editor::Startup(_) => 46.0,
        Editor::Listed { .. } => 88.0,
        Editor::Choice { options, .. } => options.iter().map(|o| g.width(&o.0, Txt::new(13.5, WHITE)) + 52.0).fold(222.0, f32::max).min(320.0).min(room * 0.6),
        Editor::Range { min, max, value, show, .. } => 166.0 + [*min, *max, *value].iter().map(|v| g.width(&show(*v), Txt::new(13.0, WHITE).bold())).fold(62.0, f32::max),
        Editor::Press { label, .. } => button_width(g, label),
        Editor::Buttons(all) => all.iter().map(|b| button_width(g, b.0) + 8.0).sum::<f32>() - 8.0,
        Editor::Accent(_) => 206.0,
        Editor::Turn { .. } => 46.0,
        Editor::Color { .. } => 284.0,
        Editor::Entry { .. } => 260.0,
        Editor::Drawn { wide, .. } => *wide,
        Editor::Said(text, all) => g.width(text, Txt::new(13.5, WHITE)).min(SAID) + 10.0 + all.iter().map(|b| button_width(g, b.0) + 8.0).sum::<f32>() - 8.0,
        Editor::Secret { buttons, .. } => SECRET + buttons.iter().map(|b| button_width(g, b.0) + 8.0).sum::<f32>(),
        Editor::Lines { .. } | Editor::Text { .. } | Editor::Ask { .. } | Editor::None => 0.0,
    }
}

/// Tinggi judul di atas kolom `Editor::Text`, lebar kolom rahasia, dan lebar terbanyak keterangan di depan tombol.
const TITLE: f32 = 34.0;
const SECRET: f32 = 196.0;
const SAID: f32 = 190.0;

/// `live` isi kolomnya selagi diketik.
fn row_height(g: &Gfx, r: &Row, w: f32, live: Option<&str>) -> f32 {
    match r {
        Row::Preview => 106.0,
        Row::Header(_) => 0.0,
        Row::Note(text) if text.is_empty() => 0.0,
        Row::Note(text) => g.measure(text, Txt::new(12.5, WHITE).wrap(), (w - 34.0).min(620.0)).1 + 15.0,
        Row::Warn(text) => g.measure(text, Txt::new(12.5, WHITE).wrap(), w - 34.0).1 + 4.0,
        Row::Item(Item { editor: Editor::Lines { .. }, .. }) => 150.0,
        Row::Item(Item { editor: Editor::Ask { .. }, .. }) => 50.0,
        Row::Item(Item { editor: Editor::Drawn { wide, tall, .. }, .. }) => if *wide > 0.0 { tall(*wide) + 20.0 } else { tall(w - 34.0) },
        Row::Item(Item { editor: Editor::Text { now, .. }, .. }) => TITLE + (g.measure(live.unwrap_or(now), entry_text(WHITE, true), w - 54.0).1 + 18.0).clamp(74.0, 160.0).ceil() + 10.0,
        Row::Item(i) => {
            let lead = if i.grip.is_some() { 26.0 } else { 0.0 } + if i.icon.is_some() { 42.0 } else { 0.0 } + if i.dot.is_some() { 20.0 } else { 0.0 };
            let room = w - 34.0 - editor_width(g, &i.editor, w - 34.0) - 16.0 - lead;
            let label = g.measure(&i.label, Txt::new(14.0, WHITE).wrap(), room).1 + i.about().map_or(0.0, |n| g.measure(n, Txt::new(12.5, WHITE).wrap(), room).1 + 2.0);
            let least = if matches!(i.editor, Editor::Color { .. }) { 92.0 } else { 47.0 };
            (label + 20.0).max(least).ceil()
        }
    }
}

#[cfg(test)]
impl App {
    /// Satu bagian Pengaturan seperti yang terlihat di jendelanya.
    pub fn option_photo(&mut self, section: usize) -> Option<Surface> {
        self.option_photo_at(section, 0.0)
    }
    /// Kabar yang sedang tampil, dan apakah bisa diurungkan.
    pub fn options_said(&self) -> Option<(&str, bool)> {
        self.options.as_ref().and_then(|o| Some((o.said.as_ref()?.0.as_str(), o.undo.is_some())))
    }
    pub fn undo_options(&mut self) {
        if let Some(before) = self.options.as_mut().and_then(|o| o.undo.take()) {
            self.change(|s| *s = before);
        }
    }
    /// Bagian yang panjang digulir dulu; nilai yang terlalu besar berarti sampai ke bawah.
    pub fn option_photo_at(&mut self, section: usize, scroll: f32) -> Option<Surface> {
        if self.options.is_none() {
            self.open_options(None);
        }
        let mut o = self.options.take()?;
        (o.section, o.scroll) = (section, scroll);
        let (w, h) = o.frame.size();
        let s = Surface::new(w, h).ok()?;
        self.options = Some(o);
        // Barisnya disusun menurut bagian yang sedang dibuka, jadi keadaannya harus ada selagi digambar.
        let mut o = self.options.take()?;
        o.draw(self, &s, 0.0).ok()?;
        if scroll > 0.0 {
            o.draw(self, &s, 0.0).ok()?;
        }
        self.options = Some(o);
        Some(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        parts::chat::tests::{KEY, app},
        win::http::fake::{answer, serve},
    };

    fn rows(a: &App) -> Vec<Row> {
        a.option_rows()
    }
    fn is(r: &Row, label: &str) -> bool {
        matches!(r, Row::Item(i) if i.label == label)
    }
    /// Menggambar ulang, lalu menekan tempat ini seperti dengan mouse.
    fn press(a: &mut App, want: Hit) {
        let o = a.options.as_ref().unwrap();
        let (section, k) = (o.section, o.frame.scale());
        // Di layar yang kecil barisnya bisa berada di bawah tepi jendela, jadi digulir dulu sampai terlihat.
        let seen = (0..30).find_map(|i| {
            a.option_photo_at(section, i as f32 * 60.0).unwrap();
            a.options.as_ref().unwrap().hits.iter().find(|h| h.1 == want && h.0.h > 12.0).map(|h| h.0)
        });
        let r = seen.expect("tempatnya tidak bisa ditekan");
        let (x, y) = ((r.cx() * k) as i32, (r.cy() * k) as i32);
        a.options_input(Pane::Down(x, y));
        a.options_input(Pane::Up(x, y));
    }
    fn write(a: &mut App, text: &str) {
        for c in text.encode_utf16() {
            a.options_input(Pane::Char(c));
        }
    }

    #[test]
    fn kolom_rahasia() {
        let (server, seen) = serve(|n, _, s| if n == 0 { answer(s, 401, "", "{}") } else { answer(s, 200, "", r#"{"data":[{"id":"gpt-6","created":1}]}"#) });
        let mut a = app("rahasia", server);
        a.open_options(Some("Tanya AI"));
        let count = rows(&a).len();
        let row = rows(&a).iter().position(|r| is(r, "OpenAI")).unwrap();
        press(&mut a, Hit::Type(row));
        let o = a.options.as_ref().unwrap();
        assert!(o.covered() && o.typing == Some(Typing::Row(row)));
        assert!(!o.hits.iter().any(|h| h.1 == Hit::Button(row, 0)), "belum ada yang bisa disimpan");
        write(&mut a, KEY);
        assert_eq!(a.options.as_ref().unwrap().field.text, KEY);
        assert_eq!(shown(KEY, true).chars().count(), KEY.len());

        // Enter sama dengan Simpan. Kuncinya ditolak, tetapi tetap ada di kolomnya untuk diperbaiki.
        a.options_input(Pane::Key(VK_RETURN.0));
        assert!(a.options.as_ref().unwrap().field.text.is_empty() && matches!(&rows(&a)[row + 1], Row::Note(t) if t.contains("OpenAI")));
        assert_eq!(rows(&a).len(), count, "baris lain tidak bergeser selagi diketik");
        a.until("ditolak", |a| matches!(&rows(a)[row + 1], Row::Note(t) if t.contains("ditolak")));
        assert_eq!(rows(&a).len(), count);

        // Lalu dengan tombolnya, dan kali ini diterima.
        press(&mut a, Hit::Type(row));
        a.options_input(Pane::Key(VK_END.0));
        write(&mut a, "-lagi");
        press(&mut a, Hit::Button(row, 0));
        a.until("tersimpan", |a| matches!(&rows(a)[row], Row::Item(Item { editor: Editor::Said(..), .. })));
        assert_eq!(rows(&a).len(), count);
        let sent = seen.lock().unwrap().last().unwrap().0.clone();
        assert!(sent.contains(&format!("Bearer {KEY}-lagi")), "ketikan kedua melanjutkan yang pertama");
        assert!(!serde_json::to_string(&a.set).unwrap().contains(KEY));
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn ketikan_rahasia_tidak_mendarat_di_setelan() {
        let mut a = App::trial("rahasia-nyasar");
        a.open_options(Some("Tanya AI"));
        let text = rows(&a).iter().position(|r| is(r, "Petunjuk tambahan untuk AI")).unwrap();
        let o = a.options.as_mut().unwrap();
        (o.hidden, o.typing) = (true, Some(Typing::Row(text)));
        o.field.set(KEY);
        a.commit();
        assert!(a.set.chat_instructions.is_empty());

        // Kolom biasa di bagian yang sama: tingginya mengikuti isinya, dan disimpan saat ditinggalkan.
        press(&mut a, Hit::Type(text));
        write(&mut a, "Jawab singkat");
        for _ in 0..7 {
            a.options_input(Pane::Key(VK_RETURN.0));
        }
        write(&mut a, "ya");
        // Tinggi barisnya, karena kolomnya sendiri bisa terpotong tepi jendela yang kecil.
        let tall = |a: &App| a.options.as_ref().unwrap().rows_at[text].h;
        let (before, o) = (tall(&a), a.options.as_ref().unwrap());
        a.option_photo_at(o.section, o.scroll).unwrap();
        assert!(tall(&a) > before + 40.0 && tall(&a) <= 220.0, "{before} {}", tall(&a));
        a.options_input(Pane::Blur);
        assert_eq!(a.set.chat_instructions, "Jawab singkat\n\n\n\n\n\n\nya");
        let _ = std::fs::remove_dir_all(a.folder());
    }
}
