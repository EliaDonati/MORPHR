//! Bibliothek der Cursor-Pakete: mehrere ZIPs in `%LOCALAPPDATA%\MORPHR\packs\` speichern.
//!
//! - Reine `std`-Logik ohne egui und ohne Win32 (darum auf jedem System testbar).
//! - Jedes Paket ist eine Kopie der gewählten ZIP-Datei. So bleibt es nutzbar, auch wenn das
//!   Original verschoben oder gelöscht wird (wichtig für den Autostart).
//! - Zu jedem Paket gehört eine kleine Vorschau-Datei (`<Name>.thumbs`) mit den Bildern
//!   aller Cursor (je mit Namen). Sie wird einmal erzeugt und danach nur noch gelesen, damit das Öffnen des
//!   Pakete-Tabs kein ZIP mit mehreren MB neu entpacken muss. Gilt nur, solange die Länge des
//!   ZIPs gleich bleibt.

use std::path::{Path, PathBuf};

/// Kantenlänge der Vorschaubilder in Pixeln (die Kachel zeigt sie kleiner).
pub const THUMB: usize = 64;
/// Wie viele Cursor pro Paket höchstens in der Vorschau gezeigt werden.
/// Die kleine Kachel zeigt davon nur die ersten zwei (Zeiger und Hand).
pub const MAX_THUMBS: usize = 32;
/// Längste Beschriftung eines Vorschaubilds in Bytes.
pub const MAX_LABEL: usize = 40;
/// Obergrenze für einen einzelnen Cursor, der für die Vorschau gelesen wird.
pub const MAX_ANI_BYTES: u64 = 64 * 1024 * 1024;
/// Höchstens so viele Pakete werden aufgelistet.
pub const MAX_PACKS: usize = 200;

// MTH2: enthält alle Cursor samt Namen (MTH1 hatte nur zwei Bilder ohne Namen und wird neu erzeugt).
const MAGIC: &[u8; 4] = b"MTH2";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackInfo {
    /// Anzeigename (Dateiname ohne `.zip`).
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
}

/// Ein Vorschaubild (RGBA, nicht vormultipliziert).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thumb {
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
    /// Anzeigename des Cursors (z. B. „Zeiger“), leer wenn unbekannt.
    pub label: String,
}

/// Macht aus einem Dateinamen wie „01 Zeiger“ oder „03_Text-Auswahl“ eine Beschriftung
/// („Zeiger“, „Text-Auswahl“): führende Ziffern und Trenner entfallen, `_` wird zum Leerzeichen.
pub fn thumb_label(file_stem: &str) -> String {
    let spaced = file_stem.replace('_', " ");
    let trimmed = spaced
        .trim_start_matches(|c: char| c.is_ascii_digit())
        .trim_start_matches(|c: char| c == ' ' || c == '-' || c == '.')
        .trim();
    let text = if trimmed.is_empty() { spaced.trim() } else { trimmed };
    let mut out = String::new();
    for c in text.chars().filter(|c| !c.is_control()) {
        if out.len() + c.len_utf8() > MAX_LABEL {
            break;
        }
        out.push(c);
    }
    out
}

/// Macht aus einem Dateinamen einen sicheren Paketnamen (höchstens 48 Zeichen).
pub fn sanitize_pack_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').trim();
    cleaned.chars().take(48).collect::<String>().trim().to_owned()
}

fn same_dir(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase();
    norm(a) == norm(b)
}

/// Liegt die Datei direkt im Paketordner?
pub fn is_inside(dir: &Path, path: &Path) -> bool {
    path.parent().is_some_and(|parent| same_dir(parent, dir))
}

/// Pfad der Vorschau-Datei zu einem Paket.
pub fn thumb_path(zip: &Path) -> PathBuf {
    zip.with_extension("thumbs")
}

/// Alle Pakete im Ordner, alphabetisch (ohne Rücksicht auf Groß-/Kleinschreibung).
pub fn list_packs(dir: &Path) -> Vec<PackInfo> {
    let mut packs: Vec<PackInfo> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok())
                .filter_map(|entry| {
                    let path = entry.path();
                    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
                        return None;
                    }
                    let meta = entry.metadata().ok()?;
                    if !meta.is_file() {
                        return None;
                    }
                    let name = path.file_stem()?.to_string_lossy().into_owned();
                    Some(PackInfo { name, path, size: meta.len() })
                })
                .take(MAX_PACKS)
                .collect()
        })
        .unwrap_or_default();
    packs.sort_by_key(|pack| pack.name.to_lowercase());
    packs
}

