//! Mendengarkan siapa yang memakai mic dan kamera, mengenali panggilan dan layar yang dibagikan, lalu menekan tombol hentinya di
//! aplikasinya sendiri bila diminta. Suara dan gambarnya tidak pernah dibaca; yang diketahui hanya program mana yang memakainya.
pub use crate::shared::live::*;
use super::{
    appwindows,
    sensors::{Encoders, describe, path_of},
};
use crate::news::{Link, News};
use std::{
    collections::HashMap,
    sync::mpsc::{RecvTimeoutError, Sender, channel},
    thread::{sleep, spawn},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, PROPERTYKEY, RECT},
        Media::{
            Audio::{Endpoints::*, *},
            MediaFoundation::{IMFSensorActivitiesReport, IMFSensorActivitiesReportCallback, IMFSensorActivitiesReportCallback_Impl, IMFSensorActivityMonitor, MF_VERSION, MFCreateSensorActivityMonitor, MFSTARTUP_LITE, MFShutdown, MFStartup},
        },
        System::{
            Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
            Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS},
            Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess},
        },
        UI::Accessibility::*,
    },
    core::*,
};

pub enum Ask {
    /// Ada sesi suara yang mulai atau berhenti, atau mic-nya dimatikan.
    Changed,
    /// Ada mic atau sesi yang baru, jadi semuanya didaftar ulang.
    Devices,
    /// Proses yang sedang memakai kamera.
    Camera(Vec<u32>),
    Stop(Stop),
    /// Sesuatu baru saja dihentikan, jadi jawaban aplikasinya yang lama tidak berlaku lagi.
    Again,
    Quit,
}

/// Windows mengabarkan siapa yang memakai mic dan kameranya.
pub const ABLE: bool = true;
fn tell(link: &Link, what: Heard) {
    link.send(News::Part(PART, Box::new(what)));
}

// ---------------------------------------------------------------- kabar dari Windows

#[implement(IAudioSessionNotification, IAudioSessionEvents, IAudioEndpointVolumeCallback, IMMNotificationClient)]
struct Ear(Sender<Ask>);
impl Ear_Impl {
    fn say(&self, a: Ask) -> Result<()> {
        let _ = self.0.send(a);
        Ok(())
    }
}
impl IAudioSessionNotification_Impl for Ear_Impl {
    fn OnSessionCreated(&self, _: Ref<IAudioSessionControl>) -> Result<()> {
        self.say(Ask::Devices)
    }
}
impl IAudioSessionEvents_Impl for Ear_Impl {
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnSimpleVolumeChanged(&self, _: f32, _: BOOL, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnStateChanged(&self, _: AudioSessionState) -> Result<()> {
        self.say(Ask::Changed)
    }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> Result<()> {
        self.say(Ask::Devices)
    }
}
impl IAudioEndpointVolumeCallback_Impl for Ear_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        self.say(Ask::Changed)
    }
}
impl IMMNotificationClient_Impl for Ear_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        self.say(Ask::Devices)
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        self.say(Ask::Devices)
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

/// Setiap laporan memuat semua kamera beserta proses yang memakainya.
#[implement(IMFSensorActivitiesReportCallback)]
struct Eye(Sender<Ask>);
impl IMFSensorActivitiesReportCallback_Impl for Eye_Impl {
    fn OnActivitiesReport(&self, report: Ref<IMFSensorActivitiesReport>) -> Result<()> {
        let mut all = vec![];
        unsafe {
            let report = report.ok()?;
            for i in 0..report.GetCount()? {
                let camera = report.GetActivityReport(i)?;
                for j in 0..camera.GetProcessCount()? {
                    let p = camera.GetProcessActivity(j)?;
                    if p.GetStreamingState()?.as_bool() {
                        all.push(p.GetProcessId()?);
                    }
                }
            }
        }
        let _ = self.0.send(Ask::Camera(all));
        Ok(())
    }
}

