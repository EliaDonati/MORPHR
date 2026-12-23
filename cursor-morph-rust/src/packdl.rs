//! Cursor-Pakete aus dem GitHub-Ordner `CursorPacks` herunterladen.
//!
//! - Die Pakete stecken nicht im Installer, sondern liegen im Repository unter `CursorPacks/`.
//! - Immer bekannt (eingebaut): „Fluids Blue“. Weitere ZIPs und **Unterordner** findet die App beim
//!   Öffnen des Tabs „Pakete“ über die GitHub-Ordnerliste (nur lesend, es werden keine Daten gesendet).
//!   Ein Unterordner von `CursorPacks` erscheint in der App als Filter (eine Anfrage pro Ordner).
//! - Geladen wird nur von `raw.githubusercontent.com/EliaDonati/MORPHR/` mit einem sicheren
//!   Dateinamen (`*.zip`, nur Buchstaben, Ziffern, `.`, `_`, `-`). Der Download läuft über das in
//!   Windows enthaltene `curl.exe` in einem Hintergrund-Thread.
//! - Qualitäten: `Name_64x64.zip`, `Name_128x128.zip`, `Name_256x256.zip` gehören zu einem Eintrag
//!   (`group_packs`). In der Bibliothek heißt die Datei „Name 128x128“, damit sich Qualitäten nicht
//!   überschreiben. Dateien ohne `_NxN` bleiben einzelne Einträge (wie „Fluids Blue“).
//! - Vorschau vor dem Download: die App lädt die kleinste Fassung kurz in den Temp-Ordner, macht
//!   Vorschaubilder daraus und löscht das ZIP sofort wieder (nur im Speicher, nichts bleibt liegen).
//! - Reine `std`-Logik ohne egui (darum auf jedem System testbar, außer dem Download selbst).

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::AtomicU64;
use std::sync::Arc;

/// Nur Adressen mit diesem Anfang werden heruntergeladen.
pub const RAW_PREFIX: &str = "https://raw.githubusercontent.com/EliaDonati/MORPHR/";
/// Ordnerliste des Repositorys (GitHub-API).
pub const LISTING_URL: &str = "https://api.github.com/repos/EliaDonati/MORPHR/contents/CursorPacks";
/// Obergrenze für ein Paket (Schutz vor Fehlern).
pub const MAX_BYTES: u64 = 400 * 1024 * 1024;
/// Obergrenze für das kleine ZIP, das nur für die Vorschau geladen wird.
pub const MAX_PREVIEW_BYTES: u64 = 40 * 1024 * 1024;
/// Vorschau wird von selbst nur bis zu dieser Größe geladen; größere erst auf Klick.
pub const AUTO_PREVIEW_BYTES: u64 = 8 * 1024 * 1024;
// Qualitäten stehen im Dateinamen: `Name_64x64.zip`, `Name_128x128.zip`, `Name_256x256.zip` (siehe `split_quality`).
/// Vorauswahl, wenn noch nichts gewählt wurde.
pub const DEFAULT_QUALITY: u32 = 128;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnlinePack {
    /// Anzeigename, zugleich Name in der Bibliothek (z. B. „Fluids Blue“).
    pub name: String,
    /// Dateiname im Ordner `CursorPacks` (z. B. `CursorPackFluidsBlue.zip`).
    pub file: String,
    pub url: String,
    pub size: Option<u64>,
    /// Kantenlänge aus dem Dateinamen (`Name_128x128.zip` → 128). `None` = Datei ohne Angabe.
    pub pixels: Option<u32>,
}

impl OnlinePack {
    /// Name in der Bibliothek: mit Qualität („Fluids Blue 128x128“), damit sich mehrere
    /// Qualitäten desselben Pakets nicht überschreiben.
    pub fn library_name(&self) -> String {
        match self.pixels {
            Some(p) => format!("{} {p}x{p}", self.name),
            None => self.name.clone(),
        }
    }
}

/// Ein Paket mit allen Qualitäten, die es auf GitHub gibt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackGroup {
    pub name: String,
    /// Aufsteigend nach Kantenlänge (Dateien ohne Angabe zuletzt).
    pub variants: Vec<OnlinePack>,
}

