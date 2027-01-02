//! Menambah dan melepas hook KCGNotch di settings.json Claude Code tanpa menyentuh isi lainnya.
//! Bagian yang bukan milik KCGNotch disimpan sebagai teks aslinya, jadi urutan dan bentuknya tidak berubah.
use crate::lang::t;
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{Error, IgnoredAny, MapAccess, Visitor},
};
use serde_json::{Value, value::RawValue};

/// Port dan alamatnya berbeda dari versi C#, supaya keduanya bisa terpasang bersamaan.
pub const PORT: u16 = 47616;
pub const PATH: &str = "/hanzdeck-rust/claude";

pub const EVENTS: [&str; 14] = [
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "PermissionRequest",
    "PermissionDenied",
    "Notification",
    "TaskCreated",
    "TaskCompleted",
    "Stop",
    "StopFailure",
    "Interrupt",
    "SessionEnd",
];

fn url() -> String {
    format!("http://127.0.0.1:{PORT}{PATH}")
}

/// Isi JSON yang hanya diurai sejauh yang perlu diubah.
enum Node {
    Raw(String),
    Object(Object),
    List(Vec<Node>),
}
type Object = Vec<(String, Node)>;

impl Node {
    fn write(&self, depth: usize, out: &mut String) {
        let line = |out: &mut String, depth: usize| {
            out.push('\n');
            out.push_str(&"  ".repeat(depth));
        };
        let (open, close, empty) = match self {
            Node::Raw(s) => return out.push_str(s),
            Node::Object(all) => ('{', '}', all.is_empty()),
            Node::List(all) => ('[', ']', all.is_empty()),
        };
        out.push(open);
        let item = |out: &mut String, i: usize, name: Option<&str>, n: &Node| {
            if i > 0 {
                out.push(',');
            }
            line(out, depth + 1);
            if let Some(name) = name {
                out.push_str(&Value::from(name).to_string());
                out.push_str(": ");
            }
            n.write(depth + 1, out);
        };
        match self {
            Node::Object(all) => all.iter().enumerate().for_each(|(i, (k, n))| item(out, i, Some(k), n)),
            Node::List(all) => all.iter().enumerate().for_each(|(i, n)| item(out, i, None, n)),
            Node::Raw(_) => {}
        }
        if !empty {
            line(out, depth);
        }
        out.push(close);
    }
}

/// Objek yang urutannya dipertahankan. Nama yang dobel ditolak, karena salah satunya pasti hilang saat ditulis lagi.
struct Ordered(Object);
impl<'de> Deserialize<'de> for Ordered {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Ordered, D::Error> {
        struct Reader;
        impl<'de> Visitor<'de> for Reader {
            type Value = Ordered;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("objek")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Ordered, A::Error> {
                let mut all: Object = vec![];
                while let Some((k, v)) = map.next_entry::<String, Box<RawValue>>()? {
                    if all.iter().any(|x| x.0 == k) {
                        return Err(A::Error::custom("nama dobel"));
                    }
                    all.push((k, Node::Raw(v.get().into())));
                }
                Ok(Ordered(all))
            }
        }
        d.deserialize_map(Reader)
    }
}
fn object(text: &str) -> Option<Object> {
    serde_json::from_str::<Ordered>(text).ok().map(|o| o.0)
}
fn list(text: &str) -> Option<Vec<Node>> {
    serde_json::from_str::<Vec<Box<RawValue>>>(text).ok().map(|v| v.into_iter().map(|r| Node::Raw(r.get().into())).collect())
}

/// Isi berkasnya, dengan `hooks` sudah terurai menjadi daftar per kejadian. Galat berarti tidak bisa dibaca dengan aman.
fn read(json: Option<&str>) -> Result<Object, String> {
    let Some(text) = json.map(|j| j.trim_start_matches('\u{feff}').trim()).filter(|j| !j.is_empty()) else { return Ok(vec![]) };
    let broken = || t("settings.json tidak bisa dibaca.");
    let strange = || t("Bagian hooks di settings.json tidak dikenali.");
    serde_json::from_str::<IgnoredAny>(text).map_err(|_| broken())?;
    if !text.starts_with('{') {
        return Err(t("Isi settings.json bukan objek JSON."));
    }
    let mut root = object(text).ok_or_else(broken)?;
    if let Some(at) = root.iter().position(|x| x.0 == "hooks")
        && let Node::Raw(raw) = &root[at].1
    {
        if raw == "null" {
            root.remove(at);
            return Ok(root);
        }
        if !raw.starts_with('{') {
            return Err(strange());
        }
        let mut hooks = object(raw).ok_or_else(broken)?;
        for (_, n) in &mut hooks {
            let Node::Raw(raw) = n else { continue };
            *n = Node::List(list(raw).ok_or_else(strange)?);
        }
        root[at].1 = Node::Object(hooks);
    }
    Ok(root)
}

