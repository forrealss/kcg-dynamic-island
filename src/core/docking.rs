//! Mencocokkan jendela yang berjalan dengan aplikasi di Menu Mulai dan di Dock, serta aturan isi Dock dan bar.
use crate::settings::{BarItem, DockItem, DockKind};
use std::collections::{HashMap, HashSet};

pub const FOLDER: &str = r"shell:AppsFolder\";

#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct KnownApp {
    pub name: String,
    /// Alamat shell aplikasi, misalnya shell:AppsFolder\Chrome.
    pub target: String,
    /// Berkas programnya bila diketahui.
    pub path: String,
}

// Program yang menjalankan program lain: jendelanya bukan milik satu aplikasi tertentu.
const HOSTS: [&str; 14] = ["cmd.exe", "powershell.exe", "pwsh.exe", "wscript.exe", "cscript.exe", "rundll32.exe", "mmc.exe", "javaw.exe", "java.exe", "pythonw.exe", "python.exe", "control.exe", "msiexec.exe", "explorer.exe"];

#[derive(Default)]
pub struct AppMatch {
    by_id: HashMap<String, KnownApp>,
    by_path: HashMap<String, KnownApp>,
    /// Identitas jendela yang punya isi Dock sendiri, misalnya profil Chrome kedua; huruf kecil semua.
    pub own: HashSet<String>,
}

fn same(a: &str, b: &str) -> bool {
    !a.is_empty() && a.to_lowercase() == b.to_lowercase()
}
pub fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}
fn is_exe(path: &str) -> bool {
    path.len() > 4 && path.to_lowercase().ends_with(".exe")
}
fn is_host(path: &str) -> bool {
    HOSTS.contains(&file_name(path).to_lowercase().as_str())
}
// Banyak pintasan di Menu Mulai membuka foldernya lewat explorer.exe; jendelanya tetap milik File Explorer.
fn is_explorer(path: &str) -> bool {
    same(file_name(path), "explorer.exe")
}
// Aplikasi web dari Chrome dan Edge punya identitas sendiri walau programnya sama.
fn is_web_app(id: &str) -> bool {
    id.contains("_crx_")
}
/// Bagian sesudah "shell:AppsFolder\".
pub fn app_id(target: &str) -> Option<&str> {
    (target.len() >= FOLDER.len() && target.is_char_boundary(FOLDER.len()) && same(&target[..FOLDER.len()], FOLDER)).then(|| &target[FOLDER.len()..])
}
/// Telegram dan sejenisnya memperbarui diri selagi berjalan: programnya diganti nama menjadi "Telegram.exe.old".
fn settled(path: &str) -> &str {
    let name = path.len() - file_name(path).len();
    match path.to_ascii_lowercase().rfind(".exe") {
        Some(end) if end > name && matches!(path.as_bytes().get(end + 4), Some(b'.' | b'~' | b'_' | b'-')) => &path[..end + 4],
        _ => path,
    }
}
/// Discord dan sejenisnya menaruh programnya di folder tiap versi, "app-1.2.3"; ini folder induknya.
fn squirrel_root(path: &str) -> Option<&str> {
    let folder = path.rsplit_once(['\\', '/'])?.0;
    let (root, name) = folder.rsplit_once(['\\', '/'])?;
    (name.len() > 4 && name.to_lowercase().starts_with("app-") && name.as_bytes()[4].is_ascii_digit()).then_some(root)
}

impl AppMatch {
    pub fn new(apps: impl IntoIterator<Item = KnownApp>) -> AppMatch {
        let mut m = AppMatch::default();
        for app in apps {
            if let Some(id) = app_id(&app.target) {
                m.by_id.entry(id.to_lowercase()).or_insert_with(|| app.clone());
            }
            if is_exe(&app.path) && !is_host(&app.path) {
                // Beberapa pintasan memakai program yang sama; nama terpendek biasanya aplikasi utamanya.
                let key = app.path.to_lowercase();
                if m.by_path.get(&key).is_none_or(|known| app.name.chars().count() < known.name.chars().count()) {
                    m.by_path.insert(key, app);
                }
            }
        }
        m
    }
    fn id(&self, id: &str) -> Option<&KnownApp> {
        self.by_id.get(&id.to_lowercase())
    }
    fn path(&self, path: &str) -> Option<&KnownApp> {
        self.by_path.get(&path.to_lowercase()).or_else(|| {
            let root = squirrel_root(path)?;
            self.by_path.get(&format!("{root}\\Update.exe").to_lowercase()).or_else(|| self.by_path.get(&format!("{root}\\{}", file_name(path)).to_lowercase()))
        })
    }
    fn is_own(&self, id: &str) -> bool {
        self.own.contains(&id.to_lowercase())
    }

