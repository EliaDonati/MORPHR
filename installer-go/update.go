// Versionsprüfung für den MORPHR-Installer: fragt GitHub nach der neuesten Version und zeigt sie an.
//
//   - Es wird nur gelesen (höchstens zwei GET-Anfragen) und nichts gesendet.
//   - Läuft in einem eigenen Goroutine; das Fenster wartet nie darauf.
//   - Quelle: zuerst das neueste Release (/releases/latest), sonst das höchste Tag (/tags).
//     „v0.19.1“ und „0.19.1“ sind gleichwertig.
//   - Dieser Installer installiert immer die eingebettete EXE (appVersion); er lädt nichts nach.
//     Gibt es eine neuere Version, zeigt er das an und öffnet auf Wunsch die GitHub-Seite.
package main

import (
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"strconv"
	"strings"
	"sync"
	"time"
)

// appVersion ist die Version der eingebetteten morphr.exe. build.bat setzt sie beim Bauen aus
// Cargo.toml (-X main.appVersion=...), sobald es eine frische morphr.exe packt. Dieser Wert gilt nur,
// wenn das nicht geschieht; er muss zur vorhandenen morphr.exe.gz passen (derzeit v22 = 0.19.0).
var appVersion = "0.19.0"

const (
	githubAPI   = "https://api.github.com/repos/EliaDonati/MORPHR"
	releasesURL = "https://github.com/EliaDonati/MORPHR/releases"
)

type latestInfo struct {
	Version string // ohne führendes „v“
	URL     string // Seite dieser Version auf GitHub
}

var (
	updateMu   sync.Mutex
	updateInfo latestInfo
	updateErr  error
	updateDone bool
)

func storeUpdateResult(info latestInfo, err error) {
	updateMu.Lock()
	defer updateMu.Unlock()
	updateInfo, updateErr, updateDone = info, err, true
}

func loadUpdateResult() (latestInfo, bool, error) {
	updateMu.Lock()
	defer updateMu.Unlock()
	return updateInfo, updateDone, updateErr
}

// parseVersion liest „v1.2.3“, „1.2“ oder „1.2.3-beta“. Fehlende Teile zählen als 0, Zusätze
// nach „-“ oder „+“ und Teile ab dem vierten werden ignoriert.
func parseVersion(s string) ([3]int, bool) {
	var out [3]int
	s = strings.TrimSpace(s)
	s = strings.TrimPrefix(strings.TrimPrefix(s, "v"), "V")
	if i := strings.IndexAny(s, "-+"); i >= 0 {
		s = s[:i]
	}
	if s == "" {
		return out, false
	}
	parts := strings.Split(s, ".")
	for i := 0; i < len(parts) && i < 3; i++ {
		n, err := strconv.Atoi(parts[i])
		if err != nil || n < 0 {
			return out, false
		}
		out[i] = n
	}
	return out, true
}

func versionGreater(a, b [3]int) bool {
	for i := 0; i < 3; i++ {
		if a[i] != b[i] {
			return a[i] > b[i]
		}
	}
	return false
}

// isNewer ist wahr, wenn latest eine höhere Version als current ist.
func isNewer(latest, current string) bool {
	l, okL := parseVersion(latest)
	c, okC := parseVersion(current)
	return okL && okC && versionGreater(l, c)
}

func trimV(tag string) string {
	return strings.TrimPrefix(strings.TrimPrefix(strings.TrimSpace(tag), "v"), "V")
}

// tagURL: Seite einer Version; bei ungewöhnlichen Zeichen bleibt es bei der Übersicht.
func tagURL(tag string) string {
	tag = strings.TrimSpace(tag)
	if tag == "" {
		return releasesURL
	}
	for _, r := range tag {
		ok := (r >= '0' && r <= '9') || (r >= 'a' && r <= 'z') || (r >= 'A' && r <= 'Z') || strings.ContainsRune("._+-", r)
		if !ok {
			return releasesURL
		}
	}
	return releasesURL + "/tag/" + tag
}

