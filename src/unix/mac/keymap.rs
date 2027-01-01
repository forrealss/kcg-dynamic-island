//! Dari tombol fisik ke kode tombol yang dipakai aplikasinya, dan sebaliknya.
use crate::win::keys::*;
use objc2_core_foundation::{CFData, CFRetained, CFString, CFType};
use objc2_core_graphics::CGEventFlags;
use std::{
    ffi::c_void,
    ptr::NonNull,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

/// Nomor tombol macOS, yang mengikuti letaknya di papan ketik biasa, dan kode tombolnya. Yang pertama dipakai bila kodenya kembar.
const KEYS: [(u16, u16); 97] = [
    (0x00, 0x41), (0x0B, 0x42), (0x08, 0x43), (0x02, 0x44), (0x0E, 0x45), (0x03, 0x46), (0x05, 0x47), (0x04, 0x48), (0x22, 0x49), (0x26, 0x4A),
    (0x28, 0x4B), (0x25, 0x4C), (0x2E, 0x4D), (0x2D, 0x4E), (0x1F, 0x4F), (0x23, 0x50), (0x0C, 0x51), (0x0F, 0x52), (0x01, 0x53), (0x11, 0x54),
    (0x20, 0x55), (0x09, 0x56), (0x0D, 0x57), (0x07, 0x58), (0x10, 0x59), (0x06, 0x5A),
    (0x1D, 0x30), (0x12, 0x31), (0x13, 0x32), (0x14, 0x33), (0x15, 0x34), (0x17, 0x35), (0x16, 0x36), (0x1A, 0x37), (0x1C, 0x38), (0x19, 0x39),
    // Papan angka
    (0x52, 0x30), (0x53, 0x31), (0x54, 0x32), (0x55, 0x33), (0x56, 0x34), (0x57, 0x35), (0x58, 0x36), (0x59, 0x37), (0x5B, 0x38), (0x5C, 0x39),
    // Tanda baca
    (0x29, 0xBA), (0x18, 0xBB), (0x2B, 0xBC), (0x1B, 0xBD), (0x2F, 0xBE), (0x2C, 0xBF), (0x32, 0xC0), (0x21, 0xDB), (0x2A, 0xDC), (0x1E, 0xDD), (0x27, 0xDE),
    (0x31, 0x20), (0x24, 0x0D), (0x4C, 0x0D), (0x30, 0x09), (0x33, 0x08), (0x35, 0x1B), (0x75, 0x2E), (0x72, 0x2D),
    (0x73, 0x24), (0x77, 0x23), (0x74, 0x21), (0x79, 0x22), (0x7B, 0x25), (0x7E, 0x26), (0x7C, 0x27), (0x7D, 0x28),
    // F1 sampai F20
    (0x7A, 0x70), (0x78, 0x71), (0x63, 0x72), (0x76, 0x73), (0x60, 0x74), (0x61, 0x75), (0x62, 0x76), (0x64, 0x77), (0x65, 0x78), (0x6D, 0x79),
    (0x67, 0x7A), (0x6F, 0x7B), (0x69, 0x7C), (0x6B, 0x7D), (0x71, 0x7E), (0x6A, 0x7F), (0x40, 0x80), (0x4F, 0x81), (0x50, 0x82), (0x5A, 0x83),
    // Print Screen di papan ketik PC terbaca sebagai F13.
    (0x69, 0x2C),
    (0x48, 0xAF), (0x49, 0xAE), (0x4A, 0xAD),
];

/// Kode tombolnya. `text` tulisan di tombolnya menurut tata letak yang dipakai; huruf mengikutinya, sedangkan yang lain,
/// juga huruf di tata letak non-Latin, mengikuti letaknya di papan ketik biasa.
pub fn of(code: u16, text: Option<char>) -> VIRTUAL_KEY {
    if let Some(c) = text.filter(|c| c.is_ascii_alphabetic() && code < 0x33) {
        return VIRTUAL_KEY(c.to_ascii_uppercase() as u16);
    }
    VIRTUAL_KEY(KEYS.iter().find(|k| k.0 == code).map_or(0, |k| k.1))
}
/// Tombol fisik yang menghasilkan kode ini.
pub fn code(key: VIRTUAL_KEY) -> Option<u16> {
    let fixed = match key {
        VK_LWIN | VK_RWIN => Some(0x37),
        VK_SHIFT | VK_LSHIFT => Some(0x38),
        VK_RSHIFT => Some(0x3C),
        VK_CAPITAL => Some(0x39),
        VK_MENU | VK_LMENU => Some(0x3A),
        VK_RMENU => Some(0x3D),
        VK_CONTROL | VK_LCONTROL => Some(0x3B),
        VK_RCONTROL => Some(0x3E),
        _ => None,
    };
    let letter = || u8::try_from(key.0).ok().filter(u8::is_ascii_uppercase).and_then(placed);
    fixed.or_else(letter).or_else(|| KEYS.iter().find(|k| k.1 == key.0).map(|k| k.0))
}
/// Tombol pengubah dengan nomor ini, tanpa kiri atau kanan, dan penandanya di tiap kejadian.
pub fn modifier(code: u16) -> Option<(VIRTUAL_KEY, CGEventFlags)> {
    Some(match code {
        0x38 | 0x3C => (VK_SHIFT, CGEventFlags::MaskShift),
        0x3B | 0x3E => (VK_CONTROL, CGEventFlags::MaskControl),
        0x3A | 0x3D => (VK_MENU, CGEventFlags::MaskAlternate),
        0x36 | 0x37 => (VK_LWIN, CGEventFlags::MaskCommand),
        _ => return None,
    })
}
static RECORDING: AtomicBool = AtomicBool::new(false);
/// Selama pintasan direkam, Control dan Command dibedakan.
pub fn record(on: bool) {
    RECORDING.store(on, Relaxed);
}
/// Penanda yang berarti tombol pengubah ini ditahan. Command juga dihitung sebagai Ctrl, supaya Cmd+C dan kawan-kawannya
/// bekerja di kolom ketik yang mengenal Ctrl+C.
pub fn flags(key: VIRTUAL_KEY) -> Option<CGEventFlags> {
    Some(match key {
        VK_SHIFT | VK_LSHIFT | VK_RSHIFT => CGEventFlags::MaskShift,
        VK_CONTROL | VK_LCONTROL | VK_RCONTROL if RECORDING.load(Relaxed) => CGEventFlags::MaskControl,
        VK_CONTROL | VK_LCONTROL | VK_RCONTROL => CGEventFlags::MaskControl | CGEventFlags::MaskCommand,
        VK_MENU | VK_LMENU | VK_RMENU => CGEventFlags::MaskAlternate,
        VK_LWIN | VK_RWIN => CGEventFlags::MaskCommand,
        _ => return None,
    })
}

// ---------------------------------------------------------------- tata letak

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyUnicodeKeyLayoutData: &'static CFString;
    fn TISCopyCurrentASCIICapableKeyboardLayoutInputSource() -> Option<NonNull<CFType>>;
    fn TISGetInputSourceProperty(source: &CFType, key: &CFString) -> *const c_void;
    fn LMGetKbdType() -> u8;
}
#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    fn UCKeyTranslate(layout: *const c_void, code: u16, action: u16, held: u32, keyboard: u32, options: u32, dead: *mut u32, most: usize, length: *mut usize, text: *mut u16) -> i32;
}

