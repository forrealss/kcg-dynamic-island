//! Pekerjaan yang ditunda sebentar atau dikerjakan di latar, lalu kembali ke lingkaran utama.
use crate::{app::App, win};
use std::cell::RefCell;

type Job = Box<dyn FnOnce(&mut App)>;

thread_local! {
    static SOON: RefCell<Vec<Job>> = const { RefCell::new(vec![]) };
}

fn work<T: Send + 'static>(a: &App, com: fn() -> bool, f: impl FnOnce() -> T + Send + 'static, then: impl FnOnce(&mut App, T) + Send + 'static) {
    // Saat memotret tampilan atau diuji, tidak ada yang dibaca dari komputer pengguna.
    if cfg!(test) {
        return;
    }
    let link = a.link();
    std::thread::spawn(move || {
        let ready = com();
        let made = f();
        if ready {
            win::com_end();
        }
        link.run(move |a| then(a, made));
    });
}

impl App {
    /// Menjalankan `f` sesudah fitur yang sedang bekerja kembali ke daftarnya, jadi semua fitur bisa dipakai di dalamnya.
    pub fn soon(&self, f: impl FnOnce(&mut App) + 'static) {
        SOON.with_borrow_mut(|l| l.push(Box::new(f)));
        self.link().run(App::run_soon);
    }
    pub fn run_soon(&mut self) {
        for f in SOON.take() {
            f(self);
        }
    }
    /// Mengerjakan `f` di thread latar, lalu `then` di lingkaran utama dengan hasilnya.
    pub fn background<T: Send + 'static>(&self, f: impl FnOnce() -> T + Send + 'static, then: impl FnOnce(&mut App, T) + Send + 'static) {
        work(self, win::com_shared, f, then);
    }
    /// Seperti `background`, untuk pekerjaan shell yang butuh thread STA.
    pub fn on_shell<T: Send + 'static>(&self, f: impl FnOnce() -> T + Send + 'static, then: impl FnOnce(&mut App, T) + Send + 'static) {
        work(self, win::com_alone, f, then);
    }
}