func getBody(url string) ([]byte, int, error) {
	client := &http.Client{Timeout: 8 * time.Second}
	req, err := http.NewRequest("GET", url, nil)
	if err != nil {
		return nil, 0, err
	}
	req.Header.Set("User-Agent", "MORPHR-Installer/"+appVersion)
	req.Header.Set("Accept", "application/vnd.github+json")
	resp, err := client.Do(req)
	if err != nil {
		return nil, 0, err
	}
	defer resp.Body.Close()
	body, err := io.ReadAll(io.LimitReader(resp.Body, 4<<20))
	return body, resp.StatusCode, err
}

// pickNewestTag wählt aus einer /tags-Antwort die höchste Version (Vorabversionen verlieren
// gegen die fertige Version gleicher Nummer).
func pickNewestTag(body []byte) (latestInfo, bool) {
	var tags []struct {
		Name string `json:"name"`
	}
	if json.Unmarshal(body, &tags) != nil {
		return latestInfo{}, false
	}
	best := ""
	var bestV [3]int
	for _, t := range tags {
		v, ok := parseVersion(t.Name)
		if !ok {
			continue
		}
		better := best == "" || versionGreater(v, bestV) ||
			(v == bestV && strings.Contains(best, "-") && !strings.Contains(t.Name, "-"))
		if better {
			best, bestV = t.Name, v
		}
	}
	if best == "" {
		return latestInfo{}, false
	}
	return latestInfo{Version: trimV(best), URL: tagURL(best)}, true
}

// fetchLatest fragt GitHub nach der neuesten Version.
func fetchLatest() (latestInfo, error) {
	body, status, err := getBody(githubAPI + "/releases/latest")
	if err != nil {
		return latestInfo{}, errors.New("keine Verbindung zu GitHub")
	}
	if status == http.StatusOK {
		var rel struct {
			TagName string `json:"tag_name"`
		}
		if json.Unmarshal(body, &rel) == nil {
			if _, ok := parseVersion(rel.TagName); ok {
				return latestInfo{Version: trimV(rel.TagName), URL: tagURL(rel.TagName)}, nil
			}
		}
	}
	limited := status == http.StatusForbidden || status == http.StatusTooManyRequests

	body, status, err = getBody(githubAPI + "/tags?per_page=100")
	if err != nil {
		return latestInfo{}, errors.New("keine Verbindung zu GitHub")
	}
	if status == http.StatusOK {
		if info, ok := pickNewestTag(body); ok {
			return info, nil
		}
		return latestInfo{}, errors.New("auf GitHub gibt es noch kein Release oder Tag mit Versionsnummer")
	}
	if limited || status == http.StatusForbidden || status == http.StatusTooManyRequests {
		return latestInfo{}, errors.New("GitHub-Anfragelimit erreicht")
	}
	if status == http.StatusNotFound {
		return latestInfo{}, errors.New("Repository nicht gefunden (privat?)")
	}
	return latestInfo{}, fmt.Errorf("GitHub antwortet mit Status %d", status)
}

// describeUpdate liefert den Text für das Fenster, ob eine neuere Version existiert und die
// Adresse der GitHub-Seite.
func describeUpdate() (string, bool, string) {
	info, done, err := loadUpdateResult()
	if !done {
		return "Version " + appVersion + " · prüfe auf neuere Version …", false, ""
	}
	if err != nil {
		return "Version " + appVersion + " · Update-Prüfung nicht möglich (" + err.Error() + ").", false, ""
	}
	if isNewer(info.Version, appVersion) {
		return "Dieser Installer enthält v" + appVersion + " – auf GitHub ist v" + info.Version + " verfügbar.", true, info.URL
	}
	return "Version " + appVersion + " · aktuell (neueste auf GitHub: v" + info.Version + ").", false, info.URL
}
