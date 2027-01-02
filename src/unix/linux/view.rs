//! Jendela KCG Notch di X11, dan kejadian yang diterimanya.
use super::{
    keymap::{self, Keymap},
    x11::{EVERYWHERE, Server},
};
use crate::{
    geom::Rect,
    gfx::{Error, Result, Surface},
    win::{
        keys::*,
        layer::Level,
        window::{Input, Pane, Shape, push},
    },
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    sync::atomic::{AtomicBool, AtomicI32, AtomicU16, Ordering::Relaxed},
};
use x11rb::{
    connection::{Connection, RequestConnection},
    protocol::{
        Event,
        randr::{ConnectionExt as _, NotifyMask},
        shape::{ConnectionExt as _, SK, SO},
        xfixes::{ConnectionExt as _, SelectionEventMask},
        xinput::{self, ConnectionExt as _, XIEventMask},
        xproto::{ConnectionExt as _, *},
    },
};

/// Macam jendela; menentukan letaknya terhadap jendela lain dan ke mana kejadiannya dikirim.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Notch,
    Layer(Level),
    /// `cross` memakai kursor silang.
    Sheet { cross: bool },
    /// Berbingkai dengan ukuran tetap.
    Plain,
    /// Pengaturan: berbingkai dan bisa diubah ukurannya.
    Options,
}
impl Kind {
    fn framed(self) -> bool {
        matches!(self, Kind::Plain | Kind::Options)
    }
    fn send(self, id: isize, pane: Pane) {
        match self {
            Kind::Notch => push(match pane {
                Pane::Move(x, y) => Input::Move(x, y),
                Pane::Leave => Input::Leave,
                Pane::Down(x, y) | Pane::Double(x, y) => Input::Down(x, y),
                Pane::Up(x, y) => Input::Up(x, y),
                Pane::Right(x, y) => Input::Right(x, y),
                Pane::Wheel(by) => Input::Wheel(by),
                Pane::Key(k) => Input::Key(k),
                Pane::Char(c) => Input::Char(c),
                Pane::Blur => Input::Blur,
                Pane::Close => Input::Quit,
                Pane::Middle(..) | Pane::Paint | Pane::Moved => return,
            }),
            Kind::Options => push(Input::Pane(pane)),
            _ => push(Input::Layer(id, pane)),
        }
    }
}

/// Gambar jendelanya di server, yang dipakai server untuk menggambar ulang sendiri.
struct Pix {
    id: Pixmap,
    w: u16,
    h: u16,
}

/// Keadaan X11 milik thread utama.
pub struct Desk {
    pub x: Server,
    visual: Visualid,
    colors: Colormap,
    gc: Gcontext,
    /// Kunci pembuat gambar per kedalaman warnanya hanya sah untuk kedalaman itu, jadi diambil dari jendela penolong.
    helper: Window,
    /// Ada yang menggabungkan jendela tembus pandang; tanpa itu, bagian kosongnya dipotong dari jendelanya. Bisa baru menyala belakangan.
    blends: Cell<bool>,
    kinds: RefCell<HashMap<Window, Kind>>,
    keys: RefCell<Keymap>,
    /// Pintasan global: nomor, tombol fisik, dan tombol pengubahnya.
    bound: RefCell<Vec<(i32, u8, u16)>>,
    cursors: RefCell<HashMap<u16, Cursor>>,
    /// Klik terakhir, untuk mengenali klik ganda.
    click: Cell<(Window, u32, i16, i16)>,
    early: RefCell<Vec<Event>>,
    random: bool,
}

/// Tombol pengubah dan tombol mouse menurut kejadian terakhir.
pub static STATE: AtomicU16 = AtomicU16::new(0);
/// Semua tombol diteruskan, bukan hanya Caps Lock.
static RAW: AtomicBool = AtomicBool::new(false);
static CAPS_HEARD: AtomicBool = AtomicBool::new(false);
/// Ujung pipa untuk membangunkan thread utama.
static WAKE: AtomicI32 = AtomicI32::new(-1);
static NEWS: AtomicBool = AtomicBool::new(false);

thread_local! {
    static DESK: RefCell<Option<Option<Rc<Desk>>>> = const { RefCell::new(None) };
}
/// None saat diuji, atau bila tidak ada X11.
pub fn desk() -> Option<Rc<Desk>> {
    if cfg!(test) {
        return None;
    }
    DESK.with_borrow_mut(|d| d.get_or_insert_with(|| Desk::open().map(Rc::new)).clone())
}

/// Semua yang ingin diketahui tentang jendela sendiri.
fn wanted() -> EventMask {
    EventMask::KEY_PRESS | EventMask::KEY_RELEASE | EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION | EventMask::ENTER_WINDOW | EventMask::LEAVE_WINDOW | EventMask::EXPOSURE | EventMask::STRUCTURE_NOTIFY | EventMask::FOCUS_CHANGE
}

