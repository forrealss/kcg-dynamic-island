//! Susunan Menu Mulai bawaan Windows. Hanya dibaca di komputer ini.
use std::{
    os::windows::process::CommandExt,
    path::Path,
    time::{Duration, Instant},
};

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
