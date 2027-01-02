//! Jendela KCG Notch di macOS, dan kejadian yang diterimanya. Semuanya milik thread utama, kecuali `wake`.
use super::{
    bits,
    drop::Receiver,
    keymap,
    sys::{self, ns},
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
use block2::RcBlock;
use dispatch2::{DispatchObject, DispatchQueue, DispatchRetained, DispatchSource, _dispatch_source_type_signal};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyObject, NSObjectProtocol, ProtocolObject, Sel},
    sel,
};
use objc2_app_kit::*;
use objc2_core_foundation::{CFData, CFRetained};
use objc2_core_graphics::{CGEventFlags, CGImage, kCGDesktopIconWindowLevel};
use objc2_foundation::*;
use objc2_quartz_core::{CALayer, CATransaction};
use std::{
    borrow::Cow,
    cell::{Cell, OnceCell, RefCell},
    ffi::c_void,
    ptr::NonNull,
    rc::Rc,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering::Relaxed},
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
    /// Yang selapis diurutkan menurut yang terakhir ditampilkan, jadi menu yang dibuka dari pratinjau tetap di atasnya.
    fn level(self) -> NSWindowLevel {
        match self {
            // Di atas bar menu, Dock, dan ikon statusnya.
            Kind::Notch | Kind::Layer(Level::Top) | Kind::Sheet { cross: false } => NSMainMenuWindowLevel + 3,
            // Layar yang dibekukan menutupi semuanya, juga menu aplikasi lain yang sedang terbuka.
            Kind::Sheet { cross: true } => NSScreenSaverWindowLevel,
            // Di atas ikon desktop, di bawah semua jendela biasa.
            Kind::Layer(Level::Bottom) => kCGDesktopIconWindowLevel as NSWindowLevel + 1,
            Kind::Layer(Level::Normal) | Kind::Plain | Kind::Options => NSNormalWindowLevel,
        }
    }
}

// ---------------------------------------------------------------- satuan

/// Skala layar dengan titik paling rapat; satu untuk semua layar, supaya letak di layar mana pun dihitung dengan cara yang sama.
static SCALE: AtomicU64 = AtomicU64::new(0x3FF0_0000_0000_0000);
/// Tinggi layar utama dalam titik. AppKit menghitung ke atas dari sudut kiri bawahnya.
static TALL: AtomicU64 = AtomicU64::new(0);

pub fn scale() -> f64 {
    f64::from_bits(SCALE.load(Relaxed))
}
pub fn tall() -> f64 {
    f64::from_bits(TALL.load(Relaxed))
}
pub fn measure(scale: f64, tall: f64) {
    SCALE.store(scale.to_bits(), Relaxed);
    TALL.store(tall.to_bits(), Relaxed);
}
/// Bingkai jendela dalam titik AppKit untuk letak dalam piksel ini, dan geseran isinya dari sudut kiri atas bingkai itu.
/// Bingkainya dibulatkan keluar ke titik utuh, karena AppKit membulatkannya sendiri dan gambarnya akan ikut bergeser.
fn outer((l, t, w, h): (i32, i32, i32, i32), k: f64, tall: f64) -> (NSRect, (f64, f64)) {
    let at = |v: i32| f64::from(v) / k;
    let (left, top, right, bottom) = (at(l).floor(), at(t).floor(), at(l + w).ceil(), at(t + h).ceil());
    (NSRect::new(NSPoint::new(left, tall - bottom), NSSize::new(right - left, bottom - top)), (at(l) - left, at(t) - top))
}
/// Kebalikannya: letak dan ukuran dalam piksel untuk kotak AppKit ini.
pub fn inner(r: NSRect, k: f64, tall: f64) -> (i32, i32, i32, i32) {
    let px = |v: f64| (v * k).round() as i32;
    (px(r.origin.x), px(tall - r.origin.y - r.size.height), px(r.size.width), px(r.size.height))
}

// ---------------------------------------------------------------- keadaan bersama

/// Tombol pengubah menurut kejadian terakhir.
static STATE: AtomicU64 = AtomicU64::new(0);
static NEWS: AtomicBool = AtomicBool::new(false);
/// Nomor jendela milik KCG Notch, untuk dibaca dari thread mana pun.
static OWN: Mutex<Vec<isize>> = Mutex::new(vec![]);
/// Aplikasi lain yang terakhir aktif, menurut nomor prosesnya.
static BEFORE: AtomicI32 = AtomicI32::new(0);
static CAPS_HEARD: AtomicBool = AtomicBool::new(false);
static CAPS: AtomicBool = AtomicBool::new(false);

