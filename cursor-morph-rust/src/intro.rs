//! Einführung: Rundgang durch die App (erster Start) und Neuheiten (nach Updates).
//! Reine Daten und Logik ohne UI, damit alles testbar bleibt.

use crate::update::{is_newer, parse_version};

pub struct Release {
    pub version: &'static str,
    pub title: &'static str,
    pub items: &'static [&'static str],
}

/// Neueste Version zuerst. Bei jeder neuen Version hier oben einen Eintrag ergänzen.
pub const CHANGELOG: &[Release] = &[
    Release {
        version: "0.31.3",
        title: "Flüssigere Übergangs-Vorschau",
        items: &["Die Vorschau in den Tabs „Effekte“ und „Physik“ läuft jetzt mit der Bildrate deines Monitors (außer im Sparmodus)"],
    },
    Release {
        version: "0.31.2",
        title: "Mehrere Filter pro Paket",
        items: &["Ein Cursor-Paket zum Herunterladen kann jetzt in mehreren Filtern gleichzeitig erscheinen"],
    },
    Release {
        version: "0.31.0",
        title: "Animierte Paket-Vorschau",
        items: &["Fährst du im Tab „Pakete“ über ein Cursor-Paket, spielt die Vorschau die Animationen aller Cursor ab"],
    },
    Release {
        version: "0.30.3",
        title: "Paket-Suche und Ordner",
        items: &[
            "Neues Suchfeld im Tab „Pakete“: filtert deine Pakete und die Liste zum Herunterladen",
            "Eigene Ordner für deine Cursor-Pakete: Ordner anlegen und Pakete mit „In Ordner“ hineinschieben, um sie zu ordnen",
        ],
    },
    Release {
        version: "0.30.2",
        title: "Vorschau bleibt stehen, Morph läuft nach Update weiter",
        items: &[
            "Nach einem Update startet MORPHR den Live-Morph wieder von selbst, wenn er vorher lief",
            "Links (Vorschau) und rechts (Einstellungen) scrollen getrennt: Die Vorschau bleibt sichtbar, auch wenn du bei den Cursor-Paketen weit nach unten scrollst",
        ],
    },
    Release {
        version: "0.30.1",
        title: "Vorschau der Cursor-Pakete links",
        items: &[
            "Links oben zeigt die Vorschau jetzt alle Cursor des Pakets; im Tab „Pakete“ wechselt sie, wenn du mit der Maus über ein anderes Paket fährst",
            "Die Übergangs-Vorschau (Von/Nach) gibt es nur noch in den Tabs „Effekte“ und „Physik“, wo man die Wirkung der Einstellungen sehen muss; sonst wird sie nicht mehr berechnet",
        ],
    },
    Release {
        version: "0.30.0",
        title: "Schneefall im Hintergrund",
        items: &[
            "Schneeflocken fallen hinter den Karten durchs Fenster, große nahe Flocken fallen schneller als kleine ferne",
            "Unter System → Schneefall kannst du ihn ausschalten und Menge und Tempo einstellen",
            "Der Schnee bewegt sich nur, solange das Fenster im Vordergrund ist; ausgeschaltet kostet er nichts",
        ],
    },
    Release {
        version: "0.29.6",
        title: "Einstellungen durchsuchen",
        items: &[
            "Neues Suchfeld über den Tabs (oder mit Strg+F): findet jede Einstellung in allen Tabs und springt direkt dorthin",
            "Die Suche versteht auch Englisch, Französisch, Spanisch und Italienisch, ignoriert Groß-/Kleinschreibung, Akzente und Umlaute („grösse“, „groesse“ und „Größe“ sind gleich)",
            "Bei Tippfehlern oder nur teilweise passenden Wörtern zeigt MORPHR ähnliche Einstellungen an",
            "Die gefundene Einstellung wird kurz farbig hervorgehoben",
        ],
    },
    Release {
        version: "0.29.5",
        title: "Pakete-Tab ruhiger, gewähltes Paket bleibt nach dem Neustart",
        items: &[
            "Im Pakete-Tab hat die Vorschau immer dieselbe Höhe, die Kacheln springen nicht mehr, wenn du mit der Maus darüberfährst",
            "Nach einem Windows-Neustart ist wieder das Cursor-Paket aktiv, das du gewählt hast",
        ],
    },
    Release {
        version: "0.29.4",
        title: "Viel mehr Cursor-Formate",
        items: &[
            "Cursor-Dateien werden jetzt auch als PNG-Bild, mit 1, 4, 8, 16 und 24 Bit sowie mit Farbpalette gelesen",
            "Animationen mit eigener Abspielreihenfolge (seq) und unterschiedlichen Zeiten je Bild laufen richtig",
            "Ein ZIP darf .cur-, .ico- und .png-Dateien enthalten, nicht nur .ani",
            "Dateien ohne Nummer werden an Windows-Namen erkannt (z. B. „Normal Select“, „Link Select“, „Busy“)",
            "Kann Windows eine Datei nicht laden, schreibt MORPHR sie als normalen 32-Bit-Cursor neu",
        ],
    },
    Release {
        version: "0.29.3",
        title: "Cursor mit mehreren Bildgrößen starten zuverlässiger",
        items: &[
            "Lehnt Windows Cursor mit mehreren Bildgrößen je Frame beim Start ab (z. B. Prism Drift oder Sticker), legt MORPHR automatisch eine schlanke Kopie mit einem Bild pro Frame an",
            "Die Fehlermeldung beim Start nennt jetzt mögliche Gründe; Details stehen im Log",
        ],
    },
    Release {
        version: "0.29.2",
        title: "Pack-Vorschau und Qualitäten",
        items: &[
            "Tab „Pakete“: Die Vorschau zeigt alle Cursor eines Pakets und wechselt, wenn du mit der Maus über ein anderes Paket fährst",
            "Pakete gibt es in 64×64, 128×128 und 256×256: Die Qualität wählst du vor dem Herunterladen",
            "Schon vor dem Herunterladen siehst du neben jedem Paket seine Cursor (die Vorschau-Datei wird danach sofort gelöscht)",
            "Beim Entfernen eines Pakets werden auch seine Vorschau-Dateien und Reste gelöscht",
            "Cursor mit mehreren Bildgrößen in einer Datei (z. B. die Sticker-Pakete mit 256×256 und 96×96) werden jetzt gelesen",
        ],
    },
    Release {
        version: "0.28.0",
        title: "Einführung und Pack-Download",
        items: &[
            "Rundgang durch die ganze App beim ersten Start",
            "Diese Neuheiten-Anzeige nach jedem Update (jederzeit wieder aufrufbar im Tab „System“)",
            "Cursor-Pakete lassen sich im Tab „Pakete“ von GitHub herunterladen – der Installer bleibt klein",
            "Ordner im GitHub-Ordner CursorPacks erscheinen in der App als Ordner; Pakete einzeln oder alle zusammen installieren",
        ],
    },
    Release {
        version: "0.27.1",
        title: "Weniger Grafiklast",
        items: &[
            "Das offene Fenster belastet die Grafikkarte deutlich weniger",
            "Dauer-Animationen im Fenster sind abschaltbar (Tab „System“)",
        ],
    },
    Release {
        version: "0.27.0",
        title: "Pro-App-Regeln",
        items: &["Profil oder Paket wechselt automatisch je nach Programm im Vordergrund (Tab „Apps“, standardmäßig aus)"],
    },
    Release {
        version: "0.26.0",
        title: "Klick-Wellen-Farben",
        items: &["Farbe der Klick-Wellen wählbar: Standard, Cursorfarbe oder eigene Farbe"],
    },
    Release {
        version: "0.25.0",
        title: "Cursor-Pakete und Profile teilen",
        items: &[
            "Neuer Tab „Pakete“: Bibliothek mit Vorschau, Umschalten ohne Neustart",
            "Profile exportieren und importieren",
        ],
    },
    Release {
        version: "0.24.4",
        title: "Vollbild-Verbesserungen",
        items: &[
            "Im Vollbild zeigt Windows den normalen Zeiger",
            "Kein Flackern mehr beim Tippen",
        ],
    },
    Release {
        version: "0.24.0",
        title: "Signiertes Setup",
        items: &["Das Setup ist signiert und kann UIAccess einrichten"],
    },
    Release {
        version: "0.22.0",
        title: "Update per Klick",
        items: &["„Jetzt aktualisieren“ lädt und installiert die neue Version direkt aus der App"],
    },
    Release {
        version: "0.20.0",
        title: "Update-Hinweis",
        items: &["MORPHR erkennt neue Versionen auf GitHub (abschaltbar im Tab „System“)"],
    },
    Release {
        version: "0.19.0",
        title: "Funken-Schweif",
        items: &["Neuer Effekt: Funken hinter dem Cursor"],
    },
    Release {
        version: "0.18.1",
        title: "Normales Setup",
        items: &["Installation über einen gewohnten Setup-Assistenten"],
    },
    Release {
        version: "0.18.0",
        title: "Weiche Oberfläche",
        items: &["Sanfte Animationen in der Oberfläche (abschaltbar)"],
    },
    Release {
        version: "0.17.0",
        title: "Morph-Kurven",
        items: &["7 Morph-Verläufe zur Auswahl", "Versionsanzeige im Tab „System“"],
    },
    Release {
        version: "0.16.0",
        title: "Grundausstattung",
        items: &[
            "Absturzschutz mit Wächter: Der normale Cursor kommt immer zurück",
            "V-Sync, Schatten, Bewegungsunschärfe und Cursor-Glühen",
            "Physik, Klick-Wellen, Profile, Tray-Menü, Komfort-Funktionen",
            "Ladebildschirm",
        ],
    },
];