impl Desk {
    fn open() -> Option<Desk> {
        let x = Server::open()?;
        let screen = &x.conn.setup().roots[x.screen];
        // Visual 32 bit, yang punya saluran kepekatan.
        let visual = screen.allowed_depths.iter().find(|d| d.depth == 32)?.visuals.iter().find(|v| v.class == VisualClass::TRUE_COLOR && v.red_mask == 0xFF_0000)?.visual_id;
        let (colors, helper, gc) = (x.conn.generate_id().ok()?, x.conn.generate_id().ok()?, x.conn.generate_id().ok()?);
        x.conn.create_colormap(ColormapAlloc::NONE, colors, x.root, visual).ok()?;
        let set = CreateWindowAux::new().background_pixel(0).border_pixel(0).colormap(colors).override_redirect(1);
        x.conn.create_window(32, helper, x.root, -10, -10, 1, 1, 0, WindowClass::INPUT_OUTPUT, visual, &set).ok()?;
        x.conn.create_gc(gc, helper, &CreateGCAux::new().graphics_exposures(0)).ok()?;
        x.conn.change_window_attributes(x.root, &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE | EventMask::STRUCTURE_NOTIFY)).ok()?;
        let random = x.conn.extension_information(x11rb::protocol::randr::X11_EXTENSION_NAME).ok().flatten().is_some();
        if random {
            let _ = x.conn.randr_select_input(x.root, NotifyMask::SCREEN_CHANGE | NotifyMask::CRTC_CHANGE);
        }
        // Yang dipakai XInput2 harus disepakati versinya dulu.
        let _ = x.conn.xinput_xi_query_version(2, 2).ok().and_then(|c| c.reply().ok());
        let _ = x.conn.xfixes_query_version(5, 0).ok().and_then(|c| c.reply().ok());
        let keys = Keymap::read(&x);
        let d = Desk { visual, colors, gc, helper, blends: Cell::new(false), kinds: RefCell::default(), keys: RefCell::new(keys), bound: RefCell::default(), cursors: RefCell::default(), click: Cell::default(), early: RefCell::default(), random, x };
        d.blends.set(d.composited());
        let manager = d.x.atom(&format!("_NET_WM_CM_S{}", d.x.screen));
        let _ = d.x.conn.xfixes_select_selection_input(d.x.root, manager, SelectionEventMask::SET_SELECTION_OWNER | SelectionEventMask::SELECTION_WINDOW_DESTROY | SelectionEventMask::SELECTION_CLIENT_CLOSE);
        let _ = d.x.conn.flush();
        Some(d)
    }
    fn composited(&self) -> bool {
        let name = self.x.atom(&format!("_NET_WM_CM_S{}", self.x.screen));
        self.x.conn.get_selection_owner(name).ok().and_then(|c| c.reply().ok()).is_some_and(|r| r.owner != 0)
    }

    /// Menerima semua yang sudah datang dari server.
    fn pump(&self) {
        for e in self.early.take() {
            self.handle(e);
        }
        loop {
            match self.x.conn.poll_for_event() {
                Ok(Some(e)) => self.handle(e),
                Ok(None) => break,
                // Servernya mati, misalnya karena pengguna keluar dari sesinya.
                Err(_) => {
                    push(Input::Quit);
                    break;
                }
            }
        }
    }

    fn handle(&self, e: Event) {
        let kind = |w: Window| self.kinds.borrow().get(&w).copied();
        let tell = |w: Window, pane: Pane| {
            if let Some(k) = kind(w) {
                k.send(w as isize, pane);
            }
        };
        match e {
            Event::MotionNotify(e) => {
                STATE.store(e.state.into(), Relaxed);
                tell(e.event, Pane::Move(e.event_x as i32, e.event_y as i32));
            }
            // Mouse yang melompat langsung ke sini hanya dikabarkan masuk, tidak bergerak.
            Event::EnterNotify(e) if e.mode != NotifyMode::GRAB && e.detail != NotifyDetail::INFERIOR => {
                STATE.store(e.state.into(), Relaxed);
                tell(e.event, Pane::Move(e.event_x as i32, e.event_y as i32));
            }
            Event::LeaveNotify(e) if e.mode != NotifyMode::GRAB && e.detail != NotifyDetail::INFERIOR => tell(e.event, Pane::Leave),
            Event::ButtonPress(e) => {
                let (x, y) = (e.event_x as i32, e.event_y as i32);
                STATE.store(u16::from(e.state) | 128 << u16::from(e.detail.min(3)), Relaxed);
                match e.detail {
                    1 => {
                        let before = self.click.replace((e.event, e.time, e.event_x, e.event_y));
                        let twice = before.0 == e.event && e.time.wrapping_sub(before.1) < 400 && (before.2 - e.event_x).abs() < 5 && (before.3 - e.event_y).abs() < 5;
                        if twice {
                            self.click.set(Default::default());
                        }
                        tell(e.event, if twice && matches!(kind(e.event), Some(Kind::Layer(_) | Kind::Sheet { .. })) { Pane::Double(x, y) } else { Pane::Down(x, y) });
                    }
                    4 => tell(e.event, Pane::Wheel(1.0)),
                    5 => tell(e.event, Pane::Wheel(-1.0)),
                    _ => {}
                }
            }
            Event::ButtonRelease(e) => {
                let (x, y) = (e.event_x as i32, e.event_y as i32);
                STATE.store(u16::from(e.state) & !(128 << u16::from(e.detail.min(3))), Relaxed);
                match e.detail {
                    1 => tell(e.event, Pane::Up(x, y)),
                    2 => tell(e.event, Pane::Middle(x, y)),
                    3 => tell(e.event, Pane::Right(x, y)),
                    _ => {}
                }
            }
            Event::KeyPress(e) => {
                let state: u16 = e.state.into();
                STATE.store(state, Relaxed);
                if let Some(id) = self.hotkey(e.detail, state) {
                    return push(Input::Hotkey(id));
                }
                let key = self.keys.borrow().key(e.detail);
                if key.0 != 0 {
                    tell(e.event, Pane::Key(generic(key).0));
                }
                let typed = self.keys.borrow_mut().typed(e.detail, state);
                for c in typed {
                    c.encode_utf16(&mut [0; 2]).iter().for_each(|u| tell(e.event, Pane::Char(*u)));
                }
            }
            Event::KeyRelease(e) => STATE.store(u16::from(e.state) & !mask_of(self.keys.borrow().key(e.detail)), Relaxed),
            Event::FocusOut(e) if matches!(e.mode, NotifyMode::NORMAL | NotifyMode::WHILE_GRABBED) && e.detail != NotifyDetail::INFERIOR && e.detail != NotifyDetail::POINTER => tell(e.event, Pane::Blur),
            Event::ConfigureNotify(e) if kind(e.window).is_some_and(Kind::framed) => tell(e.window, Pane::Paint),
            Event::Expose(e) if e.count == 0 && kind(e.window).is_some_and(Kind::framed) => tell(e.window, Pane::Paint),
            Event::MappingNotify(_) => *self.keys.borrow_mut() = Keymap::read(&self.x),
            Event::ClientMessage(e) => {
                let data = e.data.as_data32();
                if e.type_ == self.x.atom("WM_PROTOCOLS") && data[0] == self.x.atom("WM_DELETE_WINDOW") {
                    tell(e.window, Pane::Close);
                } else if e.type_ == self.x.atom("WM_PROTOCOLS") && data[0] == self.x.atom("_NET_WM_PING") {
                    let back = ClientMessageEvent { window: self.x.root, ..e };
                    let _ = self.x.conn.send_event(false, self.x.root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, back);
                } else {
                    super::drop::message(self, &e);
                }
            }
            Event::SelectionNotify(e) => super::drop::arrived(self, &e),
            Event::PropertyNotify(e) if e.window == self.x.root => self.root_changed(e.atom),
            Event::RandrScreenChangeNotify(_) | Event::RandrNotify(_) => {
                super::window::forget();
                push(Input::Display);
            }
            Event::XfixesSelectionNotify(_) => {
                self.blends.set(self.composited());
                push(Input::Look); // semuanya digambar lagi, sekaligus dipotong atau dipulihkan bentuknya
            }
            Event::XinputRawKeyPress(e) => self.raw(e.detail, true),
            Event::XinputRawKeyRelease(e) => self.raw(e.detail, false),
            _ => {}
        }
    }
    fn raw(&self, code: u32, down: bool) {
        let key = self.keys.borrow().key(code as u8);
        if key == VK_CAPITAL {
            if !down && CAPS_HEARD.load(Relaxed) {
                push(Input::Caps);
            }
        } else if RAW.load(Relaxed) && key.0 != 0 {
            push(Input::Raw(generic(key).0, down));
        }
    }
    fn root_changed(&self, what: Atom) {
        let is = |name: &str| self.x.atom(name) == what;
        if is("_NET_ACTIVE_WINDOW") {
            let now = self.x.number(self.x.root, "_NET_ACTIVE_WINDOW").unwrap_or(0);
            push(Input::Foreground(now as isize));
            push(Input::Shell(4, now as isize));
        } else if is("_NET_CLIENT_LIST") || is("_NET_CURRENT_DESKTOP") {
            push(Input::Shell(1, 0));
        } else if is("_NET_WORKAREA") {
            super::window::forget();
            push(Input::Display);
        } else if is("_XROOTPMAP_ID") {
            push(Input::Look);
        }
    }
    fn hotkey(&self, code: u8, state: u16) -> Option<i32> {
        let held = state & (keymap::SHIFT | keymap::CONTROL | keymap::ALT | keymap::SUPER);
        self.bound.borrow().iter().find(|b| b.1 == code && b.2 == held).map(|b| b.0)
    }
    /// `held` memakai angka Windows: 1 Alt, 2 Ctrl, 4 Shift, 8 tombol Windows.
    pub fn bind(&self, id: i32, held: u32, key: u16) -> bool {
        let mods = [(1, keymap::ALT), (2, keymap::CONTROL), (4, keymap::SHIFT), (8, keymap::SUPER)].iter().filter(|m| held & m.0 != 0).fold(0, |all, m| all | m.1);
        let codes = self.keys.borrow().codes(VIRTUAL_KEY(key));
        // Num Lock dan Caps Lock tidak boleh membuat pintasannya tidak dikenali.
        let locks = [0, keymap::CAPS, keymap::NUM, keymap::CAPS | keymap::NUM];
        let Some(code) = codes.first().copied() else { return false };
        let grab = |lock: u16| self.x.conn.grab_key(true, self.x.root, ModMask::from(mods | lock), code, GrabMode::ASYNC, GrabMode::ASYNC).ok().is_some_and(|c| c.check().is_ok());
        let ok = locks.iter().fold(true, |all, l| grab(*l) && all);
        if !ok {
            locks.iter().for_each(|l| drop(self.x.conn.ungrab_key(code, self.x.root, ModMask::from(mods | l))));
            return false;
        }
        self.bound.borrow_mut().push((id, code, mods));
        true
    }
    pub fn free(&self, id: i32) {
        self.bound.borrow_mut().retain(|b| {
            if b.0 == id {
                [0, keymap::CAPS, keymap::NUM, keymap::CAPS | keymap::NUM].iter().for_each(|l| drop(self.x.conn.ungrab_key(b.1, self.x.root, ModMask::from(b.2 | l))));
            }
            b.0 != id
        });
        let _ = self.x.conn.flush();
    }
    pub fn hear(&self, caps: bool, all: bool) {
        RAW.store(all, Relaxed);
        CAPS_HEARD.store(caps, Relaxed);
        let mask = if caps || all { XIEventMask::RAW_KEY_PRESS | XIEventMask::RAW_KEY_RELEASE } else { XIEventMask::from(0u32) };
        let _ = self.x.conn.xinput_xi_select_events(self.x.root, &[xinput::EventMask { deviceid: 1, mask: vec![mask] }]);
        let _ = self.x.conn.flush();
    }

    /// Kursor dari tema pengguna.
    fn cursor(&self, glyph: u16) -> Cursor {
        *self.cursors.borrow_mut().entry(glyph).or_insert_with(|| {
            let names: &[&str] = match glyph {
                60 => &["pointer", "hand2", "hand"],
                0 => &["not-allowed", "forbidden", "crossed_circle"],
                152 => &["text", "xterm"],
                108 => &["ew-resize", "sb_h_double_arrow"],
                116 => &["ns-resize", "sb_v_double_arrow"],
                34 => &["crosshair", "cross"],
                _ => &["default", "left_ptr"],
            };
            let Ok(db) = x11rb::resource_manager::new_from_default(&self.x.conn) else { return 0 };
            let Some(themed) = x11rb::cursor::Handle::new(&self.x.conn, self.x.screen, &db).ok().and_then(|c| c.reply().ok()) else { return 0 };
            names.iter().filter_map(|n| themed.load_cursor(&self.x.conn, n).ok()).find(|c| *c != 0).unwrap_or(0)
        })
    }
    /// Kursor tangan, selama menyeret berkas keluar.
    pub(super) fn hand(&self) -> Cursor {
        self.cursor(60)
    }
    /// Kejadian yang tiba di tengah pekerjaan lain, diolah di putaran berikutnya.
    pub(super) fn later(&self, e: Event) {
        self.early.borrow_mut().push(e);
    }
    pub fn set_cursor(&self, window: Window, shape: Shape) {
        let glyph = match shape {
            Shape::Arrow => 68,
            Shape::Hand => 60,
            Shape::No => 0,
            Shape::Text => 152,
            Shape::Sideways => 108,
            Shape::UpDown => 116,
        };
        let _ = self.x.conn.change_window_attributes(window, &ChangeWindowAttributesAux::new().cursor(self.cursor(glyph)));
        let _ = self.x.conn.flush();
    }
}