thread_local! {
    static DESK: RefCell<Option<Rc<Desk>>> = const { RefCell::new(None) };
    static OPENED: Cell<bool> = const { Cell::new(false) };
    /// Sedang menunggu kejadian berikutnya.
    static WAITING: Cell<bool> = const { Cell::new(false) };
    /// Kejadian terakhir sebuah tombol yang belum sempat diolah aplikasinya.
    static TYPED: Cell<bool> = const { Cell::new(false) };
    /// Sebuah jendela kehilangan fokus, dan belum ada jendela sendiri yang menggantikannya.
    static LEFT: Cell<bool> = const { Cell::new(false) };
}
fn typing(e: &NSEvent) -> bool {
    matches!(e.r#type(), NSEventType::KeyDown | NSEventType::LeftMouseDown)
}

pub fn flags() -> CGEventFlags {
    CGEventFlags(STATE.load(Relaxed))
}
pub fn is_own(window: isize) -> bool {
    OWN.lock().is_ok_and(|o| o.contains(&window))
}
pub fn before() -> i32 {
    BEFORE.load(Relaxed)
}
/// Mencatat masukan. Yang datang selagi lingkaran utamanya menunggu, di luar antrean kejadian, harus membangunkannya sendiri.
pub fn hear(i: Input) {
    push(i);
    stir();
}
fn stir() {
    if WAITING.get() {
        nudge();
    }
}
/// Mengirim kejadian kosong, supaya yang sedang menunggu kejadian berhenti menunggu.
fn nudge() {
    let Some(d) = DESK.with_borrow(Clone::clone) else { return };
    autoreleasepool(|_| {
        let blank = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(NSEventType::ApplicationDefined, NSPoint::new(0.0, 0.0), NSEventModifierFlags::empty(), 0.0, 0, None, 0, 0, 0);
        if let Some(e) = blank {
            d.app.postEvent_atStart(&e, true);
        }
    });
}

/// Keadaan AppKit milik thread utama.
pub struct Desk {
    pub app: Retained<NSApplication>,
    pub mtm: MainThreadMarker,
    views: RefCell<Vec<(isize, Kind, Retained<NSWindow>, Retained<Canvas>)>>,
    /// Penerima klik di ikon bar menu dan perintah dari sistemnya.
    pub ear: Retained<Ear>,
    /// Pemberitahuan yang didengarkan, dan tanda supaya programnya tidak ditidurkan sistemnya.
    _kept: Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
    _ended: DispatchRetained<DispatchSource>,
    /// Pemantau Caps Lock di aplikasi lain.
    caps: RefCell<Option<Retained<AnyObject>>>,
    /// Jendela kosong untuk melepas fokus; lihat `let_go`.
    empty: OnceCell<Retained<Panel>>,
}

/// None saat diuji, dan di thread selain thread utama.
pub fn desk() -> Option<Rc<Desk>> {
    if let Some(d) = DESK.with_borrow(Clone::clone) {
        return Some(d);
    }
    let mtm = sys::main()?;
    if OPENED.replace(true) {
        return None;
    }
    let made = Rc::new(autoreleasepool(|_| Desk::open(mtm)));
    DESK.set(Some(made.clone()));
    Some(made)
}

impl Desk {
    fn open(mtm: MainThreadMarker) -> Desk {
        let app = NSApplication::sharedApplication(mtm);
        // Menahan sebuah huruf mengulanginya, seperti di Windows, bukan menampilkan pilihan aksennya.
        let off = NSNumber::new_bool(false);
        let off: &AnyObject = &off;
        unsafe { NSUserDefaults::standardUserDefaults().registerDefaults(&NSDictionary::from_slices(&[&*ns("ApplePressAndHoldEnabled")], &[off])) };
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        app.setMainMenu(Some(&editing(mtm)));
        let ear = Ear::new(mtm);
        app.setDelegate(Some(ProtocolObject::from_ref(&*ear)));
        app.finishLaunching();
        // Dipasang sesudah AppKit memasang miliknya, yang langsung menghentikan program tanpa sempat menyimpan apa-apa.
        let orders = NSAppleEventManager::sharedAppleEventManager();
        let _: () = unsafe { msg_send![&*orders, setEventHandler: &*ear, andSelector: sel!(quit:reply:), forEventClass: u32::from_be_bytes(*b"aevt"), andEventID: u32::from_be_bytes(*b"quit")] };
        cursor_anywhere();
        // Pengingat dan alarm harus tepat waktu walau notch-nya sedang tersembunyi; komputernya sendiri tetap boleh tidur.
        let awake = NSProcessInfo::processInfo().beginActivityWithOptions_reason(NSActivityOptions::UserInitiatedAllowingIdleSystemSleep, &ns("Pengingat dan alarm"));
        let kept = std::iter::once(awake).chain(watch()).collect();
        if let Some(front) = NSWorkspace::sharedWorkspace().frontmostApplication() {
            remember(&front);
        }
        Desk { app, mtm, views: RefCell::default(), ear, _kept: kept, _ended: at_end(), caps: RefCell::default(), empty: OnceCell::new() }
    }

    /// Kejadian berikutnya; menunggu paling lama sampai `until`.
    fn next(&self, until: &NSDate) -> Option<Retained<NSEvent>> {
        self.app.nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::Any, Some(until), unsafe { NSDefaultRunLoopMode }, true)
    }
    /// Menunggu satu kejadian paling lama sekian milidetik, lalu mengolahnya.
    pub fn turn(&self, ms: f64) {
        let passing = self.views.borrow().iter().any(|v| v.3.ivars().passing.get());
        let ms = if passing { ms.min(40.0) } else { ms };
        autoreleasepool(|_| {
            let until = NSDate::dateWithTimeIntervalSinceNow(ms / 1000.0);
            WAITING.set(true);
            let e = self.next(&until);
            WAITING.set(false);
            if let Some(e) = e {
                self.app.sendEvent(&e);
                TYPED.set(typing(&e));
            }
        });
    }
    fn pump(&self) {
        // Yang sudah datang sesudah sebuah tombol menunggu sampai tombolnya diolah, supaya `held` masih berarti keadaan saat
        // ia ditekan. Tanpa itu, Command yang cepat dilepas membuat Cmd+C terbaca sebagai huruf C.
        while !TYPED.take() && autoreleasepool(|_| {
            let Some(e) = self.next(&NSDate::distantPast()) else { return false };
            self.app.sendEvent(&e);
            !typing(&e)
        }) {}
        // Pemantaunya tidak dikabari selama jendela sendiri yang dipakai, dan di sebagian versi tanpa izin Aksesibilitas.
        if CAPS_HEARD.load(Relaxed) {
            caps_seen(super::window::caps_on());
        }
        self.views.borrow().iter().filter(|v| v.3.ivars().passing.get()).for_each(|v| v.3.follow());
        // Dikabarkan belakangan, supaya perpindahan antar jendela sendiri tidak terlihat seperti singgah di aplikasi lain.
        if LEFT.take() {
            push(Input::Foreground(super::window::foreground().0));
        }
    }

    pub fn window(&self, id: isize) -> Option<Retained<NSWindow>> {
        self.views.borrow().iter().find(|v| v.0 == id).map(|v| v.2.clone())
    }
    pub fn canvas(&self, id: isize) -> Option<Retained<Canvas>> {
        self.views.borrow().iter().find(|v| v.0 == id).map(|v| v.3.clone())
    }
    /// Jendela yang menurut AppKit sedang ditunjuk, di bagiannya yang terlihat.
    pub fn pointed(&self) -> Option<isize> {
        self.views.borrow().iter().find(|v| v.3.ivars().inside.get() && v.3.under()).map(|v| v.0)
    }
    /// Jendela ini, bila berbingkai.
    pub fn framed(&self, id: isize) -> Option<Retained<NSWindow>> {
        self.views.borrow().iter().find(|v| v.0 == id && v.1.framed()).map(|v| v.2.clone())
    }
    /// Tanpa jendela berbingkai tidak ada gunanya tetap menjadi aplikasi yang aktif, dan ketikan pengguna akan hilang.
    pub fn rest(&self) {
        if self.app.isActive() && !self.views.borrow().iter().any(|v| v.1.framed() && v.2.isVisible()) {
            super::window::activate_app(self, before());
        }
    }
    /// Jendela sendiri yang menerima ketikan, juga selagi aplikasi lain yang aktif.
    pub fn key(&self) -> Option<isize> {
        self.views.borrow().iter().find(|v| v.2.isKeyWindow()).map(|v| v.0)
    }

    /// Mengembalikan papan ketik ke aplikasi yang aktif. Jendela yang tetap tampil tidak bisa melepas fokusnya sendiri, jadi
    /// fokusnya dipindah dulu ke jendela kosong yang langsung disembunyikan lagi.
    pub fn let_go(&self) {
        let p = self.empty.get_or_init(|| Panel::new(self.mtm, true));
        p.makeKeyAndOrderFront(None);
        p.orderOut(None);
    }
    pub fn activate(&self) {
        if objc2::available!(macos = 14.0) {
            self.app.activate();
        }
        // Di versi baru pun masih satu-satunya yang berhasil bila permintaan pertamanya ditunda sistemnya.
        #[allow(deprecated)]
        self.app.activateIgnoringOtherApps(true);
    }

    /// Mendengar Caps Lock di aplikasi lain, atau berhenti.
    pub fn hear_caps(&self, on: bool) {
        CAPS_HEARD.store(on, Relaxed);
        if on == self.caps.borrow().is_some() {
            return;
        }
        if let Some(m) = self.caps.take() {
            unsafe { NSEvent::removeMonitor(&m) };
        }
        if on {
            CAPS.store(super::window::caps_on(), Relaxed);
            let heard = RcBlock::new(|e: NonNull<NSEvent>| caps_seen(unsafe { e.as_ref() }.modifierFlags().contains(NSEventModifierFlags::CapsLock)));
            *self.caps.borrow_mut() = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(NSEventMask::FlagsChanged, &heard);
        }
    }
}
/// Bar menunya tidak pernah terlihat, tetapi tanpa isi ini Cmd+C dan Cmd+V tidak bekerja di dialog berkas.
fn editing(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let (bar, edit, holder) = (NSMenu::new(mtm), NSMenu::new(mtm), NSMenuItem::new(mtm));
    for (title, action, key) in [("Undo", sel!(undo:), "z"), ("Cut", sel!(cut:), "x"), ("Copy", sel!(copy:), "c"), ("Paste", sel!(paste:), "v"), ("Select All", sel!(selectAll:), "a")] {
        unsafe { edit.addItemWithTitle_action_keyEquivalent(&ns(title), Some(action), &ns(key)) };
    }
    holder.setSubmenu(Some(&edit));
    bar.addItem(&holder);
    bar
}
fn caps_seen(on: bool) {
    if CAPS.swap(on, Relaxed) != on && CAPS_HEARD.load(Relaxed) {
        hear(Input::Caps);
    }
}
fn remember(app: &NSRunningApplication) {
    let pid = app.processIdentifier();
    if pid > 0 && pid != std::process::id() as i32 {
        BEFORE.store(pid, Relaxed);
    }
}

/// Mendengar perubahan layar, tema, dan aplikasi yang aktif.
fn watch() -> Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>> {
    let on = |center: &NSNotificationCenter, name: &NSNotificationName, heard: fn()| {
        let block = RcBlock::new(move |_: NonNull<NSNotification>| heard());
        unsafe { center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block) }
    };
    let front = || {
        if let Some(app) = NSWorkspace::sharedWorkspace().frontmostApplication() {
            remember(&app);
        }
        super::window::forget_windows();
        hear(Input::Foreground(super::window::foreground().0));
    };
    let screens = || {
        super::window::forget();
        hear(Input::Display);
    };
    let look = || hear(Input::Look);
    let (space, own, all) = (NSWorkspace::sharedWorkspace().notificationCenter(), NSNotificationCenter::defaultCenter(), NSDistributedNotificationCenter::defaultCenter());
    unsafe {
        vec![
            on(&space, NSWorkspaceDidActivateApplicationNotification, front),
            // Aplikasi satu layar penuh punya ruangnya sendiri.
            on(&space, NSWorkspaceActiveSpaceDidChangeNotification, front),
            on(&space, NSWorkspaceScreensDidWakeNotification, screens),
            on(&space, NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification, look),
            on(&own, NSApplicationDidChangeScreenParametersNotification, screens),
            on(&own, NSSystemColorsDidChangeNotification, look),
            on(&all, &ns("AppleInterfaceThemeChangedNotification"), look),
        ]
    }
}
/// Yang dijalankan otomatis saat masuk dihentikan dengan SIGTERM saat sesinya berakhir; pekerjaannya disimpan dulu.
fn at_end() -> DispatchRetained<DispatchSource> {
    extern "C" fn nothing(_: i32) {}
    extern "C" fn ended(_: *mut c_void) {
        hear(Input::Quit);
    }
    unsafe {
        // Tanpa penerima, sinyalnya langsung menghentikan programnya. Diabaikan saja juga bukan jawaban, karena itu diwarisi program lain yang dijalankan dari sini.
        libc::signal(libc::SIGTERM, nothing as *const () as libc::sighandler_t);
        let s = DispatchSource::new((&raw const _dispatch_source_type_signal).cast_mut(), libc::SIGTERM as usize, 0, Some(DispatchQueue::main()));
        s.set_event_handler_f(ended);
        s.activate();
        s
    }
}
/// Biasanya hanya aplikasi yang aktif yang boleh mengganti bentuk kursor, sedangkan notch hampir tidak pernah aktif.
/// Tidak ada cara resminya; di versi yang tidak mengenalnya kursornya tetap panah.
fn cursor_anywhere() {
    use objc2_core_foundation::{CFString, CFType, kCFBooleanTrue};
    let (main, set) = (sys::hidden(c"CGSMainConnectionID"), sys::hidden(c"CGSSetConnectionProperty"));
    if let (false, false, Some(yes)) = (main.is_null(), set.is_null(), unsafe { kCFBooleanTrue }) {
        unsafe {
            let main: extern "C" fn() -> i32 = std::mem::transmute(main);
            let set: extern "C" fn(i32, i32, &CFString, &CFType) -> i32 = std::mem::transmute(set);
            set(main(), main(), &CFString::from_static_str("SetsCursorInBackground"), yes);
        }
    }
}