/// Kopiert ein ZIP in den Paketordner und gibt den Pfad der Kopie zurück.
///
/// - Liegt die Datei schon im Ordner, passiert nichts.
/// - Gibt es dort schon ein Paket gleichen Namens **und gleicher Größe**, wird es wiederverwendet.
/// - Bei gleichem Namen, aber anderer Größe, entsteht „Name (2)“ usw. Vorhandene Pakete werden nie
///   überschrieben (das aktive Paket ist unter Windows geöffnet und ließe sich nicht ersetzen).
/// - Es wird erst in eine `.part`-Datei kopiert und dann umbenannt: kein halbes Paket bei Abbruch.
pub fn import_pack(dir: &Path, src: &Path) -> Result<PathBuf, String> {
    if is_inside(dir, src) {
        return Ok(src.to_path_buf());
    }
    let meta = std::fs::metadata(src).map_err(|e| format!("Datei nicht lesbar ({e})"))?;
    if !meta.is_file() {
        return Err("Das ist keine Datei.".to_owned());
    }
    let stem = src.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut base = sanitize_pack_name(&stem);
    if base.is_empty() {
        base = "Paket".to_owned();
    }
    base = base.chars().take(42).collect();
    std::fs::create_dir_all(dir).map_err(|e| format!("Ordner nicht erstellbar ({e})"))?;
    for n in 1..=99u32 {
        let name = if n == 1 { base.clone() } else { format!("{base} ({n})") };
        let dest = dir.join(format!("{name}.zip"));
        match std::fs::metadata(&dest) {
            Ok(existing) if existing.len() == meta.len() => return Ok(dest),
            Ok(_) => continue,
            Err(_) => {
                let part = dest.with_extension("part");
                if let Err(e) = std::fs::copy(src, &part) {
                    let _ = std::fs::remove_file(&part);
                    return Err(format!("Kopieren fehlgeschlagen ({e})"));
                }
                if let Err(e) = std::fs::rename(&part, &dest) {
                    let _ = std::fs::remove_file(&part);
                    return Err(format!("Umbenennen fehlgeschlagen ({e})"));
                }
                return Ok(dest);
            }
        }
    }
    Err("Zu viele Pakete mit gleichem Namen.".to_owned())
}

/// Löscht eine Datei; „gibt es nicht (mehr)“ gilt als Erfolg. Unter Windows scheitert das Löschen
/// kurz, wenn die Datei gerade gelesen wird (z. B. von der Vorschau-Erzeugung): dann ein paar
/// Mal nach kurzer Pause erneut versuchen.
fn delete_file(path: &Path) -> bool {
    for attempt in 0..6 {
        match std::fs::remove_file(path) {
            Ok(()) => return true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return true,
            Err(_) if attempt < 5 => std::thread::sleep(std::time::Duration::from_millis(80)),
            Err(_) => {}
        }
    }
    !path.exists()
}

/// Löscht ein Paket samt Vorschau-Datei (`.thumbs`) und einer übrig gebliebenen `.part`-Datei.
/// Nur Dateien direkt im Paketordner. Die Vorschau-Datei wird auch dann gelöscht, wenn das ZIP
/// schon fehlt. Gibt `true` zurück, wenn danach weder ZIP noch Vorschau noch Rest existieren.
pub fn remove_pack(dir: &Path, path: &Path) -> bool {
    if !is_inside(dir, path) || !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
        return false;
    }
    let zip_gone = delete_file(path);
    let thumbs_gone = delete_file(&thumb_path(path));
    let part_gone = delete_file(&path.with_extension("part"));
    zip_gone && thumbs_gone && part_gone
}

/// Räumt Reste auf, zu denen es kein Paket mehr gibt: `.thumbs`-Dateien ohne ZIP und
/// `.part`-Dateien, die länger als eine Stunde liegen (ein Import in Arbeit bleibt unberührt).
/// Gibt zurück, wie viele Dateien gelöscht wurden.
pub fn clean_orphans(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        let Some(ext) = path.extension().map(|e| e.to_ascii_lowercase()) else {
            continue;
        };
        let orphan = if ext == "thumbs" {
            !path.with_extension("zip").exists()
        } else if ext == "part" {
            entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age > std::time::Duration::from_secs(3600))
        } else {
            false
        };
        if orphan && entry.metadata().is_ok_and(|m| m.is_file()) && std::fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// Schneidet den sichtbaren Teil aus und verkleinert ihn (Mittelung über die Quellpixel) so,
