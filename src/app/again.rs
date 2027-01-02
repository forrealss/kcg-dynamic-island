//! Menyimpan semuanya, lalu memulai KCG Notch lagi.
use super::*;
use crate::win::program;

impl App {
    /// Menulis yang masih di memori ke disk.
    pub fn flush(&mut self) {
        self.save_note();
        self.save();
    }
    /// Argumen untuk KCG Notch berikutnya: menunggu yang ini selesai, lalu membuka Pengaturan di bagian ini.
    pub fn again(&self, section: Option<&str>) -> Vec<String> {
        let mut all = vec![program::AFTER.to_owned(), std::process::id().to_string()];
        if let Some(s) = section {
            all.extend([program::OPEN.to_owned(), s.to_owned()]);
        }
        if self.store.0 != crate::default_folder() {
            all.extend([program::DATA.to_owned(), self.folder()]);
        }
        all
    }
    /// Salah bila programnya tidak bisa dijalankan lagi, misalnya karena berkasnya sudah dipindah.
    pub fn restart(&mut self, section: Option<&str>) -> bool {
        let arguments = self.again(section);
        let ok = cfg!(test) || std::env::current_exe().and_then(|exe| program::start(&exe, &arguments)).is_ok();
        if ok {
            self.finish();
        }
        ok
    }
    /// Menutup KCG Notch setelah putaran ini selesai.
    pub fn finish(&mut self) {
        self.quit = true;
    }
    /// Layarnya sedang dipakai penuh, jadi pekerjaan yang bisa ditunda menunggu. Tes tidak bergantung pada layar laptopnya.
    pub fn screen_busy(&self) -> bool {
        !cfg!(test) && self.fullscreen()
    }
    #[cfg(test)]
    pub fn finished(&self) -> bool {
        self.quit
    }
}
