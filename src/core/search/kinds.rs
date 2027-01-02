//! Menebak jenis aplikasi dari namanya. Sistem tidak menyimpan keterangan ini, jadi yang tidak dikenali masuk "Lainnya".

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum AppKind {
    Work,
    Creative,
    Developer,
    Internet,
    Social,
    Entertainment,
    Games,
    Utilities,
    Other,
}

/// Yang lebih khusus didahulukan: "Visual Studio Code" bukan "code" milik aplikasi kantor, "YouTube Music" bukan peramban.
const KNOWN: [(AppKind, &str); 8] = [
    (AppKind::Games, "steam|epic games|xbox|game bar|game|games|minecraft|roblox|valorant|riot|league of legends|gog galaxy|ubisoft|ea app|battle net|solitaire|genshin impact|hoyoplay|bluestacks|ldplayer|chess|sudoku|retroarch|lutris|heroic"),
    (AppKind::Developer, "visual studio|code|vscode|vscodium|cursor|windsurf|antigravity|codex|claude|github|git|gitkraken|sourcetree|docker|podman|postman|insomnia|bruno|intellij|pycharm|webstorm|phpstorm|rider|goland|clion|android studio|jetbrains|sublime text|notepad++|vim|neovim|zed|node js|nodejs|python|idle|java|powershell|command prompt|terminal|konsole|windows powershell|wsl|ubuntu|debian|developer|dbeaver|heidisql|mysql|mariadb|postgresql|pgadmin|mongodb|redis|tableplus|xampp|laragon|laravel herd|herd|wireshark|putty|winscp|filezilla|termius|unity|unity hub|unreal engine|godot|sdk|arduino|ollama|lm studio|fiddler"),
    (AppKind::Creative, "photoshop|illustrator|premiere|after effects|lightroom|indesign|adobe|creative cloud|figma|canva|blender|inkscape|gimp|krita|coreldraw|affinity|davinci resolve|capcut|filmora|obs|obs studio|audacity|fl studio|ableton|reaper|paint|paint 3d|photos|foto|clipchamp|sketchup|autocad|3d viewer|lunacy|darktable|kdenlive|shotcut|handbrake|snipping tool|sharex"),
    (AppKind::Entertainment, "spotify|music|musik|itunes|netflix|youtube|disney|prime video|vlc|media player|movies|film|mpv|mpc hc|potplayer|kmplayer|winamp|foobar2000|tidal|deezer|vidio|viu|iqiyi|twitch|plex|kodi|stremio|kindle|podcast|podcasts|rhythmbox|sound recorder|voice recorder"),
    (AppKind::Social, "whatsapp|telegram|discord|slack|teams|zoom|skype|line|messenger|signal|wechat|viber|facebook|instagram|tiktok|twitter|threads|linkedin|reddit|phone link|google chat|google meet|webex|element|thunderbird"),
    (AppKind::Internet, "chrome|edge|firefox|brave|opera|vivaldi|arc|zen browser|tor browser|chromium|browser|safari|dia|duckduckgo|vpn|warp|cloudflare|qbittorrent|utorrent|torrent|internet download manager|free download manager|google drive|onedrive|dropbox|mega|nextcloud|anydesk|teamviewer|rustdesk|remote desktop|perplexity|chatgpt|gemini|copilot"),
    (AppKind::Work, "word|excel|powerpoint|outlook|onenote|access|publisher|office|microsoft 365|libreoffice|wps|onlyoffice|acrobat|pdf|foxit|sumatrapdf|notion|obsidian|evernote|todoist|to do|trello|asana|clickup|jira|linear|calendar|kalender|mail|email|sticky notes|notes|catatan|zotero|mendeley|project|visio|power bi|tableau|spss|docs|sheets|slides"),
    (AppKind::Utilities, "calculator|kalkulator|settings|pengaturan|setelan|control panel|file explorer|explorer|files|task manager|notepad|wordpad|clock|alarms|jam|camera|kamera|maps|weather|cuaca|store|7 zip|winrar|nanazip|bandizip|everything|powertoys|ccleaner|cleaner|cpu z|gpu z|hwinfo|hwmonitor|msi afterburner|geforce|nvidia|amd|realtek|intel|driver|backup|recovery|disk|defragment|registry editor|services|event viewer|device manager|system information|system configuration|character map|magnifier|narrator|on screen keyboard|get help|feedback hub|tips|quick assist|security|defender|antivirus|malwarebytes|rufus|balenaetcher|crystaldiskinfo|crystaldiskmark|speedtest|logitech|monitor|printer|scan|run|tools|kcg notch|vantage|armoury crate|nitrosense|predatorsense|virtualbox|vmware|hyper v"),
];
/// Game dari Steam dan sejenisnya dikenali dari foldernya.
const GAME_FOLDERS: [&str; 5] = ["/steamapps/", "/epic games/", "/riot games/", "/gog games/", "/xboxgames/"];

