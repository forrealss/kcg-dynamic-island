//! Ikon di dekat jam, mulai bersama Windows, papan klip, dan perintah daya.
use super::window::WM_TRAY;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::{CreateBitmap, DeleteObject},
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree},
            DataExchange::*,
            Memory::*,
            Ole::CF_UNICODETEXT,
            Power::SetSuspendState,
            Registry::*,
            Shutdown::{EWX_LOGOFF, ExitWindowsEx, LockWorkStation, SHTDN_REASON_FLAG_PLANNED},
        },
        UI::{Input::KeyboardAndMouse::*, Shell::{Common::COMDLG_FILTERSPEC, *}, WindowsAndMessaging::*},
    },
    core::*,
};

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// Task Manager mencatat di sini bila pengguna mematikannya dari sana.
const APPROVED: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
/// Dijalankan Windows saat pengguna masuk, bukan dibuka pengguna.
pub const BY_WINDOWS: &str = "--mulai";
const PERSONAL: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
const NAME: PCWSTR = w!("HanzDeck Rust");

/// Ikon di dekat jam, dan apakah digambar untuk taskbar terang.
pub struct Tray(NOTIFYICONDATAW, bool);

impl Tray {
    pub fn new(hwnd: HWND) -> Tray {
        let mut d = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: 1, uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP, uCallbackMessage: WM_TRAY, ..Default::default() };
        for (to, from) in d.szTip.iter_mut().zip("HanzDeck".encode_utf16()) {
            *to = from;
        }
        let light = theme(w!("SystemUsesLightTheme"));
        d.hIcon = mark(light);
        let _ = unsafe { Shell_NotifyIconW(NIM_ADD, &d) };
        Tray(d, light)
    }
    /// Taskbar terang butuh ikon gelap, dan sebaliknya.
    pub fn paint(&mut self) {
        let light = theme(w!("SystemUsesLightTheme"));
        if light != self.1 {
            let before = std::mem::replace(&mut self.0.hIcon, mark(light));
            self.1 = light;
            unsafe {
                let _ = Shell_NotifyIconW(NIM_MODIFY, &self.0);
                let _ = DestroyIcon(before);
            }
        }
    }

    /// Ikonnya dipasang lagi setelah Explorer dimulai ulang.
    pub fn again(&self) {
        let _ = unsafe { Shell_NotifyIconW(NIM_ADD, &self.0) };
    }

    /// Notifikasi Windows, untuk saat notch tidak terlihat dan peringatan yang memang diminta tampil di sana.
    pub fn tell(&self, title: &str, text: &str) {
        let mut d = NOTIFYICONDATAW { uFlags: NIF_INFO, dwInfoFlags: NIIF_NONE, ..self.0 };
        let put = |to: &mut [u16], text: &str| {
            let last = to.len() - 1;
            to[..last].iter_mut().zip(text.encode_utf16()).for_each(|(t, c)| *t = c);
        };
        put(&mut d.szInfoTitle, title);
        put(&mut d.szInfo, if text.is_empty() { " " } else { text });
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) };
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.0);
            let _ = DestroyIcon(self.0.hIcon);
        }
    }
}

/// Logo HanzDeck dalam satu warna: tujuh ubin yang membentuk huruf H. Ukurannya genap supaya tetap tajam saat dikecilkan.
fn mark(light: bool) -> HICON {
    const SIDE: usize = 32;
    let shade = if light { 0 } else { 255 };
    let mut px = [0u8; SIDE * SIDE * 4];
    for (column, row) in [(0, 0), (0, 1), (0, 2), (1, 1), (2, 0), (2, 1), (2, 2)] {
        for y in 2 + row * 10..10 + row * 10 {
            for x in 2 + column * 10..10 + column * 10 {
                px[(y * SIDE + x) * 4..][..4].copy_from_slice(&[shade, shade, shade, 255]);
            }
        }
    }
    unsafe {
        let (color, mask) = (CreateBitmap(SIDE as i32, SIDE as i32, 1, 32, Some(px.as_ptr().cast())), CreateBitmap(SIDE as i32, SIDE as i32, 1, 1, Some([0u8; SIDE * SIDE / 8].as_ptr().cast())));
        let icon = CreateIconIndirect(&ICONINFO { fIcon: true.into(), hbmMask: mask, hbmColor: color, ..Default::default() }).unwrap_or_default();
        let _ = (DeleteObject(color.into()), DeleteObject(mask.into()));
        icon
    }
}

