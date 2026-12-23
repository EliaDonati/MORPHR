//! Suche in den Einstellungen (nur `std`, ohne egui).
//!
//! - Findet Einstellungen und Gruppen aus allen Tabs, auch in anderen Sprachen: zu jedem Eintrag
//!   gibt es Suchwörter auf Deutsch, Englisch, Französisch, Spanisch und Italienisch.
//! - Unempfindlich gegen Groß-/Kleinschreibung, Akzente und Umlaute: „Größe“, „Grösse“, „groesse“
//!   und „GROSSE“ sind dasselbe (`fold`).
//! - Tippfehler-tolerant: „schaten“, „shadwo“ oder „autostrat“ finden trotzdem etwas. Solche und
//!   teilweise passende Treffer stehen getrennt als „ähnlich“ unter den genauen Treffern.
//!
//! Die Liste `ENTRIES` wird aus den Aufrufen in `ui.rs` abgeleitet. Der Test
//! `index_matches_ui_source` prüft in beide Richtungen, dass sie zum Quelltext passt:
//! Jede Beschriftung im Index muss in `ui.rs` vorkommen, und jede Einstellung in den
//! `tab_*`-Funktionen muss im Index stehen. Eine neue Einstellung ohne Indexeintrag
//! lässt also den Test scheitern, statt unauffindbar zu bleiben. Für jeden Eintrag müssen
//! außerdem Suchwörter in allen Sprachen vorhanden sein.

use std::sync::OnceLock;

/// Eine auffindbare Einstellung (oder Gruppenüberschrift).
#[derive(Debug, PartialEq, Eq)]
pub struct Entry {
    /// Tab-Schlüssel wie in `CursorApp::tab_from_key` („cursor“, „packs“, …).
    pub tab: &'static str,
    /// Überschrift der Gruppe, zu der die Einstellung gehört (leer, wenn keine).
    pub section: &'static str,
    pub label: &'static str,
    /// Hilfetext der Einstellung (wird mit durchsucht).
    pub tip: &'static str,
    /// Weitere deutsche Suchwörter (Synonyme).
    pub de: &'static str,
    /// Suchwörter auf Englisch, Französisch, Spanisch und Italienisch.
    pub en: &'static str,
    pub fr: &'static str,
    pub es: &'static str,
    pub it: &'static str,
    /// `true` bei einer Gruppenüberschrift.
    pub group: bool,
}

/// Tab-Schlüssel und Anzeigename (gleiche Reihenfolge wie die Tab-Leiste).
pub const TAB_TITLES: [(&str, &str); 10] = [
    ("cursor", "Cursor"),
    ("packs", "Pakete"),
    ("effects", "Effekte"),
    ("physics", "Physik"),
    ("comfort", "Komfort"),
    ("profiles", "Profile"),
    ("apps", "Apps"),
    ("hotkeys", "Tastenkürzel"),
    ("system", "System"),
    ("performance", "Leistung"),
];

pub fn tab_title(key: &str) -> &'static str {
    TAB_TITLES.iter().find(|(k, _)| *k == key).map_or("", |(_, title)| title)
}

