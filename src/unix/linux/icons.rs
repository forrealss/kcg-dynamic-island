//! Ikon aplikasi dan berkas dari tema ikon desktopnya, dan gambar mini untuk foto.
use super::{
    apps,
    desktop::{self, Cinnamon, Kde, Mate, Xfce},
    entries, places, tools, window, x11,
};
use crate::{
    core::pixels,
    gfx::Picture,
    lang,
    win::{images, svg},
};
pub use crate::shared::icons::*;
use resvg::{tiny_skia, usvg};
use std::{
    collections::HashMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
};
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _};

/// Foto yang lebih besar dari ini cukup diwakili ikon jenisnya.
const LARGEST: u64 = 64 << 20;
const PHOTOS: [&str; 7] = ["png", "jpg", "jpeg", "webp", "gif", "bmp", "ico"];
const PROGRAM: &str = "application-x-executable";

/// Membaca langsung; dipanggil dari thread latar.
pub fn read(path: &str, size: u32, icon_only: bool) -> Option<Picture> {
    if cfg!(test) {
        return None;
    }
    if let Some(id) = apps::id_of(path) {
        return named(size, &[&entries::find(id)?.icon, PROGRAM]);
    }
    if path == places::RECYCLE_BIN {
        return named(size, if places::recycle_bin_empty() { &["user-trash"] } else { &["user-trash-full", "user-trash"] });
    }
    let file = Path::new(path);
    if file.is_dir() {
        return named(size, &[special(path), "folder", "inode-directory"]);
    }
    let kind = extension(path);
    if kind == "desktop"
        && let Some(e) = entries::read(file)
    {
        return named(size, &[&e.icon, PROGRAM]);
    }
    if !icon_only && let Some(p) = thumbnail(path, size).and_then(|t| draw(&t, size)).or_else(|| photo(file, &kind, size)) {
        return Some(p);
    }
    // Program tanpa berkas .desktop memakai ikon aplikasi yang menjalankannya, atau ikon jendelanya sendiri.
    if kind.is_empty() || !file.exists() || is_elf(file) {
        let owner = entries::get(&entries::of_program(path)).and_then(|e| named(size, &[&e.icon]));
        if let Some(p) = owner.or_else(|| of_window(path, size)) {
            return Some(p);
        }
    }
    let mime = mime_of(path);
    let (plain, family) = (mime.replace('/', "-"), format!("{}-x-generic", mime.split('/').next().unwrap_or_default()));
    named(size, &[&plain, kinds().generic.get(&mime).map_or("", String::as_str), &family, "text-x-generic", "unknown"])
}
/// Nama jenis berkasnya untuk pengguna, dari daftar jenis berkas milik sistemnya.
pub fn type_name(path: &str) -> String {
    if cfg!(test) {
        return String::new();
    }
    let mime = if Path::new(path).is_dir() { "inode/directory".into() } else { mime_of(path) };
    let find = |d: PathBuf| comment(&fs::read_to_string(d.join("mime").join(format!("{mime}.xml"))).ok()?, lang::code());
    let text = entries::data_folders().into_iter().find_map(find).unwrap_or_else(|| extension(path).to_uppercase());
    let mut letters = text.chars();
    letters.next().map(|c| c.to_uppercase().chain(letters).collect()).unwrap_or_default()
}
/// Keterangan jenisnya dalam bahasa ini, atau yang tanpa bahasa.
fn comment(xml: &str, language: &str) -> Option<String> {
    let of = |head: &str| Some(xml.split_once(head)?.1.split_once("</comment>")?.0.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\""));
    of(&format!("<comment xml:lang=\"{language}\">")).or_else(|| of("<comment>"))
}

fn extension(path: &str) -> String {
    Path::new(path).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}
fn is_elf(file: &Path) -> bool {
    let mut head = [0u8; 4];
    fs::File::open(file).and_then(|mut f| f.read_exact(&mut head)).is_ok() && head == *b"\x7fELF"
}
/// Folder pengguna yang punya ikon sendiri.
fn special(path: &str) -> &'static str {
    const ALL: [(&str, &str, &str); 7] = [
        ("DOWNLOAD", "Downloads", "folder-download"),
        ("DOCUMENTS", "Documents", "folder-documents"),
        ("PICTURES", "Pictures", "folder-pictures"),
        ("MUSIC", "Music", "folder-music"),
        ("VIDEOS", "Videos", "folder-videos"),
        ("DESKTOP", "Desktop", "user-desktop"),
        ("PUBLICSHARE", "Public", "folder-publicshare"),
    ];
    if Path::new(path) == entries::home() {
        return "user-home";
    }
    ALL.iter().find(|a| places::folder(a.0, a.1) == path).map_or("folder", |a| a.2)
}

