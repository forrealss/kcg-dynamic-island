//! Menanyakan versi terbaru ke GitHub sekali sehari, dan memasangnya hanya bila pengguna menekan Perbarui.
//!
//! Programnya tidak bertanda tangan, jadi sidik dari GitHub adalah satu-satunya penjaga: berkas yang tidak persis sama
//! dengan yang dirilis tidak pernah ditaruh di tempat programnya, apalagi dijalankan.
use super::{Part, calendar::feed};
use crate::{
    app::{Alert, App},
    clock::unix_ms,
    core::release::{self, Release, Version},
    lang::{f, t},
    news::News,
    options::{Editor, Rows},
    settings::Settings,
    win::{
        http::{self, Halt, Server},
        program, shell,
    },
};
use serde::{Deserialize, Serialize};
use std::{
    any::Any,
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const NAME: &str = "pembaruan";
const FILE: &str = "pembaruan.json";
const MINUTE: f64 = 60_000.0;
const EVERY: i64 = 24 * 3_600_000;
const RETRY: f64 = 60.0 * MINUTE;
const LONGEST: Duration = Duration::from_secs(20 * 60);

#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    Idle,
    Checking,
    Current,
    /// Belum ada rilis versi Rust yang bisa diunduh.
    Empty,
    Available,
    Downloading,
    Failed,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    /// Terakhir diperiksa atau ditawarkan, milidetik sejak 1970.
    at: i64,
    /// Versi yang terakhir berjalan, supaya pembaruan yang berhasil bisa dikabarkan.
    version: String,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Fault {
    Download,
    Replace,
}

enum Done {
    Checked(Result<Option<Release>, ()>),
    Percent(u8),
    /// Programnya sudah diganti, dan yang baru menunggu yang ini selesai.
    Replaced(Result<(), Fault>),
}

pub struct Update {
    data: PathBuf,
    /// Program yang diganti.
    exe: PathBuf,
    saved: Saved,
    state: State,
    found: Option<Release>,
    percent: Option<u8>,
    tried: Option<f64>,
    next: f64,
    /// Pengguna yang meminta, jadi hasilnya dikatakan di jendela Pengaturan.
    asked: bool,
    started: bool,
    /// Program lama masih ada di sebelah yang sekarang.
    litter: bool,
    halt: Halt,
    /// Dipegang selama programnya sedang diganti, supaya KCG Notch tidak tertutup di tengahnya.
    gate: Arc<Mutex<()>>,
    /// Server tiruan untuk menguji.
    server: Option<Server>,
    #[cfg(test)]
    opened: String,
}

impl Update {
    pub fn new(data: PathBuf) -> Update {
        Update {
            data,
            exe: if cfg!(test) { PathBuf::new() } else { std::env::current_exe().unwrap_or_default() },
            saved: Saved::default(),
            state: State::Idle,
            found: None,
            percent: None,
            tried: None,
            next: f64::MIN,
            asked: false,
            started: false,
            litter: false,
            halt: Halt::default(),
            gate: Arc::default(),
            server: None,
            #[cfg(test)]
            opened: String::new(),
        }
    }
    /// Persen unduhan yang sedang berjalan.
    pub fn percent(&self) -> Option<u8> {
        self.percent
    }
    fn folder(&self) -> PathBuf {
        self.data.join("pembaruan")
    }

    fn start(&mut self, a: &mut App, now: f64) {
        (self.started, self.next) = (true, now + MINUTE);
        self.saved = a.store().load(FILE);
        let _ = fs::remove_dir_all(self.folder()); // sisa pembaruan sebelumnya
        self.litter = !program::sweep(&self.exe);
        let own = Version::own();
        if self.saved.version != own.to_string() {
            if Version::read(&self.saved.version).is_some_and(|before| before < own) {
                a.announce(Alert::new("\u{E73E}", t("KCG Notch sudah diperbarui"), f("Sekarang versi {0}.", &[&own])), now);
            }
            self.saved.version = own.to_string();
            a.store().save(FILE, &self.saved);
        }
    }

    fn set(&mut self, a: &mut App, state: State) {
        (self.state, self.percent) = (state, None);
        a.redraw();
        a.repaint_options();
    }
    fn working(&self) -> bool {
        matches!(self.state, State::Checking | State::Downloading)
    }

    fn watch(&mut self, a: &mut App, now: f64) {
        let since = unix_ms() - self.saved.at;
        // Jam komputer yang pernah salah tidak boleh menghentikan pengecekan selamanya.
        if !a.set.update_check || self.working() || (0..EVERY).contains(&since) {
            return;
        }
        if self.found.is_some() {
            self.offer_when_calm(a, now);
        } else if self.tried.is_none_or(|t| now - t >= RETRY) {
            self.check(a, now);
        }
    }
    fn remember(&mut self, a: &App) {
        self.saved.at = unix_ms();
        a.store().save(FILE, &self.saved);
    }
    /// Yang ditemukan saat layar penuh atau mode tenang ditawarkan sesudahnya.
    fn offer_when_calm(&mut self, a: &mut App, now: f64) {
        if !a.hushed() && !a.screen_busy() {
            self.remember(a);
            self.offer(a, now);
        }
    }
    /// Berpura-pura menemukan versi baru, untuk foto.
    #[cfg(test)]
    pub fn pretend(&mut self, a: &mut App, now: f64) {
        self.found = Some(Release { version: Version(9, 9, 9), file: String::new(), size: 66_400_000, sha256: String::new() });
        self.offer(a, now);
    }
    pub(super) fn offer(&self, a: &mut App, now: f64) {
        let Some(r) = &self.found else { return };
        let text = f("Unduhannya {0} MB. KCG Notch tertutup sebentar, lalu terbuka lagi sendiri.", &[&(r.size as f64 / 1e6).round().max(1.0)]);
        let actions = vec![(t("Perbarui"), (NAME, "pasang", 0)), (t("Nanti"), (NAME, "nanti", 0))];
        a.announce(Alert { persistent: true, actions, ..Alert::new("\u{E896}", f("KCG Notch {0} tersedia", &[&r.version]), text) }, now);
    }

    fn check(&mut self, a: &mut App, now: f64) {
        if self.working() {
            return;
        }
        self.tried = Some(now);
        self.set(a, State::Checking);
        let (link, server) = (a.link(), self.server.clone());
        std::thread::spawn(move || link.send(News::Part(NAME, Box::new(Done::Checked(ask(&server))))));
    }
    fn checked(&mut self, a: &mut App, got: Result<Option<Release>, ()>, now: f64) {
        let state = match got {
            Err(()) if self.found.is_some() => State::Available,
            Err(()) => State::Failed,
            Ok(None) => State::Empty,
            Ok(Some(r)) if r.version > Version::own() => {
                self.found = Some(r);
                State::Available
            }
            Ok(Some(_)) => State::Current,
        };
        if matches!(state, State::Current | State::Empty) {
            self.found = None;
        }
        self.set(a, state);
        if std::mem::take(&mut self.asked) {
            a.say(
                match (state, &self.found) {
                    (State::Available, Some(r)) => f("KCG Notch {0} tersedia", &[&r.version]),
                    (State::Current, _) => t("KCG Notch sudah versi terbaru."),
                    (State::Empty, _) => t("Belum ada rilis KCG Notch yang bisa diunduh."),
                    _ => t("Tidak bisa mengecek sekarang. Periksa internet Anda."),
                },
                None,
            );
        } else if self.found.is_some() {
            self.offer_when_calm(a, now);
        } else if state != State::Failed {
            self.remember(a);
        }
    }

    fn open(&mut self, page: &str) {
        #[cfg(test)]
        self.opened.replace_range(.., page);
        if !cfg!(test) {
            shell::open(page);
        }
    }

    fn install(&mut self, a: &mut App, now: f64) {
        let Some(r) = self.found.clone().filter(|_| !self.working()) else { return };
        // Yang dijalankan dari folder proyek atau folder yang terkunci diperbarui sendiri oleh pengguna.
        if !program::replaceable(&self.exe) {
            return self.open(&r.page());
        }
        self.set(a, State::Downloading);
        a.flush();
        let soon = t("KCG Notch akan tertutup, lalu terbuka lagi sendiri.");
        a.announce(Alert { logged: false, ..Alert::new("\u{E896}", f("Mengunduh KCG Notch {0}", &[&r.version]), soon) }, now);
        let (link, folder, exe, server, halt, gate, arguments) = (a.link(), self.folder(), self.exe.clone(), self.server.clone(), self.halt.clone(), self.gate.clone(), a.again(None));
        std::thread::spawn(move || {
            let tell = |done: Done| link.send(News::Part(NAME, Box::new(done)));
            let data = download(&r, &folder, &server, &halt, &|n| tell(Done::Percent(n)));
            let _ = fs::remove_dir_all(&folder);
            let _busy = gate.lock();
            if halt.stopped() {
                return;
            }
            let run = || if cfg!(test) { fs::write(exe.with_extension("dijalankan"), arguments.join(" ")) } else { program::start(&exe, &arguments) };
            let done = data.ok_or(Fault::Download).and_then(|data| program::replace(&exe, &data, |d| r.matches(d), run).map_err(|_| Fault::Replace));
            tell(Done::Replaced(done));
        });
    }
    fn replaced(&mut self, a: &mut App, done: Result<(), Fault>, now: f64) {
        let why = match done {
            Ok(()) => return a.finish(),
            Err(why) => why,
        };
        self.set(a, State::Available);
        let text = match why {
            Fault::Download => t("Unduhannya terputus atau tidak utuh. Versi yang sekarang tetap jalan."),
            Fault::Replace => t("Programnya tidak bisa diganti di folder ini. Unduh versi barunya dari halaman yang terbuka; versi yang sekarang tetap jalan."),
        };
        a.announce(Alert { warn: true, ..Alert::new("\u{E783}", t("KCG Notch belum bisa diperbarui"), text) }, now);
        if let (Fault::Replace, Some(page)) = (why, self.found.as_ref().map(Release::page)) {
            self.open(&page);
        }
    }
}

/// Di tes tidak pernah ada permintaan yang keluar dari komputer ini.
fn place(real: Server, server: &Option<Server>) -> Server {
    let real = if cfg!(test) { Server { host: "127.0.0.1".into(), port: 9, secure: false } } else { real };
    server.clone().unwrap_or(real)
}

/// Rilis terbaru menurut GitHub. Tidak ada data pengguna yang dikirim.
fn ask(server: &Option<Server>) -> Result<Option<Release>, ()> {
    let to = place(Server { host: release::HOST.into(), port: 443, secure: true }, server);
    let o = http::open(&to, "GET", &release::recent(), "Accept: application/vnd.github+json\r\n", &[], 12, &Halt::default()).map_err(drop)?;
    if o.status != 200 {
        return Err(());
    }
    release::newest(&o.rest().map_err(drop)?)
}

/// Mengunduh programnya ke folder data. Isinya dikembalikan hanya bila persis sama dengan yang dirilis.
fn download(r: &Release, folder: &Path, server: &Option<Server>, halt: &Halt, tell: &dyn Fn(u8)) -> Option<Vec<u8>> {
    let (real, path) = feed::address(&r.file)?;
    let o = http::open(&place(real, server), "GET", &path, "", &[], 30, halt).ok().filter(|o| o.status == 200)?;
    fs::create_dir_all(folder).ok()?;
    let file = folder.join(r.name());
    let mut to = fs::File::create(&file).ok()?;
    let (from, mut done, mut last, mut part) = (Instant::now(), 0, 0, vec![0u8; 80 << 10]);
    loop {
        let n = o.read(&mut part).ok()?;
        if n == 0 {
            break;
        }
        done += n as u64;
        if done > r.size || from.elapsed() > LONGEST {
            return None;
        }
        to.write_all(&part[..n]).ok()?;
        let percent = (done * 100 / r.size) as u8;
        if percent != last {
            last = percent;
            tell(percent);
        }
    }
    drop(to);
    fs::read(&file).ok().filter(|data| r.matches(data))
}

impl Part for Update {
    fn name(&self) -> &'static str {
        NAME
    }
    fn act(&mut self, a: &mut App, what: &str, _n: i64, now: f64) {
        match what {
            "tekan" if self.found.is_some() => self.install(a, now),
            "tekan" if !self.working() => {
                self.asked = true;
                self.check(a, now);
            }
            "pasang" => self.install(a, now),
            _ => {}
        }
    }
    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, now: f64) {
        match news.downcast::<Done>().map(|d| *d) {
            Ok(Done::Checked(got)) => self.checked(a, got, now),
            Ok(Done::Percent(n)) if self.state == State::Downloading => {
                self.percent = Some(n);
                a.redraw();
                a.repaint_options();
            }
            Ok(Done::Replaced(done)) => self.replaced(a, done, now),
            _ => {}
        }
    }
    /// Juga dipanggil sekali saat aplikasi dimulai. Salinan dengan folder data sendiri tidak memeriksa sendiri.
    fn settings_changed(&mut self, a: &mut App, _before: &Settings, now: f64) {
        if !self.started && !cfg!(test) && self.data == crate::default_folder() {
            self.start(a, now);
        }
    }
    fn second(&mut self, a: &mut App, now: f64) {
        if !self.started || now < self.next {
            return;
        }
        self.next = now + MINUTE;
        if self.litter {
            self.litter = !program::sweep(&self.exe);
        }
        self.watch(a, now);
    }
    fn quit(&mut self, _a: &mut App) {
        self.halt.stop();
        drop(self.gate.lock());
    }
}

