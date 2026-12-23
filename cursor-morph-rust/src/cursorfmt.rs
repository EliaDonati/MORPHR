//! Cursor-Dateiformate lesen und schreiben (ohne Windows-Aufrufe, daher gut testbar).
//!
//! Gelesen werden:
//! - `.ani` mit `seq `- und `rate`-Chunks (Abspielreihenfolge und Zeit je Schritt),
//! - `.cur` und `.ico` (auch mehrere Bildgrößen je Datei),
//! - Bilder als DIB mit 1, 4, 8, 16, 24 und 32 Bit (BI_RGB und BI_BITFIELDS),
//! - PNG-komprimierte Bilder in Cursorn (inkl. Adam7) sowie einzelne `.png`-Dateien.
//!
//! Geschrieben werden normale 32-Bit-Cursor (`.ani`), wenn Windows eine Datei nicht selbst laden kann
//! oder die Quelle kein `.ani` war.

use flate2::read::ZlibDecoder;
use std::io::Read;

/// Ein Cursorbild als RGBA (nicht vormultipliziert, oben links beginnend).
#[derive(Clone, Debug)]
pub struct RawFrame {
    pub width: usize,
    pub height: usize,
    pub hot_x: usize,
    pub hot_y: usize,
    pub rgba: Vec<u8>,
}

/// Ergebnis des Lesens. `hotspot_known` ist falsch bei Formaten ohne Hotspot (.ico, .png).
pub struct Decoded {
    pub frame: RawFrame,
    pub hotspot_known: bool,
}

/// Höchstens so viele Zeitschritte entstehen aus den Einzelzeiten einer Animation.
const MAX_TICKS: u64 = 240;
/// Größte Kantenlänge eines PNG, die gelesen wird.
const MAX_PNG_SIDE: usize = 4096;
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

fn u16_at(d: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(d.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?))
}

fn i32_at(d: &[u8], at: usize) -> Option<i32> {
    Some(i32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?))
}

fn be32(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(d.get(at..at + 4)?.try_into().ok()?))
}

// ───────────────────────────── Erkennung ─────────────────────────────

pub fn is_ani(data: &[u8]) -> bool {
    data.get(0..4) == Some(&b"RIFF"[..]) && data.get(8..12) == Some(&b"ACON"[..])
}

pub fn is_png(data: &[u8]) -> bool {
    data.get(0..8) == Some(&PNG_SIGNATURE[..])
}

/// `.cur` (Typ 2) oder `.ico` (Typ 1).
pub fn is_icon_file(data: &[u8]) -> bool {
    data.get(0..2) == Some(&[0u8, 0][..]) && matches!(u16_at(data, 2), Some(1) | Some(2))
}

/// Erweiterungen (klein geschrieben), die MORPHR in einem ZIP als Cursor behandelt.
pub fn is_cursor_extension(ext: &str) -> bool {
    matches!(ext, "ani" | "cur" | "ico" | "png")
}

// ───────────────────────────── DIB ─────────────────────────────

struct DibInfo {
    width: usize,
    /// Beide Hälften (Farbe + Maske) zusammen, wie im Header gespeichert.
    full_height: usize,
    top_down: bool,
    header_size: usize,
    bpp: usize,
    bitfields: bool,
    colors_used: usize,
}

fn dib_info(dib: &[u8]) -> Result<DibInfo, String> {
    if dib.len() < 40 {
        return Err("Cursorbild enthält keinen DIB-Header".to_owned());
    }
    let header_size = u32_at(dib, 0).unwrap_or(0) as usize;
    let width = i32_at(dib, 4).unwrap_or(0).unsigned_abs() as usize;
    let height = i32_at(dib, 8).unwrap_or(0);
    let planes = u16_at(dib, 12).unwrap_or(0);
    let bpp = u16_at(dib, 14).unwrap_or(0) as usize;
    let compression = u32_at(dib, 16).unwrap_or(1);
    let colors_used = u32_at(dib, 32).unwrap_or(0) as usize;
    let full_height = height.unsigned_abs() as usize;
    let ok_compression = compression == 0 || (compression == 3 && (bpp == 16 || bpp == 32));
    if header_size < 40
        || header_size > dib.len()
        || width == 0
        || full_height == 0
        || width > 8192
        || full_height > 16384
        || planes != 1
        || !matches!(bpp, 1 | 4 | 8 | 16 | 24 | 32)
        || !ok_compression
    {
        return Err(format!(
            "Nicht unterstütztes Cursorformat: {width}×{}, {bpp} Bit",
            full_height / 2
        ));
    }
    Ok(DibInfo {
        width,
        full_height,
        top_down: height < 0,
        header_size,
        bpp,
        bitfields: compression == 3,
        colors_used,
    })
}

/// Skaliert den Wert unter `mask` auf 0–255.
fn channel(value: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let bits = (mask >> shift).count_ones();
    let v = (value & mask) >> shift;
    if bits >= 8 {
        (v >> (bits - 8)) as u8
    } else {
        ((v * 255) / ((1u32 << bits) - 1)) as u8
    }
}