// ---------------------------------------------------------------- gambar

/// Membaca satu berkas gambar atau ikon sebesar ini.
fn draw(file: &Path, size: u32) -> Option<Picture> {
    let bytes = fs::read(file).ok()?;
    if matches!(extension(&file.to_string_lossy()).as_str(), "svg" | "svgz") {
        return vector(&bytes, size).or_else(|| svg::read(std::str::from_utf8(&bytes).ok()?, size));
    }
    let p = images::photo(&bytes, (f64::from(size), f64::from(size))).ok()?;
    Some(picture(p.shown.0, p.shown.1, p.pixels))
}
/// Ikon tema digambar utuh beserta pinggirannya, supaya semua ikon di satu daftar tampak sama besar. None bila kosong.
pub(super) fn vector(bytes: &[u8], size: u32) -> Option<Picture> {
    let tree = usvg::Tree::from_data(bytes, &usvg::Options::default(), &usvg::Resolvers::default()).ok()?;
    let (w, h) = (tree.size().width(), tree.size().height());
    let k = size as f32 / w.max(h);
    let side = |v: f32| ((v * k).round() as u32).max(1);
    let mut to = tiny_skia::Pixmap::new(side(w), side(h))?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(k, k), &mut to.as_mut());
    let (w, h, mut px) = (to.width(), to.height(), to.take());
    px.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
    px.chunks_exact(4).any(|p| p[3] > 0).then(|| picture(w, h, px))
}
fn photo(file: &Path, kind: &str, size: u32) -> Option<Picture> {
    let known = PHOTOS.contains(&kind) || kind == "svg";
    if !known || fs::metadata(file).is_ok_and(|m| m.len() > LARGEST) { None } else { draw(file, size) }
}
/// Gambar mini yang sudah dibuat pengelola berkas desktopnya, selama berkasnya belum diubah lagi.
fn thumbnail(path: &str, size: u32) -> Option<PathBuf> {
    let (name, folder) = (format!("{}.png", md5(tools::uri(path).as_bytes())), entries::base("XDG_CACHE_HOME", ".cache").join("thumbnails"));
    let order: &[&str] = if size <= 128 { &["normal", "large", "x-large"] } else { &["x-large", "large", "xx-large"] };
    let changed = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
    let found = order.iter().map(|o| folder.join(o).join(&name)).find(|p| p.is_file())?;
    (changed(&found) >= changed(Path::new(path))).then_some(found)
}
/// Ikon yang diberikan jendelanya sendiri, misalnya AppImage dan permainan.
fn of_window(path: &str, size: u32) -> Option<Picture> {
    let x = x11::side()?;
    let own = window::managed(x).into_iter().find(|w| window::program_of(x, *w) == path)?;
    let all: Vec<u32> = x.conn.get_property(false, own, x.atom("_NET_WM_ICON"), AtomEnum::CARDINAL, 0, 1 << 20).ok()?.reply().ok()?.value32()?.collect();
    let (from, w, h) = best_of(&all, size)?;
    let mut px: Vec<u8> = all[from..from + (w * h) as usize].iter().flat_map(|p| p.to_le_bytes()).collect();
    pixels::settle_alpha(&mut px);
    let to = pixels::fit((w, h), size);
    Some(picture(to.0, to.1, pixels::shrink(&px, (w, h), to)))
}
/// Beberapa ukuran ditulis berurutan: lebar, tinggi, lalu pikselnya. Dipilih yang terkecil yang masih cukup besar.
fn best_of(all: &[u32], size: u32) -> Option<(usize, u32, u32)> {
    let (mut best, mut at) = (None::<(usize, u32, u32)>, 0);
    while let Some(&[w, h]) = all.get(at..at + 2) {
        let count = (w as usize).checked_mul(h as usize).filter(|n| *n > 0 && at + 2 + n <= all.len())?;
        let rank = |w: u32| if w >= size { w - size } else { 100_000 + size - w };
        if best.is_none_or(|b| rank(w) < rank(b.1)) {
            best = Some((at + 2, w, h));
        }
        at += 2 + count;
    }
    best
}

// ---------------------------------------------------------------- tema ikon