fn ours(handler: &Node) -> bool {
    let Node::Raw(raw) = handler else { return false };
    serde_json::from_str::<Value>(raw).is_ok_and(|h| h["args"].as_array().is_some_and(|args| args.iter().any(|a| *a == url().as_str())))
}
/// Kelompok hook beserta letak daftar penangannya.
fn handlers(group: &Node) -> Option<(Object, usize, Vec<Node>)> {
    let Node::Raw(raw) = group else { return None };
    let all = object(raw)?;
    let at = all.iter().position(|x| x.0 == "hooks")?;
    let Node::Raw(raw) = &all[at].1 else { return None };
    let inside = list(raw)?;
    Some((all, at, inside))
}

fn remove_ours(root: &mut Object) {
    let Some(at) = root.iter().position(|x| x.0 == "hooks") else { return };
    let Node::Object(hooks) = &mut root[at].1 else { return };
    let mut any = false;
    hooks.retain_mut(|(_, groups)| {
        let Node::List(groups) = groups else { return true };
        let mut removed = false;
        groups.retain_mut(|g| {
            let Some((mut group, at, inside)) = handlers(g).filter(|h| h.2.iter().any(ours)) else { return true };
            removed = true;
            let rest: Vec<Node> = inside.into_iter().filter(|h| !ours(h)).collect();
            let keep = !rest.is_empty();
            group[at].1 = Node::List(rest);
            *g = Node::Object(group);
            keep
        });
        any |= removed;
        !removed || !groups.is_empty()
    });
    if any && hooks.is_empty() {
        root.remove(at);
    }
}

fn text(root: Object) -> String {
    let mut out = String::new();
    Node::Object(root).write(0, &mut out);
    out
}

/// Tempat membuang jawabannya.
const NOWHERE: &str = if cfg!(windows) { "NUL" } else { "/dev/null" };