// ---------------------------------------------------------------- lingkaran utama

/// Menerima semua yang sudah datang dari sistemnya.
pub fn pump() {
    let Some(d) = desk() else { return };
    super::clip::check();
    if NEWS.swap(false, Relaxed) {
        push(Input::News);
    }
    d.pump();
}
/// Dipanggil dari thread mana pun.
pub fn wake() {
    if NEWS.swap(true, Relaxed) || cfg!(test) {
        return;
    }
    if sys::main().is_some() { stir() } else { DispatchQueue::main().exec_async(nudge) }
}
/// Menunggu sampai waktunya, atau sampai ada yang datang.
pub struct Pace;
impl Pace {
    pub fn new() -> Pace {
        Pace
    }
    pub fn wait(&self, ms: f64) {
        if ms <= 0.0 || NEWS.load(Relaxed) {
            return;
        }
        match desk() {
            Some(d) => d.turn(ms.min(60_000.0)),
            None => std::thread::sleep(std::time::Duration::from_secs_f64(ms.min(20.0) / 1000.0)),
        }
    }
}

// ---------------------------------------------------------------- perintah dari sistemnya

define_class!(
    // NSObject tidak punya syarat untuk turunannya.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "HanzDeckEar"]
    pub struct Ear;

    impl Ear {
        /// Permintaan untuk berhenti, misalnya saat pengguna keluar dari sesinya.
        #[unsafe(method(quit:reply:))]
        fn quit(&self, _event: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
            hear(Input::Quit);
        }
        #[unsafe(method(clicked:))]
        fn clicked(&self, _sender: Option<&AnyObject>) {
            super::shell::clicked(self.mtm());
        }
    }

    unsafe impl NSObjectProtocol for Ear {}

    unsafe impl NSApplicationDelegate for Ear {
        /// Dibuka lagi dari Finder selagi sudah berjalan.
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn reopened(&self, _app: &NSApplication, _visible: bool) -> bool {
            hear(Input::Show);
            false
        }
        #[unsafe(method(applicationSupportsSecureRestorableState:))]
        fn secure(&self, _app: &NSApplication) -> bool {
            true
        }
    }
);
impl Ear {
    fn new(mtm: MainThreadMarker) -> Retained<Ear> {
        let this = Ear::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

// ---------------------------------------------------------------- jendela tanpa bingkai

define_class!(
    // Turunan NSPanel tidak perlu mengganti apa pun.
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[name = "HanzDeckPanel"]
    #[ivars = Cell<bool>]
    pub struct Panel;

    impl Panel {
        // Jendela tanpa bingkai biasanya tidak pernah bisa menerima ketikan.
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_type(&self) -> bool {
            self.ivars().get()
        }
        #[unsafe(method(canBecomeMainWindow))]
        fn can_lead(&self) -> bool {
            false
        }
        /// Letaknya selalu sesuai permintaan, juga di atas bar menu.
        #[unsafe(method(constrainFrameRect:toScreen:))]
        fn constrained(&self, frame: NSRect, _screen: Option<&NSScreen>) -> NSRect {
            frame
        }
    }

    unsafe impl NSObjectProtocol for Panel {}
);
impl Panel {
    /// Tembus pandang, tanpa bayangan, ikut ke semua ruang, dan tidak mengaktifkan aplikasinya saat diklik.
    fn new(mtm: MainThreadMarker, types: bool) -> Retained<Panel> {
        let this = Panel::alloc(mtm).set_ivars(Cell::new(types));
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1.0, 1.0));
        let p: Retained<Panel> = unsafe { msg_send![super(this), initWithContentRect: frame, styleMask: NSWindowStyleMask::NonactivatingPanel, backing: NSBackingStoreType::Buffered, defer: false] };
        p.setOpaque(false);
        p.setBackgroundColor(Some(&NSColor::clearColor()));
        p.setHasShadow(false);
        p.setMovable(false);
        // Bawaan NSPanel ikut hilang begitu aplikasinya tidak aktif atau pengguna memilih "Sembunyikan Lainnya".
        p.setHidesOnDeactivate(false);
        p.setCanHide(false);
        p.setBecomesKeyOnlyIfNeeded(false);
        p.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Stationary | NSWindowCollectionBehavior::IgnoresCycle | NSWindowCollectionBehavior::FullScreenAuxiliary);
        p.setLevel(Kind::Notch.level());
        settle(&p);
        p
    }
}
/// Yang sama untuk semua jendela.
fn settle(w: &NSWindow) {
    // Pemiliknya nilai di Rust; tanpa ini `close` melepasnya sekali lagi.
    unsafe { w.setReleasedWhenClosed(false) };
    w.setAnimationBehavior(NSWindowAnimationBehavior::None);
    w.setTabbingMode(NSWindowTabbingMode::Disallowed);
    w.setRestorable(false);
}

// ---------------------------------------------------------------- isi jendela

/// Sepotong gambar jendela.
struct Tile {
    layer: Retained<CALayer>,
    /// Kiri, atas, lebar, tinggi di gambarnya.
    at: (i32, i32, i32, i32),
    /// Piksel yang sedang tampil, untuk mengetahui bagian yang kosong.
    px: Option<CFRetained<CFData>>,
}

pub struct Face {
    kind: Kind,
    id: Cell<isize>,
    /// Lapisan yang memuat semua potongannya.
    sheet: Retained<CALayer>,
    tiles: RefCell<Vec<Tile>>,
    /// Ukuran gambarnya, dan geserannya dari sudut kiri atas jendela dalam titik.
    size: Cell<(i32, i32)>,
    shift: Cell<(f64, f64)>,
    shape: Cell<Shape>,
    /// Mouse sedang di atas bagian yang terlihat, atau di atas bagian yang kosong.
    inside: Cell<bool>,
    outside: Cell<bool>,
    /// Jendelanya sementara tembus klik karena yang ditunjuk bagiannya yang kosong; lihat `pass`.
    passing: Cell<bool>,
    /// Tombol kiri ditekan di sini, dan tekanannya sebenarnya klik kanan karena Control ditahan.
    held: Cell<bool>,
    right: Cell<bool>,
    /// Kejadian tekan atau geser terakhir, yang memulai seretan.
    last: RefCell<Option<Retained<NSEvent>>>,
    dragging: Cell<bool>,
    spot: Cell<(i32, i32)>,
    /// Huruf yang dihasilkan tombol yang sedang diolah; None di luar itu.
    typed: RefCell<Option<Vec<u16>>>,
    /// Huruf yang masih disusun, misalnya tanda baca mati atau tulisan Jepang.
    marked: RefCell<Vec<u16>>,
    drop: RefCell<Option<Receiver>>,
}

