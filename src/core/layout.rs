//! Setelan untuk dibagikan: satu baris kode untuk obrolan, atau berkas untuk komputer lain. Data pribadi tidak pernah ikut.
//! Keduanya sama dengan versi C#, jadi kode dan berkasnya bisa saling dipakai.
//!
//! Kode datang dari orang lain, jadi tidak pernah dipercaya untuk menunjuk program, perintah, atau berkas: aplikasi hanya dikenali
//! lewat daftar aplikasi di komputer penerima, dan namanya diambil dari daftar itu juga.
use super::{brotli, sha256::sha256};
use crate::settings::{DockItem, DockKind, Settings, Shortcut, StartLogo, Widget};
use serde_json::{Map, Value, json};
use std::collections::HashSet;

const NAME: &str = "KCGNOTCH";
/// Dari sebelum aplikasinya berganti nama; kodenya tetap bisa ditempel.
const OLD_NAME: &str = "HANZDECK";
const VERSION: &str = "1";
const LONGEST_TEXT: usize = 200_000;
const LONGEST_BODY: usize = 1_000_000;
const CHECK: usize = 4;
/// Awalan alamat aplikasi di Menu Mulai.
const APPS: &str = super::docking::FOLDER;
/// Pengganti folder pengguna, supaya nama akunnya tidak ikut tersimpan.
const HOME: &str = "%USERPROFILE%";

/// Tidak pernah dibagikan; nilai milik penerimanya yang dipertahankan.
#[rustfmt::skip]
const PERSONAL: [&str; 27] = [
    "Place", "PlaceAuto", "WeatherPlace", "Calendars", "CustomTimes", "MusicWebUrl", "ChatProvider", "ChatModels", "ChatInstructions", "MutedApps", "WindowsNotifications", "BackupOn", "BackupFolder",
    "CaptureFolder", "PrayerSoundFile", "WallpaperImage", "WallpaperOn", "DockIconFolder", "StartImage", "PrompterTitle", "PrompterHint", "NotchMonitor", "LastPage", "Language", "HideOnFullscreen", "FanInvited", "UpdateCheck",
];
/// Di kode obrolan juga tetap milik penerima: pilihan soal privasi, letak di layarnya, wallpaper, dan catatan dalam.
#[rustfmt::skip]
const OWN: [&str; 19] = [
    "LyricsOnline", "ClipboardEnabled", "ClipboardImages", "NotificationPreview", "QuietMode", "FloatingLyricsX", "FloatingLyricsY",
    "WallpaperKind", "WallpaperPalette", "WallpaperSeed", "WallpaperGrain", "WallpaperRotation", "WallpaperAllScreens", "WallpaperTile", "WallpaperWhole",
    "KnownPages", "KnownModules", "DockSeeded", "StartSeeded",
];

fn shared(name: &str) -> bool {
    !PERSONAL.contains(&name) && !OWN.contains(&name)
}
fn object(s: &Settings) -> Option<Map<String, Value>> {
    match serde_json::to_value(s) {
        Ok(Value::Object(m)) => Some(m),
        _ => None,
    }
}

// ---------------------------------------------------------------- mengisi setelan

/// Yang kosong di berkas orang lain dianggap tidak ditulis.
fn tidy(v: &mut Value) {
    match v {
        Value::Array(all) => {
            all.retain(|x| !x.is_null());
            all.iter_mut().for_each(tidy);
        }
        Value::Object(m) => {
            m.retain(|_, x| !x.is_null());
            m.values_mut().for_each(tidy);
        }
        _ => {}
    }
}
/// Pintasan tanpa nama atau tujuan tetap terbaca, lalu dibuang sendiri. Satu yang rusak tidak membuang seluruh daftarnya.
fn complete(name: &str, v: &mut Value) {
    let Value::Array(all) = v else { return };
    for m in all.iter_mut().filter_map(Value::as_object_mut) {
        match name {
            "Shortcuts" | "Items" => {
                for k in ["Name", "Target"] {
                    m.entry(k).or_insert("".into());
                }
            }
            "Widgets" => {
                for (k, v) in [("Id", json!("")), ("Kind", json!("Overview")), ("Size", json!("Small")), ("X", json!(0)), ("Y", json!(0))] {
                    m.entry(k).or_insert(v);
                }
                if let Some(items) = m.get_mut("Items") {
                    complete("Items", items);
                }
            }
            _ => {}
        }
    }
}
/// Mengisi `base` dengan isi `body` satu per satu. Nilai yang tidak dikenal, misalnya dari versi lain, dilewati tanpa membuang yang lainnya.
fn fill(base: &Settings, body: &Map<String, Value>, wanted: fn(&str) -> bool) -> Option<Settings> {
    let (mut made, other) = (object(base)?, base.other.clone());
    other.keys().for_each(|k| drop(made.remove(k)));
    let given: Vec<(&String, Value)> = body
        .iter()
        .filter(|(k, v)| wanted(k) && made.contains_key(*k) && !v.is_null())
        .map(|(k, v)| {
            let mut v = v.clone();
            tidy(&mut v);
            complete(k, &mut v);
            (k, v)
        })
        .collect();
    let read = |m: Map<String, Value>| serde_json::from_value::<Settings>(Value::Object(m)).ok();
    let mut whole = made.clone();
    whole.extend(given.iter().map(|(k, v)| ((*k).clone(), v.clone())));
    let mut s = match read(whole) {
        Some(s) => s,
        None => {
            for (k, v) in given {
                if let Some(before) = made.insert(k.clone(), v)
                    && read(made.clone()).is_none()
                {
                    made.insert(k.clone(), before);
                }
            }
            read(made)?
        }
    };
    s.other = other;
    Some(s)
}

