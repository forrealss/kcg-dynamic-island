//! Aplikasi favorit pengguna di desktopnya.
use super::shortcuts;
use std::path::Path;

/// Isi awal sematan Spotlight: aplikasi favorit di desktopnya, dalam bentuk yang sama dengan Export-StartLayout milik Windows.
pub fn start_layout(_folder: &Path) -> String {
    let pins: Vec<_> = shortcuts::pinned().into_iter().map(|s| serde_json::json!({ "desktopAppId": s.id })).collect();
    serde_json::json!({ "pinnedList": pins }).to_string()
}
