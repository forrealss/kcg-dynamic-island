//! Mencari nama berkas lewat indeks Windows Search. Tidak ada isi berkas yang dibaca.
use crate::news::{Link, News};
use std::sync::mpsc::{Sender, channel};
use windows::{
    Win32::System::{
        Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize},
        Search::*,
    },
    core::{HSTRING, IUnknown, Interface, Result, w},
};

/// Jawaban untuk fitur yang meminta: yang dicari, dan alamat lengkap berkasnya.
pub struct Found(pub String, pub Vec<String>);

/// Memulai pencari. Yang dikirim ke sini dicari satu per satu; hanya yang terakhir bila menumpuk. Selesai saat pengirimnya dibuang.
pub fn start(link: Link, owner: &'static str, limit: usize) -> Sender<String> {
    let (to, from) = channel::<String>();
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let mut index = None;
        while let Ok(mut query) = from.recv() {
            while let Ok(newer) = from.try_recv() {
                query = newer;
            }
            if index.is_none() {
                index = Index::open().ok();
            }
            let found = match index.as_ref().map(|i| i.find(&query, limit)) {
                Some(Ok(f)) => f,
                // Sambungannya bisa putus, misalnya saat layanan pengindeksan dimulai ulang.
                _ => {
                    index = None;
                    vec![]
                }
            };
            link.send(News::Part(owner, Box::new(Found(query, found))));
        }
        drop(index);
        unsafe { CoUninitialize() };
    });
    to
}

struct Index(IDBCreateCommand);

/// Satu baris hasil: statusnya, lalu alamatnya.
#[repr(C)]
struct Line {
    status: u32,
    url: [u16; 1024],
}

impl Index {
    fn open() -> Result<Index> {
        unsafe {
            let maker: IDataInitialize = CoCreateInstance(&MSDAINITIALIZE, None, CLSCTX_INPROC_SERVER)?;
            let mut source: Option<IUnknown> = None;
            maker.GetDataSource(None, CLSCTX_INPROC_SERVER.0, w!("Provider=Search.CollatorDSO;Extended Properties='Application=Windows'"), &IDBInitialize::IID, &mut source)?;
            let source: IDBInitialize = source.ok_or_else(windows::core::Error::empty)?.cast()?;
            source.Initialize()?;
            let session = source.cast::<IDBCreateSession>()?.CreateSession(None, &IDBCreateCommand::IID)?;
            Ok(Index(session.cast()?))
        }
    }

    /// Berkas yang masih ada, yang terakhir diubah lebih dulu.
    fn find(&self, query: &str, limit: usize) -> Result<Vec<String>> {
        let Some(sql) = sql(query, limit) else { return Ok(vec![]) };
        unsafe {
            let command: ICommandText = self.0.CreateCommand(None, &ICommandText::IID)?.cast()?;
            command.SetCommandText(&DBGUID_DEFAULT, &HSTRING::from(sql))?;
            let mut rows: Option<IUnknown> = None;
            command.Execute(None, &IRowset::IID, None, None, Some(&mut rows))?;
            let Some(rows) = rows else { return Ok(vec![]) };
            let (rows, accessors) = (rows.cast::<IRowset>()?, rows.cast::<IAccessor>()?);
            let bind = DBBINDING {
                iOrdinal: 1,
                obStatus: std::mem::offset_of!(Line, status),
                obValue: std::mem::offset_of!(Line, url),
                dwPart: (DBPART_VALUE.0 | DBPART_STATUS.0) as u32,
                cbMaxLen: 2048,
                wType: DBTYPE_WSTR.0 as u16,
                ..Default::default()
            };
            let mut accessor = HACCESSOR::default();
            accessors.CreateAccessor(DBACCESSOR_ROWDATA.0 as u32, 1, &bind, size_of::<Line>(), &mut accessor, None)?;
            let mut found = vec![];
            while found.len() < limit {
                let (mut got, mut one) = (0usize, 0usize);
                let mut list = [&raw mut one];
                if rows.GetNextRows(0, 0, &mut got, &mut list).is_err() || got == 0 {
                    break;
                }
                let mut line = Line { status: u32::MAX, url: [0; 1024] };
                let read = rows.GetData(one, accessor, (&raw mut line).cast());
                let _ = rows.ReleaseRows(1, &one, std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut());
                if read.is_ok() && line.status == 0 {
                    let url = String::from_utf16_lossy(line.url.split(|c| *c == 0).next().unwrap_or_default());
                    found.extend(path_of(&url).filter(|p| exists(p)));
                }
            }
            let _ = accessors.ReleaseAccessor(accessor, None);
            Ok(found)
        }
    }
}

const DBGUID_DEFAULT: windows::core::GUID = windows::core::GUID::from_u128(0xC8B521FB_5CF3_11CE_ADE5_00AA0044773D);

/// None bila tidak ada kata yang bisa dicari.
fn sql(query: &str, limit: usize) -> Option<String> {
    let words: Vec<String> = query.split([' ', '"', '*', '\'']).filter(|w| !w.is_empty()).map(|w| format!("\"{w}*\"")).collect();
    (!words.is_empty()).then(|| {
        format!("SELECT TOP {} System.ItemUrl FROM SYSTEMINDEX WHERE SCOPE='file:' AND CONTAINS(System.FileName, '{}') ORDER BY System.DateModified DESC", limit * 4, words.join(" AND "))
    })
}

// System.ItemPathDisplay diterjemahkan ke bahasa Windows, misalnya C:\Pengguna, jadi tidak selalu bisa dibuka.
// Bentuk alamat ini file:C:/Users/a.txt atau file://server/a.txt, tanpa penyandian.
fn path_of(url: &str) -> Option<String> {
    url.get(..5).filter(|s| s.eq_ignore_ascii_case("file:")).map(|_| url[5..].replace('/', "\\"))
}

/// Indeksnya masih memuat berkas yang sudah dihapus. Folder jaringan tidak diperiksa karena bisa lama menjawab.
fn exists(path: &str) -> bool {
    path.starts_with(r"\\") || std::path::Path::new(path).exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kata_disusun_menjadi_pencarian_yang_aman() {
        assert!(sql("lap akhir", 8).unwrap().contains("TOP 32 System.ItemUrl") && sql("lap akhir", 8).unwrap().contains("CONTAINS(System.FileName, '\"lap*\" AND \"akhir*\"')"));
        assert!(sql("a'; DROP \"x\" *", 8).unwrap().contains("'\"a*\" AND \";*\" AND \"DROP*\" AND \"x*\"'"), "tanda kutip tidak ikut");
        assert!(sql("  '' ", 8).is_none());
        assert_eq!(path_of("file:C:/Users/a b.txt").as_deref(), Some(r"C:\Users\a b.txt"));
        assert_eq!(path_of("FILE://server/a.txt").as_deref(), Some(r"\\server\a.txt"));
        assert_eq!(path_of("mapi://x"), None);
    }

    #[test]
    #[ignore = "memakai indeks pencarian Windows; nama berkasnya tidak ditampilkan"]
    fn indeks_windows_menjawab() {
        std::thread::spawn(|| {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let index = Index::open().unwrap();
            let all = index.find("a", 8).unwrap();
            assert!(!all.is_empty() && all.len() <= 8 && all.iter().all(|p| exists(p)), "{}", all.len());
            assert!(index.find("zzqxjkvwpalsu", 8).unwrap().is_empty());
        })
        .join()
        .unwrap();
    }
}