impl PackGroup {
    /// Die Fassung, die der gewünschten Kantenlänge am nächsten kommt (bei Gleichstand die kleinere).
    pub fn pick(&self, wanted: u32) -> &OnlinePack {
        self.variants
            .iter()
            .min_by_key(|v| v.pixels.map_or(u32::MAX, |p| p.abs_diff(wanted)))
            .unwrap_or(&self.variants[0])
    }

    /// Die kleinste Fassung: sie wird für die Vorschau geladen (wenig Daten).
    pub fn preview_variant(&self) -> &OnlinePack {
        self.variants
            .iter()
            .min_by_key(|v| v.size.unwrap_or(u64::MAX))
            .unwrap_or(&self.variants[0])
    }

    /// Gibt es mehr als eine Qualität zur Auswahl?
    pub fn has_choice(&self) -> bool {
        self.variants.iter().filter(|v| v.pixels.is_some()).count() > 1
    }

    pub fn is_installed(&self, installed: &[String]) -> bool {
        self.variants.iter().any(|v| is_installed(v, installed))
    }
}

/// Fasst Dateien gleichen Namens (nur die Qualität unterscheidet sich) zu einem Eintrag zusammen.
pub fn group_packs(packs: &[OnlinePack]) -> Vec<PackGroup> {
    let mut groups: Vec<PackGroup> = Vec::new();
    for pack in packs {
        match groups.iter_mut().find(|g| g.name.eq_ignore_ascii_case(&pack.name)) {
            Some(group) => group.variants.push(pack.clone()),
            None => groups.push(PackGroup { name: pack.name.clone(), variants: vec![pack.clone()] }),
        }
    }
    for group in &mut groups {
        group.variants.sort_by_key(|v| v.pixels.unwrap_or(u32::MAX));
    }
    groups.sort_by_key(|g| g.name.to_lowercase());
    groups
}

/// „128“ → „128×128“.
pub fn quality_label(pixels: u32) -> String {
    format!("{pixels}×{pixels}")
}

/// Trennt `Name_128x128` in (`Name`, `Some(128)`). Ohne gültige Angabe bleibt der Name ganz.
/// Gültig: gleiche Zahl links und rechts des `x`, 16 bis 1024.
pub fn split_quality(stem: &str) -> (&str, Option<u32>) {
    let Some((base, tail)) = stem.rsplit_once('_') else {
        return (stem, None);
    };
    let lower = tail.to_ascii_lowercase();
    let Some((a, b)) = lower.split_once('x') else {
        return (stem, None);
    };
    match (a.parse::<u32>(), b.parse::<u32>()) {
        (Ok(a), Ok(b)) if a == b && (16..=1024).contains(&a) && !base.is_empty() => (base, Some(a)),
        _ => (stem, None),
    }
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
    /// Zusätzliche Filter aus `CursorPacks/filters.txt` (nur in der obersten Ebene).
    pub tags: Tags,
}

/// Paket-Schlüssel (siehe `tag_key`) → Filternamen.
pub type Tags = HashMap<String, Vec<String>>;

/// „CursorPackAbyssGlow.zip“, „AbyssGlow“ und „Abyss Glow“ → „abyssglow“.
pub fn tag_key(name: &str) -> String {
    let name = name.trim().to_lowercase();
    let stem = name.strip_suffix(".zip").unwrap_or(&name);
    let stem = split_quality(stem).0;
    let stem = stem.strip_prefix("cursorpack").unwrap_or(stem);
    stem.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Liest `filters.txt`: pro Zeile `Paket: Filter, Filter`. Zeilen mit `#` sind Kommentare.
pub fn parse_filters(text: &str) -> Tags {
    let mut out = Tags::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        if line.trim_start().starts_with('#') {
            continue;
        }
        let Some((pack, list)) = line.split_once(':') else { continue };
        let tags = out.entry(tag_key(pack)).or_default();
        for tag in list.split(',').map(str::trim).filter(|t| !t.is_empty()) {
            if !tags.iter().any(|t| t == tag) {
                tags.push(tag.to_owned());
            }
        }
    }
    out
}