    /// Aplikasi pemilik jendela. Jendela dengan identitas yang sama masuk ke satu ikon.
    pub fn find(&self, id: &str, path: &str) -> KnownApp {
        let path = settled(path);
        if !id.is_empty()
            && let Some(app) = self.id(id)
        {
            return app.clone();
        }
        if !path.is_empty()
            && !self.is_own(id)
            && !is_web_app(id)
            && let Some(app) = self.path(path)
        {
            return app.clone();
        }
        if is_explorer(path)
            && let Some(app) = self.id("Microsoft.Windows.Explorer")
        {
            return app.clone();
        }
        let file = file_name(path);
        let stem = file.rsplit_once('.').map_or(file, |f| f.0);
        let mut letters = stem.chars();
        let name = letters.next().map_or_else(|| id.to_owned(), |c| c.to_uppercase().chain(letters).collect());
        let plain = !path.is_empty() && !is_web_app(id) && !self.is_own(id);
        KnownApp { name, target: if plain { path.to_owned() } else { format!("{FOLDER}{id}") }, path: path.to_owned() }
    }

    /// Isi Dock untuk sebuah pintasan. Bila aplikasinya ada di Menu Mulai, dipakai alamat aplikasinya supaya jendelanya dikenali.
    /// Pintasan dengan argumen bukan aplikasi polosnya, misalnya Chrome dengan profil tertentu.
    pub fn pin(&self, name: &str, file: &str, id: &str, target: &str, arguments: &str) -> DockItem {
        let known = if id.is_empty() { None } else { self.id(id) }.or_else(|| {
            if !arguments.is_empty() {
                return None;
            }
            self.by_path.get(&target.to_lowercase()).or_else(|| if is_explorer(target) { self.id("Microsoft.Windows.Explorer") } else { None })
        });
        match known {
            Some(app) => DockItem::app(&app.name, &app.target),
            None => DockItem { id: id.into(), program: if arguments.is_empty() && !is_host(target) { target.into() } else { String::new() }, ..DockItem::app(name, file) },
        }
    }

    /// Berkas program dari alamat shell; kosong bila tidak diketahui.
    pub fn path_of(&self, target: &str) -> String {
        app_id(target).and_then(|id| self.id(id)).map(|a| a.path.clone()).unwrap_or_default()
    }

    /// Isi Dock ini mewakili aplikasi tersebut.
    pub fn is(&self, item: &DockItem, app: &KnownApp) -> bool {
        if item.kind != DockKind::App {
            return false;
        }
        if same(&item.target, &app.target) || !item.id.is_empty() && same(&format!("{FOLDER}{}", item.id), &app.target) {
            return true;
        }
        if !item.arguments.is_empty() || app.path.is_empty() || app_id(&app.target).is_some_and(|id| self.is_own(id)) {
            return false;
        }
        // Yang disematkan lewat berkas programnya tetap dikenali setelah aplikasinya berpindah ke folder versi baru.
        self.same_program(&item.target, app) || self.same_program(&item.program, app) || app_id(&item.target).and_then(|id| self.id(id)).is_some_and(|known| same(&known.path, &app.path) && !is_web_app(&app.target))
    }
    fn same_program(&self, file: &str, app: &KnownApp) -> bool {
        if !is_exe(file) {
            return same(file, &app.path);
        }
        let file = settled(file);
        same(file, &app.path)
            || !is_web_app(&app.target)
                && match self.path(file) {
                    Some(known) => known == app,
                    None => squirrel_root(file).is_some_and(|root| same(root, squirrel_root(&app.path).unwrap_or("")) && same(file_name(file), file_name(&app.path))),
                }
    }
}

/// Urutan terakhir dipakai, yang terbaru lebih dulu.
#[derive(Default)]
pub struct Recency<T>(pub Vec<T>);

impl<T: PartialEq + Clone> Recency<T> {
    pub fn touch(&mut self, item: T) {
        self.0.retain(|i| *i != item);
        self.0.insert(0, item);
    }
    /// Membuang yang sudah tidak ada dan menambahkan yang baru di belakang.
    pub fn keep(&mut self, existing: &[T]) {
        self.0.retain(|i| existing.contains(i));
        for e in existing {
            if !self.0.contains(e) {
                self.0.push(e.clone());
            }
        }
    }
}

