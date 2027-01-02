//! Versi KCGNotch yang sudah dirilis di GitHub. Repo itu juga memuat versi C# dan prarilis, jadi yang dibaca daftarnya.
use super::sha256::{hex, sha256};
use serde_json::Value;

const REPOSITORY: &str = "forrealss/kcg-notch-rust";
/// Versi Linux dan macOS masih beta: tandanya sendiri, dan di GitHub ditulis sebagai prarilis.
const BETA: bool = !cfg!(windows);
/// Awalan tag rilisnya, dan yang dipakai saat aplikasinya masih bernama HanzDeck Rust.
pub const TAGS: [&str; 2] = if BETA { ["kcgnotch-beta-v", "hanzdeck-rust-beta-v"] } else { ["kcgnotch-v", "hanzdeck-rust-v"] };
/// Lebih besar dari ini pasti bukan program kecil ini.
const LARGEST: u64 = 200 << 20;

pub const HOST: &str = "api.github.com";
pub fn recent() -> String {
    format!("/repos/{REPOSITORY}/releases?per_page=30")
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Version(pub u32, pub u32, pub u32);

impl Version {
    /// Tepat tiga angka, misalnya "1.3.0".
    pub fn read(text: &str) -> Option<Version> {
        let mut n = text.split('.').map(|p| p.parse::<u32>().ok().filter(|_| p.bytes().all(|b| b.is_ascii_digit())));
        let found = Version(n.next()??, n.next()??, n.next()??);
        n.next().is_none().then_some(found)
    }
    /// Versi program ini.
    pub fn own() -> Version {
        Version::read(env!("CARGO_PKG_VERSION")).unwrap_or(Version(0, 0, 0))
    }
}
impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Release {
    pub version: Version,
    /// Alamat unduhan programnya, selalu https di github.com.
    pub file: String,
    pub size: u64,
    /// Sidik berkasnya menurut GitHub, huruf kecil tanpa pemisah.
    pub sha256: String,
}

impl Release {
    /// Nama berkasnya, bagian terakhir alamat unduhannya.
    pub fn name(&self) -> &str {
        self.file.rsplit('/').next().unwrap_or_default()
    }
    /// Halaman unduhan untuk dibuka di peramban.
    pub fn page(&self) -> String {
        format!("https://github.com/{REPOSITORY}/releases/tag/{}", self.file.rsplit('/').nth(1).unwrap_or_default())
    }
    /// Hanya berkas yang persis sama dengan yang dirilis yang boleh dijalankan.
    pub fn matches(&self, file: &[u8]) -> bool {
        file.len() as u64 == self.size && hex(&sha256(file)) == self.sha256
    }
}

/// Nama berkas programnya di sebuah rilis: yang sekarang, lalu yang lama.
fn names(v: Version) -> [String; 2] {
    let chip = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
    match std::env::consts::OS {
        "windows" => ["KCGNotch", "HanzDeck-Rust"].map(|n| format!("{n}-{v}-windows-x64.exe")),
        // Satu berkas untuk kedua jenis prosesor Mac.
        "macos" => ["kcgnotch", "hanzdeck"].map(|n| format!("{n}-{v}-macos-universal")),
        os => ["kcgnotch", "hanzdeck"].map(|n| format!("{n}-{v}-{os}-{chip}")),
    }
}

/// Rilis terbaru yang bisa dipasang. Galat berarti ini bukan jawaban dari GitHub, dan None belum ada rilisnya.
pub fn newest(json: &[u8]) -> Result<Option<Release>, ()> {
    let Ok(Value::Array(all)) = serde_json::from_slice(json) else { return Err(()) };
    Ok(all.iter().filter_map(read).max_by_key(|r| r.version))
}

/// None untuk draf, prarilis, rilis versi C#, serta rilis tanpa program atau tanpa sidik yang bisa dicocokkan.
fn read(r: &Value) -> Option<Release> {
    if r["draft"].as_bool()? || r["prerelease"].as_bool()? && !BETA {
        return None;
    }
    let tag = r["tag_name"].as_str()?;
    let version = Version::read(TAGS.iter().find_map(|t| tag.strip_prefix(t))?)?;
    let assets = r["assets"].as_array()?;
    let (name, asset) = names(version).into_iter().find_map(|n| assets.iter().find(|a| a["name"] == n.as_str()).map(|a| (n, a)))?;
    let (file, digest, size) = (asset["browser_download_url"].as_str()?, asset["digest"].as_str()?.strip_prefix("sha256:")?, asset["size"].as_u64()?);
    let trusted = file.starts_with("https://github.com/") && file.ends_with(&format!("/releases/download/{tag}/{name}"));
    let marked = digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit());
    (trusted && marked && (1..=LARGEST).contains(&size)).then(|| Release { version, file: file.into(), size, sha256: digest.to_lowercase() })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Satu rilis seperti di jawaban GitHub, untuk berkas ini.
    pub fn listed(version: &str, file: &[u8]) -> Value {
        named(version, file, 0)
    }
    /// Dengan nama sekarang (0), atau nama lamanya (1).
    fn named(version: &str, file: &[u8], which: usize) -> Value {
        let (tag, name) = (format!("{}{version}", TAGS[which]), &names(Version::read(version).unwrap())[which]);
        serde_json::json!({ "tag_name": tag, "draft": false, "prerelease": false, "assets": [
            { "name": "catatan.txt", "size": 9, "digest": null, "browser_download_url": "https://github.com/x" },
            { "name": name, "size": file.len(), "digest": format!("sha256:{}", hex(&sha256(file))), "browser_download_url": format!("https://github.com/{REPOSITORY}/releases/download/{tag}/{name}") },
        ] })
    }
    fn newest_of(all: &[Value]) -> Option<Release> {
        newest(&serde_json::to_vec(all).unwrap()).unwrap()
    }

    #[test]
    fn versi() {
        let v = |t| Version::read(t);
        assert!(v("1.10.0") > v("1.9.9") && v("2.0.0") > v("1.99.99") && v("1.2.3") == Some(Version(1, 2, 3)));
        for bad in ["", "1.3", "1.3.0.1", "1.3.x", "+1.3.0", "1. 3.0", "1.3.0-beta", "v1.3.0", "1.3.99999999999"] {
            assert_eq!(v(bad), None, "{bad}");
        }
        assert!(Version::own() > Version(0, 0, 0) && Version::own().to_string() == env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn yang_terbaru_diambil_dari_daftarnya() {
        let other = serde_json::json!({ "tag_name": "v9.0.0", "draft": false, "prerelease": false, "assets": [{ "name": "HanzDeck-9.0.0-setup.exe", "size": 4, "digest": "sha256:0", "browser_download_url": "https://github.com/a" }] });
        let r = newest_of(&[other.clone(), listed("0.9.0", b"a"), listed("0.10.1", b"program"), listed("0.10.0", b"c")]).unwrap();
        assert_eq!((r.version, r.size, r.name()), (Version(0, 10, 1), 7, names(Version(0, 10, 1))[0].as_str()));
        if cfg!(windows) {
            assert!(r.file.ends_with("/releases/download/kcgnotch-v0.10.1/KCGNotch-0.10.1-windows-x64.exe"));
            assert_eq!(r.page(), "https://github.com/forrealss/kcg-notch-rust/releases/tag/kcgnotch-v0.10.1");
        }
        // Rilis dari sebelum aplikasinya berganti nama tetap dikenali, termasuk yang tag-nya lama dan berkasnya sudah baru.
        let old = newest_of(&[named("0.9.0", b"a", 1), named("0.11.0", b"lama", 1)]).unwrap();
        assert_eq!((old.version, old.name()), (Version(0, 11, 0), names(Version(0, 11, 0))[1].as_str()));
        assert!(old.matches(b"lama") && old.page().ends_with(&format!("/releases/tag/{}0.11.0", TAGS[1])));
        let mixed = serde_json::from_str(&listed("0.12.0", b"x").to_string().replace(TAGS[0], TAGS[1])).unwrap();
        assert_eq!(newest_of(&[mixed, named("0.2.0", b"a", 1)]).unwrap().page(), format!("https://github.com/{REPOSITORY}/releases/tag/{}0.12.0", TAGS[1]));
        assert!(r.matches(b"program") && !r.matches(b"progran") && !r.matches(b"progra") && !r.matches(b""));
        // Belum ada rilis versi Rust sama sekali, atau bukan jawaban dari GitHub.
        assert_eq!((newest_of(&[other]), newest_of(&[])), (None, None));
        for bad in [&b"{\"message\":\"Not Found\"}"[..], b"<html>", b""] {
            assert!(newest(bad).is_err());
        }
    }

    #[test]
    fn yang_tidak_bisa_dipercaya_dilewati() {
        let change = |f: fn(&mut Value)| {
            let mut r = listed("1.0.0", b"x");
            f(&mut r);
            newest_of(&[r])
        };
        assert!(change(|_| {}).is_some() && change(|r| r["assets"][1]["digest"] = r["assets"][1]["digest"].as_str().unwrap().to_uppercase().replace("SHA256", "sha256").into()).unwrap().matches(b"x"));
        let bad: [fn(&mut Value); 14] = [
            |r| r["draft"] = true.into(),
            |r| r["prerelease"] = if BETA { Value::Null } else { true.into() },
            |r| r["tag_name"] = "v1.0.0".into(),
            |r| r["tag_name"] = format!("{}1.0", TAGS[0]).into(),
            |r| r["tag_name"] = format!("{}1.0.1", TAGS[0]).into(),
            |r| r["assets"][1]["digest"] = Value::Null,
            |r| r["assets"][1]["digest"] = "sha1:abc".into(),
            |r| r["assets"][1]["digest"] = format!("sha256:{}", "g".repeat(64)).into(),
            |r| r["assets"][1]["size"] = 0.into(),
            |r| r["assets"][1]["size"] = (LARGEST + 1).into(),
            |r| r["assets"][1]["name"] = "KCGNotch-1.0.0-amiga".into(),
            |r| r["assets"][1]["browser_download_url"] = r["assets"][1]["browser_download_url"].as_str().unwrap().replace("https", "http").into(),
            |r| r["assets"][1]["browser_download_url"] = r["assets"][1]["browser_download_url"].as_str().unwrap().replace("github.com", "github.com.contoh.id").into(),
            |r| r["assets"][1]["browser_download_url"] = format!("https://github.com/a/b/releases/download/{}1.0.0/lain.exe", TAGS[0]).into(),
        ];
        for (i, f) in bad.into_iter().enumerate() {
            assert_eq!(change(f), None, "{i}");
        }
    }
}