define_class!(
    // Turunan NSView tidak perlu mengganti apa pun, dan pembuatnya hanya `initWithFrame:`.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "HanzDeckCanvas"]
    #[ivars = Face]
    pub struct Canvas;

    impl Canvas {
        // Lapisannya diisi sendiri; AppKit tidak menggambar apa pun di sini.
        #[unsafe(method(wantsUpdateLayer))]
        fn wants_update(&self) -> bool {
            true
        }
        #[unsafe(method(updateLayer))]
        fn update(&self) {}
        #[unsafe(method(acceptsFirstResponder))]
        fn can_type(&self) -> bool {
            true
        }
        /// Klik pertama di jendela yang tidak aktif langsung berarti, seperti di Windows.
        #[unsafe(method(acceptsFirstMouse:))]
        fn first_click(&self, _e: Option<&NSEvent>) -> bool {
            true
        }
        #[unsafe(method(mouseDownCanMoveWindow))]
        fn grabs(&self) -> bool {
            false
        }
        #[unsafe(method(viewDidChangeEffectiveAppearance))]
        fn restyled(&self) {
            if self.ivars().kind == Kind::Notch {
                hear(Input::Look);
            }
        }

        #[unsafe(method(mouseEntered:))]
        fn entered(&self, e: &NSEvent) {
            self.moved(e);
        }
        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, e: &NSEvent) {
            self.moved(e);
        }
        #[unsafe(method(mouseExited:))]
        fn exited(&self, _e: &NSEvent) {
            self.ivars().outside.set(false);
            if !self.ivars().held.get() {
                self.left();
            }
        }
        #[unsafe(method(mouseDown:))]
        fn down(&self, e: &NSEvent) {
            self.press(e);
        }
        #[unsafe(method(mouseDragged:))]
        fn dragged(&self, e: &NSEvent) {
            note(e);
            if self.ivars().held.get() {
                *self.ivars().last.borrow_mut() = Some(e.retain());
                let (x, y) = self.spot(e);
                self.tell(Pane::Move(x, y));
            }
        }
        #[unsafe(method(mouseUp:))]
        fn up(&self, e: &NSEvent) {
            self.release(e);
        }
        #[unsafe(method(rightMouseDown:))]
        fn right_down(&self, e: &NSEvent) {
            note(e);
        }
        #[unsafe(method(rightMouseUp:))]
        fn right_up(&self, e: &NSEvent) {
            note(e);
            let (x, y) = self.spot(e);
            if self.solid(x, y) {
                self.tell(Pane::Right(x, y));
            }
        }
        #[unsafe(method(otherMouseDown:))]
        fn other_down(&self, e: &NSEvent) {
            note(e);
        }
        #[unsafe(method(otherMouseUp:))]
        fn other_up(&self, e: &NSEvent) {
            note(e);
            let (x, y) = self.spot(e);
            if e.buttonNumber() == 2 && self.solid(x, y) {
                self.tell(Pane::Middle(x, y));
            }
        }
        #[unsafe(method(scrollWheel:))]
        fn scrolled(&self, e: &NSEvent) {
            note(e);
            // Dengan Shift, macOS sendiri yang mengubah putaran roda menjadi gerakan menyamping.
            let side = e.scrollingDeltaY() == 0.0 && e.modifierFlags().contains(NSEventModifierFlags::Shift);
            let by = steps(if side { e.scrollingDeltaX() } else { e.scrollingDeltaY() }, e.hasPreciseScrollingDeltas());
            if by != 0.0 {
                self.tell(Pane::Wheel(by));
            }
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, e: &NSEvent) {
            self.typed(e);
        }
        #[unsafe(method(keyUp:))]
        fn key_up(&self, e: &NSEvent) {
            note(e);
        }
        /// Tanpa bar menu, pintasan dengan Command tidak ada yang mengolah dan macOS membunyikan bip; di sini ia tombol biasa.
        #[unsafe(method(performKeyEquivalent:))]
        fn equivalent(&self, e: &NSEvent) -> bool {
            let mine = e.r#type() == NSEventType::KeyDown && e.modifierFlags().contains(NSEventModifierFlags::Command) && self.window().is_some_and(|w| w.isKeyWindow());
            if mine {
                self.typed(e);
            }
            mine
        }
        #[unsafe(method(flagsChanged:))]
        fn flags_changed(&self, e: &NSEvent) {
            note(e);
            if let Some((key, _)) = keymap::modifier(e.keyCode()).filter(|m| flags().contains(m.1)) {
                self.tell(Pane::Key(key.0));
            }
        }

        #[unsafe(method(resetCursorRects))]
        fn cursor_rects(&self) {
            self.addCursorRect_cursor(self.bounds(), &self.cursor());
        }
        #[unsafe(method(cursorUpdate:))]
        fn cursor_update(&self, _e: &NSEvent) {
            self.cursor().set();
        }
    }

    unsafe impl NSObjectProtocol for Canvas {}

    unsafe impl NSTextInputClient for Canvas {
        #[unsafe(method(insertText:replacementRange:))]
        fn insert(&self, text: &AnyObject, _over: NSRange) {
            self.ivars().marked.borrow_mut().clear();
            self.write(units(text));
        }
        // Panah, Enter, dan lainnya sudah dikirim sebagai tombol.
        #[unsafe(method(doCommandBySelector:))]
        fn command(&self, _what: Sel) {}
        #[unsafe(method(setMarkedText:selectedRange:replacementRange:))]
        fn mark(&self, text: &AnyObject, _chosen: NSRange, _over: NSRange) {
            *self.ivars().marked.borrow_mut() = units(text);
        }
        #[unsafe(method(unmarkText))]
        fn unmark(&self) {
            let text = self.ivars().marked.take();
            self.write(text);
        }
        #[unsafe(method(selectedRange))]
        fn chosen(&self) -> NSRange {
            NSRange::new(self.ivars().marked.borrow().len(), 0)
        }
        #[unsafe(method(markedRange))]
        fn marked_range(&self) -> NSRange {
            match self.ivars().marked.borrow().len() {
                0 => NSRange::new(NSNotFound as usize, 0),
                n => NSRange::new(0, n),
            }
        }
        #[unsafe(method(hasMarkedText))]
        fn has_marked(&self) -> bool {
            !self.ivars().marked.borrow().is_empty()
        }
        #[unsafe(method_id(attributedSubstringForProposedRange:actualRange:))]
        fn piece(&self, _range: NSRange, _actual: NSRangePointer) -> Option<Retained<NSAttributedString>> {
            None
        }
        #[unsafe(method_id(validAttributesForMarkedText))]
        fn attributes(&self) -> Retained<NSArray<NSAttributedStringKey>> {
            NSArray::new()
        }
        /// Jendela pilihan IME muncul di dekat kolom yang terakhir diklik.
        #[unsafe(method(firstRectForCharacterRange:actualRange:))]
        fn caret(&self, _range: NSRange, _actual: NSRangePointer) -> NSRect {
            let (k, (x, y)) = (scale(), self.ivars().spot.get());
            let at = NSPoint::new(f64::from(x) / k, self.bounds().size.height - f64::from(y) / k - 12.0);
            let here = NSRect::new(at, NSSize::new(1.0, 20.0));
            self.window().map_or(here, |w| w.convertRectToScreen(here))
        }
        #[unsafe(method(characterIndexForPoint:))]
        fn index(&self, _at: NSPoint) -> NSUInteger {
            0
        }
    }

    unsafe impl NSWindowDelegate for Canvas {
        /// Yang menutupnya aplikasinya sendiri, sesudah menyimpan yang perlu disimpan.
        #[unsafe(method(windowShouldClose:))]
        fn closing(&self, _w: &NSWindow) -> bool {
            self.tell(Pane::Close);
            false
        }
        #[unsafe(method(windowDidBecomeKey:))]
        fn became_key(&self, _n: &NSNotification) {
            STATE.store(NSEvent::modifierFlags_class().0 as u64, Relaxed);
            LEFT.set(false);
            hear(Input::Foreground(self.ivars().id.get()));
        }
        #[unsafe(method(windowDidResignKey:))]
        fn resigned_key(&self, _n: &NSNotification) {
            STATE.store(0, Relaxed);
            self.ivars().marked.borrow_mut().clear();
            LEFT.set(true);
            self.tell(Pane::Blur);
        }
        #[unsafe(method(windowDidResize:))]
        fn resized(&self, _n: &NSNotification) {
            if self.ivars().kind.framed() {
                still(|| self.arrange());
                self.tell(Pane::Paint);
            }
        }
        #[unsafe(method(windowDidChangeBackingProperties:))]
        fn rescaled(&self, _n: &NSNotification) {
            if self.ivars().kind.framed() {
                self.tell(Pane::Paint);
            }
        }
        #[unsafe(method(windowWillMove:))]
        fn moving(&self, _n: &NSNotification) {
            if self.ivars().kind == Kind::Options {
                self.tell(Pane::Moved);
            }
        }
    }

    unsafe impl NSDraggingDestination for Canvas {
        #[unsafe(method(draggingEntered:))]
        fn drag_in(&self, info: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            self.ivars().drop.borrow().as_ref().map_or(NSDragOperation::None, |r| r.moved(info, true))
        }
        #[unsafe(method(draggingUpdated:))]
        fn drag_over(&self, info: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            self.ivars().drop.borrow().as_ref().map_or(NSDragOperation::None, |r| r.moved(info, false))
        }
        #[unsafe(method(draggingExited:))]
        fn drag_out(&self, _info: Option<&ProtocolObject<dyn NSDraggingInfo>>) {
            if let Some(r) = self.ivars().drop.borrow().as_ref() {
                r.left();
            }
        }
        #[unsafe(method(performDragOperation:))]
        fn dropped(&self, info: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            self.ivars().drop.borrow().as_ref().is_some_and(|r| r.dropped(info))
        }
    }

    unsafe impl NSDraggingSource for Canvas {
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
        fn offers(&self, _s: &NSDraggingSession, _c: NSDraggingContext) -> NSDragOperation {
            NSDragOperation::Copy | NSDragOperation::Link | NSDragOperation::Generic
        }
        #[unsafe(method(draggingSession:endedAtPoint:operation:))]
        fn drag_ended(&self, _s: &NSDraggingSession, _at: NSPoint, _what: NSDragOperation) {
            self.ivars().dragging.set(false);
            stir();
        }
    }
);

