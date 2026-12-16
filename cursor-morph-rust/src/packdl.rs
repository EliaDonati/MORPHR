//! Cursor-Pakete aus dem GitHub-Ordner `CursorPacks` herunterladen.
//!
//! - Die Pakete stecken nicht im Installer, sondern liegen im Repository unter `CursorPacks/`.
//! - Immer bekannt (eingebaut): „Fluids Blue“. Weitere ZIPs und **Unterordner** findet „Weitere
//!   Pakete suchen“ über die GitHub-Ordnerliste (nur lesend, es werden keine Daten gesendet).
//!   Ein Unterordner von `CursorPacks` erscheint in der App als Ordner; sein Inhalt wird erst beim
//!   Öffnen geladen (eine Anfrage pro Ordner).
//! - Geladen wird nur von `raw.githubusercontent.com/EliaDonati/MORPHR/` mit einem sicheren
//!   Dateinamen (`*.zip`, nur Buchstaben, Ziffern, `.`, `_`, `-`). Der Download läuft über das in
//!   Windows enthaltene `curl.exe` in einem Hintergrund-Thread.
//! - Reine `std`-Logik ohne egui (darum auf jedem System testbar, außer dem Download selbst).

use std::path::Path;
use std::sync::atomic::AtomicU64;
use std::sync::Arc;

/// Nur Adressen mit diesem Anfang werden heruntergeladen.
pub const RAW_PREFIX: &str = "https://raw.githubusercontent.com/EliaDonati/MORPHR/";
/// Ordnerliste des Repositorys (GitHub-API).
pub const LISTING_URL: &str = "https://api.github.com/repos/EliaDonati/MORPHR/contents/CursorPacks";
/// Obergrenze für ein Paket (Schutz vor Fehlern).
pub const MAX_BYTES: u64 = 400 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnlinePack {
    /// Anzeigename, zugleich Name in der Bibliothek (z. B. „Fluids Blue“).
    pub name: String,
    /// Dateiname im Ordner `CursorPacks` (z. B. `CursorPackFluidsBlue.zip`).
    pub file: String,
    pub url: String,
    pub size: Option<u64>,
}

/// Ein Unterordner im GitHub-Ordner `CursorPacks` (oder in einem seiner Unterordner).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnlineDir {
    /// Ordnername auf GitHub (so wie er in der Adresse steht).
    pub name: String,
    /// Anzeigename in der App.
    pub display: String,
}

/// Inhalt eines Ordners: Pakete (ZIPs) und Unterordner.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    pub packs: Vec<OnlinePack>,
    pub dirs: Vec<OnlineDir>,
}

/// Tiefste erlaubte Ordnerebene unterhalb von `CursorPacks`.
pub const MAX_DEPTH: usize = 4;

/// Immer vorhandene Einträge (auch ohne Ordnerliste).
pub fn builtin() -> Vec<OnlinePack> {
    vec![OnlinePack {
        name: "Fluids Blue".to_owned(),
        file: "CursorPackFluidsBlue.zip".to_owned(),
        url: format!("{RAW_PREFIX}main/CursorPacks/CursorPackFluidsBlue.zip"),
        size: Some(18_585_458),
    }]
}

/// Erlaubt nur einfache `.zip`-Namen.
pub fn is_safe_file(file: &str) -> bool {
    file.len() > 4
        && file.len() <= 100
        && file.to_ascii_lowercase().ends_with(".zip")
        && !file.contains("..")
        && file.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        && !file.starts_with('.')
}

pub fn is_safe_url(url: &str) -> bool {
    url.starts_with(RAW_PREFIX) && url.len() < 400 && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// Erlaubt einfache Ordnernamen (Buchstaben, Ziffern, `.`, `_`, `-` und Leerzeichen).
pub fn is_safe_dir(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= 60
        && name.trim() == name
        && !name.starts_with('.')
        && !name.contains("..")
        && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | ' '))
}

