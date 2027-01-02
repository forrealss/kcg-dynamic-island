//! Jawaban pencari berkas untuk fitur yang meminta.
use std::path::Path;

pub struct Found {
    pub query: String,
    /// Alamat lengkapnya, dan apakah itu folder.
    pub all: Vec<(String, bool)>,
}

impl Found {
    /// Memeriksa juga mana yang folder, jadi dipanggil dari thread pencarinya. Folder jaringan dibiarkan, karena bisa lama menjawab.
    pub fn new(query: String, paths: Vec<String>) -> Found {
        let all = paths.into_iter().map(|p| {
            let folder = !p.starts_with(r"\\") && Path::new(&p).is_dir();
            (p, folder)
        });
        Found { query, all: all.collect() }
    }
}
