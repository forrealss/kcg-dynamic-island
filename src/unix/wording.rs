//! Tulisan dan setelan yang berbeda dari versi Windows. Yang isinya memang lain ada di tabelnya; sisanya cukup mengganti nama sistemnya.
use std::{collections::HashMap, sync::OnceLock};

#[cfg(target_os = "macos")]
const SYSTEM: &str = "macOS";
#[cfg(not(target_os = "macos"))]
const SYSTEM: &str = "Linux";
#[cfg(target_os = "macos")]
const OWN: &str = include_str!("tabel/macos.json");
#[cfg(not(target_os = "macos"))]
const OWN: &str = include_str!("tabel/linux.json");

/// Tidak ada artinya di luar Windows.
const SKIPPED: [&str; 16] = [
    "Sembunyikan taskbar Windows",
    "Taskbar kembali sendiri saat Dock dimatikan atau KCG Notch ditutup, juga bila KCG Notch berhenti mendadak.",
    "Ikon tersembunyi",
    "Sertakan ikon tersembunyi (uji coba)",
    "Ikon tersembunyi membuka panel milik Windows, yang tidak selalu mau tampil saat taskbar disembunyikan.",
    "Ikon tersembunyi masih uji coba: membuka panel milik Windows, yang tidak selalu mau tampil saat taskbar disembunyikan.",
    "Tombol Windows membuka Spotlight",
    "Pintasan lain seperti Win+E dan Win+D tetap bekerja. Di aplikasi layar penuh, tombol Windows dibiarkan membuka menu bawaan.",
    "Samakan dengan Menu Mulai Windows",
    "Pratinjau berkas",
    "Tekan Spasi di File Explorer atau desktop",
    "Tekan Spasi pada berkas yang dipilih untuk melihat isinya, dan tekan lagi untuk menutup. Panah berpindah ke berkas lain.",
    "Terpejam saat kata sandi diketik",
    "KCG Notch hanya menanyakan ke Windows apakah kolom yang dipakai kolom sandi. Isinya tidak pernah dibaca.",
    "Pasang di semua layar",
    "Cast",
];
/// Tambahannya di macOS, yang tidak memberi jalan untuk ini.
const NOT_ON_MAC: [&str; 6] = [
    "Mirip macOS",
    "Ganti indikator volume Windows",
    "KCG Notch menangani tombol volume di keyboard supaya indikator Windows tidak ikut muncul. Berhenti otomatis saat aplikasi layar penuh dipakai.",
    "Notifikasi Windows",
    "Dibaca hanya di komputer ini dan tidak disimpan. Supaya notifikasi tidak muncul dobel, nyalakan \"Jangan ganggu\" di Windows; notifikasinya tetap masuk ke notch.",
    "Jangan ganggu di Windows",
];
/// Sudah ada di macOS sendiri, dan tidak bisa digantikan.
const PARTS: [&str; 3] = ["Dock", "Bar atas", "Stage Manager"];

type Words = HashMap<String, HashMap<String, String>>;

/// Mengganti tulisan berkunci ini dengan yang benar untuk sistem ini. Dilihat dari teks Indonesianya, karena di bahasa Inggris
/// "windows" juga berarti jendela. Tes memakai tulisan aslinya.
pub fn adapt(key: &str, code: &str, text: String) -> String {
    static WORDS: OnceLock<Words> = OnceLock::new();
    if cfg!(test) {
        return text;
    }
    let own = WORDS.get_or_init(|| serde_json::from_str(OWN).unwrap_or_default());
    match own.get(key).and_then(|w| w.get(code)) {
        Some(found) => found.clone(),
        None if key.contains("Windows") => text.replace("Windows", SYSTEM),
        None => text,
    }
}
/// Setelan dengan nama ini tidak ada artinya di sistem ini.
pub fn skips(label: &str) -> bool {
    !cfg!(test) && (SKIPPED.contains(&label) || cfg!(target_os = "macos") && NOT_ON_MAC.contains(&label))
}
/// Bagian Pengaturan ini tidak ada di sistem ini.
pub fn absent(section: &str) -> bool {
    !cfg!(test) && cfg!(target_os = "macos") && PARTS.contains(&section)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabelnya_lengkap_dan_kuncinya_memang_dipakai() {
        let source: HashMap<String, String> = serde_json::from_str(include_str!("../../aset/bahasa/en.json")).unwrap();
        for table in [include_str!("tabel/linux.json"), include_str!("tabel/macos.json")] {
            let own: Words = serde_json::from_str(table).unwrap();
            for (key, words) in &own {
                assert!(source.contains_key(key), "{key}");
                for code in ["id", "ms", "en", "ru", "es"] {
                    assert!(words.get(code).is_some_and(|w| !w.is_empty() && !w.contains("Windows")), "{code}: {key}");
                }
            }
        }
        for label in SKIPPED.iter().chain(&NOT_ON_MAC) {
            assert!(source.contains_key(*label), "{label}");
        }
    }
}
