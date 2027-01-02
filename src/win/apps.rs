//! Aplikasi yang terpasang, sama dengan isi "Semua aplikasi" di Menu Mulai, dan cara membukanya.
pub use crate::shared::apps::*;
use crate::{core::search::fold, lang::f};
use windows::{
    Win32::{
        Foundation::PROPERTYKEY,
        System::Com::{CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IDataObject},
        UI::{
            Shell::*,
            WindowsAndMessaging::{MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MessageBoxW, SW_SHOWNORMAL},
        },
    },
    core::{GUID, HSTRING, Interface, PCWSTR, PWSTR, Result, w},
};

/// Awalan alamat aplikasi; sisanya bisa dijalankan langsung lewat shell.
pub const FOLDER: &str = r"shell:AppsFolder\";

/// Menjalankan `f` di thread ini dengan COM yang siap untuk shell.
fn on_shell<T>(f: impl FnOnce() -> T) -> Option<T> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()?;
        let done = f();
        CoUninitialize();
        Some(done)
    }
}

fn text(p: Result<PWSTR>) -> Option<String> {
    let p = p.ok()?;
    unsafe {
        let text = p.to_string().ok();
        CoTaskMemFree(Some(p.0.cast()));
        text.filter(|t| !t.is_empty())
    }
}

/// Membaca semuanya; dipanggil dari thread sendiri.
pub fn read() -> Vec<Installed> {
    on_shell(all).unwrap_or_default()
}
fn all() -> Vec<Installed> {
    const LINK: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xB9B4B3FC_2B51_4A42_B5D8_324146AFCF25), pid: 2 }; // System.Link.TargetParsingPath
    let mut all: Vec<Installed> = vec![];
    unsafe {
        let Ok(folder) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) else { return all };
        let Ok(items) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else { return all };
        let mut one = [None];
        while items.Next(&mut one, None).is_ok() {
            let Some(item) = one[0].take() else { break };
            let (Some(name), Some(id)) = (text(item.GetDisplayName(SIGDN_NORMALDISPLAY)), text(item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING))) else { continue };
            let path = item.cast::<IShellItem2>().ok().and_then(|i| text(i.GetString(&LINK))).unwrap_or_default();
            all.push(Installed { name, target: format!("{FOLDER}{id}"), path });
        }
    }
    all.sort_by_cached_key(|a| fold(&a.name));
    let mut seen = std::collections::HashSet::new();
    all.retain(|a| seen.insert(a.target.clone()));
    all
}

/// Membuka aplikasi, folder, berkas, atau alamat dengan aplikasi bawaan Windows, tanpa menahan pemanggilnya.
/// Yang tidak bisa dibuka dijelaskan ke pengguna.
pub fn open(target: &str, arguments: &str) {
    open_or(target, arguments, || {});
}
/// Seperti `open`; `failed` dijalankan di thread latar bila tidak bisa dibuka.
pub fn open_or(target: &str, arguments: &str, failed: impl FnOnce() + Send + 'static) {
    let (target, arguments) = (target.to_owned(), arguments.to_owned());
    std::thread::spawn(move || {
        on_shell(|| unsafe {
            let (file, args) = (HSTRING::from(&target), HSTRING::from(&arguments));
            let mut run = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC, lpVerb: PCWSTR::null(), lpFile: PCWSTR(file.as_ptr()), lpParameters: PCWSTR(args.as_ptr()), nShow: SW_SHOWNORMAL.0, ..Default::default() };
            if let Err(e) = ShellExecuteExW(&mut run) {
                failed();
                let text = format!("{}\n{}", f("Tidak bisa membuka {0}.", &[&target]), e.message());
                MessageBoxW(None, &HSTRING::from(text), w!("KCG Notch"), MB_OK | MB_ICONWARNING | MB_SETFOREGROUND);
            }
        })
    });
}

/// Membuka berkas dengan aplikasi Microsoft Store tertentu, yang tidak punya berkas program untuk dijalankan langsung.
/// Salah bila aplikasinya tidak menerima berkas seperti ini. Dipanggil dari thread yang COM-nya STA.
pub fn open_files(id: &str, files: &[String]) -> bool {
    let attempt = |file: &String| -> Result<()> {
        unsafe {
            let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(file), None)?;
            let all: IShellItemArray = SHCreateShellItemArrayFromShellItem(&item)?;
            let manager: IApplicationActivationManager = CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER)?;
            manager.ActivateForFile(&HSTRING::from(id), &all, None).map(|_| ()).or_else(|_| open_with(id, file, &item))
        }
    };
    files.iter().fold(true, |all, file| attempt(file).is_ok() && all)
}

/// Lewat daftar "Buka dengan" milik Windows, untuk aplikasi desktop yang dikemas di Store seperti Paint.
fn open_with(id: &str, file: &str, item: &IShellItem) -> Result<()> {
    let kind = std::path::Path::new(file).extension().map_or(".".into(), |e| format!(".{}", e.to_string_lossy()));
    unsafe {
        let all = SHAssocEnumHandlers(&HSTRING::from(kind), ASSOC_FILTER_NONE)?;
        let mut one = [None];
        while all.Next(&mut one, None).is_ok() {
            let Some(handler) = one[0].take() else { break };
            if text(handler.GetName()).is_some_and(|n| from_package(id, &n)) {
                let data: IDataObject = item.BindToHandler(None, &BHID_DataObject)?;
                return handler.Invoke(&data);
            }
        }
    }
    Err(windows::core::Error::empty())
}

/// Penangannya bernama sama dengan aplikasinya, atau programnya ada di folder paket aplikasi itu: "Microsoft.Paint_11.0.0.0_x64__8wekyb3d8bbwe".
fn from_package(id: &str, handler: &str) -> bool {
    let (id, handler) = (id.to_lowercase(), handler.to_lowercase());
    let family = id.split('!').next().unwrap_or_default();
    handler == id || family.rfind('_').filter(|i| *i > 0).is_some_and(|i| handler.split('\\').any(|folder| folder.starts_with(&family[..=i]) && folder.ends_with(&family[i..])))
}

/// Daftar sungguhan, untuk foto pembanding.
#[cfg(test)]
pub fn real() -> Vec<Installed> {
    std::thread::spawn(read).join().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aplikasi_store_dikenali_dari_folder_paketnya() {
        let id = "Microsoft.Paint_8wekyb3d8bbwe!App";
        assert!(from_package(id, r"C:\Program Files\WindowsApps\Microsoft.Paint_11.0.0.0_x64__8wekyb3d8bbwe\PaintApp\mspaint.exe"));
        assert!(from_package(id, "microsoft.paint_8wekyb3d8bbwe!app"));
        assert!(!from_package(id, r"C:\Windows\notepad.exe"));
    }

    #[test]
    #[ignore = "membaca daftar aplikasi komputer ini; hanya jumlahnya yang diperiksa"]
    fn daftar_aplikasi() {
        let all = std::thread::spawn(|| on_shell(read)).join().unwrap().unwrap();
        assert!(all.len() > 10 && all.iter().all(|a| a.target.starts_with(FOLDER)));
        assert!(all.iter().any(|a| !a.path.is_empty()) && all.iter().any(|a| a.path.is_empty()));
    }
}
