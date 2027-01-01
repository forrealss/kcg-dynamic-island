//! Cadangan harian yang dibuat sendiri di latar belakang, dan pemulihannya. Juga mengabarkan data yang rusak, terkunci,
//! atau tidak bisa disimpan.
use super::Part;
use crate::{
    app::{Alert, App},
    clock::{DAY, day_of, local},
    core::{
        backups::{self, Applied, Refusal},
        culture::clock,
        safe::{self, Trouble},
        tasks::day_inline,
    },
    lang::{f, t},
    news::News,
    options::{Action, Editor, Rows, Value},
    settings::Settings,
    win::shell,
};
use std::{
    any::Any,
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        Foundation::HWND,
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree},
        UI::{
            Shell::{Common::COMDLG_FILTERSPEC, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FileOpenDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH},
            WindowsAndMessaging::{IDYES, MB_ICONQUESTION, MB_SETFOREGROUND, MB_YESNO, MessageBoxW},
        },
    },
    core::{HSTRING, w},
};

const NAME: &str = "cadangan";
const MINUTE: f64 = 60_000.0;
/// Pemeriksaan pertama tidak ikut memperlambat saat baru masuk Windows.
const FIRST: f64 = 4.0 * MINUTE;
const CHECK: f64 = 20.0 * MINUTE;
const RETRY: f64 = 60.0 * MINUTE;

/// Untuk apa cadangannya dibuat.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Why {
    Daily,
    Asked,
    /// Data sekarang, sebelum diganti cadangan yang sudah disiapkan.
    Restore,
}

enum Done {
    /// Cadangan terakhir, dan apakah sudah ada yang bertanggal hari ini. `daily`: buatkan bila belum.
    Listed { last: Option<i64>, today: bool, daily: bool },
    Made(Result<i64, &'static str>, Why),
    Prepared(Result<(), Refusal>),
}

pub struct Backup {
    data: PathBuf,
    next: f64,
    last: Option<i64>,
    busy: bool,
    /// Alasan cadangan terakhir gagal.
    problem: String,
    told: bool,
    /// Jendela Pengaturan terbuka, dan daftarnya sudah dibaca untuk itu.
    seen: bool,
    /// Hasil pemulihan saat aplikasi dimulai, yang belum dikabarkan.
    pub applied: Applied,
    /// Kapan kegagalan menyimpan boleh dikabarkan lagi.
    quiet_until: f64,
}

impl Backup {
    pub fn new(data: PathBuf) -> Backup {
        Backup { data, next: FIRST, last: None, busy: false, problem: String::new(), told: false, seen: false, applied: Applied::Nothing, quiet_until: f64::MIN }
    }
    /// Belum pernah mencadangkan, untuk difoto.
    #[cfg(test)]
    pub fn unused(&mut self) {
        (self.last, self.busy) = (None, false);
    }
    fn folder(&self, s: &Settings) -> PathBuf {
        if s.backup_folder.is_empty() { backups::default_folder(&self.data) } else { s.backup_folder.clone().into() }
    }
    /// Folder pilihan pengguna, lalu folder bawaan bila yang pertama tidak bisa dipakai, misalnya disk luar yang dilepas.
    fn folders(&self, s: &Settings) -> Vec<PathBuf> {
        let (chosen, usual) = (self.folder(s), backups::default_folder(&self.data));
        let same = chosen.to_string_lossy().to_lowercase() == usual.to_string_lossy().to_lowercase();
        if same { vec![usual] } else { vec![chosen, usual] }
    }

    /// Foldernya bisa berada di jaringan yang lambat, jadi dibaca di latar.
    fn look(&self, a: &App, daily: bool) {
        let (folders, link, day) = (self.folders(&a.set), a.link(), day_of(local()));
        std::thread::spawn(move || {
            let all: Vec<i64> = folders.iter().flat_map(|f| backups::list(f)).map(|b| b.at).collect();
            // Yang dihitung tanggal hari ini: jam komputer yang pernah salah tidak boleh menghentikan cadangan.
            let done = Done::Listed { last: all.iter().copied().max(), today: all.iter().any(|at| day_of(*at) == day), daily };
            link.send(News::Part(NAME, Box::new(done)));
        });
    }