/// Windows hanya mengenal Shift, Ctrl, dan Alt tanpa kiri atau kanan di ketikan biasa.
fn generic(k: VIRTUAL_KEY) -> VIRTUAL_KEY {
    match k {
        VK_LSHIFT | VK_RSHIFT => VK_SHIFT,
        VK_LCONTROL | VK_RCONTROL => VK_CONTROL,
        VK_LMENU | VK_RMENU => VK_MENU,
        k => k,
    }
}
/// Penanda keadaan untuk tombol ini; nol untuk tombol biasa.
pub fn mask_of(k: VIRTUAL_KEY) -> u16 {
    match k {
        VK_SHIFT | VK_LSHIFT | VK_RSHIFT => keymap::SHIFT,
        VK_CONTROL | VK_LCONTROL | VK_RCONTROL => keymap::CONTROL,
        VK_MENU | VK_LMENU | VK_RMENU => keymap::ALT,
        VK_LWIN | VK_RWIN => keymap::SUPER,
        VK_LBUTTON => 256,
        VK_MBUTTON => 512,
        VK_RBUTTON => 1024,
        _ => 0,
    }
}

// ---------------------------------------------------------------- lingkaran utama

pub fn pump() {
    if NEWS.swap(false, Relaxed) {
        push(Input::News);
    }
    if let Some(d) = desk() {
        d.pump();
    }
}
/// Dipanggil dari thread mana pun.
pub fn wake() {
    let fd = WAKE.load(Relaxed);
    if !NEWS.swap(true, Relaxed) && fd >= 0 {
        unsafe { libc::write(fd, [1u8].as_ptr().cast(), 1) };
    }
}
/// Menunggu sampai waktunya, atau sampai ada yang datang.
pub struct Pace {
    read: i32,
}
impl Pace {
    pub fn new() -> Pace {
        let mut ends = [-1; 2];
        unsafe { libc::pipe2(ends.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) };
        WAKE.store(ends[1], Relaxed);
        Pace { read: ends[0] }
    }
    pub fn wait(&self, ms: f64) {
        if ms <= 0.0 || NEWS.load(Relaxed) {
            return;
        }
        let d = desk();
        if let Some(d) = &d {
            let _ = d.x.conn.flush();
            if !d.early.borrow().is_empty() {
                return;
            }
            // Jawaban yang dibaca sejak tadi bisa membawa kejadian yang belum diolah; server tidak akan mengabarinya lagi.
            if let Ok(Some(e)) = d.x.conn.poll_for_event() {
                d.early.borrow_mut().push(e);
                return;
            }
        }
        use std::os::fd::AsRawFd;
        let server = d.as_ref().map_or(-1, |d| d.x.conn.stream().as_raw_fd());
        let mut all = [libc::pollfd { fd: self.read, events: libc::POLLIN, revents: 0 }, libc::pollfd { fd: server, events: libc::POLLIN, revents: 0 }];
        let ms = ms.min(60_000.0);
        let time = libc::timespec { tv_sec: (ms / 1000.0) as libc::time_t, tv_nsec: ((ms % 1000.0) * 1e6) as libc::c_long };
        unsafe {
            libc::ppoll(all.as_mut_ptr(), if server >= 0 { 2 } else { 1 }, &time, std::ptr::null());
            let mut rest = [0u8; 64];
            while libc::read(self.read, rest.as_mut_ptr().cast(), rest.len()) > 0 {}
        }
    }
}

