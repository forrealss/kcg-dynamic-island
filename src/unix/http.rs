//! Mengambil halaman lewat program curl bawaan sistemnya, jadi tidak perlu pustaka TLS sendiri.
//! Alamat dan kepalanya dikirim lewat pipa di tempat keluaran galatnya, dan isinya lewat masukannya. Jadi kunci API tidak terlihat
//! di daftar proses, dan isi yang panjang tidak terpotong: curl lama membatasi tiap baris setelannya 100 KB.
pub use crate::shared::http::*;
use std::{
    cell::RefCell,
    fmt,
    io::{Read, Write},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, RecvTimeoutError, channel},
    },
    time::{Duration, Instant},
};

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// Servernya terlalu lama diam.
    Slow,
    /// Dihentikan dari thread lain.
    Halted,
    TooBig,
    /// Kode galat curl; 127 bila curl-nya sendiri tidak ada.
    Curl(i32),
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::Slow => f.write_str("server terlalu lama menjawab"),
            Error::Halted => f.write_str("dihentikan"),
            Error::TooBig => f.write_str("jawabannya terlalu besar"),
            Error::Curl(127) => f.write_str("curl tidak ditemukan"),
            Error::Curl(n) => write!(f, "curl: galat {n}"),
        }
    }
}
impl std::error::Error for Error {}
type Result<T> = std::result::Result<T, Error>;

const MOST: usize = 8 << 20;

/// Mengembalikan kode status dan isinya. Hanya HTTPS. Jaringan yang sempat putus dicoba sekali lagi.
pub fn get(host: &str, path: &str) -> Result<(u32, Vec<u8>)> {
    once(host, path).or_else(|_| {
        std::thread::sleep(Duration::from_millis(900));
        once(host, path)
    })
}
fn once(host: &str, path: &str) -> Result<(u32, Vec<u8>)> {
    request("GET", host, path, "", &[], 12, &mut |_| true)
}

/// Permintaan lengkap. `headers` dipisah `\r\n`; `part` menerima setiap potongan yang datang, dan jawaban salah menghentikannya.
pub fn request(method: &str, host: &str, path: &str, headers: &str, send: &[u8], seconds: i32, part_in: &mut dyn FnMut(&[u8]) -> bool) -> Result<(u32, Vec<u8>)> {
    let to = Server { host: host.into(), port: 443, secure: true };
    let o = begin(&to, "KCGNotch", 8, method, path, headers, send, seconds, &Halt::default())?;
    let (mut body, mut part) = (vec![], vec![0u8; 16 << 10]);
    loop {
        let n = o.read(&mut part)?;
        if n == 0 || !part_in(&part[..n]) {
            return Ok((o.status, body));
        }
        body.extend_from_slice(&part[..n]);
        if body.len() > MOST {
            return Err(Error::TooBig);
        }
    }
}

/// Menghentikan permintaan dari thread lain, juga selagi menunggu server.
#[derive(Clone, Default)]
pub struct Halt(Arc<Mutex<(bool, Option<Child>)>>);

impl Halt {
    pub fn stop(&self) {
        if let Ok(mut s) = self.0.lock() {
            s.0 = true;
            close(&mut s.1);
        }
    }
    pub fn stopped(&self) -> bool {
        self.0.lock().is_ok_and(|s| s.0)
    }
    /// Menunggu sebelum mencoba lagi; salah bila keburu dihentikan.
    pub fn pause(&self, seconds: f64) -> bool {
        let until = Instant::now() + Duration::from_secs_f64(seconds);
        while Instant::now() < until && !self.stopped() {
            std::thread::sleep(Duration::from_millis(40));
        }
        !self.stopped()
    }
}
/// Menghentikan curl-nya; pembacanya langsung mendapat akhir aliran.
fn close(child: &mut Option<Child>) -> Option<i32> {
    let mut c = child.take()?;
    // Yang sudah selesai sendiri memberi kode galatnya.
    if let Ok(Some(done)) = c.try_wait() {
        return Some(done.code().unwrap_or(-1));
    }
    let _ = c.kill();
    let _ = c.wait();
    None
}