/// Satu mic, dengan sesi yang sedang didengarkan dan prosesnya.
struct Mic {
    manager: IAudioSessionManager2,
    volume: IAudioEndpointVolume,
    sessions: Vec<(IAudioSessionControl, u32)>,
    ear: IAudioSessionNotification,
}
impl Mic {
    fn open(device: &IMMDevice, ear: &IAudioSessionNotification) -> Result<Mic> {
        unsafe {
            let (manager, volume): (IAudioSessionManager2, IAudioEndpointVolume) = (device.Activate(CLSCTX_ALL, None)?, device.Activate(CLSCTX_ALL, None)?);
            manager.RegisterSessionNotification(ear)?;
            volume.RegisterControlChangeNotify(&ear.cast::<IAudioEndpointVolumeCallback>()?)?;
            let (events, sessions) = (ear.cast::<IAudioSessionEvents>()?, listed(&manager)?);
            sessions.iter().for_each(|s| _ = s.0.RegisterAudioSessionNotification(&events));
            Ok(Mic { manager, volume, sessions, ear: ear.clone() })
        }
    }
    fn used_by(&self) -> impl Iterator<Item = u32> {
        self.sessions.iter().filter(|s| active(&s.0)).map(|s| s.1)
    }
}
impl Drop for Mic {
    fn drop(&mut self) {
        unsafe {
            let _ = self.manager.UnregisterSessionNotification(&self.ear);
            if let Ok(v) = self.ear.cast::<IAudioEndpointVolumeCallback>() {
                let _ = self.volume.UnregisterControlChangeNotify(&v);
            }
            if let Ok(e) = self.ear.cast::<IAudioSessionEvents>() {
                self.sessions.iter().for_each(|s| _ = s.0.UnregisterAudioSessionNotification(&e));
            }
        }
    }
}

fn active(s: &IAudioSessionControl) -> bool {
    unsafe { s.GetState() }.is_ok_and(|s| s == AudioSessionStateActive)
}
fn listed(manager: &IAudioSessionManager2) -> Result<Vec<(IAudioSessionControl, u32)>> {
    unsafe {
        let all = manager.GetSessionEnumerator()?;
        Ok((0..all.GetCount()?).filter_map(|i| all.GetSession(i).ok()).filter_map(|s| Some((s.clone(), s.cast::<IAudioSessionControl2>().ok()?.GetProcessId().ok()?))).collect())
    }
}
fn devices(all: &IMMDeviceEnumerator, flow: EDataFlow) -> Vec<IMMDevice> {
    unsafe {
        let Ok(found) = all.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) else { return vec![] };
        (0..found.GetCount().unwrap_or(0)).filter_map(|i| found.Item(i).ok()).collect()
    }
}

/// Mematikan atau menghidupkan mic yang sedang dipakai, atau semuanya bila tidak ada yang memakainya.
fn mute(on: bool) -> bool {
    let Ok(all) = (unsafe { CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) }) else { return false };
    let (used, idle): (Vec<IMMDevice>, Vec<IMMDevice>) = devices(&all, eCapture).into_iter().partition(|d| {
        let sessions = unsafe { d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) }.and_then(|m| listed(&m));
        sessions.is_ok_and(|s| s.iter().any(|s| active(&s.0)))
    });
    let to = if used.is_empty() { idle } else { used };
    !to.is_empty() && to.iter().all(|d| unsafe { d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).and_then(|v| v.SetMute(on, std::ptr::null())) }.is_ok())
}

// ---------------------------------------------------------------- mengenali aplikasinya

