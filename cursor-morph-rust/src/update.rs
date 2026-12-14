//! Prüfung auf eine neuere MORPHR-Version über die öffentliche GitHub-API.
//!
//! - Es wird nur gelesen (zwei GET-Anfragen höchstens); es werden keine Daten gesendet.
//! - Die Anfrage läuft über das in Windows 10/11 enthaltene `curl.exe` (keine zusätzliche
//!   Bibliothek, kein eigener TLS-Code) in einem Hintergrund-Thread und blockiert nie die Oberfläche.
//! - Quelle: zuerst das neueste **Release** (`/releases/latest`), sonst das höchste **Tag**
//!   (`/tags`). Namen wie `v0.19.1` oder `0.19.1` sind gleichwertig.
//! - Dieses Modul hängt bewusst nicht an egui: Aktualisierungen der Oberfläche übernimmt der
//!   Aufrufer über einen Rückruf.

use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Repository mit den Versionen.
pub const REPO: &str = "EliaDonati/MORPHR";
/// Adresse der Release-Übersicht (Rückfall, wenn keine genauere Seite bekannt ist).
pub const RELEASES_URL: &str = "https://github.com/EliaDonati/MORPHR/releases";
/// Nur Adressen mit diesem Anfang werden im Browser geöffnet.
const REPO_URL: &str = "https://github.com/EliaDonati/MORPHR";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LatestInfo {
    /// Versionsnummer ohne führendes „v“, z. B. „0.19.1“.
    pub version: String,
    /// Seite dieser Version auf GitHub.
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateState {
    /// Noch nicht geprüft.
    Idle,
    /// Anfrage läuft.
    Checking,
    /// Installierte Version ist die neueste (oder neuer).
    UpToDate(LatestInfo),
    /// Auf GitHub gibt es eine neuere Version.
    Available(LatestInfo),
    /// Prüfung nicht möglich (Text für die Anzeige).
    Failed(String),
}

pub type Shared = Arc<Mutex<UpdateState>>;

pub fn new_shared() -> Shared {
    Arc::new(Mutex::new(UpdateState::Idle))
}

/// „v1.2.3“, „1.2“ oder „1.2.3-beta“ → [1, 2, 3]. Fehlende Teile zählen als 0, Zusätze nach
/// „-“ oder „+“ und Teile ab dem vierten werden ignoriert. Alles andere ist keine Version.
pub fn parse_version(text: &str) -> Option<[u64; 3]> {
    let text = text.trim();
    let text = text
        .strip_prefix('v')
        .or_else(|| text.strip_prefix('V'))
        .unwrap_or(text);
    let core = text.split(|c: char| c == '-' || c == '+').next().unwrap_or("");
    let mut out = [0u64; 3];
    let mut count = 0;
    for part in core.split('.') {
        if count >= 3 {
            break;
        }
        out[count] = part.parse::<u64>().ok()?;
        count += 1;
    }
    if count == 0 {
        None
    } else {
        Some(out)
    }
}

/// `true`, wenn `latest` eine höhere Version als `current` ist. Nicht lesbare Angaben → `false`.
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

/// Alle String-Werte zum Schlüssel `key` (einfaches Suchen, kein vollständiger JSON-Parser;
/// reicht für die schmalen GitHub-Antworten).
fn string_values(text: &str, key: &str) -> Vec<String> {
    let needle = format!("\"{key}\"");
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(pos) = text[from..].find(&needle) {
        let mut i = from + pos + needle.len();
        from = i;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b':' {
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'"' {
            continue;
        }
        i += 1;
        let mut value = String::new();
        let mut closed = false;
        let mut chars = text[i..].chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => {
                    closed = true;
                    break;
                }
                '\\' => match chars.next() {
                    Some('n') => value.push('\n'),
                    Some('t') => value.push('\t'),
                    Some(other) => value.push(other),
                    None => break,
                },
                other => value.push(other),
            }
        }
        if closed {
            out.push(value);
        }
    }
    out
}

fn string_value(text: &str, key: &str) -> Option<String> {
    string_values(text, key).into_iter().next()
}

/// Seite einer Version auf GitHub. Enthält der Tag-Name ungewöhnliche Zeichen, bleibt es bei
/// der Release-Übersicht.
fn tag_url(tag: &str) -> String {
    let ok = !tag.is_empty()
        && tag
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '-'));
    if ok {
        format!("{RELEASES_URL}/tag/{tag}")
    } else {
        RELEASES_URL.to_owned()
    }
}

fn info_for_tag(tag: &str) -> Option<LatestInfo> {
    parse_version(tag)?;
    let version = tag.trim().trim_start_matches(|c: char| c == 'v' || c == 'V').to_owned();
    Some(LatestInfo { version, url: tag_url(tag.trim()) })
}

/// Antwort von `/releases/latest` → neueste Version.
pub fn parse_latest_release(body: &str) -> Option<LatestInfo> {
    info_for_tag(&string_value(body, "tag_name")?)
}