/// Dua baris teratas di Pengaturan, bagian Tentang.
pub fn rows(r: &mut Rows, a: &App) {
    let u = a.part::<Update>();
    let (state, found) = u.map_or((State::Idle, false), |u| (u.state, u.found.is_some()));
    let label = match (u.and_then(|u| u.percent), state) {
        (Some(n), _) => f("Mengunduh {0}%", &[&n]),
        (_, State::Checking) => t("Sedang mengecek"),
        (_, State::Downloading) => t("Sedang mengunduh"),
        _ => t(if found { "Perbarui" } else { "Cek pembaruan" }),
    };
    r.item(concat!("KCG Notch Rust ", env!("CARGO_PKG_VERSION")), Editor::Press { label, on: !matches!(state, State::Checking | State::Downloading), call: (NAME, "tekan", 0) });
    r.toggle("Beri tahu bila ada versi baru", a.set.update_check, |s, v| s.update_check = v);
}

#[cfg(test)]
impl Update {
    /// Keadaan karangan untuk foto: versi yang ditemukan, dan persen unduhannya.
    pub fn sample(&mut self, found: bool, percent: Option<u8>) {
        self.found = found.then(|| Release { version: Version(9, 9, 9), file: String::new(), size: 2_400_000, sha256: String::new() });
        (self.state, self.percent) = (if percent.is_some() { State::Downloading } else if found { State::Available } else { State::Idle }, percent);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        core::release::tests::listed,
        win::http::fake::{Seen, answer, chunk, flow, serve},
    };
    use std::net::TcpStream;

