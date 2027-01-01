//! Perangkat Bluetooth di sekitar lewat IOBluetooth. Pustakanya hanya boleh dipakai dari thread utama, jadi semuanya di sana.
use super::{cfkit::declared, outputs};
use crate::{
    gfx::{Error, Result},
    win::program::random,
};
pub use crate::shared::bluetooth::*;
use dispatch2::{DispatchQueue, MainThreadBound};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained, runtime::AnyObject, sel};
use objc2_foundation::{NSObject, NSObjectProtocol, NSString};
use objc2_io_bluetooth::*;
use std::{
    cell::{Cell, RefCell},
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    time::Duration,
};

/// Kelas perangkatnya menurut aturan Bluetooth.
const AUDIO: u32 = 4;
const PERIPHERAL: u32 = 5;
const KEYBOARD: u32 = 16;

type Done = Arc<Mutex<Option<Box<dyn FnOnce(bool) + Send>>>>;

struct State {
    changed: Box<dyn Fn()>,
    searching: Cell<bool>,
    /// Kabar tersambung dan terputus yang harus dilepas saat pemantaunya dibuang.
    notes: RefCell<Vec<Retained<IOBluetoothUserNotification>>>,
    /// Yang menunggu hasil menyambung atau menyandingkan.
    done: RefCell<Done>,
    ask: RefCell<Option<Box<dyn Fn(String, bool)>>>,
    answer: RefCell<Option<Receiver<bool>>>,
    /// Penyandingan terakhir. Disimpan sampai diganti, karena sistemnya masih memakainya saat mengabarkan hasilnya.
    pair: RefCell<Option<Retained<IOBluetoothDevicePair>>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "HanzDeckBluetooth"]
    #[ivars = State]
    struct Listener;

    unsafe impl NSObjectProtocol for Listener {}

    unsafe impl IOBluetoothDeviceInquiryDelegate for Listener {
        #[unsafe(method(deviceInquiryDeviceFound:device:))]
        fn found(&self, _: Option<&IOBluetoothDeviceInquiry>, _: Option<&IOBluetoothDevice>) {
            (self.ivars().changed)();
        }
        #[unsafe(method(deviceInquiryDeviceNameUpdated:device:devicesRemaining:))]
        fn named(&self, _: Option<&IOBluetoothDeviceInquiry>, _: Option<&IOBluetoothDevice>, _: u32) {
            (self.ivars().changed)();
        }
        #[unsafe(method(deviceInquiryComplete:error:aborted:))]
        fn searched(&self, _: Option<&IOBluetoothDeviceInquiry>, _: i32, _: bool) {
            self.ivars().searching.set(false);
            (self.ivars().changed)();
        }
    }

    unsafe impl IOBluetoothDevicePairDelegate for Listener {
        #[unsafe(method(devicePairingUserConfirmationRequest:numericValue:))]
        fn compare(&self, _: Option<&AnyObject>, number: u32) {
            self.show(&format!("{number:06}"), true);
            let Some(pair) = self.ivars().pair.borrow().clone().map(|p| MainThreadBound::new(p, self.mtm())) else { return };
            let answer = self.ivars().answer.borrow_mut().take();
            std::thread::spawn(move || {
                let same = answer.is_some_and(|a| a.recv_timeout(Duration::from_secs(60)).unwrap_or(false));
                DispatchQueue::main().exec_async(move || {
                    if let Some(m) = MainThreadMarker::new() {
                        unsafe { pair.get(m).replyUserConfirmation(same) };
                    }
                });
            });
        }
        #[unsafe(method(devicePairingUserPasskeyNotification:passkey:))]
        fn passkey(&self, _: Option<&AnyObject>, number: u32) {
            self.show(&format!("{number:06}"), false);
        }
        /// Perangkat lama meminta PIN. Keyboard mengetikkan angka yang ditampilkan di sini, yang lain selalu memakai 0000.
        #[unsafe(method(devicePairingPINCodeRequest:))]
        fn pin(&self, _: Option<&AnyObject>) {
            let pair = self.ivars().pair.borrow().clone();
            let Some(pair) = pair else { return };
            let typed = unsafe { pair.device() }.is_some_and(|d| unsafe { d.deviceClassMajor() == PERIPHERAL && d.deviceClassMinor() & KEYBOARD != 0 });
            let (mut code, mut all) = ([0u8; 4], BluetoothPINCode { data: [0; 16] });
            if typed && random(&mut code).is_err() {
                return;
            }
            let code = code.map(|b| b'0' + b % 10);
            all.data[..4].copy_from_slice(&code);
            if typed {
                self.show(&String::from_utf8_lossy(&code), false);
            }
            unsafe { pair.replyPINCode_PINCode(4, &mut all) };
        }
        #[unsafe(method(devicePairingFinished:error:))]
        fn paired(&self, _: Option<&AnyObject>, error: i32) {
            self.finish(error == 0);
        }
    }

    impl Listener {
        #[unsafe(method(connectionComplete:status:))]
        fn opened(&self, device: Option<&IOBluetoothDevice>, status: i32) {
            self.finish(status == 0 || device.is_some_and(|d| unsafe { d.isConnected() }));
        }
        #[unsafe(method(tersambung:device:))]
        fn joined(&self, _: Option<&IOBluetoothUserNotification>, device: Option<&IOBluetoothDevice>) {
            device.into_iter().for_each(|d| self.follow(d));
            (self.ivars().changed)();
        }
        #[unsafe(method(terputus:device:))]
        fn left(&self, _: Option<&IOBluetoothUserNotification>, _: Option<&IOBluetoothDevice>) {
            (self.ivars().changed)();
        }
    }
);