/// Antwort von `/tags` → höchste Version (die Reihenfolge der Antwort ist nicht garantiert).
pub fn pick_newest_tag(body: &str) -> Option<LatestInfo> {
    string_values(body, "name")
        .into_iter()
        .filter_map(|tag| parse_version(&tag).map(|v| (v, tag)))
        .max_by_key(|(v, tag)| (*v, !tag.contains('-')))
        .and_then(|(_, tag)| info_for_tag(&tag))
}

/// Verständliche Meldung, wenn GitHub keine Versionsnummer geliefert hat.
fn explain(body: &str) -> String {
    match string_value(body, "message") {
        Some(m) if m.to_lowercase().contains("rate limit") => {
            "GitHub-Anfragelimit erreicht – bitte später erneut versuchen.".to_owned()
        }
        Some(m) if m == "Not Found" => {
            "Auf GitHub wurde kein Release oder Tag gefunden (Repository privat oder noch leer?)."
                .to_owned()
        }
        Some(m) => format!("GitHub meldet: {m}"),
        None => "Auf GitHub gibt es kein Release oder Tag mit einer Versionsnummer (z. B. v0.19.1)."
            .to_owned(),
    }
}

/// Ergebnis → Zustand für die Anzeige.
pub fn classify(current: &str, latest: LatestInfo) -> UpdateState {
    if is_newer(&latest.version, current) {
        UpdateState::Available(latest)
    } else {
        UpdateState::UpToDate(latest)
    }
}

