//! Nama dan foto akun Windows, serta susunan Menu Mulai bawaannya. Semuanya hanya dibaca di komputer ini.
use std::{
    os::windows::process::CommandExt,
    path::Path,
    time::{Duration, Instant},
};
use windows::{
    Storage::Streams::IRandomAccessStream,
    System::{KnownUserProperties, User, UserAuthenticationStatus, UserPictureSize, UserType},
    core::{HSTRING, Interface, Result},
};

/// Nama tampilan dan fotonya bila ada. Dipanggil dari thread latar.
pub fn read() -> (String, Option<Vec<u8>>) {
    let plain = || std::env::var("USERNAME").unwrap_or_default();
    let Ok(user) = find() else { return (plain(), None) };
    let name = || -> Result<String> {
        let value = user.GetPropertyAsync(&KnownUserProperties::DisplayName()?)?.join()?;
        Ok(value.cast::<windows::Foundation::IReference<HSTRING>>()?.Value()?.to_string_lossy())
    };
    let picture = || -> Result<Vec<u8>> {
        let stream: IRandomAccessStream = user.GetPictureAsync(UserPictureSize::Size64x64)?.join()?.OpenReadAsync()?.join()?.cast()?;
        super::speech::bytes_of(&stream)
    };
    (name().ok().filter(|n| !n.is_empty()).unwrap_or_else(plain), picture().ok().filter(|p| !p.is_empty()))
}
fn find() -> Result<User> {
    User::FindAllAsyncByTypeAndStatus(UserType::LocalUser, UserAuthenticationStatus::LocallyAuthenticated)?.join()?.GetAt(0)
}

/// Aplikasi yang disematkan di Menu Mulai Windows, lewat perintah resmi Export-StartLayout. Kosong bila Windows menolak.
pub fn start_layout(folder: &Path) -> String {
    let file = folder.join("menu-mulai.json");
    let path = file.to_string_lossy().replace('\'', "''");
    let run = std::process::Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", &format!("Export-StartLayout -Path '{path}'")]).creation_flags(0x0800_0000).spawn();
    let Ok(mut child) = run else { return String::new() };
    let start = Instant::now();
    while matches!(child.try_wait(), Ok(None)) {
        if start.elapsed() > Duration::from_secs(20) {
            let _ = child.kill();
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let text = std::fs::read(&file).map(|b| crate::core::script::decode(&b)).unwrap_or_default();
    let _ = std::fs::remove_file(&file);
    text
}