/// Jawaban yang isinya sedang datang.
pub struct Open {
    pub status: u32,
    headers: Vec<(String, String)>,
    /// Yang sudah datang tetapi belum dibaca.
    ready: RefCell<Vec<u8>>,
    from: Receiver<Vec<u8>>,
    patience: Duration,
    halt: Halt,
}

/// Mengirim permintaan dan menunggu kepala jawabannya. `seconds` batas menunggu setiap potongannya.
pub fn open(to: &Server, method: &str, path: &str, headers: &str, send: &[u8], seconds: i32, halt: &Halt) -> Result<Open> {
    begin(to, "desktop-notch/1.0", 15, method, path, headers, send, seconds, halt)
}

/// Nilai di dalam tanda kutip pada berkas setelan curl.
fn quoted(text: &[u8]) -> Vec<u8> {
    let mut out = vec![b'"'];
    for b in text {
        match b {
            b'"' | b'\\' => out.extend([b'\\', *b]),
            b'\n' => out.extend(b"\\n"),
            b'\r' => out.extend(b"\\r"),
            b'\t' => out.extend(b"\\t"),
            0x0B => out.extend(b"\\v"),
            _ => out.push(*b),
        }
    }
    out.push(b'"');
    out
}

#[allow(clippy::too_many_arguments)]
fn begin(to: &Server, agent: &str, connect: u32, method: &str, path: &str, headers: &str, send: &[u8], seconds: i32, halt: &Halt) -> Result<Open> {
    let scheme = if to.secure { "https" } else { "http" };
    let mut set: Vec<u8> = format!("silent\ninclude\nno-buffer\ngloboff\npath-as-is\nlocation\nmax-redirs = 5\nproto = \"={scheme}\"\nconnect-timeout = {connect}\nsuppress-connect-headers\n").into_bytes();
    let mut add = |name: &str, value: &[u8]| {
        set.extend(name.as_bytes());
        set.extend(b" = ");
        set.extend(quoted(value));
        set.push(b'\n');
    };
    add("user-agent", agent.as_bytes());
    add("url", format!("{scheme}://{}:{}{path}", to.host, to.port).as_bytes());
    add("request", method.as_bytes());
    for h in headers.split("\r\n").filter(|h| !h.is_empty()) {
        add("header", h.as_bytes());
    }
    if !send.is_empty() {
        add("header", b"Expect:");
        if !headers.to_lowercase().contains("content-type:") {
            add("header", b"Content-Type:");
        }
        add("data-binary", b"@-");
    }
    if !to.secure {
        add("noproxy", b"*");
    }

    let mut guard = halt.0.lock().map_err(|_| Error::Halted)?;
    if guard.0 {
        return Err(Error::Halted);
    }
    let (setting, mut tell) = std::io::pipe().map_err(|_| Error::Curl(127))?;
    let spawn = Command::new(super::program::curl()).args(["-q", "--config", "/dev/fd/2"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(setting).spawn();
    let mut child = spawn.map_err(|_| Error::Curl(127))?;
    let (Some(mut input), Some(mut output), body) = (child.stdin.take(), child.stdout.take(), send.to_vec()) else { return Err(Error::Curl(127)) };
    guard.1 = Some(child);
    drop(guard);
    let (forward, from) = channel();
    std::thread::spawn(move || {
        // Isinya bisa lebih besar dari ruang pipanya, jadi ditulis di sini supaya pemanggilnya tidak tertahan.
        let _ = tell.write_all(&set);
        set.fill(0);
        drop(tell);
        let _ = input.write_all(&body);
        drop((input, body));
        let mut part = vec![0u8; 16 << 10];
        while let Ok(n) = output.read(&mut part) {
            if n == 0 || forward.send(part[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let mut o = Open { status: 0, headers: vec![], ready: RefCell::default(), from, patience: Duration::from_secs(seconds.max(1) as u64), halt: halt.clone() };
    // Kepala jawabannya; pengalihan dan jawaban sementara didahului kepalanya masing-masing.
    loop {
        let end = find(&o.ready.borrow(), b"\r\n\r\n");
        let Some(end) = end else {
            if !o.more()? {
                return Err(o.failure());
            }
            continue;
        };
        let head: Vec<u8> = o.ready.borrow_mut().drain(..end + 4).collect();
        let head = String::from_utf8_lossy(&head).into_owned();
        let mut lines = head.lines();
        o.status = lines.next().and_then(|l| l.split_whitespace().nth(1)).and_then(|s| s.parse().ok()).unwrap_or(0);
        o.headers = lines.filter_map(|l| l.split_once(':')).map(|(n, v)| (n.trim().to_lowercase(), v.trim().to_owned())).collect();
        let moved = matches!(o.status, 301 | 302 | 303 | 307 | 308) && o.header("location").is_some();
        if o.status >= 200 && !moved {
            return Ok(o);
        }
    }
}
fn find(all: &[u8], what: &[u8]) -> Option<usize> {
    all.windows(what.len()).position(|w| w == what)
}

impl Open {
    pub fn header(&self, name: &str) -> Option<String> {
        self.headers.iter().find(|h| h.0.eq_ignore_ascii_case(name)).map(|h| h.1.clone())
    }
    /// Menunggu potongan berikutnya; salah bila alirannya sudah habis.
    fn more(&self) -> Result<bool> {
        match self.from.recv_timeout(self.patience) {
            Ok(part) => {
                self.ready.borrow_mut().extend(part);
                Ok(true)
            }
            Err(RecvTimeoutError::Timeout) => Err(Error::Slow),
            Err(RecvTimeoutError::Disconnected) if self.halt.stopped() => Err(Error::Halted),
            Err(RecvTimeoutError::Disconnected) => Ok(false),
        }
    }
    /// Sebab alirannya berhenti sebelum waktunya.
    fn failure(&self) -> Error {
        let code = self.halt.0.lock().ok().and_then(|mut s| {
            let code = s.1.as_mut().and_then(|c| c.wait().ok()).map(|c| c.code().unwrap_or(-1));
            s.1 = None;
            code
        });
        // 28: batas waktu menyambung.
        if code == Some(28) { Error::Slow } else { Error::Curl(code.unwrap_or(-1)) }
    }
    /// Potongan berikutnya, begitu ada yang datang; 0 berarti selesai.
    pub fn read(&self, part: &mut [u8]) -> Result<usize> {
        if self.halt.stopped() {
            return Err(Error::Halted);
        }
        if self.ready.borrow().is_empty() && !self.more()? {
            return match self.failure() {
                Error::Curl(0) | Error::Curl(-1) => Ok(0),
                e => Err(e),
            };
        }
        let mut ready = self.ready.borrow_mut();
        let n = ready.len().min(part.len());
        part[..n].copy_from_slice(&ready[..n]);
        ready.drain(..n);
        Ok(n)
    }
    /// Seluruh sisa isinya.
    pub fn rest(&self) -> Result<Vec<u8>> {
        let (mut all, mut part) = (vec![], vec![0u8; 16 << 10]);
        loop {
            let n = self.read(&mut part)?;
            if n == 0 {
                return Ok(all);
            }
            all.extend_from_slice(&part[..n]);
            if all.len() > MOST {
                return Err(Error::TooBig);
            }
        }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        if let Ok(mut s) = self.halt.0.lock() {
            close(&mut s.1);
        }
    }
}

pub fn timed_out(e: &Error) -> bool {
    *e == Error::Slow
}

#[cfg(test)]
mod curl {
    #[test]
    fn nilai_setelan_diamankan() {
        assert_eq!(super::quoted(b"a\"b\\c\nd\re\tf"), b"\"a\\\"b\\\\c\\nd\\re\\tf\"");
    }
}
