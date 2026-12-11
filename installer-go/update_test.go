package main

import "testing"

func TestParseAndCompare(t *testing.T) {
	cases := []struct {
		in   string
		want [3]int
		ok   bool
	}{
		{"v0.19.1", [3]int{0, 19, 1}, true},
		{" V1.2 ", [3]int{1, 2, 0}, true},
		{"2", [3]int{2, 0, 0}, true},
		{"1.2.3-beta.1", [3]int{1, 2, 3}, true},
		{"1.2.3.4", [3]int{1, 2, 3}, true},
		{"latest", [3]int{}, false},
		{"", [3]int{}, false},
		{"v", [3]int{}, false},
	}
	for _, c := range cases {
		got, ok := parseVersion(c.in)
		if ok != c.ok || (ok && got != c.want) {
			t.Errorf("parseVersion(%q) = %v, %v", c.in, got, ok)
		}
	}
	if !isNewer("v0.19.1", "0.19.0") || !isNewer("0.19.10", "0.19.9") || !isNewer("1.0.0", "0.99.99") {
		t.Error("isNewer sollte wahr sein")
	}
	if isNewer("0.19.0", "0.19.0") || isNewer("0.18.9", "0.19.0") || isNewer("kaputt", "0.19.0") {
		t.Error("isNewer sollte falsch sein")
	}
}

func TestPickNewestTag(t *testing.T) {
	body := []byte(`[{"name":"v0.18.3"},{"name":"nightly"},{"name":"v0.19.0"},{"name":"v0.9.0"},{"name":"v0.19.0-rc1"}]`)
	info, ok := pickNewestTag(body)
	if !ok || info.Version != "0.19.0" || info.URL != releasesURL+"/tag/v0.19.0" {
		t.Errorf("pickNewestTag = %+v, %v", info, ok)
	}
	if _, ok := pickNewestTag([]byte(`[]`)); ok {
		t.Error("leere Liste darf nichts liefern")
	}
	if _, ok := pickNewestTag([]byte(`{"message":"Not Found"}`)); ok {
		t.Error("Fehlerobjekt darf nichts liefern")
	}
}

func TestTagURL(t *testing.T) {
	if tagURL("v1 0") != releasesURL || tagURL("") != releasesURL || tagURL("a/../b") != releasesURL {
		t.Error("ungewöhnliche Tags müssen bei der Übersicht bleiben")
	}
	if tagURL("v1.0.0") != releasesURL+"/tag/v1.0.0" {
		t.Error("normaler Tag")
	}
}

func TestDescribeUpdate(t *testing.T) {
	old := appVersion
	defer func() { appVersion = old }()
	appVersion = "0.19.0"
	storeUpdateResult(latestInfo{Version: "0.19.1", URL: "u"}, nil)
	if text, isNew, url := describeUpdate(); !isNew || url != "u" || text == "" {
		t.Errorf("neuere Version: %q %v %q", text, isNew, url)
	}
	storeUpdateResult(latestInfo{Version: "0.19.0", URL: "u"}, nil)
	if _, isNew, _ := describeUpdate(); isNew {
		t.Error("gleiche Version ist kein Update")
	}
}
