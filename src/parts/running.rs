//! Aplikasi yang sedang berjalan, dikelompokkan seperti di taskbar. Dipakai Dock, bar atas, dan Stage Manager.
//! Hanya bekerja selama ada yang memakainya, dan hanya saat Windows memberi tahu ada perubahan.
use super::Part;
use crate::{
    app::App,
    core::docking::{AppMatch, KnownApp},
    win::{
        appwindows::{self, AppWindow, AppWindows},
        window::{self, shell_event},
    },
};
use std::{any::Any, collections::HashSet};

#[derive(Clone, PartialEq, Debug)]
pub struct RunningApp {
    pub app: KnownApp,
    /// Jendela terdepan lebih dulu.
    pub windows: Vec<AppWindow>,
}

#[derive(Default)]
pub struct Running {
    pub apps: Vec<RunningApp>,
    pub known: AppMatch,
    /// Bertambah setiap kali ada yang berubah, supaya pemakainya tahu kapan harus menggambar ulang.
    pub version: u64,
    windows: AppWindows,
    active: isize,
    flashing: HashSet<isize>,
    users: Vec<&'static str>,
    settle: Option<f64>,
    checked: f64,
    matched: f64,
}

impl Running {
    /// Jendela aplikasi yang sedang dipakai; 0 saat desktop yang aktif. Panel milik KCG Notch sendiri tidak dihitung.
    /// Yang diperkecil tidak pernah dihitung aktif: setelah diperkecil kadang tidak ada kabar jendela penggantinya,
    /// dan tanpa ini klik berikutnya di Dock memperkecilnya lagi, bukan membukanya.
    pub fn active(&self) -> isize {
        if self.active != 0 && appwindows::minimized(self.active) { 0 } else { self.active }
    }
    pub fn flashing(&self, app: &RunningApp) -> bool {
        app.windows.iter().any(|w| self.flashing.contains(&w.hwnd))
    }
    pub fn of(&self, hwnd: isize) -> Option<&RunningApp> {
        self.apps.iter().find(|a| a.windows.iter().any(|w| w.hwnd == hwnd))
    }
    fn soon(&mut self, now: f64) {
        self.settle.get_or_insert(now + 60.0);
    }
    /// Daftar aplikasi di Menu Mulai dibaca di thread lain, karena shell bisa lama menjawab.
    fn load(&mut self, a: &App, now: f64) {
        self.matched = now;
        let link = a.link();
        std::thread::spawn(move || link.send(crate::news::News::Part("jendela", Box::new(AppMatch::new(crate::win::apps::installed().into_iter().map(|a| KnownApp { name: a.name, target: a.target, path: a.path }))))));
    }
    pub fn read(&mut self, a: &App) {
        self.known.own = a.set.dock_items.iter().flat_map(|i| i.items.iter().chain([i])).filter(|i| !i.id.is_empty()).map(|i| i.id.to_lowercase()).collect();
        let windows = self.windows.read();
        self.flashing.retain(|f| windows.iter().any(|w| w.hwnd == *f));
        // Yang belum berjudul tetap jendela aktif.
        if self.active != 0 && windows.iter().all(|w| w.hwnd != self.active) && !appwindows::on_taskbar(self.active) {
            self.active = 0;
        }
        self.group(windows);
    }
    fn group(&mut self, windows: Vec<AppWindow>) {
        // Yang sudah tampil tidak berpindah tempat; yang baru menyusul di belakang.
        let mut next: Vec<RunningApp> = self.apps.iter().map(|a| RunningApp { app: a.app.clone(), windows: vec![] }).collect();
        for w in windows {
            let app = self.known.find(&w.id, &w.path);
            match next.iter_mut().find(|a| a.app == app) {
                Some(a) => a.windows.push(w),
                None => next.push(RunningApp { app, windows: vec![w] }),
            }
        }
        next.retain(|a| !a.windows.is_empty());
        if next != self.apps {
            self.apps = next;
            self.version += 1;
        }
    }
    /// Isi karangan untuk memotret tampilan.
    #[cfg(test)]
    pub fn show(&mut self, apps: Vec<RunningApp>, known: AppMatch, active: isize) {
        (self.apps, self.known, self.active) = (apps, known, active);
        self.version += 1;
    }
}

