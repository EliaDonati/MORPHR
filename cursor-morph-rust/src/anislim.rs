//! Schlanke Kopie einer animierten Cursor-Datei (.ani): ein Bild pro Frame.
//!
//! Manche Pakete enthalten je Frame mehrere Bildgrößen (z. B. 256 und 128 Pixel). Es gibt Windows-
//! Systeme, auf denen `LoadCursorFromFileW` solche Dateien ablehnt (Rückgabe NULL, Fehlercode 0).
//! Dann schreibt MORPHR eine Kopie, in der jeder Frame nur das Bild behält, das Windows sowieso
//! gewählt hätte (kleinstes Bild mit mindestens `wanted` Pixeln, sonst das größte). Hotspot und
//! alle übrigen Chunks (`anih`, `rate`, `seq `, `INFO`) bleiben unverändert.

use std::io::Read;
use std::path::Path;

fn u16_at(d: &[u8], p: usize) -> Option<u16> {
    Some(u16::from_le_bytes(d.get(p..p + 2)?.try_into().ok()?))
}

fn u32_at(d: &[u8], p: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(p..p + 4)?.try_into().ok()?))
}

/// Anzahl der Bilder im ersten Frame. `data` darf nur der Anfang der Datei sein.
pub fn images_in_first_frame(data: &[u8]) -> Option<usize> {
    if data.get(0..4)? != b"RIFF" || data.get(8..12)? != b"ACON" {
        return None;
    }
    let mut pos = 12usize;
    while pos + 8 <= data.len() {
        let tag = &data[pos..pos + 4];
        let size = u32_at(data, pos + 4)? as usize;
        if tag == b"LIST" && data.get(pos + 8..pos + 12)? == b"fram" {
            let inner = pos + 12;
            if data.get(inner..inner + 4)? == b"icon" {
                // Bildverzeichnis: Reserviert, Typ, Anzahl
                return Some(u16_at(data, inner + 8 + 4)? as usize);
            }
            return None;
        }
        pos = pos.checked_add(8 + size + (size & 1))?;
    }
    None
}

/// Hat die Datei mehr als ein Bild je Frame? (liest nur den Anfang)
pub fn has_multiple_images(path: &Path) -> bool {
    let mut head = Vec::new();
    let Ok(file) = std::fs::File::open(path) else {
        return false;
    };
    if file.take(64 * 1024).read_to_end(&mut head).is_err() {
        return false;
    }
    images_in_first_frame(&head).is_some_and(|n| n > 1)
}

fn push_chunk(out: &mut Vec<u8>, tag: &[u8], payload: &[u8]) {
    out.extend_from_slice(tag);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    if payload.len() & 1 == 1 {
        out.push(0);
    }
}

/// Aus einem Cursorbild mit mehreren Größen ein Bild mit nur der passenden Größe machen.
fn slim_icon(icon: &[u8], wanted: usize) -> Result<Vec<u8>, String> {
    let kind = u16_at(icon, 2).ok_or("Cursorbild zu kurz")?;
    let count = u16_at(icon, 4).ok_or("Cursorbild zu kurz")? as usize;
    if (kind != 1 && kind != 2) || count == 0 {
        return Err("Kein Cursorbild".to_owned());
    }
    if count == 1 {
        return Ok(icon.to_vec());
    }
    // (Kantenlänge, Eintrag)
    let mut best: Option<(usize, usize)> = None;
    for k in 0..count {
        let e = 6 + 16 * k;
        let w = *icon.get(e).ok_or("Verzeichnis unvollständig")?;
        let h = *icon.get(e + 1).ok_or("Verzeichnis unvollständig")?;
        // Breite/Höhe 0 bedeutet 256 Pixel
        let edge = |b: u8| if b == 0 { 256usize } else { usize::from(b) };
        let side = edge(w).max(edge(h));
        best = match best {
            None => Some((side, k)),
            Some((b, _)) if b >= wanted => {
                if side >= wanted && side < b { Some((side, k)) } else { best }
            }
            Some((b, _)) => {
                if side >= wanted || side > b { Some((side, k)) } else { best }
            }
        };
    }
    let (_, k) = best.ok_or("Kein Bild gefunden")?;
    let e = 6 + 16 * k;
    let size = u32_at(icon, e + 8).ok_or("Verzeichnis unvollständig")? as usize;
    let offset = u32_at(icon, e + 12).ok_or("Verzeichnis unvollständig")? as usize;
    let image = icon
        .get(offset..offset.checked_add(size).ok_or("Bildgröße ungültig")?)
        .ok_or("Bilddaten unvollständig")?;
    let mut out = Vec::with_capacity(22 + image.len());
    out.extend_from_slice(&icon[0..4]);
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&icon[e..e + 8]); // Breite, Höhe, Farben, Reserviert, Hotspot x/y
    out.extend_from_slice(&(size as u32).to_le_bytes());
    out.extend_from_slice(&22u32.to_le_bytes());
    out.extend_from_slice(image);
    Ok(out)
}

