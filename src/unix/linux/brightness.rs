//! Kecerahan layar bawaan laptop. Monitor luar tidak didukung jalur ini.
use super::{
    bus::{self, System},
    system::text,
};
use crate::news::{Link, News};
use std::{
    fs::{self, File},
    io::{Read, Seek},
    os::fd::AsRawFd,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicI64, Ordering::Relaxed},
        mpsc::{Sender, channel},
    },
    thread::spawn,
};

struct Screen {
    name: String,
    folder: PathBuf,
    most: i64,
}
impl Screen {
    fn find() -> Option<Screen> {
        let read = |e: fs::DirEntry| Some(Screen { name: e.file_name().to_string_lossy().into_owned(), most: text(e.path().join("max_brightness"))?.parse().ok().filter(|m| *m > 0)?, folder: e.path() });
        // Satu layar bisa punya beberapa pengendali; yang dari firmware paling tepat.
        let rank = |s: &Screen| ["raw", "platform", "firmware"].iter().position(|k| text(s.folder.join("type")).as_deref() == Some(k));
        fs::read_dir("/sys/class/backlight").ok()?.flatten().filter_map(read).max_by_key(|s| (rank(s), s.most))
    }
    fn now(&self) -> Option<i64> {
        text(self.folder.join("brightness"))?.parse().ok()
    }
    fn set(&self, raw: i64) -> bool {
        // logind mengizinkan pengguna yang sedang masuk mengubahnya tanpa hak khusus.
        let sent = bus::send(System, "org.freedesktop.login1", "/org/freedesktop/login1/session/auto", "org.freedesktop.login1.Session", "SetBrightness", &("backlight", &self.name, raw as u32));
        sent || fs::write(self.folder.join("brightness"), raw.to_string()).is_ok()
    }
}
fn percent(raw: i64, most: i64) -> u8 {
    (100.0 * raw as f64 / most as f64).round().clamp(0.0, 100.0) as u8
}
/// Nol mematikan lampunya sama sekali di sebagian laptop, jadi tidak pernah dipakai.
fn raw(percent: u8, most: i64) -> i64 {
    ((most as f64 * f64::from(percent.min(100)) / 100.0).round() as i64).max(1)
}

/// Mengirim Some(persen) untuk mengatur, atau None untuk membaca ulang.
pub fn start(link: Link) -> Sender<Option<u8>> {
    let (to, from) = channel::<Option<u8>>();
    spawn(move || {
        let Some(screen) = Screen::find().filter(|_| !cfg!(test)).map(Arc::new) else { return link.send(News::Brightness(None, false)) };
        let tell = || link.send(News::Brightness(screen.now().map(|n| percent(n, screen.most)), false));
        tell();
        let own = Arc::new(AtomicI64::new(-1));
        let (s, o, l) = (screen.clone(), own.clone(), link.clone());
        spawn(move || watch(&s, &o, &l));
        while let Ok(mut ask) = from.recv() {
            while let Ok(next) = from.try_recv() {
                ask = next.or(ask);
            }
            let Some(p) = ask else {
                tell();
                continue;
            };
            let raw = raw(p, screen.most);
            own.store(raw, Relaxed);
            if !screen.set(raw) {
                tell();
            }
        }
    });
    to
}
/// Kabar saat kecerahannya diubah dari luar KCG Notch, misalnya lewat tombol di papan ketik.
fn watch(screen: &Screen, own: &AtomicI64, link: &Link) {
    let Ok(mut file) = File::open(screen.folder.join("actual_brightness")) else { return };
    let mut last = screen.now();
    loop {
        // Kabar berikutnya baru datang setelah isinya dibaca.
        if file.rewind().and_then(|()| file.read_to_string(&mut String::new())).is_err() {
            return;
        }
        let now = screen.now();
        if let Some(n) = now.filter(|_| now != last) {
            last = now;
            if n != own.load(Relaxed) {
                link.send(News::Brightness(Some(percent(n, screen.most)), true));
            }
        }
        // Kernel menandai berkasnya setiap kali nilainya berganti. Sebagian penggerak tidak melakukannya, jadi sesekali diperiksa juga.
        let mut wait = libc::pollfd { fd: file.as_raw_fd(), events: libc::POLLPRI, revents: 0 };
        unsafe { libc::poll(&mut wait, 1, 20_000) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persen_bolak_balik() {
        assert_eq!([0, 1, 50, 100].map(|p| raw(p, 96_000)), [1, 960, 48_000, 96_000]);
        assert_eq!([0, 1, 50, 100].map(|p| percent(raw(p, 96_000), 96_000)), [0, 1, 50, 100]);
        assert_eq!((raw(50, 7), percent(4, 7)), (4, 57));
    }
}
