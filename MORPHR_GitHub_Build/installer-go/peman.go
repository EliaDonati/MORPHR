package main

// Bettet ein Manifest als Ressource (RT_MANIFEST, Nr. 1) in eine 64-Bit-EXE ein, die noch gar
// keine Ressourcen hat (so wie die mit Rust gebaute morphr.exe). Dafür wird ein neuer Abschnitt
// ".rsrc" ans Ende angehängt; alle vorhandenen Bytes bleiben unverändert. Das ersetzt mt.exe
// aus dem Windows-SDK. Reine Logik ohne Windows-Aufrufe, daher auch unter Linux testbar.

import (
	"encoding/binary"
	"errors"
	"fmt"
)

func alignUp(v, a uint32) uint32 { return (v + a - 1) / a * a }

// embedManifest gibt eine Kopie von exe zurück, in der `manifest` als Ressource steckt.
func embedManifest(exe, manifest []byte) ([]byte, error) {
	le := binary.LittleEndian
	if len(exe) < 0x200 || exe[0] != 'M' || exe[1] != 'Z' {
		return nil, errors.New("keine gültige EXE-Datei")
	}
	peOff := int(le.Uint32(exe[0x3c:]))
	if peOff < 0 || peOff+24 > len(exe) || string(exe[peOff:peOff+4]) != "PE\x00\x00" {
		return nil, errors.New("PE-Kopf nicht gefunden")
	}
	coff := peOff + 4
	if le.Uint16(exe[coff:]) != 0x8664 {
		return nil, errors.New("nur 64-Bit-EXE (amd64) wird unterstützt")
	}
	nSections := int(le.Uint16(exe[coff+2:]))
	optSize := int(le.Uint16(exe[coff+16:]))
	opt := coff + 20
	if opt+optSize > len(exe) || le.Uint16(exe[opt:]) != 0x20b || optSize < 112+16*8 {
		return nil, errors.New("Optionaler PE-Kopf (PE32+) nicht gefunden")
	}
	sectionAlign := le.Uint32(exe[opt+32:])
	fileAlign := le.Uint32(exe[opt+36:])
	sizeOfHeaders := le.Uint32(exe[opt+60:])
	nDirs := le.Uint32(exe[opt+108:])
	if sectionAlign == 0 || fileAlign == 0 || nDirs < 3 {
		return nil, errors.New("unerwartete PE-Kopfwerte")
	}
	resDir := opt + 112 + 2*8
	if le.Uint32(exe[resDir:]) != 0 || le.Uint32(exe[resDir+4:]) != 0 {
		return nil, errors.New("die EXE enthält bereits Ressourcen (Icon/Manifest eingebettet)")
	}

	// Abschnittstabelle lesen: höchste Adresse, Dateiende der Rohdaten, Platz für einen Eintrag.
	secTable := opt + optSize
	var nextRVA, rawEnd uint32
	for i := 0; i < nSections; i++ {
		s := secTable + i*40
		if s+40 > len(exe) {
			return nil, errors.New("Abschnittstabelle abgeschnitten")
		}
		if string(exe[s:s+5]) == ".rsrc" {
			return nil, errors.New("Abschnitt .rsrc existiert bereits")
		}
		va, vs := le.Uint32(exe[s+12:]), le.Uint32(exe[s+8:])
		rp, rs := le.Uint32(exe[s+20:]), le.Uint32(exe[s+16:])
		if end := alignUp(va+vs, sectionAlign); end > nextRVA {
			nextRVA = end
		}
		if end := rp + rs; end > rawEnd {
			rawEnd = end
		}
	}
	newHeader := secTable + nSections*40
	if uint32(newHeader+40) > sizeOfHeaders {
		return nil, errors.New("kein Platz für einen weiteren Abschnitt im PE-Kopf")
	}
	for _, b := range exe[newHeader : newHeader+40] {
		if b != 0 {
			return nil, errors.New("Abschnittstabelle hat keinen freien Eintrag")
		}
	}
	if uint32(len(exe)) > rawEnd {
		rawEnd = uint32(len(exe)) // angehängte Daten (Overlay) bleiben vor dem neuen Abschnitt
	}

	// Ressourcenbaum: Wurzel -> Typ 24 (RT_MANIFEST) -> Name 1 -> Sprache 0 -> Daten.
	const (
		offType = 24
		offLang = 48
		offData = 72
		offBlob = 88
	)
	rsrc := make([]byte, offBlob+len(manifest))
	dir := func(at int, id uint32, childOff uint32, isDir bool) {
		// IMAGE_RESOURCE_DIRECTORY (16 Bytes) mit genau einem ID-Eintrag
		le.PutUint16(rsrc[at+14:], 1)
		le.PutUint32(rsrc[at+16:], id)
		if isDir {
			childOff |= 0x80000000
		}
		le.PutUint32(rsrc[at+20:], childOff)
	}
	dir(0, 24, offType, true)
	dir(offType, 1, offLang, true)
	dir(offLang, 0, offData, false)
	rva := nextRVA
	le.PutUint32(rsrc[offData:], rva+offBlob)
	le.PutUint32(rsrc[offData+4:], uint32(len(manifest)))
	copy(rsrc[offBlob:], manifest)

	rawSize := alignUp(uint32(len(rsrc)), fileAlign)
	rawPtr := alignUp(rawEnd, fileAlign)
	out := make([]byte, int(rawPtr+rawSize))
	copy(out, exe)
	copy(out[rawPtr:], rsrc)

	// Neuer Abschnittseintrag
	h := out[newHeader:]
	copy(h, ".rsrc")
	le.PutUint32(h[8:], uint32(len(rsrc)))
	le.PutUint32(h[12:], rva)
	le.PutUint32(h[16:], rawSize)
	le.PutUint32(h[20:], rawPtr)
	le.PutUint32(h[36:], 0x40000040) // lesbar, initialisierte Daten

	// Kopfwerte nachführen
	le.PutUint16(out[coff+2:], uint16(nSections+1))
	le.PutUint32(out[opt+8:], le.Uint32(out[opt+8:])+rawSize) // SizeOfInitializedData
	le.PutUint32(out[opt+56:], alignUp(rva+uint32(len(rsrc)), sectionAlign))
	le.PutUint32(out[opt+64:], 0) // Prüfsumme: für Programme nicht erforderlich
	le.PutUint32(out[resDir:], rva)
	le.PutUint32(out[resDir+4:], uint32(len(rsrc)))
	return out, nil
}

// manifestWithUIAccess macht aus dem mitgelieferten Manifest eines mit uiAccess="true".
func manifestWithUIAccess(m []byte) ([]byte, error) {
	const from, to = `uiAccess="false"`, `uiAccess="true"`
	s := string(m)
	i := indexOf(s, from)
	if i < 0 {
		return nil, fmt.Errorf("im Manifest fehlt %s", from)
	}
	return []byte(s[:i] + to + s[i+len(from):]), nil
}

func indexOf(s, sub string) int {
	for i := 0; i+len(sub) <= len(s); i++ {
		if s[i:i+len(sub)] == sub {
			return i
		}
	}
	return -1
}