/// Ordnerpfad relativ zu `CursorPacks`, getrennt mit `/` (leer = oberste Ebene).
pub fn is_safe_rel(rel: &str) -> bool {
    if rel.is_empty() {
        return true;
    }
    let parts: Vec<&str> = rel.split('/').collect();
    parts.len() <= MAX_DEPTH && parts.iter().all(|p| is_safe_dir(p))
}

/// Hängt einen Ordnernamen an einen Pfad an.
pub fn join_rel(rel: &str, name: &str) -> String {
    if rel.is_empty() {
        name.to_owned()
    } else {
        format!("{rel}/{name}")
    }
}

/// Der Ordner eine Ebene höher (`""` bei der obersten Ebene).
pub fn parent_rel(rel: &str) -> String {
    rel.rsplit_once('/').map(|(parent, _)| parent.to_owned()).unwrap_or_default()
}

/// Letzter Teil eines Pfads, lesbar („Fluids_Blue“ → „Fluids Blue“).
pub fn dir_display_name(name: &str) -> String {
    let text: String = name.chars().map(|c| if matches!(c, '_' | '-') { ' ' } else { c }).collect();
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        "Ordner".to_owned()
    } else {
        text
    }
}

fn encode_segment(segment: &str) -> String {
    let mut out = String::new();
    for byte in segment.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Adresse der GitHub-Ordnerliste für `rel` (leer = `CursorPacks` selbst).
pub fn listing_url(rel: &str) -> String {
    let mut url = LISTING_URL.to_owned();
    for part in rel.split('/').filter(|p| !p.is_empty()) {
        url.push('/');
        url.push_str(&encode_segment(part));
    }
    url
}

/// `CursorPackFluidsBlue.zip` → „Fluids Blue“; `mein_pack-2.zip` → „mein pack 2“.
pub fn display_name(file: &str) -> String {
    let stem = file.rsplit_once('.').map(|(s, _)| s).unwrap_or(file);
    let stem = stem.strip_prefix("CursorPack").unwrap_or(stem);
    let mut out = String::new();
    let mut prev: Option<char> = None;
    for c in stem.chars() {
        let c = if matches!(c, '_' | '-') { ' ' } else { c };
        if let Some(p) = prev {
            let camel = c.is_ascii_uppercase() && (p.is_ascii_lowercase() || p.is_ascii_digit());
            if camel {
                out.push(' ');
            }
        }
        if !(c == ' ' && out.ends_with(' ')) {
            out.push(c);
        }
        prev = Some(c);
    }
    let out = out.trim().to_owned();
    if out.is_empty() {
        "Cursor-Paket".to_owned()
    } else {
        out
    }
}

/// Liest die Antwort der GitHub-Ordnerliste. Pro Eintrag stehen `name`, `size` … und zuletzt
/// `download_url` (bei Ordnern `null`) und direkt danach `type` (`file` oder `dir`).
pub fn parse_listing(body: &str) -> Listing {
    let key = "\"download_url\"";
    let mut out = Listing::default();
    let mut from = 0;
    while let Some(pos) = body[from..].find(key) {
        let end = from + pos;
        let chunk = &body[from..end];
        let tail = &body[end + key.len()..];
        from = end + key.len();
        let url = quoted_after_colon(tail);
        // `type` steht direkt hinter `download_url`, noch vor dem nächsten Eintrag.
        let section = tail.find(key).map_or(tail, |i| &tail[..i]);
        let kind = section.find("\"type\"").and_then(|i| quoted_after_colon(&section[i + 6..]));
        // `name` des Eintrags = letztes `"name"` vor `download_url`.
        let name = chunk.rfind("\"name\"").and_then(|i| quoted_after_colon(&chunk[i + 6..]));
        let Some(file) = name else { continue };
        if kind.as_deref() == Some("dir") {
            if is_safe_dir(&file) && out.dirs.len() < 50 {
                out.dirs.push(OnlineDir { display: dir_display_name(&file), name: file });
            }
            continue;
        }
        let size = chunk.rfind("\"size\"").and_then(|i| {
            let rest = chunk[i + 6..].trim_start().strip_prefix(':')?.trim_start();
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            digits.parse::<u64>().ok()
        });
        let Some(url) = url else { continue };
        if !is_safe_file(&file) || !is_safe_url(&url) || !url.ends_with(&file) {
            continue;
        }
        if out.packs.len() < 50 {
            out.packs.push(OnlinePack { name: display_name(&file), file, url, size });
        }
    }
    out.dirs.sort_by_key(|d| d.display.to_lowercase());
    out
}

fn quoted_after_colon(text: &str) -> Option<String> {
    let rest = text.trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    let mut value = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(value),
            '\\' => value.push(chars.next()?),
            other => value.push(other),
        }
    }
    None
}