/// `path` berkas programnya bila diketahui.
pub fn of(name: &str, path: &str) -> AppKind {
    let place = path.replace('\\', "/").to_lowercase();
    if !place.ends_with("launcher.exe") && GAME_FOLDERS.iter().any(|f| place.contains(f)) {
        return AppKind::Games;
    }
    let plain = plain(name);
    KNOWN.iter().find(|(_, words)| words.split('|').any(|w| contains(&plain, w))).map_or(AppKind::Other, |k| k.0)
}
/// Kata ini ada utuh di namanya; `plain` diapit dan dipisah satu spasi.
fn contains(plain: &str, word: &str) -> bool {
    plain.match_indices(word).any(|(at, _)| plain[..at].ends_with(' ') && plain[at + word.len()..].starts_with(' '))
}
/// "Notepad++" tetap utuh, tanda baca lain menjadi spasi.
fn plain(name: &str) -> String {
    let mut text = String::from(" ");
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() || c == '+' {
            text.push(c);
        } else if !text.ends_with(' ') {
            text.push(' ');
        }
    }
    if !text.ends_with(' ') {
        text.push(' ');
    }
    text
}

impl AppKind {
    pub fn name(self) -> &'static str {
        match self {
            AppKind::Work => "Kerja",
            AppKind::Creative => "Kreatif",
            AppKind::Developer => "Developer",
            AppKind::Internet => "Internet",
            AppKind::Social => "Sosial",
            AppKind::Entertainment => "Hiburan",
            AppKind::Games => "Game",
            AppKind::Utilities => "Utilitas",
            AppKind::Other => "Lainnya",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dikelompokkan_menurut_namanya() {
        for (name, kind) in [
            ("Visual Studio Code", AppKind::Developer),
            ("Adobe Photoshop 2026", AppKind::Creative),
            ("YouTube Music", AppKind::Entertainment),
            ("Google Chrome", AppKind::Internet),
            ("WhatsApp", AppKind::Social),
            ("Word", AppKind::Work),
            ("7-Zip File Manager", AppKind::Utilities),
            ("Notepad++", AppKind::Developer),
            ("Notepad", AppKind::Utilities),
            ("Aplikasi Entah Apa", AppKind::Other),
            // "line" dan "store" di tengah kata tidak dihitung.
            ("Online Storyteller", AppKind::Other),
            ("", AppKind::Other),
        ] {
            assert_eq!(of(name, ""), kind, "{name}");
        }
    }

    #[test]
    fn game_dikenali_dari_foldernya() {
        assert_eq!(of("Hollow Knight", r"D:\Steam\steamapps\common\Hollow Knight\hk.exe"), AppKind::Games);
        assert_eq!(of("Hollow Knight", "/home/a/.steam/steamapps/common/Hollow Knight/hk"), AppKind::Games);
        assert_ne!(of("Toko", r"D:\Epic Games\Launcher\EpicGamesLauncher.exe"), AppKind::Games);
    }
}