/// Gehört der Eintrag zum Filter? `""` = alle, `#Name` = Filter aus `filters.txt`, sonst Ordner.
pub fn in_filter(entry: &CatalogEntry, tags: &Tags, filter: &str) -> bool {
    if let Some(tag) = filter.strip_prefix('#') {
        tags.get(&tag_key(&entry.group.name)).is_some_and(|list| list.iter().any(|t| t == tag))
    } else {
        filter.is_empty() || entry.folder == filter
    }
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
        pixels: None,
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
    let stem = split_quality(stem).0;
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
            let stem = file.rsplit_once('.').map_or(file.as_str(), |(s, _)| s);
            let pixels = split_quality(stem).1;
            out.packs.push(OnlinePack { name: display_name(&file), file, url, size, pixels });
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

/// Ist genau diese Fassung (Name + Qualität) schon in der Bibliothek? (`installed` = Namen aus `list_packs`.)
pub fn is_installed(pack: &OnlinePack, installed: &[String]) -> bool {
    let name = pack.library_name();
    installed.iter().any(|n| n.eq_ignore_ascii_case(&name))
}

/// Für „Alle installieren“: von jedem Paket, von dem noch keine Qualität in der Bibliothek ist,
/// die Fassung, die `wanted` am nächsten kommt.
pub fn missing(groups: &[PackGroup], installed: &[String], wanted: u32) -> Vec<OnlinePack> {
    groups.iter().filter(|g| !g.is_installed(installed)).map(|g| g.pick(wanted).clone()).collect()
}

/// Ein Eintrag im Download-Fenster: Paket plus der oberste Ordner, aus dem es stammt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogEntry {
    /// Ordnername direkt unter `CursorPacks` (leer = liegt ohne Ordner dort). Dient als Filter.
    pub folder: String,
    pub group: PackGroup,
}

/// Alle bekannten Ordnerpfade, von oben nach unten (auch noch nicht geladene).
fn known_dirs(listings: &HashMap<String, Listing>) -> Vec<String> {
    let mut all = vec![String::new()];
    let mut i = 0;
    while i < all.len() {
        if let Some(listing) = listings.get(&all[i]) {
            let children: Vec<String> = listing
                .dirs
                .iter()
                .map(|d| join_rel(&all[i], &d.name))
                .filter(|rel| is_safe_rel(rel))
                .collect();
            all.extend(children);
        }
        i += 1;
    }
    all
}

/// Oberster Ordner eines Pfads („Anime/Neu“ → „Anime“).
pub fn top_folder(rel: &str) -> &str {
    rel.split('/').next().unwrap_or("")
}

/// Nächster Ordner, der noch geladen werden muss. Der Ordner des gewählten Filters kommt zuerst,
/// fehlgeschlagene werden nicht von selbst wiederholt.
pub fn next_unloaded(listings: &HashMap<String, Listing>, failed: &HashSet<String>, filter: &str) -> Option<String> {
    let open: Vec<String> = known_dirs(listings)
        .into_iter()
        .filter(|rel| !listings.contains_key(rel) && !failed.contains(rel))
        .collect();
    open.iter().find(|rel| top_folder(rel) == filter).or_else(|| open.first()).cloned()
}

/// Alle Pakete aus allen geladenen Ordnern, alphabetisch. Qualitäten werden je Ordner gebündelt.
pub fn catalog(listings: &HashMap<String, Listing>) -> Vec<CatalogEntry> {
    let mut out = Vec::new();
    for rel in known_dirs(listings) {
        let Some(listing) = listings.get(&rel) else { continue };
        let folder = top_folder(&rel);
        out.extend(group_packs(&listing.packs).into_iter().map(|group| CatalogEntry { folder: folder.to_owned(), group }));
    }
    // Der eingebaute Eintrag entfällt, wenn dieselbe Datei inzwischen in einem Ordner liegt.
    let in_folders: HashSet<String> = out
        .iter()
        .filter(|e| !e.folder.is_empty())
        .flat_map(|e| e.group.variants.iter().map(|v| v.file.to_lowercase()))
        .collect();
    out.retain(|e| {
        !e.folder.is_empty() || !e.group.variants.iter().all(|v| in_folders.contains(&v.file.to_lowercase()))
    });
    out.sort_by_key(|e| e.group.name.to_lowercase());
    out
}