/// Wandelt ein Cursorbild im DIB-Format (Farbbild, danach die AND-Maske) in RGBA.
pub fn decode_dib(dib: &[u8], hot_x: usize, hot_y: usize) -> Result<RawFrame, String> {
    let info = dib_info(dib)?;
    let width = info.width;
    let bpp = info.bpp;
    let mut pos = info.header_size;

    // Farbmasken (BI_BITFIELDS) und Standardwerte
    let (mut rm, mut gm, mut bm, mut am) = match bpp {
        16 => (0x7C00u32, 0x03E0u32, 0x001Fu32, 0u32),
        _ => (0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000),
    };
    if info.bitfields {
        rm = u32_at(dib, 40).ok_or("Farbmasken fehlen")?;
        gm = u32_at(dib, 44).ok_or("Farbmasken fehlen")?;
        bm = u32_at(dib, 48).ok_or("Farbmasken fehlen")?;
        am = if info.header_size >= 56 { u32_at(dib, 52).unwrap_or(0) } else { 0 };
        if info.header_size == 40 {
            pos += 12;
        }
    }

    // Farbpalette
    let mut palette: Vec<[u8; 3]> = Vec::new();
    if bpp <= 8 {
        let count = if info.colors_used > 0 { info.colors_used.min(1 << bpp) } else { 1 << bpp };
        for i in 0..count {
            let e = dib
                .get(pos + i * 4..pos + i * 4 + 4)
                .ok_or_else(|| "Farbpalette ist unvollständig".to_owned())?;
            palette.push([e[2], e[1], e[0]]);
        }
        pos += count * 4;
    }

    let stride = ((width * bpp + 31) / 32) * 4;
    let mask_stride = ((width + 31) / 32) * 4;
    let half = info.full_height / 2;
    let full = info.full_height;
    let have = dib.len();
    // Normalfall: Die Höhe im Header ist doppelt so groß wie das Bild (Farbbild + Maske). Ist sie
    // gleich der Breite, haben manche Programme die einfache Höhe geschrieben (quadratischer Cursor).
    let (height, has_mask) = if full == width {
        if have < pos + stride * full {
            return Err("Cursorpixel sind unvollständig".to_owned());
        }
        (full, have >= pos + stride * full + mask_stride * full)
    } else if half > 0 && have >= pos + stride * half + mask_stride * half {
        (half, true)
    } else if half > 0 && have >= pos + stride * half {
        (half, false)
    } else {
        return Err("Cursorpixel sind unvollständig".to_owned());
    };
    let mask_start = pos + stride * height;
    let mask = if has_mask { dib.get(mask_start..mask_start + mask_stride * height) } else { None };

    let read_px = |row: &[u8], x: usize| -> (u8, u8, u8, u8) {
        match bpp {
            32 => {
                if info.bitfields {
                    let v = u32::from_le_bytes([row[x * 4], row[x * 4 + 1], row[x * 4 + 2], row[x * 4 + 3]]);
                    (channel(v, rm), channel(v, gm), channel(v, bm), if am != 0 { channel(v, am) } else { 0 })
                } else {
                    (row[x * 4 + 2], row[x * 4 + 1], row[x * 4], row[x * 4 + 3])
                }
            }
            24 => (row[x * 3 + 2], row[x * 3 + 1], row[x * 3], 255),
            16 => {
                let v = u16::from_le_bytes([row[x * 2], row[x * 2 + 1]]) as u32;
                (channel(v, rm), channel(v, gm), channel(v, bm), if am != 0 { channel(v, am) } else { 255 })
            }
            8 => {
                let c = palette.get(row[x] as usize).copied().unwrap_or([0, 0, 0]);
                (c[0], c[1], c[2], 255)
            }
            4 => {
                let b = row[x / 2];
                let idx = if x % 2 == 0 { b >> 4 } else { b & 15 };
                let c = palette.get(idx as usize).copied().unwrap_or([0, 0, 0]);
                (c[0], c[1], c[2], 255)
            }
            _ => {
                let idx = (row[x / 8] >> (7 - (x & 7))) & 1;
                let c = palette.get(idx as usize).copied().unwrap_or([0, 0, 0]);
                (c[0], c[1], c[2], 255)
            }
        }
    };

    // Hat das Bild einen eigenen Alphakanal? (sonst entscheidet die Maske)
    let mut has_alpha = false;
    if bpp == 32 || (bpp == 16 && am != 0) {
        'scan: for y in 0..height {
            let row = &dib[pos + y * stride..pos + (y + 1) * stride];
            for x in 0..width {
                if read_px(row, x).3 != 0 {
                    has_alpha = true;
                    break 'scan;
                }
            }
        }
    }

    let mut rgba = vec![0u8; width * height * 4];
    for y in 0..height {
        let src_y = if info.top_down { y } else { height - 1 - y };
        let row = &dib[pos + src_y * stride..pos + (src_y + 1) * stride];
        for x in 0..width {
            let (r, g, b, mut a) = read_px(row, x);
            if !has_alpha {
                a = 255;
                if let Some(mask) = mask {
                    if mask[src_y * mask_stride + x / 8] & (0x80 >> (x & 7)) != 0 {
                        a = 0;
                    }
                }
            }
            let dst = (y * width + x) * 4;
            rgba[dst..dst + 4].copy_from_slice(&[r, g, b, a]);
        }
    }
    Ok(RawFrame { width, height, hot_x: hot_x.min(width - 1), hot_y: hot_y.min(height - 1), rgba })
}

// ───────────────────────────── PNG ─────────────────────────────

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (ia, ib, ic) = (a as i32, b as i32, c as i32);
    let p = ia + ib - ic;
    let (pa, pb, pc) = ((p - ia).abs(), (p - ib).abs(), (p - ic).abs());
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// Hebt den PNG-Filter einer Pixelfläche auf. Gibt die Zeilen ohne Filterbyte zurück.
fn png_unfilter(raw: &[u8], pos: &mut usize, w: usize, h: usize, bits_pp: usize) -> Result<Vec<u8>, String> {
    let stride = (w * bits_pp + 7) / 8;
    let bpp = ((bits_pp + 7) / 8).max(1);
    let mut out = vec![0u8; stride * h];
    for y in 0..h {
        let filter = *raw.get(*pos).ok_or("PNG-Daten sind unvollständig")?;
        let line = raw.get(*pos + 1..*pos + 1 + stride).ok_or("PNG-Daten sind unvollständig")?;
        *pos += 1 + stride;
        for i in 0..stride {
            let a = if i >= bpp { out[y * stride + i - bpp] } else { 0 };
            let b = if y > 0 { out[(y - 1) * stride + i] } else { 0 };
            let c = if y > 0 && i >= bpp { out[(y - 1) * stride + i - bpp] } else { 0 };
            let x = line[i];
            out[y * stride + i] = match filter {
                0 => x,
                1 => x.wrapping_add(a),
                2 => x.wrapping_add(b),
                3 => x.wrapping_add(((a as u16 + b as u16) / 2) as u8),
                4 => x.wrapping_add(paeth(a, b, c)),
                _ => return Err("PNG: unbekannter Filter".to_owned()),
            };
        }
    }
    Ok(out)
}

fn png_sample(row: &[u8], index: usize, depth: usize) -> u32 {
    match depth {
        8 => row[index] as u32,
        16 => u16::from_be_bytes([row[index * 2], row[index * 2 + 1]]) as u32,
        _ => {
            let bit = index * depth;
            let shift = 8 - depth - (bit % 8);
            ((row[bit / 8] >> shift) & ((1u8 << depth) - 1)) as u32
        }
    }
}

fn png_scale(value: u32, depth: usize) -> u8 {
    match depth {
        8 => value as u8,
        16 => (value >> 8) as u8,
        _ => ((value * 255) / ((1u32 << depth) - 1)) as u8,
    }
}

struct PngFormat<'a> {
    color_type: u8,
    depth: usize,
    palette: &'a [[u8; 3]],
    trns: &'a [u8],
}

fn png_pixel(row: &[u8], x: usize, f: &PngFormat) -> [u8; 4] {
    let d = f.depth;
    match f.color_type {
        0 => {
            let v = png_sample(row, x, d);
            let g = png_scale(v, d);
            let transparent = f.trns.len() >= 2 && v == u16::from_be_bytes([f.trns[0], f.trns[1]]) as u32;
            [g, g, g, if transparent { 0 } else { 255 }]
        }
        2 => {
            let (r, g, b) = (png_sample(row, x * 3, d), png_sample(row, x * 3 + 1, d), png_sample(row, x * 3 + 2, d));
            let transparent = f.trns.len() >= 6
                && r == u16::from_be_bytes([f.trns[0], f.trns[1]]) as u32
                && g == u16::from_be_bytes([f.trns[2], f.trns[3]]) as u32
                && b == u16::from_be_bytes([f.trns[4], f.trns[5]]) as u32;
            [png_scale(r, d), png_scale(g, d), png_scale(b, d), if transparent { 0 } else { 255 }]
        }
        3 => {
            let i = png_sample(row, x, d) as usize;
            let c = f.palette.get(i).copied().unwrap_or([0, 0, 0]);
            [c[0], c[1], c[2], f.trns.get(i).copied().unwrap_or(255)]
        }
        4 => {
            let g = png_scale(png_sample(row, x * 2, d), d);
            [g, g, g, png_scale(png_sample(row, x * 2 + 1, d), d)]
        }
        _ => [
            png_scale(png_sample(row, x * 4, d), d),
            png_scale(png_sample(row, x * 4 + 1, d), d),
            png_scale(png_sample(row, x * 4 + 2, d), d),
            png_scale(png_sample(row, x * 4 + 3, d), d),
        ],
    }
}