fn named(size: u32, names: &[&str]) -> Option<Picture> {
    names.iter().filter(|n| !n.is_empty()).find_map(|n| draw(&file_of(n, size)?, size))
}
/// Satu folder di dalam sebuah tema, beserta ukuran ikon di dalamnya.
#[derive(Clone, Debug, PartialEq)]
struct Shelf {
    path: String,
    least: i32,
    most: i32,
}
type Theme = Arc<(Vec<Shelf>, Vec<String>)>;

/// Mencari berkas ikon: tema yang dipakai, tema induknya, lalu folder gambar lama.
fn file_of(name: &str, size: u32) -> Option<PathBuf> {
    if name.starts_with('/') {
        return Some(PathBuf::from(name)).filter(|p| p.is_file());
    }
    let name = [".png", ".svg", ".xpm"].iter().find_map(|e| name.strip_suffix(e)).unwrap_or(name);
    static BASES: OnceLock<Vec<PathBuf>> = OnceLock::new();
    let bases = BASES.get_or_init(|| [entries::home().join(".icons")].into_iter().chain(entries::data_folders().into_iter().map(|d| d.join("icons"))).filter(|d| d.is_dir()).collect());
    let (mut next, mut seen) = (vec![chosen_theme()], vec![]);
    while !next.is_empty() {
        let theme = next.remove(0);
        if theme == "hicolor" || seen.contains(&theme) {
            continue;
        }
        let found = theme_of(&theme, bases);
        if let Some(file) = in_theme(&found.0, &theme, bases, name, size) {
            return Some(file);
        }
        next.extend(found.1.iter().cloned());
        seen.push(theme);
    }
    let last = ["hicolor", "Adwaita", "breeze"].into_iter().filter(|t| !seen.iter().any(|s| s == t));
    let old = || bases.iter().cloned().chain(entries::data_folders().into_iter().map(|d| d.join("pixmaps"))).flat_map(|b| [b.join(format!("{name}.svg")), b.join(format!("{name}.png"))]).find(|p| p.is_file());
    last.into_iter().find_map(|t| in_theme(&theme_of(t, bases).0, t, bases, name, size)).or_else(old)
}
fn chosen_theme() -> String {
    static NAME: OnceLock<String> = OnceLock::new();
    let of = || match desktop::now() {
        Kde => Some(kde_theme(&fs::read_to_string(entries::base("XDG_CONFIG_HOME", ".config").join("kdeglobals")).unwrap_or_default()).unwrap_or_else(|| "breeze".into())),
        Xfce => tools::read("xfconf-query", &["-c", "xsettings", "-p", "/Net/IconThemeName"]).map(|t| t.trim().to_owned()),
        Cinnamon => desktop::setting("org.cinnamon.desktop.interface", "icon-theme"),
        Mate => desktop::setting("org.mate.interface", "icon-theme"),
        _ => desktop::setting("org.gnome.desktop.interface", "icon-theme"),
    };
    NAME.get_or_init(|| of().filter(|n| !n.is_empty()).unwrap_or_else(|| "Adwaita".into())).clone()
}
fn kde_theme(text: &str) -> Option<String> {
    text.lines().skip_while(|l| l.trim() != "[Icons]").skip(1).take_while(|l| !l.starts_with('[')).find_map(|l| l.strip_prefix("Theme=")).map(|t| t.trim().to_owned())
}
/// Daftar folder dan induk sebuah tema; dibaca sekali.
fn theme_of(name: &str, bases: &[PathBuf]) -> Theme {
    static KNOWN: Mutex<Option<HashMap<String, Theme>>> = Mutex::new(None);
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    known.get_or_insert_default().entry(name.to_owned()).or_insert_with(|| Arc::new(bases.iter().find_map(|b| fs::read_to_string(b.join(name).join("index.theme")).ok()).map(|t| parse_theme(&t)).unwrap_or_default())).clone()
}
fn parse_theme(text: &str) -> (Vec<Shelf>, Vec<String>) {
    let mut sections: HashMap<&str, HashMap<&str, &str>> = HashMap::new();
    let mut now = "";
    for l in text.lines().map(str::trim) {
        if let Some(s) = l.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            now = s;
        } else if let Some((k, v)) = l.split_once('=') {
            sections.entry(now).or_default().insert(k.trim(), v.trim());
        }
    }
    let list = |key: &str| sections.get("Icon Theme").and_then(|s| s.get(key)).map(|v| v.split(',').map(str::trim).filter(|v| !v.is_empty()).map(str::to_owned).collect::<Vec<_>>()).unwrap_or_default();
    let shelves = [list("Directories"), list("ScaledDirectories")].concat().into_iter().filter(|d| !d.contains("symbolic")).filter_map(|path| {
        let s = sections.get(path.as_str())?;
        let number = |k: &str| s.get(k).and_then(|v| v.parse::<i32>().ok());
        let (size, scale) = (number("Size")?, number("Scale").unwrap_or(1));
        let (least, most) = if s.get("Type") == Some(&"Scalable") { (number("MinSize").unwrap_or(size), number("MaxSize").unwrap_or(size)) } else { (size, size) };
        Some(Shelf { path, least: least * scale, most: most * scale })
    });
    (shelves.collect(), list("Inherits"))
}
/// Yang ukurannya tepat, lalu yang terkecil di atasnya; memperbesar gambar kecil pilihan terakhir.
fn in_theme(shelves: &[Shelf], theme: &str, bases: &[PathBuf], name: &str, size: u32) -> Option<PathBuf> {
    let size = size as i32;
    let far = |s: &Shelf| if size > s.most { 10_000 + size - s.most } else { (s.least - size).max(0) };
    let mut order: Vec<&Shelf> = shelves.iter().collect();
    order.sort_by_key(|s| far(s));
    let roots: Vec<PathBuf> = bases.iter().map(|b| b.join(theme)).filter(|r| r.is_dir()).collect();
    order.iter().flat_map(|s| roots.iter().map(move |r| r.join(&s.path))).find_map(|d| [d.join(format!("{name}.svg")), d.join(format!("{name}.png"))].into_iter().find(|f| f.is_file()))
}

