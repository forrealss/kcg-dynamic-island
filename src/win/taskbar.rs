//! Taskbar Windows: dibaca, disembunyikan selama KCG Notch berjalan, dan ditampilkan lagi.
//!
//! Yang memulihkannya ada tiga lapis: KCG Notch sendiri saat berhenti, proses penjaga bila KCG Notch jatuh atau dihentikan
//! paksa, dan RunOnce bila komputer mati mendadak. Nama penandanya sama dengan versi C#, jadi kedua versi yang
//! berjalan bersamaan tidak saling mengembalikan taskbar.
use crate::lang::t;
use std::{
    io::Write,
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::Child,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering},
    },
    thread::sleep,
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::*,
        System::{
            Registry::*,
            Threading::*,
        },
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
            Shell::{ABM_GETSTATE, ABM_SETSTATE, APPBARDATA, SHAppBarMessage},
            WindowsAndMessaging::*,
        },
    },
    core::{HSTRING, PCWSTR, PWSTR, w},
};

/// Cara KCG Notch menjalankan dirinya sendiri tanpa tampilan.
pub const WATCH: &str = "--jaga-taskbar";
pub const RECOVER: &str = "--pulihkan-taskbar";

const RUN_ONCE: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\RunOnce");
const OWNER: PCWSTR = w!(r"Local\Lekuk.Taskbar.Pemilik");
const TURN: PCWSTR = w!(r"Local\Lekuk.Taskbar.Giliran");

// ---------------------------------------------------------------- taskbarnya sendiri

/// Taskbar layar utama lebih dulu, lalu layar lain. Kosong bila Explorer sedang dimulai ulang.
pub fn windows() -> Vec<HWND> {
    let mut found = vec![];
    for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut at = None;
        while let Ok(hwnd) = unsafe { FindWindowExW(None, at, class, PCWSTR::null()) } {
            found.push(hwnd);
            at = Some(hwnd);
        }
    }
    found
}
fn shown(hwnd: HWND) -> bool {
    unsafe { IsWindowVisible(hwnd).as_bool() }
}
pub fn visible() -> bool {
    windows().into_iter().any(shown)
}
fn data() -> APPBARDATA {
    APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: windows().first().copied().unwrap_or_default(), ..Default::default() }
}
/// Pilihan "sembunyikan taskbar secara otomatis" di Windows.
pub fn auto_hide() -> bool {
    unsafe { SHAppBarMessage(ABM_GETSTATE, &mut data()) & 1 != 0 }
}
fn set_auto_hide(on: bool) {
    unsafe { SHAppBarMessage(ABM_SETSTATE, &mut APPBARDATA { lParam: LPARAM(if on { 1 } else { 2 }), ..data() }) };
}
fn show(on: bool) {
    // Tidak menunggu: Explorer yang sedang sibuk tidak boleh ikut menghentikan KCG Notch.
    for hwnd in windows() {
        if on {
            unfade(hwnd);
        }
        let _ = unsafe { ShowWindowAsync(hwnd, if on { SW_SHOWNA } else { SW_HIDE }) };
    }
}
fn style(hwnd: HWND) -> isize {
    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) }
}
/// Membuat taskbar tembus pandang, untuk memunculkannya tanpa terlihat.
fn fade(hwnd: HWND) {
    unsafe {
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style(hwnd) | WS_EX_LAYERED.0 as isize);
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 0, LWA_ALPHA);
    }
}
/// Hanya mengubah taskbar yang dibuat tembus pandang oleh KCG Notch, bukan oleh aplikasi penghias taskbar.
fn unfade(hwnd: HWND) {
    let (s, layered) = (style(hwnd), WS_EX_LAYERED.0 as isize);
    let (mut alpha, mut flags) = (255u8, LAYERED_WINDOW_ATTRIBUTES_FLAGS(0));
    unsafe {
        if s & layered == 0 || GetLayeredWindowAttributes(hwnd, None, Some(&mut alpha), Some(&mut flags)).is_err() || flags.0 & LWA_ALPHA.0 == 0 || alpha != 0 {
            return;
        }
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, s & !layered);
    }
}
fn explorer() -> u32 {
    let mut process = 0;
    if let Some(hwnd) = windows().first() {
        unsafe { GetWindowThreadProcessId(*hwnd, Some(&mut process)) };
    }
    process
}
/// Menyembunyikan taskbar beserta tempatnya; tanpa sembunyi otomatis, tempatnya tetap kosong.
fn push_down() {
    show(false);
    set_auto_hide(true);
    show(false);
}