    fn make(&mut self, a: &mut App, why: Why) {
        self.busy = true;
        a.flush();
        a.repaint_options();
        let (data, folders, link) = (self.data.clone(), self.folders(&a.set), a.link());
        std::thread::spawn(move || {
            let make = |to: &PathBuf| match backups::create(&data, to, local()) {
                Ok(Some(b)) => Some(Ok(b.at)),
                Ok(None) => Some(Err("Data HanzDeck rusak. Cadangan lama tetap disimpan.")),
                Err(_) => None,
            };
            let made = folders.iter().find_map(make).unwrap_or(Err("Foldernya tidak bisa ditulis."));
            if why == Why::Restore && made.is_err() {
                backups::discard(&data);
            }
            link.send(News::Part(NAME, Box::new(Done::Made(made, why))));
        });
    }
    fn made(&mut self, a: &mut App, made: Result<i64, &'static str>, why: Why, now: f64) {
        self.busy = false;
        match made {
            Ok(at) => (self.last, self.problem) = (Some(at), String::new()),
            Err(problem) => self.problem = t(problem),
        }
        match (why, made.is_ok()) {
            (Why::Daily, true) => {}
            (Why::Daily, false) => {
                self.next = now + RETRY;
                if !self.told && self.last.is_none_or(|at| local() - at >= 3 * DAY) {
                    self.told = true;
                    a.announce(Alert { warn: true, click: Some((NAME, "atur", 0)), ..Alert::new("\u{E783}", t("Data belum bisa dicadangkan"), &self.problem) }, now);
                }
            }
            (Why::Asked, true) => a.say(t("Cadangan dibuat."), None),
            (Why::Asked, false) => a.say(f("Cadangan belum bisa dibuat. {0}", &[&self.problem]), None),
            (Why::Restore, true) => self.start_again(a),
            (Why::Restore, false) => a.say(f("Data sekarang belum bisa dicadangkan, jadi pemulihan dibatalkan. {0}", &[&self.problem]), None),
        }
        a.repaint_options();
    }

    /// Menyiapkan cadangan ini, mencadangkan data sekarang, lalu memulai ulang HanzDeck. Yang ditolak tidak mengubah apa pun.
    pub fn restore(&mut self, a: &mut App, file: PathBuf) {
        if self.busy {
            return a.say(t("Cadangan lain sedang dibuat. Coba lagi sebentar."), None);
        }
        self.busy = true;
        a.repaint_options();
        let (data, link) = (self.data.clone(), a.link());
        std::thread::spawn(move || link.send(News::Part(NAME, Box::new(Done::Prepared(backups::prepare(&data, &file))))));
    }
    fn prepared(&mut self, a: &mut App, done: Result<(), Refusal>) {
        self.busy = false;
        match done {
            // Yang hanya ada di memori tidak bisa ikut dicadangkan.
            Ok(()) if safe::locked(&self.data) => self.start_again(a),
            Ok(()) => self.make(a, Why::Restore),
            Err(Refusal::Broken) => a.say(t("Ini bukan cadangan HanzDeck yang utuh. Tidak ada yang diubah."), None),
            Err(Refusal::Other) => a.say(t("Cadangan ini dibuat HanzDeck versi C#, dan belum bisa dibaca di versi ini. Tidak ada yang diubah."), None),
        }
        a.repaint_options();
    }
    fn start_again(&self, a: &mut App) {
        if !a.restart(Some("Umum")) {
            backups::discard(&self.data);
            a.say(t("Windows menolak perubahan ini."), None);
        }
    }

