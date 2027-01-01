//! Membaca notifikasi Windows. Kabar perubahannya tidak tersedia untuk aplikasi tanpa paket, dan sekali membaca butuh
//! sekitar 0,1 detik kerja prosesor, jadi `stamp` dipakai untuk tahu kapan perlu membaca. Isinya tidak pernah disimpan.
use crate::clock;
use std::{io::Read, path::PathBuf, sync::OnceLock};
use windows::{
    UI::Notifications::{
        KnownNotificationBindings,
        Management::{UserNotificationListener, UserNotificationListenerAccessStatus as Access},
        NotificationKinds, UserNotification,
    },
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize},
    core::Result,
};

#[derive(Clone, PartialEq, Debug)]
pub struct Notice {
    pub id: u32,
    pub app: String,
    /// Bisa dipakai untuk membuka aplikasinya lewat shell:AppsFolder; kosong bila tidak diketahui.
    pub app_id: String,
    pub title: String,
    pub text: String,
    /// Jam setempat, detik sejak 1970.
    pub at: i64,
}

/// Berubah setiap kali daftar notifikasi Windows berubah; None bila penandanya tidak bisa dibaca.
/// Ini penghitung transaksi basis datanya; hanya 24 byte pertama yang dibaca, isi notifikasinya tidak.
pub fn stamp() -> Option<(u32, u32)> {
    static MARKER: OnceLock<PathBuf> = OnceLock::new();
    let path = MARKER.get_or_init(|| PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(r"Microsoft\Windows\Notifications\wpndatabase.db-shm"));
    let mut head = [0u8; 24];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut head)).ok()?;
    let n = |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
    Some((n(8), n(16)))
}

/// Meminta izin; Windows bisa menanyakannya ke pengguna, jadi dipanggil dari thread tampilan.
pub fn request(done: impl FnOnce(bool) + Send + 'static) {
    let asked = UserNotificationListener::Current().and_then(|l| l.RequestAccessAsync());
    match asked {
        Ok(a) => drop(a.when(move |r| done(r.is_ok_and(|s| s == Access::Allowed)))),
        Err(_) => done(false),
    }
}

/// Semua notifikasi yang masih ada di Windows, terbaru lebih dulu; None bila gagal dibaca. Dipanggil dari thread latar.
pub fn read() -> Option<Vec<Notice>> {
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    let all = UserNotificationListener::Current().and_then(|l| l.GetNotificationsAsync(NotificationKinds::Toast)).and_then(|a| a.join()).ok()?;
    let mut found: Vec<Notice> = all.into_iter().filter_map(|n| one(&n).ok().flatten()).collect();
    found.sort_by_key(|n| -n.at);
    Some(found)
}

fn one(n: &UserNotification) -> Result<Option<Notice>> {
    let lines: Vec<String> = match n.Notification()?.Visual()?.GetBinding(&KnownNotificationBindings::ToastGeneric()?).and_then(|b| b.GetTextElements()) {
        Ok(all) => all.into_iter().filter_map(|t| t.Text().ok()).map(|t| t.to_string_lossy().trim().to_owned()).filter(|t| !t.is_empty()).collect(),
        Err(_) => vec![],
    };
    let Some((title, rest)) = lines.split_first() else { return Ok(None) };
    // Aplikasinya bisa saja sudah dihapus.
    let (app, app_id) = n.AppInfo().and_then(|a| Ok((a.DisplayInfo()?.DisplayName()?.to_string_lossy(), a.AppUserModelId()?.to_string_lossy()))).unwrap_or_default();
    // Waktu Windows dihitung sejak 1601 dalam satuan 100 nanodetik.
    let at = n.CreationTime()?.universal_time / 10_000_000 - 11_644_473_600 + clock::offset();
    Ok(Some(Notice { id: n.Id()?, app, app_id, title: title.clone(), text: rest.join("\n"), at }))
}

/// Menghapusnya juga dari pusat notifikasi Windows.
pub fn remove(ids: Vec<u32>) {
    std::thread::spawn(move || {
        let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
        if let Ok(l) = UserNotificationListener::Current() {
            ids.into_iter().for_each(|id| drop(l.RemoveNotification(id)));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "bertanya ke Windows apakah notifikasi boleh dibaca; isinya tidak dibaca"]
    fn izin_dan_penanda() {
        let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
        let status = UserNotificationListener::Current().and_then(|l| l.GetAccessStatus()).unwrap();
        println!("izin: {}", status.0);
        assert!(stamp().is_some());
    }
}
