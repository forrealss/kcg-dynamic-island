//! Cahaya malam (Night light). Windows tidak menyediakan sakelarnya untuk aplikasi, tetapi Explorer mengikuti catatannya di registri:
//! warnanya dan tombol di Pengaturan Windows berganti begitu catatan itu ditulis.
use std::time::{SystemTime, UNIX_EPOCH};
use windows::{
    Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_READ, REG_BINARY, RRF_RT_REG_BINARY, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, RegSetKeyValueW},
    core::{HSTRING, PWSTR, w},
};

const STORE: &str = r"Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current";
const SHARED: &str = "windows.data.bluelightreduction.bluelightreductionstate";
/// Sejak Windows 11 26H2 ada catatan kedua, khusus untuk perangkat ini, dan yang pertama tidak lagi diikuti.
const OWN: &str = "windows.data.bluelightreduction.bluelightreductionstateperdevice";

/// Semua catatan dimulai begini, dan yang belum pernah dipakai hanya ditutup oleh `EMPTY`.
const HEAD: [u8; 9] = [0x43, 0x42, 1, 0, 0x0A, 2, 1, 0, 0x2A];
const EMPTY: [u8; 4] = [0x2A, 0, 0, 0];
const INSIDE: [u8; 4] = [0x43, 0x42, 1, 0];

/// Isi satu catatan. Selain keadaannya, yang dipertahankan hanya alasan perubahannya dan penutup isinya.
#[derive(Clone, PartialEq, Debug)]
struct Note {
    /// Detik sejak 1970 saat ditulis; 0 bila belum pernah.
    at: u64,
    on: bool,
    reason: u64,
    tail: Vec<u8>,
}