/// dass er in `THUMB`×`THUMB` passt. Kleine Cursor werden höchstens verdoppelt.
/// `None`, wenn das Bild leer (ganz durchsichtig) ist oder die Größe nicht zu den Daten passt.
pub fn fit_thumb(src: &[u8], w: usize, h: usize) -> Option<Thumb> {
    if w == 0 || h == 0 || src.len() != w.checked_mul(h)?.checked_mul(4)? {
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0usize, 0usize);
    for y in 0..h {
        for x in 0..w {
            if src[(y * w + x) * 4 + 3] != 0 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
    }
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let (cw, ch) = (x1 - x0, y1 - y0);
    let scale = (THUMB as f32 / cw as f32).min(THUMB as f32 / ch as f32).min(2.0);
    let ow = ((cw as f32 * scale).round() as usize).clamp(1, THUMB);
    let oh = ((ch as f32 * scale).round() as usize).clamp(1, THUMB);
    let mut out = vec![0u8; ow * oh * 4];
    for oy in 0..oh {
        let sy0 = y0 + (oy * ch) / oh;
        let sy1 = (y0 + ((oy + 1) * ch).div_ceil(oh)).clamp(sy0 + 1, y1);
        for ox in 0..ow {
            let sx0 = x0 + (ox * cw) / ow;
            let sx1 = (x0 + ((ox + 1) * cw).div_ceil(ow)).clamp(sx0 + 1, x1);
            let (mut r, mut g, mut b, mut a, mut n) = (0u32, 0u32, 0u32, 0u32, 0u32);
            for sy in sy0..sy1 {
                for sx in sx0..sx1 {
                    let p = &src[(sy * w + sx) * 4..(sy * w + sx) * 4 + 4];
                    let alpha = p[3] as u32;
                    r += p[0] as u32 * alpha;
                    g += p[1] as u32 * alpha;
                    b += p[2] as u32 * alpha;
                    a += alpha;
                    n += 1;
                }
            }
            let o = (oy * ow + ox) * 4;
            if a > 0 {
                out[o] = (r / a) as u8;
                out[o + 1] = (g / a) as u8;
                out[o + 2] = (b / a) as u8;
                out[o + 3] = (a / n.max(1)) as u8;
            }
        }
    }
    Some(Thumb { w: ow, h: oh, rgba: out, label: String::new() })
}

/// Vorschau-Datei schreiben. `zip_len` ist die Länge des ZIPs (erkennt ein geändertes Paket).
pub fn encode_thumbs(zip_len: u64, thumbs: &[Thumb]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&zip_len.to_le_bytes());
    out.push(thumbs.len().min(MAX_THUMBS) as u8);
    for thumb in thumbs.iter().take(MAX_THUMBS) {
        out.extend_from_slice(&(thumb.w as u16).to_le_bytes());
        out.extend_from_slice(&(thumb.h as u16).to_le_bytes());
        // Beschriftung: Länge (1 Byte) + UTF-8, an einer Zeichengrenze gekürzt.
        let mut label_len = thumb.label.len().min(MAX_LABEL);
        while !thumb.label.is_char_boundary(label_len) {
            label_len -= 1;
        }
        out.push(label_len as u8);
        out.extend_from_slice(&thumb.label.as_bytes()[..label_len]);
        out.extend_from_slice(&thumb.rgba);
    }
    out
}