// ---------------------------------------------------------------- kode

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Problem {
    Missing,
    Broken,
    Newer,
}

/// Setelan sebagai satu baris teks untuk dikirim lewat obrolan. Hanya yang berbeda dari bawaan yang ditulis, supaya pendek.
pub fn write_code(s: &Settings) -> Option<String> {
    let clean = Settings {
        dock_items: portable(&s.dock_items),
        start_pins: portable(&s.start_pins),
        shortcuts: portable_shortcuts(&s.shortcuts),
        widgets: s.widgets.iter().map(|w| bare(w, portable_shortcuts(&w.items))).collect(),
        other: Map::new(),
        ..s.clone()
    };
    let (mut body, usual) = (object(&clean)?, object(&Settings::default().normalize())?);
    body.retain(|k, v| shared(k) && usual.get(k) != Some(v));
    let data = brotli::pack(Value::Object(body).to_string().as_bytes());
    Some(format!("{NAME}{VERSION}#{}#", encode(&[&sha256(&data)[..CHECK], &data].concat())))
}

/// Membaca kode di dalam `text`, yang boleh seluruh pesannya. `name` memberi nama aplikasi di komputer ini menurut alamat shell-nya.
pub fn read_code(text: &str, current: &Settings, name: &dyn Fn(&str) -> Option<String>) -> Result<Settings, Problem> {
    let (version, rest) = find(text).ok_or(Problem::Missing)?;
    if version != VERSION {
        return Err(Problem::Newer);
    }
    let body = unpack(rest).ok_or(Problem::Broken)?;
    // Yang tidak tertulis di kode berarti bawaan, bukan pilihan penerima sebelumnya.
    let (mut base, mine) = (object(&Settings::default()).ok_or(Problem::Broken)?, object(current).ok_or(Problem::Broken)?);
    base.extend(mine.into_iter().filter(|(k, _)| !shared(k)));
    let base = Settings { other: current.other.clone(), ..serde_json::from_value(Value::Object(base)).map_err(|_| Problem::Broken)? };
    let mut made = fill(&base, &body, shared).ok_or(Problem::Broken)?;

    made.dock_items = join(local(&made.dock_items, name), &current.dock_items);
    made.start_pins = join(local(&made.start_pins, name), &current.start_pins);
    made.shortcuts = local_shortcuts(&made.shortcuts, name);
    let own: Vec<Shortcut> = current.shortcuts.iter().filter(|m| made.shortcuts.iter().all(|s| !same(&s.target, &m.target))).cloned().collect();
    made.shortcuts.extend(own);
    // Pengirim tanpa widget tidak menghapus widget penerima.
    made.widgets = if made.widgets.is_empty() { current.widgets.clone() } else { made.widgets.iter().map(|w| bare(w, local_shortcuts(&w.items, name))).collect() };
    if made.start_logo == StartLogo::Image && made.start_image.is_empty() {
        made.start_logo = StartLogo::Lekuk;
    }
    made.dock_seeded = true;
    made.start_seeded |= !made.start_pins.is_empty();
    Ok(made.normalize())
}