/// Angka yang ditulis tujuh bit demi tujuh bit, dan sisa datanya.
fn number(data: &[u8]) -> Option<(u64, &[u8])> {
    let mut n = 0;
    for (i, b) in data.iter().enumerate().take(10) {
        n |= u64::from(b & 0x7F).checked_shl(7 * i as u32)?;
        if b & 0x80 == 0 {
            return Some((n, &data[i + 1..]));
        }
    }
    None
}
fn put(out: &mut Vec<u8>, mut n: u64) {
    while n > 0x7F {
        out.push(n as u8 | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}

/// None bila bentuknya tidak dikenal, supaya catatan dari Windows lain tidak pernah dirusak. `own` catatan khusus perangkat ini.
fn read(data: &[u8], own: bool) -> Option<Note> {
    let rest = data.strip_prefix(&HEAD)?;
    if rest == EMPTY {
        return Some(Note { at: 0, on: false, reason: 2, tail: if own { vec![1, 0] } else { vec![0] } });
    }
    let (at, rest) = number(rest.strip_prefix(&[6])?)?;
    let (size, rest) = number(rest.strip_prefix(&[0x2A, 0x2B, 0x0E])?)?;
    let (inside, end) = rest.split_at_checked(size as usize)?;
    let mut inside = inside.strip_prefix(&INSIDE)?;
    // Kolom ini hanya ditulis selama menyala, dengan nilai 0.
    let mut on = false;
    if let Some((n, rest)) = inside.strip_prefix(&[0x10]).and_then(number) {
        (on, inside) = (n == 0, rest);
    }
    let mut reason = 2;
    if let Some((n, rest)) = inside.strip_prefix(&[0xD0, 0x0A]).and_then(number) {
        (reason, inside) = (n, rest);
    }
    let (_, tail) = number(inside.strip_prefix(&[0xC6, 0x14])?)?;
    (end == [0, 0, 0] && matches!(tail, [0] | [1, 0])).then(|| Note { at, on, reason, tail: tail.to_vec() })
}
/// Catatan yang sama setelah diganti pada saat ini. Waktunya harus lebih baru dari sebelumnya; kalau tidak, Windows mengabaikannya.
fn write(before: &Note, on: bool, now: std::time::Duration) -> Vec<u8> {
    let mut inside = INSIDE.to_vec();
    if on {
        inside.extend([0x10, 0]);
    }
    inside.extend([0xD0, 0x0A]);
    put(&mut inside, before.reason);
    inside.extend([0xC6, 0x14]);
    // Waktu perubahannya dihitung Windows per 100 nanodetik sejak 1601.
    put(&mut inside, ((now.as_nanos() / 100) as u64) + 116_444_736_000_000_000);
    inside.extend(&before.tail);
    let mut out = HEAD.to_vec();
    out.push(6);
    put(&mut out, now.as_secs().max(before.at + 1));
    out.extend([0x2A, 0x2B, 0x0E]);
    put(&mut out, inside.len() as u64);
    out.extend(inside);
    out.extend([0, 0, 0]);
    out
}

/// Catatan yang ada di simpanan ini, beserta letaknya dan apakah khusus perangkat ini.
fn notes(store: &str) -> Vec<(String, bool, Note)> {
    let (mut all, mut root) = (vec![], HKEY::default());
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(store), None, KEY_READ, &mut root) }.is_err() {
        return all;
    }
    for i in 0.. {
        let (mut name, mut size) = ([0u16; 256], 256);
        if unsafe { RegEnumKeyExW(root, i, Some(PWSTR(name.as_mut_ptr())), &mut size, None, None, None, None) }.is_err() {
            break;
        }
        let name = String::from_utf16_lossy(&name[..size as usize]);
        // Namanya pemilik catatannya, lalu jenisnya: "default$windows.data…" atau "{nomor perangkat}$windows.data…".
        let Some((_, kind)) = name.split_once('$').filter(|n| [SHARED, OWN].iter().any(|k| n.1.eq_ignore_ascii_case(k))) else { continue };
        let (key, own) = (format!(r"{store}\{name}\{kind}"), kind.eq_ignore_ascii_case(OWN));
        let (mut data, mut size) = ([0u8; 512], 512);
        let found = unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(&key), w!("Data"), RRF_RT_REG_BINARY, None, Some(data.as_mut_ptr().cast()), Some(&mut size)) };
        if let Some(note) = found.is_ok().then(|| read(&data[..size as usize], own)).flatten() {
            all.push((key, own, note));
        }
    }
    let _ = unsafe { RegCloseKey(root) };
    all
}
/// Keadaannya menurut catatan yang terakhir ditulis.
fn state(store: &str) -> Option<bool> {
    notes(store).into_iter().max_by_key(|n| n.2.at).map(|n| n.2.on)
}
fn change(store: &str, on: bool) -> bool {
    let all = notes(store);
    // Catatan perangkat lain milik akun yang sama bisa ikut tersimpan; yang terbaru milik komputer ini.
    let own = all.iter().filter(|n| n.1).max_by_key(|n| n.2.at);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    for (key, _, note) in all.iter().filter(|n| !n.1).chain(own) {
        let data = write(note, on, now);
        let _ = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), w!("Data"), REG_BINARY.0, Some(data.as_ptr().cast()), data.len() as u32) };
    }
    state(store) == Some(on)
}

