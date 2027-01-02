//! Aturan semua aplikasi: sematan bawaan Windows, dan yang tidak perlu tampil.
use serde_json::Value;

/// Nomor aplikasinya, atau berkas .lnk yang bisa memuat variabel seperti %ALLUSERSPROFILE%.
#[derive(Debug, PartialEq)]
pub struct StartPin {
    pub id: String,
    pub link: String,
}

/// Susunan Menu Mulai Windows 11 dalam bentuk JSON dari perintah Export-StartLayout.
pub fn read_layout(json: &str) -> Vec<StartPin> {
    let Ok(all) = serde_json::from_str::<Value>(json.trim_start_matches('\u{FEFF}')) else { return vec![] };
    let text = |p: &Value, name: &str| p.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    let list = all.get("pinnedList").and_then(Value::as_array).cloned().unwrap_or_default();
    list.iter().map(|p| StartPin { id: text(p, "packagedAppId") + &text(p, "desktopAppId"), link: text(p, "desktopAppLink") }).filter(|p| !p.id.is_empty() || !p.link.is_empty()).collect()
}

/// Mengganti %NAMA% dengan isi variabelnya.
pub fn expand(path: &str) -> String {
    let parts: Vec<&str> = path.split('%').collect();
    if parts.len() < 3 {
        return path.to_owned();
    }
    parts.iter().enumerate().map(|(i, p)| if i % 2 == 1 { std::env::var(p).unwrap_or_else(|_| format!("%{p}%")) } else { (*p).to_owned() }).collect()
}

/// Pencopot dan bantuan tidak ikut di daftar semua aplikasi, tetapi tetap bisa dicari.
pub fn is_noise(name: &str) -> bool {
    let name = name.to_lowercase();
    ["uninstall", "copot", "readme", "release notes", "documentation", "website", "manual", "help"].iter().any(|w| name == *w || name.starts_with(&format!("{w} ")) || name.ends_with(&format!(" {w}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sematan_bawaan_windows() {
        let json = r#"{"pinnedList":[{"packagedAppId":"Microsoft.WindowsStore_8wekyb3d8bbwe!App"},{"desktopAppLink":"%ALLUSERSPROFILE%\\a.lnk"},{"lain":1},{"desktopAppId":"Chrome"}]}"#;
        let pins = read_layout(&format!("\u{FEFF}{json}"));
        assert_eq!(pins.iter().map(|p| (p.id.as_str(), p.link.as_str())).collect::<Vec<_>>(), [("Microsoft.WindowsStore_8wekyb3d8bbwe!App", ""), ("", r"%ALLUSERSPROFILE%\a.lnk"), ("Chrome", "")]);
        assert!(read_layout("rusak").is_empty() && read_layout("{}").is_empty());
        assert!(!cfg!(windows) || expand(r"%SystemRoot%\a.lnk").to_lowercase().ends_with(r"windows\a.lnk"));
        assert!(expand("100%") == "100%" && expand("%TIDAKADA%x") == "%TIDAKADA%x");
    }

    #[test]
    fn yang_dilewati() {
        assert!(is_noise("Uninstall Foo") && is_noise("Foo Help") && is_noise("README") && !is_noise("Helper") && !is_noise("Manualku"));
    }
}