#[rustfmt::skip]
pub static ENTRIES: &[Entry] = &[
    Entry { tab: "cursor", section: "", label: "Cursorgröße", tip: "", de: "", en: "cursor size scale zoom bigger smaller", fr: "taille curseur echelle zoom agrandir reduire", es: "tamano cursor escala zoom agrandar reducir", it: "dimensione cursore scala zoom ingrandire ridurre", group: true },
    Entry { tab: "cursor", section: "Cursorgröße", label: "Größe im Live-Morph", tip: "Skaliert den gemorphten Cursor um den Hotspot. Die Windows-Cursorgröße bleibt unverändert.", de: "skalierung zoom grösse gross klein cursorgrösse", en: "size scale zoom live morph", fr: "taille echelle zoom morphing en direct", es: "tamano escala zoom morph en vivo", it: "dimensione scala zoom morph dal vivo", group: false },
    Entry { tab: "cursor", section: "", label: "Morph-Zeit", tip: "", de: "", en: "morph time duration transition", fr: "duree transition morphing temps", es: "duracion transicion tiempo morph", it: "durata transizione tempo morph", group: true },
    Entry { tab: "cursor", section: "Morph-Zeit", label: "Dauer des Übergangs", tip: "Wie lange das Überblenden von einem Cursor zum nächsten dauert.", de: "geschwindigkeit überblenden morphen zeit schnell langsam", en: "transition duration speed fade blend", fr: "duree transition vitesse fondu", es: "duracion transicion velocidad fundido", it: "durata transizione velocita dissolvenza", group: false },
    Entry { tab: "cursor", section: "Morph-Zeit", label: "Verlauf", tip: "", de: "easing kurve ease übergang", en: "curve easing progression timing", fr: "courbe acceleration progression", es: "curva aceleracion progresion", it: "curva accelerazione andamento", group: false },
    Entry { tab: "cursor", section: "", label: "Cursor-Animationen (.ani)", tip: "", de: "", en: "animated cursors ani animation", fr: "curseurs animes animation ani", es: "cursores animados animacion ani", it: "cursori animati animazione ani", group: true },
    Entry { tab: "cursor", section: "Cursor-Animationen (.ani)", label: "Tempo", tip: "1× entspricht der in der .ani-Datei gespeicherten Bildrate.", de: "animation ani geschwindigkeit speed", en: "speed tempo rate animation", fr: "vitesse tempo rythme", es: "velocidad ritmo tempo", it: "velocita ritmo tempo", group: false },
    Entry { tab: "cursor", section: "", label: "Bildrate des Overlays", tip: "", de: "fps vsync frames", en: "overlay frame rate fps refresh", fr: "images par seconde fps superposition taux", es: "fotogramas fps superposicion tasa", it: "fotogrammi fps sovrapposizione frequenza", group: true },
    Entry { tab: "cursor", section: "Bildrate des Overlays", label: "V-Sync (Bildrate = Monitor)", tip: "Das Overlay wird genau so oft gezeichnet, wie der Monitor unter dem Mauszeiger Bilder anzeigt (z. B. 120 FPS nur bei 120 Hz). Spart Rechenzeit, weil keine Bilder entstehen, die nie angezeigt werden.", de: "vsync fps bildrate monitor hertz hz", en: "vsync vertical sync monitor refresh hz fps", fr: "vsync synchronisation verticale ecran frequence hz", es: "vsync sincronizacion vertical monitor frecuencia hz", it: "vsync sincronizzazione verticale monitor frequenza hz", group: false },
    Entry { tab: "cursor", section: "Bildrate des Overlays", label: "Bildrate", tip: "Feste Anzahl Bilder pro Sekunde, unabhängig vom Monitor.", de: "fps frames hertz hz", en: "frame rate fps frames per second", fr: "fps images par seconde cadence", es: "fps fotogramas por segundo tasa", it: "fps fotogrammi al secondo frequenza", group: false },
    Entry { tab: "effects", section: "", label: "Schatten", tip: "Schatten unter dem Cursor.", de: "shadow dunkel", en: "shadow drop shadow dark", fr: "ombre portee", es: "sombra", it: "ombra", group: false },
    Entry { tab: "effects", section: "Schatten", label: "Deckkraft", tip: "", de: "", en: "opacity transparency alpha", fr: "opacite transparence", es: "opacidad transparencia", it: "opacita trasparenza", group: false },
    Entry { tab: "effects", section: "Schatten", label: "Weichzeichnung", tip: "", de: "", en: "blur soften smooth", fr: "flou adoucir", es: "desenfoque suavizar", it: "sfocatura sfumatura", group: false },
    Entry { tab: "effects", section: "Schatten", label: "Versatz horizontal", tip: "", de: "", en: "offset horizontal x shift", fr: "decalage horizontal x", es: "desplazamiento horizontal x", it: "spostamento orizzontale x", group: false },
    Entry { tab: "effects", section: "Schatten", label: "Versatz vertikal", tip: "", de: "", en: "offset vertical y shift", fr: "decalage vertical y", es: "desplazamiento vertical y", it: "spostamento verticale y", group: false },
    Entry { tab: "effects", section: "Schatten", label: "Cursor-Glühen", tip: "Farbiger Schein um die Form des Cursors.", de: "glow leuchten schein licht", en: "glow halo light aura", fr: "lueur halo lumiere aura", es: "brillo resplandor halo luz", it: "bagliore alone luce aura", group: false },
    Entry { tab: "effects", section: "Cursor-Glühen", label: "Farbe", tip: "", de: "", en: "color colour tint hue", fr: "couleur teinte", es: "color tono", it: "colore tinta", group: false },
    Entry { tab: "effects", section: "Cursor-Glühen", label: "Reichweite", tip: "Wie weit der Schein reicht (bei Cursorgröße 1×). Er wächst mit der Cursorgröße.", de: "", en: "range reach radius distance", fr: "portee rayon distance", es: "alcance radio distancia", it: "portata raggio distanza", group: false },
    Entry { tab: "effects", section: "Cursor-Glühen", label: "Stärke", tip: "Deckkraft des Scheins direkt am Cursor.", de: "", en: "strength intensity amount power", fr: "force intensite quantite", es: "fuerza intensidad cantidad", it: "forza intensita quantita", group: false },
    Entry { tab: "effects", section: "Cursor-Glühen", label: "Farbträgheit", tip: "Wie weich die Scheinfarbe der Cursorfarbe folgt, z. B. bei animierten Cursorn und beim Morphen. 0 = springt sofort, höher = gleitet langsam.", de: "", en: "color inertia lag smoothing follow", fr: "inertie couleur retard lissage", es: "inercia color retardo suavizado", it: "inerzia colore ritardo smorzamento", group: false },
    Entry { tab: "effects", section: "Cursor-Glühen", label: "Bewegungsunschärfe", tip: "Schweif bei schneller Mausbewegung.", de: "motion blur schweif verwischen", en: "motion blur trail smear", fr: "flou de mouvement traine", es: "desenfoque de movimiento estela", it: "sfocatura di movimento scia", group: false },
    Entry { tab: "effects", section: "Bewegungsunschärfe", label: "Stärke", tip: "Belichtungszeit der Unschärfe.", de: "", en: "strength intensity amount power", fr: "force intensite quantite", es: "fuerza intensidad cantidad", it: "forza intensita quantita", group: false },
    Entry { tab: "effects", section: "Bewegungsunschärfe", label: "Funken-Schweif", tip: "Kleine Funken oder Sterne, die der Cursor bei schneller Bewegung hinterlässt.", de: "partikel sterne trail sparks funken", en: "sparks trail particles stars sparkle", fr: "etincelles traine particules etoiles", es: "chispas estela particulas estrellas", it: "scintille scia particelle stelle", group: false },
    Entry { tab: "effects", section: "Funken-Schweif", label: "Form", tip: "", de: "", en: "shape form type", fr: "forme type", es: "forma tipo", it: "forma tipo", group: false },
    Entry { tab: "effects", section: "Funken-Schweif", label: "Farbe", tip: "", de: "", en: "color colour tint hue", fr: "couleur teinte", es: "color tono", it: "colore tinta", group: false },
    Entry { tab: "effects", section: "Funken-Schweif", label: "Dichte", tip: "Wie viele Funken entstehen.", de: "", en: "density amount count", fr: "densite quantite nombre", es: "densidad cantidad numero", it: "densita quantita numero", group: false },
    Entry { tab: "effects", section: "Funken-Schweif", label: "Lebensdauer", tip: "Wie lange ein Funke sichtbar bleibt.", de: "", en: "lifetime lifespan duration fade", fr: "duree de vie longevite", es: "vida util duracion", it: "durata di vita", group: false },
    Entry { tab: "effects", section: "Funken-Schweif", label: "Größe", tip: "", de: "", en: "size scale", fr: "taille echelle", es: "tamano escala", it: "dimensione scala", group: false },
    Entry { tab: "effects", section: "Funken-Schweif", label: "Klick-Wellen", tip: "Ringe, die beim Klicken vom Mauszeiger ausgehen.", de: "ripple klick ringe welle maus", en: "click ripples waves rings", fr: "ondes de clic ondulations cercles", es: "ondas de clic ondulaciones anillos", it: "onde di clic increspature anelli", group: false },
    Entry { tab: "effects", section: "Klick-Wellen", label: "Größe", tip: "", de: "", en: "size scale", fr: "taille echelle", es: "tamano escala", it: "dimensione scala", group: false },
    Entry { tab: "effects", section: "Klick-Wellen", label: "Dauer", tip: "", de: "", en: "duration length time", fr: "duree temps", es: "duracion tiempo", it: "durata tempo", group: false },
    Entry { tab: "effects", section: "Klick-Wellen", label: "Deckkraft", tip: "", de: "", en: "opacity transparency alpha", fr: "opacite transparence", es: "opacidad transparencia", it: "opacita trasparenza", group: false },
    Entry { tab: "effects", section: "Klick-Wellen", label: "Farbe", tip: "", de: "", en: "color colour tint hue", fr: "couleur teinte", es: "color tono", it: "colore tinta", group: false },
    Entry { tab: "profiles", section: "", label: "Profile", tip: "", de: "preset vorlage laden löschen", en: "profiles presets", fr: "profils preselections", es: "perfiles preajustes", it: "profili preimpostazioni", group: true },
    Entry { tab: "profiles", section: "", label: "Aktuelle Einstellungen speichern", tip: "", de: "sichern neues profil name", en: "save current settings new profile", fr: "enregistrer reglages actuels nouveau profil", es: "guardar ajustes actuales nuevo perfil", it: "salva impostazioni attuali nuovo profilo", group: true },
    Entry { tab: "profiles", section: "", label: "Teilen: Export und Import", tip: "", de: "exportieren importieren teilen datei code", en: "share export import profile file code", fr: "partager exporter importer profil fichier", es: "compartir exportar importar perfil archivo", it: "condividi esporta importa profilo file", group: true },
    Entry { tab: "apps", section: "", label: "Pro-App-Regeln", tip: "", de: "programm anwendung wechseln automatisch", en: "per app rules program switch automatic", fr: "regles par application programme automatique", es: "reglas por aplicacion programa automatico", it: "regole per app programma automatico", group: true },
    Entry { tab: "apps", section: "Pro-App-Regeln", label: "Profil oder Paket je Programm wechseln", tip: "Standardmäßig aus. Wirkt nur bei laufendem Live-Morph.", de: "", en: "switch profile pack per program app", fr: "changer profil pack par programme application", es: "cambiar perfil paquete por programa aplicacion", it: "cambia profilo pacchetto per programma applicazione", group: false },
    Entry { tab: "apps", section: "", label: "Regeln", tip: "", de: "programm exe prozess zuordnung", en: "rules program exe process mapping", fr: "regles programme exe processus", es: "reglas programa exe proceso", it: "regole programma exe processo", group: true },
    Entry { tab: "apps", section: "", label: "Programm hinzufügen", tip: "", de: "exe prozess anwendung", en: "add program application exe", fr: "ajouter programme application exe", es: "anadir programa aplicacion exe", it: "aggiungi programma applicazione exe", group: true },
    Entry { tab: "packs", section: "", label: "Cursor-Pakete", tip: "", de: "zip sammlung vorschau auswählen entfernen löschen hinzufügen", en: "cursor packs themes library zip collection remove delete add", fr: "packs de curseurs themes bibliotheque zip supprimer ajouter", es: "paquetes de cursores temas biblioteca zip eliminar anadir", it: "pacchetti cursori temi libreria zip rimuovi aggiungi", group: true },
    Entry { tab: "packs", section: "", label: "Pakete herunterladen", tip: "", de: "download online github qualität pixel 64 128 256 internet", en: "download packs online quality resolution 64 128 256 pixels", fr: "telecharger packs en ligne qualite resolution pixels", es: "descargar paquetes en linea calidad resolucion pixeles", it: "scarica pacchetti online qualita risoluzione pixel", group: true },
    Entry { tab: "comfort", section: "", label: "Ruhezustand", tip: "", de: "idle atmen wackeln leerlauf still", en: "idle rest breathing wiggle standby", fr: "inactivite repos respiration tremblement veille", es: "inactividad reposo respirar temblar espera", it: "inattivita riposo respiro tremolio attesa", group: true },
    Entry { tab: "comfort", section: "Ruhezustand", label: "Wartezeit", tip: "So lange muss die Maus still stehen, bis es beginnt.", de: "", en: "wait time delay timeout idle", fr: "delai attente temps inactivite", es: "tiempo de espera retraso inactividad", it: "tempo di attesa ritardo inattivita", group: false },
    Entry { tab: "comfort", section: "Ruhezustand", label: "Stärke", tip: "Beim Atmen die Grössenänderung, beim Wackeln der Drehwinkel.", de: "", en: "strength intensity amount power", fr: "force intensite quantite", es: "fuerza intensidad cantidad", it: "forza intensita quantita", group: false },
    Entry { tab: "comfort", section: "Ruhezustand", label: "Tempo", tip: "Wie schnell geatmet bzw. gewackelt wird.", de: "", en: "speed tempo rate animation", fr: "vitesse tempo rythme", es: "velocidad ritmo tempo", it: "velocita ritmo tempo", group: false },
    Entry { tab: "comfort", section: "", label: "Schütteln zum Wiederfinden", tip: "", de: "shake wiederfinden finden vergrössern grösse mausbewegung", en: "shake to find locate cursor enlarge", fr: "secouer pour retrouver localiser curseur agrandir", es: "agitar para encontrar localizar cursor agrandar", it: "scuoti per trovare localizzare cursore ingrandire", group: true },
    Entry { tab: "comfort", section: "Schütteln zum Wiederfinden", label: "Cursor beim Schütteln vergrössern", tip: "Fährst du die Maus schnell hin und her, wird der Cursor kurz gross, damit du ihn wiederfindest.", de: "", en: "enlarge cursor on shake bigger", fr: "agrandir le curseur en secouant", es: "agrandar cursor al agitar", it: "ingrandisci cursore scuotendo", group: false },
    Entry { tab: "comfort", section: "Schütteln zum Wiederfinden", label: "Vergrösserung", tip: "Auf diese Grösse wächst der Cursor (zusätzlich zur eingestellten Cursorgrösse).", de: "", en: "magnification enlargement scale factor zoom", fr: "agrandissement facteur zoom", es: "ampliacion factor zoom", it: "ingrandimento fattore zoom", group: false },
    Entry { tab: "comfort", section: "Schütteln zum Wiederfinden", label: "Empfindlichkeit", tip: "Höher: Schon kleine, schnelle Bewegungen lösen es aus. Niedriger: Es braucht ein kräftiges Schütteln.", de: "", en: "sensitivity threshold responsiveness", fr: "sensibilite seuil reactivite", es: "sensibilidad umbral respuesta", it: "sensibilita soglia reattivita", group: false },
    Entry { tab: "comfort", section: "Schütteln zum Wiederfinden", label: "Haltedauer", tip: "So lange bleibt der Cursor nach dem Schütteln gross.", de: "", en: "hold duration stay time how long", fr: "duree de maintien rester temps", es: "duracion de mantenimiento permanecer tiempo", it: "durata di mantenimento restare tempo", group: false },
    Entry { tab: "physics", section: "", label: "Cursor-Physik", tip: "Der Cursor reagiert auf Bewegung und Klicks.", de: "feder neigung dehnung wippen bounce", en: "cursor physics spring tilt stretch bounce", fr: "physique du curseur ressort inclinaison etirement rebond", es: "fisica del cursor resorte inclinacion estiramiento rebote", it: "fisica del cursore molla inclinazione allungamento rimbalzo", group: false },
    Entry { tab: "physics", section: "", label: "Vorlagen", tip: "", de: "", en: "templates presets", fr: "modeles preselections", es: "plantillas preajustes", it: "modelli preimpostazioni", group: true },
    Entry { tab: "physics", section: "", label: "Feinabstimmung", tip: "", de: "", en: "fine tuning adjustment tweak", fr: "reglage fin ajustement", es: "ajuste fino afinar", it: "regolazione fine messa a punto", group: true },
    Entry { tab: "physics", section: "Feinabstimmung", label: "Neigung", tip: "Neigung bei Seitwärtsbewegung.", de: "", en: "tilt lean slant", fr: "inclinaison penchant", es: "inclinacion ladeo", it: "inclinazione pendenza", group: false },
    Entry { tab: "physics", section: "Feinabstimmung", label: "Dehnung", tip: "Dehnung in Bewegungsrichtung.", de: "", en: "stretch squash elongate", fr: "etirement allongement", es: "estiramiento alargamiento", it: "allungamento stiramento", group: false },
    Entry { tab: "physics", section: "Feinabstimmung", label: "Federhärte", tip: "Rückstellkraft der Feder.", de: "", en: "spring stiffness tension", fr: "raideur ressort tension", es: "rigidez resorte tension", it: "rigidita molla tensione", group: false },
    Entry { tab: "physics", section: "Feinabstimmung", label: "Dämpfung", tip: "Niedrig = der Cursor wippt nach.", de: "", en: "damping friction wobble", fr: "amortissement frottement oscillation", es: "amortiguacion friccion oscilacion", it: "smorzamento attrito oscillazione", group: false },
    Entry { tab: "physics", section: "Feinabstimmung", label: "Einfedern beim Klick", tip: "", de: "", en: "squash on click press compress", fr: "compression au clic ecrasement", es: "compresion al hacer clic aplastar", it: "compressione al clic schiacciamento", group: false },
    Entry { tab: "physics", section: "", label: "Bewegung", tip: "", de: "", en: "movement motion", fr: "mouvement", es: "movimiento", it: "movimento", group: true },
    Entry { tab: "physics", section: "Bewegung", label: "Empfindlichkeit", tip: "Wie stark die Mausgeschwindigkeit wirkt.", de: "", en: "sensitivity threshold responsiveness", fr: "sensibilite seuil reactivite", es: "sensibilidad umbral respuesta", it: "sensibilita soglia reattivita", group: false },
    Entry { tab: "physics", section: "Bewegung", label: "Totzone", tip: "Unterhalb dieser Geschwindigkeit bleibt der Cursor ruhig.", de: "", en: "dead zone deadzone threshold minimum speed", fr: "zone morte seuil vitesse minimale", es: "zona muerta umbral velocidad minima", it: "zona morta soglia velocita minima", group: false },
    Entry { tab: "physics", section: "Bewegung", label: "Neigung senkrecht", tip: "Anteil der senkrechten Bewegung an der Neigung.", de: "", en: "vertical tilt", fr: "inclinaison verticale", es: "inclinacion vertical", it: "inclinazione verticale", group: false },
    Entry { tab: "physics", section: "Bewegung", label: "Richtungsfolge", tip: "Wie schnell die Dehnung der Bewegungsrichtung folgt (niedrig = träge).", de: "", en: "direction follow tracking stretch direction", fr: "suivi de direction", es: "seguimiento de direccion", it: "inseguimento direzione", group: false },
    Entry { tab: "physics", section: "Bewegung", label: "Neigung umkehren", tip: "", de: "", en: "invert tilt reverse flip", fr: "inverser inclinaison", es: "invertir inclinacion", it: "inverti inclinazione", group: false },
    Entry { tab: "physics", section: "", label: "Klick-Feder", tip: "", de: "", en: "click spring press bounce", fr: "ressort de clic rebond", es: "resorte de clic rebote", it: "molla del clic rimbalzo", group: true },
    Entry { tab: "physics", section: "Klick-Feder", label: "Geschwindigkeit", tip: "Faktor der Federhärte.", de: "", en: "speed velocity rate", fr: "vitesse rapidite", es: "velocidad rapidez", it: "velocita rapidita", group: false },
    Entry { tab: "physics", section: "Klick-Feder", label: "Dämpfung", tip: "Niedrig = der Cursor wippt nach.", de: "", en: "damping friction wobble", fr: "amortissement frottement oscillation", es: "amortiguacion friccion oscilacion", it: "smorzamento attrito oscillazione", group: false },
    Entry { tab: "hotkeys", section: "", label: "Globale Tastenkürzel", tip: "Funktionieren überall in Windows, solange MORPHR läuft (auch im Hintergrund).", de: "shortcut tastatur hotkey strg alt umschalt belegung", en: "global hotkeys keyboard shortcuts keys", fr: "raccourcis clavier globaux touches", es: "atajos de teclado globales teclas", it: "scorciatoie da tastiera globali tasti", group: false },
    Entry { tab: "system", section: "", label: "Mit Windows starten", tip: "Live-Morph startet beim Anmelden im Hintergrund.", de: "autostart start anmelden hintergrund boot", en: "start with windows autostart startup boot login run at startup", fr: "demarrer avec windows demarrage automatique ouverture de session", es: "iniciar con windows inicio automatico arranque", it: "avvia con windows avvio automatico accesso", group: false },
    Entry { tab: "system", section: "", label: "Oberfläche", tip: "", de: "", en: "interface user interface appearance window ui", fr: "interface apparence fenetre", es: "interfaz apariencia ventana", it: "interfaccia aspetto finestra", group: true },
    Entry { tab: "system", section: "Oberfläche", label: "Animationen", tip: "Weiche Übergänge bei Schaltern, Tabs, Buttons und dem Logo. Aus: alles springt sofort (spart etwas Strom, wenn das Fenster offen ist).", de: "bewegung weich übergänge reduce motion", en: "animations motion transitions reduce motion", fr: "animations mouvement transitions reduire", es: "animaciones movimiento transiciones reducir", it: "animazioni movimento transizioni ridurre", group: false },
    Entry { tab: "system", section: "Oberfläche", label: "Dauer-Animationen im Fenster", tip: "Pulsierendes „LIVE“ und animierte Cursor in der Vorschau. Jedes Bild zeichnet das ganze Fenster neu und belastet die Grafikkarte. Aus (empfohlen): im Ruhezustand zeichnet das Fenster kaum etwas.", de: "bewegung pulsieren live dauer animation", en: "continuous animations pulsing live window", fr: "animations continues pulsation fenetre", es: "animaciones continuas pulsante ventana", it: "animazioni continue pulsazione finestra", group: false },
    Entry { tab: "system", section: "", label: "Schneefall", tip: "", de: "winter schnee flocken weihnachten hintergrund", en: "snow snowfall winter flakes christmas background", fr: "neige chute de neige flocons hiver fond", es: "nieve nevada copos invierno fondo", it: "neve nevicata fiocchi inverno sfondo", group: true },
    Entry { tab: "system", section: "Schneefall", label: "Schneefall im Hintergrund", tip: "Schneeflocken fallen hinter den Karten durchs Fenster. Sie bewegen sich nur, solange das Fenster im Vordergrund ist, und zeichnen es dabei etwa 30-mal pro Sekunde neu. Aus: kein Schnee und keine zusätzliche Last.", de: "schnee ausschalten abschalten winter animation", en: "snow background falling snowflakes switch off disable", fr: "neige arriere-plan flocons desactiver", es: "nieve fondo copos desactivar", it: "neve sfondo fiocchi disattivare", group: false },
    Entry { tab: "system", section: "Schneefall", label: "Schneeflocken", tip: "Wie viele Flocken gleichzeitig zu sehen sind. Weniger Flocken sparen etwas Grafikkarte.", de: "menge anzahl wenig viel schnee", en: "amount number of snowflakes count", fr: "quantite nombre de flocons", es: "cantidad numero de copos", it: "quantita numero di fiocchi", group: false },
    Entry { tab: "system", section: "Schneefall", label: "Schnee-Tempo", tip: "Wie schnell die Flocken fallen. Kleiner Wert: ruhiger Schnee.", de: "geschwindigkeit fallen langsam schnell schnee", en: "speed snow fall rate slow fast", fr: "vitesse chute neige lent rapide", es: "velocidad caida nieve lento rapido", it: "velocita caduta neve lento veloce", group: false },
    Entry { tab: "system", section: "", label: "Ladebildschirm", tip: "", de: "loading splash warten", en: "loading screen splash progress", fr: "ecran de chargement progression", es: "pantalla de carga progreso", it: "schermata di caricamento avanzamento", group: true },
    Entry { tab: "system", section: "Ladebildschirm", label: "Ladebildschirm anzeigen", tip: "Zeigt einen Hinweis über dem Fenster, solange MORPHR etwas lädt (Cursor-Pack, Cursorformen, Anwenden). Er verlängert keinen Vorgang.", de: "", en: "show loading screen splash", fr: "afficher ecran de chargement", es: "mostrar pantalla de carga", it: "mostra schermata di caricamento", group: false },
    Entry { tab: "system", section: "Ladebildschirm", label: "Anzeige ab", tip: "Erst wenn ein Vorgang so lange dauert, erscheint der Ladebildschirm. Kurze Vorgänge blitzen so nicht auf. Vorgänge, die das Fenster kurz einfrieren, zeigen ihn sofort.", de: "", en: "show after delay threshold seconds", fr: "afficher apres delai secondes", es: "mostrar despues retraso segundos", it: "mostra dopo ritardo secondi", group: false },
    Entry { tab: "system", section: "", label: "Absturzschutz", tip: "", de: "watchdog crash wächter", en: "crash protection watchdog safety", fr: "protection contre les plantages surveillant", es: "proteccion contra fallos vigilante", it: "protezione da crash controllo", group: true },
    Entry { tab: "system", section: "Absturzschutz", label: "Wächter-Prozess", tip: "Ein winziger Hilfsprozess gibt dir den Mauszeiger zurück, falls MORPHR abstürzt oder beendet wird, ohne die Cursor freizugeben.", de: "watchdog absturz crash schutz", en: "watchdog process guard helper", fr: "processus surveillant garde", es: "proceso vigilante guardian", it: "processo di controllo guardiano", group: false },
    Entry { tab: "system", section: "", label: "Cursor-Paket", tip: "", de: "zip wählen datei", en: "cursor pack zip choose file select", fr: "pack de curseurs zip choisir fichier", es: "paquete de cursores zip elegir archivo", it: "pacchetto cursori zip scegli file", group: true },
    Entry { tab: "system", section: "", label: "Vollbild-Programme", tip: "", de: "spiel spiele video fullscreen game vollbild", en: "fullscreen programs games video pause", fr: "programmes plein ecran jeux video pause", es: "programas pantalla completa juegos video pausa", it: "programmi a schermo intero giochi video pausa", group: true },
    Entry { tab: "system", section: "Vollbild-Programme", label: "Wenn ein Spiel oder Video den ganzen Bildschirm belegt", tip: "", de: "", en: "when a game or video fills the screen fullscreen behavior", fr: "quand un jeu ou une video occupe l ecran plein ecran", es: "cuando un juego o video ocupa la pantalla", it: "quando un gioco o video occupa lo schermo", group: false },
    Entry { tab: "system", section: "", label: "Anzeige über Systemfenstern", tip: "", de: "taskmanager uiaccess uac sperrbildschirm", en: "display above system windows task manager uac uiaccess secure desktop", fr: "affichage au dessus des fenetres systeme gestionnaire des taches uac", es: "mostrar sobre ventanas del sistema administrador de tareas uac", it: "visualizza sopra le finestre di sistema gestione attivita uac", group: true },
    Entry { tab: "system", section: "", label: "Dateien", tip: "", de: "ordner log settings ini zurücksetzen reset konfiguration", en: "files folder log settings ini reset configuration", fr: "fichiers dossier journal parametres reinitialiser configuration", es: "archivos carpeta registro ajustes restablecer configuracion", it: "file cartella registro impostazioni reimposta configurazione", group: true },
    Entry { tab: "system", section: "", label: "Über MORPHR", tip: "", de: "version update rundgang neuheiten changelog tour info", en: "about version info update tour whats new changelog", fr: "a propos version infos mise a jour visite nouveautes", es: "acerca de version informacion actualizacion tour novedades", it: "informazioni versione aggiornamento tour novita", group: true },
    Entry { tab: "system", section: "Über MORPHR", label: "Beim Start nach Updates suchen", tip: "Fragt einmal pro Start die neueste Versionsnummer bei GitHub ab (api.github.com). Es werden keine Daten über dich oder dein System gesendet.", de: "update aktualisierung version github", en: "check for updates on startup automatic update version", fr: "rechercher les mises a jour au demarrage automatique version", es: "buscar actualizaciones al iniciar automatica version", it: "cerca aggiornamenti all avvio automatico versione", group: false },
    Entry { tab: "performance", section: "", label: "Sparmodus", tip: "", de: "akku cpu eco energie batterie arbeitsspeicher", en: "power saving eco mode battery low power", fr: "economie d energie mode eco batterie", es: "ahorro de energia modo eco bateria", it: "risparmio energetico modalita eco batteria", group: true },
    Entry { tab: "performance", section: "Sparmodus", label: "Akku, CPU und Arbeitsspeicher sparen", tip: "", de: "", en: "save battery cpu memory ram power", fr: "economiser batterie processeur memoire", es: "ahorrar bateria procesador memoria", it: "risparmiare batteria processore memoria", group: false },
    Entry { tab: "performance", section: "", label: "Echtzeit-Messwerte", tip: "", de: "fps cpu leistung messung auslastung", en: "realtime metrics performance fps cpu stats", fr: "mesures en temps reel performances fps processeur", es: "metricas en tiempo real rendimiento fps procesador", it: "metriche in tempo reale prestazioni fps processore", group: true },
    Entry { tab: "performance", section: "", label: "Renderzeit pro Frame (letzte Sekunden)", tip: "", de: "frame zeit ruckeln diagramm", en: "render time per frame graph stutter frametime", fr: "temps de rendu par image graphique saccades", es: "tiempo de renderizado por fotograma grafico tirones", it: "tempo di rendering per fotogramma grafico scatti", group: true },
    Entry { tab: "hotkeys", section: "Globale Tastenkürzel", label: "Standard wiederherstellen", tip: "", de: "", en: "restore defaults reset hotkeys", fr: "restaurer valeurs par defaut raccourcis", es: "restaurar valores predeterminados atajos", it: "ripristina predefiniti scorciatoie", group: false },
    Entry { tab: "system", section: "Cursor-Paket", label: "Anderes Cursor-ZIP wählen …", tip: "", de: "", en: "choose another cursor zip file browse", fr: "choisir un autre zip de curseurs parcourir", es: "elegir otro zip de cursores examinar", it: "scegli un altro zip di cursori sfoglia", group: false },
    Entry { tab: "system", section: "Dateien", label: "Alle Einstellungen zurücksetzen", tip: "", de: "", en: "reset all settings factory defaults", fr: "reinitialiser tous les parametres par defaut usine", es: "restablecer todos los ajustes valores de fabrica", it: "reimposta tutte le impostazioni predefinite di fabbrica", group: false },
    Entry { tab: "system", section: "Über MORPHR", label: "Rundgang ansehen", tip: "", de: "", en: "view tour introduction walkthrough tutorial", fr: "voir la visite guidee introduction tutoriel", es: "ver recorrido introduccion tutorial", it: "vedi tour introduzione tutorial", group: false },
    Entry { tab: "system", section: "Über MORPHR", label: "Neuheiten ansehen", tip: "", de: "", en: "view whats new changelog release notes", fr: "voir les nouveautes notes de version", es: "ver novedades notas de la version", it: "vedi novita note di rilascio", group: false },
    Entry { tab: "system", section: "Über MORPHR", label: "Jetzt prüfen", tip: "", de: "", en: "check now update", fr: "verifier maintenant mise a jour", es: "comprobar ahora actualizacion", it: "controlla ora aggiornamento", group: false },
];