/// Fragt die Ordnerliste von `rel` ab (leer = `CursorPacks`; blockiert, nur im Hintergrund aufrufen).
/// Ein leerer Ordner ist kein Fehler; ein Fehler ist z. B. „Not Found“ oder das Anfragelimit.
pub fn fetch_listing(current: &str, rel: &str) -> Result<Listing, String> {
    if !is_safe_rel(rel) {
        return Err("Unerwarteter Ordnername.".to_owned());
    }
    let body = crate::update::fetch(&listing_url(rel), &format!("MORPHR/{current}"))?;
    let mut found = parse_listing(&body);
    if found.packs.is_empty() && found.dirs.is_empty() {
        let message = body.lines().find(|l| l.contains("\"message\"")).unwrap_or("").trim();
        if !message.is_empty() {
            return Err(format!("GitHub antwortet: {}", message.trim_end_matches(',')));
        }
    }
    // Fehlt die Datei oder schlägt die Abfrage fehl, gibt es nur die Ordner-Filter.
    if rel.is_empty() {
        let url = format!("{RAW_PREFIX}main/CursorPacks/filters.txt");
        if let Ok(text) = crate::update::fetch(&url, &format!("MORPHR/{current}")) {
            found.tags = parse_filters(&text);
        }
    }
    Ok(found)
}