    const NEW: &str = "program versi baru, dua puluh tujuh huruf lebih";

    /// Aplikasi uji dengan program karangan di folder sementara, dan GitHub tiruan yang mengirim daftar lalu berkas ini.
    fn app(name: &str, list: serde_json::Value, file: impl Fn(&mut TcpStream) + Send + 'static) -> (App, Seen) {
        let list = list.to_string();
        let (server, seen) = serve(move |_, head, s| if head.contains("/releases?per_page=30 ") { answer(s, 200, "", &list) } else { file(s) });
        let mut a = App::trial(name);
        fs::create_dir_all(Path::new(&a.folder()).join("program")).unwrap();
        fs::write(exe(&a), "program versi lama").unwrap();
        let (exe, now) = (exe(&a), 0.0);
        with(&mut a, |u, a| {
            (u.exe, u.server) = (exe, Some(server));
            u.start(a, now);
        });
        (a, seen)
    }
    fn exe(a: &App) -> PathBuf {
        Path::new(&a.folder()).join("program").join("kcgnotch.exe")
    }
    fn with<T>(a: &mut App, f: impl FnOnce(&mut Update, &mut App) -> T) -> T {
        let mut out = None;
        a.with::<Update>(|u, a| out = Some(f(u, a)));
        out.unwrap()
    }
    fn part(a: &App) -> &Update {
        a.part::<Update>().unwrap()
    }
    fn press(a: &mut App) {
        a.order((NAME, "tekan", 0));
        a.until("pembaruan", |a| !part(a).working());
    }
    fn files(a: &App) -> Vec<String> {
        let mut all: Vec<_> = fs::read_dir(exe(a).parent().unwrap()).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        all.sort();
        all
    }
    /// Programnya masih yang lama, tanpa sisa apa pun.
    fn untouched(a: &App) -> bool {
        files(a) == ["kcgnotch.exe"] && fs::read_to_string(exe(a)).unwrap() == "program versi lama" && !part(a).folder().exists() && !a.finished()
    }
    fn end(a: App) {
        let _ = fs::remove_dir_all(a.folder());
    }

