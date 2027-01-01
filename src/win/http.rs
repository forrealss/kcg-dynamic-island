//! Mengambil halaman lewat WinHTTP bawaan Windows, jadi tidak perlu pustaka TLS sendiri.
use windows::{
    Win32::Networking::WinHttp::*,
    core::*,
};

struct Handle(*mut core::ffi::c_void);
impl Handle {
    fn new(raw: *mut core::ffi::c_void) -> Result<Handle> {
        if raw.is_null() { Err(Error::from_thread()) } else { Ok(Handle(raw)) }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

const MOST: usize = 8 << 20;

/// Mengembalikan kode status dan isinya. Hanya HTTPS. Jaringan yang sempat putus dicoba sekali lagi.
pub fn get(host: &str, path: &str) -> Result<(u32, Vec<u8>)> {
    once(host, path).or_else(|_| {
        std::thread::sleep(std::time::Duration::from_millis(900));
        once(host, path)
    })
}

fn once(host: &str, path: &str) -> Result<(u32, Vec<u8>)> {
    unsafe {
        let session = Handle::new(WinHttpOpen(w!("HanzDeck"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
        WinHttpSetTimeouts(session.0, 8000, 8000, 8000, 12_000)?;
        let connect = Handle::new(WinHttpConnect(session.0, &HSTRING::from(host), 443, 0))?;
        let request = Handle::new(WinHttpOpenRequest(connect.0, w!("GET"), &HSTRING::from(path), None, None, std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
        let (mut status, mut size) = (0u32, 4u32);
        WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some((&raw mut status).cast()), &mut size, std::ptr::null_mut())?;
        let (mut body, mut part) = (vec![], vec![0u8; 16 << 10]);
        loop {
            let mut n = 0;
            WinHttpReadData(request.0, part.as_mut_ptr().cast(), part.len() as u32, &mut n)?;
            if n == 0 {
                return Ok((status, body));
            }
            body.extend_from_slice(&part[..n as usize]);
            if body.len() > MOST {
                return Err(Error::empty());
            }
        }
    }
}

/// Mengamankan teks untuk dipakai di alamat.
pub fn escape(s: &str) -> String {
    s.bytes().fold(String::new(), |mut out, b| {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
        out
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn mengamankan_teks() {
        assert_eq!(super::escape("Kota Padang é&"), "Kota%20Padang%20%C3%A9%26");
    }
}