/// Induk dan nama berkas semua proses.
fn processes() -> HashMap<u32, (u32, String)> {
    let mut all = HashMap::new();
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return all };
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(list, &mut p).is_ok();
        while more {
            let name = String::from_utf16_lossy(&p.szExeFile);
            all.insert(p.th32ProcessID, (p.th32ParentProcessID, name.trim_end_matches('\0').to_owned()));
            more = Process32NextW(list, &mut p).is_ok();
        }
        let _ = CloseHandle(list);
    }
    all
}
/// Berkas aplikasi pemilik proses ini. Yang dibuat dengan mesin Edge, misalnya Teams dan WhatsApp, dicari sampai ke program pembukanya.
fn host(process: u32, all: &mut Option<HashMap<u32, (u32, String)>>) -> String {
    let (mut at, mut path) = (process, path_of(process));
    for _ in 0..8 {
        if stem(&path) != "msedgewebview2" {
            break;
        }
        let Some((up, _)) = all.get_or_insert_with(processes).get(&at) else { break };
        (at, path) = (*up, path_of(*up));
    }
    // Program yang dilindungi, misalnya permainan dengan anticurang, hanya ketahuan nama berkasnya.
    if path.is_empty() { all.get_or_insert_with(processes).get(&at).map(|p| p.1.clone()).unwrap_or_default() } else { path }
}

/// Jendela paling atas milik aplikasi ini, yang tampak lebih dulu. Yang disembunyikan ke dekat jam tetap bisa ditekan tombolnya.
fn windows_of(path: &str) -> Vec<isize> {
    let (mut all, mut list, mut known) = (vec![], None, HashMap::new());
    appwindows::each(|w| {
        let hwnd = w.0 as isize;
        let process = appwindows::process_of(hwnd);
        if *known.entry(process).or_insert_with(|| host(process, &mut list) == path) && (appwindows::shown(hwnd) || !appwindows::title(hwnd).is_empty()) {
            all.push(hwnd);
        }
        true
    });
    all.sort_by_key(|w| !appwindows::shown(*w));
    all
}

// ---------------------------------------------------------------- tombol di aplikasi lain

struct Button {
    element: IUIAutomationElement,
    name: String,
    id: String,
    at: RECT,
    /// Menyala atau tidaknya, bila tombolnya berupa sakelar.
    on: Option<bool>,
}
struct Buttons(IUIAutomation2, IUIAutomationCondition, IUIAutomationCacheRequest);
impl Buttons {
    fn new() -> Result<Buttons> {
        unsafe {
            let ui: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_ALL)?;
            // Aplikasi yang macet tidak boleh menahan pertanyaannya terlalu lama.
            ui.SetConnectionTimeout(2000)?;
            ui.SetTransactionTimeout(3000)?;
            let (only, kept) = (ui.CreatePropertyCondition(UIA_ControlTypePropertyId, &UIA_ButtonControlTypeId.0.into())?, ui.CreateCacheRequest()?);
            for p in [UIA_NamePropertyId, UIA_AutomationIdPropertyId, UIA_BoundingRectanglePropertyId, UIA_ToggleToggleStatePropertyId] {
                kept.AddProperty(p)?;
            }
            Ok(Buttons(ui, only, kept))
        }
    }
    /// Semua tombol di jendela ini. Yang dibaca hanya nama tombolnya.
    fn of(&self, window: isize) -> Vec<Button> {
        let text = |t: Result<BSTR>| t.map_or(String::new(), |t| String::from_utf16_lossy(&t));
        unsafe {
            let found = self.0.ElementFromHandle(HWND(window as _)).and_then(|w| w.FindAllBuildCache(TreeScope_Descendants, &self.1, &self.2));
            let Ok(all) = found else { return vec![] };
            (0..all.Length().unwrap_or(0))
                .filter_map(|i| all.GetElement(i).ok())
                .map(|e| Button {
                    name: text(e.CachedName()),
                    id: text(e.CachedAutomationId()),
                    at: e.CachedBoundingRectangle().unwrap_or_default(),
                    on: e.GetCachedPropertyValueEx(UIA_ToggleToggleStatePropertyId, true).ok().and_then(|v| i32::try_from(&v).ok()).map(|v| v == ToggleState_On.0),
                    element: e,
                })
                .collect()
        }
    }
    fn all(&self, path: &str) -> Vec<Vec<Button>> {
        windows_of(path).into_iter().map(|w| self.of(w)).collect()
    }
}
impl Button {
    fn press(&self) -> bool {
        unsafe {
            let invoke = self.element.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId).and_then(|p| p.Invoke());
            invoke.or_else(|_| self.element.GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(UIA_LegacyIAccessiblePatternId)?.DoDefaultAction()).is_ok()
        }
    }
}