    #[test]
    fn ditemukan_ditawarkan_lalu_dipasang() {
        let list = serde_json::json!([listed("0.0.1", b"x"), listed("98.0.0", b"y"), listed("99.1.0", NEW.as_bytes())]);
        let (mut a, seen) = app("baru-pasang", list, |s| {
            flow(s);
            for part in NEW.as_bytes().chunks(9) {
                chunk(s, std::str::from_utf8(part).unwrap());
                std::thread::sleep(Duration::from_millis(15));
            }
            chunk(s, "");
        });
        with(&mut a, |u, a| u.watch(a, 0.0));
        a.until("ditawarkan", |a| a.alert.is_some());
        let offer = a.alert.take().unwrap();
        assert_eq!((offer.title.as_str(), offer.text.as_str(), offer.persistent), ("KCG Notch 99.1.0 tersedia", "Unduhannya 1 MB. KCG Notch tertutup sebentar, lalu terbuka lagi sendiri.", true));
        assert_eq!(offer.actions, [("Perbarui".to_owned(), (NAME, "pasang", 0)), ("Nanti".to_owned(), (NAME, "nanti", 0))]);
        with(&mut a, |u, a| u.watch(a, 1.0));
        assert!(a.alert.is_none(), "ditawarkan lagi besok");

        a.order(offer.actions[0].1);
        assert_eq!(a.alert.take().map(|x| (x.title, x.logged)), Some(("Mengunduh KCG Notch 99.1.0".into(), false)));
        a.until("persennya", |a| part(a).percent().is_some());
        a.order((NAME, "pasang", 0)); // ditekan lagi selama mengunduh
        a.until("selesai", App::finished);
        assert_eq!(files(&a), ["kcgnotch.dijalankan", "kcgnotch.exe", "kcgnotch.exe.lama"]);
        assert_eq!((fs::read_to_string(exe(&a)).unwrap().as_str(), fs::read_to_string(exe(&a).with_extension("exe.lama")).unwrap().as_str()), (NEW, "program versi lama"));
        assert_eq!(fs::read_to_string(exe(&a).with_extension("dijalankan")).unwrap(), a.again(None).join(" "));
        assert!(!part(&a).folder().exists());
        let heads: Vec<String> = seen.lock().unwrap().iter().map(|x| x.0.clone()).collect();
        assert_eq!(heads.len(), 2, "sekali daftar, sekali unduh");
        let file = listed("99.1.0", NEW.as_bytes())["assets"][1]["browser_download_url"].as_str().unwrap().to_owned();
        assert!(heads[0].starts_with("GET /repos/forrealss/kcg-notch-rust/releases?per_page=30 ") && heads[1].starts_with(&format!("GET {} ", file.strip_prefix("https://github.com").unwrap())));
        let user = std::env::var(if cfg!(windows) { "USERNAME" } else { "USER" }).map_or("cookie".into(), |u| u.to_lowercase());
        assert!(heads.iter().map(|h| h.to_lowercase()).all(|h| [user.as_str(), "cookie", "authorization"].iter().all(|x| !h.contains(x))));

        // Saat dibuka lagi sisanya dibuang, dan pengguna dikabari sekali.
        let mut saved: Saved = a.store().load(FILE);
        saved.version = "0.0.9".into();
        a.store().save(FILE, &saved);
        with(&mut a, |u, a| u.start(a, 0.0));
        assert_eq!(files(&a), ["kcgnotch.dijalankan", "kcgnotch.exe"]);
        assert_eq!(a.alert.take().map(|x| (x.title, x.text)), Some(("KCG Notch sudah diperbarui".into(), format!("Sekarang versi {}.", Version::own()))));
        with(&mut a, |u, a| u.start(a, 0.0));
        assert!(a.alert.is_none());
        end(a);
    }

