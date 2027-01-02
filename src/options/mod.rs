//! Jendela Pengaturan. Susunan, nama, dan perilakunya mengikuti versi C#.
mod keyboard;
mod look;
mod paint;
#[cfg(test)]
mod photos;
mod sections;
mod sort;

use crate::{
    Field, FieldId,
    app::{App, Eyes},
    field::Go,
    geom::{Rect, rect},
    lang::t,
    gfx::{Gfx, Surface, Txt},
    motion::{Anim, Ease},
    parts::{Call, flyout::{Asked, TIP_WAIT, TipLook}},
    settings::Settings,
    theme::{BLACK, Color, ORANGE, Theme, WHITE, hex, rgb, rgba},
    win::{shell, window::{self as keys, Handle, Pane}},
};
pub use look::{Paper, SMALL, SWITCH, TALL, word};
use look::{Look, Watch, thumb};
pub use sections::{Rows, SECTIONS, filled, least};
use sort::Sort;
use std::{borrow::Cow, cell::{Cell, RefCell}, rc::Rc};
use crate::win::{
    keys::*,
    pane::{self, Frame, Popup},
};
pub use crate::win::pane::recording;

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
    /// `least` lebar paling sedikit untuk nilainya, dan `stride` langkah tombol panahnya.
    Range { min: i32, max: i32, step: i32, value: i32, show: fn(i32) -> String, set: SetNumber, enabled: bool, least: f32, stride: i32 },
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
    /// Kolom selebar barisnya dengan tombol di ujungnya dan kabar di bawahnya. Yang diketik disimpan di `App::fields`; Enter sama dengan tombolnya.
    Ask { id: FieldId, now: String, enabled: bool, button: (&'static str, Call), said: String },
    /// Digambar sendiri oleh fiturnya lewat `Part::drawn`. Lebar 0 berarti selebar barisnya, tanpa nama; tingginya menurut lebar itu.
    Drawn { part: &'static str, what: &'static str, wide: f32, tall: fn(&Paper, f32) -> f32 },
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

/// Keterangan redup di kiri tombol.
pub enum Value {
    /// Yang sedang dipilih, misalnya nama folder.
    Chosen(String),
    /// Keadaan terakhirnya, ditulis lebih kecil.
    State(String),
}

pub struct Item {
    pub label: String,
    pub note: Option<&'static str>,
    pub value: Option<Value>,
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
    /// Ruang kosong di atas dan di bawah barisnya.
    pub gap: f32,
    /// Isi daftar pendek tanpa garis pemisah.
    pub plain: bool,
}
/// Nomor petunjuk untuk `Item::value` dan tulisan `Editor::Said`.
pub const VALUE: usize = usize::MAX;
/// Tombol hapus di daftar.
pub const TRASH: &str = "\u{E74D}";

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
    /// Kabar tentang baris di atasnya; sudah diterjemahkan, dan kosong bila belum ada.
    Reply(String),
    /// Pengganti daftar yang masih kosong.
    Plain(&'static str),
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
    /// Sela di baris yang bisa diurutkan, yang juga bisa dipegang.
    Row(usize),
    Bar(Bar),
    /// Latar di belakang menu, yang menutupnya, dan tepi menunya sendiri, yang tidak berbuat apa-apa.
    Away,
    Lid,
}

/// Batang gulir: halaman, daftar kiri, atau menu pilihan.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Bar {
    Page,
    Rail,
    Menu,
}

#[derive(Clone, Copy, PartialEq)]
enum Typing {
    Find,
    Row(usize),
}

/// Kolom ketik yang tampil: nomor barisnya, atau None untuk pencarian, dan letak tulisannya.
struct Entry {
    row: Option<usize>,
    at: Rect,
    lines: bool,
}

/// Menu pilihan yang terbuka. Jendelanya sendiri, jadi boleh melewati tepi jendela Pengaturan.
#[derive(Default)]
struct Menu {
    row: usize,
    scroll: f32,
    most: f32,
    /// Yang disorot: terakhir ditunjuk mouse, atau yang terpilih saat baru dibuka.
    lit: Option<usize>,
    now: Option<usize>,
    /// Sudah tampil, jadi gulirannya milik pengguna.
    settled: bool,
    /// Kotaknya dan tiap pilihannya, dihitung dari sudut isi jendela Pengaturan.
    at: Rect,
    items: Vec<(String, Rect)>,
    layer: Option<Popup>,
}
impl Menu {
    fn new(row: usize) -> Menu {
        Menu { row, ..Default::default() }
    }
}

/// Baris yang baru dituju dari pencarian, dan kapan sorotnya hilang.
struct Mark {
    row: String,
    until: f64,
    /// Halamannya sudah digulir ke sana.
    reached: bool,
}
impl Mark {
    const LONG: f64 = 1700.0;
    /// Sorotnya bertahan sejenak, lalu memudar.
    fn share(&self, now: f64) -> f32 {
        ((self.until - now) / 1150.0).clamp(0.0, 1.0) as f32
    }
}

/// Sakelar yang sudah pernah digambar, supaya bolanya bergeser saat keadaannya berubah.
struct Flip {
    row: usize,
    label: String,
    ball: Anim,
    light: Anim,
}

/// Tempat mata di pratinjau notch.
#[derive(Clone, Copy)]
struct Gaze {
    /// Kotak pratinjaunya, dan bagian halaman yang terlihat.
    row: Rect,
    view: Rect,
    /// Daerah matanya saja dan titik tengahnya, dalam piksel dari sudut jendela ini.
    part: Rect,
    mid: (i32, i32),
}

pub struct Options {
    frame: Frame,
    surface: Option<Surface>,
    dirty: bool,
    /// Lebar isinya saat terakhir digambar.
    wide: f32,
    /// Batas layarnya dilihat dari sudut isi jendela; None saat memotret, yang menunya digambar di jendelanya sendiri.
    bounds: Option<Rect>,
    section: usize,
    /// Hasil pencarian: nomor bagian dan barisnya, dan yang terakhir dipilih.
    found: Option<Vec<(usize, Option<String>)>>,
    picked: Option<usize>,
    find: Field,
    field: Field,
    /// Baris yang terakhir diketik rahasia, jadi hanya tampak sebagai titik-titik.
    hidden: bool,
    /// Enter di kolom ini sama dengan menekan tombolnya.
    sends: bool,
    /// Panjang isi terbanyak kolom yang sedang diketik.
    limit: usize,
    typing: Option<Typing>,
    typed: f64,
    scroll: f32,
    most: f32,
    rail: f32,
    rail_most: f32,
    /// Daftar kirinya perlu digulir sampai bagian yang terbuka terlihat.
    reveal: bool,
    menu: Option<Menu>,
    mouse: Option<(f32, f32)>,
    pressed: Option<Hit>,
    /// Tempat mouse mulai ditekan.
    down: (f32, f32),
    /// Jarak mouse dari tengah pegangan penggeser yang ditahan, atau letak awal bola sakelarnya.
    held: f32,
    hits: Vec<(Rect, Hit)>,
    /// Tempat yang sama di halamannya, tetapi utuh, juga yang tergulir keluar.
    whole: Vec<(Rect, Hit)>,
    /// Batang gulir yang sedang ditarik, dan bagian pegangannya yang dipegang.
    pulled: Option<(Bar, f32)>,
    /// Baris yang sedang dipindah urutannya.
    sort: Option<Sort>,
    /// Bola sakelar sedang digeser dengan mouse.
    tugging: bool,
    flips: Vec<Flip>,
    /// Sakelar atau pegangan penggeser yang ditekan, dan besarnya.
    grown: Option<(Hit, Anim, Anim)>,
    /// Geseran isi halaman saat bagiannya berganti.
    slide: Anim,
    moved: bool,
    /// Kapan jam dan lirik di pratinjau notch perlu diperiksa lagi, dan isinya saat terakhir digambar; kosong bila harus selalu digambar lagi.
    again: f64,
    sample: String,
    /// Mata di pratinjau itu, dan tempatnya selama terlihat.
    eyes: Eyes,
    gaze: Option<Gaze>,
    /// Kotak tiap baris saat terakhir digambar.
    rows_at: Vec<Rect>,
    /// Kolom ketik yang tampil, juga yang terpotong tepi jendela.
    entries: Vec<Entry>,
    /// Bagian jendela tempat barisnya terlihat, dari atas ke bawah.
    room: (f32, f32),
    /// Daerah yang tampilannya berubah selama ditunjuk, menurut gambar terakhirnya.
    watch: Watch,
    /// Petunjuk untuk yang sedang ditunjuk mouse, dan yang terakhir diminta.
    tip: Option<(Rect, String)>,
    asked: Asked,
    /// Tempat yang dituju dengan keyboard atau terakhir ditekan, letaknya saat terakhir digambar, dan apakah masih harus digulir ke sana.
    at: Option<Hit>,
    at_rect: Option<Rect>,
    seek: bool,
    /// Yang dituju dengan mouse tidak diberi tanda.
    quiet: bool,
    undo: Option<Settings>,
    /// Setelan saat tombol Urungkan muncul; perubahan lain sesudahnya menghilangkan tombolnya.
    offered: Option<Settings>,
    said: Option<(String, f64)>,
    mark: Option<Mark>,
}

const BACK: [(&str, &str); 8] = [("Biru malam", "#16213A"), ("Arang", "#1E1F24"), ("Hutan", "#12291F"), ("Anggur", "#3A1626"), ("Kopi", "#2B1D14"), ("Ungu tua", "#2A1C4A"), ("Krem", "#F3E9D8"), ("Kabut", "#DDE3EA")];
const MENU_MOST: f32 = 335.0;
/// Jauhnya gulir tiap langkah roda mouse.
const STEP: f32 = 48.0;

impl App {
    /// Jendela Pengaturan, sebagai pemilik dialog.
    pub fn options_hwnd(&self) -> Handle {
        // Dialog yang dibuka jendela lain, misalnya pengenalan, mengikuti jendela itu.
        if !self.owner().is_invalid() { self.owner() } else { self.options.as_ref().map(|o| o.frame.hwnd).unwrap_or_default() }
    }

    /// Membuka jendela Pengaturan, atau memindahkan yang sudah terbuka ke bagian ini.
    pub fn open_options(&mut self, section: Option<&str>) {
        let at = section.and_then(|s| SECTIONS.iter().position(|x| x.title == s));
        self.close_notch();
        let (now, length) = (self.now(), self.ms(245.0));
        if let Some(o) = &mut self.options {
            if let Some(at) = at {
                o.find.set("");
                o.found = None;
                o.show(at, now, length);
            }
            o.dirty = true;
            return o.frame.front();
        }
        let look = Look::of(&self.th, hex(&self.set.accent));
        let Ok(frame) = Frame::new(!self.th.light, look.title(true)) else { return };
        self.options = Some(Options {
            frame,
            surface: None,
            dirty: true,
            wide: 0.0,
            bounds: None,
            section: at.unwrap_or(0),
            found: None,
            picked: None,
            find: Field::default(),
            field: Field::default(),
            hidden: false,
            sends: false,
            limit: 2000,
            typing: None,
            typed: 0.0,
            scroll: 0.0,
            most: 0.0,
            rail: 0.0,
            rail_most: 0.0,
            reveal: true,
            menu: None,
            down: (0.0, 0.0),
            held: 0.0,
            pulled: None,
            sort: None,
            tugging: false,
            flips: vec![],
            grown: None,
            slide: Anim::still(0.0),
            moved: false,
            again: f64::MAX,
            sample: String::new(),
            eyes: Eyes::default(),
            gaze: None,
            watch: Watch::default(),
            tip: None,
            asked: Asked::default(),
            at: None,
            at_rect: None,
            seek: false,
            quiet: false,
            mouse: None,
            pressed: None,
            hits: vec![],
            whole: vec![],
            rows_at: vec![],
            entries: vec![],
            room: (0.0, 0.0),
            undo: None,
            offered: None,
            said: None,
            mark: None,
        });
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
    /// Kabar di kaki jendela. Yang bisa diurungkan tetap tampil bersama tombolnya sampai ada perubahan lain.
    pub fn say(&mut self, text: impl Into<String>, undo: Option<Settings>) {
        let now = self.now();
        if let Some(o) = &mut self.options {
            let until = now + if undo.is_some() { 1e12 } else { 4000.0 };
            if undo.is_some() {
                (o.undo, o.offered) = (undo, Some(self.set.clone()));
            } else if o.offered.as_ref().is_some_and(|s| *s != self.set) {
                (o.undo, o.offered) = (None, None);
            }
            (o.said, o.dirty) = (Some((t(&text.into()), until)), true);
        }
    }

    pub fn paint_options(&mut self) {
        let now = self.now();
        // Baris yang dipindah baru disimpan setelah sampai di tempatnya.
        if let Some(s) = self.options.as_mut().and_then(|o| o.sort.take_if(|s| s.landed(now))) {
            if s.to != s.from { self.move_row(s.list, s.from, s.to) } else { self.repaint_options() }
        }
        let Some(mut o) = self.options.take() else { return };
        if o.offered.as_ref().is_some_and(|s| *s != self.set) {
            (o.offered, o.undo, o.said, o.dirty) = (None, None, None, true);
        }
        if now >= o.again && !o.sample.is_empty() && self.as_demo(|a| a.sample_sign()) == o.sample {
            o.again = now + 1000.0;
        }
        o.tick(now, |length| self.ms(length));
        let glance = o.gaze.is_some_and(|z| {
            let (x, y) = o.frame.corner();
            self.glance_from(&mut o.eyes, (x + z.mid.0, y + z.mid.1), now)
        });
        if o.dirty {
            o.dirty = false;
            o.frame.dress(!self.th.light, || Look::of(&self.th, hex(&self.set.accent)).title(o.frame.active()));
            let (w, h) = o.frame.size();
            // Selama diperkecil tidak ada yang perlu digambar lagi sampai jendelanya kembali.
            (o.again, o.gaze) = (f64::MAX, None);
            if w > 0 && h > 0 {
                if o.surface.as_ref().is_none_or(|s| (s.w, s.h) != (w, h)) {
                    o.surface = None;
                    o.surface = Surface::new(w, h).ok();
                }
                if let Some(s) = o.surface.take() {
                    let k = o.frame.scale();
                    o.bounds = Some(o.frame.bounds(k));
                    if self.draw_options(&mut o, &s, k, now) {
                        o.frame.present(&s);
                    }
                    o.show_menu(self, k);
                    let tip = o.tip.take().filter(|_| o.pressed.is_none());
                    let look = Look::of(&self.th, hex(&self.set.accent)).tip(self.th.light);
                    o.asked.tell(self, tip.map(|(r, text)| (r, text, TIP_WAIT)), look);
                    o.surface = Some(s);
                }
            }
        } else if glance && let Some(s) = o.surface.take() {
            let k = o.frame.scale();
            if self.as_demo(|a| o.draw_eyes(a, &s, k, now).is_ok()) {
                o.frame.present(&s);
            }
            o.surface = Some(s);
        }
        self.options = Some(o);
    }

    /// Pratinjaunya selalu memakai bentuk notch biasa, juga selagi notch aslinya tipis atau bersembunyi.
    fn draw_options(&mut self, o: &mut Options, s: &Surface, k: f32, now: f64) -> bool {
        let plain = if self.set.notch_minimal { crate::app::Look::Minimal } else { crate::app::Look::Full };
        let look = std::mem::replace(&mut self.look, plain);
        let done = o.draw(self, s, k, now).is_ok();
        self.look = look;
        done
    }

    /// Masukan dari menu pilihan yang terbuka, dengan letak menurut jendelanya sendiri. Salah bila `id` bukan menunya.
    pub fn menu_input(&mut self, id: isize, p: Pane) -> bool {
        let Some(o) = &self.options else { return false };
        let Some((layer, at)) = o.menu.as_ref().and_then(|m| Some((m.layer.as_ref().map(|l| &l.0).filter(|l| l.id() == id)?, m.at))) else { return false };
        let k = o.frame.scale();
        let (x0, y0) = ((at.x * k).round() as i32, (at.y * k).round() as i32);
        let p = match p {
            Pane::Move(x, y) => {
                layer.track();
                Pane::Move(x + x0, y + y0)
            }
            Pane::Down(x, y) | Pane::Double(x, y) => Pane::Down(x + x0, y + y0),
            Pane::Up(x, y) => Pane::Up(x + x0, y + y0),
            Pane::Leave | Pane::Wheel(_) => p,
            _ => return true,
        };
        self.options_input(p);
        true
    }

    pub fn options_input(&mut self, p: Pane) {
        // Selama pintasan keyboard direkam, semua tombolnya ke perekam.
        if let Pane::Key(key) = p
            && self.record_key(key)
        {
            return;
        }
        if matches!(p, Pane::Blur) {
            if self.edit_menu_open() {
                return;
            }
            self.stop_recording();
        }
        let now = self.now();
        let (long, short) = (self.ms(1000.0) / 1000.0, self.ms(105.0));
        let ms = |length: f64| length * long;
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
            Pane::Double(..) | Pane::Middle(..) => {}
            Pane::Right(x, y) => {
                let m = at(x, y);
                let Some(hit @ (Hit::Type(_) | Hit::Find)) = o.hit(m) else { return };
                let same = o.typing == Some(if let Hit::Type(row) = hit { Typing::Row(row) } else { Typing::Find });
                let marks = o.active().filter(|_| same).map(|f| f.marks());
                if !same {
                    self.commit();
                }
                self.type_in(Some(hit), m, now);
                let Some(o) = &mut self.options else { return };
                let covered = o.covered();
                let Some(f) = o.active() else { return };
                f.keep(marks.unwrap_or_default());
                let copies = !covered && !f.chosen().is_empty();
                self.open_edit_menu(crate::parts::glass::theme(&self.set, self.light), copies, |a, k| a.clip_option(k, a.now()));
            }
            Pane::Leave => (o.mouse, o.dirty) = (None, true),
            // Jendelanya dipegang untuk dipindah.
            Pane::Moved => o.dirty |= o.menu.take().is_some(),
            Pane::Blur => {
                (o.menu, o.dirty) = (None, true);
                if let Some(s) = &mut o.sort {
                    s.release(false, now, ms);
                }
                (o.pressed, o.pulled, o.tugging) = (None, None, false);
                self.commit();
            }
            Pane::Move(x, y) => {
                o.frame.track();
                let m = at(x, y);
                // Yang ditahan dan menu yang terbuka mengikuti mouse; selain itu, cukup digambar ulang bila yang ditunjuk berganti.
                o.dirty |= o.pressed.is_some() || o.pulled.is_some() || o.sort.is_some() || o.menu.is_some() || o.mouse.is_none_or(|was| o.watch.borrow().iter().any(|r| r.has(was) != r.has(m)));
                o.mouse = Some(m);
                let lifted = o.sort.as_ref().is_some_and(Sort::held);
                keys::cursor_over(o.frame.hwnd, match o.hit(m) {
                    _ if lifted => keys::Shape::UpDown,
                    _ if o.sort.is_some() || o.pulled.is_some() => keys::Shape::Arrow,
                    Some(Hit::Grip(_)) => keys::Shape::UpDown,
                    Some(Hit::Type(_) | Hit::Find) => keys::Shape::Text,
                    Some(Hit::Swatch(..) | Hit::Call(("wallpaper", "palet", _))) => keys::Shape::Hand,
                    _ => keys::Shape::Arrow,
                });
                if let Some((bar, grab)) = o.pulled {
                    o.pull(bar, m.1 - grab);
                } else if let Some(s) = &mut o.sort {
                    s.drag(m.1 + o.scroll, now, ms);
                } else if let Some(Hit::Slide(row)) = o.pressed {
                    let x = m.0 - o.held;
                    self.slide_option(row, x);
                } else if let Some(Hit::Switch(row)) = o.pressed {
                    o.tug(row, m.0);
                } else if let (Some(Hit::Type(_) | Hit::Find), Some(_)) = (o.pressed, o.typing) {
                    self.point_option(m, true);
                }
            }
            Pane::Down(x, y) => {
                let m = at(x, y);
                let hit = o.hit(m);
                (o.mouse, o.pressed, o.down, o.dirty, o.quiet) = (Some(m), hit, m, true, true);
                // Yang ditekan juga menjadi tujuan keyboard berikutnya; sela di antaranya tidak.
                if let Some(h) = hit.filter(|h| !matches!(h, Hit::Away | Hit::Lid | Hit::Pick(..) | Hit::Bar(_) | Hit::Row(_) | Hit::ClearFind)) {
                    o.at = Some(h);
                }
                let keep = matches!((hit, o.typing), (Some(Hit::Find), Some(Typing::Find))) || matches!((hit, o.typing), (Some(Hit::Type(a)), Some(Typing::Row(b))) if a == b);
                if let Some(hit @ (Hit::Switch(_) | Hit::Slide(_))) = hit {
                    let big = if matches!(hit, Hit::Switch(_)) { (1.13, 0.94) } else { (1.24, 1.14) };
                    let grow = |to: f32| Anim::from_to(now, 1.0, to, short);
                    o.grown = Some((hit, grow(big.0), grow(big.1)));
                }
                if !keep {
                    self.commit();
                }
                let rows = self.option_rows();
                let Some(o) = &mut self.options else { return };
                match hit {
                    Some(Hit::Slide(row)) => {
                        // Pegangannya ikut dari titik yang dipegang; menekan jalurnya memindahkannya ke sana.
                        o.held = o.knob(row, &rows).map(|x| m.0 - x).filter(|x| x.abs() <= 12.0).unwrap_or(0.0);
                        let x = m.0 - o.held;
                        self.slide_option(row, x);
                    }
                    Some(Hit::Grip(row) | Hit::Row(row)) => o.sort = Sort::hold(&rows, &o.rows_at, row, m.1 + o.scroll, 1.0),
                    Some(Hit::Bar(bar)) => o.grab(bar, m.1),
                    // Menu pilihan terbuka begitu ditekan, dan tertutup begitu tempat lain ditekan.
                    Some(hit @ (Hit::Open(_) | Hit::Away)) => {
                        o.pressed = None;
                        self.run_option(hit, now);
                    }
                    Some(Hit::Type(_) | Hit::Find) => self.type_in(hit, m, now),
                    _ => {}
                }
            }
            Pane::Up(x, y) => {
                let m = at(x, y);
                let (hit, pressed) = (o.hit(m), o.pressed.take());
                (o.dirty, o.pulled) = (true, None);
                if let Some((_, w, h)) = &mut o.grown {
                    w.go(now, 1.0, ms(315.0), Ease::Spring);
                    h.go(now, 1.0, ms(315.0), Ease::Spring);
                }
                if let Some(s) = &mut o.sort {
                    if s.lifted { s.release(true, now, ms) } else { o.sort = None }
                    return;
                }
                if std::mem::take(&mut o.tugging) {
                    // Bolanya dilepas di sisi yang lain berarti berubah; selain itu kembali ke tempatnya.
                    if let Some(Hit::Switch(row)) = pressed
                        && let Some(f) = o.flips.iter().find(|f| f.row == row)
                        && (f.ball.to() >= 0.5) != (o.held >= 0.5)
                    {
                        self.run_option(Hit::Switch(row), now);
                    }
                    return;
                }
                // Mouse yang ditahan dari kotaknya lalu dilepas di menunya juga memilih.
                let dragged = pressed.is_none() && matches!(hit, Some(Hit::Pick(..))) && (m.0 - o.down.0).hypot(m.1 - o.down.1) > 6.0;
                if let (Some(a), Some(b)) = (pressed.or(hit.filter(|_| dragged)), hit)
                    && a == b
                {
                    self.run_option(a, now);
                }
            }
            Pane::Wheel(by) => o.wheel(by),
            Pane::Key(key) => self.option_key(VIRTUAL_KEY(key), now),
            Pane::Char(c) => {
                if c >= 32 && c != 127 && !keys::held(VK_CONTROL) {
                    let (text, limit) = (String::from_utf16_lossy(&[c]), o.limit);
                    self.edit_option(|f| f.insert(&text, limit), now);
                }
            }
        }
    }

    fn slide_option(&mut self, row: usize, x: f32) {
        let rows = self.option_rows();
        let Some(Row::Item(Item { editor: Editor::Range { min, max, step, value, set, .. }, .. })) = rows.get(row) else { return };
        let Some(o) = &self.options else { return };
        let Some((r, _)) = o.hits.iter().find(|h| h.1 == Hit::Slide(row)) else { return };
        let share = ((x - r.x - look::SLIDER.1 / 2.0) / (r.w - look::SLIDER.1)).clamp(0.0, 1.0);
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
            o.limit = 2000;
            if let Typing::Row(row) = to {
                match rows.get(row) {
                    Some(Row::Item(Item { editor: Editor::Color { .. }, .. })) => o.limit = 7,
                    Some(Row::Item(Item { editor: Editor::Secret { .. }, .. })) => o.limit = 1000,
                    _ => {}
                }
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
            let (hidden, style) = (o.covered(), o.typing_text(lines));
            if let Some(f) = o.active() {
                f.seen(hidden, |f| {
                    let Ok(l) = self.gfx().layout(&f.text, &style, if lines { r.w } else { 100_000.0 }, 100_000.0) else { return };
                    let (x, y) = if lines { (m.0 - r.x, m.1 - r.y + f.shift) } else { (m.0 - r.x + f.shift, 5.0) };
                    f.point(&l, x, y, extend);
                });
            }
        }
        self.options = Some(o);
    }

    fn edit_option(&mut self, f: impl FnOnce(&mut Field), now: f64) {
        let Some(mut o) = self.options.take() else { return };
        let (place, hidden, before) = (o.typing_box(), o.covered(), o.find.text.clone());
        let style = place.map(|(_, lines)| o.typing_text(lines));
        if let Some(field) = o.active() {
            f(field);
            if let (Some((r, lines)), Some(style)) = (place, style) {
                field.seen(hidden, |f| {
                    if let Ok(l) = self.gfx().layout(&f.text, &style, if lines { r.w } else { 100_000.0 }, 100_000.0) {
                        f.follow(&l, r.w, r.h, lines);
                    }
                });
            }
        }
        (o.typed, o.dirty) = (now, true);
        // Yang dicari berubah; memindahkan kursor saja tidak mengubah hasilnya.
        let words = (o.typing == Some(Typing::Find) && o.find.text != before).then(|| o.find.text.to_lowercase());
        self.options = Some(o);
        if let Some(words) = words {
            let words: Vec<String> = words.split_whitespace().map(str::to_owned).collect();
            let found = (!words.is_empty()).then(|| self.search(&words));
            if let Some(o) = &mut self.options {
                if found.is_none() {
                    o.clear_find();
                }
                (o.found, o.picked, o.rail) = (found, None, 0.0);
            }
        }
    }

    /// Kursor naik atau turun satu baris.
    fn move_line(&mut self, down: bool, extend: bool, now: f64) {
        let Some((o, (r, _))) = self.options.as_ref().and_then(|o| Some((o, o.typing_box()?))) else { return };
        if let Ok(l) = self.gfx().layout(&o.field.text, &o.typing_text(true), r.w, 100_000.0) {
            self.edit_option(|f| f.vertical(&l, down, extend), now);
        }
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
                    Row::Header(h) if h != s.title => t(h),
                    Row::Item(x) if !x.label.is_empty() && !x.plain && !matches!(x.editor, Editor::Text { .. } | Editor::Lines { .. }) => x.label,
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
        let (ctrl, shift, length) = (keys::held(VK_CONTROL), keys::held(VK_SHIFT), self.ms(170.0));
        let Some(o) = &mut self.options else { return };
        o.dirty = true;
        if ctrl && k == VK_F {
            self.commit();
            if let Some(o) = &mut self.options {
                (o.typing, o.typed, o.limit) = (Some(Typing::Find), now, 2000);
                o.find.all();
            }
            return;
        }
        if k == VK_ESCAPE {
            if let Some(s) = o.sort.as_mut().filter(|s| s.held()) {
                s.release(false, now, |_| length);
            } else if o.menu.take().is_some() {
                o.typing = None;
            } else if o.typing == Some(Typing::Find) && !o.find.text.is_empty() {
                o.clear_find();
            } else {
                o.typing = None;
            }
            return;
        }
        let limit = o.limit;
        let lines = matches!(o.typing_box(), Some((_, true)));
        match k {
            // Membuka yang teratas di daftarnya; panah bawah sekaligus pindah ke sana.
            VK_RETURN | VK_DOWN if o.typing == Some(Typing::Find) => {
                let first = match &o.found {
                    Some(f) if f.is_empty() => return,
                    Some(_) => Hit::Found(0),
                    None => Hit::Section(0),
                };
                if k == VK_DOWN {
                    (o.typing, o.at, o.seek, o.quiet) = (None, Some(first), true, false);
                }
                self.run_option(first, now);
            }
            VK_UP | VK_DOWN if lines => self.move_line(k == VK_DOWN, shift, now),
            VK_RETURN if !lines => {
                let pressed = o.typing.filter(|_| o.covered() || o.sends);
                self.commit();
                if let Some(Typing::Row(row)) = pressed {
                    self.run_option(Hit::Button(row, 0), now);
                }
            }
            VK_RETURN => self.edit_option(|f| f.insert("\n", limit), now),
            VK_A if ctrl => self.edit_option(Field::all, now),
            VK_C | VK_X | VK_V if ctrl => self.clip_option(k, now),
            VK_BACK => self.edit_option(|f| f.erase(if ctrl { Go::WordLeft } else { Go::Left }), now),
            VK_DELETE => self.edit_option(|f| f.erase(if ctrl { Go::WordRight } else { Go::Right }), now),
            VK_LEFT => self.edit_option(|f| f.go(if ctrl { Go::WordLeft } else { Go::Left }, shift), now),
            VK_RIGHT => self.edit_option(|f| f.go(if ctrl { Go::WordRight } else { Go::Right }, shift), now),
            VK_HOME => self.edit_option(|f| f.go(Go::Home, shift), now),
            VK_END => self.edit_option(|f| f.go(Go::End, shift), now),
            _ => {}
        }
    }

    /// Menyalin, memotong, atau menempel di kolom yang sedang diketik.
    fn clip_option(&mut self, k: VIRTUAL_KEY, now: f64) {
        let Some(o) = &mut self.options else { return };
        let (hwnd, limit, lines, covered) = (o.frame.hwnd, o.limit, matches!(o.typing_box(), Some((_, true))), o.covered());
        if k == VK_V {
            let text = shell::paste(hwnd);
            let text = if lines { text } else { text.replace('\n', " ") };
            return self.edit_option(|f| f.insert(&text, limit), now);
        }
        if let Some(f) = o.active().filter(|f| !covered && !f.chosen().is_empty()) {
            shell::copy(hwnd, f.chosen());
            if k == VK_X {
                self.edit_option(|f| f.insert("", limit), now);
            }
        }
    }

    fn run_option(&mut self, hit: Hit, now: f64) {
        let (rows, length) = (self.option_rows(), self.ms(245.0));
        let Some(o) = &mut self.options else { return };
        o.dirty = true;
        let item = |row: usize| rows.get(row).and_then(|r| if let Row::Item(i) = r { Some(i) } else { None });
        match hit {
            // Bagian yang sudah terbuka tidak dibuka lagi, jadi gulirannya tetap.
            Hit::Section(i) if i != o.section => o.show(i, now, length),
            Hit::Section(_) => {}
            Hit::Found(i) => {
                let Some((section, row)) = o.found.as_ref().and_then(|f| f.get(i)).cloned() else { return };
                if o.picked.replace(i) != Some(i) {
                    o.show(section, now, length);
                    o.mark = row.map(|row| Mark { row, until: now + Mark::LONG, reached: false });
                }
            }
            Hit::ClearFind => {
                o.clear_find();
                (o.typing, o.typed) = (Some(Typing::Find), now);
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
            Hit::Open(row) => o.menu = if o.menu.as_ref().is_some_and(|m| m.row == row) { None } else { Some(Menu::new(row)) },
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
            Hit::Find | Hit::Type(_) | Hit::Slide(_) | Hit::Grip(_) | Hit::Row(_) | Hit::Bar(_) | Hit::Lid => {}
        }
    }

    /// Memindah isi daftarnya ke urutan baru.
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

impl Options {
    pub fn wake(&self, now: f64) -> Option<f64> {
        let caret = self.typing.map(|_| now + 530.0 - (now - self.typed) % 530.0);
        // Batas FPS-nya sama dengan layar biasa; gerakannya pendek dan kecil.
        let frame = (self.moving(now) || self.moved).then_some(now + 1000.0 / 60.0);
        [caret, frame, Some(self.again), self.gaze.map(|_| self.eyes.next), self.said.as_ref().map(|s| s.1), self.mark.as_ref().map(|m| m.until)].into_iter().flatten().reduce(f64::min)
    }
    fn moving(&self, now: f64) -> bool {
        self.slide.moving(now)
            || self.mark.as_ref().is_some_and(|m| (0.0..1.0).contains(&m.share(now)))
            || self.grown.as_ref().is_some_and(|(_, x, y)| x.moving(now) || y.moving(now))
            || self.flips.iter().any(|f| f.ball.moving(now) || f.light.moving(now))
            || self.sort.as_ref().is_some_and(|s| s.lifted)
    }
    /// `ms` mengubah lama gerakan menurut pengaturan.
    fn tick(&mut self, now: f64, ms: impl Fn(f64) -> f64) {
        if self.said.as_ref().is_some_and(|s| now >= s.1) {
            (self.said, self.dirty) = (None, true);
        }
        if self.mark.as_ref().is_some_and(|m| now >= m.until) {
            (self.mark, self.dirty) = (None, true);
        }
        // Mendekati tepi jendela menggulir daftarnya, supaya baris bisa dibawa ke bagian yang belum terlihat.
        if let (Some(s), Some((_, y))) = (self.sort.as_mut().filter(|s| s.held()), self.mouse) {
            let pull = (y - self.room.0 - 56.0).min(0.0) + (y - self.room.1 + 56.0).max(0.0);
            self.scroll = (self.scroll + (pull / 6.0).clamp(-12.0, 12.0)).clamp(0.0, self.most);
            s.drag(y + self.scroll, now, ms);
        }
        // Keadaan akhir setelah gerakannya selesai juga harus digambar.
        let moving = self.moving(now);
        self.dirty |= self.typing.is_some() || moving || self.moved || now >= self.again;
        self.moved = moving;
    }
    /// Setelan berubah dari tempat lain, misalnya notch yang digeser.
    pub fn stale(&mut self) {
        self.dirty = true;
    }
    /// Membuka bagian ini dari atas. Isinya bergeser sedikit dari arah datangnya.
    fn show(&mut self, section: usize, now: f64, length: f64) {
        self.slide = Anim::still(match section.cmp(&self.section) {
            _ if length <= 0.0 => 0.0,
            std::cmp::Ordering::Less => -10.0,
            std::cmp::Ordering::Equal => 0.0,
            std::cmp::Ordering::Greater => 10.0,
        });
        self.slide.go(now, 0.0, length, Ease::Spring);
        (self.section, self.scroll, self.menu, self.mark, self.sort) = (section, 0.0, None, None, None);
        (self.reveal, self.dirty) = (true, true);
        self.flips.clear();
    }
    /// Mengosongkan pencarian; daftar bagiannya kembali, dan halamannya mulai dari atas lagi.
    fn clear_find(&mut self) {
        self.find.set("");
        (self.found, self.picked, self.scroll, self.reveal, self.dirty) = (None, None, 0.0, true, true);
    }
    fn hit(&self, m: (f32, f32)) -> Option<Hit> {
        self.hits.iter().rev().find(|h| h.0.has(m)).map(|h| h.1)
    }
    fn active(&mut self) -> Option<&mut Field> {
        Some(if self.typing? == Typing::Find { &mut self.find } else { &mut self.field })
    }
    /// Ada yang sedang diketik, tetapi jendela ini bukan lagi yang dipakai.
    pub fn left(&self, front: Handle) -> bool {
        self.typing.is_some() && front != self.frame.hwnd
    }
    /// Yang sedang diketik rahasia.
    fn covered(&self) -> bool {
        self.hidden && matches!(self.typing, Some(Typing::Row(_)))
    }
    /// Letak tulisan yang sedang diketik, dan apakah kolomnya berbaris banyak.
    fn typing_box(&self) -> Option<(Rect, bool)> {
        let row = if let Typing::Row(r) = self.typing? { Some(r) } else { None };
        self.entries.iter().find(|e| e.row == row).map(|e| (e.at, e.lines))
    }
    fn typing_text(&self, lines: bool) -> Txt {
        if self.typing == Some(Typing::Find) { word(13.0, WHITE).top() } else { entry_text(WHITE, lines) }
    }

    // ---------------------------------------------------------------- menggulir

    /// Guliran sekarang, dan sejauh apa bisa digulir.
    fn rolled(&self, which: Bar) -> (f32, f32) {
        match which {
            Bar::Page => (self.scroll, self.most),
            Bar::Rail => (self.rail, self.rail_most),
            Bar::Menu => self.menu.as_ref().map_or((0.0, 0.0), |m| (m.scroll, m.most)),
        }
    }
    fn roll(&mut self, which: Bar, to: f32) {
        let to = to.clamp(0.0, self.rolled(which).1);
        match which {
            Bar::Page => self.scroll = to,
            Bar::Rail => self.rail = to,
            Bar::Menu => self.menu.iter_mut().for_each(|m| m.scroll = to),
        }
        self.dirty = true;
    }
    fn wheel(&mut self, by: f32) {
        let which = if self.menu.is_some() { Bar::Menu } else if self.mouse.is_some_and(|m| m.0 < self.rail_width()) { Bar::Rail } else { Bar::Page };
        self.roll(which, self.rolled(which).0 - by * STEP);
    }
    fn track(&self, which: Bar) -> Option<Rect> {
        self.hits.iter().find(|h| h.1 == Hit::Bar(which)).map(|h| h.0)
    }
    /// Menekan batang gulir: pegangannya dipegang, sedangkan jalurnya menggulir satu layar.
    fn grab(&mut self, which: Bar, y: f32) {
        let Some(r) = self.track(which) else { return };
        let (scroll, most) = self.rolled(which);
        let (at, tall) = thumb(r.h, scroll, most);
        let y = y - r.y;
        if y < at {
            self.roll(which, scroll - r.h);
        } else if y > at + tall {
            self.roll(which, scroll + r.h);
        } else {
            self.pulled = Some((which, y - at));
        }
    }
    /// Menarik pegangannya ke titik ini.
    fn pull(&mut self, which: Bar, y: f32) {
        let Some(r) = self.track(which) else { return };
        let most = self.rolled(which).1;
        let room = (r.h - thumb(r.h, 0.0, most).1).max(1.0);
        self.roll(which, (y - r.y) / room * most);
    }

    // ---------------------------------------------------------------- sakelar dan penggeser

    /// Letak bola sakelar dan terang warnanya; keduanya bergerak bila keadaannya baru berubah.
    fn flip(&mut self, app: &App, row: usize, label: &str, on: bool, now: f64) -> (f32, f32) {
        let goal = if on { 1.0 } else { 0.0 };
        let held = self.tugging && self.pressed == Some(Hit::Switch(row));
        match self.flips.iter_mut().find(|f| f.row == row && f.label == label) {
            Some(f) => {
                if !held && f.ball.to() != goal {
                    f.ball.go(now, goal, app.ms(300.0), Ease::Spring);
                    f.light.go(now, goal, app.ms(145.0), Ease::Steady);
                }
                (f.ball.at(now), f.light.at(now))
            }
            None => {
                self.flips.retain(|f| f.row != row);
                self.flips.push(Flip { row, label: label.to_owned(), ball: Anim::still(goal), light: Anim::still(goal) });
                (goal, goal)
            }
        }
    }
    /// Menyeret bola sakelar mengikuti mouse.
    fn tug(&mut self, row: usize, x: f32) {
        let Some(f) = self.flips.iter_mut().find(|f| f.row == row) else { return };
        let by = x - self.down.0;
        if !self.tugging {
            if by.abs() < keys::drag_distance() {
                return;
            }
            (self.tugging, self.held) = (true, f.ball.to());
        }
        let at = (self.held + by / 20.0).clamp(0.0, 1.0);
        (f.ball, f.light) = (Anim::still(at), Anim::still(at));
    }
    /// Besar bola atau pegangan yang sedang ditekan.
    fn grown(&self, hit: Hit, now: f64) -> (f32, f32) {
        self.grown.as_ref().filter(|g| g.0 == hit).map_or((1.0, 1.0), |(_, x, y)| (x.at(now), y.at(now)))
    }
    /// Letak tengah pegangan penggeser di baris ini.
    fn knob(&self, row: usize, rows: &[Row]) -> Option<f32> {
        let Some(Row::Item(Item { editor: Editor::Range { min, max, value, .. }, .. })) = rows.get(row) else { return None };
        let (r, _) = self.hits.iter().find(|h| h.1 == Hit::Slide(row))?;
        Some(r.x + look::SLIDER.1 / 2.0 + (r.w - look::SLIDER.1) * (value - min) as f32 / (max - min).max(1) as f32)
    }

    /// Lebar daftar kiri. Jendela yang sempit menyempitkannya; lebarnya dihitung dengan bingkainya.
    fn rail_width(&self) -> f32 {
        if self.wide + 16.0 < 840.0 { 213.0 } else { 252.0 }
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
        let o = self.options.as_ref()?;
        let (size, k) = (o.frame.size(), o.frame.scale());
        self.option_photo_of(section, scroll, size, k)
    }
    /// Sama, untuk isi jendela seukuran ini dengan skala layar `k`. Yang sedang bergerak dianggap sudah sampai.
    pub fn option_photo_of(&mut self, section: usize, scroll: f32, (w, h): (i32, i32), k: f32) -> Option<Surface> {
        if self.options.is_none() {
            self.open_options(None);
        }
        let mut o = self.options.take()?;
        o.reveal |= o.section != section;
        (o.section, o.scroll, o.slide, o.grown) = (section, scroll, Anim::still(0.0), None);
        o.flips.clear();
        let s = Surface::new(w, h).ok()?;
        let done = self.draw_options(&mut o, &s, k, 0.0);
        self.options = Some(o);
        done.then_some(s)
    }
}

/// Tulisan di kolom ketik.
fn entry_text(c: Color, lines: bool) -> Txt {
    let t = word(13.5, c).top();
    if lines { t.wrap() } else { t }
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

    #[test]
    fn pratinjau_yang_isinya_sama_tidak_digambar_ulang_tiap_detik() {
        crate::parts::trial("pratinjau-diam", |a| {
            use crate::settings::IdleSlot::{Empty, Ram};
            crate::parts::coding::sample_off(a, false);
            a.change(|s| (s.left_slot, s.center_slot, s.right_slot) = (Empty, Empty, Empty));
            a.open_options(Some("Bilah tertutup"));
            a.paint_options();
            // Daerah yang ditunjuk mouse dicatat ulang setiap kali jendelanya digambar.
            let drawn = |a: &mut App| {
                let o = a.options.as_mut().unwrap();
                assert!(!o.dirty && o.again < 1e9);
                o.watch.borrow_mut().clear();
                o.again = 0.0;
                a.paint_options();
                let o = a.options.as_ref().unwrap();
                assert!(o.again > 0.0, "diperiksa lagi sedetik kemudian");
                !o.watch.borrow().is_empty()
            };
            assert!(!drawn(a), "tidak ada yang berganti");
            a.set.right_slot = Ram;
            assert!(drawn(a) && !drawn(a), "isi yang berganti digambar sekali");
            a.sample_glass();
            assert!(drawn(a) && !drawn(a), "kaca yang baru selesai disiapkan juga");
        });
    }

    #[test]
    fn gerak_mouse_menggambar_ulang_hanya_bila_yang_ditunjuk_berganti() {
        crate::parts::trial("tunjuk", |a| {
            a.change(|s| (s.left_slot, s.right_slot) = (crate::settings::IdleSlot::Empty, crate::settings::IdleSlot::Empty));
            let (size, mut still, mut drawn) = ((974, 743), 0, 0);
            let shot = |a: &mut App| {
                let (mut o, s) = (a.options.take().unwrap(), Surface::new(size.0, size.1).unwrap());
                assert!(a.draw_options(&mut o, &s, 1.0, 5000.0));
                a.options = Some(o);
                crate::app::bmp(&s)
            };
            for title in ["Umum", "Tampilan", "Halaman", "Wallpaper"] {
                a.option_photo_of(SECTIONS.iter().position(|s| s.title == title).unwrap(), 0.0, size, 1.0).unwrap();
                let (k, mut last) = (a.options.as_ref().unwrap().frame.scale(), shot(a));
                // Turun menyusuri daftar kiri, lalu naik menyusuri isi halamannya sampai ke tombol di kanannya.
                for i in 0..20 {
                    let (x, y) = if i < 6 { (120.0, 130.0 + i as f32 * 17.0) } else { (420.0 + (i - 6) as f32 * 38.0, 640.0 - (i - 6) as f32 * 31.0) };
                    a.options.as_mut().unwrap().dirty = false;
                    a.options_input(Pane::Move((x * k).round() as i32, (y * k).round() as i32));
                    let dirty = a.options.as_ref().unwrap().dirty;
                    let now = shot(a);
                    assert!(dirty || now == last, "{title}: gambarnya berganti di {x}, {y}");
                    (still, drawn, last) = (still + !dirty as u32, drawn + dirty as u32, now);
                }
            }
            assert!(still >= 20 && drawn >= 20, "{still} gerakan tanpa menggambar, {drawn} dengan menggambar");
        });
    }

    #[test]
    fn mata_di_pratinjau_digambar_ulang_tanpa_sisa_jendelanya() {
        crate::parts::trial("mata-pratinjau", |a| {
            crate::parts::coding::sample_off(a, false);
            // Tanpa jam dan baterai, yang bisa berganti di tengah pengujian.
            let empty = crate::settings::IdleSlot::Empty;
            a.change(|s| (s.idle_eyes, s.left_slot, s.center_slot, s.right_slot) = (true, empty, empty, empty));
            let at = SECTIONS.iter().position(|s| s.title == "Bilah tertutup").unwrap();
            let (size, now) = ((974, 743), 5000.0);
            for (k, opacity, glass) in [(1.0, 100, false), (1.25, 60, false), (1.5, 100, true)] {
                a.change(|s| s.opacity_percent = opacity);
                if glass {
                    a.sample_glass();
                }
                let s = a.option_photo_of(at, 0.0, size, k).unwrap();
                let draw = |a: &mut App, s: &Surface, sight: (f32, f32), part: bool| {
                    let mut o = a.options.take().unwrap();
                    o.eyes.face(sight.0, sight.1);
                    o.slide = Anim::still(0.0);
                    if part { assert!(a.as_demo(|a| o.draw_eyes(a, s, k, now).is_ok())) } else { assert!(a.draw_options(&mut o, s, k, now)) }
                    let z = o.gaze.expect("matanya terlihat");
                    assert!(z.part.w < size.0 as f32 / 4.0 && z.part.h < 80.0 * k, "{:?}", z.part);
                    a.options = Some(o);
                    crate::app::bmp(s)
                };
                let (ahead, aside) = (draw(a, &s, (0.0, 0.0), false), draw(a, &s, (-0.95, 0.9), true));
                let (whole, again) = (Surface::new(size.0, size.1).unwrap(), Surface::new(size.0, size.1).unwrap());
                assert!(ahead != aside, "lirikannya terlihat");
                assert!(aside == draw(a, &whole, (-0.95, 0.9), false), "sama persis dengan menggambar seluruh jendelanya ({k})");
                assert!(draw(a, &s, (0.95, -0.9), true) == draw(a, &again, (0.95, -0.9), false), "tanpa bekas lirikan sebelumnya ({k})");
            }
            // Kegiatan yang menggantikan matanya butuh tempat yang lebih lebar, jadi seluruh jendelanya digambar lagi.
            let s = a.option_photo_of(at, 0.0, size, 1.0).unwrap();
            let mut o = a.options.take().unwrap();
            let wake = o.wake(now).unwrap();
            a.set.center_slot = crate::settings::IdleSlot::Clock;
            o.dirty = false;
            assert!(a.as_demo(|a| o.draw_eyes(a, &s, 1.0, now).is_ok()) && o.dirty && o.gaze.is_none());
            assert!(wake <= now + 140.0);
            a.options = Some(o);
            a.set.idle_eyes = false;
            a.option_photo_of(at, 0.0, size, 1.0).unwrap();
            assert!(a.options.as_ref().unwrap().gaze.is_none(), "tanpa mata, pratinjaunya kembali digambar sekali sedetik");
        });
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
        assert_eq!(a.options.as_ref().unwrap().field.masked().text, "\u{25CF}".repeat(KEY.len()));

        // Enter sama dengan Simpan. Kuncinya ditolak, tetapi tetap ada di kolomnya untuk diperbaiki.
        a.options_input(Pane::Key(VK_RETURN.0));
        assert!(a.options.as_ref().unwrap().field.text.is_empty() && matches!(&rows(&a)[row + 1], Row::Reply(t) if t.contains("OpenAI")));
        assert_eq!(rows(&a).len(), count, "baris lain tidak bergeser selagi diketik");
        a.until("ditolak", |a| matches!(&rows(a)[row + 1], Row::Reply(t) if t.contains("ditolak")));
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
    fn klik_kanan_di_kolom_teks() {
        let (server, _) = serve(|_, _, s| answer(s, 200, "", "{}"));
        let mut a = app("klik-kanan", server);
        a.open_options(Some("Umum"));
        press(&mut a, Hit::Find);
        write(&mut a, "dock");
        a.options.as_mut().unwrap().find.all();
        a.option_photo_at(0, 0.0).unwrap();
        let at = spot(&a, |h| h == Hit::Find);
        a.options_input(Pane::Right(at.0, at.1));
        assert!(a.edit_menu_open());
        assert_eq!(a.flyout_labels(), ["Potong", "Salin", "Tempel"]);
        a.options_input(Pane::Blur);
        let o = a.options.as_ref().unwrap();
        assert!(o.typing == Some(Typing::Find) && o.find.chosen() == "dock", "kolomnya tetap dipakai dan pilihannya bertahan");
        a.close_flyout(true);
        assert!(!a.edit_menu_open());
        a.options_input(Pane::Blur);
        assert!(a.options.as_ref().unwrap().typing.is_none());
        let _ = std::fs::remove_dir_all(a.folder());
    }

    fn spot(a: &App, want: impl Fn(Hit) -> bool) -> (i32, i32) {
        let o = a.options.as_ref().unwrap();
        let (r, k) = (o.hits.iter().find(|h| want(h.1)).expect("tempatnya tidak tampil").0, o.frame.scale());
        ((r.cx() * k) as i32, (r.cy() * k) as i32)
    }
    fn mouse(a: &mut App, from: (i32, i32), path: &[(i32, i32)]) {
        a.options_input(Pane::Move(from.0, from.1));
        a.options_input(Pane::Down(from.0, from.1));
        let mut last = from;
        for (x, y) in path {
            last = (*x, *y);
            a.options_input(Pane::Move(*x, *y));
            a.paint_options();
        }
        a.options_input(Pane::Up(last.0, last.1));
        a.paint_options();
    }

    #[test]
    fn menu_pilihan_punya_jendelanya_sendiri() {
        let mut a = App::trial("atur-menu");
        a.open_options(Some("Umum"));
        a.paint_options();
        let row = rows(&a).iter().position(|r| is(r, "Format jam")).unwrap();
        let at = spot(&a, |h| h == Hit::Open(row));
        // Terbuka begitu ditekan, dengan yang terpilih tersorot.
        a.options_input(Pane::Down(at.0, at.1));
        a.options_input(Pane::Up(at.0, at.1));
        a.paint_options();
        let (o, before) = (a.options.as_ref().unwrap(), a.set.clock);
        let (menu, k) = (o.menu.as_ref().unwrap(), o.frame.scale());
        let (id, item) = (menu.layer.as_ref().unwrap().0.id(), menu.items[2].1.moved(-menu.at.x, -menu.at.y));
        assert_eq!((menu.lit, menu.items.len()), (Some(0), 3));
        let at = ((item.cx() * k) as i32, (item.cy() * k) as i32);
        assert!(!a.menu_input(id + 1, Pane::Move(at.0, at.1)), "jendela lain bukan urusannya");
        assert!(a.menu_input(id, Pane::Move(at.0, at.1)));
        a.paint_options();
        assert_eq!(a.options.as_ref().unwrap().menu.as_ref().unwrap().lit, Some(2));
        a.menu_input(id, Pane::Down(at.0, at.1));
        a.menu_input(id, Pane::Up(at.0, at.1));
        assert!(a.options.as_ref().unwrap().menu.is_none() && a.set.clock != before);
        // Menekan tempat lain hanya menutupnya.
        a.change(|s| s.clock = before);
        a.paint_options();
        let (combo, toggle) = (spot(&a, |h| h == Hit::Open(row)), spot(&a, |h| matches!(h, Hit::Switch(_))));
        a.options_input(Pane::Down(combo.0, combo.1));
        a.options_input(Pane::Up(combo.0, combo.1));
        a.paint_options();
        let set = a.set.clone();
        a.options_input(Pane::Down(toggle.0, toggle.1));
        a.options_input(Pane::Up(toggle.0, toggle.1));
        assert!(a.options.as_ref().unwrap().menu.is_none() && a.set == set);
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn digeser_dengan_mouse() {
        let mut a = App::trial("atur-geser");
        // Barisnya disimpan setelah gerakannya selesai.
        let settle = |a: &mut App| {
            std::thread::sleep(std::time::Duration::from_millis(220));
            a.paint_options();
        };
        a.open_options(Some("Halaman"));
        a.paint_options();
        // Baris pertama ditarik melewati tengah baris ketiga; selanya juga bisa dipegang, bukan hanya pegangannya.
        let (first, k) = (a.set.pages[0], a.options.as_ref().unwrap().frame.scale());
        let row = rows(&a).iter().position(|r| matches!(r, Row::Item(_))).unwrap();
        let (x, y) = spot(&a, |h| h == Hit::Row(row));
        mouse(&mut a, (x, y), &[(x, y + (20.0 * k) as i32), (x, y + (100.0 * k) as i32)]);
        settle(&mut a);
        assert_eq!(a.set.pages[2], first);
        // Esc membatalkannya.
        let pages = a.set.pages.clone();
        a.options_input(Pane::Down(x, y));
        a.options_input(Pane::Move(x, y + (125.0 * k) as i32));
        a.options_input(Pane::Key(VK_ESCAPE.0));
        settle(&mut a);
        assert!(a.options.as_ref().unwrap().sort.is_none() && a.set.pages == pages);
        a.options_input(Pane::Up(x, y + (125.0 * k) as i32));

        // Sakelar yang bolanya digeser ke sisi lain berubah, dan yang dikembalikan tetap.
        let (x, y) = spot(&a, |h| matches!(h, Hit::Switch(_)));
        mouse(&mut a, (x, y), &[(x - (16.0 * k) as i32, y), (x, y)]);
        assert_eq!(a.set.pages, pages);
        mouse(&mut a, (x, y), &[(x - (16.0 * k) as i32, y)]);
        assert_eq!(a.set.pages.len() + 1, pages.len());

        // Batang gulir: menarik pegangannya, lalu menekan jalurnya untuk kembali satu layar.
        let (x, _) = spot(&a, |h| h == Hit::Bar(Bar::Page));
        let o = a.options.as_ref().unwrap();
        let (track, most) = (o.track(Bar::Page).unwrap(), o.most);
        let top = (track.y * k) as i32 + 12;
        mouse(&mut a, (x, top), &[(x, top + 40), (x, top + 4000)]);
        assert_eq!(a.options.as_ref().unwrap().scroll, most);
        mouse(&mut a, (x, top), &[]);
        let o = a.options.as_ref().unwrap();
        assert!((o.scroll - (most - track.h).max(0.0)).abs() < 1.0 && o.pulled.is_none());
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn urungkan_hilang_setelah_perubahan_lain() {
        let mut a = App::trial("atur-urung");
        a.open_options(Some("Umum"));
        a.paint_options();
        let (now, before) = (a.now(), a.set.clone());
        a.run_option(Hit::Reset, now);
        a.command(Cmd::Preset(1), now);
        a.paint_options();
        assert!(a.options_said().is_some_and(|s| s.1) && a.set != before);
        // Kabar lain tidak menghilangkan tombolnya, sedangkan perubahan setelan menghilangkannya.
        a.say("Kode disalin.", None);
        a.paint_options();
        assert_eq!(a.options_said(), Some(("Kode disalin.", true)));
        a.change(|s| s.keep_open = !s.keep_open);
        a.paint_options();
        assert_eq!(a.options_said(), None);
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
