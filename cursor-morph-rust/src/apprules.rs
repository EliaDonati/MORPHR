//! Pro-App-Regeln: in einem bestimmten Programm (Spiel, Zeichenprogramm …) wechselt MORPHR
//! automatisch das Profil und/oder das Cursor-Paket und stellt beim Verlassen alles zurück.
//!
//! Dieses Modul enthält nur die plattformunabhängige Logik (Regeln lesen, schreiben, finden).
//! Die Abfrage des aktiven Programms und das Anwenden stehen in `main.rs`.
//! Standardmäßig ist die Funktion ausgeschaltet.

/// Höchstens so viele Regeln werden gespeichert und gelesen.
pub const MAX_RULES: usize = 32;
/// Längste erlaubte Programmbezeichnung (Dateiname) in Zeichen.
const MAX_EXE: usize = 64;

/// Eine Regel: Wenn `exe` im Vordergrund ist, gelten `profile` und/oder `pack`.
/// `None` heißt „unverändert lassen“.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Rule {
    /// Kleingeschriebener Dateiname des Programms, z. B. `photoshop.exe`.
    pub exe: String,
    /// Name eines Profils (mitgeliefert oder eigen).
    pub profile: Option<String>,
    /// Name eines Pakets aus der Bibliothek (Dateiname ohne `.zip`).
    pub pack: Option<String>,
}

/// Macht aus einem Pfad oder Namen den Vergleichswert: nur der Dateiname, kleingeschrieben.
/// Fehlt die Endung, wird `.exe` ergänzt. `None` bei leerer oder unzulässiger Eingabe.
pub fn normalize_exe(input: &str) -> Option<String> {
    let name = input.trim().rsplit(['\\', '/']).next().unwrap_or("").trim();
    let name = name.trim_matches('"').trim().to_lowercase();
    if name.is_empty()
        || name.chars().count() > MAX_EXE
        || name.starts_with('.')
        || name.chars().any(|c| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
    {
        return None;
    }
    if name.contains('.') {
        Some(name)
    } else {
        Some(format!("{name}.exe"))
    }
}

/// Dateiname eines vollständigen Pfades, kleingeschrieben (für die Programmabfrage).
pub fn exe_from_path(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or("").trim().to_lowercase()
}

/// Namen von Profilen und Paketen dürfen weder das Trennzeichen noch Steuerzeichen enthalten.
fn clean_name(text: &str, max_chars: usize) -> Option<String> {
    let cleaned: String = text.chars().filter(|c| !c.is_control() && *c != '|').collect();
    let cleaned: String = cleaned.trim().chars().take(max_chars).collect();
    let cleaned = cleaned.trim().to_owned();
    (!cleaned.is_empty()).then_some(cleaned)
}

impl Rule {
    pub fn new(exe: &str) -> Option<Self> {
        Some(Self { exe: normalize_exe(exe)?, profile: None, pack: None })
    }

    /// Zeile für `settings.ini`: `exe|Profil|Paket` (leere Felder = unverändert).
    pub fn to_line(&self) -> String {
        format!(
            "{}|{}|{}",
            self.exe,
            self.profile.as_deref().unwrap_or(""),
            self.pack.as_deref().unwrap_or("")
        )
    }

    /// Liest eine Zeile; ungültige Zeilen ergeben `None`.
    pub fn from_line(line: &str) -> Option<Self> {
        let mut parts = line.splitn(3, '|');
        let exe = normalize_exe(parts.next()?)?;
        let profile = parts.next().and_then(|p| clean_name(p, 40));
        let pack = parts.next().and_then(|p| clean_name(p, 48));
        Some(Self { exe, profile, pack })
    }

    /// Tut die Regel überhaupt etwas?
    pub fn does_something(&self) -> bool {
        self.profile.is_some() || self.pack.is_some()
    }
}

/// Index der Regel für das Programm `exe` (Vergleich ohne Beachtung der Groß-/Kleinschreibung).
pub fn find_rule(rules: &[Rule], exe: &str) -> Option<usize> {
    if exe.is_empty() {
        return None;
    }
    rules.iter().position(|rule| rule.exe.eq_ignore_ascii_case(exe))
}

/// Fügt eine Regel hinzu. Fehler bei ungültigem Namen, Duplikat oder voller Liste.
pub fn add_rule(rules: &mut Vec<Rule>, exe: &str) -> Result<usize, &'static str> {
    let rule = Rule::new(exe).ok_or("Bitte einen Programmnamen wie spiel.exe eingeben.")?;
    if find_rule(rules, &rule.exe).is_some() {
        return Err("Für dieses Programm gibt es schon eine Regel.");
    }
    if rules.len() >= MAX_RULES {
        return Err("Es sind höchstens 32 Regeln möglich.");
    }
    rules.push(rule);
    Ok(rules.len() - 1)
}

