//! Menangkap layar, dan membaca tulisannya dengan Tesseract di komputer ini, tanpa internet.
pub use crate::shared::capture::*;
use super::{
    bus, tools,
    window::{bounds, managed, minimized, ordinary, process_of},
    x11::{Server, on_wayland, side},
};
use crate::{lang, win::images};
use std::{collections::HashMap, fs};
use x11rb::{
    connection::Connection as _,
    protocol::xproto::{AtomEnum, ConnectionExt as _, ImageFormat},
};
use zbus::zvariant::Value;

/// None bila sistemnya menolak, misalnya saat layar terkunci.
pub fn grab() -> Option<Shot> {
    let x = side()?;
    let size = x.conn.get_geometry(x.root).ok()?.reply().ok()?;
    let area = Area { left: 0, top: 0, w: size.width as i32, h: size.height as i32 };
    if !on_wayland() {
        return Some(Shot { area, pixels: by_server(x, (size.width, size.height))? });
    }
    // Di Wayland server X11 hanya memegang aplikasi lamanya, jadi gambarnya diminta dari desktopnya.
    let png = by_portal().or_else(|| tools::bytes("grim", &["-"], &[], 15))?;
    let p = images::photo(&png, (f64::INFINITY, f64::INFINITY)).ok()?;
    let to = (area.w as u32, area.h as u32);
    Some(Shot { area, pixels: if p.shown == to { p.pixels } else { images::scale(p.shown, &p.pixels, to).ok()? } })
}
fn by_server(x: &Server, (w, h): (u16, u16)) -> Option<Vec<u8>> {
    let got = x.conn.get_image(ImageFormat::Z_PIXMAP, x.root, 0, 0, w, h, !0).ok()?.reply().ok()?;
    let setup = x.conn.setup();
    let screen = setup.roots.get(x.screen)?;
    let form = setup.pixmap_formats.iter().find(|f| f.depth == got.depth)?;
    let colors = screen.allowed_depths.iter().flat_map(|d| &d.visuals).find(|v| v.visual_id == screen.root_visual)?;
    plain(got.data, (w as usize, h as usize), (form.bits_per_pixel as usize, form.scanline_pad as usize), [colors.blue_mask, colors.green_mask, colors.red_mask])
}
/// Menjadikannya biru, hijau, merah, dan satu byte sisa. Layar 30 bit dan urutan lain dibaca menurut letak tiap warnanya.
fn plain(mut data: Vec<u8>, (w, h): (usize, usize), (bits, pad): (usize, usize), masks: [u32; 3]) -> Option<Vec<u8>> {
    let (stride, size) = ((w * bits).next_multiple_of(pad.max(8)) / 8, bits / 8);
    if data.len() < stride * h || !(2..=4).contains(&size) || masks.contains(&0) {
        return None;
    }
    if (size, masks) == (4, [0xFF, 0xFF00, 0xFF_0000]) {
        data.truncate(stride * h);
        return Some(data);
    }
    let of = |p: u32, mask: u32| ((p & mask) as u64 * 255 / mask as u64) as u8;
    let pixel = |c: &[u8]| {
        let p = c.iter().rev().fold(0, |all, b| all << 8 | u32::from(*b));
        [of(p, masks[0]), of(p, masks[1]), of(p, masks[2]), 255]
    };
    Some(data.chunks_exact(stride).take(h).flat_map(|row| row[..w * size].chunks_exact(size).flat_map(pixel)).collect())
}
/// Desktopnya menanyakan izinnya saat pertama kali. Berkas yang ditulisnya untuk permintaan ini dihapus setelah dibaca.
fn by_portal() -> Option<Vec<u8>> {
    let options: HashMap<&str, Value> = [("interactive", Value::from(false))].into();
    let uri = bus::portal("org.freedesktop.portal.Screenshot", "Screenshot", &("", options), 60)?.get("uri").and_then(|v| bus::text(v))?;
    let path = tools::path_of(&uri)?;
    let png = fs::read(&path).ok();
    let _ = fs::remove_file(path);
    png
}

/// Jendela ini tidak ikut terlihat di tangkapan layar atau berbagi layar. X11 tidak mengenalnya, jadi jendelanya dibuat tembus pandang.
pub fn hide(window: isize, hidden: bool) {
    const NAME: &str = "_NET_WM_WINDOW_OPACITY";
    let Some(x) = side().filter(|_| window > 0) else { return };
    if hidden {
        x.set_numbers(window as u32, NAME, AtomEnum::CARDINAL, &[0]);
    } else {
        let _ = x.conn.delete_property(window as u32, x.atom(NAME));
    }
    let _ = x.conn.flush();
}

/// Jendela aplikasi lain yang terlihat, dari yang paling depan.
pub fn windows() -> Vec<Area> {
    let Some(x) = side() else { return vec![] };
    let seen = managed(x).into_iter().filter(|w| process_of(x, *w) != std::process::id() && !minimized(x, *w) && ordinary(x, *w));
    seen.filter_map(|w| bounds(x, w)).map(|[l, t, r, b]| Area { left: l, top: t, w: r - l, h: b - t }).filter(|a| a.w > 40 && a.h > 20).collect()
}

