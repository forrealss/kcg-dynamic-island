//! Kipas dan suhu laptop lewat firmware pabriknya. Hanya fungsi baca yang dipanggil; kipasnya tidak pernah diatur.
//!
//! Tiap merek punya fungsinya sendiri. Nomornya mengikuti driver Linux: lenovo-wmi, acer-wmi, dan asus-wmi.
//! HP sengaja tidak ada: menanyakan kipasnya bisa ikut mengubah mode pendinginnya.
//! Hanya terbuka untuk administrator, jadi dipakai dari layanan di `fans`, bukan dari KCG Notch sendiri.
use crate::core::hardware::{acer_fans, acer_value, asus_rpm, sane};
use windows::{
    Win32::System::{
        Com::*,
        Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE},
        Variant::VARIANT,
        Wmi::*,
    },
    core::*,
};

type Read = Box<dyn Fn() -> Option<Vec<u32>>>;

/// Merek yang menjawab pertama kali diingat, jadi yang lain tidak ditanya lagi.
#[derive(Default)]
pub struct Fans(Option<Read>);

impl Fans {
    /// Putaran tiap kipas lalu suhu prosesor, dipisah spasi: "4200 4500 74". Suhu nol berarti tidak diketahui.
    /// None bila komputer ini tidak menyediakannya.
    pub fn read(&mut self) -> Option<String> {
        if self.0.is_none() {
            let makers: [fn() -> Option<Read>; 3] = [lenovo, acer, asus];
            self.0 = makers.into_iter().find_map(|open| open().filter(|read| read().and_then(sane).is_some()));
        }
        let all = sane(self.0.as_ref()?()?)?;
        Some(all.iter().map(u32::to_string).collect::<Vec<_>>().join(" "))
    }
}

fn lenovo() -> Option<Read> {
    let f = Method::open("DC2A8805-3A8C-41BA-A6F7-092E0089CD3B", 17).ok()?;
    Some(Box::new(move || [0x0403_0001, 0x0403_0002, 0x0504_0000].into_iter().map(|id| f.ask(id).map(|v| v as u32)).collect()))
}

fn acer() -> Option<Read> {
    let f = Method::open("7A4DDFE7-5B5D-40B4-8595-4408E0CC7F56", 5).ok()?;
    let sensors = acer_fans(f.ask(0)?).filter(|s| !s.is_empty())?;
    Some(Box::new(move || sensors.iter().chain(&[1]).map(|id| acer_value(f.ask(1 | id << 8)?)).collect()))
}

fn asus() -> Option<Read> {
    let f = Method::open("97845ED0-4E6D-11DE-8A39-0800200C9A66", 0x5354_5344).ok()?;
    let mut fans = vec![];
    for id in [0x0011_0013, 0x0011_0014, 0x0011_0031] {
        if asus_rpm(f.ask(id)?).is_some() {
            fans.push(id);
        }
    }
    (!fans.is_empty()).then(|| -> Read { Box::new(move || fans.iter().map(|id| Some(asus_rpm(f.ask(*id)?).unwrap_or(0))).chain([Some(0)]).collect()) })
}

/// Satu fungsi firmware dengan satu angka masuk dan satu angka keluar, dipanggil lewat WMI.
struct Method {
    wmi: IWbemServices,
    firmware: BSTR,
    name: BSTR,
    question: IWbemClassObject,
    /// Nama angka masuknya, dan apakah 64 bit.
    input: (BSTR, bool),
    output: BSTR,
}

/// Jenis angka 64 bit menurut WMI; nilainya dikirim sebagai teks.
fn wide(kind: i32) -> bool {
    kind == CIM_UINT64.0 || kind == CIM_SINT64.0
}
fn text(v: &VARIANT) -> Option<String> {
    BSTR::try_from(v).ok().map(|b| String::from_utf16_lossy(&b))
}

impl Method {
    fn open(guid: &str, number: u32) -> Result<Method> {
        unsafe {
            let wmi = connect()?;
            let (class, name) = find(&wmi, guid, number)?;
            let firmware = next(&trusted(wmi.CreateInstanceEnum(&class, WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None)?)?)?;
            let (mut path, mut kind, mut ask, mut answer) = (VARIANT::default(), None, None, None);
            firmware.Get(w!("__PATH"), 0, &mut path, None, None)?;
            wmi.GetObject(&class, WBEM_GENERIC_FLAG_TYPE(0), None, Some(&mut kind), None)?;
            kind.ok_or_else(Error::empty)?.GetMethod(&name, 0, &mut ask, &mut answer)?;
            let (question, answer) = (ask.ok_or_else(Error::empty)?, answer.ok_or_else(Error::empty)?);
            let ((input, kind), (output, _)) = (only(&question)?, only(&answer)?);
            Ok(Method { wmi, firmware: BSTR::try_from(&path)?, name, question, input: (input, wide(kind)), output })
        }
    }
    fn ask(&self, value: u32) -> Option<u64> {
        let (v, kind) = self.run(value).ok()?;
        match kind {
            k if wide(k) => text(&v)?.parse().ok(),
            k if k == CIM_UINT32.0 => Some(i32::try_from(&v).ok()? as u32 as u64),
            _ => i32::try_from(&v).ok()?.try_into().ok(),
        }
    }
    fn run(&self, value: u32) -> Result<(VARIANT, i32)> {
        unsafe {
            let question = self.question.SpawnInstance(0)?;
            let number = if self.input.1 { VARIANT::from(value.to_string().as_str()) } else { VARIANT::from(value as i32) };
            question.Put(&self.input.0, 0, &number, 0)?;
            let (mut answer, mut v, mut kind) = (None, VARIANT::default(), 0);
            self.wmi.ExecMethod(&self.firmware, &self.name, WBEM_GENERIC_FLAG_TYPE(0), None, &question, Some(&mut answer), None)?;
            answer.ok_or_else(Error::empty)?.Get(&self.output, 0, &mut v, Some(&mut kind), None)?;
            Ok((v, kind))
        }
    }
}