/// Liest ein PNG (alle Farbtypen und Bittiefen, mit und ohne Interlace) als RGBA.
pub fn decode_png(data: &[u8]) -> Result<(usize, usize, Vec<u8>), String> {
    if !is_png(data) {
        return Err("Kein PNG".to_owned());
    }
    let mut pos = 8usize;
    let (mut width, mut height, mut depth, mut color_type, mut interlace) = (0usize, 0usize, 0usize, 0u8, 0u8);
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut trns: Vec<u8> = Vec::new();
    let mut idat: Vec<u8> = Vec::new();
    let mut seen_header = false;
    while pos + 8 <= data.len() {
        let len = be32(data, pos).unwrap_or(0) as usize;
        let tag = &data[pos + 4..pos + 8];
        let start = pos + 8;
        let Some(end) = start.checked_add(len).filter(|e| *e <= data.len()) else {
            break;
        };
        let body = &data[start..end];
        match tag {
            b"IHDR" if body.len() >= 13 => {
                width = be32(body, 0).unwrap_or(0) as usize;
                height = be32(body, 4).unwrap_or(0) as usize;
                depth = body[8] as usize;
                color_type = body[9];
                interlace = body[12];
                if body[10] != 0 || body[11] != 0 {
                    return Err("PNG: unbekanntes Kompressions- oder Filterverfahren".to_owned());
                }
                seen_header = true;
            }
            b"PLTE" => palette = body.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect(),
            b"tRNS" => trns = body.to_vec(),
            b"IDAT" => idat.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
        pos = end + 4; // Prüfsumme überspringen
    }
    if !seen_header || width == 0 || height == 0 || width > MAX_PNG_SIDE || height > MAX_PNG_SIDE {
        return Err("PNG: ungültige oder zu große Abmessungen".to_owned());
    }
    let channels = match (color_type, depth) {
        (0, 1 | 2 | 4 | 8 | 16) => 1,
        (2, 8 | 16) => 3,
        (3, 1 | 2 | 4 | 8) => 1,
        (4, 8 | 16) => 2,
        (6, 8 | 16) => 4,
        _ => return Err(format!("PNG: Farbtyp {color_type} mit {depth} Bit wird nicht unterstützt")),
    };
    if color_type == 3 && palette.is_empty() {
        return Err("PNG: Farbpalette fehlt".to_owned());
    }
    let bits_pp = channels * depth;
    let mut raw = Vec::new();
    ZlibDecoder::new(idat.as_slice())
        .take(160 * 1024 * 1024)
        .read_to_end(&mut raw)
        .map_err(|e| format!("PNG: Daten lassen sich nicht entpacken ({e})"))?;

    let format = PngFormat { color_type, depth, palette: &palette, trns: &trns };
    let mut rgba = vec![0u8; width * height * 4];
    let mut cursor = 0usize;
    if interlace == 0 {
        let stride = (width * bits_pp + 7) / 8;
        let pixels = png_unfilter(&raw, &mut cursor, width, height, bits_pp)?;
        for y in 0..height {
            let row = &pixels[y * stride..(y + 1) * stride];
            for x in 0..width {
                rgba[(y * width + x) * 4..(y * width + x) * 4 + 4].copy_from_slice(&png_pixel(row, x, &format));
            }
        }
    } else {
        // Adam7: (x0, y0, dx, dy)
        const PASSES: [(usize, usize, usize, usize); 7] =
            [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)];
        for (x0, y0, dx, dy) in PASSES {
            if width <= x0 || height <= y0 {
                continue;
            }
            let pw = (width - x0 + dx - 1) / dx;
            let ph = (height - y0 + dy - 1) / dy;
            let stride = (pw * bits_pp + 7) / 8;
            let pixels = png_unfilter(&raw, &mut cursor, pw, ph, bits_pp)?;
            for py in 0..ph {
                let row = &pixels[py * stride..(py + 1) * stride];
                for px in 0..pw {
                    let (x, y) = (x0 + px * dx, y0 + py * dy);
                    rgba[(y * width + x) * 4..(y * width + x) * 4 + 4].copy_from_slice(&png_pixel(row, px, &format));
                }
            }
        }
    }
    Ok((width, height, rgba))
}

// ───────────────────────────── Cursor-/Icon-Dateien ─────────────────────────────

/// Kantenlänge eines Bildes im Verzeichnis (DIB oder PNG).
fn image_side(image: &[u8]) -> Result<usize, String> {
    if is_png(image) {
        let w = be32(image, 16).ok_or("PNG ist zu kurz")? as usize;
        let h = be32(image, 20).ok_or("PNG ist zu kurz")? as usize;
        return Ok(w.max(h));
    }
    let info = dib_info(image)?;
    Ok(info.width.max(info.full_height / 2))
}

/// Liest ein Cursor- oder Icon-Bild (`.cur`/`.ico`, auch als `icon`-Chunk einer ANI). Gewählt wird
/// wie bei Windows: das kleinste Bild, das mindestens `wanted` Pixel groß ist, sonst das größte.
pub fn decode_icon(icon: &[u8], wanted: usize) -> Result<Decoded, String> {
    if !is_icon_file(icon) {
        return Err("Nicht unterstütztes Cursorbild".to_owned());
    }
    let is_cursor = u16_at(icon, 2) == Some(2);
    let count = u16_at(icon, 4).unwrap_or(0) as usize;
    if count == 0 || count > 256 || icon.len() < 6 + 16 * count {
        return Err("Nicht unterstütztes Cursorbild".to_owned());
    }
    // (Kantenlänge, Hotspot x, Hotspot y, Bilddaten)
    let mut best: Option<(usize, usize, usize, &[u8])> = None;
    let mut first_error: Option<String> = None;
    for index in 0..count {
        let at = 6 + 16 * index;
        let hot_x = u16_at(icon, at + 4).unwrap_or(0) as usize;
        let hot_y = u16_at(icon, at + 6).unwrap_or(0) as usize;
        let size = u32_at(icon, at + 8).unwrap_or(0) as usize;
        let offset = u32_at(icon, at + 12).unwrap_or(0) as usize;
        let Some(image) = icon.get(offset..offset.saturating_add(size)) else {
            first_error.get_or_insert_with(|| "Cursorbild ist unvollständig".to_owned());
            continue;
        };
        let side = match image_side(image) {
            Ok(side) => side,
            Err(error) => {
                first_error.get_or_insert(error);
                continue;
            }
        };
        let better = match best {
            None => true,
            Some((best_side, ..)) if best_side >= wanted => side >= wanted && side < best_side,
            Some((best_side, ..)) => side >= wanted || side > best_side,
        };
        if better {
            best = Some((side, hot_x, hot_y, image));
        }
    }
    let Some((_, hot_x, hot_y, image)) = best else {
        return Err(first_error.unwrap_or_else(|| "Nicht unterstütztes Cursorbild".to_owned()));
    };
    let (hx, hy) = if is_cursor { (hot_x, hot_y) } else { (0, 0) };
    let frame = if is_png(image) {
        let (width, height, rgba) = decode_png(image)?;
        RawFrame { width, height, hot_x: hx.min(width - 1), hot_y: hy.min(height - 1), rgba }
    } else {
        decode_dib(image, hx, hy)?
    };
    Ok(Decoded { frame, hotspot_known: is_cursor })
}