    #[test]
    fn berkas_yang_tidak_cocok_tidak_pernah_dijalankan() {
        let other: String = NEW.chars().rev().collect();
        let cases: [(&str, String, u32); 5] = [("isi lain", other, 200), ("terpotong", NEW[..20].into(), 200), ("kepanjangan", format!("{NEW}!"), 200), ("kosong", String::new(), 200), ("tidak ada", NEW.into(), 404)];
        for (i, (why, body, status)) in cases.into_iter().enumerate() {
            let (mut a, _) = app(&format!("baru-tolak{i}"), serde_json::json!([listed("99.0.0", NEW.as_bytes())]), move |s| answer(s, status, "", &body));
            press(&mut a);
            assert_eq!(part(&a).state, State::Available, "{why}");
            a.alert = None;
            press(&mut a);
            a.alert.take();
            a.until(why, |a| a.today.iter().any(|e| e.title == "KCG Notch belum bisa diperbarui"));
            assert!(untouched(&a) && part(&a).state == State::Available && part(&a).opened.is_empty(), "{why}: {:?}", files(&a));
            end(a);
        }
    }

    #[test]
    fn folder_yang_tidak_bisa_ditulis_diarahkan_ke_halaman_unduhan() {
        let list = || serde_json::json!([listed("99.0.0", NEW.as_bytes())]);
        let page = format!("https://github.com/forrealss/kcg-notch-rust/releases/tag/{}99.0.0", release::TAG);
        // Dijalankan dari folder hasil membangun sendiri: tidak ada yang diunduh.
        let (mut a, seen) = app("baru-proyek", list(), |s| answer(s, 200, "", NEW));
        fs::create_dir(exe(&a).with_file_name("deps")).unwrap();
        press(&mut a);
        press(&mut a);
        assert_eq!((part(&a).opened.as_str(), seen.lock().unwrap().len(), part(&a).state), (page.as_str(), 1, State::Available));
        end(a);
        // Penggantiannya ditolak di tengah jalan.
        let (mut a, _) = app("baru-ditolak", list(), |s| answer(s, 200, "", NEW));
        press(&mut a);
        fs::create_dir(exe(&a).with_extension("exe.baru")).unwrap();
        press(&mut a);
        assert_eq!(part(&a).opened, page);
        assert!(a.today.iter().any(|e| e.text.starts_with("Programnya tidak bisa diganti di folder ini.")));
        fs::remove_dir(exe(&a).with_extension("exe.baru")).unwrap();
        assert!(untouched(&a));
        end(a);
    }

