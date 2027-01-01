//! Membaca pintasan .lnk, termasuk yang tersemat di taskbar. Dipanggil dari thread yang COM-nya STA.
use std::path::Path;
use windows::{
    Win32::{
        Foundation::PROPERTYKEY,
        System::{
            Com::CoTaskMemFree,
            Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW},
        },
        UI::Shell::{IShellItem2, SHCreateItemFromParsingName},
    },
    core::{GUID, HSTRING, w},
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shortcut {
    pub name: String,
    pub path: String,
    /// AppUserModelID yang tertulis di pintasannya; kosong bila tidak ada.
    pub id: String,
    /// Berkas program tujuannya.
    pub target: String,
    pub arguments: String,
}

pub fn read(path: &str) -> Shortcut {
    let name = Path::new(path).file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut s = Shortcut { name, path: path.into(), ..Default::default() };
    if let Ok(item) = unsafe { SHCreateItemFromParsingName::<_, _, IShellItem2>(&HSTRING::from(path), None) } {
        let text = |id: u128, number: u32| unsafe {
            let Ok(p) = item.GetString(&PROPERTYKEY { fmtid: GUID::from_u128(id), pid: number }) else { return String::new() };
            let text = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0.cast()));
            text
        };
        s.id = text(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3, 5);
        s.target = text(0xB9B4B3FC_2B51_4A42_B5D8_324146AFCF25, 2);
        s.arguments = text(0x436F2667_14E2_4FEB_B30A_146C53B5B674, 100);
    }
    s
}

/// Nama paket, 13 huruf penerbit, lalu nama aplikasi di dalam paketnya.
fn store_ids(text: &str) -> Vec<String> {
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_');
    let mut all: Vec<String> = vec![];
    for (at, _) in text.match_indices('!') {
        let before = &text[..at];
        let start = before.char_indices().rev().take_while(|c| plain(c.1)).last().map_or(at, |c| c.0);
        let after: String = text[at + 1..].chars().take_while(|c| plain(*c)).collect();
        let Some((package, maker)) = before[start..].rsplit_once('_') else { continue };
        let good = maker.len() == 13 && maker.chars().all(|c| matches!(c, 'a'..='h' | 'j' | 'k' | 'm' | 'n' | 'p'..='t' | 'v'..='z' | '0'..='9'));
        let package = package.rsplit('_').next().unwrap_or(package);
        let id = format!("{package}_{maker}!{after}");
        if good && package.len() >= 3 && !after.is_empty() && !all.iter().any(|a| a.eq_ignore_ascii_case(&id)) {
            all.push(id);
        }
    }
    all
}

/// Aplikasi yang tersemat di taskbar, dengan urutan yang sama seperti di sana. Aplikasi Microsoft Store tidak punya berkas, hanya `id`.
pub fn pinned() -> Vec<Shortcut> {
    let folder = std::env::var("APPDATA").unwrap_or_default() + r"\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar";
    let Ok(files) = std::fs::read_dir(&folder) else { return vec![] };
    // Folder itu tidak menyimpan urutan. Urutannya ada di registry sebagai deretan nama berkas.
    let (mut data, mut size) = (vec![0u8; 1 << 20], 1u32 << 20);
    let status = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Taskband"), w!("Favorites"), RRF_RT_REG_BINARY, None, Some(data.as_mut_ptr().cast()), Some(&mut size)) };
    data.truncate(if status.is_ok() { size as usize } else { 0 });
    // Teks di alamat ganjil baru terbaca bila mulainya digeser satu byte.
    let halves = [0, 1].map(|from| String::from_utf16_lossy(&data.get(from..).unwrap_or_default().chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()));
    let lower = halves.each_ref().map(|h| h.to_lowercase());
    let place = |text: &str| lower.iter().filter_map(|h| h.find(&text.to_lowercase())).min().unwrap_or(usize::MAX);
    let mut all: Vec<(usize, Shortcut)> = files
        .flatten()
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")))
        .map(|p| (place(&p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()), read(&p.to_string_lossy())))
        .collect();
    for id in halves.iter().flat_map(|h| store_ids(h)) {
        if !all.iter().any(|a| a.1.id.eq_ignore_ascii_case(&id)) {
            all.push((place(&id), Shortcut { id, ..Default::default() }));
        }
    }
    all.sort_by_cached_key(|p| (p.0, p.1.name.to_lowercase()));
    all.into_iter().map(|p| p.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nomor_aplikasi_store() {
        let text = "xx\u{0}Microsoft.WindowsStore_8wekyb3d8bbwe!App\u{0}\u{1}zz bukan!ini a_b!c Claude_pzs8sxrjxfjjc!Claude-2\u{3}";
        assert_eq!(store_ids(text), ["Microsoft.WindowsStore_8wekyb3d8bbwe!App", "Claude_pzs8sxrjxfjjc!Claude-2"]);
    }

    #[test]
    #[ignore = "membaca sematan taskbar laptop ini tanpa mencetak namanya"]
    fn sematan_taskbar() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let all = pinned();
        println!("{} sematan, {} berkas, {} dengan tujuan", all.len(), all.iter().filter(|s| !s.path.is_empty()).count(), all.iter().filter(|s| !s.target.is_empty()).count());
        assert!(all.iter().all(|s| !s.path.is_empty() || !s.id.is_empty()));
    }
}
