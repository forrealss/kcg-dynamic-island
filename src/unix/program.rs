//! Berkas program ini sendiri, proses lain dari program yang sama, dan folder datanya.
use super::window::Handle;
pub use crate::shared::program::*;
use std::{
    fs,
    io::{self, Read, Write},
    os::{
        fd::AsRawFd,
        unix::{
            fs::{MetadataExt, PermissionsExt},
            net::{UnixListener, UnixStream},
        },
    },
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};

/// Masih berjalan.
fn alive(process: u32) -> bool {
    process != 0 && (unsafe { libc::kill(process as i32, 0) } == 0 || io::Error::last_os_error().raw_os_error() == Some(libc::EPERM))
}
/// Menunggu sampai syaratnya terpenuhi; salah bila waktunya habis.
fn until(seconds: u64, done: impl Fn() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(seconds);
    while !done() {
        if Instant::now() > end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    true
}
/// Menunggu proses ini selesai, paling lama 15 detik.
pub fn wait(process: u32) {
    until(15, || {
        // Anak yang sudah selesai tetap tercatat sampai hasilnya diambil.
        unsafe { libc::waitpid(process as i32, std::ptr::null_mut(), libc::WNOHANG) };
        !alive(process)
    });
}

/// Tempat berkas kecil yang hanya berarti selama komputernya menyala, khusus pengguna ini.
fn short_lived() -> PathBuf {
    let own = std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()).map(PathBuf::from).filter(|d| d.is_dir());
    own.unwrap_or_else(|| {
        let folder = std::env::temp_dir().join(format!("kcgnotch-rust-{}", unsafe { libc::getuid() }));
        let _ = fs::create_dir(&folder);
        let _ = fs::set_permissions(&folder, fs::Permissions::from_mode(0o700));
        // Folder sementara dipakai bersama; yang dibuat pengguna lain tidak boleh dipercaya.
        let mine = fs::symlink_metadata(&folder).is_ok_and(|m| m.is_dir() && m.uid() == unsafe { libc::getuid() });
        if mine { folder } else { default_folder() }
    })
}
fn mark(folder: &Path) -> u64 {
    folder.to_string_lossy().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}
fn socket(mark: u64) -> PathBuf {
    short_lived().join(format!("kcgnotch-rust-{mark:016x}.sock"))
}

static LOCK: Mutex<Option<fs::File>> = Mutex::new(None);
fn lock() -> Option<fs::File> {
    let file = fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(short_lived().join("kcgnotch-rust-satu.lock")).ok()?;
    (unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0).then_some(file)
}
/// KCG Notch sudah berjalan, dengan folder data yang biasa.
pub fn running() -> bool {
    LOCK.lock().is_ok_and(|l| l.is_some()) || lock().is_none()
}
/// Menandai bahwa KCG Notch sedang berjalan; salah bila sudah ada yang lain. Tandanya lepas sendiri saat programnya selesai.
pub fn claim() -> bool {
    let Some(file) = lock() else { return false };
    if let Ok(mut l) = LOCK.lock() {
        *l = Some(file);
    }
    true
}