fn program() -> String {
    std::env::current_exe().unwrap_or_default().display().to_string()
}
/// Nilai pengguna di registri.
fn value(key: PCWSTR, kind: REG_ROUTINE_FLAGS, to: &mut [u8]) -> Option<usize> {
    let mut size = to.len() as u32;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key, NAME, kind, None, Some(to.as_mut_ptr().cast()), Some(&mut size)) }.is_ok().then_some(size as usize)
}
/// Perintah yang sekarang terdaftar untuk dijalankan saat masuk Windows.
fn entry() -> Option<String> {
    let mut text = [0u8; 2048];
    let n = value(RUN, RRF_RT_REG_SZ, &mut text)?;
    let wide: Vec<u16> = text[..n].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
    Some(String::from_utf16_lossy(&wide))
}
pub fn starts() -> bool {
    let mut state = [0u8; 64];
    // Bit terendah berarti dimatikan dari Task Manager.
    let off = value(APPROVED, RRF_RT_REG_BINARY, &mut state).is_some_and(|n| n > 0 && state[0] & 1 == 1);
    !off && entry().is_some_and(|e| e.to_lowercase().contains(&program().to_lowercase()))
}
/// Salah bila Windows menolak perubahannya. Tes biasa tidak pernah mengubah registri.
pub fn set_starts(on: bool) -> bool {
    cfg!(test) || write_starts(on)
}
fn write_starts(on: bool) -> bool {
    unsafe {
        let done = if on {
            let wide: Vec<u16> = format!("\"{}\" {BY_WINDOWS}", program()).encode_utf16().chain([0]).collect();
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(wide.as_ptr().cast()), wide.len() as u32 * 2).is_ok()
        } else {
            matches!(RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME), ERROR_SUCCESS | ERROR_FILE_NOT_FOUND)
        };
        if done {
            // Pilihan terakhir pengguna yang berlaku, jadi catatan lama dari Task Manager dihapus.
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, NAME);
        }
        done
    }
}

fn theme(name: PCWSTR) -> bool {
    let (mut v, mut size) = (0u32, 4);
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, PERSONAL, name, RRF_RT_REG_DWORD, None, Some((&raw mut v).cast()), Some(&mut size)) };
    r.is_ok() && v != 0
}
/// Tema terang untuk aplikasi di Pengaturan Windows.
pub fn light() -> bool {
    theme(w!("AppsUseLightTheme"))
}
/// Warna aksen Windows yang cukup kontras untuk tombol di jendela biasa.
pub fn accent(light: bool) -> crate::theme::Color {
    accent_shade(if light { 4 } else { 1 })
}
/// Satu dari tujuh warna aksennya, dari terang ke gelap; yang ketiga, dihitung dari nol, pilihan pengguna yang sebenarnya.
pub fn accent_shade(n: usize) -> crate::theme::Color {
    use crate::theme::rgb;
    let (mut all, mut size) = ([0u8; 32], 32);
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent"), w!("AccentPalette"), RRF_RT_REG_BINARY, None, Some(all.as_mut_ptr().cast()), Some(&mut size)) };
    let c = &all[n.min(6) * 4..];
    if r.is_ok() && size >= 28 { rgb((c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32) } else { rgb([0x99EBFF, 0x60CDFF, 0x0091F8, 0x0078D4, 0x005FB8, 0x003E92, 0x001A68][n.min(6)]) }
}
pub fn set_light(on: bool) {
    unsafe {
        let v = u32::from(on);
        for name in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] {
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, PERSONAL, name, REG_DWORD.0, Some((&raw const v).cast()), 4);
        }
        let _ = SendNotifyMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(w!("ImmersiveColorSet").0 as isize));
    }
}

