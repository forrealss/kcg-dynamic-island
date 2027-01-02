//! Berkas .desktop: daftar aplikasi menurut standar desktop Linux, dan cara menjalankannya.
use super::{locale, tools};
use std::{
    collections::{BTreeMap, HashMap},
    env, fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant, SystemTime},
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    /// Nama berkasnya, misalnya firefox.desktop.
    pub id: String,
    pub file: PathBuf,
    pub name: String,
    pub exec: String,
    pub icon: String,
    /// Tidak diperlihatkan di menu desktopnya.
    pub hidden: bool,
    pub terminal: bool,
    /// Nama kelas jendelanya.
    pub class: String,
    pub folder: String,
}
type All = Arc<BTreeMap<String, Entry>>;

pub fn home() -> PathBuf {
    PathBuf::from(env::var_os("HOME").unwrap_or_default())
}
/// Folder standar dari variabelnya, atau dari letak lazimnya di folder pengguna.
pub fn base(variable: &str, usual: &str) -> PathBuf {
    env::var_os(variable).filter(|v| !v.is_empty()).map_or_else(|| home().join(usual), PathBuf::from)
}
/// Folder data milik pengguna lebih dulu, lalu milik semua orang.
pub fn data_folders() -> Vec<PathBuf> {
    let shared = env::var("XDG_DATA_DIRS").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let more = [home().join(".local/share/flatpak/exports/share"), "/var/lib/flatpak/exports/share".into(), "/var/lib/snapd/desktop".into()];
    let mut all = vec![base("XDG_DATA_HOME", ".local/share")];
    for f in shared.split(':').filter(|f| !f.is_empty()).map(PathBuf::from).chain(more) {
        if !all.contains(&f) {
            all.push(f);
        }
    }
    all
}

/// Folder yang dibaca dan kapan terakhir berubah.
type Stamps = Vec<(PathBuf, Option<SystemTime>)>;
fn changed(folder: &Path) -> Option<SystemTime> {
    fs::metadata(folder).and_then(|m| m.modified()).ok()
}
/// Semua aplikasi menurut nama berkasnya. Ratusan berkasnya hanya dibaca ulang bila ada yang dipasang atau dicopot.
pub fn all() -> All {
    static KEPT: Mutex<Option<(Instant, All, Stamps)>> = Mutex::new(None);
    if cfg!(test) {
        return All::default();
    }
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, all, folders)) = kept.as_mut() {
        if at.elapsed() < Duration::from_secs(20) {
            return all.clone();
        }
        if folders.iter().all(|(f, before)| changed(f) == *before) {
            *at = Instant::now();
            return all.clone();
        }
    }
    let languages = languages();
    let (mut found, mut folders) = (BTreeMap::new(), vec![]);
    for folder in data_folders().into_iter().map(|d| d.join("applications")) {
        walk(&folder, 3, &mut folders, &mut |file| {
            let id = file.strip_prefix(&folder).unwrap_or(file).to_string_lossy().replace('/', "-");
            // Milik pengguna datang lebih dulu, jadi menggantikan milik sistem yang namanya sama.
            if !found.contains_key(&id)
                && let Some(e) = read_as(&id, file, &languages)
            {
                found.insert(id, e);
            }
        });
    }
    let all = Arc::new(found);
    *kept = Some((Instant::now(), all.clone(), folders));
    all
}
fn walk(folder: &Path, deeper: u32, folders: &mut Stamps, found: &mut impl FnMut(&Path)) {
    folders.push((folder.to_owned(), changed(folder)));
    for e in fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()) {
        if e.extension().is_some_and(|x| x == "desktop") {
            found(&e);
        } else if deeper > 0 && e.is_dir() {
            walk(&e, deeper - 1, folders, found);
        }
    }
}
pub fn get(id: &str) -> Option<Entry> {
    all().get(id).cloned()
}

/// Akhiran nama terjemahan menurut bahasa desktopnya, yang paling tepat lebih dulu.
fn languages() -> Vec<String> {
    let display = locale::display();
    let short = display.split('-').next().unwrap_or_default().to_owned();
    vec![display.replace('-', "_"), short]
}
/// Membaca satu berkas; None bila bukan aplikasi.
pub fn read(file: &Path) -> Option<Entry> {
    read_as(&file.file_name()?.to_string_lossy(), file, &languages())
}
fn read_as(id: &str, file: &Path, languages: &[String]) -> Option<Entry> {
    parse(id, file, &String::from_utf8_lossy(&fs::read(file).ok()?), languages)
}