/// Tombol yang mengakhiri panggilannya, di antara tombol satu jendela.
fn ending<'a>(path: &str, all: &'a [Button]) -> Option<&'a Button> {
    let web = browser(path);
    all.iter().find(|b| ends(&b.name, &b.id) && (!web || about_calls(&b.name))).or_else(|| {
        // Discord berbahasa lain: tombolnya tepat di kanan tombol peredam bising, yang selalu menyebut nama Krisp.
        let krisp = all.iter().find(|b| b.name.contains("Krisp"))?.at;
        let beside = |b: &&Button| (b.at.top - krisp.top).abs() <= 3 && b.at.left >= krisp.right - 2 && b.at.left - krisp.right < krisp.bottom - krisp.top;
        all.iter().filter(beside).min_by_key(|b| b.at.left).filter(|_| stem(path).starts_with("discord"))
    })
}
/// Tombol mic milik aplikasinya; yang berupa sakelar lebih dipercaya.
fn mic_button<'a>(path: &str, all: &'a [Button]) -> Option<(&'a Button, bool)> {
    let web = browser(path);
    let mut found = all.iter().filter_map(|b| Some((b, hushed(&b.name, &b.id, b.on, web)?)));
    let first = found.next()?;
    Some(if first.0.on.is_some() { first } else { found.find(|f| f.0.on.is_some()).unwrap_or(first) })
}
fn halting(all: &[Button]) -> Option<&Button> {
    all.iter().find(|b| stops(&b.name))
}

/// Menekan tombolnya, lalu memastikan tombol itu memang hilang. Bila masih ada, dicoba yang berikutnya.
fn press(path: &str, find: impl Fn(&[Button]) -> Option<&Button>) -> bool {
    let Ok(ui) = Buttons::new() else { return false };
    let mut pressed = false;
    // Aplikasi seperti Discord baru menyiapkan daftar tombolnya setelah ditanya pertama kali, dan Zoom menanyakan lagi lewat menunya.
    for _ in 0..6 {
        let all = ui.all(path);
        // Yang namanya menyebut panggilan didahulukan: di Zoom, "Leave" membuka menu berisi "Leave meeting".
        let found = all.iter().filter_map(|w| find(w)).max_by_key(|b| about_calls(&b.name));
        match found {
            Some(b) => pressed |= b.press(),
            None if pressed => return true,
            None => {}
        }
        sleep(Duration::from_millis(600));
    }
    pressed && ui.all(path).iter().all(|w| find(w).is_none())
}

/// Mungkin bilah kecil "sedang membagikan layar", milik browser atau Zoom.
fn share_bar(hwnd: isize) -> bool {
    match appwindows::class_of(hwnd).as_str() {
        "ZPFloatToolbarClass" => true,
        // Menu dan keterangan browser juga melayang seperti ini, tetapi tanpa judul.
        "Chrome_WidgetWin_1" => appwindows::floating(hwnd) && !appwindows::title(hwnd).is_empty(),
        _ => false,
    }
}

/// Tombol berhenti di bilah milik browser.
fn bar_stop(mut all: Vec<Button>) -> Option<Button> {
    bar_button(all.iter().map(|b| b.name.as_str())).map(|i| all.swap_remove(i))
}