/// Programme, die in der Liste „zuletzt aktiv“ nichts zu suchen haben.
pub fn is_noise(exe: &str) -> bool {
    matches!(
        exe,
        "explorer.exe" | "searchhost.exe" | "startmenuexperiencehost.exe" | "shellexperiencehost.exe"
            | "lockapp.exe" | "applicationframehost.exe" | "textinputhost.exe"
    )
}

/// Merkt sich ein Programm vorn in der Liste „zuletzt aktiv“ (ohne Doppelte, höchstens `max`).
pub fn remember_recent(recent: &mut Vec<String>, exe: &str, max: usize) {
    if exe.is_empty() || is_noise(exe) {
        return;
    }
    recent.retain(|existing| existing != exe);
    recent.insert(0, exe.to_owned());
    recent.truncate(max);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizing_names_and_paths() {
        assert_eq!(normalize_exe("Photoshop.exe").as_deref(), Some("photoshop.exe"));
        assert_eq!(normalize_exe("  C:\\Games\\Foo\\Bar.EXE ").as_deref(), Some("bar.exe"));
        assert_eq!(normalize_exe("\"C:\\Program Files\\App\\app.exe\"").as_deref(), Some("app.exe"));
        assert_eq!(normalize_exe("krita").as_deref(), Some("krita.exe"));
        assert_eq!(normalize_exe("/usr/bin/game.x86").as_deref(), Some("game.x86"));
        let too_long = "x".repeat(80);
        for bad in ["", "   ", "\\", ".exe", "a|b.exe", "a?.exe", "a\u{0}.exe", too_long.as_str()] {
            assert_eq!(normalize_exe(bad), None, "{bad:?}");
        }
        assert_eq!(exe_from_path("C:\\Windows\\System32\\Notepad.EXE"), "notepad.exe");
        assert_eq!(exe_from_path(""), "");
    }

    #[test]
    fn lines_roundtrip_and_survive_garbage() {
        let rule = Rule {
            exe: "game.exe".into(),
            profile: Some("Präzision".into()),
            pack: Some("Neon (2)".into()),
        };
        assert_eq!(Rule::from_line(&rule.to_line()), Some(rule));
        let bare = Rule::new("krita").unwrap();
        assert_eq!(bare.to_line(), "krita.exe||");
        assert_eq!(Rule::from_line(&bare.to_line()), Some(bare.clone()));
        assert!(!bare.does_something());
        // Weniger Felder, zu viele Felder, Leerraum, Steuerzeichen.
        assert_eq!(Rule::from_line("a.exe").unwrap().profile, None);
        assert_eq!(Rule::from_line("a.exe|P").unwrap().profile.as_deref(), Some("P"));
        let extra = Rule::from_line("a.exe|P|Q|R|S").unwrap();
        assert_eq!(extra.pack.as_deref(), Some("QRS"));
        assert_eq!(Rule::from_line("  A.EXE | P | Q ").unwrap().pack.as_deref(), Some("Q"));
        assert_eq!(Rule::from_line("a.exe|\u{1}\u{2}|").unwrap().profile, None);
        assert_eq!(Rule::from_line("|P|Q"), None);
        assert_eq!(Rule::from_line(""), None);
        // Lange Namen werden begrenzt.
        let long = Rule::from_line(&format!("a.exe|{}|{}", "p".repeat(200), "q".repeat(200))).unwrap();
        assert_eq!(long.profile.unwrap().chars().count(), 40);
        assert_eq!(long.pack.unwrap().chars().count(), 48);
    }

    #[test]
    fn finding_and_adding_rules() {
        let mut rules = Vec::new();
        assert_eq!(add_rule(&mut rules, "Photoshop.exe"), Ok(0));
        assert_eq!(add_rule(&mut rules, "C:\\x\\game.exe"), Ok(1));
        assert!(add_rule(&mut rules, "PHOTOSHOP").is_err(), "Duplikat");
        assert!(add_rule(&mut rules, "  ").is_err());
        assert_eq!(find_rule(&rules, "game.exe"), Some(1));
        assert_eq!(find_rule(&rules, "GAME.EXE"), Some(1));
        assert_eq!(find_rule(&rules, "other.exe"), None);
        assert_eq!(find_rule(&rules, ""), None);
        for n in 0..MAX_RULES {
            let _ = add_rule(&mut rules, &format!("app{n}.exe"));
        }
        assert_eq!(rules.len(), MAX_RULES);
        assert!(add_rule(&mut rules, "noch-eins.exe").is_err());
    }

    #[test]
    fn recent_list_is_deduplicated_limited_and_filtered() {
        let mut recent = Vec::new();
        for exe in ["a.exe", "b.exe", "explorer.exe", "", "a.exe", "c.exe", "d.exe"] {
            remember_recent(&mut recent, exe, 3);
        }
        assert_eq!(recent, vec!["d.exe", "c.exe", "a.exe"]);
    }
}
