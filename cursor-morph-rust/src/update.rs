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
    /// Setup-Datei des Releases (nur wenn das Release eine passende `.exe` enthält).
    pub asset: Option<Asset>,
}

/// Eine am Release angehängte Datei.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    /// `browser_download_url` (beginnt immer mit [`ASSET_PREFIX`]).
    pub url: String,
    pub size: Option<u64>,
    /// SHA-256 in Kleinbuchstaben, falls GitHub es angibt (`"digest": "sha256:…"`).
    pub sha256: Option<String>,
}

/// Nur Dateien aus den Releases dieses Repositorys werden heruntergeladen.
pub const ASSET_PREFIX: &str = "https://github.com/EliaDonati/MORPHR/releases/download/";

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
    Some(LatestInfo { version, url: tag_url(tag.trim()), asset: None })
}

/// Antwort von `/releases/latest` → neueste Version.
pub fn parse_latest_release(body: &str) -> Option<LatestInfo> {
    let mut info = info_for_tag(&string_value(body, "tag_name")?)?;
    info.asset = pick_installer(&parse_assets(body));
    Some(info)
}

/// Letzte Zahl zum Schlüssel (z. B. `"size": 123`).
fn number_value(text: &str, key: &str) -> Option<u64> {
    let needle = format!("\"{key}\"");
    let mut result = None;
    let mut from = 0;
    while let Some(pos) = text[from..].find(&needle) {
        let i = from + pos + needle.len();
        from = i;
        let rest = text[i..].trim_start();
        let Some(rest) = rest.strip_prefix(':') else { continue };
        let rest = rest.trim_start();
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(n) = digits.parse::<u64>() {
            result = Some(n);
        }
    }
    result
}

/// Die Dateien aus `"assets": [ … ]` einer Release-Antwort. GitHub schreibt pro Datei erst
/// `name`, `size`, `digest` und zuletzt `browser_download_url`.
pub fn parse_assets(body: &str) -> Vec<Asset> {
    let Some(start) = body.find("\"assets\"") else { return Vec::new() };
    let segment = &body[start..];
    let segment = segment.split("\"tarball_url\"").next().unwrap_or(segment);
    let key = "\"browser_download_url\"";
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(pos) = segment[from..].find(key) {
        let end = from + pos;
        let chunk = &segment[from..end];
        let url = string_value(&segment[end..], "browser_download_url");
        let name = string_values(chunk, "name").pop();
        if let (Some(name), Some(url)) = (name, url) {
            let sha256 = string_values(chunk, "digest")
                .pop()
                .and_then(|d| d.strip_prefix("sha256:").map(|h| h.to_ascii_lowercase()))
                .filter(|h| h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit()));
            out.push(Asset { name, url, size: number_value(chunk, "size"), sha256 });
        }
        from = end + key.len();
    }
    out
}

/// Wählt die Setup-Datei: eine `.exe` aus den Releases dieses Repositorys, bevorzugt mit
/// „setup“ oder „installer“ im Namen; sonst nur, wenn es genau eine `.exe` gibt.
pub fn pick_installer(assets: &[Asset]) -> Option<Asset> {
    let exes: Vec<&Asset> = assets
        .iter()
        .filter(|a| a.name.to_ascii_lowercase().ends_with(".exe") && a.url.starts_with(ASSET_PREFIX))
        .collect();
    exes.iter()
        .find(|a| {
            let n = a.name.to_ascii_lowercase();
            n.contains("setup") || n.contains("installer")
        })
        .copied()
        .or(if exes.len() == 1 { Some(exes[0]) } else { None })
        .cloned()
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
pub(crate) fn fetch(url: &str, agent: &str) -> Result<String, String> {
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
pub(crate) fn fetch(_url: &str, _agent: &str) -> Result<String, String> {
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

// ---------------------------------------------------------------------------------------------
// Update herunterladen und installieren
// ---------------------------------------------------------------------------------------------

/// Fortschritt der Installation eines Updates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallState {
    Idle,
    /// Download läuft (`total` unbekannt, wenn GitHub keine Größe angegeben hat).
    Downloading { done: u64, total: Option<u64> },
    /// Das Setup wurde gestartet (läuft still, beendet MORPHR und startet es danach neu).
    Started,
    Failed(String),
}

pub type InstallShared = Arc<Mutex<InstallState>>;

pub fn new_install_shared() -> InstallShared {
    Arc::new(Mutex::new(InstallState::Idle))
}

/// SHA-256 (FIPS 180-4), um die heruntergeladene Datei mit der Angabe von GitHub zu vergleichen.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());
    for block in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, v) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(v);
        }
    }
    h.iter().map(|v| format!("{v:08x}")).collect()
}