/// Ein einzelnes Bild aus `.cur`, `.ico` oder `.png`.
pub fn decode_still(data: &[u8], wanted: usize) -> Result<Decoded, String> {
    if is_png(data) {
        let (width, height, rgba) = decode_png(data)?;
        return Ok(Decoded { frame: RawFrame { width, height, hot_x: 0, hot_y: 0, rgba }, hotspot_known: false });
    }
    decode_icon(data, wanted)
}

/// Geschätzter Hotspot für Formate ohne eigenen (.ico, .png), je nach Rolle (Index wie `CURSOR_ROLES`).
pub fn default_hotspot(role_index: Option<usize>, width: usize, height: usize) -> (usize, usize) {
    let (cx, cy) = (width / 2, height / 2);
    match role_index {
        // IBeam, Wait, Crosshair, SizeNS, SizeWE, SizeNWSE, SizeNESW, SizeAll, Person
        Some(2 | 5 | 6 | 9 | 10 | 11 | 12 | 13 | 16) => (cx, cy),
        // UpArrow: Spitze oben in der Mitte
        Some(14) => (cx, 0),
        // Pin: Spitze unten in der Mitte
        Some(15) => (cx, height.saturating_sub(1)),
        // NWPen: Stiftspitze unten links
        Some(7) => (0, height.saturating_sub(1)),
        // Pfeile, Hand und alles Übrige: oben links
        _ => (0, 0),
    }
}

// ───────────────────────────── ANI ─────────────────────────────

/// Aufbau einer ANI-Datei: die Bilder, die Abspielreihenfolge und die Zeit je Schritt.
pub struct AniLayout<'a> {
    pub icons: Vec<&'a [u8]>,
    /// Index in `icons` je Abspielschritt.
    pub steps: Vec<usize>,
    /// Anzeigedauer je Schritt in Jiffies (1/60 s), mindestens 1.
    pub jiffies: Vec<u32>,
}

pub fn parse_ani_layout(data: &[u8]) -> Result<AniLayout<'_>, String> {
    if !is_ani(data) {
        return Err("Ungültige ANI-Datei".to_owned());
    }
    let mut header_jiffies = 3u32;
    let mut rates: Vec<u32> = Vec::new();
    let mut seq: Vec<u32> = Vec::new();
    let mut icons: Vec<&[u8]> = Vec::new();
    let mut pos = 12usize;
    while pos + 8 <= data.len() {
        let tag = &data[pos..pos + 4];
        let size = u32_at(data, pos + 4).unwrap_or(0) as usize;
        let start = pos + 8;
        let Some(end) = start.checked_add(size).filter(|e| *e <= data.len()) else {
            break;
        };
        let payload = &data[start..end];
        if tag == b"anih" && payload.len() >= 32 {
            header_jiffies = u32_at(payload, 28).unwrap_or(3).max(1);
        } else if tag == b"rate" {
            rates = payload.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        } else if tag == b"seq " {
            seq = payload.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        } else if tag == b"LIST" && payload.get(0..4) == Some(&b"fram"[..]) {
            let mut inner = 4usize;
            while inner + 8 <= payload.len() {
                let inner_size = u32_at(payload, inner + 4).unwrap_or(0) as usize;
                let inner_start = inner + 8;
                let Some(inner_end) = inner_start.checked_add(inner_size).filter(|e| *e <= payload.len()) else {
                    break;
                };
                if &payload[inner..inner + 4] == b"icon" {
                    icons.push(&payload[inner_start..inner_end]);
                }
                inner = inner_end + (inner_size & 1);
            }
        }
        pos = end + (size & 1);
    }
    if icons.is_empty() {
        return Err("In der ANI-Datei sind keine Cursorbilder enthalten".to_owned());
    }
    let order: Vec<usize> = if seq.is_empty() { (0..icons.len()).collect() } else { seq.iter().map(|s| *s as usize).collect() };
    let mut steps = Vec::new();
    let mut jiffies = Vec::new();
    for (i, frame) in order.into_iter().enumerate() {
        if frame < icons.len() {
            steps.push(frame);
            jiffies.push(rates.get(i).copied().unwrap_or(header_jiffies).max(1));
        }
    }
    if steps.is_empty() {
        return Err("Die ANI-Datei verweist auf keine vorhandenen Bilder".to_owned());
    }
    Ok(AniLayout { icons, steps, jiffies })
}

fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

/// Macht aus unterschiedlichen Einzelzeiten einen gleichmäßigen Takt: Rückgabe ist, wie oft jeder
/// Schritt im Takt wiederholt wird, und die Bildrate des Takts (Bilder pro Sekunde).
pub fn timeline(jiffies: &[u32]) -> (Vec<usize>, f32) {
    let sum: u64 = jiffies.iter().map(|j| (*j).max(1) as u64).sum();
    let mut tick = jiffies.iter().fold(0u64, |acc, j| gcd(acc, (*j).max(1) as u64)).max(1);
    if sum / tick > MAX_TICKS {
        tick = tick.max((sum + MAX_TICKS - 1) / MAX_TICKS);
    }
    let counts = jiffies.iter().map(|j| (((*j).max(1) as f64 / tick as f64).round() as usize).max(1)).collect();
    (counts, (60.0 / tick as f32).clamp(1.0, 120.0))
}

/// Erstes Bild einer Cursordatei (`.ani`, `.cur`, `.ico` oder `.png`), für Vorschaubilder.
pub fn first_frame(data: &[u8]) -> Option<RawFrame> {
    if is_ani(data) {
        let layout = parse_ani_layout(data).ok()?;
        return decode_icon(layout.icons[layout.steps[0]], usize::MAX).ok().map(|d| d.frame);
    }
    decode_still(data, usize::MAX).ok().map(|d| d.frame)
}

/// Eine Animation für die Vorschau: die Bilder und wann welches wie lange gezeigt wird.
pub struct Animation {
    pub frames: Vec<RawFrame>,
    /// Abspielschritte: (Index in `frames`, Dauer in Jiffies = 1/60 s).
    pub steps: Vec<(usize, u32)>,
}