// ---------------------------------------------------------------- jendela

pub struct View {
    id: Window,
    kind: Kind,
    /// Kiri, atas, lebar, tinggi yang terakhir diminta.
    place: Cell<(i32, i32, i32, i32)>,
    pix: RefCell<Option<Pix>>,
    /// Bagian yang tidak kosong, yang menerima klik.
    solid: RefCell<Vec<Rectangle>>,
    /// Bentuk jendelanya sedang dipotong, karena tidak ada yang menggabungkannya.
    carved: Cell<bool>,
    through: Cell<bool>,
    shown: Cell<bool>,
    desk: Option<Rc<Desk>>,
}

impl View {
    /// `focus` berarti boleh mengambil fokus. Saat diuji tidak ada jendela sungguhan yang dibuat.
    pub fn new(title: &str, kind: Kind, focus: bool) -> Result<View> {
        static NEXT: AtomicI32 = AtomicI32::new(1);
        let desk = desk();
        let blank = |id| View { id, kind, place: Cell::new((0, 0, 1, 1)), pix: RefCell::default(), solid: RefCell::default(), carved: Cell::new(false), through: Cell::new(false), shown: Cell::new(false), desk: desk.clone() };
        let Some(d) = &desk else {
            return if cfg!(test) { Ok(blank(NEXT.fetch_add(1, Relaxed) as u32)) } else { Err(Error) };
        };
        let x = &d.x;
        let id = x.conn.generate_id().map_err(|_| Error)?;
        let set = CreateWindowAux::new().background_pixel(0).border_pixel(0).colormap(d.colors).event_mask(wanted());
        x.conn.create_window(32, id, x.root, 0, 0, 1, 1, 0, WindowClass::INPUT_OUTPUT, d.visual, &set).map_err(|_| Error)?;
        d.kinds.borrow_mut().insert(id, kind);
        x.set_text(id, "_NET_WM_NAME", title);
        let _ = x.conn.change_property(PropMode::REPLACE, id, AtomEnum::WM_NAME, AtomEnum::STRING, 8, title.len() as u32, title.as_bytes());
        let class = b"kcgnotch-rust\0KCG Notch Rust\0";
        let _ = x.conn.change_property(PropMode::REPLACE, id, AtomEnum::WM_CLASS, AtomEnum::STRING, 8, class.len() as u32, class);
        x.set_numbers(id, "_NET_WM_PID", AtomEnum::CARDINAL, &[std::process::id()]);
        x.set_atoms(id, "WM_PROTOCOLS", &["WM_DELETE_WINDOW", "_NET_WM_PING"]);
        let view = blank(id);
        if kind.framed() {
            x.set_atoms(id, "_NET_WM_WINDOW_TYPE", &["_NET_WM_WINDOW_TYPE_NORMAL"]);
            view.icon();
        } else {
            // Jenis dock tetap di atas dan tidak pernah diberi bingkai atau animasi oleh pengelola jendela mana pun.
            let desktop = kind == Kind::Layer(Level::Bottom);
            x.set_atoms(id, "_NET_WM_WINDOW_TYPE", &[if desktop || kind == Kind::Layer(Level::Normal) { "_NET_WM_WINDOW_TYPE_UTILITY" } else { "_NET_WM_WINDOW_TYPE_DOCK" }]);
            let order = match kind {
                Kind::Layer(Level::Bottom) => Some("_NET_WM_STATE_BELOW"),
                Kind::Layer(Level::Normal) => None,
                _ => Some("_NET_WM_STATE_ABOVE"),
            };
            let states: Vec<&str> = ["_NET_WM_STATE_SKIP_TASKBAR", "_NET_WM_STATE_SKIP_PAGER", "_NET_WM_STATE_STICKY"].into_iter().chain(order).collect();
            x.set_atoms(id, "_NET_WM_STATE", &states);
            x.set_numbers(id, "_NET_WM_DESKTOP", AtomEnum::CARDINAL, &[EVERYWHERE]);
            // Tanpa bingkai, juga di pengelola jendela yang tidak mengenal jenisnya.
            let bare = x.atom("_MOTIF_WM_HINTS");
            let _ = x11rb::wrapper::ConnectionExt::change_property32(&x.conn, PropMode::REPLACE, id, bare, bare, &[2, 0, 0, 0, 0]);
        }
        view.accept(focus || kind.framed());
        if let Kind::Sheet { cross: true } = kind {
            let _ = x.conn.change_window_attributes(id, &ChangeWindowAttributesAux::new().cursor(d.cursor(34)));
        }
        let _ = x.conn.flush();
        Ok(view)
    }
    pub fn id(&self) -> isize {
        self.id as isize
    }
    fn real(&self) -> Option<(&Desk, &Server)> {
        self.desk.as_deref().map(|d| (d, &d.x))
    }
    /// Ikon jendelanya di daftar jendela.
    fn icon(&self) {
        let Some((_, x)) = self.real() else { return };
        let Ok(p) = crate::win::images::photo(include_bytes!("../../../aset/kcgnotch.png"), (64.0, 64.0)) else { return };
        let all: Vec<u32> = [p.shown.0, p.shown.1].into_iter().chain(p.pixels.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))).collect();
        x.set_numbers(self.id, "_NET_WM_ICON", AtomEnum::CARDINAL, &all);
    }

    /// Boleh menerima fokus dari pengelola jendela.
    pub fn accept(&self, on: bool) {
        let Some((_, x)) = self.real() else { return };
        x.set_numbers(self.id, "WM_HINTS", AtomEnum::WM_HINTS, &[1, u32::from(on), 0, 0, 0, 0, 0, 0, 0]);
        x.set_numbers(self.id, "_NET_WM_USER_TIME", AtomEnum::CARDINAL, &[u32::from(on)]);
        let _ = x.conn.flush();
    }
    pub fn focus(&self) {
        let Some((_, x)) = self.real() else { return };
        x.ask(self.id, "_NET_ACTIVE_WINDOW", [2, 0, 0, 0, 0]);
        // Jendela jenis dock tidak diberi fokus oleh sebagian pengelola jendela, jadi diminta langsung.
        let _ = x.conn.set_input_focus(InputFocus::PARENT, self.id, x11rb::CURRENT_TIME);
        let _ = x.conn.flush();
    }
    pub fn is_shown(&self) -> bool {
        self.shown.get()
    }
    pub fn show(&self, on: bool) {
        self.shown.set(on);
        let Some((_, x)) = self.real() else { return };
        if on {
            self.hints();
            let _ = x.conn.map_window(self.id);
            if !self.kind.framed() {
                let order = if self.kind == Kind::Layer(Level::Bottom) { StackMode::BELOW } else { StackMode::ABOVE };
                let _ = x.conn.configure_window(self.id, &ConfigureWindowAux::new().stack_mode(order));
            }
            // Sebagian pengelola jendela baru mengikuti letak yang diminta sesudah jendelanya tampil.
            let (l, t, ..) = self.place.get();
            if !self.kind.framed() {
                let _ = x.conn.configure_window(self.id, &ConfigureWindowAux::new().x(l).y(t));
            }
        } else {
            let _ = x.conn.unmap_window(self.id);
            // Pengelola jendela membuang keadaannya saat jendelanya disembunyikan, jadi dipasang lagi untuk nanti.
            let _ = x.conn.send_event(false, x.root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, UnmapNotifyEvent { response_type: UNMAP_NOTIFY_EVENT, sequence: 0, event: x.root, window: self.id, from_configure: false });
            if !self.kind.framed() {
                let order = match self.kind {
                    Kind::Layer(Level::Bottom) => Some("_NET_WM_STATE_BELOW"),
                    Kind::Layer(Level::Normal) => None,
                    _ => Some("_NET_WM_STATE_ABOVE"),
                };
                let states: Vec<&str> = ["_NET_WM_STATE_SKIP_TASKBAR", "_NET_WM_STATE_SKIP_PAGER", "_NET_WM_STATE_STICKY"].into_iter().chain(order).collect();
                x.set_atoms(self.id, "_NET_WM_STATE", &states);
            }
        }
        let _ = x.conn.flush();
    }
    /// Letaknya disengaja; tanpa tanda ini pengelola jendela memilih tempat sendiri.
    fn hints(&self) {
        let Some((_, x)) = self.real() else { return };
        let (l, t, w, h) = self.place.get();
        // USPosition, USSize, PPosition, dan PSize; jendela berukuran tetap ditambah batas ukurannya.
        let fixed = self.kind == Kind::Plain;
        let (least, most) = match self.kind {
            Kind::Plain => ((w, h), (w, h)),
            Kind::Options => (super::window::scaled((720, 440)), (0, 0)),
            _ => ((0, 0), (0, 0)),
        };
        let flags = 0xF | if fixed { 0x30 } else if self.kind == Kind::Options { 0x10 } else { 0 };
        let all = [flags, l as u32, t as u32, w as u32, h as u32, least.0 as u32, least.1 as u32, most.0 as u32, most.1 as u32, 0, 0, 0, 0, 0, 0, 0, 0, 1];
        x.set_numbers(self.id, "WM_NORMAL_HINTS", AtomEnum::WM_SIZE_HINTS, &all);
    }
    pub fn move_to(&self, l: i32, t: i32) {
        let (.., w, h) = self.place.get();
        self.place(l, t, w, h);
    }
    /// Letak dan ukurannya di layar, dalam piksel.
    pub fn place(&self, l: i32, t: i32, w: i32, h: i32) {
        let before = self.place.replace((l, t, w.max(1), h.max(1)));
        let Some((_, x)) = self.real() else { return };
        if before != self.place.get() {
            let _ = x.conn.configure_window(self.id, &ConfigureWindowAux::new().x(l).y(t).width(w.max(1) as u32).height(h.max(1) as u32));
            let _ = x.conn.flush();
        }
    }
    /// Ukuran isinya sekarang.
    pub fn size(&self) -> (i32, i32) {
        let (.., w, h) = self.place.get();
        let now = self.real().filter(|_| self.kind.framed() && self.shown.get()).and_then(|(_, x)| x.conn.get_geometry(self.id).ok()?.reply().ok());
        now.map_or((w, h), |g| (g.width as i32, g.height as i32))
    }
    /// Letaknya di layar sekarang.
    pub fn at(&self) -> (i32, i32) {
        let (l, t, ..) = self.place.get();
        self.real().and_then(|(_, x)| x.place(self.id)).map_or((l, t), |p| (p.0, p.1))
    }
    /// Mengirim gambarnya, sekaligus memindahkan dan mengubah ukuran jendelanya. `part` daerah yang berubah, bila bukan semuanya.
    pub fn present(&self, s: &Surface, l: i32, t: i32, opacity: f32, part: Option<Rect>) {
        let before = self.place.replace((l, t, s.w, s.h));
        let Some((d, x)) = self.real() else { return };
        let same = self.pix.borrow().as_ref().is_some_and(|p| (p.w as i32, p.h as i32) == (s.w, s.h));
        let (left, top, w, h) = match part.filter(|_| same && opacity >= 1.0) {
            Some(r) => {
                let (a, b) = (r.x.floor().max(0.0) as i32, r.y.floor().max(0.0) as i32);
                (a, b, (r.right().ceil() as i32).min(s.w) - a, (r.bottom().ceil() as i32).min(s.h) - b)
            }
            None => (0, 0, s.w, s.h),
        };
        if !same {
            let (Ok(id), (w, h)) = (x.conn.generate_id(), (s.w as u16, s.h as u16)) else { return };
            let _ = x.conn.create_pixmap(32, id, d.helper, w, h);
            if let Some(old) = self.pix.replace(Some(Pix { id, w, h })) {
                let _ = x.conn.free_pixmap(old.id);
            }
        }
        let Some(pix) = self.pix.borrow().as_ref().map(|p| p.id) else { return };
        if w > 0 && h > 0 {
            self.send(x, d.gc, pix, s, (left, top, w, h), opacity);
        }
        let _ = x.conn.change_window_attributes(self.id, &ChangeWindowAttributesAux::new().background_pixmap(pix));
        if before != (l, t, s.w, s.h) && !self.kind.framed() {
            let _ = x.conn.configure_window(self.id, &ConfigureWindowAux::new().x(l).y(t).width(s.w as u32).height(s.h as u32));
        }
        // Sesudah ukurannya: GNOME memotong daerah kliknya dengan ukuran jendela yang ia ketahui saat itu, dan tidak menghitungnya lagi.
        if part.is_none() && !self.kind.framed() {
            self.cut(d, s);
        }
        let _ = x.conn.clear_area(false, self.id, left as i16, top as i16, w.max(0) as u16, h.max(0) as u16);
        let _ = x.conn.flush();
    }
    /// Gambarnya dikirim sepotong-sepotong, karena panjang satu permintaan dibatasi server.
    fn send(&self, x: &Server, gc: Gcontext, to: Pixmap, s: &Surface, (left, top, w, h): (i32, i32, i32, i32), opacity: f32) {
        let (px, stride, row) = (s.pixels(), s.w as usize * 4, w as usize * 4);
        let most = ((x.conn.maximum_request_bytes().min(1 << 22) - 64) / row).max(1);
        let mut y = 0;
        while y < h as usize {
            let n = most.min(h as usize - y);
            let from = |i: usize| (top as usize + i) * stride + left as usize * 4;
            let whole = row == stride && opacity >= 1.0;
            let data: std::borrow::Cow<[u8]> = if whole {
                px[from(y)..from(y) + n * row].into()
            } else {
                let keep = (opacity.clamp(0.0, 1.0) * 256.0) as u32;
                (y..y + n).flat_map(|i| px[from(i)..from(i) + row].iter().map(|v| if keep >= 256 { *v } else { (u32::from(*v) * keep >> 8) as u8 })).collect::<Vec<u8>>().into()
            };
            let _ = x.conn.put_image(ImageFormat::Z_PIXMAP, to, gc, w as u16, n as u16, left as i16, (top as usize + y) as i16, 0, 32, &data);
            y += n;
        }
    }
    /// Klik di bagian yang kosong diteruskan ke jendela di bawahnya.
    fn cut(&self, d: &Desk, s: &Surface) {
        let solid = spans(s.pixels(), s.w as usize, s.h as usize);
        let carve = !d.blends.get();
        if *self.solid.borrow() == solid && self.carved.get() == carve {
            return;
        }
        if !self.through.get() {
            let _ = d.x.conn.shape_rectangles(SO::SET, SK::INPUT, ClipOrdering::UNSORTED, self.id, 0, 0, &solid);
        }
        if carve {
            let _ = d.x.conn.shape_rectangles(SO::SET, SK::BOUNDING, ClipOrdering::UNSORTED, self.id, 0, 0, &solid);
        } else if self.carved.get() {
            let _ = d.x.conn.shape_mask(SO::SET, SK::BOUNDING, self.id, 0, 0, x11rb::NONE);
        }
        self.carved.set(carve);
        *self.solid.borrow_mut() = solid;
    }
    /// Klik diteruskan ke jendela di bawahnya, juga di bagian yang terlihat.
    pub fn click_through(&self, on: bool) {
        self.through.set(on);
        let Some((_, x)) = self.real() else { return };
        let solid = self.solid.borrow();
        let _ = x.conn.shape_rectangles(SO::SET, SK::INPUT, ClipOrdering::UNSORTED, self.id, 0, 0, if on { &[] } else { &solid });
        let _ = x.conn.flush();
    }
    /// Selalu di depan jendela `owner`.
    pub fn own(&self, owner: isize) {
        let Some((_, x)) = self.real() else { return };
        x.set_numbers(self.id, "WM_TRANSIENT_FOR", AtomEnum::WINDOW, &[owner as u32]);
        let _ = x.conn.flush();
    }
    /// Lapisan desktop dinaikkan ke atas jendela biasa, atau dikembalikan.
    pub fn lift(&self, up: bool) {
        let Some((_, x)) = self.real() else { return };
        let (above, below) = (x.atom("_NET_WM_STATE_ABOVE"), x.atom("_NET_WM_STATE_BELOW"));
        x.ask(self.id, "_NET_WM_STATE", [if up { 0 } else { 1 }, below, 0, 2, 0]);
        x.ask(self.id, "_NET_WM_STATE", [if up { 1 } else { 0 }, above, 0, 2, 0]);
    }
    /// Membawa jendela berbingkai ke depan, juga bila sedang diperkecil.
    pub fn front(&self) {
        if cfg!(test) {
            return;
        }
        if !self.shown.get() {
            self.show(true);
        }
        let Some((_, x)) = self.real() else { return };
        x.ask(self.id, "_NET_ACTIVE_WINDOW", [2, 0, 0, 0, 0]);
    }
    /// Warna baris judul mengikuti terang gelapnya isi.
    pub fn dress(&self, dark: bool) {
        let Some((_, x)) = self.real() else { return };
        x.set_text(self.id, "_GTK_THEME_VARIANT", if dark { "dark" } else { "light" });
        let _ = x.conn.flush();
    }
}