/// Vergleichsform eines Textes: Kleinbuchstaben, ohne Akzente und Umlaute, `ß` → `ss`,
/// Umschreibungen `ae`/`oe`/`ue` wie `ä`/`ö`/`ü`. Beide Seiten eines Vergleichs werden so
/// gefaltet, darum findet „groesse“ auch „Größe“ und „démarrage“ auch „demarrage“.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(|c| c.to_lowercase()) {
        match c {
            'ä' | 'à' | 'á' | 'â' | 'ã' | 'å' | 'æ' => out.push('a'),
            'ë' | 'è' | 'é' | 'ê' => out.push('e'),
            'ï' | 'ì' | 'í' | 'î' => out.push('i'),
            'ö' | 'ò' | 'ó' | 'ô' | 'õ' | 'œ' => out.push('o'),
            'ü' | 'ù' | 'ú' | 'û' => out.push('u'),
            'ç' => out.push('c'),
            'ñ' => out.push('n'),
            'ß' => out.push_str("ss"),
            _ => out.push(c),
        }
    }
    out.replace("ae", "a").replace("oe", "o").replace("ue", "u")
}

fn words(folded: &str) -> Vec<String> {
    folded
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Füllwörter (gefaltet), die aus einer Suchanfrage wie „how to change size“ entfernt werden.
const STOPWORDS: &[&str] = &[
    "a", "an", "the", "to", "of", "in", "on", "for", "how", "i", "my", "me", "do", "is", "can", "and",
    "et", "le", "la", "les", "un", "une", "des", "du", "de", "el", "los", "las", "y", "o", "una", "il",
    "lo", "di", "per", "e", "der", "die", "das", "den", "dem", "und", "zu", "zum", "zur", "wie", "ich",
    "mein", "meine", "von", "im", "am", "mit", "ein", "eine", "ist", "wo", "was",
    // Allgemeine Verben und Fragewörter („wie ändere ich …“, „how to change …“).
    "change", "changer", "cambiar", "cambiare", "modificar", "modifica", "modifier", "modify", "adjust",
    "ajustar", "regler", "regolare", "set", "andern", "aendern", "einstellen", "anpassen", "please",
    "bitte", "comment", "como", "come", "where", "ou", "donde", "dove", "what", "que", "quoi", "est",
];

fn query_terms(query: &str) -> Vec<String> {
    let all = words(&fold(query));
    let meaningful: Vec<String> = all.iter().filter(|w| !STOPWORDS.contains(&w.as_str())).cloned().collect();
    if meaningful.is_empty() {
        all
    } else {
        meaningful
    }
}

/// Gehören die Wörter zum selben Stamm (Einzahl/Mehrzahl, Endungen)? Sie müssen mindestens
/// 5 Buchstaben gemeinsam anfangen und sich danach nur in höchstens zwei Endbuchstaben
/// unterscheiden: „aggiornamento“ ~ „aggiornamenti“, „update“ ~ „updates“. Ein Tippfehler in der
/// Wortmitte („schaten“ statt „schatten“) gehört nicht dazu, der zählt als „ähnlich“.
fn same_stem(a: &str, b: &str) -> bool {
    let common = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    let tail_a = a.chars().count() - common;
    let tail_b = b.chars().count() - common;
    common >= 5 && tail_a <= 2 && tail_b <= 2
}

/// Alles, was zum Vergleichen eines Eintrags gebraucht wird (einmal berechnet).
struct Prepared {
    label: String,
    label_words: Vec<String>,
    section_words: Vec<String>,
    tab_words: Vec<String>,
    keyword_words: Vec<String>,
    tip: String,
}

fn prepared() -> &'static [Prepared] {
    static CACHE: OnceLock<Vec<Prepared>> = OnceLock::new();
    CACHE.get_or_init(|| {
        ENTRIES
            .iter()
            .map(|e| {
                let label = fold(e.label);
                let keywords = format!("{} {} {} {} {}", e.de, e.en, e.fr, e.es, e.it);
                Prepared {
                    label_words: words(&label),
                    label,
                    section_words: words(&fold(e.section)),
                    tab_words: words(&fold(tab_title(e.tab))),
                    keyword_words: words(&fold(&keywords)),
                    tip: fold(e.tip),
                }
            })
            .collect()
    })
}