/// Eingebaute Einträge plus gefundene; gleiche Dateien nimmt die gefundene Fassung. Alphabetisch.
pub fn merge(base: Vec<OnlinePack>, found: Vec<OnlinePack>) -> Vec<OnlinePack> {
    let mut all = base;
    for pack in found {
        match all.iter_mut().find(|p| p.file.eq_ignore_ascii_case(&pack.file)) {
            Some(existing) => *existing = pack,
            None => all.push(pack),
        }
    }
    all.sort_by_key(|p| p.name.to_lowercase());
    all
}

/// Ist ein Paket dieses Namens schon in der Bibliothek? (`installed` = Namen aus `list_packs`.)
pub fn is_installed(pack: &OnlinePack, installed: &[String]) -> bool {
    installed.iter().any(|n| n.eq_ignore_ascii_case(&pack.name))
}

/// Pakete aus `packs`, die noch nicht in der Bibliothek sind (für „Alle installieren“).
pub fn missing(packs: &[OnlinePack], installed: &[String]) -> Vec<OnlinePack> {
    packs.iter().filter(|p| !is_installed(p, installed)).cloned().collect()
}

/// Fragt die Ordnerliste von `rel` ab (leer = `CursorPacks`; blockiert, nur im Hintergrund aufrufen).
/// Ein leerer Ordner ist kein Fehler; ein Fehler ist z. B. „Not Found“ oder das Anfragelimit.
pub fn fetch_listing(current: &str, rel: &str) -> Result<Listing, String> {
    if !is_safe_rel(rel) {
        return Err("Unerwarteter Ordnername.".to_owned());
    }
    let body = crate::update::fetch(&listing_url(rel), &format!("MORPHR/{current}"))?;
    let found = parse_listing(&body);
    if found.packs.is_empty() && found.dirs.is_empty() {
        let message = body.lines().find(|l| l.contains("\"message\"")).unwrap_or("").trim();
        if !message.is_empty() {
            return Err(format!("GitHub antwortet: {}", message.trim_end_matches(',')));
        }
    }
    Ok(found)
}