/// Prüft eine heruntergeladene Datei: Größe, „MZ“-Kopf einer Windows-Programmdatei, SHA-256.
pub fn verify_download(data: &[u8], asset: &Asset) -> Result<(), String> {
    if let Some(size) = asset.size {
        if data.len() as u64 != size {
            return Err(format!(
                "Die Datei ist unvollständig ({} von {} Bytes).",
                data.len(),
                size
            ));
        }
    }
    if data.len() < 1024 || &data[..2] != b"MZ" {
        return Err("Die heruntergeladene Datei ist keine Windows-Programmdatei.".to_owned());
    }
    if let Some(expected) = &asset.sha256 {
        if &sha256_hex(data) != expected {
            return Err("Die Prüfsumme (SHA-256) stimmt nicht mit GitHub überein.".to_owned());
        }
    }
    Ok(())
}

fn set_install(shared: &InstallShared, state: InstallState) {
    if let Ok(mut guard) = shared.lock() {
        *guard = state;
    }
}

/// Lädt das Setup des Releases herunter, prüft es und startet es still (`/S`). Das Setup fragt
/// Windows nach Administratorrechten, beendet MORPHR, ersetzt die Dateien und startet MORPHR
/// danach wieder. Läuft in einem Hintergrund-Thread; läuft schon ein Update, passiert nichts.
pub fn start_install<F>(shared: &InstallShared, asset: Asset, version: &str, repaint: F)
where
    F: Fn() + Send + 'static,
{
    {
        let Ok(mut guard) = shared.lock() else { return };
        if matches!(*guard, InstallState::Downloading { .. }) {
            return;
        }
        *guard = InstallState::Downloading { done: 0, total: asset.size };
    }
    let shared_thread = Arc::clone(shared);
    let version: String = version
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
        .collect();
    let spawned = std::thread::Builder::new().name("morphr-update-install".to_owned()).spawn(move || {
        let result = download_and_launch(&shared_thread, &asset, &version, &repaint);
        match result {
            Ok(()) => set_install(&shared_thread, InstallState::Started),
            Err(message) => set_install(&shared_thread, InstallState::Failed(message)),
        }
        repaint();
    });
    if spawned.is_err() {
        set_install(shared, InstallState::Failed("Hintergrund-Thread konnte nicht gestartet werden".to_owned()));
    }
}

#[cfg(windows)]
fn download_and_launch(
    shared: &InstallShared,
    asset: &Asset,
    version: &str,
    repaint: &dyn Fn(),
) -> Result<(), String> {
    use std::io::Read;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    if !asset.url.starts_with(ASSET_PREFIX) {
        return Err("Unerwartete Download-Adresse.".to_owned());
    }
    let dir = std::env::temp_dir().join("MORPHR-Update");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Temp-Ordner nicht beschreibbar ({e})"))?;
    let file = dir.join(format!("MORPHR-Setup-{version}.exe"));

    let system = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_owned());
    let curl = std::path::Path::new(&system).join("System32").join("curl.exe");
    let program = if curl.is_file() { curl } else { std::path::PathBuf::from("curl.exe") };
    let mut child = Command::new(program)
        .args(["--fail", "--silent", "--show-error", "--location", "--max-time", "900", "--header"])
        .arg(format!("User-Agent: MORPHR/{}", env!("CARGO_PKG_VERSION")))
        .arg("--output")
        .arg(&file)
        .arg(&asset.url)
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
                let done = std::fs::metadata(&file).map(|m| m.len()).unwrap_or(0);
                set_install(shared, InstallState::Downloading { done, total: asset.size });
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
        let line = text.lines().next().unwrap_or("").trim().to_owned();
        let _ = std::fs::remove_file(&file);
        return Err(if line.is_empty() { "Download fehlgeschlagen.".to_owned() } else { format!("Download fehlgeschlagen ({line})") });
    }
    let data = std::fs::read(&file).map_err(|e| format!("Heruntergeladene Datei nicht lesbar ({e})"))?;
    if let Err(message) = verify_download(&data, asset) {
        let _ = std::fs::remove_file(&file);
        return Err(message);
    }
    drop(data);
    launch_installer(&file)
}

#[cfg(not(windows))]
fn download_and_launch(_: &InstallShared, _: &Asset, _: &str, _: &dyn Fn()) -> Result<(), String> {
    Err("Updates installieren geht nur unter Windows".to_owned())
}

/// Startet das Setup mit `/S` über `ShellExecuteW`. Das Setup verlangt Administratorrechte; Windows
/// zeigt dazu die übliche Rückfrage. Lehnt der Nutzer ab, kommt ein Fehlercode ≤ 32 zurück.
#[cfg(windows)]
fn launch_installer(path: &std::path::Path) -> Result<(), String> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: *mut c_void,
            operation: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show: i32,
        ) -> isize;
    }
    fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
    }
    let operation = wide(std::ffi::OsStr::new("open"));
    let file = wide(path.as_os_str());
    let parameters = wide(std::ffi::OsStr::new("/S"));
    let directory = wide(path.parent().map(|p| p.as_os_str()).unwrap_or_default());
    let code = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            file.as_ptr(),
            parameters.as_ptr(),
            directory.as_ptr(),
            1,
        )
    };
    if code > 32 {
        Ok(())
    } else if code == 5 {
        Err("Die Rückfrage von Windows (Administratorrechte) wurde abgelehnt.".to_owned())
    } else {
        Err(format!("Das Setup konnte nicht gestartet werden (Windows-Code {code})."))
    }
}