/// Edit-Distanz mit Vertauschung benachbarter Buchstaben als eine Änderung (Tippfehler).
fn edit_distance(a: &[char], b: &[char]) -> usize {
    let (n, m) = (a.len(), b.len());
    let mut d = vec![vec![0usize; m + 1]; n + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for j in 0..=m {
        d[0][j] = j;
    }
    for i in 1..=n {
        for j in 1..=m {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut best = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(d[i - 2][j - 2] + 1);
            }
            d[i][j] = best;
        }
    }
    d[n][m]
}

/// Wie viele Tippfehler bei einem Suchwort dieser Länge erlaubt sind.
fn allowed_typos(len: usize) -> usize {
    match len {
        0..=3 => 0,
        4..=6 => 1,
        _ => 2,
    }
}

/// Kleinste Distanz des Suchworts zu einem der Wörter (auch zum gleich langen Wortanfang,
/// damit ein unvollständig getipptes Wort mit Tippfehler noch passt).
fn fuzzy_distance(term: &[char], word_list: &[String]) -> Option<usize> {
    let allowed = allowed_typos(term.len());
    if allowed == 0 {
        return None;
    }
    let mut best: Option<usize> = None;
    for word in word_list {
        let w: Vec<char> = word.chars().collect();
        if w.len() + allowed < term.len() {
            continue;
        }
        let mut d = edit_distance(term, &w);
        if w.len() > term.len() {
            d = d.min(edit_distance(term, &w[..term.len()]));
        }
        if d <= allowed && best.map_or(true, |b| d < b) {
            best = Some(d);
        }
    }
    best
}

