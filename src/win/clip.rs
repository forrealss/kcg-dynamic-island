//! Papan klip: mendengar perubahannya, membaca, dan menulis. Isinya tidak pernah ditulis ke disk atau log.
use super::{icons, images, media};
use crate::{
    core::{
        pixels,
        shelf::ClipImage,
    },
    news::{Link, News},
};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::{BI_RGB, BITMAPINFOHEADER, HBITMAP},
        System::{Com::*, DataExchange::*, LibraryLoader::GetModuleHandleW, Memory::*, Ole::*},
        UI::{
            Input::KeyboardAndMouse::*,
            Shell::{DragQueryFileW, HDROP},
            WindowsAndMessaging::*,
        },
    },
    core::*,
};

/// Kabar: isinya berubah, belum dibaca.
pub struct Changed;

/// Isi yang baru disalin pengguna.
pub enum Copied {
    Text(String),
    Image(ClipImage),
}

/// Lebih besar dari ini tidak dicatat, misalnya foto panorama puluhan megapiksel.
const MOST_PIXELS: u64 = 40_000_000;
/// Lebar gambar kecil untuk daftar.
const SMALL: u32 = 160;

/// Penanda resmi yang dipasang pengelola kata sandi agar isinya tidak dicatat.
const SECRET: [PCWSTR; 2] = [w!("ExcludeClipboardContentFromMonitorProcessing"), w!("Clipboard Viewer Ignore")];
/// Berisi 0 bila isinya tidak boleh masuk riwayat.
const HISTORY: PCWSTR = w!("CanIncludeInClipboardHistory");

/// Jendela khusus pesan yang dikabari Windows setiap kali papan klip berubah, selama nilai ini hidup.
pub struct Listener(HWND);