/// Letak huruf di tata letak yang sedang dipakai, misalnya A dan Q yang bertukar di AZERTY. Hanya dari thread utama.
fn placed(letter: u8) -> Option<u16> {
    super::sys::main()?;
    unsafe {
        let source = CFRetained::from_raw(TISCopyCurrentASCIICapableKeyboardLayoutInputSource()?);
        let layout = TISGetInputSourceProperty(&source, kTISPropertyUnicodeKeyLayoutData).cast::<CFData>().as_ref()?.byte_ptr();
        let typed = |code: u16| {
            let (mut dead, mut length, mut text) = (0u32, 0usize, [0u16; 4]);
            // 3: tulisan di tombolnya; 1: tanpa tanda baca mati.
            let ok = UCKeyTranslate(layout.cast(), code, 3, 0, u32::from(LMGetKbdType()), 1, &mut dead, text.len(), &mut length, text.as_mut_ptr()) == 0;
            (ok && length == 1).then_some(text[0])
        };
        (0..0x33).find(|code| typed(*code) == Some(u16::from(letter.to_ascii_lowercase())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tombol_bolak_balik() {
        assert_eq!((of(0x00, Some('a')), of(0x00, Some('q')), of(0x00, Some('ф'))), (VK_A, VIRTUAL_KEY(0x51), VK_A), "huruf menurut tulisannya, lalu letaknya");
        assert_eq!((of(0x12, Some('&')), of(0x53, Some('1'))), (VIRTUAL_KEY(0x31), VIRTUAL_KEY(0x31)));
        assert_eq!((of(0x24, Some('\r')), of(0x33, None), of(0x7B, Some('\u{F702}')), of(0x3F, None)), (VK_RETURN, VK_BACK, VK_LEFT, VIRTUAL_KEY(0)));
        assert_eq!((code(VK_C), code(VK_RETURN), code(VIRTUAL_KEY(0x33)), code(VK_F1), code(VK_LWIN)), (Some(8), Some(0x24), Some(0x14), Some(0x7A), Some(0x37)));
        assert_eq!((code(VK_SNAPSHOT), code(VIRTUAL_KEY(0x7C)), code(VIRTUAL_KEY(0xE8))), (Some(0x69), Some(0x69), None));
        // Setiap kode kembali ke tombol yang menghasilkannya, kecuali yang memang kembar.
        for (physical, key) in KEYS {
            assert!(code(VIRTUAL_KEY(key)).is_some_and(|c| of(c, None).0 == key || key == VK_SNAPSHOT.0), "{physical:#x}");
        }
    }

    #[test]
    fn command_dihitung_sebagai_ctrl() {
        let held = |key, now: CGEventFlags| flags(key).is_some_and(|f| f.intersects(now));
        assert!(held(VK_CONTROL, CGEventFlags::MaskCommand) && held(VK_CONTROL, CGEventFlags::MaskControl) && held(VK_LWIN, CGEventFlags::MaskCommand));
        assert!(!held(VK_LWIN, CGEventFlags::MaskControl) && !held(VK_SHIFT, CGEventFlags::MaskCommand) && flags(VK_A).is_none());
        assert_eq!(modifier(0x36).map(|m| m.0), Some(VK_LWIN));
    }
}