/// Baut eine ANI-Datei mit einem Bild pro Frame.
pub fn slim(data: &[u8], wanted: usize) -> Result<Vec<u8>, String> {
    if data.get(0..4) != Some(&b"RIFF"[..]) || data.get(8..12) != Some(&b"ACON"[..]) {
        return Err("Keine ANI-Datei".to_owned());
    }
    let mut out = Vec::with_capacity(data.len() / 2);
    out.extend_from_slice(b"RIFF\0\0\0\0ACON");
    let mut pos = 12usize;
    while pos + 8 <= data.len() {
        let tag = &data[pos..pos + 4];
        let size = u32_at(data, pos + 4).ok_or("Chunk unvollständig")? as usize;
        let end = pos + 8 + size;
        if end > data.len() {
            return Err("ANI-Datei ist abgeschnitten".to_owned());
        }
        let payload = &data[pos + 8..end];
        if tag == b"LIST" && payload.get(0..4) == Some(&b"fram"[..]) {
            let mut frames = b"fram".to_vec();
            let mut inner = 4usize;
            while inner + 8 <= payload.len() {
                let isize_ = u32_at(payload, inner + 4).ok_or("Frame unvollständig")? as usize;
                let istart = inner + 8;
                let iend = istart + isize_;
                if iend > payload.len() {
                    return Err("Frame ragt über das Ende".to_owned());
                }
                if &payload[inner..inner + 4] == b"icon" {
                    push_chunk(&mut frames, b"icon", &slim_icon(&payload[istart..iend], wanted)?);
                } else {
                    push_chunk(&mut frames, &payload[inner..inner + 4], &payload[istart..iend]);
                }
                inner = iend + (isize_ & 1);
            }
            push_chunk(&mut out, b"LIST", &frames);
        } else {
            push_chunk(&mut out, tag, payload);
        }
        pos = end + (size & 1);
    }
    let total = (out.len() - 8) as u32;
    out[4..8].copy_from_slice(&total.to_le_bytes());
    Ok(out)
}