    /// Mengabarkan yang terjadi pada berkas datanya.
    fn tell(&mut self, a: &mut App, now: f64) {
        if std::mem::replace(&mut self.applied, Applied::Nothing) == Applied::Failed {
            let text = t("Ada berkas yang sedang dipakai program lain. Data yang sekarang tetap utuh; coba lagi dari Pengaturan.");
            a.announce(Alert { warn: true, persistent: true, click: Some((NAME, "atur", 0)), ..Alert::new("\u{E783}", t("Cadangan belum bisa dipulihkan"), text) }, now);
        }
        let all = safe::troubles(&self.data);
        if all.is_empty() {
            return;
        }
        let names = |what: Trouble| {
            let kept: Vec<String> = all.iter().filter(|x| x.1 == what).map(|x| safe::aside(Path::new(&x.0)).display().to_string()).collect();
            (!kept.is_empty()).then(|| kept.join(", "))
        };
        // Di versi C# semua datanya ada di satu berkas.
        let named = |text: &str, names: &str| t(text).replace("data.db.rusak", names);
        if names(Trouble::Locked).is_some() {
            let text = t("Mungkin sedang dipakai program lain atau disknya penuh. Catatan dan tugas baru hilang saat HanzDeck ditutup. Coba mulai ulang.");
            let actions = vec![(t("Mulai ulang HanzDeck"), (NAME, "mulai-ulang", 0))];
            a.announce(Alert { warn: true, persistent: true, actions, ..Alert::new("\u{E783}", t("Data HanzDeck tidak bisa dibuka"), text) }, now);
        }
        if let Some(n) = names(Trouble::Rescued) {
            let text = named("Data yang rusak disimpan sebagai data.db.rusak. Perubahan setelah cadangan terakhir mungkin tidak ada.", &n);
            a.announce(Alert { persistent: true, ..Alert::new("\u{E777}", t("Data dipulihkan dari cadangan"), text) }, now);
        }
        if let Some(n) = names(Trouble::Reset) {
            let text = named("Belum ada cadangan, jadi dimulai dari kosong. Data yang rusak disimpan sebagai data.db.rusak.", &n);
            a.announce(Alert { warn: true, persistent: true, ..Alert::new("\u{E783}", t("Data HanzDeck rusak"), text) }, now);
        }
        // Setelan yang gagal disimpan sudah dijelaskan di jendela Pengaturan.
        if all.iter().any(|x| x.1 == Trouble::Unsaved && x.0 != "pengaturan.json") && now >= self.quiet_until {
            self.quiet_until = now + 30.0 * MINUTE;
            let text = t("Disknya mungkin penuh, atau datanya sedang dipakai program lain.");
            a.announce(Alert { warn: true, persistent: true, ..Alert::new("\u{E783}", t("Perubahan tidak tersimpan"), text) }, now);
        }
    }
}

impl Part for Backup {
    fn name(&self) -> &'static str {
        NAME
    }
    fn act(&mut self, a: &mut App, what: &str, _n: i64, _now: f64) {
        let owner = a.options_hwnd().0 as isize;
        match what {
            "buat" if !self.busy => self.make(a, Why::Asked),
            "pilih" => {
                let folder = self.folder(&a.set);
                a.on_shell(
                    move || choose(HWND(owner as *mut _), &folder),
                    |a, file| {
                        if let Some(file) = file {
                            a.with::<Backup>(|b, a| b.restore(a, file));
                        }
                    },
                );
            }
            "ganti-folder" => a.on_shell(
                move || shell::pick_folder(HWND(owner as *mut _), &t("Pilih folder cadangan")),
                |a, folder| {
                    if let Some(folder) = folder {
                        a.change(|s| s.backup_folder = folder);
                    }
                },
            ),
            "folder-bawaan" => a.change(|s| s.backup_folder.clear()),
            "buka-folder" => {
                let folder = self.folder(&a.set);
                a.background(
                    move || folder.is_dir().then_some(folder),
                    |a, folder| match folder {
                        Some(f) => shell::open(&f.to_string_lossy()),
                        None => a.say(t("Belum ada cadangan."), None),
                    },
                );
            }
            "atur" => a.open_options(Some("Umum")),
            "mulai-ulang" => drop(a.restart(None)),
            _ => {}
        }
    }
    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, now: f64) {
        match news.downcast::<Done>().map(|d| *d) {
            Ok(Done::Listed { last, today, daily }) => {
                self.last = last;
                a.repaint_options();
                if daily && !today && !self.busy {
                    self.make(a, Why::Daily);
                }
            }
            Ok(Done::Made(made, why)) => self.made(a, made, why, now),
            Ok(Done::Prepared(done)) => self.prepared(a, done),
            Err(_) => {}
        }
    }
    fn settings_changed(&mut self, a: &mut App, before: &Settings, _now: f64) {
        if before.backup_folder != a.set.backup_folder {
            self.look(a, false);
        }
    }
    fn step(&mut self, a: &mut App, _now: f64) {
        if a.options.is_some() != self.seen {
            self.seen = !self.seen;
            if self.seen {
                self.look(a, false);
            }
        }
    }
    fn second(&mut self, a: &mut App, now: f64) {
        self.tell(a, now);
        if now >= self.next && !self.busy && a.set.backup_on && !safe::locked(&self.data) && !a.screen_busy() {
            self.next = now + CHECK;
            self.look(a, true);
        }
    }
}

