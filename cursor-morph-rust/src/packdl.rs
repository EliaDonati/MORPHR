//! Cursor-Pakete aus dem GitHub-Ordner `CursorPacks` herunterladen.
//!
//! - Die Pakete stecken nicht im Installer, sondern liegen im Repository unter `CursorPacks/`.
//! - Immer bekannt (eingebaut): „Fluids Blue“. Weitere ZIPs im Ordner findet „Weitere Pakete
//!   suchen“ über die GitHub-Ordnerliste (nur lesend, es werden keine Daten gesendet).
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
/// `download_url` (bei Ordnern `null`).
pub fn parse_listing(body: &str) -> Vec<OnlinePack> {
    let key = "\"download_url\"";
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(pos) = body[from..].find(key) {
        let end = from + pos;
        let chunk = &body[from..end];
        let tail = &body[end + key.len()..];
        from = end + key.len();
        let url = quoted_after_colon(tail);
        // `name` des Eintrags = letztes `"name"` vor `download_url`.
        let name = chunk.rfind("\"name\"").and_then(|i| quoted_after_colon(&chunk[i + 6..]));
        let size = chunk.rfind("\"size\"").and_then(|i| {
            let rest = chunk[i + 6..].trim_start().strip_prefix(':')?.trim_start();
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            digits.parse::<u64>().ok()
        });
        let (Some(file), Some(url)) = (name, url) else { continue };
        if !is_safe_file(&file) || !is_safe_url(&url) || !url.ends_with(&file) {
            continue;
        }
        out.push(OnlinePack { name: display_name(&file), file, url, size });
        if out.len() >= 50 {
            break;
        }
    }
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

/// Fragt die Ordnerliste ab (blockiert, nur im Hintergrund aufrufen).
pub fn fetch_listing(current: &str) -> Result<Vec<OnlinePack>, String> {
    let body = crate::update::fetch(LISTING_URL, &format!("MORPHR/{current}"))?;
    let found = parse_listing(&body);
    if found.is_empty() {
        let message = body.lines().find(|l| l.contains("\"message\"")).unwrap_or("").trim();
        if message.is_empty() {
            return Err("Im Ordner CursorPacks wurden keine Pakete gefunden.".to_owned());
        }
        return Err(format!("GitHub antwortet: {}", message.trim_end_matches(',')));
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
{"name":"sub","size":0,"download_url":null,"type":"dir"}
]"#;

    #[test]
    fn listing_is_parsed_and_filtered() {
        let found = parse_listing(LISTING);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].file, "CursorPackFluidsBlue.zip");
        assert_eq!(found[0].size, Some(18585458));
        assert_eq!(found[1].name, "Neu Rot");
        assert_eq!(found[1].size, Some(1234));
        assert!(parse_listing("{\"message\":\"rate limit\"}").is_empty());
    }

    #[test]
    fn merge_dedups_and_sorts() {
        let all = merge(builtin(), parse_listing(LISTING));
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
}