/// Dialog buka atau simpan bawaan Windows. `kinds` nama jenis berkas dan polanya; `name` nama berkas yang disarankan, atau
/// folder yang dibuka lebih dulu bila yang dipilih folder.
fn dialog(owner: HWND, class: &GUID, title: &str, kinds: &[(&str, &str)], name: Option<&str>, flags: FILEOPENDIALOGOPTIONS) -> Option<String> {
    unsafe {
        let d: IFileDialog = CoCreateInstance(class, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetTitle(&HSTRING::from(title)).ok()?;
        d.SetOptions(d.GetOptions().ok()? | flags | FOS_FORCEFILESYSTEM).ok()?;
        let kinds: Vec<_> = kinds.iter().map(|k| (HSTRING::from(k.0), HSTRING::from(k.1))).collect();
        if !kinds.is_empty() {
            d.SetFileTypes(&kinds.iter().map(|k| COMDLG_FILTERSPEC { pszName: PCWSTR(k.0.as_ptr()), pszSpec: PCWSTR(k.1.as_ptr()) }).collect::<Vec<_>>()).ok()?;
        }
        match name {
            Some(folder) if *class == FileOpenDialog => {
                if let Ok(at) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(folder), None) {
                    let _ = d.SetFolder(&at);
                }
            }
            Some(n) => {
                d.SetFileName(&HSTRING::from(n)).ok()?;
                d.SetDefaultExtension(&HSTRING::from(n.rsplit('.').next().unwrap_or_default())).ok()?;
            }
            None => {}
        }
        d.Show(Some(owner)).ok()?;
        let path = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0.cast()));
        text
    }
}
pub fn pick_file(owner: HWND, title: &str, kind: (&str, &str)) -> Option<String> {
    pick_kinds(owner, title, &[kind])
}
/// Beberapa jenis berkas sekaligus; yang pertama terpilih lebih dulu.
pub fn pick_kinds(owner: HWND, title: &str, kinds: &[(&str, &str)]) -> Option<String> {
    dialog(owner, &FileOpenDialog, title, kinds, None, FOS_FILEMUSTEXIST)
}
/// Seperti `pick_file`, dimulai dari folder ini.
pub fn pick_file_from(owner: HWND, title: &str, kind: (&str, &str), folder: &str) -> Option<String> {
    dialog(owner, &FileOpenDialog, title, &[kind], Some(folder), FOS_FILEMUSTEXIST)
}
/// Berkas apa saja; pintasan dipilih sebagai pintasannya, bukan tujuannya.
pub fn pick_any(owner: HWND, title: &str) -> Option<String> {
    dialog(owner, &FileOpenDialog, title, &[], None, FOS_FILEMUSTEXIST | FOS_NODEREFERENCELINKS)
}
pub fn pick_folder(owner: HWND, title: &str) -> Option<String> {
    dialog(owner, &FileOpenDialog, title, &[], None, FOS_PICKFOLDERS)
}
/// Seperti `pick_folder`, dimulai dari folder ini bila ada.
pub fn pick_folder_from(owner: HWND, title: &str, folder: &str) -> Option<String> {
    dialog(owner, &FileOpenDialog, title, &[], Some(folder), FOS_PICKFOLDERS)
}
/// Beberapa berkas atau folder sekaligus.
pub fn pick_many(owner: HWND, title: &str, folders: bool) -> Vec<String> {
    let pick = || -> Result<Vec<String>> {
        unsafe {
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            d.SetTitle(&HSTRING::from(title))?;
            d.SetOptions(d.GetOptions()? | FOS_ALLOWMULTISELECT | FOS_FORCEFILESYSTEM | if folders { FOS_PICKFOLDERS } else { FOS_FILEMUSTEXIST })?;
            d.Show(Some(owner))?;
            let all = d.GetResults()?;
            (0..all.GetCount()?)
                .map(|i| {
                    let path = all.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
                    let text = path.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(path.0.cast()));
                    Ok(text)
                })
                .collect()
        }
    };
    pick().unwrap_or_default()
}
pub fn save_file(owner: HWND, title: &str, name: &str, kind: (&str, &str)) -> Option<String> {
    dialog(owner, &FileSaveDialog, title, &[kind], Some(name), FOS_OVERWRITEPROMPT)
}