/// Menambahkan pemisah di tempat terdekat yang belum bersebelahan dengan pemisah lain.
pub fn separate(items: &[DockItem], near: usize) -> Vec<DockItem> {
    let mut out = items.to_vec();
    let sep = |i: usize| items[i].kind == DockKind::Separator;
    if let Some(at) = (1..items.len()).filter(|i| !sep(i - 1) && !sep(*i)).min_by_key(|i| i.abs_diff(near)) {
        out.insert(at, DockItem::of(DockKind::Separator));
    }
    out
}

/// Mengembalikan isi yang dilepas ke tempatnya, kecuali sudah ada lagi.
pub fn put_back(items: &[DockItem], item: DockItem, place: usize) -> Vec<DockItem> {
    let there = if item.kind == DockKind::App {
        items.iter().any(|i| i.kind == DockKind::App && i.target == item.target && i.arguments == item.arguments)
    } else {
        DockItem::single(item.kind) && items.iter().any(|i| i.kind == item.kind)
    };
    let mut out = items.to_vec();
    if !there {
        out.insert(place.min(items.len()), item);
    }
    out
}

/// Isi bar dari dua daftar: tanpa yang dobel, dan yang sudah di kiri tidak ada lagi di kanan.
pub fn clean_bar(left: &[BarItem], right: &[BarItem]) -> (Vec<BarItem>, Vec<BarItem>) {
    let mut out = (vec![], vec![]);
    for i in left {
        if !out.0.contains(i) {
            out.0.push(*i);
        }
    }
    for i in right {
        if !out.0.contains(i) && !out.1.contains(i) {
            out.1.push(*i);
        }
    }
    out
}

/// Teks gelap lebih terbaca di atas warna ini, yang menutupi latarnya dengan kepekatan 0 sampai 100.
pub fn needs_dark_text(tint: [f32; 3], opacity: i32, behind: [f32; 3]) -> bool {
    let k = opacity.clamp(0, 100) as f32 / 100.0;
    let linear = |i: usize| {
        let x = tint[i] * k + behind[i] * (1.0 - k);
        if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
    };
    // Digeser sedikit dari titik imbangnya, karena teks putih lebih lazim di atas foto.
    0.2126 * linear(0) + 0.7152 * linear(1) + 0.0722 * linear(2) > 0.28
}

