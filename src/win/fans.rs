//! Pembaca putaran kipas: layanan Windows kecil terpisah, karena firmware laptop hanya terbuka untuk administrator.
//!
//! Layanannya salinan program ini sendiri di Program Files, dijalankan Windows dengan argumen `--sensor`. Ia hanya mengirim
//! satu baris angka kepada siapa pun yang membuka salurannya, lalu menutupnya. Salurannya satu arah: tidak ada perintah
//! atau data dari luar yang dibaca, karena layanan ini berjalan dengan hak penuh.
use super::{firmware::Fans, wallpaper::taken};
use crate::core::hardware::FanReading;
use std::{
    path::PathBuf,
    sync::atomic::{AtomicIsize, Ordering},
    thread::sleep,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        Security::{
            Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1},
            PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES,
        },
        Storage::FileSystem::*,
        System::{
            Com::{COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoInitializeEx},
            IO::{CancelIoEx, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED},
            Pipes::*,
            Registry::*,
            Services::*,
            Threading::{GetExitCodeProcess, INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
        },
        UI::{
            Shell::{FOLDERID_ProgramFiles, IsUserAnAdmin, KF_FLAG_DEFAULT, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, SHGetKnownFolderPath, ShellExecuteExW},
            WindowsAndMessaging::SW_HIDE,
        },
    },
    core::*,
};

/// Nama layanan dan salurannya. Berbeda dari milik versi C#, supaya keduanya bisa terpasang bersama.
const NAME: &str = "HanzDeckRustSensor";
/// Layanan milik versi C#; bila sudah ada cukup dibaca, tidak pernah diubah.
const OTHER: &str = "HanzDeckSensor";
const TITLE: &str = "HanzDeck Rust Sensor";
const ABOUT: &str = "Membaca putaran kipas dan suhu laptop untuk HanzDeck. Tidak mengatur apa pun.";
const LISTING: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\HanzDeckRustSensor";

// Argumen program untuk layanannya.
const RUN: &str = "--sensor";
const INSTALL: &str = "--pasang-sensor";
const REMOVE: &str = "--hapus-sensor";

// Jawaban pemasangnya, sebagai kode keluar program.
const DONE: i32 = 0;
const FAILED: i32 = 1;
const NO_FANS: i32 = 3;
const REFUSED: i32 = ERROR_CANCELLED.0 as i32;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Setup {
    Done,
    Failed,
    /// Laptopnya tidak menyediakan putaran kipas, jadi tidak ada yang dipasang.
    NoFans,
    /// Pengguna tidak memberi izin administrator.
    Refused,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Service {
    Own,
    /// Dipasang oleh versi C#.
    Other,
}

fn has(name: &str) -> bool {
    let (key, mut open) = (HSTRING::from(format!(r"SYSTEM\CurrentControlSet\Services\{name}")), HKEY::default());
    let found = unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, &key, None, KEY_READ, &mut open) }.is_ok();
    drop(unsafe { Owned::new(open) });
    found
}
/// Layanan yang terpasang; milik sendiri didahulukan.
pub fn installed() -> Option<Service> {
    if has(NAME) { Some(Service::Own) } else { has(OTHER).then_some(Service::Other) }
}
/// Dilihat dari mereknya; model yang tidak punya sensornya baru ketahuan saat dipasang.
pub fn offered() -> bool {
    let (mut text, mut size) = ([0u16; 128], 256);
    let ok = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, w!(r"HARDWARE\DESCRIPTION\System\BIOS"), w!("SystemManufacturer"), RRF_RT_REG_SZ, None, Some(text.as_mut_ptr().cast()), Some(&mut size)) }.is_ok();
    let maker = String::from_utf16_lossy(text.split(|c| *c == 0).next().unwrap_or_default()).to_lowercase();
    installed().is_some() || ok && ["lenovo", "acer", "asus"].iter().any(|m| maker.starts_with(m))
}

// ---------------------------------------------------------------- membaca dari HanzDeck

/// Dipanggil dari thread latar. None bila layanannya tidak ada atau tidak menjawab.
pub fn read() -> Option<FanReading> {
    [NAME, OTHER].into_iter().filter(|n| has(n)).find_map(listen)
}

fn pipe(name: &str) -> HSTRING {
    HSTRING::from(format!(r"\\.\pipe\{name}"))
}