/// Menerima perintah untuk KCG Notch dengan folder data ini dari KCG Notch yang dijalankan sesudahnya.
pub fn listen(folder: &Path, heard: impl Fn(&str) + Send + 'static) {
    let path = socket(mark(folder));
    let _ = fs::remove_file(&path);
    let Ok(listener) = UnixListener::bind(&path) else { return };
    std::thread::spawn(move || {
        for s in listener.incoming() {
            let Ok(mut s) = s else { continue };
            let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
            let _ = s.write_all(format!("{}\n", std::process::id()).as_bytes());
            let mut text = String::new();
            let _ = s.take(64).read_to_string(&mut text);
            if !text.trim().is_empty() {
                heard(text.trim());
            }
        }
    });
}
/// Mengirim perintah ke KCG Notch bertanda ini, dan mengembalikan nomor prosesnya.
fn send(mark: u64, order: &str) -> Option<u32> {
    let mut s = UnixStream::connect(socket(mark)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let (mut text, mut one) = (String::new(), [0u8; 1]);
    while s.read(&mut one).ok()? == 1 && one[0] != b'\n' {
        text.push(one[0] as char);
    }
    s.write_all(order.as_bytes()).ok()?;
    text.parse().ok()
}
/// KCG Notch yang sedang berjalan dengan folder data ini.
pub fn of_folder(folder: &Path) -> Option<Handle> {
    let mark = mark(folder);
    send(mark, "").map(|_| Handle(mark as isize))
}
pub fn call(other: Handle) {
    send(other.0 as u64, "tampil");
}
/// Meminta KCG Notch itu menutup dirinya sendiri, lalu menunggu sampai berkasnya lepas.
/// Salah bila harus dihentikan paksa, None bila memang tidak ada.
pub fn stop(other: Handle) -> Option<bool> {
    let id = send(other.0 as u64, "tutup")?;
    let answered = until(15, || !alive(id));
    if !answered {
        unsafe { libc::kill(id as i32, libc::SIGKILL) };
        until(5, || !alive(id));
    }
    Some(answered)
}
/// Proses lain dari berkas program yang sama.
pub fn others() -> usize {
    0
}

/// Mengganti `file` dengan `draft` sekaligus, dan menyimpan yang lama di `backup`.
pub fn exchange(file: &Path, draft: &Path, backup: &Path) -> Result<(), String> {
    fs::copy(file, backup).map_err(|e| e.to_string())?;
    if let Ok(m) = fs::metadata(file) {
        let _ = fs::set_permissions(draft, m.permissions());
    }
    fs::rename(draft, file).map_err(|e| e.to_string())
}
/// Angka acak yang aman untuk kunci.
pub fn random(bytes: &mut [u8]) -> io::Result<()> {
    fs::File::open("/dev/urandom")?.read_exact(bytes)
}
/// Alamat program ini di komputernya, bila ada.
pub fn find(name: &str) -> Option<PathBuf> {
    let more = ["/usr/bin", "/bin", "/usr/local/bin", "/opt/homebrew/bin", "/usr/sbin", "/sbin"].map(PathBuf::from);
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).chain(more).map(|d| d.join(name)).find(|p| fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0))
}
pub fn curl() -> String {
    find("curl").map_or_else(|| "/usr/bin/curl".into(), |p| p.to_string_lossy().into_owned())
}
/// Hasil tulisan program ini, atau None bila tidak ada atau gagal.
pub fn output(name: &str, args: &[&str]) -> Option<String> {
    let done = std::process::Command::new(find(name)?).args(args).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output().ok()?;
    done.status.success().then(|| String::from_utf8_lossy(&done.stdout).into_owned())
}
/// Menjalankan program ini sampai selesai; salah bila tidak ada atau gagal.
pub fn run(name: &str, args: &[&str]) -> bool {
    output(name, args).is_some()
}

/// Berkas tersembunyi.
pub fn hidden(m: &fs::Metadata, path: &Path) -> bool {
    path.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')) || super::flagged(m, 0x8000)
}
/// Berkas di cloud yang belum diunduh: membacanya akan mengunduh diam-diam.
pub fn in_cloud(m: &fs::Metadata) -> bool {
    super::flagged(m, 0x4000_0000)
}
pub fn linked(_m: &fs::Metadata) -> bool {
    false
}
/// Folder pengguna.
pub fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}
/// Folder data yang dipakai bila tidak ada `--data`.
pub fn default_folder() -> PathBuf {
    let home = home();
    if cfg!(target_os = "macos") {
        return data_folder(&home.join("Library/Application Support"), "KCG Notch Rust", "HanzDeck Rust");
    }
    data_folder(&std::env::var_os("XDG_DATA_HOME").filter(|d| !d.is_empty()).map_or_else(|| home.join(".local/share"), PathBuf::from), "kcgnotch-rust", "hanzdeck-rust")
}
/// Membuka berkas program yang baru ditulis, sekaligus mengizinkannya dijalankan.
pub fn hold(path: &Path) -> io::Result<fs::File> {
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    fs::File::open(path)
}

#[cfg(test)]
mod satu {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn perintah_sampai_ke_yang_sedang_berjalan() {
        let folder = std::env::temp_dir().join(format!("kcgnotch-rust-satu-{}", std::process::id()));
        assert!(of_folder(&folder).is_none());
        let (to, from) = channel();
        listen(&folder, move |t| to.send(t.to_owned()).unwrap());
        let other = of_folder(&folder).unwrap();
        call(other);
        assert_eq!(from.recv_timeout(Duration::from_secs(5)).unwrap(), "tampil", "menanyakan saja tidak dianggap perintah");
        let _ = fs::remove_file(socket(mark(&folder)));
    }
}
