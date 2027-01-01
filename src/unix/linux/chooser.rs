//! Dialog memilih berkas dan folder: zenity atau kdialog, atau portal desktopnya bila keduanya tidak ada.
use super::{ask, bus, entries, tools};
use std::{collections::HashMap, sync::mpsc::channel, thread::spawn};
use zbus::zvariant::Value;

#[derive(Clone, Copy, PartialEq)]
pub enum Way {
    File,
    Files,
    Folder,
    Folders,
    Save,
}
/// `kinds` nama jenis berkas dan polanya, misalnya "*.png;*.jpg". `start` folder yang dibuka lebih dulu, atau berkas yang disarankan.
pub fn pick(way: Way, title: &str, kinds: &[(&str, &str)], start: &str) -> Vec<String> {
    if cfg!(test) {
        return vec![];
    }
    let shown = ask::show(&zenity(way, title, kinds, start), &kdialog(way, title, kinds, start));
    let found: Vec<String> = match shown {
        // 0 dipilih, 1 dibatalkan; selain itu dialognya sendiri tidak bisa tampil.
        Some((0 | 1, text)) => text.lines().filter(|l| l.starts_with('/')).map(str::to_owned).collect(),
        _ => {
            let (to, from) = channel();
            let (title, kinds, start) = (title.to_owned(), kinds.iter().map(|k| (k.0.to_owned(), k.1.to_owned())).collect::<Vec<_>>(), start.to_owned());
            spawn(move || to.send(portal(way, &title, &kinds, &start)));
            ask::wait(&from).unwrap_or_default()
        }
    };
    if way == Way::Save { found.into_iter().map(|f| named(f, start)).collect() } else { found }
}
/// Pola jenis berkasnya, dengan huruf kecil dan besar karena nama berkas Linux membedakannya.
fn patterns(all: &str) -> Vec<String> {
    let mut made = vec![];
    for p in all.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        // Berkas Linux sering tanpa akhiran.
        for p in if p == "*.*" { ["*".to_owned(), "*".to_owned()] } else { [p.to_lowercase(), p.to_uppercase()] } {
            if !made.contains(&p) {
                made.push(p);
            }
        }
    }
    made
}
/// Akhiran yang terhapus saat mengetik nama dikembalikan.
fn named(path: String, suggested: &str) -> String {
    let (name, end) = (path.rsplit('/').next().unwrap_or_default(), suggested.rsplit('/').next().and_then(|s| s.rsplit_once('.')).map(|s| s.1));
    match end {
        Some(end) if !name.contains('.') => format!("{path}.{end}"),
        _ => path,
    }
}
fn zenity(way: Way, title: &str, kinds: &[(&str, &str)], start: &str) -> Vec<String> {
    let mut all = vec!["--file-selection".to_owned(), format!("--title={title}")];
    all.extend(matches!(way, Way::Files | Way::Folders).then(|| ["--multiple", "--separator=\n"]).into_iter().flatten().map(str::to_owned));
    all.extend(matches!(way, Way::Folder | Way::Folders).then(|| "--directory".to_owned()));
    all.extend((way == Way::Save).then(|| ["--save", "--confirm-overwrite"]).into_iter().flatten().map(str::to_owned));
    all.extend((!start.is_empty()).then(|| format!("--filename={start}{}", if way == Way::Save || start.ends_with('/') { "" } else { "/" })));
    all.extend(kinds.iter().map(|k| format!("--file-filter={} | {}", k.0, patterns(k.1).join(" "))));
    all
}
fn kdialog(way: Way, title: &str, kinds: &[(&str, &str)], start: &str) -> Vec<String> {
    let mut all = vec!["--title".to_owned(), title.to_owned()];
    all.extend((way == Way::Files).then(|| ["--multiple", "--separate-output"]).into_iter().flatten().map(str::to_owned));
    let what = match way {
        Way::File | Way::Files => "--getopenfilename",
        Way::Folder | Way::Folders => "--getexistingdirectory",
        Way::Save => "--getsavefilename",
    };
    all.extend([what.to_owned(), if start.is_empty() { entries::home().to_string_lossy().into_owned() } else { start.to_owned() }]);
    all.extend((!kinds.is_empty()).then(|| kinds.iter().map(|k| format!("{} ({})", k.0, patterns(k.1).join(" "))).collect::<Vec<_>>().join(";;")));
    all
}
fn portal(way: Way, title: &str, kinds: &[(String, String)], start: &str) -> Vec<String> {
    let mut options: HashMap<&str, Value> = [("modal", Value::from(true))].into();
    options.insert("multiple", matches!(way, Way::Files | Way::Folders).into());
    options.insert("directory", matches!(way, Way::Folder | Way::Folders).into());
    if !kinds.is_empty() {
        let all: Vec<(String, Vec<(u32, String)>)> = kinds.iter().map(|k| (k.0.clone(), patterns(&k.1).into_iter().map(|p| (0, p)).collect())).collect();
        options.insert("filters", all.into());
    }
    let (folder, name) = if way == Way::Save { start.rsplit_once('/').unwrap_or(("", start)) } else { (start, "") };
    if !folder.is_empty() {
        options.insert("current_folder", folder.bytes().chain([0]).collect::<Vec<u8>>().into());
    }
    if !name.is_empty() {
        options.insert("current_name", name.into());
    }
    let found = bus::portal("org.freedesktop.portal.FileChooser", if way == Way::Save { "SaveFile" } else { "OpenFile" }, &("", title, options), 1800);
    found.as_ref().and_then(|p| p.get("uris")).map(|u| bus::list(u).iter().filter_map(bus::text).filter_map(|u| tools::path_of(&u)).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argumen_dialognya() {
        let kinds = [("Gambar", "*.png;*.jpg"), ("Semua berkas", "*.*")];
        assert_eq!(zenity(Way::File, "Pilih", &kinds, ""), ["--file-selection", "--title=Pilih", "--file-filter=Gambar | *.png *.PNG *.jpg *.JPG", "--file-filter=Semua berkas | *"]);
        assert_eq!(zenity(Way::Folders, "Pilih", &[], "/home/a"), ["--file-selection", "--title=Pilih", "--multiple", "--separator=\n", "--directory", "--filename=/home/a/"]);
        assert_eq!(kdialog(Way::Save, "Simpan", &kinds[..1], "/home/a/b.png"), ["--title", "Simpan", "--getsavefilename", "/home/a/b.png", "Gambar (*.png *.PNG *.jpg *.JPG)"]);
    }

    #[test]
    fn akhiran_berkas_yang_disimpan() {
        assert_eq!([named("/a/uang".into(), "/b/Keuangan.csv"), named("/a/uang.txt".into(), "/b/x.csv"), named("/a.b/uang".into(), "x.csv")], ["/a/uang.csv", "/a/uang.txt", "/a.b/uang.csv"]);
    }
}