pub fn open(target: &str) {
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(target), None, None, SW_SHOWNORMAL) };
}
fn run(program: PCWSTR, args: PCWSTR) {
    unsafe { ShellExecuteW(None, w!("open"), program, args, None, SW_HIDE) };
}
pub fn lock() {
    let _ = unsafe { LockWorkStation() };
}
pub fn sleep() {
    // Panggilannya baru kembali setelah komputernya bangun.
    std::thread::spawn(|| unsafe {
        let _ = SetSuspendState(0, 0, 0);
    });
}
pub fn sign_out() {
    let _ = unsafe { ExitWindowsEx(EWX_LOGOFF, SHTDN_REASON_FLAG_PLANNED) };
}
pub fn restart() {
    run(w!("shutdown.exe"), w!("/r /t 0"));
}
pub fn shut_down() {
    run(w!("shutdown.exe"), w!("/s /t 0"));
}

/// Menekan Windows + satu tombol, misalnya K untuk Cast.
pub fn win_key(key: u16) {
    press(&[VK_LWIN, VIRTUAL_KEY(key)]);
}
/// Menekan beberapa tombol bersamaan, lalu melepasnya dari yang terakhir.
pub fn press(keys: &[VIRTUAL_KEY]) {
    let send = |k: &VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: *k, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() } },
    };
    let all: Vec<INPUT> = keys.iter().map(|k| send(k, false)).chain(keys.iter().rev().map(|k| send(k, true))).collect();
    unsafe { SendInput(&all, size_of::<INPUT>() as i32) };
}

pub fn copy(hwnd: HWND, text: &str) {
    let wide: Vec<u16> = text.replace('\n', "\r\n").encode_utf16().chain([0]).collect();
    unsafe {
        if OpenClipboard(Some(hwnd)).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) {
            let to = GlobalLock(memory) as *mut u16;
            if !to.is_null() {
                to.copy_from_nonoverlapping(wide.as_ptr(), wide.len());
                let _ = GlobalUnlock(memory);
                // Setelah berhasil, memorinya milik Windows.
                if SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(memory.0))).is_err() {
                    let _ = GlobalFree(Some(memory));
                }
            }
        }
        let _ = CloseClipboard();
    }
}
pub fn paste(hwnd: HWND) -> String {
    unsafe {
        if OpenClipboard(Some(hwnd)).is_err() {
            return String::new();
        }
        let mut text = String::new();
        if let Ok(h) = GetClipboardData(CF_UNICODETEXT.0 as u32) {
            let memory = HGLOBAL(h.0);
            let from = GlobalLock(memory) as *const u16;
            if !from.is_null() {
                let all = std::slice::from_raw_parts(from, GlobalSize(memory) / 2);
                text = String::from_utf16_lossy(all.split(|c| *c == 0).next().unwrap_or_default()).replace("\r\n", "\n");
                let _ = GlobalUnlock(memory);
            }
        }
        let _ = CloseClipboard();
        text
    }
}

#[cfg(test)]
mod laptop {
    use super::*;

    /// Digambar Windows ke bitmap di memori; tidak ada ikon yang dipasang di taskbar.
    #[test]
    fn ikon_taskbar_satu_warna() {
        for (light, shade) in [(false, 255), (true, 0)] {
            let (icon, s) = (mark(light), crate::gfx::Surface::new(32, 32).unwrap());
            unsafe {
                DrawIconEx(s.dc, 0, 0, icon, 32, 32, 0, None, DI_NORMAL).unwrap();
                DestroyIcon(icon).unwrap();
            }
            let at = |x: usize, y: usize| s.pixels()[(y * 32 + x) * 4..][..4].to_vec();
            // Tujuh ubin yang membentuk huruf H: kiri dan kanan penuh, tengahnya hanya baris kedua.
            let tiles: Vec<bool> = (0..9).map(|i| at(6 + i % 3 * 10, 6 + i / 3 * 10)[3] == 255).collect();
            assert_eq!(tiles, [true, false, true, true, true, true, true, false, true]);
            assert!(at(6, 6)[0] == shade && at(11, 6)[3] == 0);
        }
    }

    #[test]
    #[ignore = "menulis ke registri sebentar"]
    fn mulai_bersama_windows() {
        if entry().is_some() {
            return; // sudah dipakai pengguna; jangan disentuh
        }
        write_starts(true);
        let on = starts();
        write_starts(false);
        assert!(on && entry().is_none());
    }
}