/// Bar atau Dock yang bersembunyi: muncul saat kursor menyentuh tepinya, dan pergi sedikit setelah kursor menjauh.
#[derive(Default)]
pub struct Hover {
    until: f64,
    pub revealed: bool,
}
impl Hover {
    /// `distance` dari tepi layar, dalam satuan tanpa skala; negatif berarti di luar.
    pub fn update(&mut self, now: f64, distance: f32, height: f32, hold: bool) -> bool {
        if hold || distance >= 0.0 && distance < if self.revealed { height + 7.0 } else { 3.0 } {
            self.until = now + 280.0;
        }
        self.revealed = now < self.until;
        self.revealed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(name: &str, id: &str, path: &str) -> KnownApp {
        KnownApp { name: name.into(), target: format!("{FOLDER}{id}"), path: path.into() }
    }
    fn apps() -> AppMatch {
        AppMatch::new([
            known("File Explorer", "Microsoft.Windows.Explorer", r"C:\Windows\explorer.exe"),
            known("Chrome", "Chrome", r"C:\Program Files\Google\Chrome\chrome.exe"),
            known("Chrome Canary lain", "Chrome.Lain", r"C:\Program Files\Google\Chrome\chrome.exe"),
            known("Discord", "com.squirrel.Discord.Discord", r"C:\Users\x\AppData\Local\Discord\Update.exe"),
            known("Terminal", "Terminal", r"C:\Windows\System32\cmd.exe"),
            known("Telegram", "Telegram.Desktop", r"D:\Telegram\Telegram.exe"),
        ])
    }

    #[test]
    fn jendela_menemukan_aplikasinya() {
        let m = apps();
        let find = |id: &str, path: &str| m.find(id, path).name;
        assert_eq!(find("chrome", ""), "Chrome");
        assert_eq!(find("", r"c:\program files\google\chrome\CHROME.exe"), "Chrome", "nama terpendek untuk program yang sama");
        assert_eq!(find("", r"C:\Users\x\AppData\Local\Discord\app-1.0.9\Discord.exe"), "Discord");
        assert_eq!(find("", r"D:\Telegram\Telegram.exe.old"), "Telegram");
        assert_eq!(find("", r"C:\Windows\explorer.exe"), "File Explorer");
        assert_eq!(find("Chrome._crx_abc", r"C:\Program Files\Google\Chrome\chrome.exe"), "Chrome", "nama dari berkasnya, tetapi alamatnya sendiri");
        assert_eq!(m.find("Chrome._crx_abc", r"C:\Program Files\Google\Chrome\chrome.exe").target, format!("{FOLDER}Chrome._crx_abc"));
        assert_eq!(m.find("", r"D:\alat\kalkulator.exe"), KnownApp { name: "Kalkulator".into(), target: r"D:\alat\kalkulator.exe".into(), path: r"D:\alat\kalkulator.exe".into() });
        assert_eq!(find("", r"C:\Windows\System32\cmd.exe"), "Cmd", "program yang menjalankan program lain bukan milik satu aplikasi");
    }

    #[test]
    fn isi_dock_mengenali_jendelanya() {
        let mut m = apps();
        let chrome = m.find("Chrome", r"C:\Program Files\Google\Chrome\chrome.exe");
        assert!(m.is(&DockItem::app("Chrome", r"shell:appsfolder\chrome"), &chrome));
        assert!(m.is(&DockItem::app("Chrome", r"C:\Program Files\Google\Chrome\chrome.exe"), &chrome));
        let discord = m.find("", r"C:\Users\x\AppData\Local\Discord\app-1.0.9\Discord.exe");
        assert!(m.is(&DockItem::app("Discord", r"C:\Users\x\AppData\Local\Discord\app-1.0.7\Discord.exe"), &discord), "folder versi lama");
        // Profil kedua yang disematkan sendiri tidak digabung ke aplikasi utamanya.
        m.own.insert("chrome.profile2".into());
        let second = m.find("Chrome.Profile2", r"C:\Program Files\Google\Chrome\chrome.exe");
        let pin = DockItem { id: "Chrome.Profile2".into(), arguments: "--profile".into(), ..DockItem::app("Kerja", r"C:\pintasan.lnk") };
        assert!(m.is(&pin, &second) && !m.is(&DockItem::app("Chrome", r"shell:AppsFolder\Chrome"), &second));
        assert_eq!(m.pin("Apa saja", "x.lnk", "", r"C:\Program Files\Google\Chrome\chrome.exe", "").target, format!("{FOLDER}Chrome"));
        assert_eq!(m.pin("Skrip", r"C:\a.lnk", "", r"C:\Windows\System32\cmd.exe", "").program, "", "program penjalan tidak diingat");
        assert_eq!(m.path_of(r"shell:AppsFolder\telegram.desktop"), r"D:\Telegram\Telegram.exe");
    }

    #[test]
    fn urutan_pemisah_dan_bar() {
        let mut r = Recency(vec![1, 2, 3]);
        r.touch(3);
        r.keep(&[2, 3, 4]);
        assert_eq!(r.0, [3, 2, 4]);
        let app = |n: &str| DockItem::app(n, n);
        let items = separate(&[app("a"), app("b"), app("c")], 2);
        assert_eq!(items[2].kind, DockKind::Separator);
        assert_eq!(separate(&[app("a"), DockItem::of(DockKind::Separator), app("b")], 1).len(), 3, "tidak bersebelahan");
        assert_eq!((put_back(&[app("a")], app("a"), 0).len(), put_back(&[app("a")], app("b"), 9)[1].name.as_str()), (1, "b"));
        use BarItem::*;
        assert_eq!(clean_bar(&[Logo, Logo, Clock], &[Clock, Wifi]), (vec![Logo, Clock], vec![Wifi]));
        assert!(needs_dark_text([1.0; 3], 90, [0.0; 3]) && !needs_dark_text([0.07; 3], 45, [0.5; 3]));
        let mut h = Hover::default();
        assert!(h.update(0.0, 1.0, 32.0, false) && h.update(200.0, 36.0, 32.0, false) && h.update(450.0, 80.0, 32.0, false));
        assert!(!h.update(481.0, 80.0, 32.0, false) && !h.update(500.0, 20.0, 32.0, false));
    }
}
