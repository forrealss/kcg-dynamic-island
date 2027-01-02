//! Susunan aplikasi bawaan desktopnya.
use std::path::Path;

/// macOS tidak punya padanannya, jadi sematan Spotlight mulai kosong.
pub fn start_layout(_folder: &Path) -> String {
    String::new()
}