// ---------------------------------------------------------------- catatan keadaan aslinya

/// Keadaan asli taskbar, ditulis ke disk sebelum diubah. Selama catatan ini ada, taskbar sedang disembunyikan KCG Notch.
struct Record(PathBuf);

impl Record {
    fn file(&self) -> PathBuf {
        self.0.join("taskbar-asli.txt")
    }
    /// Pilihan sembunyi otomatis yang asli; None bila tidak ada catatan.
    fn read(&self) -> Option<bool> {
        match std::fs::read(self.file()) {
            Ok(text) => Some(text.first() == Some(&b'1')),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(_) => Some(false),
        }
    }
    fn save(&self, auto_hide: bool) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.0)?;
        let mut f = std::fs::File::create(self.file())?;
        f.write_all(if auto_hide { b"1" } else { b"0" })?;
        f.sync_all() // sampai ke disk, bukan hanya ke memori
    }
    /// Tanda seru: Windows baru menghapus perintahnya setelah selesai dijalankan. Tiap folder data punya namanya sendiri.
    fn prefix(&self) -> String {
        let hash = self.0.to_string_lossy().to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
        format!("!HanzDeckRust.Taskbar.{:08X}", hash as u32 ^ (hash >> 32) as u32)
    }
    /// Mendaftarkan pemulihan yang dijalankan Windows saat masuk berikutnya, untuk keadaan seperti listrik padam.
    /// Windows menghapus perintah yang sudah dijalankan, jadi tiap kali dipakai nama yang baru.
    fn register(&self) -> bool {
        let Ok(exe) = std::env::current_exe() else { return false };
        let folder = self.0.to_string_lossy();
        // Garis miring sebelum tanda kutip harus dobel.
        let command = format!("\"{}\" {RECOVER} \"{folder}{}\"", exe.display(), if folder.ends_with('\\') { "\\" } else { "" });
        let (name, wide) = (format!("{}.{}", self.prefix(), std::process::id()), command.encode_utf16().chain([0]).collect::<Vec<u16>>());
        let done = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, RUN_ONCE, &HSTRING::from(&name), REG_SZ.0, Some(wide.as_ptr().cast()), wide.len() as u32 * 2) };
        if done.is_ok() {
            self.forget(&name);
        }
        done.is_ok()
    }
    /// Menghapus semua perintah pemulihan, kecuali yang bernama `but`.
    fn forget(&self, but: &str) {
        let (mut key, prefix) = (HKEY::default(), self.prefix());
        unsafe {
            if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_ONCE, None, KEY_READ, &mut key).is_err() {
                return;
            }
            let mut names = vec![];
            for i in 0.. {
                let (mut text, mut n) = ([0u16; 512], 512);
                if RegEnumValueW(key, i, Some(PWSTR(text.as_mut_ptr())), &mut n, None, None, None, None).is_err() {
                    break;
                }
                names.push(String::from_utf16_lossy(&text[..n as usize]));
            }
            let _ = RegCloseKey(key);
            for name in names.iter().filter(|n| n.starts_with(&prefix) && *n != but) {
                let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_ONCE, &HSTRING::from(name));
            }
        }
    }
    /// Mengembalikan taskbar seperti semula. Aman dipanggil berulang. `known` keadaan aslinya bila catatannya hilang.
    /// Salah bila belum bisa dikembalikan; catatannya tetap disimpan untuk dicoba lagi.
    fn restore(&self, known: Option<bool>) -> bool {
        let Some(original) = self.read().or(known) else { return true };
        for _ in 0..40 {
            if !windows().is_empty() {
                break;
            }
            sleep(Duration::from_millis(500));
        }
        // Explorer bisa memproses perintah pertama terlambat.
        for _ in 0..20 {
            set_auto_hide(original);
            show(true);
            if visible() && auto_hide() == original {
                let _ = std::fs::remove_file(self.file());
                self.forget("");
                return true;
            }
            sleep(Duration::from_millis(100));
        }
        false
    }
}

/// Tanda bahwa proses ini yang menyembunyikan taskbar. Hilang sendiri bila prosesnya berhenti.
struct Claim(isize);
impl Claim {
    fn take() -> Option<Claim> {
        unsafe {
            let event = CreateEventW(None, true, false, OWNER).ok()?;
            let first = GetLastError() != ERROR_ALREADY_EXISTS;
            let mine = Claim(event.0 as isize);
            first.then_some(mine)
        }
    }
    fn taken() -> bool {
        unsafe { OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, OWNER) }.map(|h| unsafe { CloseHandle(h) }).is_ok()
    }
}
impl Drop for Claim {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(HANDLE(self.0 as *mut _)) };
    }
}

