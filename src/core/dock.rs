//! Letak ikon di Dock, susunan siap pakai, nama isinya, dan profil peramban.
use crate::settings::{DockItem, DockKind, DockPlace};

/// Jangkauan pembesaran di kiri dan kanan mouse, dalam lebar ikon.
const REACH: f64 = 2.6;
/// Bagian tengah sebuah grup yang menampung ikon yang digeser ke atasnya.
const HOLDING: f64 = 0.32;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Slot {
    pub left: f64,
    pub width: f64,
    pub scale: f64,
}
impl Slot {
    pub fn middle(&self) -> f64 {
        self.left + self.width / 2.0
    }
}

/// Yang menentukan besar dan rapatnya deretan ikon.
#[derive(Clone, Copy, Debug)]
pub struct Row<'a> {
    /// Lebar dasar tiap isi; pemisah lebih sempit daripada ikon.
    pub widths: &'a [f64],
    pub size: f64,
    pub gap: f64,
}

fn near(distance: f64) -> f64 {
    if distance >= REACH { 0.0 } else { (distance / REACH * std::f64::consts::FRAC_PI_2).cos().powi(2) }
}

impl Row<'_> {
    /// Titik di bawah mouse tidak pernah bergeser, jadi ikon yang dituju tidak lari.
    /// Dock yang menempel di kiri atau kanan melebar ke satu arah saja; di sana posisi mouse dihitung balik lebih dulu.
    /// `mouse` posisi mouse sebelum dibesarkan, `largest` skala terbesar, dan `strength` 0 sampai 1 untuk peralihan halus.
    pub fn slots(&self, mouse: f64, largest: f64, strength: f64, place: DockPlace, out: &mut Vec<Slot>) {
        let mouse = if place != DockPlace::Center && strength > 0.0 && largest > 1.0 { self.undo(mouse, largest, strength, place) } else { mouse };
        let (mut left, mut before, mut extra) = (0.0, 0.0, 0.0);
        out.clear();
        for w in self.widths {
            let scale = 1.0 + (largest - 1.0) * strength * near((left + w / 2.0 - mouse).abs() / self.size);
            let grown = w * (scale - 1.0);
            before += passed(mouse, left, *w, grown);
            out.push(Slot { left: left + extra, width: w * scale, scale });
            extra += grown;
            left += w + self.gap;
        }
        let shift = match place {
            DockPlace::Left => 0.0,
            DockPlace::Right => -extra,
            DockPlace::Center => -before,
        };
        out.iter_mut().for_each(|s| s.left += shift);
    }
    /// Mencari titik pada susunan dasar yang setelah dibesarkan jatuh tepat di bawah mouse.
    fn undo(&self, mouse: f64, largest: f64, strength: f64, place: DockPlace) -> f64 {
        let most = self.widths.len() as f64 * self.size * largest;
        let (mut low, mut high) = (mouse - most, mouse + most);
        for _ in 0..40 {
            let middle = (low + high) / 2.0;
            let (mut left, mut before, mut extra) = (0.0, 0.0, 0.0);
            for w in self.widths {
                let grown = w * (largest - 1.0) * strength * near((left + w / 2.0 - middle).abs() / self.size);
                before += passed(middle, left, *w, grown);
                extra += grown;
                left += w + self.gap;
            }
            if middle + if place == DockPlace::Left { before } else { before - extra } < mouse { low = middle } else { high = middle }
        }
        (low + high) / 2.0
    }
    pub fn total(&self) -> f64 {
        self.widths.iter().sum::<f64>() + self.gap * self.widths.len().saturating_sub(1) as f64
    }
    /// Tempat baru saat ikon digeser: jumlah isi yang titik tengahnya sudah dilewati.
    pub fn drop_index(&self, x: f64) -> usize {
        let mut left = 0.0;
        for (i, w) in self.widths.iter().enumerate() {
            if x < left + w / 2.0 {
                return i;
            }
            left += w + self.gap;
        }
        self.widths.len()
    }
    /// Tempat celah berikutnya, atau wadah yang ditunjuk, saat ikon digeser. Dihitung dari letak yang terlihat, termasuk
    /// celahnya di urutan `at`, supaya isi lain tidak lari dari mouse. `holds` apakah isi pada urutan itu bisa menampung ikon.
    pub fn drag(&self, at: usize, x: f64, holds: impl Fn(usize) -> bool) -> (usize, Option<usize>) {
        let (mut left, mut next) = (0.0, at);
        for (i, w) in self.widths.iter().enumerate() {
            let middle = left + w / 2.0;
            left += w + self.gap;
            if i == at {
                continue;
            }
            let item = if i < at { i } else { i - 1 };
            let inside = if holds(item) { w * HOLDING } else { 0.0 };
            if inside > 0.0 && (x - middle).abs() <= inside {
                return (at, Some(item));
            }
            if i < at && x < middle - inside {
                return (i, None);
            }
            if i > at && x > middle + inside {
                next = i;
            }
        }
        (next, None)
    }
}