/// Lädt die Datei nach `dest` (blockiert). `done` zeigt laufend die geladenen Bytes an.
#[cfg(windows)]
pub fn download(url: &str, dest: &Path, max_bytes: u64, done: &Arc<AtomicU64>, repaint: &dyn Fn()) -> Result<(), String> {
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
        .arg(max_bytes.to_string())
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
        return Err(if line.contains("maximum file size") || line.contains("(63)") {
            "Die Datei ist größer als erlaubt.".to_owned()
        } else if line.contains("404") {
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
pub fn download(_: &str, _: &Path, _: u64, _: &Arc<AtomicU64>, _: &dyn Fn()) -> Result<(), String> {
    Err("Pakete herunterladen geht nur unter Windows".to_owned())
}

/// Suchfeld im Tab „Pakete“: Jedes Wort der Eingabe muss im Namen vorkommen (Groß-/Kleinschreibung
/// egal, Reihenfolge egal). Leere Eingabe passt auf alles.
pub fn matches_query(name: &str, query: &str) -> bool {
    let name = name.to_lowercase();
    query.split_whitespace().all(|word| name.contains(&word.to_lowercase()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn catalog_collects_all_folders() {
        use super::*;
        let dir = |n: &str| OnlineDir { name: n.to_owned(), display: n.to_owned() };
        let mut listings = HashMap::from([(String::new(), Listing { packs: builtin(), dirs: vec![dir("Anime")], ..Default::default() })]);
        let mut failed = HashSet::new();
        assert_eq!(next_unloaded(&listings, &failed, ""), Some("Anime".to_owned()));
        failed.insert("Anime".to_owned());
        assert_eq!(next_unloaded(&listings, &failed, ""), None);
        // Dieselbe Datei liegt jetzt im Ordner: nur noch ein Eintrag, mit Ordner.
        listings.insert("Anime".to_owned(), Listing { packs: builtin(), dirs: Vec::new(), ..Default::default() });
        let all = catalog(&listings);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].folder, "Anime");
    }

    #[test]
    fn query_matches_words_in_any_order() {
        use super::matches_query;
        assert!(matches_query("Fluids Blue", ""));
        assert!(matches_query("Fluids Blue", "  "));
        assert!(matches_query("Fluids Blue", "blue"));
        assert!(matches_query("Fluids Blue", "BLUE fluids"));
        assert!(matches_query("Neon Ocean", "ocean ne"));
        assert!(!matches_query("Fluids Blue", "red"));
        assert!(!matches_query("Fluids Blue", "blue red"));
    }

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
        let all = group_packs(&merge(builtin(), parse_listing(LISTING).packs));
        let todo = missing(&all, &["fluids blue".to_owned()], DEFAULT_QUALITY);
        assert_eq!(todo.len(), 1);
        assert_eq!(todo[0].name, "Neu Rot");
        assert!(missing(&all, &["Fluids Blue".to_owned(), "neu rot".to_owned()], DEFAULT_QUALITY).is_empty());
    }

    #[test]
    fn quality_is_split_from_the_name() {
        assert_eq!(split_quality("CursorPackFluidsBlue_64x64"), ("CursorPackFluidsBlue", Some(64)));
        assert_eq!(split_quality("Neu_Rot_256X256"), ("Neu_Rot", Some(256)));
        // Keine gültige Angabe: Name bleibt ganz.
        for text in ["Neu_Rot", "Neu_64x128", "Neu_8x8", "Neu_2000x2000", "_64x64", "Neu_axb", "Neu64x64", "Neu_64x"] {
            assert_eq!(split_quality(text), (text, None), "{text}");
        }
        assert_eq!(display_name("CursorPackFluidsBlue_128x128.zip"), "Fluids Blue");
        assert_eq!(quality_label(128), "128×128");
    }

    fn pack(file: &str, size: u64) -> OnlinePack {
        let stem = file.trim_end_matches(".zip");
        OnlinePack {
            name: display_name(file),
            file: file.to_owned(),
            url: format!("{RAW_PREFIX}main/CursorPacks/{file}"),
            size: Some(size),
            pixels: split_quality(stem).1,
        }
    }

    #[test]
    fn qualities_are_grouped_into_one_entry() {
        let all = vec![
            pack("CursorPackBlau_256x256.zip", 9_000_000),
            pack("CursorPackBlau_64x64.zip", 700_000),
            pack("CursorPackBlau_128x128.zip", 2_500_000),
            pack("Rot.zip", 1_000),
        ];
        let groups = group_packs(&all);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].name, "Blau");
        let sizes: Vec<_> = groups[0].variants.iter().map(|v| v.pixels).collect();
        assert_eq!(sizes, [Some(64), Some(128), Some(256)]);
        assert!(groups[0].has_choice() && !groups[1].has_choice());
        // Vorschau lädt die kleinste Datei.
        assert_eq!(groups[0].preview_variant().pixels, Some(64));
        // Nächstliegende Qualität; bei Gleichstand die kleinere.
        assert_eq!(groups[0].pick(128).pixels, Some(128));
        assert_eq!(groups[0].pick(200).pixels, Some(256));
        assert_eq!(groups[0].pick(160).pixels, Some(128));
        assert_eq!(groups[0].pick(1000).pixels, Some(256));
        assert_eq!(groups[1].pick(64).file, "Rot.zip");
    }

    #[test]
    fn library_name_keeps_qualities_apart() {
        let a = pack("CursorPackBlau_64x64.zip", 1);
        let b = pack("CursorPackBlau_256x256.zip", 1);
        assert_eq!(a.library_name(), "Blau 64x64");
        assert_eq!(pack("Rot.zip", 1).library_name(), "Rot");
        let installed = vec!["blau 64x64".to_owned()];
        assert!(is_installed(&a, &installed) && !is_installed(&b, &installed));
        // „Alle installieren“ überspringt ein Paket, von dem schon irgendeine Qualität da ist.
        let groups = group_packs(&[a, b]);
        assert!(missing(&groups, &installed, 256).is_empty());
        assert_eq!(missing(&groups, &[], 256)[0].pixels, Some(256));
    }

    #[test]
    fn listing_reads_quality_from_file_names() {
        let body = r#"[
{"name":"CursorPackBlau_64x64.zip","size":10,"download_url":"https://raw.githubusercontent.com/EliaDonati/MORPHR/main/CursorPacks/CursorPackBlau_64x64.zip","type":"file"},
{"name":"CursorPackBlau_128x128.zip","size":20,"download_url":"https://raw.githubusercontent.com/EliaDonati/MORPHR/main/CursorPacks/CursorPackBlau_128x128.zip","type":"file"}
]"#;
        let found = parse_listing(body);
        assert_eq!(found.packs.len(), 2);
        assert_eq!(found.packs[0].pixels, Some(64));
        assert_eq!(found.packs[1].name, "Blau");
        assert_eq!(group_packs(&found.packs).len(), 1);
    }
}