fn parse(id: &str, file: &Path, text: &str, languages: &[String]) -> Option<Entry> {
    let mut values: HashMap<&str, &str> = HashMap::new();
    let lines = text.lines().map(str::trim).skip_while(|l| *l != "[Desktop Entry]").skip(1).take_while(|l| !l.starts_with('['));
    for (k, v) in lines.filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('=')) {
        values.entry(k.trim_end()).or_insert(v.trim_start());
    }
    let value = |k: &str| values.get(k).map(|v| unescape(v)).unwrap_or_default();
    let on = |k: &str| values.get(k) == Some(&"true");
    if values.get("Type").is_some_and(|t| *t != "Application") {
        return None;
    }
    let name = languages.iter().map(|l| value(&format!("Name[{l}]"))).chain([value("Name")]).find(|n| !n.is_empty())?;
    // Ada yang hanya untuk desktop tertentu, misalnya halaman pengaturan GNOME.
    let desktop = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let here = |k: &str| values.get(k).map(|v| v.split(';').any(|d| !d.is_empty() && desktop.split(':').any(|n| n == d)));
    let elsewhere = here("OnlyShowIn") == Some(false) || here("NotShowIn") == Some(true);
    Some(Entry {
        id: id.into(),
        file: file.into(),
        name,
        exec: value("Exec"),
        icon: value("Icon"),
        hidden: on("NoDisplay") || on("Hidden") || elsewhere,
        terminal: on("Terminal"),
        class: value("StartupWMClass"),
        folder: value("Path"),
    })
}
fn unescape(text: &str) -> String {
    let (mut out, mut rest) = (String::new(), text.chars());
    while let Some(c) = rest.next() {
        match (c, if c == '\\' { rest.next() } else { None }) {
            ('\\', Some('s')) => out.push(' '),
            ('\\', Some('n')) => out.push('\n'),
            ('\\', Some('t')) => out.push('\t'),
            ('\\', Some('r')) => out.push('\r'),
            ('\\', Some('\\')) => out.push('\\'),
            ('\\', Some(other)) => out.extend(['\\', other]),
            _ => out.push(c),
        }
    }
    out
}

/// Memecah baris perintah menurut aturan kutip berkas .desktop.
pub fn split(line: &str) -> Vec<String> {
    let (mut all, mut now, mut quoted, mut any) = (vec![], String::new(), false, false);
    let mut rest = line.chars();
    while let Some(c) = rest.next() {
        match c {
            '\\' => now.extend(rest.next()),
            '"' => (quoted, any) = (!quoted, true),
            c if c.is_whitespace() && !quoted => {
                if any || !now.is_empty() {
                    all.push(std::mem::take(&mut now));
                }
                any = false;
            }
            c => now.push(c),
        }
    }
    if any || !now.is_empty() {
        all.push(now);
    }
    all
}

/// Kata pertama yang benar-benar nama programnya, sesudah awalan seperti "env A=1".
fn real(words: &[String]) -> Option<&String> {
    words.iter().find(|w| !w.is_empty() && !w.contains('=') && w.rsplit('/').next() != Some("env"))
}