/// Pengenal teksnya belum terpasang.
pub fn no_reader() -> bool {
    !tools::has("tesseract")
}
/// Sisi terpanjang gambar yang bisa dibaca.
pub fn longest() -> u32 {
    6000
}
/// Membaca tulisan di gambar; dipanggil dari thread latar. Gambarnya dikirim lewat masukan programnya, tidak pernah ditulis ke disk.
pub fn read_text((w, h): (u32, u32), pixels: &[u8]) -> Result<String, String> {
    let languages = chosen(&tools::read("tesseract", &["--list-langs"]).ok_or("tesseract")?, lang::code());
    let mut image = format!("P6\n{w} {h}\n255\n").into_bytes();
    image.extend(pixels.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]));
    // Susunan halaman biasa dulu; potongan kecil kadang baru terbaca sebagai satu kotak teks.
    let read = |way: &str| tools::bytes("tesseract", &["stdin", "stdout", "-l", &languages, "--psm", way], &image, 60).map(|b| tidy(&String::from_utf8_lossy(&b)));
    let text = read("3").ok_or("tesseract")?;
    Ok(if text.is_empty() { read("6").unwrap_or_default() } else { text })
}
/// Bahasa aplikasi dan Inggris, sebatas yang terpasang.
fn chosen(listed: &str, language: &str) -> String {
    let wanted = match language {
        "id" => "ind",
        "ms" => "msa",
        "es" => "spa",
        "ru" => "rus",
        _ => "eng",
    };
    let has = |l: &&str| listed.lines().any(|own| own.trim() == *l);
    let mut all: Vec<&str> = [wanted, "eng"].into_iter().filter(has).collect();
    all.dedup();
    // Tulisan Jepang, Korea, dan Mandarin hanya dikenali dengan bahasanya sendiri.
    all.extend(["jpn", "kor", "chi_sim", "chi_tra", "ara", "tha"].into_iter().filter(has).take(3));
    if all.is_empty() { "eng".into() } else { all.join("+") }
}
/// Tanpa baris kosong berderet, dan tanpa spasi di antara huruf Jepang dan Mandarin.
fn tidy(text: &str) -> String {
    let dense = |c: Option<&char>| c.is_some_and(|c| matches!(c, '\u{3000}'..='\u{30FF}' | '\u{3400}'..='\u{9FFF}' | '\u{FF00}'..='\u{FFEF}'));
    let mut lines: Vec<String> = vec![];
    for line in text.replace('\u{C}', "").lines() {
        let all: Vec<char> = line.trim().chars().collect();
        let keep = |i: &usize| !(all[*i] == ' ' && *i > 0 && dense(all.get(i - 1)) && dense(all.get(i + 1)));
        let line: String = (0..all.len()).filter(keep).map(|i| all[i]).collect();
        if !line.is_empty() || lines.last().is_some_and(|l| !l.is_empty()) {
            lines.push(line);
        }
    }
    lines.join("\n").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn piksel_dari_berbagai_layar() {
        let common = [0xFF, 0xFF00, 0xFF_0000];
        assert_eq!(plain(vec![1, 2, 3, 0, 4, 5, 6, 0, 9], (2, 1), (32, 32), common), Some(vec![1, 2, 3, 0, 4, 5, 6, 0]));
        // 10 bit tiap warna: merah penuh, lalu biru setengah.
        let deep: Vec<u8> = [0x3FF_u32 << 20, 0x200].iter().flat_map(|p| p.to_le_bytes()).collect();
        assert_eq!(plain(deep, (2, 1), (32, 32), [0x3FF, 0xF_FC00, 0x3FF0_0000]), Some(vec![0, 0, 255, 255, 127, 0, 0, 255]));
        // 16 bit dengan sisa di ujung barisnya.
        assert_eq!(plain(vec![0x00, 0xF8, 0, 0, 0x1F, 0, 0, 0], (1, 2), (16, 32), [0x1F, 0x7E0, 0xF800]), Some(vec![0, 0, 255, 255, 255, 0, 0, 255]));
        assert_eq!(plain(vec![0; 3], (1, 1), (32, 32), common), None);
    }

    #[test]
    fn bahasa_dan_tulisan_yang_dirapikan() {
        let listed = "List of available languages in \"/usr/share/tessdata/\" (4):\neng\nind\njpn\nosd\n";
        assert_eq!([chosen(listed, "id"), chosen(listed, "en"), chosen("x\nosd\n", "ru")], ["ind+eng+jpn", "eng+jpn", "eng"]);
        assert_eq!(tidy("Halo dunia \n\n\n日 本 語 OK\n\u{C}"), "Halo dunia\n\n日本語 OK");
        assert_eq!(tidy(" \n\u{C}"), "");
    }
}
