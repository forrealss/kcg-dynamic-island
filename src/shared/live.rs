//! Siapa yang sedang memakai mic atau kamera, panggilan yang berjalan, dan layar yang sedang dibagikan, beserta cara mengenali tombol
//! untuk menghentikannya di aplikasi lain.
// Di luar Windows baru daftar browsernya yang dipakai.
#![cfg_attr(not(windows), allow(dead_code))]

/// Satu aplikasi yang sedang berjalan.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Who {
    pub name: String,
    /// Berkas programnya, juga untuk ikonnya.
    pub path: String,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Live {
    pub mic: Vec<Who>,
    /// Mic-nya dimatikan di Windows, jadi aplikasi yang memakainya hanya menerima keheningan.
    pub muted: bool,
    /// Mic-nya dimatikan di dalam aplikasi panggilannya sendiri.
    pub hushed: bool,
    pub camera: Vec<Who>,
    pub call: Option<Who>,
    pub share: Option<Who>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Stop {
    /// Mematikan atau menghidupkan lagi mic yang sedang dipakai.
    Mic(bool),
    /// Menekan tombol mic di aplikasi panggilannya, yang sedang dimatikan dari sana.
    Own(Who),
    Call(Who),
    Share(Who),
    /// Menutup aplikasinya sama sekali, bila tombolnya tidak ditemukan.
    Close(Who),
}

/// Nama fitur yang menerima kabarnya.
pub const PART: &str = "panggilan";
/// Kabar dari pemantaunya.
pub enum Heard {
    Now(Live),
    /// Permintaan berhenti sudah dicoba, dan berhasil atau tidaknya.
    Tried(Stop, bool),
}

/// Nama programnya saja, misalnya "discord".
pub fn stem(path: &str) -> String {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path).to_lowercase();
    file.strip_suffix(".exe").map_or(file.clone(), str::to_owned)
}

pub const BROWSERS: [&str; 17] = ["chrome", "msedge", "firefox", "opera", "opera_gx", "brave", "vivaldi", "arc", "zen", "librewolf", "waterfox", "chromium", "thorium", "floorp", "iexplore", "duckduckgo", "safari"];
/// Aplikasi yang hanya memakai mic selama ada panggilan.
const CALLERS: [&str; 38] = [
    "discord", "discordptb", "discordcanary", "vesktop", "legcord", "webcord", "guilded", "zoom", "ms-teams", "msteams", "teams", "skype", "slack", "webex", "webexmta", "ciscocollabhost", "atmgr", "element", "mumble", "ts3client_win64",
    "ts3client_win32", "teamspeak", "jitsi meet", "gotomeeting", "g2mcomm", "g2mlauncher", "ringcentral", "bluejeans", "chime", "jami", "linphone", "microsip", "3cxdesktopapp", "lark", "feishu", "dingtalk", "wemeetapp", "facetime",
];
/// Yang ini juga bisa merekam pesan suara, jadi baru dianggap panggilan bila ada suara yang terdengar juga.
const MESSENGERS: [&str; 20] = ["whatsapp", "whatsapp.root", "telegram", "ayugram", "64gram", "kotatogram", "unigram", "signal", "line", "viber", "wechat", "weixin", "kakaotalk", "messenger", "zalo", "imo", "wire", "threema", "qtox", "qq"];

/// Aplikasi ini sedang dalam panggilan, dilihat dari mic yang dipakainya; `sounds` suaranya juga sedang terdengar.
pub fn calling(path: &str, sounds: bool) -> bool {
    let name = stem(path);
    let has = |all: &[&str]| all.contains(&name.as_str());
    has(&CALLERS) || sounds && (has(&MESSENGERS) || has(&BROWSERS))
}
pub fn browser(path: &str) -> bool {
    BROWSERS.contains(&stem(path).as_str())
}