/// Satu proses pada satu waktu: penjaga lama bisa masih memulihkan saat KCG Notch yang baru mulai menyembunyikan.
fn in_turn<T>(work: impl FnOnce() -> T) -> T {
    unsafe {
        let turn = CreateMutexW(None, false, TURN);
        let mine = turn.as_ref().is_ok_and(|t| matches!(WaitForSingleObject(*t, 30_000), WAIT_OBJECT_0 | WAIT_ABANDONED));
        let out = work();
        if let Ok(t) = turn {
            if mine {
                let _ = ReleaseMutex(t);
            }
            let _ = CloseHandle(t);
        }
        out
    }
}

/// Mengembalikan taskbar saat KCG Notch dihapus; salah bila belum bisa.
pub fn undo(folder: &Path) -> bool {
    cfg!(test) || in_turn(|| Record(folder.to_owned()).restore(None))
}

// ---------------------------------------------------------------- menyembunyikan dan mengembalikan

#[derive(Default)]
struct State {
    original: Option<bool>,
    claim: Option<Claim>,
    /// Nomor proses penjaganya.
    keeper: Option<Child>,
}

static STATE: Mutex<State> = Mutex::new(State { original: None, claim: None, keeper: None });
/// Yang diminta pengaturan, dan keadaannya sekarang. Perintah yang menumpuk selalu berakhir di permintaan terakhir.
static WANTED: AtomicBool = AtomicBool::new(false);
static HIDDEN: AtomicBool = AtomicBool::new(false);
/// Taskbarnya sedang dimunculkan sebentar tanpa terlihat.
static REACHING: AtomicBool = AtomicBool::new(false);
static EXPLORER: AtomicU32 = AtomicU32::new(0);
static HOOK: AtomicIsize = AtomicIsize::new(0);

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}
pub fn hidden() -> bool {
    HIDDEN.load(Ordering::Relaxed)
}
/// Dicatat di thread utama sebelum `settle` dijalankan di latar.
pub fn want(hide: bool) {
    WANTED.store(hide, Ordering::SeqCst);
}
/// Menjalankan permintaan terakhir. Menunggu Explorer, jadi dipanggil dari thread latar. Galatnya alasan untuk pengguna.
pub fn settle(folder: &Path) -> Result<(), String> {
    if cfg!(test) {
        return Ok(());
    }
    let mut s = state();
    let record = Record(folder.to_owned());
    if !WANTED.load(Ordering::SeqCst) {
        s.show(&record);
        return Ok(());
    }
    if hidden() {
        return Ok(());
    }
    // Saat baru masuk Windows, Explorer bisa lebih lambat daripada KCG Notch.
    for _ in 0..240 {
        if !windows().is_empty() || !WANTED.load(Ordering::SeqCst) {
            break;
        }
        sleep(Duration::from_millis(500));
    }
    if windows().is_empty() {
        return Err(t("Taskbar Windows tidak ditemukan."));
    }
    s.claim = Claim::take();
    if s.claim.is_none() {
        return Err(t("Taskbar sudah disembunyikan oleh KCG Notch lain yang sedang berjalan."));
    }
    let done = in_turn(|| s.hide(&record));
    if done.is_err() {
        s.claim = None;
    }
    done
}

impl State {
    fn hide(&mut self, record: &Record) -> Result<(), String> {
        // Catatan lama berarti pemulihan sebelumnya belum sempat berjalan; keadaan aslinya jangan ditimpa.
        self.original = record.read();
        let noted = match self.original {
            Some(_) => true,
            None => {
                let now = auto_hide();
                self.original = Some(now);
                record.save(now).is_ok()
            }
        };
        if !noted || !record.register() {
            record.restore(self.original);
            return Err(t("Keadaan asli taskbar tidak bisa dicatat, jadi taskbar tidak disembunyikan."));
        }
        if !self.start_keeper(record) {
            record.restore(self.original);
            return Err(t("Penjaga taskbar tidak bisa dijalankan, jadi taskbar tidak disembunyikan."));
        }
        HIDDEN.store(true, Ordering::SeqCst);
        push_down();
        Ok(())
    }