/// Menunggu paling lama 700 milidetik.
fn listen(name: &str) -> Option<FanReading> {
    let (path, start) = (pipe(name), Instant::now());
    let left = || Duration::from_millis(700).saturating_sub(start.elapsed());
    let (mut text, mut length) = ([0u8; 64], 0);
    unsafe {
        let pipe = loop {
            // Anonim: layanannya tidak perlu, dan tidak bisa, bertindak sebagai pengguna.
            match CreateFileW(&path, GENERIC_READ.0, FILE_SHARE_NONE, None, OPEN_EXISTING, FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_ANONYMOUS, None) {
                Ok(p) => break Owned::new(p),
                // Salurannya baru dibuka lagi sesaat setelah melayani yang lain.
                Err(_) if !left().is_zero() => sleep(Duration::from_millis(20)),
                Err(_) => return None,
            }
        };
        while length < text.len() {
            let (mut over, mut got) = (OVERLAPPED::default(), 0);
            match ReadFile(*pipe, Some(&mut text[length..]), None, Some(&mut over)) {
                Err(e) if e.code() != ERROR_IO_PENDING.to_hresult() => break, // salurannya sudah ditutup
                _ => {}
            }
            match GetOverlappedResultEx(*pipe, &over, &mut got, left().as_millis() as u32, false) {
                Ok(()) if got > 0 => length += got as usize,
                Ok(()) => break,
                Err(e) if e.code() == ERROR_BROKEN_PIPE.to_hresult() => break,
                Err(_) => {
                    // Windows masih memegang `text` dan `over` sampai bacaannya benar-benar batal.
                    let _ = CancelIoEx(*pipe, Some(&over));
                    let _ = GetOverlappedResult(*pipe, &over, &mut got, true);
                    return None;
                }
            }
        }
    }
    FanReading::parse(std::str::from_utf8(&text[..length]).ok()?)
}

/// Memasang atau menghapus layanannya. Windows meminta izin administrator sebelum ini berjalan.
/// Menunggu sampai selesai, jadi dipanggil dari thread sendiri.
pub fn set(on: bool) -> Setup {
    match elevated(if on { INSTALL } else { REMOVE }) {
        DONE => Setup::Done,
        NO_FANS => Setup::NoFans,
        REFUSED => Setup::Refused,
        _ => Setup::Failed,
    }
}

/// Menjalankan program ini sekali lagi sebagai administrator dan menunggu jawabannya.
fn elevated(mode: &str) -> i32 {
    // Tes tidak pernah meminta izin administrator.
    let Some(own) = std::env::current_exe().ok().filter(|_| !cfg!(test)) else { return FAILED };
    let (file, mode) = (HSTRING::from(own.as_os_str()), HSTRING::from(mode));
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let mut run = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: PCWSTR(mode.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        if let Err(e) = ShellExecuteExW(&mut run) {
            return if e.code() == ERROR_CANCELLED.to_hresult() { REFUSED } else { FAILED };
        }
        let (process, mut code) = (Owned::new(run.hProcess), FAILED as u32);
        WaitForSingleObject(*process, INFINITE);
        let _ = GetExitCodeProcess(*process, &mut code);
        code as i32
    }
}

// ---------------------------------------------------------------- dari baris perintah

/// Mengerjakan argumen milik layanannya; None berarti program dijalankan seperti biasa.
pub fn command(args: &[String]) -> Option<i32> {
    let [mode] = args else { return None };
    match mode.as_str() {
        RUN => {
            host();
            Some(DONE)
        }
        // Bukan administrator, misalnya dihapus dari Pengaturan Windows: minta izinnya dulu.
        INSTALL | REMOVE if !unsafe { IsUserAnAdmin() }.as_bool() => Some(elevated(mode)),
        INSTALL => Some(install().unwrap_or(FAILED)),
        REMOVE => Some(remove().unwrap_or(FAILED)),
        _ => None,
    }
}

// Memasang dan menghapus hanya dijalankan sebagai administrator.

fn open(access: u32) -> Result<Owned<SC_HANDLE>> {
    unsafe {
        let all = Owned::new(OpenSCManagerW(None, None, SC_MANAGER_CONNECT)?);
        Ok(Owned::new(OpenServiceW(*all, &HSTRING::from(NAME), access)?))
    }
}
fn status(service: SC_HANDLE) -> Result<SERVICE_STATUS_PROCESS> {
    let mut s = SERVICE_STATUS_PROCESS::default();
    unsafe {
        let room = std::slice::from_raw_parts_mut((&raw mut s).cast::<u8>(), size_of::<SERVICE_STATUS_PROCESS>());
        QueryServiceStatusEx(service, SC_STATUS_PROCESS_INFO, Some(room), &mut 0)?;
    }
    Ok(s)
}
fn wait(service: SC_HANDLE, wanted: SERVICE_STATUS_CURRENT_STATE) -> Result<()> {
    let start = Instant::now();
    while status(service)?.dwCurrentState != wanted {
        if start.elapsed() > PATIENCE {
            return Err(ERROR_TIMEOUT.into());
        }
        sleep(Duration::from_millis(100));
    }
    Ok(())
}
const PATIENCE: Duration = Duration::from_secs(20);

