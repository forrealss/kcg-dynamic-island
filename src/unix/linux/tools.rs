//! Program bantu desktop. Keluarannya dibaca program, bukan orang, jadi selalu diminta berbahasa Inggris.
use crate::win::program::find;
use std::{
    ffi::OsStr,
    fs,
    io::{self, BufReader, Read, Write},
    os::unix::{fs::OpenOptionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, ChildStdout, Command, Stdio},
    sync::{
        atomic::{AtomicU32, Ordering::Relaxed},
        mpsc::channel,
    },
    time::Duration,
};

/// None bila programnya tidak terpasang. Argumennya dikirim satu per satu tanpa shell, jadi tidak pernah ditafsirkan sebagai perintah.
pub fn command(name: &str) -> Option<Command> {
    let mut c = plain(name)?;
    c.env("LC_ALL", "C.UTF-8").env_remove("LANGUAGE");
    Some(c)
}
/// Seperti `command`, dengan bahasa pengguna; untuk program yang tampil di layar.
pub fn plain(name: &str) -> Option<Command> {
    // Tes tidak boleh menyentuh komputernya; membaca dokumen PDF contoh satu-satunya pengecualian.
    if cfg!(test) && !name.starts_with("pdf") {
        return None;
    }
    let mut c = Command::new(find(name)?);
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    Some(c)
}
pub fn has(name: &str) -> bool {
    !cfg!(test) && find(name).is_some()
}
/// Yang pertama terpasang dari daftar ini.
pub fn first<'a>(names: &[&'a str]) -> Option<&'a str> {
    names.iter().copied().find(|n| has(n))
}

/// Keluaran programnya, atau None bila tidak ada, gagal, atau melewati batas waktunya.
pub fn bytes(name: &str, args: &[&str], input: &[u8], seconds: u64) -> Option<Vec<u8>> {
    let mut c = command(name)?;
    c.args(args).stdout(Stdio::piped()).process_group(0);
    if !input.is_empty() {
        c.stdin(Stdio::piped());
    }
    let mut child = c.spawn().ok()?;
    let (stdin, mut stdout) = (child.stdin.take(), child.stdout.take()?);
    let (to, done) = channel();
    std::thread::scope(|s| {
        if let Some(mut stdin) = stdin {
            s.spawn(move || stdin.write_all(input));
        }
        s.spawn(move || {
            let mut all = vec![];
            let _ = stdout.read_to_end(&mut all);
            let _ = to.send(all);
        });
        let all = done.recv_timeout(Duration::from_secs(seconds)).ok();
        if all.is_none() {
            // Beserta anak-anaknya, yang masih memegang pipa keluarannya.
            unsafe { libc::kill(-(child.id() as i32), libc::SIGKILL) };
        }
        let good = child.wait().is_ok_and(|s| s.success());
        all.filter(|_| good)
    })
}
pub fn read(name: &str, args: &[&str]) -> Option<String> {
    bytes(name, args, &[], 5).map(|b| String::from_utf8_lossy(&b).into_owned())
}
/// Menjalankannya sampai selesai; salah bila tidak ada atau gagal.
pub fn run(name: &str, args: &[&str]) -> bool {
    bytes(name, args, &[], 15).is_some()
}

/// Ikut berhenti begitu thread yang memulainya selesai, juga bila KCG Notch berhenti mendadak.
pub fn tie(c: &mut Command) {
    unsafe {
        c.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM as libc::c_ulong);
            Ok(())
        });
    }
}
/// Program yang terus berjalan dan memberi kabar lewat keluarannya.
pub fn follow(name: &str, args: &[&str]) -> Option<(Child, BufReader<ChildStdout>)> {
    let mut c = command(name)?;
    tie(c.args(args).stdout(Stdio::piped()));
    let mut child = c.spawn().ok()?;
    let out = child.stdout.take()?;
    Some((child, BufReader::new(out)))
}
/// Menghentikan anak proses dan mengambil hasilnya, supaya tidak tertinggal sebagai zombi.
pub fn stop(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// Alamat berkas sementara di folder yang hanya bisa dibuka pengguna ini, biasanya di memori.
pub fn scratch(name: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let folder = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|d| d.is_dir()).unwrap_or_else(std::env::temp_dir);
    folder.join(format!("kcgnotch-rust-{}-{}-{name}", std::process::id(), NEXT.fetch_add(1, Relaxed)))
}
/// Berkas sementara berisi ini, yang tidak bisa dibaca pengguna lain. Pemanggilnya yang menghapusnya.
pub fn draft(name: &str, bytes: &[u8]) -> Option<PathBuf> {
    let path = scratch(name);
    let mut file = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).ok()?;
    file.write_all(bytes).inspect_err(|_| drop(fs::remove_file(&path))).ok()?;
    Some(path)
}