/// None bila Windows ini tidak punya catatannya, misalnya karena layarnya tidak mendukung.
pub fn on() -> Option<bool> {
    state(STORE)
}
/// Salah bila keadaannya tidak berganti.
pub fn set(on: bool) -> bool {
    change(STORE, on)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use windows::Win32::System::Registry::RegDeleteTreeW;

    fn bytes(text: &str) -> Vec<u8> {
        text.split(' ').map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }
    /// Ditulis Windows 11 25H2 sendiri saat tombolnya ditekan di Pengaturan.
    const ON: &str = "43 42 01 00 0A 02 01 00 2A 06 A0 AF E4 D9 06 2A 2B 0E 15 43 42 01 00 10 00 D0 0A 02 C6 14 B9 CB F0 E5 DE D9 E6 EE 01 00 00 00 00";
    const OFF: &str = "43 42 01 00 0A 02 01 00 2A 06 A4 AF E4 D9 06 2A 2B 0E 13 43 42 01 00 D0 0A 02 C6 14 DA A9 CC FA DE D9 E6 EE 01 00 00 00 00";
    const NEVER: &str = "43 42 01 00 0A 02 01 00 2A 2A 00 00 00";

    #[test]
    fn catatan_buatan_windows_terbaca_dan_ditulis_sama_persis() {
        let (on, off) = (read(&bytes(ON), false).unwrap(), read(&bytes(OFF), false).unwrap());
        assert_eq!((on.on, off.on, off.at - on.at), (true, false, 4));
        // Waktu di dalamnya sama dengan waktu di luarnya, hanya lebih teliti.
        let time = |text: &str| {
            let data = bytes(text);
            let at = data.windows(2).position(|w| w == [0xC6, 0x14]).unwrap();
            Duration::from_nanos((number(&data[at + 2..]).unwrap().0 - 116_444_736_000_000_000) * 100)
        };
        assert_eq!(write(&off, true, time(ON)).len(), bytes(ON).len());
        assert_eq!(write(&Note { at: 0, ..off.clone() }, true, time(ON)), bytes(ON));
        assert_eq!(write(&on, false, time(OFF)), bytes(OFF));
        assert_eq!(write(&read(&bytes(NEVER), false).unwrap(), true, time(ON)), bytes(ON), "yang belum pernah dipakai langsung lengkap");
    }

    #[test]
    fn catatan_khusus_perangkat_tetap_bentuknya() {
        let never = read(&bytes(NEVER), true).unwrap();
        let data = write(&never, true, Duration::from_secs(1_798_900_000));
        assert!(data.ends_with(&[1, 0, 0, 0, 0]), "{data:02X?}");
        let note = read(&data, true).unwrap();
        assert_eq!((note.at, note.on), (1_798_900_000, true));
        let next = read(&write(&note, false, Duration::from_secs(5)), true).unwrap();
        assert_eq!((next.at, next.on), (1_798_900_001, false), "jam komputer yang mundur tidak membuatnya diabaikan");
    }

    #[test]
    fn bentuk_yang_tidak_dikenal_dibiarkan() {
        let on = bytes(ON);
        for cut in 0..on.len() {
            assert_eq!(read(&on[..cut], false), None, "{cut}");
        }
        for (at, b) in [(0, 0x44), (18, 0x16), (19, 0x44), (25, 0xD1), (28, 0xC7), (on.len() - 1, 1)] {
            let mut other = on.clone();
            other[at] = b;
            assert_eq!(read(&other, false), None, "{at}");
        }
        assert_eq!(read(&[0xFF; 40], false), None);
    }

    #[test]
    fn yang_terbaru_menentukan_dan_perangkat_lain_tidak_ikut_diubah() {
        let store = format!(r"Software\kcgnotch-uji-malam-{}", std::process::id());
        let save = |who: &str, kind: &str, data: &[u8]| unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(format!(r"{store}\{who}${kind}\{kind}")), w!("Data"), REG_BINARY.0, Some(data.as_ptr().cast()), data.len() as u32).ok().unwrap() };
        assert_eq!((state(&store), change(&store, true)), (None, false), "tanpa catatan tidak ada yang dibuat");
        save("default", "windows.data.bluelightreduction.settings", &bytes(NEVER));
        save("default", SHARED, &bytes(ON));
        assert_eq!(state(&store), Some(true));
        // Setelah Windows pindah ke catatan khusus perangkat, yang lama tinggal kenangan.
        let own = |on, at| write(&read(&bytes(NEVER), true).unwrap(), on, Duration::from_secs(at));
        save("{11111111-0000-0000-0000-000000000000}", OWN, &own(false, 1_798_990_000));
        save("{22222222-0000-0000-0000-000000000000}", OWN, &own(false, 1_500_000_000));
        assert_eq!(state(&store), Some(false));
        assert!(change(&store, true) && state(&store) == Some(true));
        let all = notes(&store);
        assert_eq!(all.len(), 3);
        for (key, _, note) in &all {
            assert_eq!(note.on, !key.contains("{2222"), "{key}");
        }
        assert!(change(&store, false) && state(&store) == Some(false));
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(&store)) }.ok().unwrap();
    }
}
