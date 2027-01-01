//! Folder khusus, Tempat Sampah, dan desktop.
use super::{ask, entries, tools, x11};
use crate::{clock, win::window::Handle};
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::{Path, PathBuf},
};

pub const RECYCLE_BIN: &str = "trash:///";

/// Folder pengguna menurut xdg-user-dirs; namanya mengikuti bahasa desktopnya, misalnya "Unduhan".
pub(super) fn folder(key: &str, usual: &str) -> String {
    if cfg!(test) {
        return String::new();
    }
    let home = entries::home();
    let text = fs::read_to_string(entries::base("XDG_CONFIG_HOME", ".config").join("user-dirs.dirs")).unwrap_or_default();
    chosen(&text, key, &home.to_string_lossy()).unwrap_or_else(|| home.join(usual).to_string_lossy().into_owned())
}
fn chosen(text: &str, key: &str, home: &str) -> Option<String> {
    let value = text.lines().find_map(|l| l.trim().strip_prefix(&format!("XDG_{key}_DIR="))?.trim().strip_prefix('"')?.strip_suffix('"'))?;
    Some(value.replace("$HOME", home)).filter(|v| v.starts_with('/'))
}
pub fn downloads() -> String {
    folder("DOWNLOAD", "Downloads")
}
pub fn documents() -> String {
    folder("DOCUMENTS", "Documents")
}
/// Folder untuk tangkapan layar.
pub fn screenshots() -> String {
    let pictures = folder("PICTURES", "Pictures");
    if pictures.is_empty() { pictures } else { format!("{pictures}/Screenshots") }
}

// ---------------------------------------------------------------- Tempat Sampah