    fn show(&mut self, record: &Record) {
        // Juga memulihkan sisa dari proses sebelumnya yang tidak sempat dibereskan, kecuali KCG Notch lain sedang memakainya.
        if !HIDDEN.swap(false, Ordering::SeqCst) {
            if record.read().is_some() && !Claim::taken() {
                in_turn(|| record.restore(None));
            }
            return;
        }
        let original = self.original;
        let restored = in_turn(|| record.restore(original));
        self.claim = None;
        // Penjaganya dihentikan setelah taskbar pulih. Bila belum bisa, dialah yang melanjutkannya.
        if let (true, Some(mut keeper)) = (restored, self.keeper.take()) {
            let _ = keeper.kill();
            let _ = keeper.wait();
        }
    }

    fn start_keeper(&mut self, record: &Record) -> bool {
        let me = std::process::id();
        let Ok(exe) = std::env::current_exe() else { return false };
        unsafe {
            let Ok(ready) = CreateEventW(None, true, false, &HSTRING::from(ready_name(me))) else { return false };
            let _ = ResetEvent(ready);
            let mut command = std::process::Command::new(exe);
            command.arg(WATCH).arg(me.to_string()).arg(&record.0).arg(if self.original == Some(true) { "1" } else { "0" });
            if let Some(root) = std::env::var_os("SystemRoot") {
                command.current_dir(Path::new(&root).join("System32"));
            }
            let child = command.creation_flags(CREATE_NO_WINDOW.0).spawn();
            let started = child.is_ok() && WaitForSingleObject(ready, 8000) == WAIT_OBJECT_0;
            let _ = CloseHandle(ready);
            let Ok(mut child) = child else { return false };
            if !started {
                let _ = child.kill();
                return false;
            }
            follow(&child, record.0.clone());
            self.keeper = Some(child);
        }
        true
    }
}

/// Penjaganya bisa dihentikan orang: diganti, atau taskbarnya dikembalikan.
fn follow(child: &Child, folder: PathBuf) {
    let (id, mut copy) = (child.id(), HANDLE::default());
    let source = HANDLE(child.as_raw_handle());
    unsafe {
        let me = GetCurrentProcess();
        if DuplicateHandle(me, source, me, &mut copy, 0, false, DUPLICATE_SAME_ACCESS).is_err() {
            return;
        }
    }
    let copy = copy.0 as isize;
    let _ = std::thread::Builder::new().stack_size(128 * 1024).spawn(move || {
        let handle = HANDLE(copy as *mut _);
        unsafe {
            WaitForSingleObject(handle, INFINITE);
            let _ = CloseHandle(handle);
        }
        let mut s = state();
        let record = Record(folder);
        if hidden() && s.keeper.as_ref().is_some_and(|k| k.id() == id) && !s.start_keeper(&record) {
            s.show(&record);
        }
    });
}
fn ready_name(process: u32) -> String {
    format!(r"Local\HanzDeckRust.Penjaga.{process}")
}

/// Menjalankan sesuatu yang memerlukan isi taskbar. Isinya kosong selama tersembunyi, jadi taskbarnya dimunculkan sebentar
/// dalam keadaan tembus pandang. Dipanggil dari thread latar, langsung setelah pengguna mengeklik.
pub fn reach<T>(work: impl FnOnce() -> T) -> T {
    let _keep = state();
    let main = windows().first().copied();
    let Some(main) = main.filter(|_| hidden() && !cfg!(test)) else { return work() };
    let before = style(main);
    REACHING.store(true, Ordering::SeqCst);
    fade(main);
    unsafe {
        let _ = ShowWindowAsync(main, SW_SHOWNA);
        for _ in 0..40 {
            if shown(main) {
                break;
            }
            sleep(Duration::from_millis(10));
        }
        let _ = SetForegroundWindow(main); // taskbar yang bersembunyi otomatis baru mengisi dirinya saat dipakai
    }
    let out = work();
    REACHING.store(false, Ordering::SeqCst);
    show(false);
    // Explorer bisa memunculkannya sekali lagi; warnanya baru dikembalikan setelah benar-benar tersembunyi.
    let mut gone = 0;
    for _ in 0..16 {
        sleep(Duration::from_millis(50));
        gone = if shown(main) { 0 } else { gone + 1 };
        if gone >= 3 {
            break;
        }
    }
    unfade(main);
    unsafe { SetWindowLongPtrW(main, GWL_EXSTYLE, before) };
    out
}