/// Ersetzt die Datei durch ihre schlanke Fassung. `Ok(false)`: nichts zu tun.
pub fn slim_file(path: &Path, wanted: usize) -> Result<bool, String> {
    if !has_multiple_images(path) {
        return Ok(false);
    }
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let slimmed = slim(&data, wanted)?;
    std::fs::write(path, slimmed).map_err(|e| e.to_string())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cursorbild mit den angegebenen Kantenlängen (Hotspot = Kante / 8).
    fn icon(sides: &[u8]) -> Vec<u8> {
        let images: Vec<Vec<u8>> = sides
            .iter()
            .map(|&s| {
                let n = if s == 0 { 256usize } else { s as usize };
                let mut dib = vec![0u8; 40 + n * n * 4 + ((n + 31) / 32) * 4 * n];
                dib[0] = 40;
                dib[4..8].copy_from_slice(&(n as i32).to_le_bytes());
                dib[8..12].copy_from_slice(&((2 * n) as i32).to_le_bytes());
                dib[12] = 1;
                dib[14] = 32;
                dib[40] = n as u8; // Kennung, damit man das Bild wiedererkennt
                dib
            })
            .collect();
        let mut out = vec![0, 0, 2, 0];
        out.extend_from_slice(&(sides.len() as u16).to_le_bytes());
        let mut offset = 6 + 16 * sides.len();
        for (s, img) in sides.iter().zip(&images) {
            let n = if *s == 0 { 256u16 } else { *s as u16 };
            out.extend_from_slice(&[*s, *s, 0, 0]);
            out.extend_from_slice(&(n / 8).to_le_bytes());
            out.extend_from_slice(&(n / 16).to_le_bytes());
            out.extend_from_slice(&(img.len() as u32).to_le_bytes());
            out.extend_from_slice(&(offset as u32).to_le_bytes());
            offset += img.len();
        }
        for img in &images {
            out.extend_from_slice(img);
        }
        out
    }

    fn ani(frames: usize, sides: &[u8]) -> Vec<u8> {
        let mut anih = Vec::new();
        for v in [36u32, frames as u32, frames as u32, 0, 0, 0, 0, 2, 1] {
            anih.extend_from_slice(&v.to_le_bytes());
        }
        let mut fram = b"fram".to_vec();
        for _ in 0..frames {
            push_chunk(&mut fram, b"icon", &icon(sides));
        }
        let mut body = b"ACON".to_vec();
        push_chunk(&mut body, b"anih", &anih);
        push_chunk(&mut body, b"LIST", &fram);
        let mut out = b"RIFF".to_vec();
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(&body);
        out
    }

    fn frame_images(data: &[u8]) -> Vec<(usize, u8)> {
        // (Bildanzahl, Kennung des ersten Bilds) je Frame
        let mut out = Vec::new();
        let mut pos = 12;
        while pos + 8 <= data.len() {
            let size = u32_at(data, pos + 4).unwrap() as usize;
            if &data[pos..pos + 4] == b"LIST" {
                let mut inner = pos + 12;
                while inner + 8 <= pos + 8 + size {
                    let s = u32_at(data, inner + 4).unwrap() as usize;
                    let ic = &data[inner + 8..inner + 8 + s];
                    let count = u16_at(ic, 4).unwrap() as usize;
                    let off = u32_at(ic, 6 + 12).unwrap() as usize;
                    out.push((count, ic[off + 40]));
                    inner += 8 + s + (s & 1);
                }
            }
            pos += 8 + size + (size & 1);
        }
        out
    }

    #[test]
    fn counts_images_of_first_frame() {
        assert_eq!(images_in_first_frame(&ani(3, &[0, 128])), Some(2));
        assert_eq!(images_in_first_frame(&ani(3, &[128])), Some(1));
        assert_eq!(images_in_first_frame(b"RIFF"), None);
        assert_eq!(images_in_first_frame(&ani(3, &[0, 128])[..40]), None);
    }

    #[test]
    fn keeps_one_image_per_frame() {
        let original = ani(4, &[0, 128]); // 256 und 128
        let slimmed = slim(&original, 48).unwrap();
        let frames = frame_images(&slimmed);
        assert_eq!(frames.len(), 4);
        assert!(frames.iter().all(|&(count, id)| count == 1 && id == 128));
        assert!(slimmed.len() < original.len() / 2 + 1000);
        // RIFF-Größe stimmt, anih unverändert
        assert_eq!(u32_at(&slimmed, 4).unwrap() as usize, slimmed.len() - 8);
        assert_eq!(&slimmed[12..16], b"anih");
        assert_eq!(&slimmed[20..24], &36u32.to_le_bytes());
        assert_eq!(images_in_first_frame(&slimmed), Some(1));
    }

    #[test]
    fn picks_like_windows_and_keeps_hotspot() {
        // 96 und 256: bei 32 Pixeln das kleinste ausreichende (96), bei 200 das 256er, bei 999 das grösste
        for (wanted, expect) in [(32usize, 96u8), (96, 96), (97, 0), (200, 0), (999, 0)] {
            let slimmed = slim(&ani(2, &[0, 96]), wanted).unwrap();
            let frames = frame_images(&slimmed);
            assert_eq!(frames[0].1, expect, "wanted {wanted}");
        }
        let slimmed = slim(&ani(1, &[0, 96]), 32).unwrap();
        // Hotspot des 96er-Bilds: 96/8 = 12, 96/16 = 6
        let pos = slimmed.windows(4).position(|w| w == b"icon").unwrap() + 8;
        assert_eq!(u16_at(&slimmed, pos + 10), Some(12));
        assert_eq!(u16_at(&slimmed, pos + 12), Some(6));
        assert_eq!(u32_at(&slimmed, pos + 18), Some(22));
    }

    #[test]
    fn single_image_files_stay_identical() {
        let original = ani(3, &[128]);
        assert_eq!(slim(&original, 32).unwrap(), original);
    }

    #[test]
    fn rejects_broken_files() {
        assert!(slim(b"nonsense data", 32).is_err());
        let mut cut = ani(3, &[0, 128]);
        cut.truncate(cut.len() - 5);
        assert!(slim(&cut, 32).is_err());
    }
}