/// Folder dan berkas layanannya. Di Program Files hanya administrator yang bisa menggantinya, jadi program lain tidak bisa menumpang hak layanan ini.
fn place() -> Result<(PathBuf, PathBuf)> {
    let all = taken(unsafe { SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None) }?);
    let folder = PathBuf::from(all).join(TITLE);
    let file = folder.join(format!("{NAME}.exe"));
    Ok((folder, file))
}
fn same(a: &std::path::Path, b: &std::path::Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

fn install() -> Result<i32> {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    // Dicoba dulu di sini, supaya tidak ada yang terpasang di laptop yang tidak menyediakannya.
    if Fans::default().read().is_none() {
        return Ok(NO_FANS);
    }
    stop()?;
    let ((folder, file), own) = (place()?, std::env::current_exe()?);
    std::fs::create_dir_all(folder)?;
    if !same(&own, &file) {
        std::fs::copy(&own, &file)?;
    }
    let file = file.to_string_lossy();
    let mut about: Vec<u16> = ABOUT.encode_utf16().chain([0]).collect();
    unsafe {
        let service = match open(SERVICE_ALL_ACCESS) {
            Ok(s) => s,
            Err(_) => {
                let all = Owned::new(OpenSCManagerW(None, None, SC_MANAGER_CONNECT | SC_MANAGER_CREATE_SERVICE)?);
                let run = HSTRING::from(format!("\"{file}\" {RUN}"));
                Owned::new(CreateServiceW(*all, &HSTRING::from(NAME), &HSTRING::from(TITLE), SERVICE_ALL_ACCESS, SERVICE_WIN32_OWN_PROCESS, SERVICE_AUTO_START, SERVICE_ERROR_NORMAL, &run, None, None, None, None, None)?)
            }
        };
        let about = SERVICE_DESCRIPTIONW { lpDescription: PWSTR(about.as_mut_ptr()) };
        ChangeServiceConfig2W(*service, SERVICE_CONFIG_DESCRIPTION, Some((&raw const about).cast()))?;
        // Muncul di daftar aplikasi Windows, supaya bisa dihapus dari sana juga.
        let remove = format!("\"{file}\" {REMOVE}");
        for (name, text) in [("DisplayName", TITLE), ("DisplayVersion", env!("CARGO_PKG_VERSION")), ("Publisher", "HanzDeck"), ("DisplayIcon", &file), ("UninstallString", &remove)] {
            let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
            RegSetKeyValueW(HKEY_LOCAL_MACHINE, &HSTRING::from(LISTING), &HSTRING::from(name), REG_SZ.0, Some(wide.as_ptr().cast()), wide.len() as u32 * 2).ok()?;
        }
        let yes = 1u32;
        for name in [w!("NoModify"), w!("NoRepair")] {
            RegSetKeyValueW(HKEY_LOCAL_MACHINE, &HSTRING::from(LISTING), name, REG_DWORD.0, Some((&raw const yes).cast()), 4).ok()?;
        }
        StartServiceW(*service, None)?;
        wait(*service, SERVICE_RUNNING)?;
    }
    Ok(DONE)
}

fn remove() -> Result<i32> {
    stop()?;
    if has(NAME) {
        unsafe { DeleteService(*open(DELETE.0)?) }?;
    }
    let _ = unsafe { RegDeleteTreeW(HKEY_LOCAL_MACHINE, &HSTRING::from(LISTING)) };
    let ((folder, file), own) = (place()?, std::env::current_exe()?);
    if !file.exists() {
        return Ok(DONE);
    }
    if same(&own, &file) {
        // Berkas yang sedang berjalan tidak bisa menghapus dirinya; Windows membuangnya saat dinyalakan lagi.
        for path in [&file, &folder] {
            let _ = unsafe { MoveFileExW(&HSTRING::from(path.as_os_str()), None, MOVEFILE_DELAY_UNTIL_REBOOT) };
        }
        return Ok(DONE);
    }
    std::fs::remove_file(&file)?;
    let _ = std::fs::remove_dir(&folder); // hanya berhasil bila sudah kosong
    Ok(DONE)
}

fn stop() -> Result<()> {
    if !has(NAME) {
        return Ok(());
    }
    let service = open(SERVICE_QUERY_STATUS | SERVICE_STOP)?;
    let now = status(*service)?;
    if now.dwCurrentState == SERVICE_STOPPED {
        return Ok(());
    }
    unsafe {
        let process = OpenProcess(PROCESS_SYNCHRONIZE, false, now.dwProcessId).map(|p| Owned::new(p));
        ControlService(*service, SERVICE_CONTROL_STOP, &mut SERVICE_STATUS::default())?;
        wait(*service, SERVICE_STOPPED)?;
        // Berkasnya baru lepas setelah prosesnya benar-benar selesai.
        if let Ok(p) = process {
            WaitForSingleObject(*p, PATIENCE.as_millis() as u32);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- layanannya sendiri

static REPORT: AtomicIsize = AtomicIsize::new(0);

/// Dijalankan oleh Windows. Bila bukan, misalnya diklik sendiri, panggilannya gagal dan programnya langsung selesai.
fn host() {
    let mut name: Vec<u16> = NAME.encode_utf16().chain([0]).collect();
    let table = [SERVICE_TABLE_ENTRYW { lpServiceName: PWSTR(name.as_mut_ptr()), lpServiceProc: Some(began) }, SERVICE_TABLE_ENTRYW::default()];
    let _ = unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) };
}

fn report(state: SERVICE_STATUS_CURRENT_STATE) {
    let now = SERVICE_STATUS { dwServiceType: SERVICE_WIN32_OWN_PROCESS, dwCurrentState: state, dwControlsAccepted: if state == SERVICE_RUNNING { SERVICE_ACCEPT_STOP } else { 0 }, ..Default::default() };
    let _ = unsafe { SetServiceStatus(SERVICE_STATUS_HANDLE(REPORT.load(Ordering::Acquire) as *mut _), &now) };
}

/// Permintaan dari Windows; selain berhenti tidak ada yang dilayani. Setelah berhenti, `host` kembali dan programnya selesai.
extern "system" fn asked(what: u32, _: u32, _: *mut core::ffi::c_void, _: *mut core::ffi::c_void) -> u32 {
    match what {
        SERVICE_CONTROL_STOP => report(SERVICE_STOPPED),
        SERVICE_CONTROL_INTERROGATE => {}
        _ => return ERROR_CALL_NOT_IMPLEMENTED.0,
    }
    NO_ERROR.0
}

extern "system" fn began(_: u32, _: *mut PWSTR) {
    let Ok(handle) = (unsafe { RegisterServiceCtrlHandlerExW(&HSTRING::from(NAME), Some(asked), None) }) else { return };
    REPORT.store(handle.0 as isize, Ordering::Release);
    report(SERVICE_RUNNING);
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let mut fans = Fans::default();
    serve(NAME, || fans.read());
}

/// Hak atas salurannya: yang datang lewat jaringan ditolak, layanan ini sendiri berhak penuh, dan pengguna yang sudah masuk hanya boleh membaca.
const ACCESS: PCWSTR = w!("D:(D;;0x1F019F;;;NU)(A;;0x1F019F;;;SY)(A;;0x120089;;;AU)");

fn serve(name: &str, mut read: impl FnMut() -> Option<String>) {
    const PAUSE: Duration = Duration::from_millis(500);
    let (path, mut access) = (pipe(name), PSECURITY_DESCRIPTOR::default());
    if unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(ACCESS, SDDL_REVISION_1, &mut access, None) }.is_err() {
        return;
    }
    let rights = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: access.0, bInheritHandle: false.into() };
    let (mut line, mut age) = (String::new(), None::<Instant>);
    loop {
        unsafe {
            let pipe = Owned::new(CreateNamedPipeW(&path, PIPE_ACCESS_OUTBOUND, PIPE_TYPE_BYTE | PIPE_REJECT_REMOTE_CLIENTS, 4, 256, 0, 0, Some(&rights)));
            if pipe.is_invalid() || ConnectNamedPipe(*pipe, None).is_err_and(|e| e.code() != ERROR_PIPE_CONNECTED.to_hresult()) {
                sleep(PAUSE);
                continue;
            }
            // Diminta sesering apa pun, firmware-nya ditanya paling banyak sekali per detik.
            if age.is_none_or(|a| a.elapsed() > Duration::from_secs(1)) {
                line = read().unwrap_or_default();
                age = Some(Instant::now());
            }
            let _ = WriteFile(*pipe, Some(format!("{line}\n").as_bytes()), Some(&mut 0), None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Layanan, saluran, pemasangan, dan izin administratornya sengaja tidak pernah dijalankan dari tes.
    #[test]
    fn argumen_lain_menjalankan_program_seperti_biasa() {
        for args in [&[][..], &["--data", r"C:\coba"], &["--sensor", "x"], &["sensor"], &["--pasang"], &["--hapus"]] {
            assert_eq!(command(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>()), None, "{args:?}");
        }
    }
}