/// Alle Bilder einer Cursordatei für die Vorschau. Standbilder ergeben genau ein Bild.
/// Lange Animationen werden auf höchstens `max_steps` Schritte ausgedünnt (Gesamtdauer bleibt).
/// `None`, wenn schon das erste Bild nicht lesbar ist (wie bei `first_frame`).
pub fn animation(data: &[u8], wanted: usize, max_steps: usize) -> Option<Animation> {
    if !is_ani(data) {
        let frame = decode_still(data, wanted).ok()?.frame;
        return Some(Animation { frames: vec![frame], steps: vec![(0, 60)] });
    }
    let layout = parse_ani_layout(data).ok()?;
    let chunk = layout.steps.len().div_ceil(max_steps.max(1)).max(1);
    let mut frames = Vec::new();
    // Je Bild der Datei: `None` = noch nicht gelesen, `Some(None)` = nicht lesbar.
    let mut decoded: Vec<Option<Option<usize>>> = vec![None; layout.icons.len()];
    let mut steps: Vec<(usize, u32)> = Vec::new();
    for (icons, jiffies) in layout.steps.chunks(chunk).zip(layout.jiffies.chunks(chunk)) {
        let icon = icons[0];
        let duration = jiffies.iter().fold(0u32, |sum, j| sum.saturating_add(*j));
        let slot = *decoded[icon].get_or_insert_with(|| {
            decode_icon(layout.icons[icon], wanted).ok().map(|d| {
                frames.push(d.frame);
                frames.len() - 1
            })
        });
        match (slot, steps.last_mut()) {
            (Some(index), _) => steps.push((index, duration)),
            // Ein kaputtes Bild verlängert das vorherige.
            (None, Some(last)) => last.1 = last.1.saturating_add(duration),
            (None, None) => return None,
        }
    }
    Some(Animation { frames, steps })
}

// ───────────────────────────── Schreiben ─────────────────────────────

