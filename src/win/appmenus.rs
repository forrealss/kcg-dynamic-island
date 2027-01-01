//! Menu klasik (File, Edit, …) milik jendela lain. Hanya aplikasi yang memakai menu bawaan Windows yang punya;
//! aplikasi modern menggambar menunya sendiri dan tidak bisa dibaca.
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        UI::WindowsAndMessaging::*,
    },
    core::PWSTR,
};

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Entry {
    pub text: String,
    /// Pintasan yang tertulis di menunya, misalnya Ctrl+S.
    pub shortcut: String,
    /// 0 bila hanya membuka submenu.
    pub command: u32,
    pub submenu: isize,
    pub enabled: bool,
    pub checked: bool,
    pub separator: bool,
}

fn h(hwnd: isize) -> HWND {
    HWND(hwnd as *mut _)
}
/// Yang ada di baris menu jendela ini.
pub fn top(hwnd: isize) -> Vec<Entry> {
    let menu = unsafe { GetMenu(h(hwnd)) };
    if menu.is_invalid() { vec![] } else { read(menu) }
}
/// Meminta aplikasinya memperbarui isi submenu ini, lalu membacanya.
pub fn open(hwnd: isize, submenu: isize, position: usize) -> Vec<Entry> {
    unsafe { SendMessageTimeoutW(h(hwnd), WM_INITMENUPOPUP, WPARAM(submenu as usize), LPARAM(position as isize), SMTO_ABORTIFHUNG, 250, None) };
    read(HMENU(submenu as *mut _))
}
/// Salah bila Windows menolaknya, yaitu untuk aplikasi yang berjalan sebagai administrator.
pub fn run(hwnd: isize, command: u32) -> bool {
    unsafe { PostMessageW(Some(h(hwnd)), WM_COMMAND, WPARAM((command & 0xFFFF) as usize), LPARAM(0)) }.is_ok()
}

/// "&Simpan\tCtrl+S" menjadi "Simpan" dan "Ctrl+S"; && berarti tanda & sungguhan.
fn label(text: &str) -> (String, String) {
    let (name, keys) = text.split_once('\t').unwrap_or((text, ""));
    (name.replace("&&", "\0").replace('&', "").replace('\0', "&").trim().to_owned(), keys.split('\t').next().unwrap_or("").to_owned())
}

fn read(menu: HMENU) -> Vec<Entry> {
    let mut found = vec![];
    for i in 0..unsafe { GetMenuItemCount(Some(menu)) }.clamp(0, 60) as u32 {
        let mut text = [0u16; 256];
        let mut info = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_FTYPE | MIIM_ID | MIIM_SUBMENU | MIIM_STATE | MIIM_STRING, dwTypeData: PWSTR(text.as_mut_ptr()), cch: 255, ..Default::default() };
        if unsafe { GetMenuItemInfoW(menu, i, true, &mut info) }.is_err() {
            continue;
        }
        let text = String::from_utf16_lossy(text.split(|c| *c == 0).next().unwrap_or_default());
        let ((text, shortcut), separator) = (label(&text), info.fType.0 & MFT_SEPARATOR.0 != 0);
        // Tanpa teks berarti gambar yang digambar sendiri oleh aplikasinya.
        if text.is_empty() && !separator {
            continue;
        }
        let submenu = info.hSubMenu.0 as isize;
        found.push(Entry { text, shortcut, command: if submenu == 0 { info.wID } else { 0 }, submenu, enabled: info.fState.0 & 3 == 0, checked: info.fState.0 & 8 != 0, separator });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::w;

    #[test]
    fn teks_menu_dan_pintasannya() {
        assert_eq!(label("&Simpan sebagai...\tCtrl+Shift+S"), ("Simpan sebagai...".into(), "Ctrl+Shift+S".into()));
        assert_eq!(label("Cari && ganti"), ("Cari & ganti".into(), String::new()));
    }

    #[test]
    fn menu_buatan_sendiri_terbaca() {
        unsafe {
            let (bar, sub) = (CreateMenu().unwrap(), CreatePopupMenu().unwrap());
            AppendMenuW(sub, MF_STRING | MF_CHECKED, 41, w!("&Rapi\tF5")).unwrap();
            AppendMenuW(sub, MF_SEPARATOR, 0, None).unwrap();
            AppendMenuW(sub, MF_STRING | MF_GRAYED, 42, w!("Mati")).unwrap();
            AppendMenuW(bar, MF_POPUP, sub.0 as usize, w!("&Berkas")).unwrap();
            let top = read(bar);
            assert!(top.len() == 1 && top[0].text == "Berkas" && top[0].submenu == sub.0 as isize && top[0].command == 0);
            let inside = read(sub);
            assert_eq!(inside.iter().map(|e| (e.command, e.enabled, e.checked, e.separator)).collect::<Vec<_>>(), [(41, true, true, false), (0, false, false, true), (42, false, false, false)]);
            assert_eq!(inside[0].shortcut, "F5");
            DestroyMenu(bar).unwrap();
        }
    }
}