// ---------------------------------------------------------------- jenis berkas

#[derive(Default)]
struct Kinds {
    /// Nama berkas yang persis, misalnya "makefile".
    exact: HashMap<String, String>,
    /// Akhirannya tanpa titik, misalnya "tar.gz".
    tails: HashMap<String, String>,
    generic: HashMap<String, String>,
}
fn kinds() -> &'static Kinds {
    static ALL: OnceLock<Kinds> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut k = Kinds::default();
        for d in entries::data_folders().into_iter().map(|d| d.join("mime")) {
            add_globs(&mut k, &fs::read_to_string(d.join("globs2")).unwrap_or_default());
            for (mime, icon) in fs::read_to_string(d.join("generic-icons")).unwrap_or_default().lines().filter_map(|l| l.split_once(':')) {
                k.generic.entry(mime.into()).or_insert(icon.into());
            }
        }
        k
    })
}
/// Baris seperti "50:application/pdf:*.pdf", yang bobotnya terbesar lebih dulu.
fn add_globs(k: &mut Kinds, text: &str) {
    for l in text.lines().filter(|l| !l.starts_with('#')) {
        let mut parts = l.split(':').skip(1);
        let (Some(mime), Some(glob)) = (parts.next(), parts.next()) else { continue };
        let (to, name) = match glob.strip_prefix("*.") {
            Some(tail) => (&mut k.tails, tail),
            None => (&mut k.exact, glob),
        };
        if !name.contains(['*', '?', '[']) {
            to.entry(name.to_lowercase()).or_insert(mime.into());
        }
    }
}
fn by_name(k: &Kinds, name: &str) -> Option<String> {
    let name = name.to_lowercase();
    // Akhiran terpanjang yang menang, jadi a.tar.gz bukan sekadar gz.
    k.exact.get(&name).or_else(|| name.match_indices('.').find_map(|(i, _)| k.tails.get(&name[i + 1..]))).cloned()
}
fn mime_of(path: &str) -> String {
    let file = Path::new(path);
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    by_name(kinds(), &name).unwrap_or_else(|| {
        let mut head = vec![];
        let read = fs::File::open(file).and_then(|f| f.take(1024).read_to_end(&mut head)).is_ok();
        let kind = if head.starts_with(b"\x7fELF") {
            "application/x-executable"
        } else if read && crate::core::preview::looks_text(&head) {
            "text/plain"
        } else {
            "application/octet-stream"
        };
        kind.into()
    })
}