impl App {
    /// Mulai atau berhenti memakai daftar aplikasi berjalan; `who` nama pemakainya.
    pub fn use_running(&mut self, who: &'static str, on: bool, now: f64) {
        let hwnd = self.hwnd();
        let Some(r) = self.part_mut::<Running>() else { return };
        let before = r.users.len();
        r.users.retain(|u| *u != who);
        if on {
            r.users.push(who);
        }
        let (was, is) = (before > 0, !r.users.is_empty());
        if was == is || cfg!(test) {
            return;
        }
        window::watch_shell(hwnd, is);
        if is {
            r.soon(now);
            (r.matched, r.checked) = (f64::MIN, now);
            self.with_part("jendela", |p, a| p.foreground(a, window::foreground().0 as isize, now));
        } else {
            (r.apps, r.active, r.settle) = (vec![], 0, None);
            r.version += 1;
        }
    }
}

impl Part for Running {
    fn name(&self) -> &'static str {
        "jendela"
    }
    fn foreground(&mut self, _a: &mut App, hwnd: isize, now: f64) {
        if self.users.is_empty() {
            return;
        }
        // Kotak dialog mewakili jendela pemiliknya.
        let mut hwnd = hwnd;
        if !appwindows::on_taskbar(hwnd) {
            let owner = appwindows::owner_of(hwnd);
            if appwindows::on_taskbar(owner) {
                hwnd = owner;
            }
        }
        if appwindows::on_taskbar(hwnd) {
            self.active = hwnd;
            self.flashing.remove(&hwnd);
        } else if appwindows::is_desktop(hwnd) {
            self.active = 0;
        } else {
            return;
        }
        self.version += 1;
        self.soon(now);
    }
    fn shell(&mut self, _a: &mut App, what: u32, hwnd: isize, now: f64) {
        if self.users.is_empty() {
            return;
        }
        if what == shell_event::FLASH {
            if hwnd != self.active && self.flashing.insert(hwnd) {
                self.version += 1;
            }
        } else {
            self.soon(now);
        }
    }
    fn step(&mut self, a: &mut App, now: f64) {
        if self.users.is_empty() {
            return;
        }
        if self.settle.is_some_and(|s| now >= s) {
            self.settle = None;
            self.read(a);
        }
        if now - self.matched > 15.0 * 60_000.0 {
            self.load(a, now);
        }
    }
    fn second(&mut self, a: &mut App, now: f64) {
        // Jaring pengaman untuk perubahan yang tidak diberitakan, misalnya berpindah desktop virtual.
        if !self.users.is_empty() && now - self.checked >= 3000.0 && !a.fullscreen() {
            self.checked = now;
            self.read(a);
        }
    }
    fn wake(&self, _a: &App, _now: f64) -> Option<f64> {
        self.settle
    }
    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, _now: f64) {
        if let Ok(known) = news.downcast::<AppMatch>() {
            self.known = *known;
            self.version += 1;
            if !self.users.is_empty() {
                self.read(a);
            }
        }
    }
    fn quit(&mut self, a: &mut App) {
        if !self.users.is_empty() {
            window::watch_shell(a.hwnd(), false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dikelompokkan_tanpa_berpindah_tempat() {
        let w = |hwnd, path: &str| AppWindow { hwnd, id: String::new(), path: path.into(), title: "judul".into(), minimized: false, monitor: "1".into() };
        let mut r = Running::default();
        r.group(vec![w(1, r"C:\a.exe"), w(2, r"C:\b.exe"), w(3, r"C:\a.exe")]);
        assert_eq!(r.apps.iter().map(|a| (a.app.name.as_str(), a.windows.len())).collect::<Vec<_>>(), [("A", 2), ("B", 1)]);
        let v = r.version;
        // Urutan jendelanya berubah karena b dipakai, tetapi ikonnya tetap di tempatnya.
        r.group(vec![w(2, r"C:\b.exe"), w(3, r"C:\a.exe"), w(1, r"C:\a.exe"), w(4, r"C:\c.exe")]);
        assert_eq!(r.apps.iter().map(|a| a.app.name.as_str()).collect::<Vec<_>>(), ["A", "B", "C"]);
        assert!(r.version > v && r.apps[0].windows[0].hwnd == 3 && r.of(4).is_some());
        r.group(vec![w(4, r"C:\c.exe")]);
        assert_eq!(r.apps.len(), 1);
    }
}