/// Versi kodenya, dan teks sesudah tandanya.
fn find(text: &str) -> Option<(&str, &str)> {
    let upper = text.to_ascii_uppercase();
    let after = [NAME, OLD_NAME].into_iter().flat_map(|name| upper.match_indices(name).map(move |(at, _)| at + name.len()));
    let codes = after.filter_map(|at| {
        let rest = &text[at..];
        let n = rest.bytes().take_while(u8::is_ascii_digit).count();
        ((1..=4).contains(&n) && rest[n..].starts_with('#')).then(|| (at, &rest[..n], &rest[n + 1..]))
    });
    codes.min_by_key(|c| c.0).map(|c| (c.1, c.2))
}
/// Tanda yang tidak terlihat, misalnya penanda arah baca.
fn hidden(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{600}'..='\u{605}' | '\u{61c}' | '\u{6dd}' | '\u{70f}' | '\u{890}' | '\u{891}' | '\u{8e2}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}')
}
fn unpack(text: &str) -> Option<Map<String, Value>> {
    // Tanpa penutupnya berarti terpotong saat disalin.
    let (code, _) = text.split_once('#')?;
    // Aplikasi obrolan dan email bisa menyisipkan baris baru atau tanda yang tidak terlihat.
    let letters: String = code.chars().filter(|c| !c.is_whitespace() && !hidden(*c)).take(LONGEST_TEXT + 1).collect();
    let bytes = decode(&letters).filter(|b| letters.len() <= LONGEST_TEXT && b.len() > CHECK)?;
    let (check, data) = bytes.split_at(CHECK);
    if sha256(data)[..CHECK] != *check {
        return None;
    }
    match serde_json::from_slice(&brotli::unpack(data, LONGEST_BODY)?).ok()? {
        Value::Object(m) => Some(m),
        _ => None,
    }
}

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
/// Base64 tanpa tanda sama dengan di ujungnya.
fn encode(data: &[u8]) -> String {
    data.chunks(3)
        .flat_map(|c| {
            let v = c.iter().fold(0u32, |v, b| v << 8 | *b as u32) << (8 * (3 - c.len()));
            (0..=c.len()).map(move |i| LETTERS[(v >> (18 - 6 * i) & 63) as usize] as char)
        })
        .collect()
}
fn decode(text: &str) -> Option<Vec<u8>> {
    let whole = text.len().next_multiple_of(4);
    let text = text.trim_end_matches('=');
    if whole - text.len() > 2 {
        return None;
    }
    let all = text.bytes().map(|c| LETTERS.iter().position(|l| *l == c).map(|i| i as u32)).collect::<Option<Vec<_>>>()?;
    Some(
        all.chunks(4)
            .flat_map(|c| {
                let v = c.iter().fold(0, |v, b| v << 6 | b) << (6 * (4 - c.len()));
                (0..c.len() - 1).map(move |i| (v >> (16 - 8 * i)) as u8)
            })
            .collect(),
    )
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}
fn is_app(target: &str) -> bool {
    target.get(..APPS.len()).is_some_and(|t| t.eq_ignore_ascii_case(APPS))
}
/// Pintasan bawaan aman dipakai di komputer mana pun.
fn usual(target: &str) -> Option<Shortcut> {
    Settings::default().shortcuts.into_iter().find(|u| same(&u.target, target))
}
/// Catatan, folder, kota, dan monitor hanya berarti di komputer pemiliknya.
fn bare(w: &Widget, items: Vec<Shortcut>) -> Widget {
    Widget { note: 0, folder: String::new(), monitor: String::new(), cities: vec![], items, ..w.clone() }
}
fn portable(items: &[DockItem]) -> Vec<DockItem> {
    let keep = |i: &&DockItem| i.kind != DockKind::App || is_app(&i.target) && i.arguments.is_empty();
    let strip = |i: &DockItem| match i.kind {
        DockKind::App => DockItem::app("", &i.target),
        DockKind::Group => DockItem { name: i.name.clone(), items: portable(&i.items), ..DockItem::of(DockKind::Group) },
        k => DockItem::of(k),
    };
    items.iter().filter(keep).map(strip).collect()
}
fn portable_shortcuts(items: &[Shortcut]) -> Vec<Shortcut> {
    items.iter().filter_map(|i| if is_app(&i.target) { Some(Shortcut { name: String::new(), target: i.target.clone(), glyph: None }) } else { usual(&i.target) }).collect()
}
fn local(items: &[DockItem], name: &dyn Fn(&str) -> Option<String>) -> Vec<DockItem> {
    let known = |i: &DockItem| match i.kind {
        DockKind::App => name(&i.target).map(|n| DockItem::app(&n, &i.target)),
        DockKind::Group => {
            let items: Vec<DockItem> = local(&i.items, name).into_iter().filter(|x| x.kind == DockKind::App).collect();
            (!items.is_empty()).then(|| DockItem { name: i.name.clone(), items, ..DockItem::of(DockKind::Group) })
        }
        k => Some(DockItem::of(k)),
    };
    items.iter().filter_map(known).collect()
}
fn local_shortcuts(items: &[Shortcut], name: &dyn Fn(&str) -> Option<String>) -> Vec<Shortcut> {
    items.iter().filter_map(|i| usual(&i.target).or_else(|| Some(Shortcut { name: name(&i.target)?, target: i.target.clone(), glyph: None }))).collect()
}
/// Susunan dari kode lebih dulu; aplikasi penerima yang belum ada di sana menyusul setelah aplikasi terakhir.
fn join(shared: Vec<DockItem>, mine: &[DockItem]) -> Vec<DockItem> {
    let known: HashSet<String> = shared.iter().flat_map(|i| i.items.iter().chain([i])).filter(|i| i.kind == DockKind::App).map(|i| i.target.to_lowercase()).collect();
    let new = |i: &DockItem| !known.contains(&i.target.to_lowercase());
    let rest = mine.iter().filter(|i| match i.kind {
        DockKind::App => !i.arguments.is_empty() || new(i),
        DockKind::Group => i.items.iter().any(new),
        _ => false,
    });
    let last = shared.iter().rposition(|i| matches!(i.kind, DockKind::App | DockKind::Group | DockKind::Start | DockKind::Search)).map_or(0, |i| i + 1);
    let mut out = shared;
    let tail = out.split_off(last);
    out.extend(rest.cloned());
    out.extend(tail);
    out
}

// ---------------------------------------------------------------- berkas

