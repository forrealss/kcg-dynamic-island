//! Kecerahan layar bawaan laptop lewat WMI. Monitor luar tidak didukung jalur ini.
use crate::news::{Link, News};
use std::sync::mpsc::{Sender, channel};
use windows::{
    Win32::System::{
        Com::*,
        Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE},
        Variant::VARIANT,
        Wmi::*,
    },
    core::*,
};

/// Mengirim Some(persen) untuk mengatur, atau None untuk membaca ulang.
pub fn start(link: Link) -> Sender<Option<u8>> {
    let (to, from) = channel::<Option<u8>>();
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(wmi) = connect() else { return link.send(News::Brightness(None, false)) };
        let now = read(&wmi).ok();
        link.send(News::Brightness(now, false));
        if now.is_some() {
            let link = link.clone();
            std::thread::spawn(move || watch(link));
        }
        while let Ok(mut ask) = from.recv() {
            while let Ok(next) = from.try_recv() {
                ask = next.or(ask);
            }
            match ask {
                Some(percent) => {
                    let _ = write(&wmi, percent);
                }
                None => link.send(News::Brightness(read(&wmi).ok(), false)),
            }
        }
    });
    to
}

/// Kabar saat kecerahannya berubah, misalnya lewat tombol di keyboard.
fn watch(link: Link) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(wmi) = connect() else { return };
        let Ok(events) = wmi.ExecNotificationQuery(&BSTR::from("WQL"), &BSTR::from("SELECT Brightness FROM WmiMonitorBrightnessEvent"), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None) else { return };
        loop {
            let (mut row, mut n) = ([None], 0);
            if events.Next(WBEM_INFINITE, &mut row, &mut n).is_err() {
                return;
            }
            let mut v = VARIANT::default();
            if let Some(row) = &row[0]
                && row.Get(w!("Brightness"), 0, &mut v, None, None).is_ok()
                && let Ok(b) = u32::try_from(&v)
            {
                link.send(News::Brightness(Some(b.min(100) as u8), true));
            }
        }
    }
}

unsafe fn connect() -> Result<IWbemServices> {
    unsafe {
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let none = BSTR::new();
        let s = locator.ConnectServer(&BSTR::from(r"ROOT\WMI"), &none, &none, &none, 0, &none, None)?;
        CoSetProxyBlanket(&s, RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, None, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE)?;
        Ok(s)
    }
}

unsafe fn first(wmi: &IWbemServices, query: &str) -> Result<IWbemClassObject> {
    unsafe {
        let all = wmi.ExecQuery(&BSTR::from("WQL"), &BSTR::from(query), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None)?;
        let (mut row, mut n) = ([None], 0);
        all.Next(3000, &mut row, &mut n).ok()?;
        row[0].take().ok_or_else(Error::empty)
    }
}

unsafe fn read(wmi: &IWbemServices) -> Result<u8> {
    unsafe {
        let row = first(wmi, "SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active=TRUE")?;
        let mut v = VARIANT::default();
        row.Get(w!("CurrentBrightness"), 0, &mut v, None, None)?;
        Ok(u32::try_from(&v)?.min(100) as u8)
    }
}

unsafe fn write(wmi: &IWbemServices, percent: u8) -> Result<()> {
    unsafe {
        let row = first(wmi, "SELECT * FROM WmiMonitorBrightnessMethods WHERE Active=TRUE")?;
        let mut path = VARIANT::default();
        row.Get(w!("__PATH"), 0, &mut path, None, None)?;
        let (mut class, mut input) = (None, None);
        wmi.GetObject(&BSTR::from("WmiMonitorBrightnessMethods"), WBEM_GENERIC_FLAG_TYPE(0), None, Some(&mut class), None)?;
        class.ok_or_else(Error::empty)?.GetMethod(w!("WmiSetBrightness"), 0, &mut input, std::ptr::null_mut())?;
        let input = input.ok_or_else(Error::empty)?.SpawnInstance(0)?;
        // WMI menerima uint32 sebagai VT_I4 dan uint8 sebagai VT_UI1.
        input.Put(w!("Timeout"), 0, &VARIANT::from(1i32), 0)?;
        input.Put(w!("Brightness"), 0, &VARIANT::from(percent.min(100)), 0)?;
        wmi.ExecMethod(&BSTR::try_from(&path)?, &BSTR::from("WmiSetBrightness"), WBEM_GENERIC_FLAG_TYPE(0), None, &input, None, None)
    }
}