impl Listener {
    pub fn new(link: Link, owner: &'static str) -> Option<Listener> {
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None).ok()?.into();
            let name = w!("HanzDeckRust.PapanKlip");
            RegisterClassExW(&WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(procedure), hInstance: instance, lpszClassName: name, ..Default::default() });
            let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), name, None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(instance), None).ok()?;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(Box::new((link, owner))) as isize);
            let _ = AddClipboardFormatListener(hwnd);
            Some(Listener(hwnd))
        }
    }
}
impl Drop for Listener {
    fn drop(&mut self) {
        unsafe {
            let _ = RemoveClipboardFormatListener(self.0);
            let to = SetWindowLongPtrW(self.0, GWLP_USERDATA, 0) as *mut (Link, &'static str);
            if !to.is_null() {
                drop(Box::from_raw(to));
            }
            let _ = DestroyWindow(self.0);
        }
    }
}

extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_CLIPBOARDUPDATE
            && let Some((link, owner)) = (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const (Link, &'static str)).as_ref()
        {
            link.send(News::Part(owner, Box::new(Changed)));
            return LRESULT(0);
        }
        DefWindowProcW(hwnd, msg, w, l)
    }
}

/// Papan klip yang sedang dibuka; ditutup lagi saat nilainya dibuang.
struct Open;
impl Open {
    fn new(owner: Option<HWND>, attempts: u32) -> Option<Open> {
        for i in 0..attempts {
            if i > 0 {
                std::thread::sleep(Duration::from_millis(15));
            }
            if unsafe { OpenClipboard(owner) }.is_ok() {
                return Some(Open);
            }
        }
        None
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

fn has(format: u32) -> bool {
    unsafe { IsClipboardFormatAvailable(format) }.is_ok()
}
/// Membaca isi berformat ini selagi papan klipnya terbuka.
fn with<T>(format: u32, read: impl FnOnce(&[u8]) -> T) -> Option<T> {
    unsafe {
        let memory = HGLOBAL(GetClipboardData(format).ok()?.0);
        let from = GlobalLock(memory) as *const u8;
        if from.is_null() {
            return None;
        }
        let done = read(std::slice::from_raw_parts(from, GlobalSize(memory)));
        let _ = GlobalUnlock(memory);
        Some(done)
    }
}
fn read_text() -> Option<String> {
    with(CF_UNICODETEXT.0 as u32, |b| {
        let wide: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
        String::from_utf16_lossy(&wide).replace("\r\n", "\n")
    })
}
fn secret() -> bool {
    unsafe { SECRET.iter().any(|n| has(RegisterClipboardFormatW(*n))) || with(RegisterClipboardFormatW(HISTORY), forbidden).unwrap_or(false) }
}
fn forbidden(b: &[u8]) -> bool {
    b.len() >= 4 && b[..4] == [0; 4]
}

/// Membaca isi yang baru disalin di thread sendiri. Aplikasi yang menyalin kadang belum melepas papan klipnya, jadi dicoba beberapa kali.
pub fn read(link: Link, owner: &'static str, images: bool) {
    enum Raw {
        Text(String),
        Image((u32, u32), Vec<u8>),
    }
    let take = move || -> Option<Option<Raw>> {
        let _open = Open::new(None, 1)?;
        if secret() {
            return Some(None);
        }
        if has(CF_UNICODETEXT.0 as u32) {
            return Some(read_text().map(Raw::Text));
        }
        // Berkas gambar yang disalin di Explorer tetap berkas, bukan gambar.
        if !images || !has(CF_BITMAP.0 as u32) || has(CF_HDROP.0 as u32) {
            return Some(None);
        }
        let bitmap = HBITMAP(unsafe { GetClipboardData(CF_BITMAP.0 as u32) }.ok()?.0);
        let good = icons::size_of_bitmap(bitmap).is_some_and(|(w, h)| w as u64 * h as u64 <= MOST_PIXELS);
        Some(if good { icons::pixels_of(bitmap).ok().map(|(w, h, px)| Raw::Image((w, h), px)) } else { None })
    };
    std::thread::spawn(move || {
        let mut found = None;
        for _ in 0..6 {
            found = take();
            if found.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(80));
        }
        let copied = match found.flatten() {
            Some(Raw::Text(t)) => Copied::Text(t),
            Some(Raw::Image(size, px)) => {
                let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                let Some(image) = pack(size, px) else { return };
                Copied::Image(image)
            }
            None => return,
        };
        link.send(News::Part(owner, Box::new(copied)));
    });
}

/// Memadatkan gambar untuk riwayat.
pub fn pack((w, h): (u32, u32), mut px: Vec<u8>) -> Option<ClipImage> {
    // Banyak aplikasi mengisi saluran transparannya dengan nol, sehingga gambarnya tampak kosong; di sini selalu dianggap penuh.
    px.chunks_exact_mut(4).for_each(|p| p[3] = 255);
    let print = |salt: u8| {
        let mut all = DefaultHasher::new();
        (salt, &px).hash(&mut all);
        all.finish()
    };
    let hash = format!("{w}x{h}:{:016x}{:016x}", print(0), print(1));
    let png = images::png((w, h), &px).ok()?;
    // Gambar yang sangat tinggi cukup bagian tengahnya.
    let tall = h.min(w * 3);
    let from = ((h - tall) / 2 * w * 4) as usize;
    let wide = w.min(SMALL);
    let to = (wide, ((tall as u64 * wide as u64 / w as u64) as u32).max(1));
    let small = pixels::shrink(&px[from..from + (tall * w * 4) as usize], (w, tall), to);
    Some(ClipImage { png: Arc::new(png), small: Arc::new(icons::picture(to.0, to.1, small)), w, h, hash })
}

/// Salah bila aplikasi lain sedang memakai papan klipnya.
fn write(owner: HWND, format: u32, size: usize, fill: impl FnOnce(&mut [u8])) -> bool {
    unsafe {
        let Some(_open) = Open::new(Some(owner), 5) else { return false };
        if EmptyClipboard().is_err() {
            return false;
        }
        let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, size) else { return false };
        let to = GlobalLock(memory) as *mut u8;
        if !to.is_null() {
            fill(std::slice::from_raw_parts_mut(to, size));
            let _ = GlobalUnlock(memory);
            // Setelah berhasil, memorinya milik Windows.
            if SetClipboardData(format, Some(HANDLE(memory.0))).is_ok() {
                return true;
            }
        }
        let _ = GlobalFree(Some(memory));
        false
    }
}
pub fn write_text(owner: HWND, text: &str) -> bool {
    let wide: Vec<u8> = text.replace("\r\n", "\n").replace('\n', "\r\n").encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    write(owner, CF_UNICODETEXT.0 as u32, wide.len(), |to| to.copy_from_slice(&wide))
}
/// `px` BGRA, baris atas lebih dulu.
pub fn write_image(owner: HWND, (w, h): (u32, u32), px: &[u8]) -> bool {
    let header = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w as i32, biHeight: h as i32, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, biSizeImage: w * h * 4, ..Default::default() };
    write(owner, CF_DIB.0 as u32, size_of::<BITMAPINFOHEADER>() + px.len(), |to| {
        let (head, body) = to.split_at_mut(size_of::<BITMAPINFOHEADER>());
        head.copy_from_slice(unsafe { std::slice::from_raw_parts((&raw const header).cast(), head.len()) });
        let line = w as usize * 4;
        body.chunks_exact_mut(line).zip(px.chunks_exact(line).rev()).for_each(|(t, f)| t.copy_from_slice(f));
        body.chunks_exact_mut(4).for_each(|p| p[3] = 255);
    })
}
/// Menyalin gambar dari riwayat; membukanya butuh waktu, jadi di thread sendiri. `done` menerima berhasil tidaknya.
pub fn write_png(owner: HWND, png: Arc<Vec<u8>>, done: impl FnOnce(bool) + Send + 'static) {
    let owner = owner.0 as isize;
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        done(media::decode(&png, 30_000).is_ok_and(|(w, h, px)| write_image(HWND(owner as *mut _), (w, h), &px)));
    });
}