/// Bagian pertambahan lebar yang sudah dilewati mouse.
fn passed(mouse: f64, left: f64, width: f64, grown: f64) -> f64 {
    if mouse >= left + width {
        grown
    } else if mouse > left {
        grown * (mouse - left) / width
    } else {
        0.0
    }
}

/// Isi di bawah mouse. Celah antar ikon dihitung milik ikon terdekat supaya tidak ada titik mati.
pub fn hit(slots: &[Slot], x: f64, gap: f64) -> Option<usize> {
    slots.iter().position(|s| x >= s.left - gap / 2.0 && x < s.left + s.width + gap / 2.0)
}

// ---------------------------------------------------------------- isi dan susunannya

pub fn name(kind: DockKind) -> &'static str {
    match kind {
        DockKind::Start => "Menu Mulai",
        DockKind::Search => "Cari",
        DockKind::Control => "Pusat Kontrol",
        DockKind::Notes => "Catatan",
        DockKind::Player => "Pemutar musik",
        DockKind::Downloads => "Unduhan",
        DockKind::Desktop => "Tampilkan desktop",
        DockKind::Trash => "Tempat Sampah",
        DockKind::Group => "Grup",
        DockKind::Separator => "Pemisah",
        DockKind::App => "Aplikasi",
    }
}
pub fn icon(kind: DockKind) -> &'static str {
    match kind {
        DockKind::Start => "\u{E80F}",
        DockKind::Search => "\u{E721}",
        DockKind::Control => "\u{E713}",
        DockKind::Notes => "\u{E70B}",
        DockKind::Player => "\u{E8D6}",
        DockKind::Downloads => "\u{E896}",
        DockKind::Desktop => "\u{E8FC}",
        DockKind::Trash => "\u{E74D}",
        DockKind::Group => "\u{F168}",
        DockKind::Separator => "\u{E76F}",
        DockKind::App => "\u{ECAA}",
    }
}

/// Susunan siap pakai; hanya mengubah ukuran dan perilaku, bukan aplikasi yang tersemat.
pub struct Preset {
    pub name: &'static str,
    pub size: i32,
    pub magnify: i32,
    pub spacing: i32,
    pub margin: i32,
    pub corner: i32,
    pub running: bool,
    pub labels: bool,
    pub extras: &'static [DockKind],
}

pub const PRESETS: [Preset; 3] = [
    Preset { name: "Ringkas", size: 36, magnify: 100, spacing: 4, margin: 6, corner: 14, running: true, labels: false, extras: &[DockKind::Start] },
    Preset { name: "Kerja", size: 44, magnify: 130, spacing: 6, margin: 8, corner: 18, running: true, labels: false, extras: &[DockKind::Start, DockKind::Search, DockKind::Downloads, DockKind::Desktop, DockKind::Trash] },
    Preset { name: "Media", size: 56, magnify: 160, spacing: 8, margin: 10, corner: 24, running: false, labels: false, extras: &[DockKind::Start, DockKind::Player, DockKind::Control, DockKind::Downloads] },
];

impl Preset {
    /// Isi khusus diganti sesuai susunan ini; aplikasi dan grup pengguna tetap di tempatnya.
    pub fn apply(&self, items: &[DockItem]) -> Vec<DockItem> {
        let front = |k: DockKind| matches!(k, DockKind::Start | DockKind::Search);
        let mut next: Vec<DockItem> = self.extras.iter().filter(|k| front(**k)).map(|k| DockItem::of(*k)).collect();
        next.extend(items.iter().filter(|i| matches!(i.kind, DockKind::App | DockKind::Group)).cloned());
        next.push(DockItem::of(DockKind::Separator));
        next.extend(self.extras.iter().filter(|k| !front(**k)).map(|k| DockItem::of(*k)));
        DockItem::clean(next)
    }
}