/// Merkzettel „Live-Morph war vor dem Update an“: Inhalt = Unix-Sekunden des Setup-Starts.
/// Nach dem Neustart gilt er nur, wenn er höchstens 15 Minuten alt ist (sonst ein Rest eines
/// abgebrochenen Updates).
pub fn resume_marker_is_fresh(content: &str, now_secs: u64) -> bool {
    match content.trim().parse::<u64>() {
        Ok(written) => written <= now_secs.saturating_add(60) && now_secs.saturating_sub(written) <= 15 * 60,
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resume_marker_expires() {
        assert!(resume_marker_is_fresh("1000", 1000));
        assert!(resume_marker_is_fresh(" 1000\n", 1000 + 14 * 60));
        assert!(!resume_marker_is_fresh("1000", 1000 + 16 * 60));
        assert!(!resume_marker_is_fresh("", 1000));
        assert!(!resume_marker_is_fresh("abc", 1000));
        // Uhr minimal zurückgestellt: noch gültig; weit in der Zukunft: ungültig.
        assert!(resume_marker_is_fresh("1030", 1000));
        assert!(!resume_marker_is_fresh("9999999", 1000));
    }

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
        let info = LatestInfo { version: "0.19.1".into(), url: RELEASES_URL.into(), asset: None };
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
    #[test]
    fn assets_are_read_and_installer_is_picked() {
        let body = r#"{"tag_name":"v0.21.0","name":"MORPHR 0.21.0","assets":[
          {"url":"https://api.github.com/x/1","id":1,"name":"MORPHR-Setup-0.21.0.exe","label":null,
           "uploader":{"login":"EliaDonati"},"content_type":"application/octet-stream","state":"uploaded",
           "size":3057931,"digest":"sha256:BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD",
           "download_count":0,"browser_download_url":"https://github.com/EliaDonati/MORPHR/releases/download/v0.21.0/MORPHR-Setup-0.21.0.exe"},
          {"id":2,"name":"notes.txt","size":10,"browser_download_url":"https://github.com/EliaDonati/MORPHR/releases/download/v0.21.0/notes.txt"}],
          "tarball_url":"https://api.github.com/t","body":"size 5"}"#;
        let info = parse_latest_release(body).unwrap();
        assert_eq!(info.version, "0.21.0");
        let asset = info.asset.unwrap();
        assert_eq!(asset.name, "MORPHR-Setup-0.21.0.exe");
        assert_eq!(asset.size, Some(3057931));
        assert_eq!(
            asset.sha256.as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
        assert_eq!(parse_assets(body).len(), 2);
    }

    #[test]
    fn foreign_or_missing_assets_are_not_installable() {
        let foreign = r#"{"tag_name":"v1.0.0","assets":[{"name":"MORPHR-Setup.exe","size":5,
          "browser_download_url":"https://evil.example/MORPHR-Setup.exe"}]}"#;
        assert!(parse_latest_release(foreign).unwrap().asset.is_none());
        assert!(parse_latest_release(r#"{"tag_name":"v1.0.0","assets":[]}"#).unwrap().asset.is_none());
        let two = r#"{"tag_name":"v1.0.0","assets":[
          {"name":"a.exe","browser_download_url":"https://github.com/EliaDonati/MORPHR/releases/download/v1.0.0/a.exe"},
          {"name":"b.exe","browser_download_url":"https://github.com/EliaDonati/MORPHR/releases/download/v1.0.0/b.exe"}]}"#;
        assert!(parse_latest_release(two).unwrap().asset.is_none());
    }

    #[test]
    fn sha256_matches_known_vectors_and_verification_works() {
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        let long = vec![b'a'; 1000];
        assert_eq!(sha256_hex(&long), "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3");
        let mut exe = vec![0u8; 2048];
        exe[0] = b'M';
        exe[1] = b'Z';
        let good = Asset { name: "x.exe".into(), url: ASSET_PREFIX.into(), size: Some(2048), sha256: Some(sha256_hex(&exe)) };
        assert!(verify_download(&exe, &good).is_ok());
        let bad_size = Asset { size: Some(10), ..good.clone() };
        assert!(verify_download(&exe, &bad_size).is_err());
        let bad_hash = Asset { sha256: Some("0".repeat(64)), ..good.clone() };
        assert!(verify_download(&exe, &bad_hash).is_err());
        let mut html = exe.clone();
        html[0] = b'<';
        assert!(verify_download(&html, &Asset { sha256: None, ..good }).is_err());
    }

}