/// Mencatat tombol pengubah yang ditahan pada kejadian ini.
fn note(e: &NSEvent) {
    STATE.store(e.modifierFlags().0 as u64, Relaxed);
}
/// Menjalankan `f` tanpa animasi bawaan CoreAnimation, lalu menampilkan hasilnya sekaligus.
pub fn still<T>(f: impl FnOnce() -> T) -> T {
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    let done = f();
    CATransaction::commit();
    done
}
/// Putaran roda dalam langkah. Touchpad memberi jarak dalam titik; satu langkah menggeser daftar 48 titik, jadi isinya
/// bergeser sejauh jarinya. Roda mouse memberi baris, yang pelan-pelan hanya sepersepuluh.
fn steps(by: f64, precise: bool) -> f32 {
    if by == 0.0 {
        return 0.0;
    }
    (if precise { by / 48.0 } else { by.signum() * by.abs().clamp(1.0, 10.0) }) as f32
}
/// Kebiasaan menyunting di Mac menjadi padanannya di Windows: Option berarti per kata, dan Command+panah sampai ke ujungnya.
fn translated(key: VIRTUAL_KEY, held: CGEventFlags) -> (VIRTUAL_KEY, CGEventFlags) {
    let (command, option) = (held.contains(CGEventFlags::MaskCommand), held.contains(CGEventFlags::MaskAlternate));
    let rest = held & !(CGEventFlags::MaskCommand | CGEventFlags::MaskAlternate);
    match key {
        VK_LEFT if command => (VK_HOME, rest),
        VK_RIGHT if command => (VK_END, rest),
        VK_UP if command => (VK_HOME, rest | CGEventFlags::MaskControl),
        VK_DOWN if command => (VK_END, rest | CGEventFlags::MaskControl),
        VK_LEFT | VK_RIGHT | VK_BACK | VK_DELETE if option => (key, rest | CGEventFlags::MaskControl),
        _ => (key, held),
    }
}
/// Huruf dari teks biasa atau teks bergaya, tanpa tanda khusus milik macOS untuk panah dan tombol fungsi.
fn units(text: &AnyObject) -> Vec<u16> {
    let plain = text.downcast_ref::<NSString>().map(ToString::to_string).or_else(|| text.downcast_ref::<NSAttributedString>().map(|t| t.string().to_string()));
    plain.unwrap_or_default().encode_utf16().filter(|u| *u >= 32 && *u != 127 && !(0xF700..=0xF8FF).contains(u)).collect()
}
/// Potongan untuk gambar seukuran ini. Yang besar dipotong-potong, supaya perubahan kecil tidak mengirim ulang semuanya.
fn cells((w, h): (i32, i32)) -> Vec<(i32, i32, i32, i32)> {
    const SIDE: i32 = 1024;
    if w * h <= 3 * SIDE * SIDE {
        return vec![(0, 0, w, h)];
    }
    let from = |n: i32| (0..n).step_by(SIDE as usize);
    from(h).flat_map(|y| from(w).map(move |x| (x, y, (w - x).min(SIDE), (h - y).min(SIDE)))).collect()
}
/// Piksel sebuah potongan dari gambar selebar `wide`.
fn cut(px: &[u8], wide: i32, (x, y, w, h): (i32, i32, i32, i32)) -> Cow<'_, [u8]> {
    let (row, line) = (wide as usize * 4, w as usize * 4);
    let (x, y, h) = (x as usize * 4, y as usize, h as usize);
    if line == row { px[y * row..(y + h) * row].into() } else { (y..y + h).flat_map(|i| &px[i * row + x..i * row + x + line]).copied().collect::<Vec<u8>>().into() }
}
fn crosses(p: &Rect, (x, y, w, h): (i32, i32, i32, i32)) -> bool {
    p.x < (x + w) as f32 && p.right() > x as f32 && p.y < (y + h) as f32 && p.bottom() > y as f32
}
fn square(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

impl Canvas {
    fn new(mtm: MainThreadMarker, kind: Kind) -> Retained<Canvas> {
        let face = Face {
            kind,
            id: Cell::new(0),
            sheet: CALayer::layer(),
            tiles: RefCell::default(),
            size: Cell::default(),
            shift: Cell::default(),
            shape: Cell::new(Shape::Arrow),
            inside: Cell::default(),
            outside: Cell::default(),
            passing: Cell::default(),
            held: Cell::default(),
            right: Cell::default(),
            last: RefCell::default(),
            dragging: Cell::default(),
            spot: Cell::default(),
            typed: RefCell::default(),
            marked: RefCell::default(),
            drop: RefCell::default(),
        };
        let this = Canvas::alloc(mtm).set_ivars(face);
        let c: Retained<Canvas> = unsafe { msg_send![super(this), initWithFrame: square(0.0, 0.0, 1.0, 1.0)] };
        c.setWantsLayer(true);
        c.setLayerContentsRedrawPolicy(NSViewLayerContentsRedrawPolicy::Never);
        let options = NSTrackingAreaOptions::MouseEnteredAndExited | NSTrackingAreaOptions::MouseMoved | NSTrackingAreaOptions::ActiveAlways | NSTrackingAreaOptions::InVisibleRect;
        // Pemiliknya tidak dipegang; daerahnya dilepas bersama isi jendelanya sendiri.
        let area = unsafe { NSTrackingArea::initWithRect_options_owner_userInfo(NSTrackingArea::alloc(), NSRect::ZERO, options, Some(&c), None) };
        c.addTrackingArea(&area);
        c
    }
    fn tell(&self, pane: Pane) {
        self.ivars().kind.send(self.ivars().id.get(), pane);
        stir();
    }

    // ------------------------------------------------ gambar

    /// Letak lapisan gambarnya; di CoreAnimation sumbu y-nya ke atas.
    fn arrange(&self) {
        let (f, k) = (self.ivars(), scale());
        let ((w, h), (x, y)) = (f.size.get(), f.shift.get());
        let (w, h) = (f64::from(w) / k, f64::from(h) / k);
        f.sheet.setFrame(square(x, self.bounds().size.height - y - h, w, h));
    }
    /// Kotak dalam piksel menjadi kotak di lapisan dasarnya.
    pub fn place(&self, (x, y, w, h): (i32, i32, i32, i32)) -> NSRect {
        let (k, shift) = (scale(), self.ivars().shift.get());
        let at = |v: i32| f64::from(v) / k;
        square(at(x) + shift.0, self.bounds().size.height - shift.1 - at(y) - at(h), at(w), at(h))
    }
    /// Mengganti gambarnya; `part` daerah yang berubah, bila bukan semuanya.
    fn put(&self, s: &Surface, opacity: f32, part: Option<Rect>) {
        let (f, px, k) = (self.ivars(), s.pixels(), scale());
        // Kosong berarti gambarnya sedang dipinjam untuk dilukis.
        if px.len() < s.w as usize * s.h as usize * 4 {
            return;
        }
        if let (None, Some(root)) = (f.sheet.superlayer(), self.layer()) {
            root.insertSublayer_atIndex(&f.sheet, 0);
        }
        let mut tiles = f.tiles.borrow_mut();
        let fresh = f.size.replace((s.w, s.h)) != (s.w, s.h) || tiles.is_empty();
        if fresh {
            tiles.drain(..).for_each(|t| t.layer.removeFromSuperlayer());
            for at in cells((s.w, s.h)) {
                let layer = CALayer::layer();
                f.sheet.addSublayer(&layer);
                tiles.push(Tile { layer, at, px: None });
            }
        }
        for t in tiles.iter_mut() {
            let (x, y, w, h) = t.at;
            // Dihitung ulang setiap kali, karena skalanya bisa berganti bersama layarnya.
            t.layer.setFrame(square(f64::from(x) / k, f64::from(s.h - y - h) / k, f64::from(w) / k, f64::from(h) / k));
            t.layer.setContentsScale(k);
            if t.px.is_some() && part.is_some_and(|p| !crosses(&p, t.at)) {
                continue;
            }
            if let Some((image, data)) = bits::image((w as usize, h as usize), &cut(px, s.w, t.at), true) {
                let image: &CGImage = &image;
                // Lapisan menerima CGImage sebagai objek biasa, dan memegangnya sendiri.
                unsafe { t.layer.setContents(Some(&*std::ptr::from_ref(image).cast::<AnyObject>())) };
                t.px = Some(data);
            }
        }
        drop(tiles);
        f.sheet.setOpacity(opacity.clamp(0.0, 1.0));
        self.arrange();
    }
    /// Ada yang tergambar di titik ini. Klik di bagian yang kosong sudah diteruskan sistemnya ke jendela di bawahnya,
    /// tetapi gerakan mouse-nya tetap dikabarkan.
    fn solid(&self, x: i32, y: i32) -> bool {
        let f = self.ivars();
        if f.kind.framed() {
            return true;
        }
        let tiles = f.tiles.borrow();
        let Some(t) = tiles.iter().find(|t| x >= t.at.0 && y >= t.at.1 && x < t.at.0 + t.at.2 && y < t.at.1 + t.at.3) else { return false };
        let i = ((y - t.at.1) * t.at.2 + x - t.at.0) as usize * 4 + 3;
        t.px.as_ref().is_some_and(|d| unsafe { d.as_bytes_unchecked() }.get(i).is_some_and(|a| *a > 0))
    }

    // ------------------------------------------------ mouse

    /// Letak mouse pada gambarnya, dalam piksel.
    fn spot(&self, e: &NSEvent) -> (i32, i32) {
        self.pixel(self.convertPoint_fromView(e.locationInWindow(), None))
    }
    fn pixel(&self, p: NSPoint) -> (i32, i32) {
        let (k, (x, y)) = (scale(), self.ivars().shift.get());
        (((p.x - x) * k).floor() as i32, ((self.bounds().size.height - p.y - y) * k).floor() as i32)
    }
    /// Mouse memang masih di atas bagian yang terlihat. Kabar bahwa ia keluar bisa tidak datang, misalnya saat jendelanya mengecil.
    fn under(&self) -> bool {
        let (at, room) = (self.pointer(), self.bounds().size);
        let (x, y) = self.pixel(at);
        at.x >= 0.0 && at.y >= 0.0 && at.x <= room.width && at.y <= room.height && self.solid(x, y)
    }
    fn moved(&self, e: &NSEvent) {
        note(e);
        let ((x, y), f) = (self.spot(e), self.ivars());
        // Jendela yang memang diminta tembus klik juga tidak peduli mouse, seperti di Windows.
        let Some(w) = self.window().filter(|w| !w.ignoresMouseEvents() || f.passing.get()) else { return self.left() };
        if !self.solid(x, y) {
            self.left();
            return if !f.outside.replace(true) { self.pass(&w) };
        }
        f.outside.set(false);
        self.unpass();
        if !f.inside.replace(true) {
            self.claim(&w);
        }
        // AppKit mengembalikannya ke panah setiap kali jendelanya berganti aktif.
        if self.special() {
            self.cursor().set();
        }
        self.tell(Pane::Move(x, y));
    }
    fn left(&self) {
        let f = self.ivars();
        if f.inside.replace(false) {
            if self.special() {
                NSCursor::arrowCursor().set();
            }
            self.tell(Pane::Leave);
        }
    }
    // Yang memutuskan bagian mana yang kosong, sehingga kliknya diteruskan ke jendela di bawahnya, macOS sendiri. Kalau
    // putusannya tidak cocok dengan gambarnya, kedua fungsi ini memperbaikinya.

    /// Yang ditunjuk sekarang: ada gambarnya atau tidak, dan jendela yang menurut macOS akan menerima kliknya. Mouse-nya bisa
    /// sudah bergeser sejak kejadiannya dikirim, jadi keduanya ditanyakan untuk titik yang sama.
    fn judged(&self, w: &NSWindow) -> (bool, isize) {
        let here = NSEvent::mouseLocation();
        let (x, y) = self.pixel(self.convertPoint_fromView(w.convertPointFromScreen(here), None));
        (self.solid(x, y), NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(here, 0, self.mtm()))
    }
    /// Di bagian yang terlihat: kliknya harus sampai, jadi bila perlu seluruh jendelanya dibuat menerima klik.
    fn claim(&self, w: &NSWindow) {
        if !self.ivars().kind.framed() && matches!(self.judged(w), (true, top) if !is_own(top)) {
            w.setIgnoresMouseEvents(false);
        }
    }
    /// Di bagian yang kosong: kliknya harus lewat, jadi bila perlu seluruh jendelanya dibuat tembus klik selama mouse di sana.
    fn pass(&self, w: &NSWindow) {
        if self.judged(w) == (false, self.ivars().id.get()) {
            w.setIgnoresMouseEvents(true);
            self.ivars().passing.set(true);
        }
    }
    fn unpass(&self) {
        if let (true, Some(w)) = (self.ivars().passing.take(), self.window()) {
            w.setIgnoresMouseEvents(false);
        }
    }
    /// Selama tembus klik, gerakan mouse-nya belum tentu dikabarkan, jadi letaknya dilihat sendiri.
    fn follow(&self) {
        let (at, room) = (self.pointer(), self.bounds().size);
        let (x, y) = self.pixel(at);
        if self.solid(x, y) || at.x < 0.0 || at.y < 0.0 || at.x > room.width || at.y > room.height {
            self.ivars().outside.set(false);
            self.unpass();
        }
    }
    /// Kursornya di sini bukan panah biasa.
    fn special(&self) -> bool {
        self.ivars().shape.get() != Shape::Arrow || self.ivars().kind == (Kind::Sheet { cross: true })
    }
    fn press(&self, e: &NSEvent) {
        note(e);
        let ((x, y), f) = (self.spot(e), self.ivars());
        if !self.solid(x, y) {
            return;
        }
        // Mengetuk tanpa sempat bergerak, misalnya saat jendelanya baru muncul di bawah mouse.
        if !f.inside.replace(true) {
            self.tell(Pane::Move(x, y));
        }
        // Kebiasaan di Mac bertombol satu: klik sambil menahan Control berarti klik kanan.
        if e.modifierFlags().contains(NSEventModifierFlags::Control) {
            return f.right.set(true);
        }
        f.held.set(true);
        f.spot.set((x, y));
        *f.last.borrow_mut() = Some(e.retain());
        let twice = e.clickCount() > 0 && e.clickCount() % 2 == 0 && matches!(f.kind, Kind::Layer(_) | Kind::Sheet { .. });
        self.tell(if twice { Pane::Double(x, y) } else { Pane::Down(x, y) });
    }
    fn release(&self, e: &NSEvent) {
        note(e);
        let ((x, y), f) = (self.spot(e), self.ivars());
        *f.last.borrow_mut() = None;
        if f.right.take() {
            return self.tell(Pane::Right(x, y));
        }
        if f.held.take() {
            self.tell(Pane::Up(x, y));
            // Selama ditahan, kabar bahwa mouse-nya keluar tidak datang.
            if !self.under() {
                self.left();
            }
        }
    }
    #[allow(deprecated)] // penggantinya baru ada di macOS 15
    fn cursor(&self) -> Retained<NSCursor> {
        match self.ivars().shape.get() {
            Shape::Arrow if self.ivars().kind == (Kind::Sheet { cross: true }) => NSCursor::crosshairCursor(),
            Shape::Arrow => NSCursor::arrowCursor(),
            Shape::Hand => NSCursor::pointingHandCursor(),
            Shape::No => NSCursor::operationNotAllowedCursor(),
            Shape::Text => NSCursor::IBeamCursor(),
            Shape::Sideways => NSCursor::resizeLeftRightCursor(),
            Shape::UpDown => NSCursor::resizeUpDownCursor(),
        }
    }
    pub fn set_shape(&self, shape: Shape) {
        self.ivars().shape.set(shape);
        self.cursor().set();
        if let Some(w) = self.window() {
            w.invalidateCursorRectsForView(self);
        }
    }

    // ------------------------------------------------ ketikan

    fn typed(&self, e: &NSEvent) {
        note(e);
        let (f, held) = (self.ivars(), e.modifierFlags());
        let label = e.charactersIgnoringModifiers().and_then(|t| t.to_string().chars().next());
        let key = keymap::of(e.keyCode(), label);
        if held.contains(NSEventModifierFlags::Command) && f.kind.framed() {
            // Dua pintasan jendela yang selalu ada di Mac.
            match key.0 as u8 {
                b'W' => return self.tell(Pane::Close),
                b'M' => return self.window().iter().for_each(|w| w.miniaturize(None)),
                _ => {}
            }
        }
        let key = if f.kind == Kind::Options {
            key // di sini pintasan baru direkam, jadi tombolnya dikirim apa adanya
        } else {
            let (key, now) = translated(key, flags());
            STATE.store(now.0, Relaxed);
            key
        };
        let composing = self.composing();
        let mut text = vec![];
        if !held.intersects(NSEventModifierFlags::Command | NSEventModifierFlags::Control) {
            *f.typed.borrow_mut() = Some(vec![]);
            self.interpretKeyEvents(&NSArray::from_slice(&[e]));
            text = f.typed.take().unwrap_or_default();
            // Kalau penyusun hurufnya diam saja, hurufnya diambil langsung dari tombolnya.
            if text.is_empty() && !composing && !self.composing() {
                text = e.characters().map_or_else(Vec::new, |t| units(&t));
            }
        }
        // Selama hurufnya masih disusun, Enter dan panah milik penyusunnya.
        if !composing && !self.composing() && key.0 != 0 {
            self.tell(Pane::Key(key.0));
        }
        text.into_iter().for_each(|u| self.tell(Pane::Char(u)));
    }
    fn composing(&self) -> bool {
        !self.ivars().marked.borrow().is_empty()
    }
    /// Huruf dari tombol menunggu kode tombolnya dikirim lebih dulu; dari tempat lain, misalnya panel emoji, langsung dikirim.
    fn write(&self, text: Vec<u16>) {
        if let Some(t) = self.ivars().typed.borrow_mut().as_mut() {
            return t.extend(text);
        }
        text.into_iter().for_each(|u| self.tell(Pane::Char(u)));
    }

    // ------------------------------------------------ seretan

    /// Mulai atau berhenti menerima berkas yang diseret ke sini.
    pub fn receive(&self, by: Option<Receiver>) {
        if by.is_some() {
            self.registerForDraggedTypes(&NSArray::from_slice(&[unsafe { NSPasteboardTypeFileURL }]));
        } else {
            self.unregisterDraggedTypes();
        }
        *self.ivars().drop.borrow_mut() = by;
    }
    /// Memulai seretan dari tekanan mouse yang sedang berlangsung; salah bila tombolnya sudah dilepas.
    pub fn drag(&self, item: &NSDraggingItem) -> bool {
        let Some(e) = self.ivars().last.borrow().clone() else { return false };
        self.ivars().dragging.set(true);
        self.beginDraggingSessionWithItems_event_source(&NSArray::from_slice(&[item]), &e, ProtocolObject::from_ref(self));
        true
    }
    /// Letak mouse sekarang menurut AppKit, dalam titik dari sudut kiri bawah.
    pub fn pointer(&self) -> NSPoint {
        self.window().map_or(NSPoint::ZERO, |w| self.convertPoint_fromView(w.mouseLocationOutsideOfEventStream(), None))
    }
    pub fn dragging(&self) -> bool {
        self.ivars().dragging.get()
    }
    /// Tombolnya dilepas di tempat lain selama seretan, jadi kabarnya tidak pernah sampai ke sini.
    pub fn end_drag(&self) {
        let f = self.ivars();
        (f.dragging.set(false), f.held.set(false));
        *f.last.borrow_mut() = None;
        self.left();
    }
    /// Lapisan dasarnya, tempat menaruh gambar video di atas isinya.
    pub fn base(&self) -> Option<Retained<CALayer>> {
        self.layer()
    }
}

// ---------------------------------------------------------------- jendela

struct Real {
    window: Retained<NSWindow>,
    /// None untuk jendela berbingkai.
    panel: Option<Retained<Panel>>,
    canvas: Retained<Canvas>,
}

pub struct View {
    id: isize,
    kind: Kind,
    /// Kiri, atas, lebar, tinggi yang terakhir diminta.
    place: Cell<(i32, i32, i32, i32)>,
    shown: Cell<bool>,
    owner: Cell<isize>,
    through: Cell<Option<bool>>,
    /// None saat diuji.
    real: Option<Real>,
}

impl View {
    /// `focus` berarti boleh mengambil fokus. Saat diuji tidak ada jendela sungguhan yang dibuat.
    pub fn new(title: &str, kind: Kind, focus: bool) -> Result<View> {
        static NEXT: AtomicI32 = AtomicI32::new(1);
        let blank = |id, real| View { id, kind, place: Cell::new((0, 0, 1, 1)), shown: Cell::new(false), owner: Cell::new(0), through: Cell::new(None), real };
        if cfg!(test) {
            return Ok(blank(NEXT.fetch_add(1, Relaxed) as isize, None));
        }
        let d = desk().ok_or(Error)?;
        autoreleasepool(|_| {
            // Skala dan tinggi layarnya harus diketahui sebelum ada yang ditaruh.
            super::window::monitors();
            let canvas = Canvas::new(d.mtm, kind);
            let (window, panel) = if kind.framed() {
                (framed(d.mtm, kind), None)
            } else {
                let p = Panel::new(d.mtm, focus);
                (Retained::into_super(Retained::into_super(p.clone())), Some(p))
            };
            window.setTitle(&ns(title));
            window.setLevel(kind.level());
            window.setContentView(Some(&canvas));
            window.setDelegate(Some(ProtocolObject::from_ref(&*canvas)));
            window.makeFirstResponder(Some(&canvas));
            let id = window.windowNumber();
            if id <= 0 {
                return Err(Error);
            }
            canvas.ivars().id.set(id);
            d.views.borrow_mut().push((id, kind, window.clone(), canvas.clone()));
            if let Ok(mut own) = OWN.lock() {
                own.push(id);
            }
            Ok(blank(id, Some(Real { window, panel, canvas })))
        })
    }
    pub fn id(&self) -> isize {
        self.id
    }
    /// Boleh menerima fokus.
    pub fn accept(&self, on: bool) {
        let Some((r, p)) = self.real.as_ref().and_then(|r| Some((r, r.panel.as_ref()?))) else { return };
        p.ivars().set(on);
        if !on
            && r.window.isKeyWindow()
            && let Some(d) = desk()
        {
            autoreleasepool(|_| d.let_go());
        }
    }
    pub fn focus(&self) {
        let Some(r) = &self.real else { return };
        if self.kind.framed() {
            return self.front();
        }
        autoreleasepool(|_| {
            r.window.makeKeyAndOrderFront(None);
            r.window.makeFirstResponder(Some(&r.canvas));
        });
    }
    pub fn is_shown(&self) -> bool {
        self.shown.get()
    }
    pub fn show(&self, on: bool) {
        self.shown.set(on);
        let Some(r) = &self.real else { return };
        autoreleasepool(|_| {
            if on {
                r.window.orderFrontRegardless();
                self.attach();
            } else {
                detach(&r.window);
                r.window.orderOut(None);
                r.canvas.ivars().held.set(false);
                r.canvas.left();
            }
        });
    }
    pub fn move_to(&self, l: i32, t: i32) {
        let (.., w, h) = self.place.get();
        self.place(l, t, w, h);
    }
    /// Letak dan ukurannya di layar, dalam piksel.
    pub fn place(&self, l: i32, t: i32, w: i32, h: i32) {
        let to = (l, t, w.max(1), h.max(1));
        self.place.set(to);
        if let Some(r) = &self.real {
            autoreleasepool(|_| still(|| self.put_frame(r, to)));
            CATransaction::flush();
        }
    }
    /// Bingkainya dipindah bersama geseran isinya. Dipanggil di dalam `still`. Dibandingkan dengan letaknya yang sebenarnya,
    /// karena macOS memindahkan jendela sendiri saat susunan layarnya berubah.
    fn put_frame(&self, r: &Real, to: (i32, i32, i32, i32)) {
        let (frame, shift) = outer(to, scale(), tall());
        let frame = if self.kind.framed() { r.window.frameRectForContentRect(frame) } else { frame };
        if r.window.frame() != frame {
            r.window.setFrame_display(frame, false);
        }
        if !self.kind.framed() {
            r.canvas.ivars().shift.set(shift);
            r.canvas.arrange();
        }
    }
    /// Ukuran isinya sekarang.
    pub fn size(&self) -> (i32, i32) {
        let (.., w, h) = self.placed();
        (w, h)
    }
    /// Letaknya di layar sekarang.
    pub fn at(&self) -> (i32, i32) {
        let (l, t, ..) = self.placed();
        (l, t)
    }
    /// Jendela berbingkai bisa dipindah dan diubah ukurannya oleh pengguna.
    fn placed(&self) -> (i32, i32, i32, i32) {
        let now = self.real.as_ref().filter(|_| self.kind.framed()).map(|r| inner(r.window.contentRectForFrameRect(r.window.frame()), scale(), tall()));
        now.unwrap_or(self.place.get())
    }
    /// Mengirim gambarnya, sekaligus memindahkan dan mengubah ukuran jendelanya. `part` daerah yang berubah, bila bukan semuanya.
    pub fn present(&self, s: &Surface, l: i32, t: i32, opacity: f32, part: Option<Rect>) {
        let to = (l, t, s.w, s.h);
        self.place.set(to);
        let Some(r) = &self.real else { return };
        autoreleasepool(|_| {
            // Ukuran jendela dan gambarnya berganti bersama, jadi tidak pernah terlihat setengah jadi.
            still(|| {
                if !self.kind.framed() {
                    self.put_frame(r, to);
                }
                r.canvas.put(s, opacity, part);
            });
            // Lingkaran utamanya belum tentu segera menunggu, sedangkan CoreAnimation baru mengirimnya saat itu.
            CATransaction::flush();
        });
    }
    /// Klik diteruskan ke jendela di bawahnya, juga di bagian yang terlihat. Sebelum pernah diatur, macOS sendiri yang
    /// meneruskan klik di bagian yang kosong; sesudahnya seluruh jendela menerima klik selama `on` salah.
    pub fn click_through(&self, on: bool) {
        if self.through.replace(Some(on)) != Some(on)
            && let Some(r) = &self.real
        {
            r.canvas.ivars().passing.set(false);
            r.window.setIgnoresMouseEvents(on);
        }
    }
    /// Selalu di depan jendela `owner`.
    pub fn own(&self, owner: isize) {
        self.owner.set(owner);
        if self.shown.get() {
            autoreleasepool(|_| self.attach());
        }
    }
    /// Jendela yang punya pemilik ditempelkan padanya selama tampil, jadi ikut dipindah dan selalu di depannya.
    fn attach(&self) {
        if let (Some(r), Some(owner)) = (&self.real, desk().and_then(|d| d.window(self.owner.get()))) {
            detach(&r.window);
            unsafe { owner.addChildWindow_ordered(&r.window, NSWindowOrderingMode::Above) };
        }
    }
    /// Lapisan desktop dinaikkan ke atas jendela biasa, atau dikembalikan.
    pub fn lift(&self, up: bool) {
        let to = if up { NSFloatingWindowLevel } else { self.kind.level() };
        if let Some(r) = self.real.as_ref().filter(|r| r.window.level() != to) {
            r.window.setLevel(to);
        }
    }
    /// Membawa jendela berbingkai ke depan, juga bila sedang diperkecil.
    pub fn front(&self) {
        if cfg!(test) {
            return;
        }
        self.shown.set(true);
        let (Some(r), Some(d)) = (&self.real, desk()) else { return };
        autoreleasepool(|_| {
            if r.window.isMiniaturized() {
                r.window.deminiaturize(None);
            }
            d.activate();
            r.window.makeKeyAndOrderFront(None);
            r.window.orderFrontRegardless();
        });
    }
    /// Warna baris judul mengikuti terang gelapnya isi.
    pub fn dress(&self, dark: bool) {
        let Some(r) = &self.real else { return };
        autoreleasepool(|_| r.window.setAppearance(NSAppearance::appearanceNamed(unsafe { if dark { NSAppearanceNameDarkAqua } else { NSAppearanceNameAqua } }).as_deref()));
    }
}

/// Jendela biasa dengan judul. Muncul di ruang yang sedang dipakai, dan tidak bisa memenuhi layar.
fn framed(mtm: MainThreadMarker, kind: Kind) -> Retained<NSWindow> {
    let mut style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable;
    if kind == Kind::Options {
        style |= NSWindowStyleMask::Resizable;
    }
    let w = unsafe { NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(mtm), square(0.0, 0.0, 100.0, 100.0), style, NSBackingStoreType::Buffered, false) };
    w.setCollectionBehavior(NSWindowCollectionBehavior::MoveToActiveSpace | NSWindowCollectionBehavior::FullScreenNone);
    if kind == Kind::Options {
        let least = crate::win::pane::LEAST;
        w.setContentMinSize(NSSize::new(f64::from(least.0), f64::from(least.1)));
    }
    settle(&w);
    w
}
fn detach(w: &NSWindow) {
    if let Some(p) = w.parentWindow() {
        p.removeChildWindow(w);
    }
}