/// Trefferpunkte eines Suchworts für einen Eintrag: (Punkte, genau?). `None` = passt nicht.
fn term_score(p: &Prepared, term: &str) -> Option<(u32, bool)> {
    let short = term.chars().count() < 3;
    let hit_words = |list: &[String]| {
        if short {
            list.iter().any(|w| w == term)
        } else {
            list.iter().any(|w| w.contains(term) || same_stem(w, term))
        }
    };
    let label_hit = if short { hit_words(&p.label_words) } else { p.label.contains(term) };
    if label_hit {
        let score = if p.label == term {
            100
        } else if p.label.starts_with(term) {
            80
        } else if p.label_words.iter().any(|w| w.starts_with(term)) {
            65
        } else {
            50
        };
        return Some((score, true));
    }
    if !short && p.label_words.iter().any(|w| same_stem(w, term)) {
        return Some((45, true));
    }
    if hit_words(&p.section_words) {
        return Some((30, true));
    }
    if hit_words(&p.keyword_words) {
        return Some((28, true));
    }
    if hit_words(&p.tab_words) {
        return Some((25, true));
    }
    if !short && p.tip.contains(term) {
        return Some((12, true));
    }
    // Ähnlich geschrieben (Tippfehler).
    let chars: Vec<char> = term.chars().collect();
    let fuzzy = [(&p.label_words, 40u32), (&p.section_words, 26), (&p.keyword_words, 24)]
        .iter()
        .filter_map(|(list, base)| fuzzy_distance(&chars, list).map(|d| base.saturating_sub(8 * d as u32)))
        .max();
    fuzzy.map(|score| (score.max(1), false))
}