/// Nama tombol yang mengakhiri panggilan. Dicocokkan utuh, supaya "Leave Server" tidak ikut tertekan.
const END: [&str; 73] = [
    "disconnect", "leave call", "leave the call", "leave meeting", "leave", "end call", "end voice call", "end video call", "hang up", "hang up call", "end",
    "putuskan", "putuskan sambungan", "putuskan koneksi", "putuskan hubungan", "akhiri panggilan", "tutup panggilan", "tinggalkan panggilan", "keluar dari panggilan", "tinggalkan rapat", "keluar dari rapat", "tinggalkan", "akhiri",
    "putus sambungan", "tamatkan panggilan", "tinggalkan mesyuarat", "keluar daripada panggilan", "letak telefon",
    "desconectar", "desconectarse", "finalizar llamada", "terminar llamada", "colgar", "salir de la llamada", "abandonar la llamada", "abandonar llamada", "salir de la reunión", "abandonar",
    "отключиться", "завершить звонок", "закончить звонок", "завершить вызов", "покинуть звонок", "выйти из звонка", "положить трубку", "покинуть", "покинуть встречу", "выйти",
    "encerrar chamada", "sair da chamada", "desligar", "trennen", "verbindung trennen", "anruf beenden", "auflegen", "anruf verlassen", "verlassen",
    "se déconnecter", "déconnecter", "raccrocher", "quitter l'appel", "terminer l'appel", "quitter",
    "切断", "通話を終了", "通話から退出", "退出", "연결 끊기", "통화 종료", "통화에서 나가기", "断开连接", "结束通话", "挂断",
];
const HALT: [&str; 20] = ["stop", "hentikan", "berhenti", "henti", "detener", "dejar de", "остановить", "прекратить", "закончить", "завершить", "parar", "interromper", "arrêter", "cesser", "beenden", "interrompi", "停止", "中止", "结束", "중지"];
const SHARED: [&str; 31] = [
    "stream", "shar", "present", "screen", "berbagi", "bagikan", "siaran", "layar", "kongsi", "skrin", "transmi", "compart", "pantalla", "трансляц", "стрим", "демонстрац", "показ", "экран", "tela", "partag", "écran", "diffus", "teilen", "freigabe",
    "bildschirm", "übertrag", "共有", "画面", "配信", "공유", "共享",
];

/// Tanpa pintasan keyboard di belakangnya, misalnya "Leave (Ctrl+Shift+H)".
fn bare(name: &str) -> String {
    let name = name.to_lowercase();
    name.split(" (").next().unwrap_or_default().trim_matches(|c: char| c.is_whitespace() || c == '.' || c == '…').to_owned()
}
/// Tombol dengan nama atau tanda pengenal ini mengakhiri panggilan.
pub fn ends(name: &str, id: &str) -> bool {
    // Microsoft Teams memberi tanda yang sama di semua bahasa.
    id == "hangup-button" || END.contains(&bare(name).as_str())
}
/// Namanya memang menyebut panggilan atau rapat. Di halaman web, "Leave" saja bisa berarti meninggalkan apa pun.
pub fn about_calls(name: &str) -> bool {
    let name = bare(name);
    ["call", "panggilan", "meeting", "rapat", "mesyuarat", "llamada", "reunión", "звон", "вызов", "встреч", "chamada", "appel", "anruf", "通話", "통화", "通话", "hang up", "disconnect", "colgar", "auflegen", "raccrocher"].iter().any(|w| name.contains(w))
}
/// Keadaan mic menurut tombolnya di aplikasi panggilan: benar bila sedang dimatikan, None bila ini bukan tombol mic. `on` keadaan
/// sakelarnya bila tombolnya berupa sakelar, seperti di Discord; yang lain mengganti namanya. `web` tombol di sebuah halaman web.
pub fn hushed(name: &str, id: &str, on: Option<bool>, web: bool) -> Option<bool> {
    const MUTE: [&str; 24] = [
        "mute", "mute mic", "mute microphone", "mute my microphone", "turn off microphone", "bisukan", "senyapkan", "matikan mikrofon", "nonaktifkan mikrofon", "nyahaktifkan mikrofon", "silenciar", "silenciar micrófono", "desactivar micrófono", "desactivar el micrófono",
        "выключить микрофон", "отключить микрофон", "откл. микрофон", "desativar microfone", "stummschalten", "mikrofon stummschalten", "mikrofon deaktivieren", "désactiver le micro", "couper le micro", "ミュート",
    ];
    const UNMUTE: [&str; 22] = [
        "unmute", "unmute mic", "unmute microphone", "unmute my microphone", "turn on microphone", "bunyikan", "suarakan", "hidupkan mikrofon", "nyalakan mikrofon", "aktifkan mikrofon", "activar micrófono", "activar el micrófono", "reactivar audio", "activar audio",
        "включить микрофон", "вкл. микрофон", "ativar microfone", "stummschaltung aufheben", "mikrofon aktivieren", "activer le micro", "réactiver le micro", "ミュート解除",
    ];
    let name = bare(name);
    // Zoom menambahkan keadaannya di belakang koma: "Unmute, currently muted".
    let name = name.split(',').next().unwrap_or_default();
    // Di halaman web, "Mute" saja biasanya milik pemutar video.
    if web && !["micro", "mikro", "mic", "микро"].iter().any(|w| name.contains(w)) && id != "microphone-button" {
        return None;
    }
    if UNMUTE.contains(&name) { Some(true) } else if MUTE.contains(&name) { Some(on == Some(true)) } else { None }
}
/// Tombol ini berhenti membagikan layar.
pub fn stops(name: &str) -> bool {
    let name = bare(name);
    name.chars().count() < 60 && HALT.iter().any(|w| name.contains(w)) && SHARED.iter().any(|w| name.contains(w))
}

