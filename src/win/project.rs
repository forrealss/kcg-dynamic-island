//! Pilihan tampilan yang sama dengan Win+P: 1 layar ini saja, 2 gandakan, 4 perluas, 8 layar kedua saja.
use windows::Win32::Devices::Display::*;

/// Salah bila tidak ada layar kedua untuk pilihan itu.
pub fn set(mode: u32) -> bool {
    unsafe { SetDisplayConfig(None, None, SET_DISPLAY_CONFIG_FLAGS(mode) | SDC_APPLY) == 0 }
}
/// Pilihan yang sedang berlaku.
pub fn read() -> Option<u32> {
    unsafe {
        let (mut paths, mut modes, mut now) = (0, 0, DISPLAYCONFIG_TOPOLOGY_ID::default());
        GetDisplayConfigBufferSizes(QDC_DATABASE_CURRENT, &mut paths, &mut modes).ok().ok()?;
        let (mut a, mut b) = (vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize], vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize]);
        QueryDisplayConfig(QDC_DATABASE_CURRENT, &mut paths, a.as_mut_ptr(), &mut modes, b.as_mut_ptr(), Some(&mut now)).ok().ok()?;
        Some(now.0 as u32)
    }
}
