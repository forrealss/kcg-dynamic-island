//! Ruang di tepi layar untuk Dock dan bar atas, lewat penanda yang sama dengan panel desktopnya.
use super::{
    appwindows::Place,
    window::{self, managed, process_of},
    x11::{Server, side},
};
use crate::win::window::{Handle, Monitor};
use std::sync::Mutex;
use x11rb::{
    connection::Connection as _,
    protocol::xproto::{AtomEnum, ConnectionExt as _},
};

pub struct AppBar {
    window: u32,
    /// Di tepi atas, letak layarnya, tebal yang diminta, dan tempat yang didapat.
    granted: Option<(bool, Place, i32, Place)>,
}
impl AppBar {
    pub fn new(window: Handle) -> AppBar {
        AppBar { window: window.0 as u32, granted: None }
    }
    /// Memesan tepi atas atau bawah setebal `thick` piksel, di sebelah panel desktop yang sudah ada di sana.
    pub fn reserve(&mut self, top: bool, m: &Monitor, thick: i32, again: bool) -> Place {
        let screen = (m.left, m.top, m.w, m.h);
        if let Some(g) = self.granted.filter(|g| !again && (g.0, g.1, g.2) == (top, screen, thick) && (!top || g.3.1 == m.roof)) {
            return g.3;
        }
        let Some(x) = side() else { return (m.left, if top { m.roof } else { m.top + m.h - thick }, m.w, thick) };
        let place = (m.left, if top { m.roof } else { floor(x, m) - thick }, m.w, thick);
        let whole = x.conn.get_geometry(x.root).ok().and_then(|c| c.reply().ok()).map_or(m.top + m.h, |r| r.height as i32);
        // Ruangnya dihitung dari tepi seluruh layar, jadi pesanan di antara dua layar yang bertumpuk akan menelan layar di luarnya.
        let between = window::monitors().iter().any(|o| o.left < m.left + m.w && m.left < o.left + o.w && if top { o.top < m.top } else { o.top + o.h > m.top + m.h });
        if between {
            self.clear();
        } else {
            let strut = strut(top, place, whole);
            x.set_numbers(self.window, "_NET_WM_STRUT_PARTIAL", AtomEnum::CARDINAL, &strut);
            x.set_numbers(self.window, "_NET_WM_STRUT", AtomEnum::CARDINAL, &strut[..4]);
            let _ = x.conn.flush();
        }
        self.granted = Some((top, screen, thick, place));
        place
    }
    /// Supaya dipesan ulang dari awal.
    pub fn forget(&mut self) {
        self.granted = None;
    }
    pub fn release(&mut self) {
        if self.granted.take().is_some() {
            self.clear();
            window::forget();
        }
    }
    fn clear(&self) {
        let Some(x) = side() else { return };
        for name in ["_NET_WM_STRUT_PARTIAL", "_NET_WM_STRUT"] {
            let _ = x.conn.delete_property(self.window, x.atom(name));
        }
        let _ = x.conn.flush();
    }
}
impl Drop for AppBar {
    fn drop(&mut self) {
        self.release();
    }
}

/// Tebal dari tepi kiri, kanan, atas, dan bawah, lalu awal dan akhir tiap tepinya.
fn strut(top: bool, (l, t, w, h): Place, whole: i32) -> [u32; 12] {
    let (mut all, at) = ([0; 12], if top { 2 } else { 3 });
    all[at] = if top { t + h } else { whole - t } as u32;
    (all[4 + at * 2], all[5 + at * 2]) = (l as u32, (l + w - 1) as u32);
    all
}
/// Tepi bawah yang masih bebas dari panel desktopnya. Pesanan HanzDeck sendiri tidak dihitung.
fn floor(x: &Server, m: &Monitor) -> i32 {
    /// Panel yang digambar desktopnya sendiri bukan jendela; letaknya hanya terlihat dari area kerja sebelum HanzDeck memesan tempat.
    static SHELL: Mutex<Vec<(Place, i32)>> = Mutex::new(vec![]);
    let (screen, edge) = ((m.left, m.top, m.w, m.h), m.top + m.h);
    let all = managed(x).into_iter().filter(|w| process_of(x, *w) != std::process::id());
    let struts = all.filter_map(|w| <[u32; 12]>::try_from(x.numbers(w, "_NET_WM_STRUT_PARTIAL")).ok());
    let whole = x.conn.get_geometry(x.root).ok().and_then(|c| c.reply().ok()).map_or(edge, |r| r.height as i32);
    let others = struts.filter(|s| s[3] > 0 && (s[10] as i32) < m.left + m.w && s[11] as i32 >= m.left).map(|s| whole - s[3] as i32).filter(|t| *t > m.top + m.h / 2 && *t < edge).min();
    let Ok(mut shell) = SHELL.lock() else { return others.unwrap_or(edge) };
    let known = match shell.iter().find(|s| s.0 == screen) {
        Some(s) => s.1,
        None => {
            let free = if others.is_some() || m.work.3 < m.top + m.h / 2 { edge } else { m.work.3.min(edge) };
            shell.push((screen, free));
            free
        }
    };
    others.unwrap_or(known)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pesanan_dihitung_dari_tepi_seluruh_layar() {
        // Bar 30 piksel di bawah panel desktop setebal 32, di layar kedua yang mulai dari 1920.
        assert_eq!(strut(true, (1920, 32, 2560, 30), 1440), [0, 0, 62, 0, 0, 0, 0, 0, 1920, 4479, 0, 0]);
        assert_eq!(strut(false, (0, 1000, 1920, 80), 1080), [0, 0, 0, 80, 0, 0, 0, 0, 0, 0, 0, 1919]);
        // Layar pertama lebih pendek daripada yang kedua.
        assert_eq!(strut(false, (0, 1000, 1920, 80), 1440)[3], 440);
    }

    #[test]
    fn tanpa_layar_tetap_memberi_tempat() {
        let m = Monitor { left: 0, top: 0, w: 1920, h: 1080, roof: 32, ..Default::default() };
        let mut bar = AppBar::new(Handle(1));
        assert_eq!((bar.reserve(true, &m, 30, false), bar.reserve(false, &m, 70, false)), ((0, 32, 1920, 30), (0, 1010, 1920, 70)));
        bar.release();
    }
}