/// Sambungan WMI memakai hak proses ini, seperti yang dilakukan .NET. Berlaku untuk antarmuka ini saja, jadi tidak boleh lewat `cast`.
unsafe fn trusted<T: Interface>(proxy: T) -> Result<T> {
    let raw = proxy.as_raw();
    unsafe { CoSetProxyBlanket(IUnknown::from_raw_borrowed(&raw), RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, None, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE) }?;
    Ok(proxy)
}
unsafe fn connect() -> Result<IWbemServices> {
    unsafe {
        let (locator, none): (IWbemLocator, _) = (CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?, BSTR::new());
        trusted(locator.ConnectServer(&BSTR::from(r"ROOT\WMI"), &none, &none, &none, 0, &none, None)?)
    }
}
unsafe fn next(all: &IEnumWbemClassObject) -> Result<IWbemClassObject> {
    let (mut one, mut n) = ([None], 0);
    unsafe { all.Next(WBEM_INFINITE, &mut one, &mut n) }.ok()?;
    one[0].take().ok_or_else(Error::empty)
}

/// Nama kelas dan fungsinya. Dicari dengan tanda pengenal dan nomornya, karena nama kelasnya bisa berbeda antar model.
/// Hanya membaca keterangannya; tidak ada fungsi yang dijalankan.
unsafe fn find(wmi: &IWbemServices, guid: &str, number: u32) -> Result<(BSTR, BSTR)> {
    unsafe {
        let all = trusted(wmi.ExecQuery(&BSTR::from("WQL"), &BSTR::from("SELECT * FROM meta_class"), WBEM_FLAG_USE_AMENDED_QUALIFIERS | WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None)?)?;
        while let Ok(class) = next(&all) {
            let own = qualifier(class.GetQualifierSet(), w!("guid")).and_then(|v| text(&v));
            if !own.is_some_and(|g| g.trim_matches(['{', '}']).eq_ignore_ascii_case(guid)) {
                continue;
            }
            class.BeginMethodEnumeration(0)?;
            loop {
                let (mut name, mut ask, mut answer) = (BSTR::new(), None, None);
                class.NextMethod(0, &mut name, &mut ask, &mut answer)?;
                if name.is_empty() {
                    break;
                }
                if qualifier(class.GetMethodQualifierSet(&name), w!("WmiMethodId")).and_then(|v| i32::try_from(&v).ok()) == Some(number as i32) {
                    let mut own = VARIANT::default();
                    class.Get(w!("__CLASS"), 0, &mut own, None, None)?;
                    return Ok((BSTR::try_from(&own)?, name));
                }
            }
        }
        Err(Error::empty())
    }
}
unsafe fn qualifier(all: Result<IWbemQualifierSet>, name: PCWSTR) -> Option<VARIANT> {
    let (mut v, mut flavor) = (VARIANT::default(), 0);
    unsafe { all.ok()?.Get(name, 0, &mut v, &mut flavor) }.ok()?;
    Some(v)
}

/// Satu-satunya angka di pertanyaan atau jawabannya, beserta jenisnya; gagal bila bentuknya lain.
unsafe fn only(parameters: &IWbemClassObject) -> Result<(BSTR, i32)> {
    let mut found = None;
    unsafe {
        parameters.BeginEnumeration(WBEM_FLAG_NONSYSTEM_ONLY.0)?;
        loop {
            let (mut name, mut v, mut kind, mut flavor) = (BSTR::new(), VARIANT::default(), 0, 0);
            parameters.Next(0, &mut name, &mut v, &mut kind, &mut flavor)?;
            if name.is_empty() {
                break;
            }
            if name != "ReturnValue" && kind & CIM_FLAG_ARRAY.0 == 0 && found.replace((name, kind)).is_some() {
                return Err(Error::empty());
            }
        }
    }
    found.ok_or_else(Error::empty)
}