/// Nama gambar mini menurut standar desktop adalah MD5 alamat berkasnya.
fn md5(data: &[u8]) -> String {
    const TURNS: [[u32; 4]; 4] = [[7, 12, 17, 22], [5, 9, 14, 20], [4, 11, 16, 23], [6, 10, 15, 21]];
    let mut all = data.to_vec();
    all.push(0x80);
    all.resize((all.len() + 8).next_multiple_of(64) - 8, 0);
    all.extend((data.len() as u64 * 8).to_le_bytes());
    let mut state = [0x6745_2301u32, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
    for block in all.chunks_exact(64) {
        let m: Vec<u32> = block.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        let [mut a, mut b, mut c, mut d] = state;
        for i in 0..64usize {
            let (f, g) = match i / 16 {
                0 => (b & c | !b & d, i),
                1 => (d & b | !d & c, (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), 7 * i % 16),
            };
            let k = (f64::abs(f64::sin(i as f64 + 1.0)) * 4_294_967_296.0) as u32;
            let sum = a.wrapping_add(f).wrapping_add(k).wrapping_add(m[g]);
            (a, d, c, b) = (d, c, b, b.wrapping_add(sum.rotate_left(TURNS[i / 16][i % 4])));
        }
        for (s, v) in state.iter_mut().zip([a, b, c, d]) {
            *s = s.wrapping_add(v);
        }
    }
    state.iter().flat_map(|s| s.to_le_bytes()).map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nama_gambar_mini() {
        assert_eq!(md5(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5(b"The quick brown fox jumps over the lazy dog"), "9e107d9d372bb6826bd81d3542a419d6");
        // Panjang di sekitar batas bloknya.
        let wanted = ["ef1772b6dff9a122358552954ad0df65", "3b0c8ac703f828b04c6c197006d17218", "b06521f39153d618550606be297466d5", "014842d480b571495a4a0363793f7367"];
        assert_eq!([55, 56, 63, 64].map(|n| md5(&vec![b'a'; n])), wanted);
    }

    #[test]
    fn folder_tema_menurut_ukurannya() {
        let text = "[Icon Theme]\nName=X\nInherits=Adwaita,hicolor\nDirectories=16x16/apps,48x48/apps,scalable/apps,symbolic/apps\nScaledDirectories=16x16@2/apps\n\n[16x16/apps]\nSize=16\nType=Fixed\n[48x48/apps]\nSize=48\n[scalable/apps]\nSize=128\nMinSize=64\nMaxSize=512\nType=Scalable\n[16x16@2/apps]\nSize=16\nScale=2\n";
        let (shelves, parents) = parse_theme(text);
        assert_eq!(parents, ["Adwaita", "hicolor"]);
        assert_eq!(shelves.iter().map(|s| (s.path.as_str(), s.least, s.most)).collect::<Vec<_>>(), [("16x16/apps", 16, 16), ("48x48/apps", 48, 48), ("scalable/apps", 64, 512), ("16x16@2/apps", 32, 32)]);
        assert_eq!(kde_theme("[General]\nTheme=salah\n[Icons]\nTheme=breeze-dark\n").as_deref(), Some("breeze-dark"));
    }

    #[test]
    fn jenis_dari_nama_berkasnya() {
        let mut k = Kinds::default();
        add_globs(&mut k, "# x\n50:application/x-compressed-tar:*.tar.gz\n50:application/gzip:*.gz\n50:application/pdf:*.pdf\n50:text/x-makefile:makefile\n10:text/plain:*.[abc]\n");
        assert_eq!([by_name(&k, "A.TAR.GZ"), by_name(&k, "b.gz"), by_name(&k, "Makefile"), by_name(&k, "tanpa")], [Some("application/x-compressed-tar".into()), Some("application/gzip".into()), Some("text/x-makefile".into()), None]);
        let xml = "<mime-type><comment>PDF document</comment><comment xml:lang=\"id\">dokumen PDF</comment></mime-type>";
        assert_eq!([comment(xml, "id"), comment(xml, "ru")], [Some("dokumen PDF".into()), Some("PDF document".into())]);
    }

    #[test]
    fn ikon_jendela_yang_paling_pas() {
        let all: Vec<u32> = [vec![2, 2], vec![1; 4], vec![4, 4], vec![2; 16], vec![9, 9]].concat();
        assert_eq!(best_of(&all[..24], 3), Some((8, 4, 4)));
        assert_eq!(best_of(&all[..24], 2), Some((2, 2, 2)));
        assert_eq!(best_of(&all, 2), None, "data yang terpotong tidak dipercaya");
        assert_eq!(best_of(&[], 2), None);
    }
}