/// Ergebnis einer Suche: genaue Treffer zuerst, darunter ähnliche.
#[derive(Debug, Default)]
pub struct Results {
    /// Alle Suchwörter kommen vor (in Beschriftung, Gruppe, Tab, Suchwörtern oder Hilfetext).
    pub exact: Vec<&'static Entry>,
    /// Passt nur mit Tippfehlern oder nur teilweise (mindestens ein Suchwort).
    pub similar: Vec<&'static Entry>,
}

/// Höchstzahl genauer Treffer.
pub const MAX_EXACT: usize = 30;
/// Höchstzahl ähnlicher Treffer.
pub const MAX_SIMILAR: usize = 8;

pub fn search(query: &str) -> Results {
    let terms = query_terms(query);
    if terms.is_empty() {
        return Results::default();
    }
    // (Index, Punkte, passende Suchwörter, alle genau?)
    let mut scored: Vec<(usize, u32, usize, bool)> = Vec::new();
    for (index, p) in prepared().iter().enumerate() {
        let (mut total, mut matched, mut all_exact) = (0u32, 0usize, true);
        for term in &terms {
            if let Some((score, exact)) = term_score(p, term) {
                total += score;
                matched += 1;
                all_exact &= exact;
            }
        }
        if matched > 0 {
            if ENTRIES[index].group && total >= 50 {
                total += 4;
            }
            scored.push((index, total, matched, all_exact && matched == terms.len()));
        }
    }
    let mut exact: Vec<_> = scored.iter().filter(|s| s.3).collect();
    exact.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut similar: Vec<_> = scored.iter().filter(|s| !s.3).collect();
    // Erst die, bei denen alle Suchwörter (wenn auch mit Tippfehler) passen, dann Teiltreffer.
    similar.sort_by(|a, b| {
        (b.2 == terms.len()).cmp(&(a.2 == terms.len())).then(b.1.cmp(&a.1)).then(a.0.cmp(&b.0))
    });
    Results {
        exact: exact.iter().take(MAX_EXACT).map(|s| &ENTRIES[s.0]).collect(),
        similar: similar.iter().take(MAX_SIMILAR).map(|s| &ENTRIES[s.0]).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UI_SOURCE: &str = include_str!("ui.rs");

    fn labels(entries: &[&Entry]) -> Vec<&'static str> {
        entries.iter().map(|e| e.label).collect()
    }

    /// Steht die Beschriftung unter den ersten `top` genauen Treffern?
    fn finds(query: &str, label: &str, top: usize) -> bool {
        let found = search(query).exact;
        labels(&found).iter().take(top).any(|l| *l == label)
    }

    #[test]
    fn folding_ignores_case_accents_and_umlauts() {
        let same = ["Größe", "Grösse", "groesse", "GROSSE", "grosse"];
        for text in same {
            assert_eq!(fold(text), fold("grosse"), "{text}");
        }
        assert_eq!(fold("Démarrage"), fold("demarrage"));
        assert_eq!(fold("tamaño"), "tamano");
        assert_eq!(fold("Glühen"), fold("gluehen"));
        assert_eq!(fold("opacità"), "opacita");
    }

    #[test]
    fn empty_or_nonsense_queries_find_nothing() {
        for query in ["", "   ", "xqzvwk", "!!!"] {
            let r = search(query);
            assert!(r.exact.is_empty() && r.similar.is_empty(), "{query:?}");
        }
    }

    #[test]
    fn finds_in_german_including_swiss_spelling() {
        assert!(finds("schatten", "Schatten", 1));
        assert!(finds("autostart", "Mit Windows starten", 1));
        assert!(finds("groesse", "Größe", 6));
        assert!(finds("grösse", "Größe", 6));
        assert!(finds("vergroesserung", "Vergrösserung", 1));
        assert!(finds("bewegungsunschaerfe", "Bewegungsunschärfe", 1));
        // Teilwort genügt.
        assert!(finds("glüh", "Cursor-Glühen", 1));
    }

    #[test]
    fn finds_in_english_french_spanish_and_italian() {
        let cases: &[(&str, &str)] = &[
            // Englisch
            ("shadow", "Schatten"),
            ("opacity", "Deckkraft"),
            ("glow", "Cursor-Glühen"),
            ("startup", "Mit Windows starten"),
            ("shake", "Schütteln zum Wiederfinden"),
            ("watchdog", "Wächter-Prozess"),
            ("battery", "Sparmodus"),
            ("loading screen", "Ladebildschirm"),
            ("dead zone", "Totzone"),
            // Französisch (auch mit Akzenten)
            ("ombre", "Schatten"),
            ("opacité", "Deckkraft"),
            ("lueur", "Cursor-Glühen"),
            ("démarrage", "Mit Windows starten"),
            ("secouer", "Schütteln zum Wiederfinden"),
            ("batterie", "Sparmodus"),
            ("écran de chargement", "Ladebildschirm"),
            ("zone morte", "Totzone"),
            ("mise à jour", "Beim Start nach Updates suchen"),
            // Spanisch
            ("sombra", "Schatten"),
            ("opacidad", "Deckkraft"),
            ("brillo", "Cursor-Glühen"),
            ("inicio automático", "Mit Windows starten"),
            ("agitar", "Schütteln zum Wiederfinden"),
            ("batería", "Sparmodus"),
            ("pantalla de carga", "Ladebildschirm"),
            ("zona muerta", "Totzone"),
            ("actualización", "Beim Start nach Updates suchen"),
            // Italienisch
            ("ombra", "Schatten"),
            ("opacità", "Deckkraft"),
            ("bagliore", "Cursor-Glühen"),
            ("avvio automatico", "Mit Windows starten"),
            ("scuoti", "Schütteln zum Wiederfinden"),
            ("batteria", "Sparmodus"),
            ("schermata di caricamento", "Ladebildschirm"),
            ("zona morta", "Totzone"),
            ("aggiornamento", "Beim Start nach Updates suchen"),
        ];
        let failures: Vec<String> = cases
            .iter()
            .filter(|(query, label)| !finds(query, label, 3))
            .map(|(query, label)| format!("„{query}“ sollte „{label}“ unter den ersten 3 genauen Treffern finden, fand {:?}", labels(&search(query).exact)))
            .collect();
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn natural_questions_ignore_filler_words() {
        for query in ["how to change the size", "comment changer la taille", "como cambiar el tamano", "come cambiare la dimensione"] {
            let found = labels(&search(query).exact);
            assert!(found.iter().take(8).any(|l| *l == "Cursorgröße" || *l == "Größe im Live-Morph"), "{query}: {found:?}");
        }
        assert!(finds("wo ist der schatten", "Schatten", 1));
    }

    #[test]
    fn singular_and_plural_forms_match() {
        assert!(same_stem("aggiornamento", "aggiornamenti"));
        assert!(same_stem("updates", "update"));
        assert!(same_stem("einstellungen", "einstellung"));
        assert!(!same_stem("farbe", "farbtraegheit"));
        assert!(!same_stem("schaten", "schatten"), "Tippfehler sind nur ähnlich");
        assert!(!same_stem("ombra", "ombre"), "zu kurz für eine Stammregel");
        assert!(finds("aggiornamenti", "Beim Start nach Updates suchen", 3));
        assert!(finds("updates", "Beim Start nach Updates suchen", 3));
    }

    #[test]
    fn typos_show_up_as_similar() {
        let cases: &[(&str, &str)] = &[
            ("schaten", "Schatten"),
            ("shadwo", "Schatten"),
            ("autostrat", "Mit Windows starten"),
            ("deckraft", "Deckkraft"),
            ("beweguns", "Bewegung"),
            ("opacitiy", "Deckkraft"),
            ("sombrra", "Schatten"),
            ("batteri", "Sparmodus"),
        ];
        for (query, label) in cases {
            let r = search(query);
            let all: Vec<_> = r.exact.iter().chain(r.similar.iter()).map(|e| e.label).collect();
            assert!(all.contains(label), "„{query}“ sollte „{label}“ finden (auch ähnlich): {all:?}");
        }
        // Echte Tippfehler sind „ähnlich“, nicht „genau“.
        let r = search("schaten");
        assert!(r.exact.is_empty() && labels(&r.similar).contains(&"Schatten"));
    }

    #[test]
    fn partial_matches_are_listed_as_similar() {
        // „schatten wellen“: kein Eintrag hat beides, aber beide Hälften gibt es einzeln.
        let r = search("schatten wellen");
        assert!(r.exact.is_empty());
        let names = labels(&r.similar);
        assert!(names.contains(&"Schatten") && names.contains(&"Klick-Wellen"), "{names:?}");
        // Alle Suchwörter passen: Treffer in der Gruppe des ersten Worts.
        let r = search("schatten deckkraft");
        let first = r.exact.first().expect("Treffer");
        assert_eq!((first.label, first.section), ("Deckkraft", "Schatten"));
    }

    #[test]
    fn limits_are_respected() {
        let r = search("e");
        assert!(r.exact.len() <= MAX_EXACT && r.similar.len() <= MAX_SIMILAR);
        let r = search("size");
        assert!(r.exact.len() <= MAX_EXACT);
    }

    #[test]
    fn every_entry_can_be_found_by_its_own_texts() {
        let mut failures = Vec::new();
        for e in ENTRIES {
            let own = search(e.label);
            if !own.exact.iter().any(|x| std::ptr::eq(*x, e)) {
                failures.push(format!("Beschriftung „{}“ ({}) nicht auffindbar, fand {:?}", e.label, e.tab, labels(&own.exact)));
            }
            for (language, text) in [("en", e.en), ("fr", e.fr), ("es", e.es), ("it", e.it)] {
                let r = search(text);
                if !r.exact.iter().chain(r.similar.iter()).any(|x| std::ptr::eq(*x, e)) {
                    failures.push(format!("„{}“ ({}) nicht per {language} auffindbar: {text:?}", e.label, e.tab));
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn index_is_well_formed() {
        let mut seen = std::collections::HashSet::new();
        for e in ENTRIES {
            assert!(TAB_TITLES.iter().any(|(k, _)| *k == e.tab), "unbekannter Tab {}", e.tab);
            assert!(!e.label.is_empty());
            assert!(seen.insert((e.tab, e.section, e.label, e.group)), "doppelt: {} › {} › {}", e.tab, e.section, e.label);
            for (language, text) in [("en", e.en), ("fr", e.fr), ("es", e.es), ("it", e.it)] {
                assert!(!text.trim().is_empty(), "„{}“: Suchwörter {language} fehlen", e.label);
            }
            if e.group {
                assert!(e.section.is_empty(), "Gruppe „{}“ hat eine Gruppe", e.label);
            }
        }
        for (key, _) in TAB_TITLES {
            assert!(ENTRIES.iter().any(|e| e.tab == key), "Tab {key} hat keine Einträge");
        }
    }

    // ---- Abgleich mit ui.rs -------------------------------------------------------------

    /// Teilt die Argumente eines Aufrufs ab `start` (direkt nach der öffnenden Klammer).
    fn split_args(text: &str, start: usize) -> Vec<String> {
        let (mut depth, mut args, mut current, mut in_string) = (0usize, Vec::new(), String::new(), false);
        let mut chars = text[start..].chars();
        while let Some(c) = chars.next() {
            if in_string {
                current.push(c);
                match c {
                    '\\' => {
                        if let Some(next) = chars.next() {
                            current.push(next);
                        }
                    }
                    '"' => in_string = false,
                    _ => {}
                }
                continue;
            }
            match c {
                '"' => {
                    in_string = true;
                    current.push(c);
                }
                '(' | '[' | '{' => {
                    depth += 1;
                    current.push(c);
                }
                ')' | ']' | '}' => {
                    if depth == 0 {
                        args.push(current.trim().to_owned());
                        return args;
                    }
                    depth -= 1;
                    current.push(c);
                }
                ',' if depth == 0 => args.push(std::mem::take(&mut current).trim().to_owned()),
                _ => current.push(c),
            }
        }
        args
    }

    /// Der Inhalt eines reinen Textliterals `"..."` (roh, mit Escapes), sonst `None`.
    fn literal(arg: &str) -> Option<&str> {
        let inner = arg.strip_prefix('"')?.strip_suffix('"')?;
        let mut escaped = false;
        for c in inner.chars() {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                return None;
            }
        }
        Some(inner)
    }

    fn tab_key_of(function: &str) -> Option<&'static str> {
        let name = function.strip_prefix("tab_")?;
        TAB_TITLES.iter().find(|(key, _)| *key == name).map(|(key, _)| *key)
    }

    #[test]
    fn index_matches_ui_source() {
        // Richtung 1: Jede Beschriftung im Index kommt in ui.rs wörtlich vor.
        for e in ENTRIES {
            for (what, text) in [("Beschriftung", e.label), ("Gruppe", e.section), ("Hilfetext", e.tip)] {
                if !text.is_empty() {
                    assert!(
                        UI_SOURCE.contains(&format!("\"{text}\"")),
                        "{what} „{text}“ ({} › {}) steht nicht mehr in ui.rs: Index aktualisieren",
                        e.tab,
                        e.label
                    );
                }
            }
        }
        // Richtung 2: Jede Einstellung in den `tab_*`-Funktionen steht im Index.
        let mut checked = 0;
        let mut function_starts: Vec<(usize, &str)> = Vec::new();
        let mut pos = 0;
        while let Some(found) = UI_SOURCE[pos..].find("\n    fn ") {
            let start = pos + found + "\n    fn ".len();
            let name_end = UI_SOURCE[start..].find('(').map_or(start, |n| start + n);
            function_starts.push((start, &UI_SOURCE[start..name_end]));
            pos = start;
        }
        for (i, (start, name)) in function_starts.iter().enumerate() {
            let Some(tab) = tab_key_of(name) else { continue };
            let end = function_starts.get(i + 1).map_or(UI_SOURCE.len(), |n| n.0);
            let body = &UI_SOURCE[*start..end];
            for call in ["title", "switch_row", "option_row", "slider_f32", "field_label", "setting_label"] {
                let needle = format!("{call}(");
                let mut from = 0;
                while let Some(at) = body[from..].find(&needle) {
                    let at = from + at;
                    from = at + needle.len();
                    let before = body[..at].chars().last();
                    if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                        continue; // z. B. `fn title(`-Treffer in Namen wie `subtitle(`
                    }
                    let args = split_args(body, at + needle.len());
                    let label_arg = match call {
                        "switch_row" | "option_row" => args.get(2),
                        _ => args.get(1),
                    };
                    let Some(label) = label_arg.and_then(|a| literal(a)) else { continue };
                    checked += 1;
                    assert!(
                        ENTRIES.iter().any(|e| e.tab == tab && e.label == label),
                        "Einstellung „{label}“ im Tab „{tab}\" ({call}) fehlt im Suchindex (settingsearch.rs)"
                    );
                }
            }
        }
        assert!(checked >= 80, "zu wenige Einstellungen gefunden ({checked}): hat sich ui.rs verändert?");
    }
}