#[cfg(windows)]
fn fetch(url: &str, agent: &str) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    // Vollen Pfad nehmen, damit keine gleichnamige Datei aus dem Suchpfad gestartet wird.
    let system = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_owned());
    let full = std::path::Path::new(&system).join("System32").join("curl.exe");
    let program = if full.is_file() { full } else { std::path::PathBuf::from("curl.exe") };
    let output = Command::new(program)
        .arg("--silent")
        .arg("--show-error")
        .arg("--location")
        .arg("--max-time")
        .arg("10")
        .arg("--header")
        .arg(format!("User-Agent: {agent}"))
        .arg("--header")
        .arg("Accept: application/vnd.github+json")
        .arg(url)
        .stdin(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("curl.exe lässt sich nicht starten ({e})"))?;
    if !output.status.success() {
        let text = String::from_utf8_lossy(&output.stderr);
        let line = text.lines().next().unwrap_or("").trim();
        return Err(if line.is_empty() {
            "keine Verbindung zu GitHub".to_owned()
        } else {
            format!("keine Verbindung zu GitHub ({line})")
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(not(windows))]
fn fetch(_url: &str, _agent: &str) -> Result<String, String> {
    Err("Update-Prüfung gibt es nur unter Windows".to_owned())
}

/// Fragt GitHub nach der neuesten Version (blockiert, höchstens ca. 20 s; nur im Hintergrund aufrufen).
pub fn check(current: &str) -> Result<LatestInfo, String> {
    let agent = format!("MORPHR/{current}");
    let api = format!("https://api.github.com/repos/{REPO}");
    let release = fetch(&format!("{api}/releases/latest"), &agent)?;
    if let Some(info) = parse_latest_release(&release) {
        return Ok(info);
    }
    let tags = fetch(&format!("{api}/tags?per_page=100"), &agent)?;
    if let Some(info) = pick_newest_tag(&tags) {
        return Ok(info);
    }
    // Bei Limit oder anderem Fehler steht die Meldung meist schon in der ersten Antwort.
    if string_value(&tags, "message").is_some() {
        Err(explain(&tags))
    } else {
        Err(explain(&release))
    }
}

/// Startet die Prüfung in einem Hintergrund-Thread. `repaint` wird nach Abschluss aufgerufen
/// (z. B. `ctx.request_repaint()`), `delay_ms` verschiebt den Start (nicht gegen das Laden
/// konkurrieren). Läuft schon eine Prüfung, passiert nichts.
pub fn start_check<F>(shared: &Shared, current: &'static str, delay_ms: u64, repaint: F)
where
    F: Fn() + Send + 'static,
{
    match shared.lock() {
        Ok(mut state) => {
            if *state == UpdateState::Checking {
                return;
            }
            *state = UpdateState::Checking;
        }
        Err(_) => return,
    }
    let worker = Arc::clone(shared);
    let spawned = std::thread::Builder::new().name("morphr-update-check".to_owned()).spawn(move || {
        if delay_ms > 0 {
            std::thread::sleep(Duration::from_millis(delay_ms));
        }
        let next = match check(current) {
            Ok(info) => classify(current, info),
            Err(message) => UpdateState::Failed(message),
        };
        if let Ok(mut state) = worker.lock() {
            *state = next;
        }
        repaint();
    });
    if spawned.is_err() {
        if let Ok(mut state) = shared.lock() {
            *state = UpdateState::Failed("Hintergrund-Thread konnte nicht gestartet werden".to_owned());
        }
    }
}

/// Öffnet eine Seite dieses Repositorys im Standardbrowser (andere Adressen werden ignoriert).
pub fn open_url(url: &str) {
    if !url.starts_with(REPO_URL) {
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("explorer.exe")
            .arg(url)
            .creation_flags(0x0800_0000)
            .spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_parse_and_compare() {
        assert_eq!(parse_version("v0.19.1"), Some([0, 19, 1]));
        assert_eq!(parse_version(" V1.2 "), Some([1, 2, 0]));
        assert_eq!(parse_version("2"), Some([2, 0, 0]));
        assert_eq!(parse_version("1.2.3-beta.1"), Some([1, 2, 3]));
        assert_eq!(parse_version("1.2.3.4"), Some([1, 2, 3]));
        assert_eq!(parse_version("latest"), None);
        assert_eq!(parse_version(""), None);
        assert_eq!(parse_version("v"), None);
        assert!(is_newer("v0.19.1", "0.19.0"));
        assert!(is_newer("0.20.0", "0.19.9"));
        assert!(is_newer("1.0.0", "0.99.99"));
        assert!(is_newer("0.19.10", "0.19.9"));
        assert!(!is_newer("0.19.0", "0.19.0"));
        assert!(!is_newer("0.18.9", "0.19.0"));
        assert!(!is_newer("kaputt", "0.19.0"));
    }

    #[test]
    fn latest_release_is_read_from_json() {
        let body = r#"{"url":"x","html_url":"https://github.com/EliaDonati/MORPHR/releases/tag/v0.19.1",
            "tag_name": "v0.19.1","name":"MORPHR 0.19.1","body":"Funken \"neu\""}"#;
        let info = parse_latest_release(body).unwrap();
        assert_eq!(info.version, "0.19.1");
        assert_eq!(info.url, "https://github.com/EliaDonati/MORPHR/releases/tag/v0.19.1");
        assert!(parse_latest_release(r#"{"message":"Not Found"}"#).is_none());
        assert!(parse_latest_release(r#"{"tag_name":"nightly"}"#).is_none());
    }

    #[test]
    fn newest_tag_wins_regardless_of_order() {
        let body = r#"[{"name":"v0.18.3","commit":{"sha":"a"}},{"name":"nightly"},
            {"name":"v0.19.0","commit":{"sha":"b"}},{"name":"v0.9.0"},{"name":"v0.19.0-rc1"}]"#;
        let info = pick_newest_tag(body).unwrap();
        assert_eq!(info.version, "0.19.0");
        assert!(info.url.ends_with("/tag/v0.19.0"));
        assert!(pick_newest_tag("[]").is_none());
        assert!(pick_newest_tag(r#"[{"name":"foo"}]"#).is_none());
    }

    #[test]
    fn odd_tag_names_fall_back_to_overview_and_urls_are_restricted() {
        assert_eq!(tag_url("v1.0.0"), format!("{RELEASES_URL}/tag/v1.0.0"));
        assert_eq!(tag_url("v1 0"), RELEASES_URL);
        assert_eq!(tag_url("v1/../x"), RELEASES_URL);
        assert_eq!(tag_url(""), RELEASES_URL);
        // Fremde Adressen werden nie geöffnet (kein Absturz, kein Start).
        open_url("https://example.com/");
        open_url("calc.exe");
    }

    #[test]
    fn classify_and_messages() {
        let info = LatestInfo { version: "0.19.1".into(), url: RELEASES_URL.into() };
        assert_eq!(classify("0.19.0", info.clone()), UpdateState::Available(info.clone()));
        assert_eq!(classify("0.19.1", info.clone()), UpdateState::UpToDate(info.clone()));
        assert_eq!(classify("0.20.0", info.clone()), UpdateState::UpToDate(info));
        assert!(explain(r#"{"message":"API rate limit exceeded for 1.2.3.4"}"#).contains("Anfragelimit"));
        assert!(explain(r#"{"message":"Not Found"}"#).contains("kein Release"));
        assert!(explain(r#"{"message":"Bad credentials"}"#).contains("Bad credentials"));
        assert!(explain("[]").contains("Versionsnummer"));
    }

    #[test]
    fn string_values_handles_escapes_and_whitespace() {
        let body = "{ \"a\" :  \"x\\\"y\" , \"a\":\"z\", \"b\": 5, \"a\": \"offen";
        assert_eq!(string_values(body, "a"), vec!["x\"y".to_owned(), "z".to_owned()]);
        assert_eq!(string_value(body, "b"), None);
    }

    #[test]
    fn start_check_is_not_reentrant_while_checking() {
        let shared = new_shared();
        *shared.lock().unwrap() = UpdateState::Checking;
        start_check(&shared, "0.0.0", 0, || {});
        assert_eq!(*shared.lock().unwrap(), UpdateState::Checking);
    }
}