// ---------------------------------------------------------------- profil peramban

/// Profil Chrome, Edge, dan peramban lain berbasis Chromium, serta Firefox dan turunannya.
#[derive(Clone, PartialEq, Debug)]
pub struct Profile {
    pub name: String,
    /// Perintah untuk membuka peramban dengan profil ini.
    pub argument: String,
}

/// Program peramban, variabel folder datanya, dan berkas daftar profilnya.
#[cfg(target_os = "linux")]
pub const BROWSERS: [(&str, &str, &str); 8] = [
    ("chrome", "HOME", ".config/google-chrome/Local State"),
    ("msedge", "HOME", ".config/microsoft-edge/Local State"),
    ("brave", "HOME", ".config/BraveSoftware/Brave-Browser/Local State"),
    ("vivaldi-bin", "HOME", ".config/vivaldi/Local State"),
    ("chromium", "HOME", ".config/chromium/Local State"),
    ("firefox", "HOME", ".mozilla/firefox/profiles.ini"),
    ("zen", "HOME", ".zen/profiles.ini"),
    ("librewolf", "HOME", ".librewolf/profiles.ini"),
];
#[cfg(not(target_os = "linux"))]
pub const BROWSERS: [(&str, &str, &str); 8] = [
    ("chrome.exe", "LOCALAPPDATA", r"Google\Chrome\User Data\Local State"),
    ("msedge.exe", "LOCALAPPDATA", r"Microsoft\Edge\User Data\Local State"),
    ("brave.exe", "LOCALAPPDATA", r"BraveSoftware\Brave-Browser\User Data\Local State"),
    ("vivaldi.exe", "LOCALAPPDATA", r"Vivaldi\User Data\Local State"),
    ("chromium.exe", "LOCALAPPDATA", r"Chromium\User Data\Local State"),
    ("firefox.exe", "APPDATA", r"Mozilla\Firefox\profiles.ini"),
    ("zen.exe", "APPDATA", r"zen\profiles.ini"),
    ("librewolf.exe", "APPDATA", r"librewolf\profiles.ini"),
];
/// Firefox selalu membuat profil lama yang kosong di samping profil yang dipakai.
const LEFTOVER: &str = "default";