/// Lädt die Datei nach `dest` (blockiert). `done` zeigt laufend die geladenen Bytes an.
#[cfg(windows)]
pub fn download(url: &str, dest: &Path, done: &Arc<AtomicU64>, repaint: &dyn Fn()) -> Result<(), String> {
    use std::io::Read;
    use std::sync::atomic::Ordering;
    use std::time::Duration;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    if !is_safe_url(url) {
        return Err("Unerwartete Download-Adresse.".to_owned());
    }
    let system = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_owned());
    let curl = Path::new(&system).join("System32").join("curl.exe");
    let program = if curl.is_file() { curl } else { std::path::PathBuf::from("curl.exe") };
    let mut child = Command::new(program)
        .args(["--fail", "--silent", "--show-error", "--location", "--max-time", "1800", "--max-filesize"])
        .arg(MAX_BYTES.to_string())
        .arg("--header")
        .arg(format!("User-Agent: MORPHR/{}", env!("CARGO_PKG_VERSION")))
        .arg("--output")
        .arg(dest)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .creation_flags(0x0800_0000)
        .spawn()
        .map_err(|e| format!("curl.exe lässt sich nicht starten ({e})"))?;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                done.store(std::fs::metadata(dest).map(|m| m.len()).unwrap_or(0), Ordering::Relaxed);
                repaint();
                std::thread::sleep(Duration::from_millis(250));
            }
            Err(e) => return Err(format!("Download abgebrochen ({e})")),
        }
    };
    if !status.success() {
        let mut text = String::new();
        if let Some(mut err) = child.stderr.take() {
            let _ = err.read_to_string(&mut text);
        }
        let _ = std::fs::remove_file(dest);
        let line = text.lines().next().unwrap_or("").trim().to_owned();
        return Err(if line.contains("404") {
            "Die Datei liegt nicht (mehr) im GitHub-Ordner CursorPacks.".to_owned()
        } else if line.is_empty() {
            "Download fehlgeschlagen.".to_owned()
        } else {
            format!("Download fehlgeschlagen ({line})")
        });
    }
    done.store(std::fs::metadata(dest).map(|m| m.len()).unwrap_or(0), Ordering::Relaxed);
    Ok(())
}

