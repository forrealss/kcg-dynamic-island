//! Status sesi Claude Code, disusun dari kejadian yang dikirim hook-nya. Semua waktu dalam milidetik.
use crate::lang::{f, t};
use serde::Deserialize;
use serde_json::Value;
use std::{collections::HashSet, io::Read};

/// Bagian kejadian yang dipakai. Pertanyaan, kode, dan hasil alat sengaja tidak diambil.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Event {
    pub name: String,
    pub session: String,
    pub project: String,
    pub tool: Option<String>,
    pub tool_use: Option<String>,
    pub task: Option<String>,
    pub notice: Option<String>,
    pub error: Option<String>,
    pub from_agent: bool,
    pub background: usize,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Raw {
    hook_event_name: Value,
    session_id: Value,
    cwd: Value,
    tool_name: Value,
    tool_use_id: Value,
    task_id: Value,
    notification_type: Value,
    error: Value,
    agent_id: Value,
    background_tasks: Value,
}

impl Event {
    /// None bila isinya bukan kejadian yang dikenali. Bagian lain dilewati tanpa disimpan.
    pub fn read(from: impl Read) -> Option<Event> {
        let r: Raw = serde_json::from_reader(from).ok()?;
        let word = |v: Value| if let Value::String(s) = v { Some(s) } else { None };
        let name = word(r.hook_event_name).filter(|n| !n.is_empty())?;
        let cwd = word(r.cwd).unwrap_or_default();
        Some(Event {
            session: word(r.session_id).filter(|s| !s.is_empty())?,
            project: cwd.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or_default().into(),
            tool: word(r.tool_name),
            tool_use: word(r.tool_use_id),
            task: word(r.task_id),
            notice: word(r.notification_type),
            // Pada PostToolUseFailure bagian ini berisi keluaran perintah, jadi hanya diambil dari StopFailure.
            error: word(r.error).filter(|_| name == "StopFailure"),
            from_agent: r.agent_id.is_string(),
            background: r.background_tasks.as_array().map_or(0, Vec::len),
            name,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum State {
    #[default]
    Ready,
    Working,
    NeedsPermission,
    NeedsReply,
    Done,
    Failed,
    Stopped,
}

#[derive(Debug, Default)]
pub struct Session {
    pub id: String,
    pub project: String,
    pub state: State,
    pub tool: Option<String>,
    tool_use: Option<String>,
    pub error: Option<String>,
    pub background: usize,
    pub turn_started: i64,
    pub since: i64,
    pub last: i64,
    created: HashSet<String>,
    completed: HashSet<String>,
    finished: HashSet<String>,
}

const REORDER: i64 = 1500;
const QUIET_AFTER: i64 = 30 * 60_000;
const FORGET_AFTER: i64 = 12 * 3_600_000;

impl Session {
    pub fn tasks_done(&self) -> usize {
        self.completed.len()
    }
    pub fn tasks_total(&self) -> usize {
        self.created.union(&self.completed).count()
    }
    pub fn needs_attention(&self) -> bool {
        matches!(self.state, State::NeedsPermission | State::NeedsReply)
    }
    fn set_tool(&mut self, tool: Option<String>, id: Option<String>) {
        (self.tool, self.tool_use) = (tool, id);
    }
    fn end(&mut self, state: State) {
        self.set_tool(None, None);
        self.state = state;
    }
    // Setelah giliran berakhir, kejadian alat yang terlambat atau milik agen latar tidak menghidupkannya lagi.
    fn ignores(&self, e: &Event, now: i64) -> bool {
        matches!(self.state, State::Done | State::Failed | State::Stopped) && (e.from_agent || now - self.since < REORDER)
    }

    fn follow(&mut self, e: Event, now: i64) {
        match e.name.as_str() {
            "UserPromptSubmit" => {
                if self.tasks_total() > 0 && self.tasks_done() >= self.tasks_total() {
                    self.created.clear();
                    self.completed.clear();
                }
                self.finished.clear();
                self.turn_started = now;
                self.set_tool(None, None);
                (self.error, self.background, self.state) = (None, 0, State::Working);
            }
            "PreToolUse" => {
                if self.ignores(&e, now) || e.tool_use.as_ref().is_some_and(|id| self.finished.contains(id)) {
                    return;
                }
                let asks = asks_user(&e.tool);
                // PreToolUse dari permintaan izin yang sama bisa tiba belakangan.
                if !asks && self.needs_attention() && now - self.since < REORDER {
                    return;
                }
                self.set_tool(e.tool, e.tool_use);
                self.state = if asks { State::NeedsReply } else { State::Working };
            }
            "PostToolUse" | "PostToolUseFailure" => {
                self.finished.extend(e.tool_use.clone());
                // Alat lain yang berjalan bersamaan selesai; izin yang ditunggu belum dijawab.
                if self.ignores(&e, now) || self.needs_attention() && e.tool != self.tool {
                    return;
                }
                if self.needs_attention() || self.tool_use == e.tool_use {
                    self.set_tool(None, None);
                }
                self.state = State::Working;
            }
            "PermissionRequest" => {
                self.state = if asks_user(&e.tool) { State::NeedsReply } else { State::NeedsPermission };
                self.set_tool(e.tool, None);
            }
            "PermissionDenied" if !self.ignores(&e, now) => self.end(State::Working),
            "Notification" => match e.notice.as_deref() {
                Some("permission_prompt") if !self.needs_attention() => self.state = State::NeedsPermission,
                Some("elicitation_dialog" | "elicitation_url_dialog") => self.state = State::NeedsReply,
                // Claude sudah lama menunggu pengguna, jadi kabar berhentinya terlewat, misalnya karena KCG Notch baru dibuka.
                Some("idle_prompt") if self.state == State::Working => self.end(State::Done),
                _ => {}
            },
            "TaskCreated" => self.created.extend(e.task),
            "TaskCompleted" => self.completed.extend(e.task),
            "Stop" => {
                self.end(State::Done);
                self.background = e.background;
            }
            "StopFailure" => {
                self.end(State::Failed);
                self.error = e.error;
            }
            "Interrupt" => self.end(State::Stopped),
            _ => {}
        }
    }
}

fn asks_user(tool: &Option<String>) -> bool {
    matches!(tool.as_deref(), Some("AskUserQuestion" | "ExitPlanMode"))
}

/// Semua sesi yang dikenal. Kejadiannya dikirim di latar belakang, jadi urutan tibanya bisa sedikit tertukar.
#[derive(Debug, Default)]
pub struct Sessions {
    all: Vec<Session>,
    ended: Vec<(String, i64)>,
}

impl Sessions {
    /// Yang butuh perhatian lebih dulu, lalu yang bekerja, lalu yang terbaru.
    pub fn ordered(&self) -> Vec<&Session> {
        let mut all: Vec<&Session> = self.all.iter().collect();
        all.sort_by_key(|s| (if s.needs_attention() { 0 } else if s.state == State::Working { 1 } else { 2 }, std::cmp::Reverse(s.last)));
        all
    }

    /// Mengembalikan sesi yang statusnya berubah.
    pub fn apply(&mut self, e: Event, now: i64) -> Option<&Session> {
        if e.name == "SessionEnd" {
            self.all.retain(|s| s.id != e.session);
            self.ended.retain(|x| x.0 != e.session);
            self.ended.push((e.session, now));
            return None;
        }
        if let Some(i) = self.ended.iter().position(|x| x.0 == e.session) {
            if !matches!(e.name.as_str(), "SessionStart" | "UserPromptSubmit") && now - self.ended[i].1 < 5000 {
                return None;
            }
            self.ended.remove(i);
        }
        let at = self.all.iter().position(|s| s.id == e.session).unwrap_or_else(|| {
            self.all.push(Session { id: e.session.clone(), turn_started: now, since: now, ..Default::default() });
            self.all.len() - 1
        });
        let s = &mut self.all[at];
        s.last = now;
        if !e.project.is_empty() && !e.from_agent {
            s.project = e.project.clone();
        }
        let before = s.state;
        s.follow(e, now);
        if s.state == before {
            return None;
        }
        s.since = now;
        Some(s)
    }

    pub fn forget(&mut self, now: i64) {
        self.all.retain(|s| now - s.last <= FORGET_AFTER);
        self.ended.retain(|x| now - x.1 <= 60_000);
    }
}

fn silent(s: &Session, now: i64) -> bool {
    s.state == State::Working && now - s.last > QUIET_AFTER
}

/// Teks singkat untuk notch tertutup.
pub fn short(s: &Session, now: i64) -> String {
    t(match s.state {
        State::Working if silent(s, now) => "Tidak ada kabar",
        State::Working => "Bekerja",
        State::NeedsPermission => "Perlu izin",
        State::NeedsReply => "Perlu jawaban",
        State::Done => "Selesai",
        State::Failed => "Gagal",
        State::Stopped => "Dihentikan",
        State::Ready => "Siap",
    })
}

pub fn detail(s: &Session, now: i64) -> String {
    match (s.state, &s.tool) {
        (State::Working, _) if silent(s, now) => t("Tidak ada kabar lebih dari 30 menit"),
        (State::Working, None) => t("Berpikir"),
        (State::Working, Some(tool)) => tool_label(tool),
        (State::NeedsPermission, Some(tool)) => format!("{} · {}", t("Perlu izin"), tool_label(tool)),
        (State::NeedsReply, _) => t("Menunggu balasan Anda"),
        (State::Done, _) if s.background > 0 => f("Selesai, {0} tugas latar berjalan", &[&s.background]),
        (State::Failed, _) => t(match s.error.as_deref() {
            Some("rate_limit") => "Gagal: batas pemakaian tercapai",
            Some("authentication_failed") => "Gagal: perlu masuk ulang",
            Some("billing_error") => "Gagal: masalah tagihan",
            Some("server_error") => "Gagal: server bermasalah",
            Some("max_output_tokens") => "Gagal: jawaban terlalu panjang",
            _ => "Gagal karena galat API",
        }),
        _ => short(s, now),
    }
}

fn tool_label(tool: &str) -> String {
    t(match tool {
        "Bash" | "PowerShell" => "Menjalankan perintah",
        "Read" => "Membaca berkas",
        "Edit" | "Write" | "NotebookEdit" => "Mengubah berkas",
        "Grep" | "Glob" => "Mencari di proyek",
        "WebSearch" | "WebFetch" => "Mencari di web",
        "Agent" | "Task" => "Menjalankan agen",
        _ => return f("Memakai {0}", &[&tool.strip_prefix("mcp__").and_then(|r| r.split("__").next()).unwrap_or(tool)]),
    })
}

pub fn elapsed(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    match (s / 3600, s / 60) {
        (0, 0) => f("{0} dtk", &[&s]),
        (0, m) => f("{0} mnt", &[&m]),
        (h, m) => f("{0} jam {1} mnt", &[&h, &(m % 60)]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Desk {
        all: Sessions,
        now: i64,
    }
    impl Desk {
        fn new() -> Desk {
            Desk { all: Sessions::default(), now: 1_800_000_000_000 }
        }
        fn send_to(&mut self, session: &str, name: &str, after: i64, set: impl FnOnce(&mut Event)) -> Option<State> {
            self.now += after;
            let mut e = Event { name: name.into(), session: session.into(), project: "Toko".into(), ..Default::default() };
            set(&mut e);
            self.all.apply(e, self.now).map(|s| s.state)
        }
        fn send(&mut self, name: &str) -> Option<State> {
            self.send_to("a", name, 5000, |_| {})
        }
        fn tool(&mut self, name: &str, after: i64, tool: &str, id: &str) -> Option<State> {
            self.send_to("a", name, after, |e| (e.tool, e.tool_use) = (Some(tool.into()), (!id.is_empty()).then(|| id.into())))
        }
        fn only(&self) -> &Session {
            let all = self.all.ordered();
            assert_eq!(all.len(), 1);
            all[0]
        }
        fn detail(&self) -> String {
            detail(self.only(), self.now)
        }
    }

    #[test]
    fn giliran_biasa() {
        let mut d = Desk::new();
        d.send("SessionStart");
        assert_eq!(d.only().state, State::Ready);
        assert_eq!(d.send("UserPromptSubmit"), Some(State::Working));
        d.tool("PreToolUse", 5000, "Bash", "1");
        assert_eq!(d.detail(), "Menjalankan perintah");
        d.tool("PostToolUse", 5000, "Bash", "1");
        assert_eq!(d.detail(), "Berpikir");
        assert_eq!(d.send_to("a", "Stop", 5000, |e| e.background = 1), Some(State::Done));
        assert_eq!(d.detail(), "Selesai, 1 tugas latar berjalan");
        d.send("SessionEnd");
        assert!(d.all.ordered().is_empty());
    }

    #[test]
    fn kabar_alat_yang_terlambat_tidak_menutupi_permintaan_izin() {
        let mut d = Desk::new();
        d.send("UserPromptSubmit");
        d.tool("PermissionRequest", 5000, "Bash", "");
        d.tool("PreToolUse", 50, "Bash", "1");
        assert_eq!(d.only().state, State::NeedsPermission);
        assert_eq!(d.detail(), "Perlu izin · Menjalankan perintah");
        d.tool("PostToolUse", 5000, "Bash", "1");
        assert_eq!(d.only().state, State::Working);

        d.tool("PermissionRequest", 5000, "Bash", "");
        d.tool("PostToolUse", 5000, "Read", "2");
        assert_eq!(d.only().state, State::NeedsPermission, "alat lain yang selesai bersamaan");
    }

    #[test]
    fn mulai_yang_tiba_setelah_hasilnya_diabaikan() {
        let mut d = Desk::new();
        d.send("UserPromptSubmit");
        d.tool("PostToolUse", 5000, "Read", "1");
        d.tool("PreToolUse", 50, "Read", "1");
        assert_eq!(d.only().tool, None);
    }

    #[test]
    fn giliran_yang_berakhir_tidak_dihidupkan_kabar_susulan() {
        for (end, state) in [("Stop", State::Done), ("StopFailure", State::Failed), ("Interrupt", State::Stopped)] {
            let mut d = Desk::new();
            d.send("UserPromptSubmit");
            d.send(end);
            d.tool("PostToolUse", 100, "Read", "1");
            d.send_to("a", "PreToolUse", 60_000, |e| (e.tool, e.tool_use, e.from_agent) = (Some("Read".into()), Some("2".into()), true));
            assert_eq!(d.only().state, state);
            d.send("UserPromptSubmit");
            assert_eq!(d.only().state, State::Working);
        }
    }

    #[test]
    fn kabar_setelah_sesi_ditutup_tidak_memunculkannya_lagi() {
        let mut d = Desk::new();
        d.send("UserPromptSubmit");
        d.send("SessionEnd");
        d.send_to("a", "Stop", 100, |_| {});
        assert!(d.all.ordered().is_empty());
        d.send_to("a", "SessionStart", 100, |_| {});
        assert_eq!(d.all.ordered().len(), 1);
    }

    #[test]
    fn kabar_menganggur_mengakhiri_giliran_yang_kabar_berhentinya_terlewat() {
        let notice = |d: &mut Desk, kind: &str| d.send_to("a", "Notification", 5000, |e| e.notice = Some(kind.into()));
        let mut d = Desk::new();
        d.send("UserPromptSubmit");
        assert_eq!(notice(&mut d, "idle_prompt"), Some(State::Done));
        d.send("UserPromptSubmit");
        notice(&mut d, "permission_prompt");
        notice(&mut d, "idle_prompt");
        assert_eq!(d.only().state, State::NeedsPermission, "izinnya masih ditunggu");
        d.send("Stop");
        notice(&mut d, "idle_prompt");
        assert_eq!(d.only().state, State::Done);
        assert_eq!(notice(&mut d, "elicitation_dialog"), Some(State::NeedsReply));
    }

    #[test]
    fn pertanyaan_butuh_jawaban() {
        let mut d = Desk::new();
        assert_eq!(d.tool("PreToolUse", 0, "AskUserQuestion", "1"), Some(State::NeedsReply));
        assert_eq!(d.detail(), "Menunggu balasan Anda");
        assert_eq!(d.send("PermissionDenied"), Some(State::Working));
    }

    #[test]
    fn hitungan_tugas_mulai_lagi_setelah_semuanya_selesai() {
        let task = |d: &mut Desk, name: &str, id: &str| d.send_to("a", name, 5000, |e| e.task = Some(id.into()));
        let mut d = Desk::new();
        d.send("UserPromptSubmit");
        task(&mut d, "TaskCreated", "1");
        task(&mut d, "TaskCreated", "2");
        task(&mut d, "TaskCompleted", "1");
        assert_eq!((d.only().tasks_done(), d.only().tasks_total()), (1, 2));
        d.send("UserPromptSubmit");
        assert_eq!(d.only().tasks_total(), 2);
        task(&mut d, "TaskCompleted", "2");
        d.send("UserPromptSubmit");
        assert_eq!(d.only().tasks_total(), 0);
    }

    #[test]
    fn yang_butuh_perhatian_paling_atas() {
        let mut d = Desk::new();
        d.send_to("izin", "PermissionRequest", 5000, |e| e.tool = Some("Bash".into()));
        d.send_to("kerja", "UserPromptSubmit", 5000, |_| {});
        d.send_to("usai", "UserPromptSubmit", 5000, |_| {});
        d.send_to("usai", "Stop", 5000, |_| {});
        assert_eq!(d.all.ordered().iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["izin", "kerja", "usai"]);
    }

    #[test]
    fn sesi_yang_diam_ditandai_lalu_dilupakan() {
        let mut d = Desk::new();
        d.send("UserPromptSubmit");
        assert_eq!(short(d.only(), d.now + 31 * 60_000), "Tidak ada kabar");
        d.all.forget(d.now + 13 * 3_600_000);
        assert!(d.all.ordered().is_empty());
    }

    #[test]
    fn hanya_bagian_yang_perlu_yang_dibaca() {
        let read = |s: &str| Event::read(s.as_bytes());
        let e = read(
            r#"{"hook_event_name":"PostToolUseFailure","session_id":"s","cwd":"C:\\Kerja\\Toko Saya\\","tool_name":"Bash",
                "tool_use_id":"t","error":"RAHASIA","tool_input":{"command":"RAHASIA"},"prompt":"RAHASIA","background_tasks":[1,2]}"#,
        )
        .unwrap();
        assert_eq!((e.project.as_str(), e.tool.as_deref(), e.tool_use.as_deref(), e.background), ("Toko Saya", Some("Bash"), Some("t"), 2));
        assert!(!format!("{e:?}").contains("RAHASIA"));
        assert_eq!(read(r#"{"hook_event_name":"StopFailure","session_id":"s","cwd":"/home/a/b","error":"rate_limit","agent_id":7}"#).map(|e| (e.project, e.error, e.from_agent)), Some(("b".into(), Some("rate_limit".into()), false)));
        for bad in ["[]", "{}", r#"{"hook_event_name":"Stop"}"#, r#"{"hook_event_name":5,"session_id":"s"}"#, "bukan json", ""] {
            assert_eq!(read(bad), None, "{bad}");
        }
    }

    #[test]
    fn nama_alat_dan_lama_waktu() {
        assert_eq!((tool_label("mcp__github__buat_isu"), tool_label("LSP"), tool_label("Glob")), ("Memakai github".into(), "Memakai LSP".into(), "Mencari di proyek".into()));
        assert_eq!([0, 59_000, 60_000, 3_599_000, 3_720_000].map(elapsed), ["0 dtk", "59 dtk", "1 mnt", "59 mnt", "1 jam 2 mnt"]);
    }
}