impl Drop for View {
    fn drop(&mut self) {
        let Some(r) = self.real.take() else { return };
        if let Ok(mut own) = OWN.lock() {
            own.retain(|o| *o != self.id);
        }
        autoreleasepool(move |_| {
            let d = desk();
            if let Some(d) = &d {
                d.views.borrow_mut().retain(|v| v.0 != self.id);
            }
            // Ditutup sendiri, jadi tidak perlu dikabari lagi.
            r.window.setDelegate(None);
            r.canvas.receive(None);
            detach(&r.window);
            r.window.orderOut(None);
            r.window.close();
            drop(r);
            if let Some(d) = d.filter(|_| self.kind.framed()) {
                d.rest();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::rect;
    use objc2::ClassType;

    #[test]
    fn bingkai_dibulatkan_keluar() {
        // Layar utama setinggi 900 titik dengan dua piksel per titik.
        let (frame, shift) = outer((101, 0, 201, 65), 2.0, 900.0);
        assert_eq!((frame, shift), (square(50.0, 867.0, 101.0, 33.0), (0.5, 0.0)));
        let (frame, shift) = outer((-400, 200, 400, 100), 2.0, 900.0);
        assert_eq!((frame, shift), (square(-200.0, 750.0, 200.0, 50.0), (0.0, 0.0)));
        assert_eq!(inner(frame, 2.0, 900.0), (-400, 200, 400, 100));
    }

    #[test]
    fn gambar_besar_dipotong() {
        assert_eq!(cells((1480, 600)), [(0, 0, 1480, 600)]);
        let all = cells((3456, 2234));
        assert_eq!((all.len(), all[3], all[11]), (12, (3072, 0, 384, 1024), (3072, 2048, 384, 186)));
        assert_eq!(all.iter().map(|c| c.2 * c.3).sum::<i32>(), 3456 * 2234);
        let px: Vec<u8> = (0..4 * 3u8).flat_map(|i| [i; 4]).collect();
        assert_eq!(cut(&px, 4, (1, 1, 2, 2)).chunks(4).map(|p| p[0]).collect::<Vec<_>>(), [5, 6, 9, 10]);
        assert_eq!(cut(&px, 4, (0, 1, 4, 2)).len(), 32);
        assert!(crosses(&rect(1000.0, 0.0, 30.0, 10.0), all[1]) && !crosses(&rect(1000.0, 0.0, 24.0, 10.0), all[1]));
    }

    #[test]
    fn langkah_roda() {
        assert_eq!((steps(0.1, false), steps(-3.0, false), steps(40.0, false)), (1.0, -3.0, 10.0), "roda mouse paling sedikit selangkah");
        assert_eq!((steps(48.0, true), steps(-12.0, true), steps(0.0, false)), (1.0, -0.25, 0.0));
    }

    #[test]
    fn kebiasaan_menyunting_di_mac() {
        use CGEventFlags as F;
        assert_eq!(translated(VK_LEFT, F::MaskCommand | F::MaskShift), (VK_HOME, F::MaskShift));
        assert_eq!(translated(VK_DOWN, F::MaskCommand), (VK_END, F::MaskControl));
        assert_eq!(translated(VK_BACK, F::MaskAlternate), (VK_BACK, F::MaskControl));
        assert_eq!(translated(VK_C, F::MaskCommand), (VK_C, F::MaskCommand));
        assert_eq!(translated(VK_LEFT, F::empty()), (VK_LEFT, F::empty()));
    }

    #[test]
    fn huruf_dari_teks() {
        assert_eq!(units(&ns("é\u{F700}😀")), "é😀".encode_utf16().collect::<Vec<_>>());
        assert_eq!(units(&NSAttributedString::from_nsstring(&ns("a\n"))), [97]);
        assert!(units(&NSNumber::new_bool(true)).is_empty());
    }

    /// Mendaftarkan kelasnya mencocokkan setiap tanda tangannya dengan milik AppKit. Tidak ada jendela yang dibuat.
    #[test]
    fn tanda_tangan_kelasnya_cocok() {
        assert_eq!([Ear::class().name(), Panel::class().name(), Canvas::class().name()], [c"HanzDeckEar", c"HanzDeckPanel", c"HanzDeckCanvas"]);
    }

    #[test]
    fn jendela_tiruan_saat_diuji() {
        let (a, b) = (View::new("a", Kind::Notch, false).unwrap(), View::new("b", Kind::Plain, true).unwrap());
        assert!(a.id() != b.id());
        b.place(5, 6, 300, 200);
        assert_eq!((b.size(), b.at()), ((300, 200), (5, 6)));
    }
}