impl Listener {
    fn new(changed: impl Fn() + 'static, m: MainThreadMarker) -> Retained<Listener> {
        let state = State { changed: Box::new(changed), searching: Cell::new(true), notes: RefCell::default(), done: RefCell::default(), ask: RefCell::default(), answer: RefCell::default(), pair: RefCell::default() };
        let this = Self::alloc(m).set_ivars(state);
        unsafe { msg_send![super(this), init] }
    }
    fn show(&self, code: &str, compare: bool) {
        if let Some(ask) = &*self.ivars().ask.borrow() {
            ask(code.to_owned(), compare);
        }
    }
    /// Mengabarkan hasilnya sekali saja.
    fn finish(&self, ok: bool) {
        finish(&self.ivars().done.borrow(), ok);
        (self.ivars().changed)();
    }
    /// Mengikuti kapan perangkat yang tersambung ini terputus.
    fn follow(&self, d: &IOBluetoothDevice) {
        let note = unsafe { d.registerForDisconnectNotification_selector(Some(self), Some(sel!(terputus:device:))) };
        self.ivars().notes.borrow_mut().extend(note);
    }
}
fn finish(done: &Done, ok: bool) {
    let done = done.lock().ok().and_then(|mut d| d.take());
    if let Some(f) = done {
        f(ok);
    }
}