/// Dipanggil tiap detik dari thread utama; pengawasnya memakai antrean pesan thread itu.
/// Explorer memunculkan taskbar lagi pada keadaan tertentu, misalnya setelah dimulai ulang.
pub fn keep() {
    if !hidden() || cfg!(test) {
        return unhook();
    }
    let now = explorer();
    if now != 0 && now != EXPLORER.load(Ordering::Relaxed) {
        unhook();
        EXPLORER.store(now, Ordering::Relaxed);
        extern "system" fn appeared(_: HWINEVENTHOOK, _: u32, hwnd: HWND, object: i32, _: i32, _: u32, _: u32) {
            if object == 0 && hidden() && !REACHING.load(Ordering::SeqCst) && windows().contains(&hwnd) {
                show(false);
            }
        }
        let hook = unsafe { SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(appeared), now, 0, WINEVENT_OUTOFCONTEXT) };
        HOOK.store(hook.0 as isize, Ordering::Relaxed);
        std::thread::spawn(|| {
            let _keep = state();
            if hidden() {
                push_down();
            }
        });
    } else if !REACHING.load(Ordering::SeqCst) && visible() {
        show(false);
    }
}
fn unhook() {
    let hook = HOOK.swap(0, Ordering::Relaxed);
    if hook != 0 {
        let _ = unsafe { UnhookWinEvent(HWINEVENTHOOK(hook as *mut _)) };
    }
    EXPLORER.store(0, Ordering::Relaxed);
}

/// Saat KCG Notch ditutup: kembali seperti semula sebelum prosesnya berhenti.
pub fn leave(folder: &Path) {
    unhook();
    want(false);
    let _ = settle(folder);
}

// ---------------------------------------------------------------- mode tanpa tampilan

/// Isi proses penjaga: menunggu KCG Notch berhenti, lalu memulihkan taskbar bila belum pulih.
pub fn watch(process: u32, folder: &Path, original: bool) {
    unsafe {
        if let Ok(main) = OpenProcess(PROCESS_SYNCHRONIZE, false, process) {
            if let Ok(ready) = OpenEventW(EVENT_MODIFY_STATE, false, &HSTRING::from(ready_name(process))) {
                let _ = SetEvent(ready);
                let _ = CloseHandle(ready);
            }
            WaitForSingleObject(main, INFINITE);
            let _ = CloseHandle(main);
        }
    }
    let record = Record(folder.to_owned());
    for _ in 0..90 {
        // Explorer bisa ikut dihentikan, lalu baru dijalankan lagi beberapa menit kemudian.
        for _ in 0..20 {
            if !windows().is_empty() {
                break;
            }
            sleep(Duration::from_secs(1));
        }
        // KCG Notch yang baru sudah mengurusnya, atau sudah pulih.
        if in_turn(|| Claim::taken() || record.restore(Some(original))) {
            break;
        }
    }
}

/// Pemulihan setelah komputer mati mendadak. Bila KCG Notch ikut berjalan lagi (`running`), urusannya diserahkan ke sana.
pub fn recover(folder: &Path, running: impl Fn() -> bool) {
    for i in 0..40 {
        if running() {
            return;
        }
        if i >= 20 && !windows().is_empty() {
            break;
        }
        sleep(Duration::from_secs(1));
    }
    in_turn(|| Claim::taken() || Record(folder.to_owned()).restore(None));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catatan_keadaan_asli() {
        let folder = std::env::temp_dir().join(format!("kcgnotch-taskbar-{}", std::process::id()));
        let r = Record(folder.clone());
        assert_eq!(r.read(), None);
        for on in [true, false] {
            r.save(on).unwrap();
            assert_eq!(r.read(), Some(on));
        }
        assert!(r.prefix().starts_with("!HanzDeckRust.Taskbar.") && r.prefix() != Record(folder.join("lain")).prefix());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn di_tes_taskbar_tidak_pernah_disentuh() {
        want(true);
        assert!(settle(Path::new("tidak ada")).is_ok() && !hidden());
        keep();
        want(false);
        assert_eq!(reach(|| 7), 7);
    }

    #[test]
    #[ignore = "hanya membaca taskbar laptop ini"]
    fn taskbar_terbaca() {
        println!("{} taskbar, tampak {}, sembunyi otomatis {}", windows().len(), visible(), auto_hide());
        assert!(!windows().is_empty() && explorer() != 0);
    }
}
