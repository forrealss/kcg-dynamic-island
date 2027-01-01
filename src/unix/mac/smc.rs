//! Suhu dan putaran kipas dari SMC, pengendali kecil di papan induk Mac. Hanya dibaca, dan tidak butuh hak administrator.
use objc2_core_foundation::{CFDictionary, CFRetained};
use objc2_io_kit::*;
use std::ffi::CStr;

/// Satu pertanyaan atau jawaban, dengan tata letak yang sama seperti SMCParamStruct di kernelnya.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Message {
    key: u32,
    version: [u16; 3],
    limits: [u32; 4],
    size: u32,
    kind: u32,
    /// Byte pertamanya sifat kuncinya, sisanya ruang kosong di ujung struktur aslinya.
    attributes: [u8; 4],
    result: u8,
    status: u8,
    command: u8,
    index: u32,
    bytes: [u8; 32],
}
const _: () = assert!(size_of::<Message>() == 80 && std::mem::offset_of!(Message, limits) == 12 && std::mem::offset_of!(Message, result) == 40 && std::mem::offset_of!(Message, index) == 44 && std::mem::offset_of!(Message, bytes) == 48);

const READ: u8 = 5;
const NAME_AT: u8 = 8;
const ABOUT: u8 = 9;

pub(super) const fn code(name: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*name)
}
/// Layanan kernel dari kelas ini atau turunannya.
pub(super) fn matching(class: &CStr) -> Option<CFRetained<CFDictionary>> {
    unsafe { IOServiceMatching(class.as_ptr()).map(|m| CFRetained::cast_unchecked(m)) }
}

/// Kunci yang sudah diketahui ukuran dan jenisnya.
#[derive(Clone, Copy)]
pub(super) struct Sensor {
    key: u32,
    size: u32,
    kind: u32,
}

pub(super) struct Smc(io_connect_t);
impl Smc {
    pub fn open() -> Option<Smc> {
        unsafe extern "C" {
            static mach_task_self_: libc::mach_port_t;
        }
        unsafe {
            let service = IOServiceGetMatchingService(0, matching(c"AppleSMC"));
            if service == 0 {
                return None;
            }
            let mut to = 0;
            let ok = IOServiceOpen(service, mach_task_self_, 0, &mut to) == 0;
            IOObjectRelease(service);
            ok.then_some(Smc(to))
        }
    }
    fn ask(&self, q: Message) -> Option<Message> {
        let (mut a, mut size) = (Message::default(), size_of::<Message>());
        let ok = unsafe { IOConnectCallStructMethod(self.0, 2, (&raw const q).cast(), size_of::<Message>(), (&raw mut a).cast(), &mut size) } == 0;
        (ok && a.result == 0).then_some(a)
    }
    /// None bila Mac ini tidak punya kuncinya.
    pub fn sensor(&self, key: u32) -> Option<Sensor> {
        let about = self.ask(Message { key, command: ABOUT, ..Default::default() })?;
        (1..=32).contains(&about.size).then_some(Sensor { key, size: about.size, kind: about.kind })
    }
    pub fn read(&self, s: &Sensor) -> Option<f64> {
        let a = self.ask(Message { key: s.key, size: s.size, command: READ, ..Default::default() })?;
        decode(s.kind, &a.bytes[..s.size as usize])
    }
    /// Semua kunci yang dipilih `wanted`. Setiap seri prosesor Apple memberi nama berbeda untuk sensor intinya, jadi dicari dari awalannya.
    pub fn find(&self, wanted: impl Fn([u8; 4]) -> bool) -> Vec<Sensor> {
        let count = self.sensor(code(b"#KEY")).and_then(|s| self.read(&s)).unwrap_or(0.0).min(10_000.0) as u32;
        let keys = (0..count).filter_map(|index| self.ask(Message { command: NAME_AT, index, ..Default::default() })).map(|a| a.key);
        keys.filter(|k| wanted(k.to_be_bytes())).filter_map(|k| self.sensor(k)).collect()
    }
}
impl Drop for Smc {
    fn drop(&mut self) {
        IOServiceClose(self.0);
    }
}

/// Angka menurut jenisnya. Di "sp78" dan "fpe2", angka terakhirnya banyaknya bit di belakang koma.
fn decode(kind: u32, b: &[u8]) -> Option<f64> {
    let places = |f: u8| Some(f64::from(1u32 << char::from(f).to_digit(16)?));
    match (kind.to_be_bytes(), b) {
        ([b'f', b'l', b't', b' '], [a, b, c, d, ..]) => Some(f64::from(f32::from_le_bytes([*a, *b, *c, *d]))),
        ([b's', b'p', _, f], [a, b, ..]) => Some(f64::from(i16::from_be_bytes([*a, *b])) / places(f)?),
        ([b'f', b'p', _, f], [a, b, ..]) => Some(f64::from(u16::from_be_bytes([*a, *b])) / places(f)?),
        ([b'u', b'i', ..], [..]) if b.len() <= 4 => Some(f64::from(b.iter().fold(0u32, |n, x| n << 8 | u32::from(*x)))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angka_menurut_jenisnya() {
        assert_eq!(decode(code(b"sp78"), &[0x32, 0x80]), Some(50.5));
        assert_eq!(decode(code(b"sp78"), &[0xFF, 0x00]), Some(-1.0));
        assert_eq!(decode(code(b"fpe2"), &[0x1F, 0x40]), Some(2000.0));
        assert_eq!(decode(code(b"flt "), &47.25f32.to_le_bytes()), Some(47.25));
        assert_eq!((decode(code(b"ui8 "), &[2]), decode(code(b"ui32"), &[0, 0, 7, 208])), (Some(2.0), Some(2000.0)));
        assert_eq!((decode(code(b"sp78"), &[1]), decode(code(b"ch8*"), &[0; 8]), decode(code(b"spzz"), &[0; 2])), (None, None, None));
    }
}
