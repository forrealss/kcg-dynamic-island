//! Berkas yang dipilih di File Explorer atau desktop yang sedang aktif.
use super::window::{class_of, foreground, held_now};
use windows::{
    Win32::{
        Foundation::HWND,
        System::{
            Com::*,
            Ole::IOleWindow,
            Variant::VARIANT,
        },
        UI::{
            Input::KeyboardAndMouse::{VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT},
            Shell::*,
            WindowsAndMessaging::*,
        },
    },
    core::{Interface, PCWSTR, Result, w},
};

pub fn is_explorer(hwnd: HWND) -> bool {
    matches!(class_of(hwnd).as_str(), "CabinetWClass" | "ExploreWClass" | "Progman" | "WorkerW")
}

/// Daftar berkas sedang difokuskan, jadi tombol yang ditekan bukan ketikan di kolom nama atau pencarian.
pub fn list_focused() -> bool {
    let front = foreground();
    if !is_explorer(front) {
        return false;
    }
    unsafe {
        let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        if GetGUIThreadInfo(GetWindowThreadProcessId(front, None), &mut info).is_err() || info.hwndFocus.is_invalid() || info.flags.contains(GUI_INMENUMODE) {
            return false;
        }
        if !matches!(class_of(info.hwndFocus).as_str(), "DirectUIHWND" | "SysListView32") {
            return false;
        }
        let mut at = Some(info.hwndFocus);
        while let Some(h) = at {
            if class_of(h) == "SHELLDLL_DefView" {
                return true;
            }
            at = GetParent(h).ok().filter(|p| !p.is_invalid());
        }
        false
    }
}

/// Ctrl, Shift, Alt, atau tombol Windows sedang ditahan.
pub fn modified() -> bool {
    [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN].iter().any(|k| held_now(*k))
}

/// Alamat berkas pertama yang dipilih di jendela ini. Explorer bisa lambat menjawab, jadi dipanggil dari thread sendiri.
pub fn selected(window: isize) -> Option<String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let found = read(HWND(window as *mut _)).ok().filter(|p| std::path::Path::new(p).exists()); // tujuan khusus seperti Panel Kontrol tidak punya alamat berkas
        CoUninitialize();
        found
    }
}

unsafe fn read(window: HWND) -> Result<String> {
    unsafe {
        let all: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
        let browser = if matches!(class_of(window).as_str(), "Progman" | "WorkerW") { desktop(&all)? } else { folder(&all, window)? };
        let view: IFolderView2 = browser.QueryActiveShellView()?.cast()?;
        let path = view.GetSelection(false)?.GetItemAt(0)?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let text = path.to_string().unwrap_or_default();
        CoTaskMemFree(Some(path.0.cast()));
        Ok(text)
    }
}

unsafe fn browser(item: &IDispatch) -> Result<IShellBrowser> {
    unsafe { item.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser) }
}

unsafe fn desktop(all: &IShellWindows) -> Result<IShellBrowser> {
    let mut hwnd = 0;
    unsafe { browser(&all.FindWindowSW(&VARIANT::from(0i32), &VARIANT::default(), SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH)?) }
}

/// Setiap tab Explorer terdaftar dengan jendela yang sama; yang aktif berada paling depan.
unsafe fn folder(all: &IShellWindows, window: HWND) -> Result<IShellBrowser> {
    unsafe {
        let front = FindWindowExW(Some(window), None, w!("ShellTabWindowClass"), PCWSTR::null()).ok();
        let mut found = None;
        for i in 0..all.Count()? {
            let Ok(b) = all.Item(&VARIANT::from(i)).and_then(|d| browser(&d)) else { continue };
            let Ok(tab) = b.cast::<IOleWindow>().and_then(|o| o.GetWindow()) else { continue };
            if GetAncestor(tab, GA_ROOT) != window {
                continue;
            }
            if front.is_none_or(|f| f == tab) {
                return Ok(b);
            }
            found = Some(b);
        }
        found.ok_or_else(windows::core::Error::empty)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "bertanya ke Explorer tentang desktop; nama berkasnya tidak ditampilkan"]
    fn explorer_menjawab() {
        std::thread::spawn(|| unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).unwrap();
            let all: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).unwrap();
            let view: IFolderView2 = desktop(&all).unwrap().QueryActiveShellView().unwrap().cast().unwrap();
            // Tanpa pilihan, Explorer menjawab galat atau daftar kosong; keduanya sama-sama berarti tidak ada.
            let n = view.GetSelection(false).and_then(|s| s.GetCount());
            assert!(n.is_err() || n.is_ok_and(|n| n < 100_000));
        })
        .join()
        .unwrap();
        assert!(!is_explorer(HWND::default()));
    }
}