fn home_trash() -> PathBuf {
    entries::base("XDG_DATA_HOME", ".local/share").join("Trash")
}
/// Tempat Sampah di folder pengguna dan di tiap disk lain yang sedang terpasang.
fn trashes() -> Vec<PathBuf> {
    let (user, mounts) = (unsafe { libc::getuid() }, fs::read_to_string("/proc/self/mounts").unwrap_or_default());
    [home_trash()].into_iter().chain(disks(&mounts).into_iter().flat_map(|m| [m.join(format!(".Trash/{user}")), m.join(format!(".Trash-{user}"))])).collect()
}
/// Tempat pasang disk sungguhan. Yang lewat jaringan dilewati karena bisa lama menjawab.
fn disks(mounts: &str) -> Vec<PathBuf> {
    const REAL: [&str; 15] = ["ext2", "ext3", "ext4", "btrfs", "xfs", "f2fs", "vfat", "exfat", "ntfs", "ntfs3", "fuseblk", "jfs", "zfs", "bcachefs", "udf"];
    let rows = mounts.lines().map(|l| l.split(' ').collect::<Vec<_>>());
    let mut all: Vec<PathBuf> = rows.filter(|r| r.get(2).is_some_and(|k| REAL.contains(k))).map(|r| r[1].replace("\\040", " ").replace("\\011", "\t").replace("\\134", "\\").into()).collect();
    all.sort();
    all.dedup();
    all
}
pub fn recycle_bin_empty() -> bool {
    cfg!(test) || !trashes().iter().any(|t| fs::read_dir(t.join("files")).is_ok_and(|mut d| d.next().is_some()))
}
/// Ditanyakan dulu sebelum benar-benar menghapus.
pub fn empty_recycle_bin(owner: Handle) {
    if recycle_bin_empty() || !ask::agree(owner.0, &ask::question("Kosongkan Tempat Sampah")) {
        return;
    }
    for t in trashes() {
        ["files", "info", "expunged"].iter().for_each(|part| clear(&t.join(part)));
        let _ = fs::remove_file(t.join("directorysizes"));
    }
}
/// Menghapus isi foldernya. Tautan dihapus sebagai tautan, tujuannya tidak pernah disentuh.
fn clear(folder: &Path) {
    for e in fs::read_dir(folder).into_iter().flatten().flatten() {
        let real = e.file_type().is_ok_and(|t| t.is_dir());
        let _ = if real { fs::remove_dir_all(e.path()) } else { fs::remove_file(e.path()) };
    }
}
/// Memindahkan ke Tempat Sampah, jadi masih bisa dipulihkan.
pub fn recycle(paths: &[String]) {
    if cfg!(test) {
        return;
    }
    for p in paths {
        if !tools::run("gio", &["trash", "--", p]) && fs::symlink_metadata(p).is_ok() {
            let _ = discard(Path::new(p));
        }
    }
}
/// Cara yang sama menurut standar freedesktop, untuk desktop tanpa gio: berkasnya dipindah di disk yang sama, dan asalnya dicatat.
fn discard(from: &Path) -> io::Result<()> {
    let device = |p: &Path| fs::symlink_metadata(p).map(|m| m.dev());
    let (own, user) = (device(from)?, unsafe { libc::getuid() });
    let (trash, origin) = if device(&entries::home())? == own {
        (home_trash(), from)
    } else {
        let top = from.ancestors().skip(1).take_while(|a| device(a).is_ok_and(|d| d == own)).last().ok_or(io::ErrorKind::NotFound)?;
        (top.join(format!(".Trash-{user}")), from.strip_prefix(top).unwrap_or(from))
    };
    let (files, info) = (trash.join("files"), trash.join("info"));
    for f in [&files, &info] {
        fs::DirBuilder::new().recursive(true).mode(0o700).create(f)?;
    }
    let name = from.file_name().ok_or(io::ErrorKind::InvalidInput)?.to_string_lossy().into_owned();
    for i in 1..1000 {
        let own = if i == 1 { name.clone() } else { format!("{name}.{i}") };
        let note = info.join(format!("{own}.trashinfo"));
        // Catatannya dibuat lebih dulu: hanya satu program yang bisa membuatnya, jadi namanya tidak diperebutkan.
        let mut file = match fs::File::create_new(&note) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            made => made?,
        };
        let path = tools::uri(&origin.to_string_lossy());
        let done = write!(file, "[Trash Info]\nPath={}\nDeletionDate={}\n", path.trim_start_matches("file://"), date(clock::local())).and_then(|()| fs::rename(from, files.join(&own)));
        return done.inspect_err(|_| drop(fs::remove_file(&note)));
    }
    Err(io::ErrorKind::AlreadyExists.into())
}
/// "2027-01-02T09:30:05"
fn date(at: i64) -> String {
    let ((y, m, d), s) = (clock::date(clock::day_of(at)), at.rem_euclid(clock::DAY));
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// Menurunkan semua jendela, atau mengembalikannya.
pub fn toggle_desktop() {
    if let Some(x) = x11::side() {
        let on = x.number(x.root, "_NET_SHOWING_DESKTOP") == Some(1);
        x.ask(x.root, "_NET_SHOWING_DESKTOP", [u32::from(!on), 0, 0, 0, 0]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_dari_berkas_xdg() {
        let text = "# komentar\nXDG_DESKTOP_DIR=\"$HOME/Desktop\"\nXDG_DOWNLOAD_DIR=\"$HOME/Unduhan\"\nXDG_MUSIC_DIR=\"/media/musik\"\n";
        assert_eq!(chosen(text, "DOWNLOAD", "/home/a").as_deref(), Some("/home/a/Unduhan"));
        assert_eq!(chosen(text, "MUSIC", "/home/a").as_deref(), Some("/media/musik"));
        assert_eq!(chosen(text, "PICTURES", "/home/a"), None);
    }

    #[test]
    fn hanya_disk_sungguhan() {
        let text = "proc /proc proc rw 0 0\n/dev/sda2 / ext4 rw 0 0\n/dev/sdb1 /media/a/Disk\\040Foto exfat rw 0 0\nserver:/x /mnt/jaringan nfs4 rw 0 0\n/dev/sda2 / ext4 rw 0 0\n";
        assert_eq!(disks(text), [PathBuf::from("/"), PathBuf::from("/media/a/Disk Foto")]);
        assert_eq!(date(clock::days(2027, 1, 2) * clock::DAY + 9 * 3600 + 30 * 60 + 5), "2027-01-02T09:30:05");
    }
}