/// `curl` program bawaan Windows, `header` berkas berisi tokennya.
pub fn install(json: Option<&str>, curl: &str, header: &str) -> Result<String, String> {
    #[derive(Serialize)]
    struct Handler<'a> {
        r#type: &'a str,
        command: &'a str,
        args: [&'a str; 17],
        // Di latar belakang: tidak menunda Claude Code, dan tidak menampilkan galat saat KCGNotch ditutup.
        r#async: bool,
        timeout: u32,
    }
    #[derive(Serialize)]
    struct Group<'a> {
        hooks: [Handler<'a>; 1],
    }
    let (from, to) = (format!("@{header}"), url());
    let args = ["-q", "-s", "-m", "1", "--noproxy", "*", "-o", NOWHERE, "-H", &from, "-H", "Content-Type: application/json", "-H", "Expect:", "--data-binary", "@-", &to];
    let group = Group { hooks: [Handler { r#type: "command", command: curl, args, r#async: true, timeout: 2 }] };
    // Menjorok tiga tingkat, sesuai letaknya di dalam berkas.
    let group = serde_json::to_string_pretty(&group).unwrap_or_default().replace('\n', "\n      ");

    let mut root = read(json)?;
    remove_ours(&mut root);
    if !root.iter().any(|x| x.0 == "hooks") {
        root.push(("hooks".into(), Node::Object(vec![])));
    }
    if let Some(Node::Object(hooks)) = root.iter_mut().find(|x| x.0 == "hooks").map(|x| &mut x.1) {
        for name in EVENTS {
            let at = hooks.iter().position(|x| x.0 == name).unwrap_or_else(|| {
                hooks.push((name.into(), Node::List(vec![])));
                hooks.len() - 1
            });
            if let Node::List(groups) = &mut hooks[at].1 {
                groups.push(Node::Raw(group.clone()));
            }
        }
    }
    Ok(text(root))
}

pub fn remove(json: Option<&str>) -> Result<String, String> {
    let mut root = read(json)?;
    remove_ours(&mut root);
    Ok(text(root))
}

pub fn installed(json: &str) -> bool {
    let Ok(root) = read(Some(json)) else { return false };
    let Some(Node::Object(hooks)) = root.into_iter().find(|x| x.0 == "hooks").map(|x| x.1) else { return false };
    EVENTS.iter().all(|e| hooks.iter().any(|(name, groups)| name == e && matches!(groups, Node::List(all) if all.iter().any(|g| handlers(g).is_some_and(|h| h.2.iter().any(ours))))))
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXISTING: &str = r#"{
  "model": "opus",
  "teks": "é & <b>",
  "angka": 1.50,
  "hooks": {
    "Stop": [ { "hooks": [ { "type": "command", "command": "milik-pengguna" } ] } ],
    "PreCompact": []
  },
  "theme": "dark"
}"#;
    /// Hook dari HanzDeck versi C#, yang tidak boleh tersentuh.
    const SHARP: &str = r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"curl.exe","args":["http://127.0.0.1:47615/lekuk/claude"]}]}]}}"#;

    fn put(json: Option<&str>) -> String {
        install(json, r"C:\Windows\System32\curl.exe", r"C:\a b\t.txt").unwrap()
    }
    fn same(a: &str, b: &str) -> bool {
        serde_json::from_str::<Value>(a).unwrap() == serde_json::from_str::<Value>(b).unwrap()
    }

    #[test]
    fn dipasang_lalu_dilepas_kembali_seperti_semula() {
        let on = put(Some(EXISTING));
        assert!(installed(&on) && on.contains("milik-pengguna") && on.contains("é & <b>") && on.contains("1.50"));
        assert!(on.find("\"model\"").unwrap() < on.find("\"hooks\"").unwrap() && on.find("\"hooks\"").unwrap() < on.find("\"theme\"").unwrap(), "urutannya tetap");
        let v: Value = serde_json::from_str(&on).unwrap();
        let mine = &v["hooks"]["PreToolUse"][0]["hooks"][0];
        assert_eq!((mine["command"].as_str(), mine["async"].as_bool(), mine["timeout"].as_i64()), (Some(r"C:\Windows\System32\curl.exe"), Some(true), Some(2)));
        assert_eq!(mine["args"][9], r"@C:\a b\t.txt");
        assert_eq!(mine["args"][16], "http://127.0.0.1:47616/hanzdeck-rust/claude");
        assert_eq!(v["hooks"]["Stop"].as_array().unwrap().len(), 2);
        assert!(same(&remove(Some(&on)).unwrap(), EXISTING));
        assert!(!installed(EXISTING));
    }

    #[test]
    fn memasang_dua_kali_tidak_mengubah_apa_pun() {
        let once = put(Some(EXISTING));
        assert_eq!(put(Some(&once)), once);
        assert_eq!(put(Some(&format!("\u{feff}{once}\r\n"))), once);
    }

    #[test]
    fn berkas_yang_belum_ada_atau_kosong() {
        for json in [None, Some(""), Some("  \n"), Some("{}"), Some(r#"{"hooks":null}"#)] {
            let on = put(json);
            assert!(installed(&on), "{json:?}");
            assert_eq!(remove(Some(&on)).unwrap(), "{}", "{json:?}");
        }
    }

    #[test]
    fn hook_versi_csharp_dan_milik_lain_tidak_tersentuh() {
        let on = put(Some(SHARP));
        assert!(installed(&on) && !installed(SHARP));
        assert!(same(&remove(Some(&on)).unwrap(), SHARP));
        // Penangan KCGNotch yang satu kelompok dengan milik orang lain: hanya miliknya sendiri yang dilepas.
        let mixed = format!(r#"{{"hooks":{{"Stop":[{{"matcher":"*","hooks":[{{"command":"a"}},{{"args":["{}"]}}]}}]}}}}"#, url());
        assert!(same(&remove(Some(&mixed)).unwrap(), r#"{"hooks":{"Stop":[{"matcher":"*","hooks":[{"command":"a"}]}]}}"#));
    }

    #[test]
    fn menolak_isi_yang_tidak_bisa_dijaga() {
        for json in ["{ rusak", "[]", "{ /* komentar */ }", r#"{ "hooks": [] }"#, r#"{ "hooks": { "Stop": {} } }"#, r#"{ "a": 1, "a": 2 }"#, r#"{ "hooks": { "Stop": [], "Stop": [] } }"#, "{} {}"] {
            assert!(install(Some(json), "curl", "t").is_err() && remove(Some(json)).is_err() && !installed(json), "{json}");
        }
    }
}