/// Misalnya "Terakhir hari ini 14.05".
fn state(at: i64, now: i64) -> String {
    f("Terakhir {0}", &[&format!("{} {}", day_inline(at, now), clock(at))])
}

/// Baris di Pengaturan, bagian Umum.
pub fn rows(r: &mut Rows, a: &App) {
    let Some(b) = a.part::<Backup>() else { return };
    let s = &a.set;
    r.head("Cadangan data");
    r.toggle("Cadangkan otomatis setiap hari", s.backup_on, |s, v| s.backup_on = v);
    let state = match b.last {
        _ if b.busy => t("Sedang mencadangkan"),
        Some(at) => state(at, local()),
        None => t("Belum ada cadangan"),
    };
    r.item("Cadangkan sekarang", Editor::Press { label: t("Cadangkan"), on: !b.busy, call: (NAME, "buat", 0) }).value = Some(Value::State(state));
    let button = |label: &'static str, what: &'static str| (label, Action::Part((NAME, what, 0)));
    r.item("Folder cadangan", Editor::Buttons(vec![button("Buka folder", "buka-folder"), button("Ganti folder", "ganti-folder")])).status = s.backup_folder.clone();
    if !s.backup_folder.is_empty() {
        r.call("Simpan lagi di folder bawaan", "Kembalikan", (NAME, "folder-bawaan", 0));
    }
    r.call("Pulihkan dari cadangan", "Pilih cadangan", (NAME, "pilih", 0));
    r.note("Berisi catatan, tugas, keuangan, pengingat, kalender, dan pengaturan. API key tidak ikut. Empat belas cadangan terakhir disimpan; pilih folder OneDrive atau disk lain supaya tetap aman bila disk ini rusak.");
}

/// Memilih cadangan lalu memastikannya ke pengguna.
fn choose(owner: HWND, folder: &Path) -> Option<PathBuf> {
    let file = unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetTitle(&HSTRING::from(t("Pilih cadangan"))).ok()?;
        d.SetOptions(d.GetOptions().ok()? | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM).ok()?;
        d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("ZIP"), pszSpec: w!("*.zip") }]).ok()?;
        if let Ok(at) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(folder.as_os_str()), None) {
            let _ = d.SetFolder(&at);
        }
        d.Show(Some(owner)).ok()?;
        let path = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0.cast()));
        text?
    };
    let question = t("Semua catatan, tugas, keuangan, dan pengaturan diganti dengan isi cadangan ini, lalu HanzDeck dimulai ulang. Data sekarang dicadangkan dulu. Lanjutkan?");
    let answer = unsafe { MessageBoxW(Some(owner), &HSTRING::from(question), w!("HanzDeck"), MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND) };
    (answer == IDYES).then(|| file.into())
}