/// Mencoba menghentikannya di thread sendiri, karena aplikasinya bisa lama menjawab.
fn halt(what: Stop, link: Link, to: Sender<Ask>) {
    spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let done = match &what {
            Stop::Mic(on) => mute(*on),
            Stop::Own(w) => Buttons::new().is_ok_and(|ui| ui.all(&w.path).iter().find_map(|all| mic_button(&w.path, all).map(|b| b.0.press())).unwrap_or(false)),
            Stop::Call(w) => press(&w.path, |all| ending(&w.path, all)),
            Stop::Share(w) => {
                let bars = if browser(&w.path) { windows_of(&w.path).into_iter().filter(|h| share_bar(*h)).collect() } else { vec![] };
                let found = Buttons::new().ok().and_then(|ui| bars.into_iter().find_map(|h| bar_stop(ui.of(h))));
                found.map_or_else(|| press(&w.path, halting), |b| b.press())
            }
            Stop::Close(w) => close(&w.path),
        };
        let _ = to.send(Ask::Again);
        tell(&link, Heard::Tried(what, done));
    });
}
fn close(path: &str) -> bool {
    let mut list = None;
    let mut done = false;
    for (id, (_, name)) in processes() {
        // Nama berkasnya dibandingkan lebih dulu, supaya tidak semua proses harus dibuka.
        if stem(&name) == stem(path) && host(id, &mut list) == path {
            unsafe {
                if let Ok(p) = OpenProcess(PROCESS_TERMINATE, false, id) {
                    done |= TerminateProcess(p, 0).is_ok();
                    let _ = CloseHandle(p);
                }
            }
        }
    }
    done
}

// ---------------------------------------------------------------- pemantaunya

struct Watch {
    all: IMMDeviceEnumerator,
    ear: IAudioSessionNotification,
    mics: Vec<Mic>,
    camera: Vec<u32>,
    monitor: Option<IMFSensorActivityMonitor>,
    /// Berkas aplikasi tiap proses yang sedang dipantau, dan nama tiap aplikasinya.
    hosts: HashMap<u32, String>,
    names: HashMap<String, String>,
    encoders: Option<Encoders>,
    buttons: Option<Buttons>,
    /// Jawaban terakhir apakah aplikasi panggilannya sedang membagikan layar, dan kapan ditanyakan.
    asked: Option<(Instant, bool)>,
    /// Jendela kecil milik browser yang sudah diperiksa: benar bila memang bilah berbagi layar, dan berapa kali diperiksa.
    bars: HashMap<isize, (bool, u8)>,
    call: Option<Who>,
    /// Tombol mic di aplikasi panggilannya, atau kapan terakhir dicari bila belum ketemu.
    own: Option<IUIAutomationElement>,
    sought: Option<Instant>,
    /// Kapan terakhir dipastikan bahwa panggilannya masih ada walau mic-nya dilepas.
    alive: Option<Instant>,
}