    /// GitHub mengalihkan setiap unduhan ke server berkasnya.
    #[test]
    fn unduhan_yang_dialihkan_diikuti() {
        let data = NEW.as_bytes();
        let (server, seen) = serve(|n, _, s| if n == 0 { answer(s, 302, "Location: /berkas?tanda=1\r\n", "") } else { answer(s, 200, "", NEW) });
        let r = release::newest(&serde_json::to_vec(&[listed("99.0.0", data)]).unwrap()).unwrap().unwrap();
        let folder = std::env::temp_dir().join(format!("kcgnotch-alih-{}", std::process::id()));
        let told = std::cell::RefCell::new(vec![]);
        assert_eq!(download(&r, &folder, &Some(server), &Halt::default(), &|n| told.borrow_mut().push(n)).as_deref(), Some(data));
        assert_eq!((seen.lock().unwrap().len(), told.borrow().last()), (2, Some(&100)));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn belum_ada_rilis_sudah_terbaru_dan_tanpa_internet() {
        let own = Version::own().to_string();
        for (i, (list, state)) in [(serde_json::json!([]), State::Empty), (serde_json::json!([listed(&own, b"x")]), State::Current), (serde_json::json!({ "message": "x" }), State::Failed)].into_iter().enumerate() {
            let (mut a, _) = app(&format!("baru-tidak{i}"), list, |s| answer(s, 500, "", ""));
            with(&mut a, |u, a| u.watch(a, 0.0));
            a.until("hasilnya", |a| !part(a).working());
            assert_eq!(part(&a).state, state);
            assert!(a.alert.is_none() && part(&a).found.is_none());
            // Yang berhasil ditanyakan lagi besok, yang gagal sejam lagi.
            assert_eq!(a.store().load::<Saved>(FILE).at > 0, state != State::Failed);
            with(&mut a, |u, a| u.watch(a, RETRY - 1.0));
            assert!(!part(&a).working());
            with(&mut a, |u, a| u.watch(a, RETRY));
            assert_eq!(part(&a).working(), state == State::Failed);
            a.until("selesai", |a| !part(a).working());
            end(a);
        }
    }

    #[test]
    fn jadwal_dan_pilihan_pengguna() {
        let (mut a, seen) = app("baru-jadwal", serde_json::json!([listed("99.0.0", b"x")]), |s| answer(s, 500, "", ""));
        let watch = |a: &mut App, now: f64| {
            with(a, |u, a| u.watch(a, now));
            a.until("pemeriksaan", |a| !part(a).working());
        };
        a.set.update_check = false;
        watch(&mut a, 0.0);
        a.set.update_check = true;
        a.part_mut::<Update>().unwrap().saved.at = unix_ms() - EVERY / 2;
        watch(&mut a, 0.0);
        assert!(seen.lock().unwrap().is_empty(), "dimatikan, atau belum sehari");
        // Jam yang pernah salah ke masa depan tidak menghentikannya. Yang ditemukan dalam mode tenang ditawarkan sesudahnya.
        a.part_mut::<Update>().unwrap().saved.at = unix_ms() + 10 * EVERY;
        a.set.quiet_mode = true;
        watch(&mut a, 0.0);
        assert!(part(&a).found.is_some() && a.alert.is_none() && a.today.is_empty());
        a.set.quiet_mode = false;
        watch(&mut a, 1.0);
        assert_eq!((a.alert.take().map(|x| x.title), seen.lock().unwrap().len()), (Some("KCG Notch 99.0.0 tersedia".into()), 1));
        // Tiap detik dipanggil, tetapi jadwalnya dilihat sekali semenit.
        a.part_mut::<Update>().unwrap().saved.at = 0;
        with(&mut a, |u, a| u.second(a, MINUTE - 1.0));
        assert!(a.alert.is_none());
        with(&mut a, |u, a| u.second(a, MINUTE));
        assert!(a.alert.take().is_some());
        end(a);
    }

    #[test]
    fn ditutup_selama_mengunduh_tidak_mengganti_apa_pun() {
        let (mut a, _) = app("baru-tutup", serde_json::json!([listed("99.0.0", NEW.as_bytes())]), |s| {
            flow(s);
            chunk(s, &NEW[..10]);
            std::thread::sleep(Duration::from_millis(500));
            chunk(s, &NEW[10..]);
            chunk(s, "");
        });
        press(&mut a);
        a.order((NAME, "pasang", 0));
        a.until("mulai mengunduh", |a| part(a).percent().is_some());
        with(&mut a, |u, a| u.quit(a));
        std::thread::sleep(Duration::from_millis(800));
        assert_eq!(files(&a), ["kcgnotch.exe"]);
        assert_eq!(fs::read_to_string(exe(&a)).unwrap(), "program versi lama");
        end(a);
    }

    /// Hanya membaca daftar rilis umum, tanpa data apa pun dan tanpa mengunduh programnya.
    #[test]
    #[ignore = "butuh internet"]
    fn daftar_rilis_asli() {
        let got = ask(&Some(Server { host: release::HOST.into(), port: 443, secure: true })).expect("GitHub tidak terjangkau");
        println!("{got:?}");
        assert!(got.is_none_or(|r| r.file.starts_with("https://github.com/") && r.sha256.len() == 64));
    }
}