/// Berkas yang disalin di Explorer, atau alamat berkas dalam teksnya.
pub fn files(owner: HWND) -> Vec<String> {
    let Some(_open) = Open::new(Some(owner), 5) else { return vec![] };
    match unsafe { GetClipboardData(CF_HDROP.0 as u32) } {
        Ok(h) => paths(HDROP(h.0)),
        Err(_) => read_text().map(|t| t.lines().map(str::to_owned).collect()).unwrap_or_default(),
    }
}
/// Alamat semua berkas di dalam sebuah seretan atau salinan.
pub fn paths(from: HDROP) -> Vec<String> {
    unsafe {
        (0..DragQueryFileW(from, u32::MAX, None))
            .map(|i| {
                let mut text = vec![0u16; DragQueryFileW(from, i, None) as usize + 1];
                let n = DragQueryFileW(from, i, Some(&mut text)) as usize;
                String::from_utf16_lossy(&text[..n])
            })
            .collect()
    }
}

/// Menekan beberapa tombol bersamaan di aplikasi yang sedang aktif.
pub fn press(keys: &[VIRTUAL_KEY]) {
    let one = |k: &VIRTUAL_KEY, up: bool| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: *k, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() } } };
    let all: Vec<INPUT> = keys.iter().map(|k| one(k, false)).chain(keys.iter().rev().map(|k| one(k, true))).collect();
    unsafe { SendInput(&all, size_of::<INPUT>() as i32) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isi_yang_dilarang_dicatat_dikenali() {
        assert!(forbidden(&[0, 0, 0, 0]) && forbidden(&[0, 0, 0, 0, 9]));
        assert!(!forbidden(&[1, 0, 0, 0]) && !forbidden(&[0, 0]));
    }

    /// Window station lain punya papan klip sendiri, jadi milik pengguna tidak tersentuh.
    /// Seluruh prosesnya berpindah ke sana; karena itu tes ini hanya boleh dijalankan sendirian.
    fn own_clipboard() {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn CreateWindowStationW(name: *const u16, flags: u32, access: u32, security: *const u8) -> *mut u8;
            fn SetProcessWindowStation(station: *mut u8) -> i32;
            fn CreateDesktopW(name: *const u16, device: *const u16, mode: *const u8, flags: u32, access: u32, security: *const u8) -> *mut u8;
            fn SetThreadDesktop(desktop: *mut u8) -> i32;
        }
        let name: Vec<u16> = "uji\0".encode_utf16().collect();
        unsafe {
            let station = CreateWindowStationW(std::ptr::null(), 0, 0x37F, std::ptr::null());
            assert!(!station.is_null() && SetProcessWindowStation(station) != 0, "{:?}", GetLastError());
            let desktop = CreateDesktopW(name.as_ptr(), std::ptr::null(), std::ptr::null(), 0, 0x1FF, std::ptr::null());
            assert!(!desktop.is_null() && SetThreadDesktop(desktop) != 0, "{:?}", GetLastError());
        }
    }

    #[test]
    #[ignore = "pindah ke papan klip terpisah; jalankan sendirian: cargo test -- --ignored salinan_bolak_balik"]
    fn salinan_bolak_balik() {
        own_clipboard();
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let (to, from) = std::sync::mpsc::channel();
        let link = Link::new(to, HWND::default());
        let listener = Listener::new(link.clone(), "rak").unwrap();
        let next = || loop {
            unsafe {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&m);
                }
            }
            match from.recv_timeout(Duration::from_millis(900)) {
                Ok(News::Part(_, n)) => return Some(n),
                _ => return None,
            }
        };
        // Semua kabar "berubah" dihabiskan, lalu isinya dibaca seperti saat dipakai sungguhan.
        let read_now = || {
            while next().is_some() {}
            read(link.clone(), "rak", true);
            next().and_then(|n| n.downcast::<Copied>().ok()).map(|c| *c)
        };
        assert!(write_text(listener.0, "satu\ndua é") && next().is_some_and(|n| n.is::<Changed>()), "pendengarnya dikabari");
        assert!(matches!(read_now(), Some(Copied::Text(t)) if t == "satu\ndua é"));
        assert_eq!(files(listener.0), ["satu", "dua é"]);

        // Jendelanya milik thread lain, seperti saat menyalin gambar.
        let (owner, px) = (listener.0.0 as isize, (0..300 * 200).flat_map(|i| [(i % 300 / 2) as u8, (i / 300) as u8, 9, 0]).collect::<Vec<u8>>());
        let sent = px.clone();
        assert!(std::thread::spawn(move || write_image(HWND(owner as *mut _), (300, 200), &sent)).join().unwrap());
        let Some(Copied::Image(image)) = read_now() else { panic!("gambarnya tidak terbaca") };
        let (w, h, back) = media::decode(&image.png, 30_000).unwrap();
        assert!((w, h) == (300, 200) && back.chunks(4).zip(px.chunks(4)).all(|(a, b)| a[..3] == b[..3]), "tidak terbalik dan warnanya tetap");

        // Isi dengan penanda rahasia tidak pernah dibaca.
        for (format, value) in [(SECRET[0], 1u32), (SECRET[1], 1), (HISTORY, 0)] {
            assert!(write_text(listener.0, "rahasia"));
            unsafe {
                let _open = Open::new(Some(listener.0), 5).unwrap();
                let memory = GlobalAlloc(GMEM_MOVEABLE, 4).unwrap();
                *(GlobalLock(memory) as *mut u32) = value;
                let _ = GlobalUnlock(memory);
                SetClipboardData(RegisterClipboardFormatW(format), Some(HANDLE(memory.0))).unwrap();
            }
            assert!(read_now().is_none());
        }
        drop(listener);
    }

    #[test]
    fn gambar_dipadatkan_untuk_riwayat() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let px = |v: u8| (0..400 * 200).flat_map(|i| [v, (i % 400 / 2) as u8, 7, 0]).collect::<Vec<u8>>();
        let (a, b, c) = (pack((400, 200), px(1)).unwrap(), pack((400, 200), px(1)).unwrap(), pack((400, 200), px(2)).unwrap());
        assert_eq!((a.small.w, a.small.h, a.small.pixels[3]), (160, 80, 255));
        assert!(a.hash == b.hash && a.hash != c.hash && a.hash.starts_with("400x200:"));
        let tall = pack((10, 5000), vec![9; 10 * 5000 * 4]).unwrap();
        assert_eq!((tall.small.w, tall.small.h, tall.h), (10, 30, 5000));
    }
}
