//! Ikon di dekat jam, mulai bersama Windows, papan klip, dan perintah daya.
use super::window::WM_TRAY;
use windows::{
    Win32::{
        Foundation::*,
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree},
            DataExchange::*,
            LibraryLoader::GetModuleHandleW,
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
const PERSONAL: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
const NAME: PCWSTR = w!("HanzDeck Rust");

pub struct Tray(NOTIFYICONDATAW);

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum Choice {
    Open,
    Settings,
    Startup,
    Exit,
}

impl Tray {
    pub fn new(hwnd: HWND) -> Tray {
        let mut d = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: 1, uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP, uCallbackMessage: WM_TRAY, ..Default::default() };
        for (to, from) in d.szTip.iter_mut().zip("HanzDeck".encode_utf16()) {
            *to = from;
        }
        unsafe {
            let side = GetSystemMetrics(SM_CXSMICON);
            if let Ok(m) = GetModuleHandleW(None)
                && let Ok(icon) = LoadImageW(Some(m.into()), PCWSTR(1 as _), IMAGE_ICON, side, side, LR_DEFAULTCOLOR)
            {
                d.hIcon = HICON(icon.0);
            }
            let _ = Shell_NotifyIconW(NIM_ADD, &d);
        }
        Tray(d)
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

    pub fn menu(&self) -> Option<Choice> {
        let items = [(Choice::Open, w!("Buka HanzDeck")), (Choice::Settings, w!("Pengaturan")), (Choice::Startup, w!("Mulai bersama Windows")), (Choice::Exit, w!("Keluar"))];
        unsafe {
            let menu = CreatePopupMenu().ok()?;
            for (i, (choice, label)) in items.iter().enumerate() {
                let tick = if *choice == Choice::Startup && starts() { MF_CHECKED } else { MF_STRING };
                let _ = AppendMenuW(menu, tick, i + 1, *label);
            }
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            // Tanpa ini menunya tidak menutup saat pengguna mengeklik tempat lain.
            let _ = SetForegroundWindow(self.0.hWnd);
            let picked = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, None, self.0.hWnd, None).0;
            let _ = DestroyMenu(menu);
            (picked > 0).then(|| items[picked as usize - 1].0)
        }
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

fn command() -> HSTRING {
    HSTRING::from(format!("\"{}\"", std::env::current_exe().unwrap_or_default().display()))
}
/// Perintah yang sekarang terdaftar untuk dijalankan saat masuk Windows.
fn entry() -> Option<String> {
    let (mut text, mut size) = ([0u16; 1024], 2048);
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, Some(text.as_mut_ptr().cast()), Some(&mut size)) };
    r.is_ok().then(|| String::from_utf16_lossy(&text[..(size as usize / 2).saturating_sub(1)]))
}
pub fn starts() -> bool {
    entry().is_some_and(|e| e.eq_ignore_ascii_case(&command().to_string_lossy()))
}
pub fn set_starts(on: bool) {
    unsafe {
        if on {
            let wide: Vec<u16> = command().iter().copied().chain([0]).collect();
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(wide.as_ptr().cast()), wide.len() as u32 * 2);
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME);
        }
    }
}

/// Tema terang untuk aplikasi di Pengaturan Windows.
pub fn light() -> bool {
    let (mut v, mut size) = (0u32, 4);
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, PERSONAL, w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some((&raw mut v).cast()), Some(&mut size)) };
    r.is_ok() && v != 0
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

/// Dialog buka atau simpan bawaan Windows. `kind` nama jenis berkas dan polanya.
fn dialog(owner: HWND, class: &GUID, title: &str, kinds: &[(&str, &str)], name: Option<&str>, flags: FILEOPENDIALOGOPTIONS) -> Option<String> {
    unsafe {
        let d: IFileDialog = CoCreateInstance(class, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetTitle(&HSTRING::from(title)).ok()?;
        d.SetOptions(d.GetOptions().ok()? | flags | FOS_FORCEFILESYSTEM).ok()?;
        let kinds: Vec<_> = kinds.iter().map(|k| (HSTRING::from(k.0), HSTRING::from(k.1))).collect();
        if !kinds.is_empty() {
            d.SetFileTypes(&kinds.iter().map(|k| COMDLG_FILTERSPEC { pszName: PCWSTR(k.0.as_ptr()), pszSpec: PCWSTR(k.1.as_ptr()) }).collect::<Vec<_>>()).ok()?;
        }
        if let Some(n) = name {
            d.SetFileName(&HSTRING::from(n)).ok()?;
            d.SetDefaultExtension(w!("json")).ok()?;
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
/// Berkas apa saja; pintasan dipilih sebagai pintasannya, bukan tujuannya.
pub fn pick_any(owner: HWND, title: &str) -> Option<String> {
    dialog(owner, &FileOpenDialog, title, &[], None, FOS_FILEMUSTEXIST | FOS_NODEREFERENCELINKS)
}
pub fn pick_folder(owner: HWND, title: &str) -> Option<String> {
    dialog(owner, &FileOpenDialog, title, &[], None, FOS_PICKFOLDERS)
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

    #[test]
    #[ignore = "menulis ke registri sebentar"]
    fn mulai_bersama_windows() {
        if entry().is_some() {
            return; // sudah dipakai pengguna; jangan disentuh
        }
        set_starts(true);
        let on = starts();
        set_starts(false);
        assert!(on && entry().is_none());
    }
}