/// Tombol berhenti di jendela kecil milik browser. Bilah "sedang membagikan layar" hanya punya satu tombol, jadi tetap dikenali dalam
/// bahasa apa pun; jendela gambar-dalam-gambar punya beberapa, dan tidak satu pun untuk berhenti berbagi.
pub fn bar_button<'a>(mut names: impl Iterator<Item = &'a str> + Clone) -> Option<usize> {
    names.clone().position(stops).or_else(|| (names.next().is_some() && names.next().is_none()).then_some(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bilah_berbagi_dibedakan_dari_jendela_kecil_lain() {
        let find = |names: &[&str]| bar_button(names.iter().copied());
        assert_eq!(find(&["Stop sharing"]), Some(0));
        assert_eq!(find(&["Dừng chia sẻ"]), Some(0), "bahasa yang tidak dikenal");
        assert_eq!(find(&["Hide", "Stop sharing"]), Some(1));
        assert_eq!(find(&["Play", "Back to tab", "Close"]), None, "gambar dalam gambar");
        assert_eq!(find(&[]), None);
    }

    #[test]
    fn panggilan_dikenali_dari_aplikasinya() {
        let calls = |path: &str| (calling(path, false), calling(path, true));
        assert_eq!(calls(r"C:\Users\x\AppData\Local\Discord\app-1.0.9200\Discord.exe"), (true, true));
        assert_eq!(calls(r"C:\Program Files\WindowsApps\MSTeams_1\ms-teams.exe"), (true, true));
        assert_eq!(calls(r"C:\Program Files\WindowsApps\5319275A.WhatsAppDesktop_2\WhatsApp.Root.exe"), (false, true), "tanpa suara yang terdengar, itu pesan suara");
        assert_eq!(calls(r"C:\Program Files\Google\Chrome\Application\chrome.exe"), (false, true));
        assert_eq!(calls(r"C:\Riot Games\VALORANT\live\VALORANT-Win64-Shipping.exe"), (false, false), "suara di dalam permainan tidak bisa diakhiri dari sini");
        assert_eq!(calls(r"C:\Program Files\obs-studio\bin\64bit\obs64.exe"), (false, false));
        assert_eq!((stem("/usr/bin/discord"), stem("Zoom.EXE")), ("discord".into(), "zoom".into()));
    }

    #[test]
    fn tombol_yang_benar_saja_yang_dikenali() {
        for name in ["Disconnect", "Leave call", "Leave (Ctrl+Shift+H)", "End call", "Putuskan Sambungan", "Akhiri panggilan", "Отключиться", "통화 종료"] {
            assert!(ends(name, ""), "{name}");
        }
        assert!(ends("Beliebiger Name", "hangup-button"));
        assert!(about_calls("Leave call") && about_calls("Keluar dari panggilan") && !about_calls("Leave"));
        let hush = |name, on| hushed(name, "", on, false);
        assert_eq!([hush("Mute", Some(false)), hush("Mute", Some(true)), hush("Mute", None), hush("Unmute", None)], [Some(false), Some(true), Some(false), Some(true)]);
        assert_eq!([hush("Unmute, currently muted, Alt+A", None), hush("Mute mic (Ctrl+Shift+M)", None), hush("Muted users", None), hush("Deafen", Some(true))], [Some(true), Some(false), None, None]);
        assert_eq!([hushed("Mute (m)", "", None, true), hushed("Turn on microphone (ctrl + d)", "", None, true)], [None, Some(true)], "tombol bisu pemutar video bukan mic");
        for name in ["Leave Server", "Disconnect all accounts", "End-to-end encrypted", "Mute", "Deafen", "", "Voice Connected", "Keluar dari akun"] {
            assert!(!ends(name, ""), "{name}");
        }
        for name in ["Stop Streaming", "Stop sharing", "Stop Share", "Stop presenting", "Hentikan Streaming", "Berhenti membagikan layar", "Berhenti berbagi", "Detener transmisión", "Прекратить трансляцию", "共有を停止"] {
            assert!(stops(name), "{name}");
        }
        for name in ["Stop", "Share Your Screen", "Share", "Streamer Mode", "Hentikan musik", "Stop video", "Bagikan layar", ""] {
            assert!(!stops(name), "{name}");
        }
    }
}