/// Membuka program lain dan membiarkannya berjalan sendiri, juga setelah KCG Notch ditutup.
pub fn launch(program: &Path, args: impl IntoIterator<Item = impl AsRef<OsStr>>, folder: Option<&Path>) -> io::Result<()> {
    let home = std::env::var_os("HOME").unwrap_or_else(|| "/".into());
    let mut c = Command::new(program);
    c.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    c.current_dir(folder.filter(|f| f.is_dir()).unwrap_or(Path::new(&home)));
    // Anak langsungnya segera selesai, jadi tidak ada yang perlu ditunggu; programnya berjalan sebagai cucu di sesi sendiri.
    unsafe {
        c.pre_exec(|| match libc::fork() {
            -1 => Err(io::Error::last_os_error()),
            0 => {
                libc::setsid();
                Ok(())
            }
            _ => libc::_exit(0),
        });
    }
    c.spawn()?.wait().map(drop)
}

/// Alamat file:// untuk berkas ini, disandikan persis seperti GLib supaya gambar mininya ditemukan.
pub fn uri(path: &str) -> String {
    path.bytes().fold("file://".to_owned(), |mut out, b| {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()/&=:@+$,".contains(&b) { out.push(b as char) } else { out.push_str(&format!("%{b:02X}")) }
        out
    })
}
/// Berkas di komputer ini dari alamat file://; None untuk alamat lain.
pub fn path_of(uri: &str) -> Option<String> {
    let rest = uri.trim().strip_prefix("file:")?;
    let rest = match rest.strip_prefix("//") {
        Some(r) => &r[r.find('/').filter(|n| matches!(&r[..*n], "" | "localhost"))?..],
        None => rest,
    };
    let (b, mut out, mut i) = (rest.as_bytes(), vec![], 0);
    while i < b.len() {
        let hex = rest.get(i + 1..i + 3).filter(|_| b[i] == b'%').and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).ok().filter(|p| p.starts_with('/'))
}
pub fn from_base64(text: &str) -> Option<Vec<u8>> {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let all: Vec<u32> = text.bytes().filter(|b| !b.is_ascii_whitespace() && *b != b'=').map(|b| LETTERS.iter().position(|l| *l == b).map(|i| i as u32)).collect::<Option<_>>()?;
    let part = |c: &[u32]| {
        let v = c.iter().fold(0, |v, n| v << 6 | n) << (6 * (4 - c.len()));
        (0..c.len().saturating_sub(1)).map(|i| (v >> (16 - 8 * i)) as u8).collect::<Vec<_>>()
    };
    Some(all.chunks(4).flat_map(part).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alamat_berkas_bolak_balik() {
        let path = "/home/a/Lagu #1 (baru) 50% é;x.mp3";
        assert_eq!(uri(path), "file:///home/a/Lagu%20%231%20(baru)%2050%25%20%C3%A9%3Bx.mp3");
        assert_eq!(path_of(&uri(path)).as_deref(), Some(path));
        assert_eq!([path_of("file://localhost/a%20b"), path_of("file:/c")], [Some("/a b".into()), Some("/c".into())]);
        assert_eq!([path_of("https://contoh.id/a"), path_of("file://server/a"), path_of("file://x")], [None, None, None]);
    }

    #[test]
    fn membaca_base64() {
        assert_eq!([from_base64("aGFp"), from_base64("aGFpIQ=="), from_base64("aGF\npIQ"), from_base64("a*b")], [Some(b"hai".to_vec()), Some(b"hai!".to_vec()), Some(b"hai!".to_vec()), None]);
        assert_eq!(from_base64(""), Some(vec![]));
    }
}