/// Vorschau-Datei lesen. `None` bei falschem Aufbau, anderer ZIP-Länge oder beschädigten Daten.
pub fn decode_thumbs(bytes: &[u8], zip_len: u64) -> Option<Vec<Thumb>> {
    if bytes.get(0..4)? != MAGIC {
        return None;
    }
    if u64::from_le_bytes(bytes.get(4..12)?.try_into().ok()?) != zip_len {
        return None;
    }
    let count = *bytes.get(12)? as usize;
    if count == 0 || count > MAX_THUMBS {
        return None;
    }
    let mut pos = 13usize;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let w = u16::from_le_bytes(bytes.get(pos..pos + 2)?.try_into().ok()?) as usize;
        let h = u16::from_le_bytes(bytes.get(pos + 2..pos + 4)?.try_into().ok()?) as usize;
        pos += 4;
        if w == 0 || h == 0 || w > THUMB || h > THUMB {
            return None;
        }
        let label_len = *bytes.get(pos)? as usize;
        pos += 1;
        if label_len > MAX_LABEL {
            return None;
        }
        let label = std::str::from_utf8(bytes.get(pos..pos + label_len)?).ok()?.to_owned();
        pos += label_len;
        let len = w * h * 4;
        let rgba = bytes.get(pos..pos + len)?.to_vec();
        pos += len;
        out.push(Thumb { w, h, rgba, label });
    }
    if pos != bytes.len() {
        return None;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "morphr-packs-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn names_are_sanitized() {
        assert_eq!(sanitize_pack_name("  Mein/Pack:1? "), "MeinPack1");
        assert_eq!(sanitize_pack_name("..\\..\\evil"), "evil");
        assert_eq!(sanitize_pack_name("   "), "");
        assert_eq!(sanitize_pack_name(&"x".repeat(100)).chars().count(), 48);
    }

    #[test]
    fn import_copies_reuses_and_never_overwrites() {
        let root = temp_dir("import");
        let dir = root.join("packs");
        let src_dir = root.join("src");
        std::fs::create_dir_all(&src_dir).unwrap();
        let a = src_dir.join("Neon.zip");
        std::fs::write(&a, b"AAAA").unwrap();

        let first = import_pack(&dir, &a).unwrap();
        assert_eq!(first, dir.join("Neon.zip"));
        assert_eq!(std::fs::read(&first).unwrap(), b"AAAA");
        // Gleiche Größe → vorhandenes Paket wird wiederverwendet.
        assert_eq!(import_pack(&dir, &a).unwrap(), first);
        // Andere Größe, gleicher Name → neues Paket, das alte bleibt unberührt.
        let b = src_dir.join("Neon.zip");
        std::fs::write(&b, b"BBBBBB").unwrap();
        let second = import_pack(&dir, &b).unwrap();
        assert_eq!(second, dir.join("Neon (2).zip"));
        assert_eq!(std::fs::read(&first).unwrap(), b"AAAA");
        // Liegt die Datei schon im Ordner, bleibt sie, wie sie ist.
        assert_eq!(import_pack(&dir, &second).unwrap(), second);
        // Keine .part-Reste.
        assert!(std::fs::read_dir(&dir).unwrap().all(|e| e.unwrap().path().extension().unwrap() == "zip"));
        // Fehlende Quelle.
        assert!(import_pack(&dir, &src_dir.join("gibt-es-nicht.zip")).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn list_and_remove() {
        let root = temp_dir("list");
        let dir = root.join("packs");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("beta.zip"), b"1").unwrap();
        std::fs::write(dir.join("Alpha.ZIP"), b"22").unwrap();
        std::fs::write(dir.join("notiz.txt"), b"x").unwrap();
        std::fs::write(dir.join("beta.thumbs"), b"x").unwrap();
        let packs = list_packs(&dir);
        assert_eq!(packs.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), vec!["Alpha", "beta"]);
        assert_eq!(packs[0].size, 2);
        assert!(remove_pack(&dir, &dir.join("beta.zip")));
        assert!(!dir.join("beta.zip").exists() && !dir.join("beta.thumbs").exists());
        // Nur Pakete im Ordner und nur ZIPs.
        let outside = root.join("fremd.zip");
        std::fs::write(&outside, b"z").unwrap();
        assert!(!remove_pack(&dir, &outside) && outside.exists());
        assert!(!remove_pack(&dir, &dir.join("notiz.txt")) && dir.join("notiz.txt").exists());
        assert!(list_packs(&root.join("gibt-es-nicht")).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn thumb_fits_and_rejects_bad_input() {
        // 40×20 Bild, nur die Mitte (10×10) ist sichtbar → wird auf die sichtbare Fläche zugeschnitten.
        let (w, h) = (40usize, 20usize);
        let mut img = vec![0u8; w * h * 4];
        for y in 5..15 {
            for x in 15..25 {
                img[(y * w + x) * 4..(y * w + x) * 4 + 4].copy_from_slice(&[200, 100, 50, 255]);
            }
        }
        let t = fit_thumb(&img, w, h).unwrap();
        assert_eq!((t.w, t.h), (20, 20), "höchstens verdoppelt");
        assert_eq!(t.rgba.len(), t.w * t.h * 4);
        assert_eq!(&t.rgba[0..4], &[200, 100, 50, 255]);
        // Großes Bild wird auf THUMB begrenzt.
        let big = vec![255u8; 300 * 100 * 4];
        let t = fit_thumb(&big, 300, 100).unwrap();
        assert_eq!(t.w, THUMB);
        assert!(t.h <= THUMB && t.h >= 1);
        // Leer oder falsche Größe.
        assert!(fit_thumb(&vec![0u8; 16 * 16 * 4], 16, 16).is_none());
        assert!(fit_thumb(&[1, 2, 3], 2, 2).is_none());
        assert!(fit_thumb(&[], 0, 0).is_none());
    }

    #[test]
    fn thumbs_roundtrip_and_garbage_is_rejected() {
        let a = Thumb { w: 2, h: 1, rgba: vec![1, 2, 3, 4, 5, 6, 7, 8], label: "Zeiger".to_owned() };
        let b = Thumb { w: 1, h: 2, rgba: vec![9, 8, 7, 6, 5, 4, 3, 2], label: String::new() };
        let bytes = encode_thumbs(1234, &[a.clone(), b.clone()]);
        assert_eq!(decode_thumbs(&bytes, 1234), Some(vec![a.clone(), b]));
        // Anderes ZIP (andere Länge) → Vorschau veraltet.
        assert_eq!(decode_thumbs(&bytes, 1235), None);
        // Abgeschnitten, angehängter Müll, falscher Kopf, leer.
        assert_eq!(decode_thumbs(&bytes[..bytes.len() - 1], 1234), None);
        let mut longer = bytes.clone();
        longer.push(0);
        assert_eq!(decode_thumbs(&longer, 1234), None);
        let mut bad = bytes.clone();
        bad[0] = b'X';
        assert_eq!(decode_thumbs(&bad, 1234), None);
        assert_eq!(decode_thumbs(&[], 0), None);
        // Riesige Maße werden abgelehnt, ohne Speicher zu reservieren.
        let mut huge = encode_thumbs(1, &[a]);
        huge[13..15].copy_from_slice(&60000u16.to_le_bytes());
        assert_eq!(decode_thumbs(&huge, 1), None);
        // Alte Vorschau-Dateien (MTH1) werden verworfen und neu erzeugt.
        let mut old = encode_thumbs(1234, &[Thumb { w: 1, h: 1, rgba: vec![0; 4], label: String::new() }]);
        old[3] = b'1';
        assert_eq!(decode_thumbs(&old, 1234), None);
    }

    #[test]
    fn removing_deletes_zip_thumbs_and_part() {
        let dir = std::env::temp_dir().join(format!("morphr-rm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["a.zip", "a.thumbs", "a.part", "b.zip", "b.thumbs"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        assert!(remove_pack(&dir, &dir.join("a.zip")));
        assert!(!dir.join("a.zip").exists() && !dir.join("a.thumbs").exists() && !dir.join("a.part").exists());
        // Das andere Paket bleibt unberührt.
        assert!(dir.join("b.zip").exists() && dir.join("b.thumbs").exists());
        // Fehlt das ZIP schon, wird die Vorschau-Datei trotzdem entfernt.
        std::fs::remove_file(dir.join("b.zip")).unwrap();
        assert!(remove_pack(&dir, &dir.join("b.zip")));
        assert!(!dir.join("b.thumbs").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn orphans_are_cleaned_but_packs_are_kept() {
        let dir = std::env::temp_dir().join(format!("morphr-orphan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["keep.zip", "keep.thumbs", "weg.thumbs", "neu.part", "notiz.txt"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        assert_eq!(clean_orphans(&dir), 1);
        assert!(!dir.join("weg.thumbs").exists());
        // Ein frischer Import (`.part`) und alles andere bleibt.
        for name in ["keep.zip", "keep.thumbs", "neu.part", "notiz.txt"] {
            assert!(dir.join(name).exists(), "{name}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn many_thumbs_with_labels_roundtrip() {
        let thumbs: Vec<Thumb> = (0..MAX_THUMBS + 5)
            .map(|i| Thumb { w: 1, h: 1, rgba: vec![i as u8, 0, 0, 255], label: format!("Cursor {i} äöü") })
            .collect();
        let bytes = encode_thumbs(77, &thumbs);
        let back = decode_thumbs(&bytes, 77).unwrap();
        assert_eq!(back.len(), MAX_THUMBS, "mehr als MAX_THUMBS werden nicht gespeichert");
        assert_eq!(back[16].label, "Cursor 16 äöü");
        assert_eq!(back[31].rgba[0], 31);
        // Überlange Beschriftung wird an einer Zeichengrenze gekürzt, nie mitten im Zeichen.
        let long = Thumb { w: 1, h: 1, rgba: vec![0; 4], label: "ä".repeat(60) };
        let back = decode_thumbs(&encode_thumbs(1, &[long]), 1).unwrap();
        assert!(back[0].label.len() <= MAX_LABEL && back[0].label.chars().all(|c| c == 'ä'));
    }

    #[test]
    fn labels_drop_numbers_and_underscores() {
        assert_eq!(thumb_label("01 Zeiger"), "Zeiger");
        assert_eq!(thumb_label("03_Text_Auswahl"), "Text Auswahl");
        assert_eq!(thumb_label("12 - Diagonal"), "Diagonal");
        assert_eq!(thumb_label("07"), "07");
        assert_eq!(thumb_label("Pfeil"), "Pfeil");
        assert!(thumb_label(&"x".repeat(200)).len() <= MAX_LABEL);
    }
}