/// Verkleinert ein Bild (Flächenmittel), wenn es größer als `max` ist.
fn shrink(frame: &RawFrame, max: usize) -> RawFrame {
    let side = frame.width.max(frame.height);
    if side <= max {
        return frame.clone();
    }
    let scale = max as f32 / side as f32;
    let new_w = ((frame.width as f32 * scale).round() as usize).max(1);
    let new_h = ((frame.height as f32 * scale).round() as usize).max(1);
    let (sx, sy) = (frame.width as f32 / new_w as f32, frame.height as f32 / new_h as f32);
    let mut rgba = vec![0u8; new_w * new_h * 4];
    for y in 0..new_h {
        let (y0, y1) = (y as f32 * sy, ((y as f32 + 1.0) * sy).min(frame.height as f32));
        for x in 0..new_w {
            let (x0, x1) = (x as f32 * sx, ((x as f32 + 1.0) * sx).min(frame.width as f32));
            let (mut color, mut alpha_sum, mut weight_sum) = ([0.0f32; 3], 0.0f32, 0.0f32);
            for py in (y0.floor() as usize)..(y1.ceil() as usize).min(frame.height) {
                let wy = ((py as f32 + 1.0).min(y1) - (py as f32).max(y0)).max(0.0);
                for px in (x0.floor() as usize)..(x1.ceil() as usize).min(frame.width) {
                    let wx = ((px as f32 + 1.0).min(x1) - (px as f32).max(x0)).max(0.0);
                    let w = wx * wy;
                    let i = (py * frame.width + px) * 4;
                    let a = frame.rgba[i + 3] as f32 / 255.0;
                    for c in 0..3 {
                        color[c] += frame.rgba[i + c] as f32 * a * w;
                    }
                    alpha_sum += a * w;
                    weight_sum += w;
                }
            }
            if alpha_sum > 0.0 && weight_sum > 0.0 {
                let o = (y * new_w + x) * 4;
                for c in 0..3 {
                    rgba[o + c] = (color[c] / alpha_sum).round().clamp(0.0, 255.0) as u8;
                }
                rgba[o + 3] = (alpha_sum / weight_sum * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    RawFrame {
        width: new_w,
        height: new_h,
        hot_x: ((frame.hot_x as f32 / sx).round() as usize).min(new_w - 1),
        hot_y: ((frame.hot_y as f32 / sy).round() as usize).min(new_h - 1),
        rgba,
    }
}

/// Ein `.cur`-Bild mit 32-Bit-DIB (BGRA, von unten nach oben, danach die AND-Maske).
fn build_cur(frame: &RawFrame) -> Vec<u8> {
    let frame = shrink(frame, 256);
    let (w, h) = (frame.width, frame.height);
    let mask_stride = ((w + 31) / 32) * 4;
    let mut dib = Vec::with_capacity(40 + w * h * 4 + mask_stride * h);
    for v in [40u32, w as u32, (h * 2) as u32] {
        dib.extend_from_slice(&v.to_le_bytes());
    }
    dib.extend_from_slice(&1u16.to_le_bytes());
    dib.extend_from_slice(&32u16.to_le_bytes());
    dib.extend_from_slice(&[0u8; 24]);
    for y in (0..h).rev() {
        for x in 0..w {
            let i = (y * w + x) * 4;
            dib.extend_from_slice(&[frame.rgba[i + 2], frame.rgba[i + 1], frame.rgba[i], frame.rgba[i + 3]]);
        }
    }
    for y in (0..h).rev() {
        let mut row = vec![0u8; mask_stride];
        for x in 0..w {
            if frame.rgba[(y * w + x) * 4 + 3] == 0 {
                row[x / 8] |= 0x80 >> (x & 7);
            }
        }
        dib.extend_from_slice(&row);
    }
    let dim = |n: usize| if n >= 256 { 0u8 } else { n as u8 };
    let mut out = vec![0u8, 0, 2, 0, 1, 0, dim(w), dim(h), 0, 0];
    out.extend_from_slice(&(frame.hot_x as u16).to_le_bytes());
    out.extend_from_slice(&(frame.hot_y as u16).to_le_bytes());
    out.extend_from_slice(&(dib.len() as u32).to_le_bytes());
    out.extend_from_slice(&22u32.to_le_bytes());
    out.extend_from_slice(&dib);
    out
}

fn push_chunk(out: &mut Vec<u8>, tag: &[u8], payload: &[u8]) {
    out.extend_from_slice(tag);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    if payload.len() & 1 == 1 {
        out.push(0);
    }
}

/// Baut eine normale ANI-Datei aus Bildern in Abspielreihenfolge (`jiffies` je Bild).
pub fn build_ani(frames: &[RawFrame], jiffies: &[u32]) -> Vec<u8> {
    let rates: Vec<u32> = (0..frames.len()).map(|i| jiffies.get(i).copied().unwrap_or(3).max(1)).collect();
    let mut anih = Vec::with_capacity(36);
    for v in [36u32, frames.len() as u32, frames.len() as u32, 0, 0, 0, 0, rates.first().copied().unwrap_or(3), 1] {
        anih.extend_from_slice(&v.to_le_bytes());
    }
    let mut rate_chunk = Vec::new();
    for r in &rates {
        rate_chunk.extend_from_slice(&r.to_le_bytes());
    }
    let mut fram = b"fram".to_vec();
    for frame in frames {
        push_chunk(&mut fram, b"icon", &build_cur(frame));
    }
    let mut body = b"ACON".to_vec();
    push_chunk(&mut body, b"anih", &anih);
    push_chunk(&mut body, b"rate", &rate_chunk);
    push_chunk(&mut body, b"LIST", &fram);
    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    out
}

/// Schreibt eine ANI-Datei neu, als 32-Bit-Cursor in Abspielreihenfolge. Für Dateien, die Windows
/// nicht laden kann (z. B. ungewöhnliche Bildformate, die MORPHR aber lesen kann).
pub fn rebuild_ani(data: &[u8], wanted: usize) -> Result<Vec<u8>, String> {
    let layout = parse_ani_layout(data)?;
    let mut frames = Vec::new();
    let mut jiffies = Vec::new();
    let mut error = None;
    for (step, &icon_index) in layout.steps.iter().enumerate() {
        match decode_icon(layout.icons[icon_index], wanted) {
            Ok(decoded) => {
                frames.push(decoded.frame);
                jiffies.push(layout.jiffies[step]);
            }
            Err(e) => {
                error.get_or_insert(e);
            }
        }
    }
    if frames.is_empty() {
        return Err(error.unwrap_or_else(|| "Keine lesbaren Cursorbilder".to_owned()));
    }
    Ok(build_ani(&frames, &jiffies))
}

/// Macht aus `.cur`, `.ico` oder `.png` eine einteilige ANI-Datei, die Windows als Cursor laden kann.
pub fn still_to_ani(data: &[u8], wanted: usize, role_index: Option<usize>) -> Result<Vec<u8>, String> {
    let decoded = decode_still(data, wanted)?;
    let mut frame = decoded.frame;
    if !decoded.hotspot_known {
        let (x, y) = default_hotspot(role_index, frame.width, frame.height);
        frame.hot_x = x.min(frame.width - 1);
        frame.hot_y = y.min(frame.height - 1);
    }
    Ok(build_ani(&[frame], &[6]))
}

// ───────────────────────────── Rollen aus Dateinamen ─────────────────────────────

fn normalize_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().flat_map(|c| c.to_lowercase()) {
        match c {
            'ä' => out.push_str("ae"),
            'ö' => out.push_str("oe"),
            'ü' => out.push_str("ue"),
            'ß' => out.push_str("ss"),
            c if c.is_ascii_alphanumeric() => out.push(c),
            _ => {}
        }
    }
    out
}

/// Rolle (Index wie `CURSOR_ROLES`) aus dem Dateinamen, wenn er keine Nummer trägt: erkennt die
/// Windows-Bezeichnungen (z. B. „Normal Select“, „Link Select“) und die deutschen Namen.
pub fn role_index_from_name(stem: &str) -> Option<usize> {
    let n = normalize_name(stem);
    let has = |s: &str| n.contains(s);
    let is = |s: &str| n == s;
    if has("unavailable") || has("notallowed") || has("nichtverfuegbar") || has("verboten") || has("forbidden") || is("no") {
        return Some(8);
    }
    if has("appstarting") || has("workinginbackground") || has("arbeitet") || has("backgroundbusy") || has("hintergrund") {
        return Some(4);
    }
    if has("handwriting") || has("handschrift") || has("nwpen") || has("stift") || is("pen") {
        return Some(7);
    }
    if has("crosshair") || has("precision") || has("fadenkreuz") || has("praezision") {
        return Some(6);
    }
    if has("busy") || has("beschaeftigt") || has("hourglass") || has("sanduhr") || has("loading") || is("wait") || is("working") {
        return Some(5);
    }
    if has("help") || has("hilfe") {
        return Some(3);
    }
    if has("ibeam") || has("textselect") || has("textcursor") || is("text") || is("beam") {
        return Some(2);
    }
    if has("alternate") || has("uparrow") || has("alternative") {
        return Some(14);
    }
    if has("sizeall") || has("move") || has("verschieben") {
        return Some(13);
    }
    if has("diagonal") || has("nwse") || has("nesw") || has("diag") {
        return Some(if has("nesw") || has("diagonal2") || has("diag2") || n.ends_with('2') { 12 } else { 11 });
    }
    if has("sizens") || has("vertical") || has("vertikal") || is("ns") {
        return Some(9);
    }
    if has("sizewe") || has("horizontal") || is("we") {
        return Some(10);
    }
    if has("location") || has("standort") || is("pin") {
        return Some(15);
    }
    if has("person") {
        return Some(16);
    }
    if has("link") || has("hand") {
        return Some(1);
    }
    if has("normalselect") || has("arrow") || has("pointer") || has("zeiger") || is("normal") || is("default") || is("standard") {
        return Some(0);
    }
    None
}

// ───────────────────────────── Tests ─────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::ZlibEncoder;
    use flate2::Compression;
    use std::io::Write;

    fn dib(width: usize, height: usize, bpp: u16, palette: &[[u8; 4]], pixels: &[u8], mask: &[u8]) -> Vec<u8> {
        let mut d = Vec::new();
        for v in [40u32, width as u32, (height * 2) as u32] {
            d.extend_from_slice(&v.to_le_bytes());
        }
        d.extend_from_slice(&1u16.to_le_bytes());
        d.extend_from_slice(&bpp.to_le_bytes());
        d.extend_from_slice(&[0u8; 16]);
        d.extend_from_slice(&(palette.len() as u32).to_le_bytes());
        d.extend_from_slice(&0u32.to_le_bytes());
        for p in palette {
            d.extend_from_slice(p);
        }
        d.extend_from_slice(pixels);
        d.extend_from_slice(mask);
        d
    }

    fn cur(images: &[(u8, u8, (u16, u16), Vec<u8>)], kind: u16) -> Vec<u8> {
        let mut out = vec![0, 0];
        out.extend_from_slice(&kind.to_le_bytes());
        out.extend_from_slice(&(images.len() as u16).to_le_bytes());
        let mut offset = 6 + 16 * images.len();
        for (w, h, hot, data) in images {
            out.extend_from_slice(&[*w, *h, 0, 0]);
            out.extend_from_slice(&hot.0.to_le_bytes());
            out.extend_from_slice(&hot.1.to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(offset as u32).to_le_bytes());
            offset += data.len();
        }
        for (.., data) in images {
            out.extend_from_slice(data);
        }
        out
    }

    fn png(width: u32, height: u32, depth: u8, ctype: u8, extra: &[(&[u8; 4], Vec<u8>)], rows: &[Vec<u8>], filter: u8) -> Vec<u8> {
        let mut raw = Vec::new();
        for row in rows {
            raw.push(filter);
            raw.extend_from_slice(row);
        }
        let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
        z.write_all(&raw).unwrap();
        let idat = z.finish().unwrap();
        let mut out = PNG_SIGNATURE.to_vec();
        let mut chunk = |tag: &[u8], body: &[u8]| {
            out.extend_from_slice(&(body.len() as u32).to_be_bytes());
            out.extend_from_slice(tag);
            out.extend_from_slice(body);
            out.extend_from_slice(&[0, 0, 0, 0]);
        };
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&width.to_be_bytes());
        ihdr.extend_from_slice(&height.to_be_bytes());
        ihdr.extend_from_slice(&[depth, ctype, 0, 0, 0]);
        chunk(b"IHDR", &ihdr);
        for (tag, body) in extra {
            chunk(*tag, body);
        }
        chunk(b"IDAT", &idat);
        chunk(b"IEND", &[]);
        out
    }

    #[test]
    fn animation_thins_long_cursors_but_keeps_duration() {
        let frame = |v: u8| RawFrame { width: 4, height: 4, hot_x: 0, hot_y: 0, rgba: vec![v; 64] };
        let data = build_ani(&[frame(255), frame(200), frame(150), frame(100)], &[3, 6, 3, 6]);
        let all = animation(&data, 128, 90).unwrap();
        assert_eq!(all.steps, vec![(0, 3), (1, 6), (2, 3), (3, 6)]);
        let thin = animation(&data, 128, 2).unwrap();
        assert_eq!(thin.frames.len(), 2);
        assert_eq!(thin.steps, vec![(0, 9), (1, 9)]);
    }

    #[test]
    fn dib_8bit_palette_with_mask() {
        // 2×2: Index 0 = rot, 1 = blau; Zeilen unten→oben: unten [0,1], oben [1,0]; Maske: oben links transparent
        let palette = [[0, 0, 255, 0], [255, 0, 0, 0]];
        let pixels = [0, 1, 0, 0, 1, 0, 0, 0]; // je Zeile auf 4 Byte
        let mask = [0, 0, 0, 0, 0x80, 0, 0, 0]; // Zeile unten (0), Zeile oben: Bit für x=0
        let d = dib(2, 2, 8, &palette, &pixels, &mask);
        let f = decode_dib(&d, 1, 1).unwrap();
        assert_eq!((f.width, f.height), (2, 2));
        assert_eq!(f.rgba[0..4], [0, 0, 255, 0], "oben links: blau, aber transparent");
        assert_eq!(f.rgba[4..8], [255, 0, 0, 255], "oben rechts: rot");
        assert_eq!(f.rgba[8..12], [255, 0, 0, 255], "unten links: rot");
        assert_eq!(f.rgba[12..16], [0, 0, 255, 255], "unten rechts: blau");
    }

    #[test]
    fn dib_24bit_and_32bit_and_1bit() {
        let rgb = dib(1, 1, 24, &[], &[30, 20, 10, 0], &[0, 0, 0, 0]);
        assert_eq!(decode_dib(&rgb, 0, 0).unwrap().rgba, vec![10, 20, 30, 255]);
        let bgra = dib(1, 1, 32, &[], &[30, 20, 10, 99], &[0x80, 0, 0, 0]);
        assert_eq!(decode_dib(&bgra, 0, 0).unwrap().rgba, vec![10, 20, 30, 99], "Alpha des Bildes zählt vor der Maske");
        let no_alpha = dib(1, 1, 32, &[], &[30, 20, 10, 0], &[0x80, 0, 0, 0]);
        assert_eq!(decode_dib(&no_alpha, 0, 0).unwrap().rgba[3], 0, "ohne Alpha entscheidet die Maske");
        let mono = dib(8, 1, 1, &[[0, 0, 0, 0], [255, 255, 255, 0]], &[0b1010_0000, 0, 0, 0], &[0, 0, 0, 0]);
        let f = decode_dib(&mono, 0, 0).unwrap();
        assert_eq!(f.rgba[0..3], [255, 255, 255]);
        assert_eq!(f.rgba[4..7], [0, 0, 0]);
    }

    #[test]
    fn dib_16bit_555_and_bitfields() {
        let v: u16 = 0b0_11111_00000_00000; // Rot
        let d = dib(1, 1, 16, &[], &[v as u8, (v >> 8) as u8, 0, 0], &[0, 0, 0, 0]);
        assert_eq!(decode_dib(&d, 0, 0).unwrap().rgba[0..3], [255, 0, 0]);
    }

    #[test]
    fn dib_without_mask_and_unsupported() {
        let mut d = dib(2, 2, 24, &[], &[1, 2, 3, 4, 5, 6, 0, 0, 7, 8, 9, 10, 11, 12, 0, 0], &[]);
        d[8..12].copy_from_slice(&2i32.to_le_bytes()); // Höhe = Bildhöhe, keine Maske
        let f = decode_dib(&d, 0, 0).unwrap();
        assert_eq!((f.width, f.height), (2, 2));
        assert!(f.rgba.chunks(4).all(|p| p[3] == 255));
        let mut bad = dib(1, 1, 24, &[], &[0, 0, 0, 0], &[0, 0, 0, 0]);
        bad[14..16].copy_from_slice(&7u16.to_le_bytes());
        assert!(decode_dib(&bad, 0, 0).unwrap_err().contains("Nicht unterstütztes"));
        bad[14..16].copy_from_slice(&24u16.to_le_bytes());
        bad[16..20].copy_from_slice(&1u32.to_le_bytes()); // RLE
        assert!(decode_dib(&bad, 0, 0).is_err());
    }

    #[test]
    fn png_rgba_gray_palette_and_filters() {
        let p = png(2, 1, 8, 6, &[], &[vec![1, 2, 3, 4, 5, 6, 7, 8]], 0);
        let (w, h, rgba) = decode_png(&p).unwrap();
        assert_eq!((w, h, rgba), (2, 1, vec![1, 2, 3, 4, 5, 6, 7, 8]));
        // Sub-Filter: zweites Pixel = erstes + Differenz
        let p = png(2, 1, 8, 6, &[], &[vec![10, 20, 30, 40, 1, 1, 1, 1]], 1);
        assert_eq!(decode_png(&p).unwrap().2, vec![10, 20, 30, 40, 11, 21, 31, 41]);
        // Graustufen 2 Bit mit Transparenz (Wert 0 transparent)
        let p = png(4, 1, 2, 0, &[(b"tRNS", vec![0, 0])], &[vec![0b00_01_10_11]], 0);
        let rgba = decode_png(&p).unwrap().2;
        assert_eq!(rgba[3], 0);
        assert_eq!(rgba[4..8], [85, 85, 85, 255]);
        assert_eq!(rgba[12..16], [255, 255, 255, 255]);
        // Palette mit Alpha
        let p = png(2, 1, 8, 3, &[(b"PLTE", vec![255, 0, 0, 0, 255, 0]), (b"tRNS", vec![128])], &[vec![0, 1]], 0);
        let rgba = decode_png(&p).unwrap().2;
        assert_eq!(rgba, vec![255, 0, 0, 128, 0, 255, 0, 255]);
        // 16 Bit RGB
        let p = png(1, 1, 16, 2, &[], &[vec![0xFF, 0x00, 0x80, 0x00, 0x00, 0xFF]], 0);
        assert_eq!(decode_png(&p).unwrap().2, vec![255, 128, 0, 255]);
        assert!(decode_png(b"kein png").is_err());
    }

    #[test]
    fn png_interlaced() {
        // 1×1 mit Adam7: nur Durchgang 1 enthält Daten
        let mut p = png(1, 1, 8, 6, &[], &[vec![9, 8, 7, 6]], 0);
        let ihdr_interlace = 8 + 8 + 12; // Signatur + Chunkkopf + Byte 12 im IHDR
        p[ihdr_interlace] = 1;
        assert_eq!(decode_png(&p).unwrap().2, vec![9, 8, 7, 6]);
    }

    #[test]
    fn cursor_with_png_image_and_hotspot() {
        let p = png(2, 2, 8, 6, &[], &[vec![255, 0, 0, 255, 0, 255, 0, 255], vec![0, 0, 255, 255, 0, 0, 0, 0]], 0);
        let file = cur(&[(2, 2, (1, 1), p)], 2);
        let d = decode_icon(&file, 32).unwrap();
        assert!(d.hotspot_known);
        assert_eq!((d.frame.width, d.frame.hot_x, d.frame.hot_y), (2, 1, 1));
        assert_eq!(d.frame.rgba[0..4], [255, 0, 0, 255]);
    }

    #[test]
    fn ico_has_no_hotspot_and_picks_size() {
        let small = dib(1, 1, 24, &[], &[0, 0, 255, 0], &[0, 0, 0, 0]);
        let big = dib(2, 2, 24, &[], &[0; 16], &[0; 8]);
        let ico = cur(&[(1, 1, (1, 24), small), (2, 2, (1, 24), big)], 1);
        let d = decode_icon(&ico, 2).unwrap();
        assert!(!d.hotspot_known);
        assert_eq!((d.frame.width, d.frame.hot_x, d.frame.hot_y), (2, 0, 0));
        assert_eq!(decode_icon(&ico, 1).unwrap().frame.width, 1);
        assert_eq!(decode_still(&ico, 99).unwrap().frame.width, 2);
    }

    fn ani(icons: &[Vec<u8>], seq: Option<&[u32]>, rate: Option<&[u32]>, header_jiffies: u32) -> Vec<u8> {
        let steps = seq.map_or(icons.len(), |s| s.len());
        let mut anih = Vec::new();
        for v in [36u32, icons.len() as u32, steps as u32, 0, 0, 0, 0, header_jiffies, 1] {
            anih.extend_from_slice(&v.to_le_bytes());
        }
        let mut body = b"ACON".to_vec();
        push_chunk(&mut body, b"anih", &anih);
        if let Some(r) = rate {
            push_chunk(&mut body, b"rate", &r.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>());
        }
        if let Some(s) = seq {
            push_chunk(&mut body, b"seq ", &s.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>());
        }
        let mut fram = b"fram".to_vec();
        for i in icons {
            push_chunk(&mut fram, b"icon", i);
        }
        push_chunk(&mut body, b"LIST", &fram);
        let mut out = b"RIFF".to_vec();
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(&body);
        out
    }

    fn one_pixel_cur(r: u8) -> Vec<u8> {
        cur(&[(1, 1, (0, 0), dib(1, 1, 24, &[], &[0, 0, r, 0], &[0, 0, 0, 0]))], 2)
    }

    #[test]
    fn ani_seq_and_rate_are_read() {
        let data = ani(&[one_pixel_cur(1), one_pixel_cur(2)], Some(&[1, 0, 1, 7]), Some(&[6, 3, 9, 4]), 5);
        let l = parse_ani_layout(&data).unwrap();
        assert_eq!(l.steps, vec![1, 0, 1], "ungültiger Verweis 7 wird übersprungen");
        assert_eq!(l.jiffies, vec![6, 3, 9]);
        let plain_data = ani(&[one_pixel_cur(1), one_pixel_cur(2)], None, None, 4);
        let plain = parse_ani_layout(&plain_data).unwrap();
        assert_eq!((plain.steps, plain.jiffies), (vec![0, 1], vec![4, 4]));
        assert!(parse_ani_layout(b"RIFF....ACON").is_err());
    }

    #[test]
    fn timeline_makes_even_ticks() {
        assert_eq!(timeline(&[3, 3, 3]), (vec![1, 1, 1], 20.0));
        assert_eq!(timeline(&[6, 3, 9]), (vec![2, 1, 3], 20.0));
        assert_eq!(timeline(&[1]), (vec![1], 60.0));
        let (counts, fps) = timeline(&[1000, 1, 1]);
        assert!(counts.iter().sum::<usize>() <= 250, "{counts:?}");
        assert!(fps >= 1.0);
    }

    #[test]
    fn rebuilt_ani_is_plain_32bit_and_keeps_timing() {
        let p = png(1, 1, 8, 6, &[], &[vec![5, 6, 7, 255]], 0);
        let png_cur = cur(&[(1, 1, (0, 0), p)], 2);
        let src = ani(&[png_cur, one_pixel_cur(9)], Some(&[0, 1, 0]), Some(&[2, 4, 6]), 3);
        let rebuilt = rebuild_ani(&src, 32).unwrap();
        let l = parse_ani_layout(&rebuilt).unwrap();
        assert_eq!((l.steps.len(), l.jiffies.clone()), (3, vec![2, 4, 6]));
        for icon in &l.icons {
            let image = &icon[22..];
            assert_eq!(u16_at(image, 14), Some(32));
            assert_eq!(u32_at(image, 16), Some(0));
        }
        let first = decode_icon(l.icons[0], 32).unwrap().frame;
        assert_eq!(first.rgba, vec![5, 6, 7, 255]);
    }

    #[test]
    fn still_becomes_ani_with_role_hotspot() {
        let p = png(4, 4, 8, 6, &[], &vec![vec![0u8; 16]; 4], 0);
        let ani_bytes = still_to_ani(&p, 32, Some(2)).unwrap(); // IBeam → Mitte
        let l = parse_ani_layout(&ani_bytes).unwrap();
        let f = decode_icon(l.icons[0], 32).unwrap().frame;
        assert_eq!((f.hot_x, f.hot_y), (2, 2));
        let pen = still_to_ani(&p, 32, Some(0)).unwrap();
        let f = decode_icon(parse_ani_layout(&pen).unwrap().icons[0], 32).unwrap().frame;
        assert_eq!((f.hot_x, f.hot_y), (0, 0));
        assert!(first_frame(&p).is_some() && first_frame(&ani_bytes).is_some());
        assert!(first_frame(b"abc").is_none());
    }

    #[test]
    fn large_frames_are_shrunk_for_writing() {
        let frame = RawFrame { width: 512, height: 512, hot_x: 256, hot_y: 256, rgba: vec![255; 512 * 512 * 4] };
        let bytes = build_ani(&[frame], &[3]);
        let f = decode_icon(parse_ani_layout(&bytes).unwrap().icons[0], 32).unwrap().frame;
        assert_eq!((f.width, f.height, f.hot_x), (256, 256, 128));
    }

    #[test]
    fn roles_from_names() {
        let cases = [
            ("Normal Select", 0),
            ("Arrow", 0),
            ("Link Select", 1),
            ("Hand", 1),
            ("Text Select", 2),
            ("IBeam", 2),
            ("Help Select", 3),
            ("Working in Background", 4),
            ("Busy", 5),
            ("Precision Select", 6),
            ("Handwriting", 7),
            ("Unavailable", 8),
            ("Vertical Resize", 9),
            ("Horizontal Resize", 10),
            ("Diagonal Resize 1", 11),
            ("Diagonal Resize 2", 12),
            ("Move", 13),
            ("Alternate Select", 14),
            ("Location Select", 15),
            ("Person Select", 16),
            ("Nicht_verfügbar", 8),
            ("Größe_vertikal", 9),
            ("Beschäftigt", 5),
        ];
        for (name, role) in cases {
            assert_eq!(role_index_from_name(name), Some(role), "{name}");
        }
        assert_eq!(role_index_from_name("preview"), None);
        assert_eq!(role_index_from_name("logo"), None);
    }
}