pub struct TourStep {
    /// Tab, der bei diesem Schritt geöffnet wird (None = bleibt).
    pub tab: Option<&'static str>,
    pub title: &'static str,
    pub text: &'static str,
}

pub const TOUR: &[TourStep] = &[
    TourStep {
        tab: Some("cursor"),
        title: "Willkommen bei MORPHR",
        text: "MORPHR verwandelt deinen Mauszeiger fließend von einer Form in die nächste – auf dem ganzen Desktop. Dieser kurze Rundgang zeigt dir alles Wichtige. Du kannst ihn jederzeit überspringen.",
    },
    TourStep {
        tab: Some("cursor"),
        title: "Vorschau der Cursor",
        text: "Links siehst du alle Cursor des gewählten Pakets. Im Tab „Pakete“ zeigt die Vorschau das Paket unter der Maus. Den Übergang von einem Cursor zum nächsten (VON/NACH, „Übergang abspielen“) findest du in den Tabs „Effekte“ und „Physik“.",
    },
    TourStep {
        tab: Some("cursor"),
        title: "Auf dem Desktop",
        text: "„Live-Morph starten“ lässt den Morph auf deinem echten Cursor laufen. „Pausieren“ zeigt kurz den normalen Cursor, „Original-Cursor wiederherstellen“ bringt ihn sicher zurück – auch nach einem Absturz.",
    },
    TourStep {
        tab: Some("cursor"),
        title: "Tab Cursor",
        text: "Hier stellst du Größe, Morph-Zeit und Verlauf (7 Kurven) ein. Auch V-Sync für ruhigere Bewegung findest du hier.",
    },
    TourStep {
        tab: Some("packs"),
        title: "Tab Pakete",
        text: "Cursor-Pakete verwalten: Bibliothek mit Vorschau, Umschalten ohne Neustart. Unter „Pakete herunterladen“ holst du Pakete von GitHub (z. B. „Fluids Blue“), eigene ZIPs fügst du mit „Pakete hinzufügen“ hinzu.",
    },
    TourStep {
        tab: Some("effects"),
        title: "Tab Effekte",
        text: "Schatten, Bewegungsunschärfe, Cursor-Glühen, Funken-Schweif und Klick-Wellen – jeder Effekt lässt sich einzeln ein- und ausschalten.",
    },
    TourStep {
        tab: Some("physics"),
        title: "Tab Physik",
        text: "Der Cursor reagiert auf Bewegung und Klicks: Neigung, Dämpfung und Eindrücken beim Klicken sind einstellbar.",
    },
    TourStep {
        tab: Some("comfort"),
        title: "Tab Komfort",
        text: "Atmen/Wackeln im Ruhezustand, Schütteln zum Wiederfinden des Cursors und der Ladebildschirm.",
    },
    TourStep {
        tab: Some("profiles"),
        title: "Tab Profile",
        text: "Speichere deine Einstellungen als Profil, nutze Vorlagen und exportiere oder importiere Profile, um sie zu teilen.",
    },
    TourStep {
        tab: Some("hotkeys"),
        title: "Tab Tastenkürzel",
        text: "Steuere MORPHR per Tastenkürzel, auch wenn das Fenster im Hintergrund ist.",
    },
    TourStep {
        tab: Some("apps"),
        title: "Tab Apps",
        text: "Optional: Für ein Programm (z. B. ein Spiel) automatisch ein anderes Profil oder Cursor-Paket verwenden. Standardmäßig ausgeschaltet.",
    },
    TourStep {
        tab: Some("system"),
        title: "Tab System",
        text: "Mit Windows starten, Absturzschutz, Vollbild-Verhalten, Update-Prüfung mit „Jetzt aktualisieren“ und UIAccess. Hier startest du auch diesen Rundgang erneut.",
    },
    TourStep {
        tab: Some("performance"),
        title: "Tab Leistung",
        text: "Live-Werte zu Frames und Frame-Budget. Wenn dein PC Mühe hat, findest du hier passende Stellschrauben.",
    },
    TourStep {
        tab: Some("cursor"),
        title: "Fertig!",
        text: "Wenn du das Fenster schließt, läuft MORPHR im Tray-Symbol (Infobereich) weiter. Viel Spaß!",
    },
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    Off,
    Tour(usize),
    WhatsNew { since: String },
}