pub struct Nearby {
    search: Retained<IOBluetoothDeviceInquiry>,
    listener: Retained<Listener>,
}
impl Nearby {
    /// `changed` dipanggil setiap kali ada perangkat yang muncul, berubah, atau hilang.
    pub fn start(changed: impl Fn() + Send + Sync + 'static) -> Result<Nearby> {
        let m = MainThreadMarker::new().filter(|_| !cfg!(test) && declared("NSBluetoothAlwaysUsageDescription")).ok_or(Error)?;
        let listener = Listener::new(changed, m);
        unsafe {
            let search = IOBluetoothDeviceInquiry::inquiryWithDelegate(Some(&listener)).ok_or(Error)?;
            listener.ivars().searching.set(search.start() == 0);
            let note = IOBluetoothDevice::registerForConnectNotifications_selector(Some(&listener), Some(sel!(tersambung:device:)));
            listener.ivars().notes.borrow_mut().extend(note);
            known().iter().filter(|d| d.isConnected()).for_each(|d| listener.follow(d));
            (listener.ivars().changed)();
            Ok(Nearby { search, listener })
        }
    }
    pub fn searching(&self) -> bool {
        self.listener.ivars().searching.get()
    }
    pub fn devices(&self) -> Vec<Device> {
        let mut all: Vec<Device> = vec![];
        let found = unsafe { self.search.foundDevices() };
        for d in known().iter().chain(&of(found)).filter_map(|d| describe(d)).filter(|d| !d.name.is_empty()) {
            match all.iter_mut().find(|a| a.name == d.name) {
                Some(a) if (d.connected, d.paired, d.audio) > (a.connected, a.paired, a.audio) => *a = d,
                Some(_) => {}
                None => all.push(d),
            }
        }
        all.sort_by_cached_key(|d| (!d.connected, !d.paired, d.name.to_lowercase()));
        all
    }
    /// Pencariannya harus berhenti sebelum menyambung; kalau tidak, pustakanya bisa saling menunggu.
    fn begin(&self, done: impl FnOnce(bool) + Send + 'static) -> Done {
        if self.searching() {
            unsafe { self.search.stop() };
            self.listener.ivars().searching.set(false);
        }
        let done: Done = Arc::new(Mutex::new(Some(Box::new(done))));
        *self.listener.ivars().done.borrow_mut() = done.clone();
        done
    }
    /// `ask` menerima angka penyandingan, dan benar bila pengguna harus mencocokkannya; jawabannya dikirim lewat saluran yang dikembalikan.
    pub fn pair(&self, id: &str, ask: impl Fn(String, bool) + Send + Sync + 'static, done: impl FnOnce(bool) + Send + 'static) -> Sender<bool> {
        let ((to, from), done, state) = (channel(), self.begin(done), self.listener.ivars());
        let pair = device(id).and_then(|d| unsafe { IOBluetoothDevicePair::pairWithDevice(Some(&d)) });
        self.forget();
        *state.ask.borrow_mut() = Some(Box::new(ask));
        *state.answer.borrow_mut() = Some(from);
        *state.pair.borrow_mut() = pair.clone();
        let started = pair.is_some_and(|p| unsafe {
            p.setDelegate(Some(&self.listener));
            p.start() == 0
        });
        if !started {
            finish(&done, false);
        }
        to
    }
    /// Menyambungkan atau memutuskan perangkat yang sudah tersanding.
    pub fn connect(&self, d: &Device, done: impl FnOnce(bool) + Send + 'static) {
        let done = self.begin(done);
        if d.connected {
            finish(&done, outputs::connect(&d.id, false));
            return (self.listener.ivars().changed)();
        }
        let started = device(&d.id).is_some_and(|d| unsafe { d.openConnection_(Some(&self.listener)) } == 0);
        if !started {
            return finish(&done, false);
        }
        // Penerima kabarnya dipegang sampai hasilnya pasti sudah datang, walau daftarnya keburu ditutup. Menunggunya pun tidak selamanya.
        let keep = MainThreadBound::new(self.listener.clone(), self.listener.mtm());
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(20));
            finish(&done, false);
            drop(keep);
        });
    }
    fn forget(&self) {
        let old = self.listener.ivars().pair.borrow_mut().take();
        if let Some(p) = old {
            unsafe {
                p.setDelegate(None);
                p.stop();
            }
        }
    }
}
impl Drop for Nearby {
    fn drop(&mut self) {
        unsafe {
            self.search.setDelegate(None);
            self.search.stop();
            self.forget();
            self.listener.ivars().notes.take().iter().for_each(|n| n.unregister());
        }
    }
}

fn of(all: Option<Retained<objc2_foundation::NSArray>>) -> Vec<Retained<IOBluetoothDevice>> {
    all.iter().flat_map(|a| a.iter()).filter_map(|d| d.downcast().ok()).collect()
}
/// Perangkat yang sudah tersanding.
fn known() -> Vec<Retained<IOBluetoothDevice>> {
    of(unsafe { IOBluetoothDevice::pairedDevices() })
}
fn device(id: &str) -> Option<Retained<IOBluetoothDevice>> {
    unsafe { IOBluetoothDevice::deviceWithAddressString(Some(&NSString::from_str(id))) }
}
fn describe(d: &IOBluetoothDevice) -> Option<Device> {
    unsafe {
        let paired = d.isPaired();
        // Alamat dari sistemnya memakai tanda hubung, yang di nomor perangkat berarti pemisah bagian.
        let id = d.addressString()?.to_string().replace('-', ":");
        // Perangkat yang belum sempat ditanyai namanya tidak punya nama sama sekali.
        let name: Option<Retained<NSString>> = msg_send![d, name];
        Some(Device { id, name: name?.to_string().trim().to_owned(), paired, connected: d.isConnected(), can_pair: !paired, audio: d.deviceClassMajor() == AUDIO })
    }
}