impl Watch {
    fn new(to: Sender<Ask>) -> Result<Watch> {
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let ear: IAudioSessionNotification = Ear(to.clone()).into();
            // Di komputer tanpa layanan suara ini gagal, tetapi kamera dan layar yang dibagikan tetap bisa dipantau.
            let _ = all.RegisterEndpointNotificationCallback(&ear.cast::<IMMNotificationClient>()?);
            let eye: IMFSensorActivitiesReportCallback = Eye(to).into();
            let monitor = MFStartup(MF_VERSION, MFSTARTUP_LITE).and_then(|_| MFCreateSensorActivityMonitor(&eye)).and_then(|m| m.Start().map(|_| m)).ok();
            Ok(Watch { all, ear, mics: vec![], camera: vec![], monitor, hosts: HashMap::new(), names: HashMap::new(), encoders: None, buttons: None, asked: None, bars: HashMap::new(), call: None, own: None, sought: None, alive: None })
        }
    }
    fn listen(&mut self) {
        self.mics.clear();
        self.mics = devices(&self.all, eCapture).iter().filter_map(|d| Mic::open(d, &self.ear).ok()).collect();
    }

    /// Aplikasi milik proses-proses ini, tanpa yang berulang dan tanpa KCG Notch sendiri.
    fn who(&mut self, ids: &[u32], list: &mut Option<HashMap<u32, (u32, String)>>) -> Vec<Who> {
        let mut all: Vec<Who> = vec![];
        for id in ids.iter().filter(|i| **i != 0 && **i != std::process::id()) {
            let path = self.hosts.entry(*id).or_insert_with(|| host(*id, list)).clone();
            if path.is_empty() || all.iter().any(|w| w.path == path) {
                continue;
            }
            let name = self.names.entry(path.clone()).or_insert_with(|| Some(describe(&path)).filter(|n| !n.is_empty()).unwrap_or_else(|| stem(&path))).clone();
            all.push(Who { name, path });
        }
        all
    }
    fn look(&mut self) -> Live {
        let mut list = None;
        let talking: Vec<u32> = self.mics.iter().flat_map(Mic::used_by).collect();
        let camera = self.camera.clone();
        // Nomor proses bisa dipakai lagi oleh program lain, jadi yang sudah berhenti tidak diingat.
        self.hosts.retain(|id, _| talking.contains(id) || camera.contains(id));
        let used = self.mics.iter().filter(|m| m.used_by().next().is_some());
        let muted = !talking.is_empty() && used.fold(true, |all, m| all && unsafe { m.volume.GetMute() }.is_ok_and(|m| m.as_bool()));
        let (mic, camera) = (self.who(&talking, &mut list), self.who(&camera, &mut list));
        let sounding: Vec<u32> = if mic.iter().any(|w| calling(&w.path, true) != calling(&w.path, false)) {
            devices(&self.all, eRender).iter().filter_map(|d| unsafe { d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) }.ok()).filter_map(|m| listed(&m).ok()).flatten().filter(|s| active(&s.0)).map(|s| s.1).collect()
        } else {
            vec![]
        };
        let heard: Vec<String> = sounding.iter().map(|id| host(*id, &mut list)).collect();
        // Selama mic-nya masih dipakai, jeda bicara tidak dianggap akhir panggilan.
        let mut now = mic.iter().find(|w| self.call.as_ref() == Some(w) || calling(&w.path, heard.contains(&w.path))).cloned();
        if now.is_none()
            && let Some(w) = self.call.clone()
            && self.still(&w.path)
        {
            // Sebagian aplikasi melepas mic-nya selama dimatikan dari dalam, padahal panggilannya masih berjalan.
            now = Some(w);
        }
        if now != self.call {
            (self.call, self.asked, self.own, self.sought, self.alive) = (now, None, None, None, None);
        }
        if self.call.is_none() {
            // Penghitung GPU dan pembaca tombolnya beberapa megabita, jadi hanya disimpan selama ada panggilan.
            (self.encoders, self.buttons) = (None, None);
        }
        let (share, hushed) = (self.shared(&camera, &mut list), self.own_mute());
        Live { mic, muted, hushed, camera, call: self.call.clone(), share }
    }
    fn ui(&mut self) -> Option<&Buttons> {
        if self.buttons.is_none() {
            self.buttons = Buttons::new().ok();
        }
        self.buttons.as_ref()
    }
    /// Panggilan yang mic-nya dilepas masih berjalan selama tombol untuk mengakhirinya ada.
    fn still(&mut self, path: &str) -> bool {
        if self.alive.is_some_and(|t| t.elapsed() < Duration::from_secs(4)) {
            return true;
        }
        let found = self.ui().is_some_and(|ui| windows_of(path).into_iter().any(|w| ending(path, &ui.of(w)).is_some()));
        self.alive = found.then(Instant::now);
        found
    }
    /// Mic-nya dimatikan di dalam aplikasinya sendiri. Setelah tombolnya ketemu, cukup tombol itu yang dilihat.
    fn own_mute(&mut self) -> bool {
        let Some(call) = self.call.clone() else { return false };
        let web = browser(&call.path);
        if let Some(b) = &self.own {
            let now = unsafe {
                let on = b.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId).and_then(|p| p.CurrentToggleState()).ok().map(|s| s == ToggleState_On);
                b.CurrentName().ok().and_then(|n| hushed(&String::from_utf16_lossy(&n), "", on, web))
            };
            if let Some(now) = now {
                return now;
            }
            self.own = None;
        }
        if self.sought.is_some_and(|t| t.elapsed() < Duration::from_secs(20)) {
            return false;
        }
        self.sought = Some(Instant::now());
        let Some(ui) = self.ui() else { return false };
        let found = windows_of(&call.path).into_iter().find_map(|w| mic_button(&call.path, &ui.of(w)).map(|b| (b.0.element.clone(), b.1)));
        let now = found.as_ref().is_some_and(|f| f.1);
        self.own = found.map(|f| f.0);
        now
    }
    /// Apakah aplikasinya menampilkan tombol untuk berhenti berbagi. None bila tombolnya tidak dikenal, misalnya karena bahasanya lain.
    fn ask(&mut self, path: &str) -> Option<bool> {
        let ui = self.ui()?;
        // Tombol berhenti berbagi selalu sejendela dengan tombol mengakhiri panggilan.
        windows_of(path).into_iter().find_map(|w| {
            let all = ui.of(w);
            if halting(&all).is_some() { Some(true) } else { all.iter().any(|b| ends(&b.name, &b.id)).then_some(false) }
        })
    }
    /// Gambar-dalam-gambar dan jendela kecil lain milik browser melayang seperti bilahnya juga, jadi tombolnya diperiksa sekali.
    fn real_bar(&mut self, hwnd: isize) -> bool {
        let (known, times) = self.bars.get(&hwnd).copied().unwrap_or_default();
        // Yang baru muncul kadang belum siap ditanya.
        if known || times >= 3 {
            return known;
        }
        let now = self.ui().is_some_and(|ui| bar_stop(ui.of(hwnd)).is_some());
        self.bars.insert(hwnd, (now, times + 1));
        now
    }
    fn shared(&mut self, camera: &[Who], list: &mut Option<HashMap<u32, (u32, String)>>) -> Option<Who> {
        let mut small = vec![];
        appwindows::each(|w| {
            let hwnd = w.0 as isize;
            if appwindows::shown(hwnd) && share_bar(hwnd) {
                small.push(hwnd);
            }
            true
        });
        self.bars.retain(|h, _| small.contains(h));
        for hwnd in small {
            let Some(w) = self.who(&[appwindows::process_of(hwnd)], list).pop() else { continue };
            if stem(&w.path) == "zoom" || browser(&w.path) && self.real_bar(hwnd) {
                return Some(w);
            }
        }
        // Aplikasi panggilan yang lain tidak punya jendela khusus, tetapi mengirim gambar berarti menyandikan video.
        let call = self.call.clone().filter(|c| !browser(&c.path))?;
        let busy = self.encoders.get_or_insert_with(Encoders::new).read();
        if !busy.iter().any(|id| host(*id, list) == call.path) {
            self.asked = None;
            return None;
        }
        // Kamera dan rekaman klip juga disandikan, jadi aplikasinya ditanya sesekali apakah ada tombol untuk berhenti berbagi.
        let filmed = camera.contains(&call);
        let sharing = match self.asked {
            Some((at, last)) if at.elapsed() < Duration::from_secs(if filmed { 6 } else if last { 30 } else { 10 }) => last,
            _ => {
                let now = self.ask(&call.path).unwrap_or(!filmed);
                self.asked = Some((Instant::now(), now));
                now
            }
        };
        sharing.then_some(call)
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.mics.clear();
        unsafe {
            if let Ok(e) = self.ear.cast::<IMMNotificationClient>() {
                let _ = self.all.UnregisterEndpointNotificationCallback(&e);
            }
            if let Some(m) = self.monitor.take() {
                let _ = m.Stop();
            }
            let _ = MFShutdown();
        }
    }
}