impl Entry {
    /// Perintahnya dengan kode seperti %F yang sudah diisi.
    pub fn command(&self, files: &[String]) -> Vec<String> {
        let mut made = vec![];
        for part in split(&self.exec) {
            match part.as_str() {
                "%f" | "%u" => made.extend(files.first().cloned()),
                "%F" | "%U" => made.extend(files.iter().cloned()),
                "%i" if !self.icon.is_empty() => made.extend(["--icon".into(), self.icon.clone()]),
                "%c" => made.push(self.name.clone()),
                "%k" => made.push(self.file.to_string_lossy().into_owned()),
                "%i" | "%d" | "%D" | "%n" | "%N" | "%v" | "%m" => {}
                _ => {
                    // Kode juga boleh menempel, misalnya --file=%f.
                    let one = files.first().map_or("", String::as_str);
                    made.push(part.replace("%%", "\0").replace("%f", one).replace("%u", one).replace('\0', "%"));
                }
            }
        }
        made
    }
    /// Menerima berkas: 0 tidak sama sekali, 1 satu per satu, 2 sekaligus.
    pub fn takes(&self) -> u8 {
        if ["%F", "%U"].iter().any(|c| self.exec.contains(c)) { 2 } else { u8::from(["%f", "%u"].iter().any(|c| self.exec.contains(c))) }
    }
    /// Menjalankannya beserta argumen tambahan, tanpa menunggu.
    pub fn launch(&self, files: &[String], more: &[String]) -> Result<(), String> {
        let mut all = self.command(files);
        all.extend(more.iter().cloned());
        if self.terminal
            && let Some(t) = terminal()
        {
            all.splice(0..0, t);
        }
        let Some((program, arguments)) = all.split_first() else { return Err(self.file.display().to_string()) };
        start(program, arguments, Some(self.folder.as_str()).filter(|f| !f.is_empty()).map(Path::new))
    }
    /// Berkas program yang dijalankannya; kosong untuk pembungkus seperti "flatpak run", yang bukan programnya sendiri.
    pub fn program(&self) -> String {
        let all = self.command(&[]);
        let Some(first) = real(&all) else { return String::new() };
        let full = if first.starts_with('/') { Some(PathBuf::from(first)) } else { crate::win::program::find(first) };
        let path = full.map(|f| fs::canonicalize(&f).unwrap_or(f).to_string_lossy().into_owned()).unwrap_or_default();
        // Diperiksa sesudah tautannya diikuti, karena /snap/bin/firefox sebenarnya program snap.
        let name = path.rsplit('/').next().unwrap_or_default();
        let wraps = matches!(name, "flatpak" | "snap" | "sh" | "bash" | "dash" | "gjs-console" | "gjs" | "gapplication" | "pkexec" | "xdg-open") || name.starts_with("python");
        if wraps { String::new() } else { path }
    }
}

/// Menjalankan program dari alamat lengkapnya atau namanya.
pub fn start(program: &str, arguments: &[String], folder: Option<&Path>) -> Result<(), String> {
    let full = if program.contains('/') { PathBuf::from(program) } else { crate::win::program::find(program).ok_or_else(|| program.to_owned())? };
    tools::launch(&full, arguments, folder).map_err(|e| e.to_string())
}
/// Terminal beserta argumen untuk menjalankan program di dalamnya.
pub fn terminal() -> Option<Vec<String>> {
    let name = tools::first(&["xdg-terminal-exec", "x-terminal-emulator", "ptyxis", "gnome-terminal", "kgx", "konsole", "xfce4-terminal", "mate-terminal", "alacritty", "kitty", "foot", "xterm"])?;
    let run = match name {
        "xdg-terminal-exec" | "kitty" | "foot" => vec![],
        "gnome-terminal" | "ptyxis" => vec!["--"],
        "xfce4-terminal" | "mate-terminal" => vec!["-x"],
        _ => vec!["-e"],
    };
    Some([name].into_iter().chain(run).map(str::to_owned).collect())
}

/// Aplikasi pemilik jendela ini, dari yang dikatakan jendelanya sendiri, nama kelasnya, lalu berkas programnya.
/// `said` nomor aplikasi yang ditulis sebagian aplikasi di jendelanya, tanpa ".desktop". Kosong bila tidak dikenal.
pub fn of_window(said: &[String], classes: &[String], path: &str) -> String {
    let all = all();
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    let named = |name: &str| all.values().find(|e| same(e.id.trim_end_matches(".desktop"), name));
    let told = said.iter().find_map(|s| named(s.trim_end_matches(".desktop")));
    let class = || classes.iter().find_map(|c| all.values().find(|e| same(&e.class, c)));
    let id = || classes.iter().rev().find_map(|c| named(c));
    // "nautilus" milik org.gnome.Nautilus.desktop.
    let tail = || classes.iter().rev().find_map(|c| all.values().find(|e| e.id.trim_end_matches(".desktop").rsplit_once('.').is_some_and(|t| same(t.1, c))));
    told.or_else(class).or_else(id).or_else(tail).map(|e| e.id.clone()).unwrap_or_else(|| of_program(path))
}
/// Aplikasi yang menjalankan berkas program ini; kosong bila tidak dikenal.
pub fn of_program(path: &str) -> String {
    let Some(name) = path.rsplit('/').next().filter(|n| !n.is_empty()) else { return String::new() };
    let all = all();
    let shown = || all.values().filter(|e| !e.hidden);
    let exact = shown().find(|e| e.exec.contains(name) && e.program() == path);
    let same = |e: &&Entry| real(&split(&e.exec)).is_some_and(|p| p.rsplit('/').next() == Some(name));
    exact.or_else(|| shown().find(same)).map(|e| e.id.clone()).unwrap_or_default()
}