/// Tata letak untuk berkas. `profile` folder pengguna.
pub fn write_file(s: &Settings, profile: &str) -> Option<String> {
    let mut body = object(&Settings { other: Map::new(), ..s.clone() })?;
    body.retain(|k, _| !PERSONAL.contains(&k.as_str()));
    // Isi widget seperti catatan dan folder foto hanya ada di komputer ini.
    for w in body.get_mut("Widgets").and_then(Value::as_array_mut).into_iter().flatten().filter_map(Value::as_object_mut) {
        ["Note", "Folder", "Monitor"].iter().for_each(|k| drop(w.remove(*k)));
    }
    let mut body = Value::Object(body);
    texts(&mut body, &|t| inside(t, profile).map(|rest| format!("{HOME}{rest}")));
    serde_json::to_string_pretty(&json!({ "lekuk": 1, "pengaturan": body })).ok()
}
/// Memakai tata letak dari berkas; None bila bukan buatan KCG Notch. Pintasan ke berkas yang tidak ada di komputer ini dibuang.
pub fn read_file(text: &str, current: &Settings, profile: &str, exists: &dyn Fn(&str) -> bool) -> Option<Settings> {
    let mut root: Value = serde_json::from_str(text).ok()?;
    // Bentuk kedua dari HanzDeck Rust sebelum 0.3.
    let mut body = if root.get("lekuk").is_some_and(|m| !m.is_object() && !m.is_array() && !m.is_null()) { root.get_mut("pengaturan")?.take() } else { root.get("HanzDeck").and(root.get("Settings"))?.clone() };
    texts(&mut body, &|t| inside(t, HOME).map(|rest| format!("{profile}{rest}")));
    let mut next = fill(current, body.as_object()?, |k| !PERSONAL.contains(&k))?;
    let present = |t: &str| !super::shelf::is_full(t) || exists(t);
    next.shortcuts.retain(|s| present(&s.target));
    let usable = |items: &mut Vec<DockItem>| {
        items.retain(|i| present(&i.target));
        for i in items {
            i.items.retain(|x| present(&x.target));
            if !present(&i.icon) {
                i.icon.clear();
            }
        }
    };
    usable(&mut next.dock_items);
    usable(&mut next.start_pins);
    next.widgets.iter_mut().for_each(|w| w.items.retain(|i| present(&i.target)));
    (next.dock_seeded, next.start_seeded) = (true, true);
    Some(next.normalize())
}
/// Sisa alamat sesudah folder ini, diawali garis miringnya.
fn inside<'a>(text: &'a str, folder: &str) -> Option<&'a str> {
    let (head, rest) = text.split_at_checked(folder.len())?;
    (rest.starts_with(['\\', '/']) && head.to_lowercase() == folder.to_lowercase()).then_some(rest)
}
fn texts(v: &mut Value, change: &dyn Fn(&str) -> Option<String>) {
    match v {
        Value::String(t) => {
            if let Some(next) = change(t) {
                *t = next;
            }
        }
        Value::Array(all) => all.iter_mut().for_each(|x| texts(x, change)),
        Value::Object(m) => m.values_mut().for_each(|x| texts(x, change)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Page,
        settings::{NotchTheme, Place, WidgetKind, WidgetSize},
    };
    #[cfg(not(target_os = "macos"))]
    use crate::settings::{IdleSlot, NotchTrigger, StatusRing};

    /// Dibuat HanzDeck versi C# 1.6.0 dari setelan `sample()`, dari susunan "Mirip macOS", dan dari setelan yang hampir semuanya diubah.
    const FROM_CSHARP: [&str; 3] = [
        "HANZDECK1#zN53cxsnBACM0xXzooR1DyJYV+rzlWig9oQnWoelq+/RTWBvjIWvZ+0pknheWoAhh1pm6dQlHMzH7DDDAa71IqAvBfWgj0EgWsgmq1UCpggrovSI2OHCor4IQz5g9QX8Z2iJ5949uR0vRLeh+0AVTw3rL52oee+TBdb3SrZS5YsGYPhWuw0NCNGyD4IVRHlEeZMGa2xezBGLBlkgHg3SPKoOCFI6eoK/DqJBqodFLBD9lXxYbaKGCxcskEL5qLq9A9CGT8pE+saDI8midDtJegSp3yKe6HorclHQlPyLkEr7l/OxonA6KXelE5s3Ea7pGOt1J6hPeX74sa2JO9YvJ7nKwYwAp0lrbL+nXI6eHD7v7Bca656+21J3Z8BIP8mFEC9Fzr/GF7laPkhWENyLp6NBinKhCPcH#",
        "HANZDECK1#2Y0LHhvAAgCM1GLNGe4MpQUB1pX68snNDWp4EMWiM3UT5EFlLfrdGtQlHvAy6zxATTDAILbZUAhB0JKDVep0xPNlYTdfouN0mx945nggMglRVbvJ+KLCZNLC9gtQVZFjrkAQrEHgrSHSEdxEhMNIVGlmhYYYEWag6/9Cu+CfTqKuviY94q7JpaSu+0F79DsYGd+2/WpsPQ/Pr96Olx1zuuytdv7VXMbXlQ3T+wiiCWfayozJc8NMw2zkxayZmlYRvgYFcJ7T8fKwXrypmopAML64JZogeaShrid5Bw5W+QM#",
        "HANZDECK1#9QQGwRuTFyCcBXYz9UqxWbjE5WOUA0MEzS1lrwv//nSmPiwirBnKLLLNqoWh1Yh2orZ/v8CZJd46LF19zbalTv7jxsMGi6BQ9AyUbDfp97/2E89eafVr+x3rhAgzd95XTCzpLiLSvGnkEM1jJrfdRqiUiNlwdi5ICZ5y4aeFi3BTFUg01QjaEH+3ELejt9CT0fR886sM5khPiwS1staHdqsxW99eNAyAUpA5InmzB8A2FUZCSpYs0FaJxFJ45Vao6043BaJMshUwskKAihNQpEoQvpVIVmuAIaQrEcmnGkQcqhS5yUJa1Qh+UvBr54m+OWHZNZ7KEqBXagmFEQdOgw1Bi1InqaxBUATBK4BH8Yxk+YLhkcJFG8mfqSMLbxWKar5wKVm6QB+AUwPIWWzQ+kYIeTctlj4/fy998vYfAfn02tvqx/q7WfhW3+aTu7a+RfbMd5jBX435zw0SXNO5o3BB9/EX27vRc91ZHTXYFUd1lxqbB8nPwnriSpWchS2QrMaDQ9LSQkcArCqkd6HwSiCxzyMQKMRCfa0Ww7k8CcmRQLjiQE66kxNJBcqI4n2ZIWJ32hRAEoAI/6ai+Tu0gYd1BziX7tQXYdV/pP+BrZLMcx0HR3/L4+YnBIILkUfE9LeNh2XTLieS02aADVP6nVFghHdAb3CQb7JttZTSe1qO7f+j8PwbWW/ILRd5c3JwWREObpYlmQKDNuWGRTNlLDOfw35hv2NXEeqCS/UOTn1EUTV9Up2UXXsmG3J6NhKTs4pjaamgXp2CyllMkrOeGqdOhCgZULto6NISIlwKVigT9SMBOuBc2D//1YzNJJ+uyc6jDr0X26HDXBMJE8+657j0BIzg7I/hSs6TtyFWSOyZ5JdnkhWcRceKJWpfPGfV2ZfgGGbfMngPiqHpJz2nXK7sGn1p62xmwqIcetihcOp/7YGirbBJJWdu/FBD/Vx40JrssHMiyM9cHnwLbossPMjIPaTBwyOBF0VYKnZW2L0uCOCioA4EzkEwnsjf07Pi536vqCRopRjFqU9ncItLu7be7u5p1zkgJllbnTybT6YNj1/kq2uCdIXyys24TnmiKUZjRIpiPn/iiIyuhopPu5MEGcG3xsw1c44aYKuTccu+pWbucFLcfP/nOsZLgW0vdLKFAnXpoOmKAw0lHbcfVLAxPvXi0YWn1CsEa3cvDtELtGtpm8BaH0lwQupkox4wTTEXUymq55G5iPFd9RcylcNIViYNeMAOA475b235dvHKUk7Oqj3ezahkTUFEfu1NfMzNuflB7ltNbXdpKuKoR9owOfne2IxPeDLxs7ef0DrWbfpJTONN19wZR/Whm3Lifu4LDU9YoVA15onh8d2bgUfkik8dpmHvp7s3h2GN9xNdcXfw/GxO/+jO/YxzGvVC0RXv3B/zXutmaMg1aly7+0ka0hmw278sV3KB1dnUL7YGejWPVu4maLoD9nsTHFQC51PU2rHhhKau0OiSKqjtqTNnJXglCFHmBucK0Cu2hNOm8Fw2f819qdG0RUZwSgY8gT5DtVXOYQTWbFLiyvg5tTo3whAJvojmbU5cEmxxozOZdLP3qu25myzSyl+C2hjlBV9owQw4RlS0z6vCEhVNykFKKJ0ycVhkLqLbAPcbshtYywrKDw#",
    ];

    fn app(name: &str, target: &str) -> DockItem {
        DockItem::app(name, &format!("{APPS}{target}"))
    }
    fn place(name: &str) -> Option<Place> {
        Some(Place { name: name.into(), lat: -6.9, lon: 107.6, zone: "Asia/Jakarta".into(), elevation: 0.0, region: String::new() })
    }
    fn widget(id: &str, kind: WidgetKind, size: WidgetSize, note: u64) -> Widget {
        Widget { id: id.into(), kind, size, x: 10.0, y: 20.0, monitor: r"\\.\DISPLAY2".into(), color: String::new(), note, folder: r"D:\Foto pribadi".into(), cities: vec![], items: vec![] }
    }
    fn link(name: &str, target: &str) -> Shortcut {
        Shortcut { name: name.into(), target: target.into(), glyph: None }
    }
    /// Setelan yang sama dengan contoh di tes versi C#.
    fn sample() -> Settings {
        Settings {
            accent: "#0A84FF".into(),
            dock_on: true,
            dock_size: 60,
            dock_seeded: true,
            bar_on: true,
            pages: vec![Page::Home, Page::Timer],
            place: place("Bandung"),
            chat_instructions: "rahasia saya".into(),
            capture_folder: r"D:\Foto pribadi".into(),
            lyrics_online: false,
            dock_items: vec![
                DockItem::of(DockKind::Start),
                app("Chrome", "Chrome"),
                app("Tak ada", "TidakTerpasang"),
                DockItem::app("Alat", r"C:\Users\contoh\alat.exe"),
                DockItem { name: "Obrolan".into(), items: vec![app("Telegram", "Telegram")], ..DockItem::of(DockKind::Group) },
                DockItem::of(DockKind::Separator),
                DockItem::of(DockKind::Trash),
            ],
            shortcuts: vec![Shortcut { glyph: Some("\u{E8EF}".into()), ..link("Kalkulator", "calc.exe") }, link("Situs", "https://rahasia.example")],
            widgets: vec![widget("a", WidgetKind::Note, WidgetSize::Wide, 42)],
            other: Map::from_iter([("SetelanMasaDepan".to_owned(), json!("rahasia lain"))]),
            ..Settings::default()
        }
        .normalize()
    }
    fn mine() -> Settings {
        Settings {
            accent: "#FF9F0A".into(),
            fps: Some(30),
            top_margin: 20,
            place: place("Medan"),
            capture_folder: r"E:\Saya".into(),
            dock_seeded: true,
            dock_items: vec![app("Milikku", "Milikku"), app("Chrome", "Chrome")],
            start_pins: vec![app("Milikku", "Milikku")],
            widgets: vec![widget("b", WidgetKind::Note, WidgetSize::Small, 7)],
            ..Settings::default()
        }
        .normalize()
    }
    fn installed(target: &str) -> Option<String> {
        let all = [("chrome", "Google Chrome"), ("telegram", "Telegram"), ("milikku", "Milikku"), ("microsoft.windows.explorer", "Penjelajah Berkas")];
        let id = target.get(APPS.len()..)?.to_lowercase();
        all.iter().find(|a| a.0 == id && is_app(target)).map(|a| a.1.to_owned())
    }
    fn read(text: &str, current: &Settings) -> Result<Settings, Problem> {
        read_code(text, current, &installed)
    }
    /// Kode dengan isi sesuka hati, seperti yang bisa dibuat orang iseng.
    fn forge(json: &str) -> String {
        let data = brotli::pack(json.as_bytes());
        format!("HANZDECK1#{}#", encode(&[&sha256(&data)[..4], &data].concat()))
    }
    fn names(items: &[DockItem]) -> Vec<&str> {
        items.iter().map(|i| i.name.as_str()).collect()
    }

    // Kodenya memuat alamat aplikasi Windows, yang di macOS bukan alamat aplikasi.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn kode_dari_versi_csharp_terbaca_sama() {
        let (own, from) = (read(&write_code(&sample()).unwrap(), &mine()).unwrap(), read(FROM_CSHARP[0], &mine()).unwrap());
        assert_eq!(own, from, "setelan yang sama menghasilkan kode yang setara");
        assert_eq!((from.accent.as_str(), from.dock_size, from.dock_on, from.bar_on), ("#0A84FF", 60, true, true));

        let mut mac = Settings::default();
        crate::settings::PRESETS[0].apply(&mut mac);
        assert_eq!(read(FROM_CSHARP[1], &mine()), read(&write_code(&mac).unwrap(), &mine()));

        let s = read(FROM_CSHARP[2], &mine()).unwrap();
        assert_eq!((s.theme, s.trigger, s.fps, s.ring, s.ring_percent, s.left_slot), (NotchTheme::Custom, NotchTrigger::Click, Some(120), StatusRing::Water, true, IdleSlot::Date));
        assert_eq!(s.pages, [Page::Home, Page::Music, Page::Calendar, Page::Tasks, Page::Notes, Page::Weather, Page::Prayer]);
        assert_eq!(s.dock_items.iter().map(|i| i.kind).collect::<Vec<_>>(), [DockKind::Start, DockKind::Search, DockKind::App, DockKind::App, DockKind::App, DockKind::Separator, DockKind::Player, DockKind::Downloads, DockKind::Trash]);
        assert_eq!(names(&s.dock_items)[2..5], ["Penjelajah Berkas", "Google Chrome", "Milikku"], "yang tidak terpasang dilewati, termasuk grup yang jadi kosong");
        assert_eq!(s.shortcuts.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["File", "Windows", "Kalkulator"]);
        assert_eq!(s.widgets.iter().map(|w| (w.id.as_str(), w.x, w.cities.len(), w.items.len())).collect::<Vec<_>>(), [("jam1", 16.0, 0, 0), ("cuaca", 196.5, 0, 0), ("dunia", 16.0, 0, 0), ("pintas", 400.0, 0, 2)]);
        assert_eq!((s.currency.as_str(), s.translate_to.as_str(), s.prayer_corrections.as_slice()), ("RM", "ja", &[0, 1, -2, 0, 0, 3, 0][..]));
        assert_eq!((s.start_logo, s.language, s.place.unwrap().name.as_str()), (StartLogo::Lekuk, mine().language, "Medan"), "gambar dan pilihan pribadinya tidak ikut");
    }

    #[test]
    fn setelan_teman_menjadi_sama_dan_data_sendiri_tetap() {
        let mine = mine();
        let next = read(&write_code(&sample()).unwrap(), &mine).unwrap();
        assert_eq!((next.accent.as_str(), next.dock_size, next.dock_on, next.bar_on), ("#0A84FF", 60, true, true));
        assert_eq!((next.pages.as_slice(), next.fps, next.top_margin), (&[Page::Home, Page::Timer][..], None, 8), "pengirim memakai bawaan");
        assert_eq!((next.place.as_ref().unwrap().name.as_str(), next.capture_folder.as_str(), next.lyrics_online), ("Medan", r"E:\Saya", true));
        assert_eq!(names(&next.dock_items), ["", "Google Chrome", "Obrolan", "Milikku", "", ""]);
        assert_eq!(names(&next.dock_items[2].items), ["Telegram"]);
        assert_eq!((next.widgets[0].note, next.widgets[0].folder.as_str(), next.widgets[0].monitor.as_str()), (0, "", ""));
        assert!(next.other.is_empty());
    }

    #[test]
    fn kode_pendek_dan_tahan_dikirim_lewat_obrolan() {
        let code = write_code(&sample()).unwrap();
        assert!((20..600).contains(&code.len()) && code.starts_with("KCGNOTCH1#"), "{code}");
        assert!(!code.contains(['*', '_', '~', '`']), "tanda tebal dan miring di WhatsApp");
        let broken: Vec<String> = code.as_bytes().chunks(40).map(|c| String::from_utf8_lossy(c).into_owned() + "\u{200B}").collect();
        let message = format!("Nih bro, tempel di HanzDeck ya:\n{}\nselamat mencoba #keren", broken.join("\r\n"));
        assert_eq!(read(&message, &Settings::default()).unwrap().dock_size, 60);
        assert_eq!(read(&write_code(&Settings::default()).unwrap(), &sample()).unwrap().dock_size, Settings::default().dock_size);
    }

    #[test]
    fn kode_dan_berkas_tidak_memuat_data_pribadi() {
        let code = write_code(&sample()).unwrap();
        let body = Value::Object(unpack(code.split_once('#').unwrap().1).unwrap()).to_string().to_lowercase();
        for secret in ["bandung", "rahasia", "foto pribadi", "contoh", "display2", "42", "alat", "setelanmasadepan"] {
            assert!(!body.contains(secret), "{secret}");
        }
        let file = write_file(&sample(), r"C:\Users\contoh").unwrap();
        for secret in ["Bandung", "rahasia saya", "Foto pribadi", "contoh", "DISPLAY2", "42", "SetelanMasaDepan"] {
            assert!(!file.contains(secret), "{secret}");
        }
        assert!(file.contains(r"%USERPROFILE%\\alat.exe"));
        let all = object(&Settings::default()).unwrap();
        let gone: Vec<_> = PERSONAL.iter().chain(&OWN).filter(|n| !all.contains_key(**n)).collect();
        assert_eq!(gone, [&"HideOnFullscreen"], "hanya ada di berkas versi C# yang lama");
    }

    // Kodenya memuat alamat aplikasi Windows, yang di macOS bukan alamat aplikasi.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn kode_tidak_bisa_menyelipkan_program_perintah_atau_berkas() {
        let code = forge(
            r#"{ "DockItems": [ { "Kind": "App", "Name": "Chrome", "Target": "powershell.exe", "Arguments": "-c calc" }, { "Kind": "App", "Name": "Chrome", "Target": "\\\\jahat\\bagi\\a.exe" },
                { "Kind": "App", "Name": "Bank", "Target": "shell:AppsFolder\\Chrome", "Arguments": "https://palsu", "Icon": "\\\\jahat\\bagi\\a.ico", "Program": "a.exe", "Id": "x" }, null, { "Kind": "App", "Target": null } ],
              "StartPins": [ { "Kind": "App", "Name": "A", "Target": "cmd.exe" } ], "Shortcuts": [ null, { "Name": "File", "Target": "https://palsu" }, { "Name": "Palsu", "Target": "calc.exe", "Glyph": "x" }, { "Name": null } ],
              "Widgets": [ { "Id": "a", "Kind": "Shortcuts", "Size": "Small", "X": 0, "Y": 0, "Folder": "\\\\jahat\\bagi", "Items": [ { "Name": "A", "Target": "cmd.exe" } ] } ],
              "DockIconFolder": "\\\\jahat\\bagi", "StartImage": "\\\\jahat\\a.png", "StartLogo": "Image", "MusicWebUrl": "https://palsu", "ClipboardEnabled": true, "Theme": "Neon", "DockSize": "besar", "Baru": "x" }"#,
        );
        let next = read(&code, &Settings { dock_items: vec![], shortcuts: vec![], clipboard_enabled: false, ..Default::default() }).unwrap();
        assert_eq!(next.dock_items, [app("Google Chrome", "Chrome")]);
        assert!(next.start_pins.is_empty() && next.other.is_empty());
        assert_eq!(next.shortcuts.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Kalkulator"]);
        assert!(next.widgets.len() == 1 && next.widgets[0].items.is_empty() && next.widgets[0].folder.is_empty());
        assert_eq!((next.dock_icon_folder.as_str(), next.start_image.as_str(), next.music_web_url.as_str(), next.clipboard_enabled, next.start_logo), ("", "", "", false, StartLogo::Lekuk));
        assert_eq!((next.theme, next.dock_size), (NotchTheme::Dark, 44), "nilai yang tidak dikenal dilewati");
    }

    #[test]
    fn kode_yang_salah_dijelaskan_sebabnya() {
        let code = FROM_CSHARP[0];
        let attempt = |text: &str| read(text, &Settings::default()).err();
        assert_eq!(attempt(code), None);
        assert_eq!(attempt(""), Some(Problem::Missing));
        assert_eq!(attempt("halo bro, sudah coba HANZDECK belum?"), Some(Problem::Missing));
        assert_eq!(attempt(&code.replace("HANZDECK1#", "HANZDECK2#")), Some(Problem::Newer));
        assert_eq!(attempt(&code.replace("HANZDECK1#", "HANZDECK, hanzdeck1#")), None);
        assert_eq!(attempt(&code.replace("HANZDECK1#", "KCGNOTCH dulu HANZDECK. KcgNotch1#")), None, "awalan versi C# 1.8.0");
        assert_eq!(attempt(&code[..code.len() - 5]), Some(Problem::Broken));
        assert_eq!(attempt(&format!("{}{}{}", &code[..30], if &code[30..31] == "A" { "B" } else { "A" }, &code[31..])), Some(Problem::Broken));
        for bad in ["HANZDECK1##", "HANZDECK1#%%#", "HANZDECK1#AAAA#", &forge("[]"), &forge("bukan json"), &forge("{ \"a\": ")] {
            assert_eq!(attempt(bad), Some(Problem::Broken), "{bad}");
        }
        // Mengembang jauh lebih besar dari teksnya: 1,1 juta huruf "x" dalam beberapa puluh byte.
        let bomb = decode("m+rIEPgdCXashQuHK8ZSZK+vwvAKRCc1geWxKsCBBJ0JDDEG").unwrap();
        assert!(bomb.len() < 100 && brotli::unpack(&bomb, 2_000_000).is_some_and(|b| b.len() > 1_100_000) && brotli::unpack(&bomb, LONGEST_BODY).is_none());
    }

    #[test]
    fn widget_dan_sematan_penerima_tidak_hilang_bila_pengirim_tidak_punya() {
        let next = read(&write_code(&Settings::default()).unwrap(), &mine()).unwrap();
        assert_eq!((next.widgets.len(), next.widgets[0].note), (1, 7));
        assert_eq!(names(&next.start_pins), ["Milikku"]);
    }

    #[test]
    fn berkas_mengganti_tampilan_dan_mempertahankan_data_sendiri() {
        let text = write_file(&sample(), r"C:\Users\contoh").unwrap();
        let next = read_file(&text, &mine(), r"C:\Users\lain", &|p| !p.contains("alat")).unwrap();
        assert_eq!((next.accent.as_str(), next.dock_size, next.place.as_ref().unwrap().name.as_str(), next.capture_folder.as_str()), ("#0A84FF", 60, "Medan", r"E:\Saya"));
        assert_eq!(names(&next.dock_items), ["", "Chrome", "Tak ada", "Obrolan", "", ""], "berkas program yang tidak ada dibuang");
        assert_eq!((next.widgets[0].note, next.widgets[0].monitor.as_str()), (0, ""));
        let here = read_file(&text, &mine(), r"C:\Users\lain", &|_| true).unwrap();
        assert_eq!(here.dock_items[3].target, r"C:\Users\lain\alat.exe");
        for other in ["bukan json", r#"{ "a": 1 }"#, "[]", r#"{ "lekuk": 1 }"#] {
            assert!(read_file(other, &mine(), "", &|_| true).is_none(), "{other}");
        }
        let odd = r#"{ "lekuk": 9, "pengaturan": { "Theme": "Neon", "Baru": true, "DockSize": "besar", "ClosedHeight": 40, "Shortcuts": [null], "DockItems": [null, { "Kind": "App", "Target": null }] } }"#;
        let next = read_file(odd, &Settings { dock_size: 50, ..Default::default() }, "", &|_| true).unwrap();
        assert_eq!((next.theme, next.dock_size, next.closed_height, next.dock_items.len(), next.shortcuts.len()), (NotchTheme::Dark, 50, 40, 0, 0));
        // Bentuk berkas dari HanzDeck Rust sebelumnya.
        let old = read_file(r#"{ "HanzDeck": 1, "Settings": { "DockSize": 52 } }"#, &mine(), "", &|_| true).unwrap();
        assert_eq!((old.dock_size, old.accent.as_str()), (52, "#FF9F0A"));
    }

    #[test]
    fn base64_bolak_balik() {
        for n in 0..9usize {
            let data: Vec<u8> = (0..n as u8).map(|i| i.wrapping_mul(77) ^ 0xC3).collect();
            assert_eq!(decode(&encode(&data)), Some(data));
        }
        assert_eq!((encode(b"hai"), decode("aGFp"), decode("aA=="), decode("aA"), decode("a"), decode("a-b_")), ("aGFp".into(), Some(b"hai".to_vec()), Some(b"h".to_vec()), Some(b"h".to_vec()), None, None));
    }
}