/// Mulai memantau sampai diminta berhenti. Yang berganti dikabarkan lewat `link`.
pub fn watch(link: Link) -> Sender<Ask> {
    let (to, from) = channel();
    let me = to.clone();
    spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let Ok(mut w) = Watch::new(me.clone()) else { return };
        w.listen();
        let mut last = Live::default();
        loop {
            let now = w.look();
            if now != last {
                tell(&link, Heard::Now(now.clone()));
                last = now;
            }
            // Mic dan kamera dikabarkan Windows. Hanya layar yang dibagikan yang perlu diperiksa sendiri, lebih sering selama ada panggilan.
            let pause = Duration::from_secs(if last.call.is_some() { 2 } else { 4 });
            let mut next = match from.recv_timeout(pause) {
                Ok(a) => Some(a),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            // Beberapa kabar biasanya datang bersamaan.
            let mut renew = false;
            while let Some(a) = next {
                match a {
                    Ask::Changed => {}
                    Ask::Devices => renew = true,
                    Ask::Camera(all) => w.camera = all,
                    Ask::Stop(what) => halt(what, link.clone(), me.clone()),
                    Ask::Again => (w.asked, w.alive) = (None, None),
                    Ask::Quit => return,
                }
                next = from.recv_timeout(Duration::from_millis(60)).ok();
            }
            if renew {
                w.listen();
            }
        }
    });
    to
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Dipakai uji/siaran.ps1 untuk halaman rapat contohnya. Tombolnya ditekan sungguhan, jadi hanya berjalan bila browsernya disebut.
    #[test]
    #[ignore = "menekan tombol di browser yang sedang terbuka"]
    fn panggilan_di_browser_bisa_diakhiri() {
        let path = std::env::var("KCGNOTCH_BROWSER").expect("KCGNOTCH_BROWSER berisi letak browsernya");
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        assert!(press(&path, |all| ending(&path, all)), "tombolnya tidak ditemukan");
    }

    /// Hanya membaca: siapa yang memakai mic dan kamera di komputer ini, dan apakah tombol hentinya terbaca. Tidak ada yang ditekan.
    #[test]
    #[ignore = "melihat keadaan komputer ini yang sebenarnya"]
    fn keadaan_sekarang() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let memory = || unsafe {
            use windows::Win32::System::{ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX}, Threading::GetCurrentProcess};
            let mut m = PROCESS_MEMORY_COUNTERS_EX { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
            let _ = GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut m).cast(), m.cb);
            format!("{:.1} MB, milik sendiri {:.1} MB", m.WorkingSetSize as f64 / 1e6, m.PrivateUsage as f64 / 1e6)
        };
        println!("sebelum: {}", memory());
        let (to, from) = channel();
        let mut w = Watch::new(to).unwrap();
        println!("pemantau kamera: {}, {}", w.monitor.is_some(), memory());
        let time = Instant::now();
        w.listen();
        println!("{} mic, {:?}", w.mics.len(), time.elapsed());
        sleep(Duration::from_millis(400));
        while let Ok(a) = from.try_recv() {
            if let Ask::Camera(all) = a {
                println!("laporan kamera pertama: {all:?}");
                w.camera = all;
            }
        }
        for _ in 0..3 {
            let time = Instant::now();
            let now = w.look();
            println!("{now:#?}\n{:?}, {}", time.elapsed(), memory());
            sleep(Duration::from_millis(1100));
        }
        if let Some(c) = w.call.clone() {
            let ui = Buttons::new().unwrap();
            let all = ui.all(&c.path);
            println!("{} jendela, tombol berhenti berbagi: {:?}", all.len(), all.iter().filter_map(|w| halting(w)).map(|b| &b.name).collect::<Vec<_>>());
            println!("tombol mic: {:?}", all.iter().filter_map(|w| mic_button(&c.path, w)).map(|b| (&b.0.name, b.0.on, b.1)).collect::<Vec<_>>());
            println!("tombol akhiri: {:?}", all.iter().filter_map(|w| ending(&c.path, w)).map(|b| &b.name).collect::<Vec<_>>());
            let other = all.iter().filter_map(|w| {
                let k = w.iter().find(|b| b.name.contains("Krisp"))?.at;
                w.iter().filter(|b| (b.at.top - k.top).abs() <= 3 && b.at.left >= k.right - 2 && b.at.left - k.right < k.bottom - k.top).min_by_key(|b| b.at.left).map(|b| &b.name)
            });
            println!("di kanan Krisp: {:?}", other.collect::<Vec<_>>());
        }
    }
}