/// Nama yang dipakai kode bersama untuk pengelola berkas, misalnya di isi awal Dock.
pub const EXPLORER: &str = "Microsoft.Windows.Explorer";

/// Pengelola berkas bawaan desktop ini.
pub fn file_manager() -> Option<Entry> {
    static ID: OnceLock<String> = OnceLock::new();
    let chosen = ID.get_or_init(|| tools::read("xdg-mime", &["query", "default", "inode/directory"]).map(|t| t.trim().to_owned()).unwrap_or_default());
    let usual = ["org.gnome.Nautilus.desktop", "org.kde.dolphin.desktop", "nemo.desktop", "thunar.desktop", "caja.desktop", "pcmanfm.desktop", "pcmanfm-qt.desktop", "io.elementary.files.desktop"];
    [chosen.as_str()].into_iter().chain(usual).filter(|i| !i.is_empty()).find_map(get)
}
/// Aplikasi dari nomor yang disimpan KCG Notch.
pub fn find(id: &str) -> Option<Entry> {
    if id.eq_ignore_ascii_case(EXPLORER) { file_manager() } else { get(id).or_else(|| get(&format!("{id}.desktop"))) }
}
/// Nomor untuk disimpan KCG Notch; pengelola berkasnya memakai nama yang sama di semua sistem.
pub fn public(id: &str) -> String {
    if !id.is_empty() && file_manager().is_some_and(|f| f.id == id) { EXPLORER.into() } else { id.into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(text: &str) -> Option<Entry> {
        parse("a.desktop", Path::new("/usr/share/applications/a.desktop"), text, &["id_ID".into(), "id".into()])
    }

    #[test]
    fn nama_terjemahan_dan_isinya() {
        let e = entry("# x\n[Desktop Entry]\nType=Application\nName=Files\nName[de]=Dateien\nName[id]=Berkas\nExec=nautilus --new-window %U\nIcon=org.gnome.Nautilus\nStartupWMClass=nautilus\nNoDisplay=true\n[Desktop Action baru]\nName=Lain\nExec=salah\n").unwrap();
        assert_eq!((e.name.as_str(), e.exec.as_str(), e.class.as_str(), e.hidden), ("Berkas", "nautilus --new-window %U", "nautilus", true));
        assert!(entry("[Desktop Entry]\nType=Link\nName=Situs\nURL=https://contoh.id\n").is_none());
        assert!(entry("[Desktop Entry]\nType=Application\nExec=x\n").is_none(), "tanpa nama");
    }

    #[test]
    fn perintah_dipecah_menurut_kutipnya() {
        assert_eq!(split(r#""/opt/App Saya/app" --judul "a \"b\" \\ c"  ekor"#), ["/opt/App Saya/app", "--judul", r#"a "b" \ c"#, "ekor"]);
        assert_eq!(split(r#"a "" b"#), ["a", "", "b"]);
        let e = Entry { exec: "app --icon=%i %F --tutup %% %c".into(), name: "Nama".into(), ..Default::default() };
        assert_eq!(e.command(&["/a b.txt".into(), "/c.txt".into()]), ["app", "--icon=%i", "/a b.txt", "/c.txt", "--tutup", "%", "Nama"]);
        assert_eq!(e.takes(), 2);
        let e = Entry { exec: "env A=1 app --berkas=%f".into(), ..Default::default() };
        assert_eq!((e.command(&["/x".into()]).pop().unwrap(), e.command(&[]).pop().unwrap(), e.takes()), ("--berkas=/x".into(), "--berkas=".into(), 1));
        assert_eq!([real(&split("/usr/bin/env A=1 B=2 /snap/bin/firefox %u")), real(&split("firefox")), real(&[])], [Some(&"/snap/bin/firefox".into()), Some(&"firefox".into()), None]);
    }

    #[test]
    fn teks_yang_diamankan() {
        assert_eq!(unescape(r"a\sb\\sc\n\q"), "a b\\sc\n\\q");
    }
}