/// Entscheidet beim Start, was gezeigt wird.
/// `seen` = zuletzt gesehene Version (leer = nie), `first_run` = keine Einstellungsdatei vorhanden.
pub fn startup_mode(seen: &str, first_run: bool, current: &str) -> Mode {
    if parse_version(seen).is_some() {
        if is_newer(current, seen) {
            return Mode::WhatsNew { since: seen.to_owned() };
        }
        return Mode::Off;
    }
    if first_run {
        Mode::Tour(0)
    } else {
        // Bestehende Installation ohne Eintrag: alle Neuheiten zeigen.
        Mode::WhatsNew { since: "0.0.0".to_owned() }
    }
}

/// Alle Einträge, die neuer als `since` und nicht neuer als `current` sind (neueste zuerst).
pub fn releases_since<'a>(since: &str, current: &str) -> Vec<&'a Release> {
    CHANGELOG
        .iter()
        .filter(|r| is_newer(r.version, since) && !is_newer(r.version, current))
        .collect()
}

/// Tab-Schlüssel → Index in der Tab-Reihenfolge der App.
#[cfg(test)]
pub fn tab_index(key: &str) -> Option<usize> {
    ["cursor", "packs", "effects", "physics", "comfort", "profiles", "hotkeys", "apps", "system", "performance"]
        .iter()
        .position(|k| *k == key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changelog_is_sorted_and_parseable() {
        for r in CHANGELOG {
            assert!(parse_version(r.version).is_some(), "{}", r.version);
            assert!(!r.items.is_empty());
        }
        for pair in CHANGELOG.windows(2) {
            assert!(is_newer(pair[0].version, pair[1].version), "{} vor {}", pair[0].version, pair[1].version);
        }
    }

    #[test]
    fn newest_entry_matches_cargo_version() {
        assert_eq!(CHANGELOG[0].version, env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn tour_tabs_are_valid() {
        for s in TOUR {
            if let Some(t) = s.tab {
                assert!(tab_index(t).is_some(), "{t}");
            }
        }
        assert!(TOUR.len() >= 2);
    }

    #[test]
    fn startup_logic() {
        assert_eq!(startup_mode("", true, "0.28.0"), Mode::Tour(0));
        assert_eq!(startup_mode("", false, "0.28.0"), Mode::WhatsNew { since: "0.0.0".into() });
        assert_eq!(startup_mode("0.27.0", false, "0.28.0"), Mode::WhatsNew { since: "0.27.0".into() });
        assert_eq!(startup_mode("0.28.0", false, "0.28.0"), Mode::Off);
        assert_eq!(startup_mode("0.29.0", false, "0.28.0"), Mode::Off);
        assert_eq!(startup_mode("quatsch", true, "0.28.0"), Mode::Tour(0));
    }

    #[test]
    fn releases_since_filters() {
        let all = releases_since("0.0.0", "0.31.3");
        assert_eq!(all.len(), CHANGELOG.len());
        let few = releases_since("0.27.0", "0.30.1");
        assert_eq!(few.len(), 9);
        assert_eq!(few[0].version, "0.30.1");
        assert!(releases_since("0.30.1", "0.30.1").is_empty());
        // Wer 0.28.0 hat, sieht die Neuheiten von 0.29.2 bis 0.30.1.
        assert_eq!(releases_since("0.28.0", "0.30.1").len(), 7);
        // Wer 0.29.5 hat, sieht die Suche, den Schneefall und die neue Vorschau.
        assert_eq!(releases_since("0.29.5", "0.30.1").len(), 3);
        // Ältere Stände zählen nur bis zur eigenen Version.
        assert_eq!(releases_since("0.29.5", "0.29.6").len(), 1);
    }
}