/// Foto baris cadangan dan pembaruan di Pengaturan, kartu peringatannya, dan notch tertutup selama mengunduh.
#[cfg(test)]
pub fn photos(a: &mut App, shot: &dyn Fn(&mut App, &str), save: &dyn Fn(&crate::gfx::Surface, &str)) {
    use super::update::Update;
    use crate::{geom::rect, gfx::Surface, options::SECTIONS};
    let before = a.set.clone();
    let options = |a: &mut App, title: &str, scroll: f32, name: &str| {
        let at = SECTIONS.iter().position(|s| s.title == title).unwrap();
        save(&a.option_photo_at(at, scroll).unwrap(), name);
    };
    for (folder, last, busy, name) in [("", None, false, "belum"), ("", Some(local() - 3600), false, "ada"), (r"D:\OneDrive\Cadangan HanzDeck", Some(local() - 2 * DAY), true, "sibuk")] {
        a.set.backup_folder = folder.into();
        a.with::<Backup>(|b, _| (b.last, b.busy) = (last, busy));
        options(a, "Umum", 1e6, &format!("cadangan-{name}"));
    }
    for (found, percent, name) in [(false, None, "cek"), (true, None, "ada"), (true, Some(42), "unduh")] {
        a.with::<Update>(|u, _| u.sample(found, percent));
        options(a, "Tentang", 0.0, &format!("pembaruan-{name}"));
    }
    a.options = None;
    let (to, track) = (Surface::new(640, 90).unwrap(), a.track.take());
    a.gfx().begin(&to).unwrap();
    a.gfx().place(2.0, 0.0, 0.0);
    let r = rect(20.0, 0.0, 280.0, 34.0);
    a.gfx().fill(r, 12.0, a.th.panel);
    a.paint_closed(a.gfx(), r, 0.0);
    a.gfx().end().unwrap();
    save(&to, "pembaruan-notch");
    a.track = track;
    a.with::<Update>(|u, a| {
        u.sample(true, None);
        u.offer(a, f64::from(1u32 << 20));
    });
    shot(a, "pembaruan-tawaran");
    a.alert = None;
    let text = t("Data yang rusak disimpan sebagai data.db.rusak. Perubahan setelah cadangan terakhir mungkin tidak ada.").replace("data.db.rusak", "catatan.rusak");
    a.announce(Alert { persistent: true, ..Alert::new("\u{E777}", t("Data dipulihkan dari cadangan"), text) }, f64::from(1u32 << 20));
    shot(a, "cadangan-dipulihkan");
    a.alert = None;
    a.with::<Update>(|u, _| u.sample(false, None));
    a.with::<Backup>(|b, _| (b.last, b.busy) = (None, false));
    (a.set, _) = (before, a.today.clear());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{core::notes::Notes, parts::coding};
    use std::fs;

    fn with<T>(a: &mut App, f: impl FnOnce(&mut Backup, &mut App) -> T) -> T {
        let mut out = None;
        a.with::<Backup>(|b, a| out = Some(f(b, a)));
        out.unwrap()
    }
    fn part(a: &App) -> &Backup {
        a.part::<Backup>().unwrap()
    }
    fn calm(a: &mut App) {
        a.until("cadangan", |a| !part(a).busy);
    }
    fn note(a: &mut App, text: &str) {
        a.keep_note(0, text);
    }
    fn notes(a: &App) -> Vec<String> {
        a.notes.items.iter().map(|n| n.text.clone()).collect()
    }
    fn all(a: &App) -> Vec<i64> {
        backups::list(&backups::default_folder(&part(a).data)).into_iter().map(|b| b.at).collect()
    }
    fn second(a: &mut App, now: f64) {
        with(a, |b, a| b.second(a, now));
    }

    /// Keterangan di kiri tombolnya paling lebar 200.
    #[test]
    fn waktu_cadangan_terakhir_muat_di_semua_bahasa() {
        let a = App::trial("cadangan-lebar");
        let now = crate::clock::days(2027, 1, 20) * DAY;
        for code in ["id", "en", "ms", "ru", "es"] {
            let _only = crate::lang::only(code);
            for at in [now, now - DAY, now - 9 * DAY, now - 27 * DAY].map(|d| d + 22 * 3600 + 48 * 60) {
                let text = state(at, now);
                let w = a.gfx().width(&text, crate::gfx::Txt::new(13.0, crate::theme::WHITE));
                assert!(w <= 200.0, "{code}: {text} ({w})");
            }
        }
        let _ = fs::remove_dir_all(a.folder());
    }

    #[test]
    fn harian_dibuat_sendiri_sekali_sehari() {
        let mut a = App::trial("cadangan-harian");
        note(&mut a, "isi");
        a.set.backup_on = false;
        second(&mut a, FIRST);
        a.set.backup_on = true;
        second(&mut a, FIRST - 1.0);
        assert!(part(&a).next == FIRST && all(&a).is_empty(), "belum waktunya, atau dimatikan");
        // Yang kemarin tidak menghalangi, juga yang bertanggal besok karena jam komputernya pernah salah.
        for days in [-1, 1] {
            backups::create(&part(&a).data, &backups::default_folder(&part(&a).data), local() + days * DAY).unwrap();
        }
        second(&mut a, FIRST);
        a.until("cadangan harian", |a| all(a).len() == 3 && !part(a).busy);
        assert!(all(&a).iter().any(|at| local() - at < 20));
        second(&mut a, FIRST + CHECK);
        a.until("sudah dibaca", |a| part(a).last == all(a).first().copied());
        assert_eq!((all(&a).len(), a.alert.is_none()), (3, true), "hari ini sudah ada, dan tidak perlu dikabarkan");
        let _ = fs::remove_dir_all(a.folder());
    }

    #[test]
    fn folder_pilihan_yang_lepas_diganti_folder_bawaan() {
        let mut a = App::trial("cadangan-folder");
        let bad = PathBuf::from(a.folder()).join("bukan-folder");
        fs::write(&bad, "").unwrap();
        a.set.backup_folder = bad.join("dalam").display().to_string();
        a.order((NAME, "buat", 0));
        calm(&mut a);
        assert!(part(&a).problem.is_empty() && all(&a).len() == 1);
        // Folder pilihan yang bisa dipakai didahulukan.
        let good = PathBuf::from(a.folder()).join("disk lain");
        a.set.backup_folder = good.display().to_string();
        a.order((NAME, "buat", 0));
        calm(&mut a);
        assert_eq!((backups::list(&good).len(), all(&a).len()), (1, 1));
        let _ = fs::remove_dir_all(a.folder());
    }

    #[test]
    fn kegagalan_dikabarkan_sekali_saja() {
        let mut a = App::trial("cadangan-gagal");
        fs::write(backups::default_folder(Path::new(&a.folder())), "bukan folder").unwrap();
        second(&mut a, FIRST);
        a.until("kabar gagal", |a| a.alert.is_some());
        let alert = a.alert.take().unwrap();
        assert_eq!((alert.title.as_str(), alert.text.as_str(), alert.warn, alert.click), ("Data belum bisa dicadangkan", "Foldernya tidak bisa ditulis.", true, Some((NAME, "atur", 0))));
        let next = part(&a).next;
        assert!(next >= RETRY, "dicoba lagi sejam kemudian");
        second(&mut a, next);
        assert_eq!(part(&a).next, next + CHECK);
        a.until("gagal lagi", |a| part(a).next < next + CHECK);
        assert!(a.alert.is_none());
        let _ = fs::remove_dir_all(a.folder());
    }

    #[test]
    fn dipulihkan_setelah_data_sekarang_dicadangkan() {
        let mut a = App::trial("cadangan-pulih");
        let folder = PathBuf::from(a.folder());
        note(&mut a, "sebelum");
        a.set.accent = "#BF5AF2".into();
        a.save();
        let old = backups::create(&folder, &folder.join("lain"), local() - 3600).unwrap().unwrap();
        note(&mut a, "sesudah");
        a.set.accent = "#0A84FF".into();
        fs::write(folder.join("hook-token.txt"), "token").unwrap();

        // Yang bukan cadangan tidak mengubah apa pun.
        let bad = folder.join("foto.zip");
        fs::write(&bad, "bukan cadangan").unwrap();
        with(&mut a, |b, a| b.restore(a, bad));
        calm(&mut a);
        assert!(!a.finished() && all(&a).is_empty() && !folder.join("pulihkan").exists());

        with(&mut a, |b, a| b.restore(a, old.path.clone()));
        with(&mut a, |b, a| b.restore(a, old.path)); // ditekan dua kali
        a.until("siap dimulai lagi", App::finished);
        assert_eq!((notes(&a).len(), all(&a).len()), (2, 1), "belum ditukar, dan data sekarang sudah dicadangkan");
        let (next, value) = (a.again(Some("Umum")), crate::win::program::value);
        assert_eq!(next.join(" "), format!("--lanjut {} --buka Umum --data {}", std::process::id(), folder.display()));
        assert_eq!(["--lanjut", "--buka", "--data"].map(|n| value(&next, n).unwrap().to_owned()), [std::process::id().to_string(), "Umum".into(), folder.display().to_string()]);
        assert!(value(&a.again(None), "--buka").is_none() && value(&["--data".to_owned()], "--data").is_none());
        drop(a);

        // Yang dilakukan `main` saat dibuka lagi.
        assert_eq!(backups::apply(&folder), Applied::Restored);
        let a = App::quiet(folder.clone()).unwrap();
        assert_eq!((notes(&a), a.set.accent.as_str()), (vec!["sebelum".to_owned()], "#BF5AF2"));
        assert!(folder.join("hook-token.txt").exists());
        // Dan pemulihannya sendiri bisa dibatalkan.
        let newest = backups::list(&backups::default_folder(&folder)).remove(0);
        backups::prepare(&folder, &newest.path).unwrap();
        backups::apply(&folder);
        let n: Notes = a.store().load("catatan.json");
        assert_eq!(n.items.len(), 2);
        let _ = fs::remove_dir_all(folder);
    }

    #[test]
    fn batal_bila_data_sekarang_tidak_bisa_dicadangkan() {
        let mut a = App::trial("cadangan-batal");
        let folder = PathBuf::from(a.folder());
        note(&mut a, "sekarang");
        a.save();
        let old = backups::create(&folder, &folder.join("lain"), local() - 3600).unwrap().unwrap();
        fs::write(backups::default_folder(&folder), "bukan folder").unwrap();
        with(&mut a, |b, a| b.restore(a, old.path));
        a.until("disiapkan", |a| !part(a).problem.is_empty());
        calm(&mut a);
        assert!(!a.finished() && !folder.join("pulihkan").exists());
        assert_eq!((backups::apply(&folder), notes(&a)), (Applied::Nothing, vec!["sekarang".to_owned()]));
        let _ = fs::remove_dir_all(folder);
    }

    #[test]
    fn data_rusak_dan_pemulihan_gagal_dikabarkan() {
        let a = App::trial("cadangan-kabar");
        let folder = PathBuf::from(a.folder());
        drop(a);
        fs::write(folder.join("catatan.json"), "{ rusak").unwrap();
        fs::write(folder.join("tugas.json"), "{ rusak").unwrap();
        let mut a = App::quiet(folder.clone()).unwrap();
        a.set.alert_volume = 0;
        a.part_mut::<Backup>().unwrap().applied = Applied::Failed;
        second(&mut a, 0.0);
        let first = a.alert.take().unwrap();
        assert_eq!((first.title.as_str(), first.click), ("Cadangan belum bisa dipulihkan", Some((NAME, "atur", 0))));
        second(&mut a, 0.0);
        assert!(a.alert.is_none(), "dikabarkan sekali");
        let told: Vec<_> = a.today.iter().map(|e| (e.title.clone(), e.text.clone())).collect();
        assert!(told.iter().any(|x| x.0 == "Data HanzDeck rusak" && x.1.contains("disimpan sebagai tugas.rusak, catatan.rusak.")), "{told:?}");
        // Token dan keadaan Ngoding bukan data yang dijaga di sini.
        assert!(a.part::<coding::Coding>().is_some());
        let _ = fs::remove_dir_all(folder);
    }
}