#[cfg(not(windows))]
pub fn download(_: &str, _: &Path, _: &Arc<AtomicU64>, _: &dyn Fn()) -> Result<(), String> {
    Err("Pakete herunterladen geht nur unter Windows".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_made_readable() {
        assert_eq!(display_name("CursorPackFluidsBlue.zip"), "Fluids Blue");
        assert_eq!(display_name("mein_pack-2.zip"), "mein pack 2");
        assert_eq!(display_name("CursorPack.zip"), "Cursor-Paket");
    }

    #[test]
    fn only_simple_zip_names_and_repo_urls_pass() {
        assert!(is_safe_file("CursorPackFluidsBlue.zip"));
        for bad in ["a.exe", "../x.zip", "a b.zip", "a/b.zip", ".zip", "x..zip", "ä.zip"] {
            assert!(!is_safe_file(bad), "{bad}");
        }
        assert!(is_safe_url(&builtin()[0].url));
        assert!(!is_safe_url("https://evil.example/MORPHR/x.zip"));
        assert!(!is_safe_url("https://raw.githubusercontent.com/Other/Repo/main/x.zip"));
    }

    const LISTING: &str = r#"[
{"name":"CursorPackFluidsBlue.zip","path":"CursorPacks/CursorPackFluidsBlue.zip","sha":"a","size":18585458,"url":"https://api.github.com/x","html_url":"https://github.com/x","git_url":"https://api.github.com/y","download_url":"https://raw.githubusercontent.com/EliaDonati/MORPHR/main/CursorPacks/CursorPackFluidsBlue.zip","type":"file","_links":{"self":"s"}},
{"name":"Neu_Rot.zip","path":"CursorPacks/Neu_Rot.zip","sha":"b","size": 1234,"url":"u","html_url":"h","git_url":"g","download_url":"https://raw.githubusercontent.com/EliaDonati/MORPHR/main/CursorPacks/Neu_Rot.zip","type":"file"},
{"name":"README.md","path":"CursorPacks/README.md","size":5,"download_url":"https://raw.githubusercontent.com/EliaDonati/MORPHR/main/CursorPacks/README.md","type":"file"},
{"name":"evil.zip","size":5,"download_url":"https://evil.example/evil.zip","type":"file"},
{"name":"Spiele_Cursor","path":"CursorPacks/Spiele_Cursor","sha":"c","size":0,"url":"u","html_url":"h","git_url":"g","download_url":null,"type":"dir","_links":{"self":"s"}},
{"name":"Anime Packs","path":"CursorPacks/Anime Packs","size":0,"download_url":null,"type":"dir"},
{"name":".hidden","size":0,"download_url":null,"type":"dir"},
{"name":"a/b","size":0,"download_url":null,"type":"dir"}
]"#;

    #[test]
    fn listing_is_parsed_and_filtered() {
        let found = parse_listing(LISTING);
        assert_eq!(found.packs.len(), 2);
        assert_eq!(found.packs[0].file, "CursorPackFluidsBlue.zip");
        assert_eq!(found.packs[0].size, Some(18585458));
        assert_eq!(found.packs[1].name, "Neu Rot");
        assert_eq!(found.packs[1].size, Some(1234));
        assert!(parse_listing("{\"message\":\"rate limit\"}").packs.is_empty());
    }

    #[test]
    fn folders_are_listed_sorted_and_filtered() {
        let found = parse_listing(LISTING);
        let names: Vec<&str> = found.dirs.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["Anime Packs", "Spiele_Cursor"]);
        assert_eq!(found.dirs[1].display, "Spiele Cursor");
        // Ein Ordner ist kein Paket, und ein Paket kein Ordner.
        assert!(found.packs.iter().all(|p| p.file.ends_with(".zip")));
        // Reihenfolge im Ordner spielt keine Rolle: auch ein Ordner als letzter Eintrag wird gefunden.
        let only = r#"[{"name":"Neu","size":0,"download_url":null,"type":"dir"}]"#;
        assert_eq!(parse_listing(only).dirs.len(), 1);
    }

    #[test]
    fn folder_paths_are_safe_and_encoded() {
        assert!(is_safe_dir("Spiele_Cursor") && is_safe_dir("Anime Packs") && is_safe_dir("Größe 2"));
        for bad in ["", ".x", "a..b", "a/b", "a\\b", " x", "x ", "a?b", "%2e"] {
            assert!(!is_safe_dir(bad), "{bad:?}");
        }
        assert!(is_safe_rel("") && is_safe_rel("A/B"));
        assert!(!is_safe_rel("A//B") && !is_safe_rel("../x") && !is_safe_rel("A/B/C/D/E"));
        assert_eq!(join_rel("", "A"), "A");
        assert_eq!(join_rel("A", "B"), "A/B");
        assert_eq!(parent_rel("A/B"), "A");
        assert_eq!(parent_rel("A"), "");
        assert_eq!(listing_url(""), LISTING_URL);
        assert_eq!(listing_url("Anime Packs/Größe"), format!("{LISTING_URL}/Anime%20Packs/Gr%C3%B6%C3%9Fe"));
    }

    #[test]
    fn files_in_folders_pass_the_url_check() {
        let body = r#"[{"name":"Rot.zip","size":9,"download_url":"https://raw.githubusercontent.com/EliaDonati/MORPHR/main/CursorPacks/Anime%20Packs/Rot.zip","type":"file"}]"#;
        let found = parse_listing(body);
        assert_eq!(found.packs.len(), 1);
        assert_eq!(found.packs[0].name, "Rot");
    }

    #[test]
    fn merge_dedups_and_sorts() {
        let all = merge(builtin(), parse_listing(LISTING).packs);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].name, "Fluids Blue");
        assert_eq!(all[1].name, "Neu Rot");
    }

    #[test]
    fn installed_check_ignores_case() {
        let p = &builtin()[0];
        assert!(is_installed(p, &["fluids blue".to_owned()]));
        assert!(!is_installed(p, &["Anderes".to_owned()]));
    }

    #[test]
    fn missing_skips_installed_packs() {
        let all = merge(builtin(), parse_listing(LISTING).packs);
        let todo = missing(&all, &["fluids blue".to_owned()]);
        assert_eq!(todo.len(), 1);
        assert_eq!(todo[0].name, "Neu Rot");
        assert!(missing(&all, &["Fluids Blue".to_owned(), "neu rot".to_owned()]).is_empty());
    }
}
