use crate::Page;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Look {
    Windows,
    Dark,
    Light,
}

/// Isi kiri dan kanan notch saat tertutup.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Slot {
    Empty,
    Clock,
    Date,
    Battery,
    Cpu,
    Ram,
    Tasks,
}

impl Slot {
    pub const ALL: [(Slot, &str); 7] = [(Slot::Empty, "Kosong"), (Slot::Clock, "Jam"), (Slot::Date, "Tanggal"), (Slot::Battery, "Baterai"), (Slot::Cpu, "CPU"), (Slot::Ram, "RAM"), (Slot::Tasks, "Tugas")];
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    /// Nama IANA, misalnya Asia/Jakarta.
    pub zone: String,
    pub elevation: f64,
    pub region: String,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub look: Look,
    pub accent: u32,
    /// Persen; 0 mengikuti lebar layar.
    pub scale: u32,
    pub by_click: bool,
    pub left: Slot,
    pub right: Slot,
    pub last_page: Page,
    pub hide_fullscreen: bool,
    pub lyrics_online: bool,
    pub lyrics_offset: i64,
    pub place: Option<Place>,
    pub prayer_alerts: bool,
    /// Pengingat awal dalam menit; 0 berarti tidak.
    pub prayer_early: i64,
    pub hijri_correction: i64,
    pub focus_minutes: i64,
    pub short_minutes: i64,
    pub long_minutes: i64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            look: Look::Dark,
            accent: crate::theme::ACCENTS[0],
            scale: 0,
            by_click: false,
            left: Slot::Clock,
            right: Slot::Battery,
            last_page: Page::Home,
            hide_fullscreen: true,
            lyrics_online: true,
            lyrics_offset: 0,
            place: None,
            prayer_alerts: true,
            prayer_early: 10,
            hijri_correction: 0,
            focus_minutes: 25,
            short_minutes: 5,
            long_minutes: 15,
        }
    }
}

/// Folder data aplikasi.
#[derive(Clone)]
pub struct Store(pub PathBuf);

impl Store {
    /// Berkas yang tidak bisa dibaca disisihkan, bukan ditimpa.
    pub fn load<T: DeserializeOwned + Default>(&self, name: &str) -> T {
        let path = self.0.join(name);
        let Ok(text) = std::fs::read_to_string(&path) else { return T::default() };
        serde_json::from_str(&text).unwrap_or_else(|_| {
            let _ = std::fs::rename(&path, path.with_extension("rusak"));
            T::default()
        })
    }
    /// Ditulis ke berkas sementara dulu, supaya mati listrik di tengah jalan tidak menghapus data lama.
    pub fn save<T: Serialize>(&self, name: &str, value: &T) {
        let _ = std::fs::create_dir_all(&self.0);
        let path = self.0.join(name);
        let draft = path.with_extension("baru");
        if let Ok(text) = serde_json::to_string(value)
            && write(&draft, &text).is_ok()
        {
            let _ = std::fs::rename(&draft, &path);
        }
    }
}

fn write(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::File::create(path)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simpan_baca_dan_berkas_rusak() {
        let dir = std::env::temp_dir().join(format!("hanzdeck-uji-{}", std::process::id()));
        let store = Store(dir.clone());
        let s = Settings { accent: 0x123456, last_page: Page::Notes, ..Default::default() };
        store.save("a.json", &s);
        assert_eq!(store.load::<Settings>("a.json"), s);
        std::fs::write(dir.join("a.json"), r#"{"scale":130}"#).unwrap();
        assert_eq!(store.load::<Settings>("a.json"), Settings { scale: 130, ..Default::default() });
        std::fs::write(dir.join("a.json"), "{rusak").unwrap();
        assert_eq!(store.load::<Settings>("a.json"), Settings::default());
        assert!(dir.join("a.rusak").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