pub fn profiles(text: &str) -> Vec<Profile> {
    let mut all = if text.trim_start().starts_with('{') { chromium(text) } else { firefox(text) };
    all.retain(|p| !p.name.contains('"')); // tidak bisa ditulis dengan aman di baris perintah
    all.sort_by_key(|p| p.name.to_lowercase());
    all
}
fn chromium(json: &str) -> Vec<Profile> {
    let data: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    let Some(all) = data["profile"]["info_cache"].as_object() else { return vec![] };
    let one = |(id, p): (&String, &serde_json::Value)| {
        let name = p.as_object()?.get("name").and_then(|n| n.as_str()).filter(|n| !n.is_empty()).unwrap_or(id);
        Some(Profile { name: name.into(), argument: format!("--profile-directory=\"{id}\"") })
    };
    all.iter().filter_map(one).collect()
}
/// Bagian [Profile0], [Profile1], dan seterusnya; bagian lain seperti [Install…] bukan profil.
fn firefox(ini: &str) -> Vec<Profile> {
    let (mut all, mut inside) = (vec![], false);
    for line in ini.lines().map(str::trim) {
        let low = line.to_lowercase();
        if line.starts_with('[') {
            inside = low.starts_with("[profile");
        } else if inside && low.starts_with("name=") && line.len() > 5 {
            all.push(Profile { name: line[5..].into(), argument: format!("-P \"{}\"", &line[5..]) });
        }
    }
    if all.len() > 1 && all.iter().any(|p| p.name.starts_with(&format!("{LEFTOVER}-"))) {
        all.retain(|p| p.name != LEFTOVER);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEN: [f64; 10] = [40.0; 10];
    const ROW: Row = Row { widths: &TEN, size: 40.0, gap: 6.0 };

    fn slots(mouse: f64, largest: f64, strength: f64, place: DockPlace) -> Vec<Slot> {
        let mut out = vec![];
        ROW.slots(mouse, largest, strength, place, &mut out);
        out
    }
    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn tanpa_pembesaran_ikon_berjajar_dengan_jarak_tetap() {
        let s = slots(100.0, 1.0, 1.0, DockPlace::Center);
        assert_eq!(s.iter().map(|s| s.left as i32).collect::<Vec<_>>(), [0, 46, 92, 138, 184, 230, 276, 322, 368, 414]);
        assert!(s.iter().all(|s| s.scale == 1.0));
    }

    #[test]
    fn titik_di_bawah_mouse_tidak_bergeser() {
        for mouse in [20.0, 42.0, 150.0, 230.5, 400.0, 453.0] {
            let (plain, large) = (slots(mouse, 1.0, 1.0, DockPlace::Center), slots(mouse, 1.8, 1.0, DockPlace::Center));
            let under = hit(&plain, mouse, 6.0).unwrap();
            let share = ((mouse - plain[under].left) / 40.0).clamp(0.0, 1.0);
            let after = large[under].left + share * large[under].width + (mouse - plain[under].left - share * 40.0);
            assert!(close(mouse, after), "{mouse}: {after}");
            assert_eq!(hit(&large, mouse, 6.0), Some(under));
        }
    }

    #[test]
    fn dock_di_tepi_melebar_ke_satu_arah_dan_ikon_di_bawah_mouse_tetap_yang_terbesar() {
        for place in [DockPlace::Left, DockPlace::Right] {
            for x in [25.0, 130.0, 300.0, 420.0] {
                let s = slots(x, 1.8, 1.0, place);
                assert!(if place == DockPlace::Left { close(s[0].left, 0.0) } else { close(s[9].left + s[9].width, 454.0) });
                let most = s.iter().map(|s| s.scale).fold(0.0, f64::max);
                assert!(most - s[hit(&s, x, 6.0).unwrap()].scale < 0.02);
            }
        }
    }

    #[test]
    fn ikon_terdekat_paling_besar_dan_tidak_ada_yang_bertumpuk() {
        let s = slots(46.0 * 4.0 + 20.0, 1.6, 1.0, DockPlace::Center);
        assert!(close(s[4].scale, 1.6) && s[0].scale == 1.0 && s.iter().enumerate().all(|(i, s)| i == 4 || s.scale < 1.6));
        assert!(s.windows(2).all(|p| close(p[1].left - p[0].left - p[0].width, 6.0)));
    }

    #[test]
    fn peralihan_masuk_dan_keluar_mulus_dari_nol() {
        assert_eq!(slots(200.0, 1.0, 1.0, DockPlace::Center), slots(200.0, 1.6, 0.0, DockPlace::Center));
        assert!(close(slots(204.0, 1.6, 0.5, DockPlace::Center).iter().map(|s| s.scale).fold(0.0, f64::max), 1.3));
    }

    #[test]
    fn celah_milik_ikon_terdekat_dan_di_luar_tidak_mengenai_apa_pun() {
        let s = slots(0.0, 1.0, 1.0, DockPlace::Center);
        assert_eq!([42.0, 44.0, 455.0, 460.0, -10.0].map(|x| hit(&s, x, 6.0)), [Some(0), Some(1), Some(9), None, None]);
        assert_eq!([10.0, 30.0, 900.0].map(|x| ROW.drop_index(x)), [0, 1, 10]);
    }

    // Lima isi selebar 40 dengan jarak 10; celahnya di urutan ke-1, dan isi terakhir adalah grup.
    const OPEN: Row = Row { widths: &[40.0; 5], size: 40.0, gap: 10.0 };
    fn group(i: usize) -> bool {
        i == 3
    }

    #[test]
    fn celah_mengikuti_letak_yang_terlihat() {
        for (x, gap, into) in [
            (70.0, 1, None),     // tepat di celahnya sendiri
            (25.0, 1, None),     // belum melewati tengah tetangga kiri
            (15.0, 0, None),
            (118.0, 1, None),    // belum melewati tengah tetangga kanan
            (122.0, 2, None),
            (172.0, 3, None),
            (205.0, 3, None),    // tepi kiri grup: masih di depannya
            (220.0, 1, Some(3)), // tengah grup: masuk grup dan celahnya tidak pindah
            (239.0, 4, None),    // tepi kanan grup: di belakangnya
        ] {
            assert_eq!(OPEN.drag(1, x, group), (gap, into), "{x}");
        }
    }

    #[test]
    fn celah_tidak_bolak_balik_saat_mouse_diam() {
        for x in (0..500).map(|i| i as f64 / 2.0) {
            let first = OPEN.drag(1, x, group);
            // Semua isi sama lebar, jadi susunannya tidak berubah saat celahnya pindah.
            assert_eq!(first, OPEN.drag(first.0, x, group), "{x}");
        }
    }

    #[test]
    fn susunan_siap_pakai_tidak_membuang_aplikasi_pengguna() {
        let group = DockItem { name: "G".into(), items: vec![DockItem::app("B", "b.exe")], ..DockItem::of(DockKind::Group) };
        let mine = [DockItem::of(DockKind::Start), DockItem::app("A", "a.exe"), group, DockItem::of(DockKind::Separator), DockItem::of(DockKind::Trash)];
        for p in PRESETS {
            let next = p.apply(&mine);
            assert_eq!(next.iter().filter(|i| matches!(i.kind, DockKind::App | DockKind::Group)).map(|i| i.name.as_str()).collect::<Vec<_>>(), ["A", "G"]);
            let mut extras: Vec<_> = next.iter().filter(|i| DockItem::single(i.kind)).map(|i| i.kind as i32).collect();
            let mut wanted: Vec<_> = p.extras.iter().map(|k| *k as i32).collect();
            extras.sort_unstable();
            wanted.sort_unstable();
            assert_eq!((extras, &next), (wanted, &p.apply(&next)));
        }
    }

    #[test]
    fn isi_rusak_dan_pemisah_berlebih_dibuang() {
        let sep = || DockItem::of(DockKind::Separator);
        let inside = vec![DockItem::app("B", "b.exe"), DockItem::of(DockKind::Trash), DockItem::app("", "")];
        let items = vec![sep(), DockItem::app("Tanpa tujuan", ""), DockItem::of(DockKind::Start), DockItem::of(DockKind::Start), DockItem::app("A", "a.exe"), sep(), sep(), DockItem { name: "G".into(), items: inside, ..DockItem::of(DockKind::Group) }, sep()];
        let clean = DockItem::clean(items);
        assert_eq!(clean.iter().map(|i| i.kind).collect::<Vec<_>>(), [DockKind::Start, DockKind::App, DockKind::Separator, DockKind::Group]);
        assert!(clean[3].items.len() == 1 && clean[3].items[0].target == "b.exe");
        assert_eq!(DockItem::clean(clean.clone()), clean);
    }

    #[test]
    fn profil_peramban_dibaca_dari_berkasnya() {
        let found = profiles(r#"{"profile":{"info_cache":{"Profile 2":{"name":"Kerja"},"Default":{"name":"Budi"},"Profile 3":{}}}}"#);
        assert_eq!(found.iter().map(|p| (p.name.as_str(), p.argument.split('"').nth(1).unwrap())).collect::<Vec<_>>(), [("Budi", "Default"), ("Kerja", "Profile 2"), ("Profile 3", "Profile 3")]);
        assert_eq!(found[1].argument, "--profile-directory=\"Profile 2\"");
        assert!(profiles("rusak").is_empty() && profiles("{}").is_empty() && profiles("{rusak").is_empty());
    }

    #[test]
    fn profil_firefox_dibaca_tanpa_profil_kosong_bawaannya() {
        let install = "[Install308046B0AF4A39CB]\r\nDefault=Profiles/x.default-release\r\nLocked=1\r\n\r\n";
        let found = profiles(&(install.to_owned() + "[Profile1]\r\nName=default\r\nIsRelative=1\r\n\r\n[Profile0]\r\nName=default-release\r\n\r\n[Profile2]\r\nName=Kerja kantor\r\n\r\n[General]\r\nName=bukan profil\r\n"));
        assert_eq!(found.iter().map(|p| (p.name.as_str(), p.argument.as_str())).collect::<Vec<_>>(), [("default-release", "-P \"default-release\""), ("Kerja kantor", "-P \"Kerja kantor\"")]);
        assert_eq!(profiles("[Profile0]\nName=default\n")[0].name, "default");
        assert!(profiles("[Profile0]\nName=ada \" kutip\n").is_empty());
    }
}