impl Drop for View {
    fn drop(&mut self) {
        let Some((d, x)) = self.real() else { return };
        d.kinds.borrow_mut().remove(&self.id);
        if let Some(p) = self.pix.borrow_mut().take() {
            let _ = x.conn.free_pixmap(p.id);
        }
        let _ = x.conn.destroy_window(self.id);
        let _ = x.conn.flush();
    }
}

/// Bagian gambar yang tidak kosong, sebagai kotak-kotak; baris yang sama persis digabung.
fn spans(px: &[u8], w: usize, h: usize) -> Vec<Rectangle> {
    let mut all: Vec<Rectangle> = vec![];
    let mut open: Vec<(usize, usize)> = vec![];
    let mut from = 0;
    let mut close = |open: &[(usize, usize)], from: usize, to: usize| all.extend(open.iter().map(|(a, b)| Rectangle { x: *a as i16, y: from as i16, width: (b - a) as u16, height: (to - from) as u16 }));
    for y in 0..h {
        let row = &px[y * w * 4..(y + 1) * w * 4];
        let (mut now, mut start) = (vec![], None);
        for x in 0..w {
            match (row[x * 4 + 3] > 2, start) {
                (true, None) => start = Some(x),
                (false, Some(a)) => {
                    now.push((a, x));
                    start = None;
                }
                _ => {}
            }
        }
        now.extend(start.map(|a| (a, w)));
        // Bayangan yang berlubang-lubang cukup diwakili rentang terluarnya.
        if now.len() > 8 {
            now = vec![(now[0].0, now[now.len() - 1].1)];
        }
        if now != open {
            close(&open, from, y);
            (open, from) = (now, y);
        }
    }
    close(&open, from, h);
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bagian_yang_menerima_klik() {
        // Kotak 2 x 2 di tengah bidang 4 x 4.
        let mut px = vec![0u8; 64];
        for (x, y) in [(1, 1), (2, 1), (1, 2), (2, 2)] {
            px[(y * 4 + x) * 4 + 3] = 255;
        }
        assert_eq!(spans(&px, 4, 4), [Rectangle { x: 1, y: 1, width: 2, height: 2 }]);
        px[3] = 255;
        assert_eq!(spans(&px, 4, 4).len(), 2);
        assert!(spans(&[0; 64], 4, 4).is_empty());
    }

    #[test]
    fn jendela_tiruan_saat_diuji() {
        let (a, b) = (View::new("a", Kind::Notch, false).unwrap(), View::new("b", Kind::Plain, true).unwrap());
        assert!(a.id() != b.id());
        b.place(5, 6, 300, 200);
        assert_eq!((b.size(), b.at()), ((300, 200), (5, 6)));
    }
}
