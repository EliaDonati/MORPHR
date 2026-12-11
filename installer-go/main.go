// MORPHR Windows Installer (geflickte Fassung)
//
// Build (im selben Ordner wie morphr.exe.gz, morphr.exe.manifest, morphr.ico und – optional –
// installer.syso für das Installer-Manifest):
//
//	set GOOS=windows & set GOARCH=amd64 & set CGO_ENABLED=0
//	go build -trimpath -ldflags="-H=windowsgui -s -w" -o MORPHR_Setup.exe .
//
// Änderungen gegenüber der rekonstruierten Fassung:
//   - Fensterthread fest an den OS-Thread gebunden (runtime.LockOSThread). Ohne das kann die
//     Go-Laufzeit die Nachrichtenschleife auf einen anderen Thread verschieben; dann bleibt das
//     Fenster stehen bzw. reagiert nicht.
//   - Autostart schreibt "pfad\morphr.exe" --autostart (so wie die App selbst), nicht nur den Pfad.
//   - REG_SZ-Länge korrigiert (vorher ein Zeichen zu lang gelesen).
//   - Desktop/Startmenü über SHGetKnownFolderPath (OneDrive-Desktop, andere Sprachen).
//   - Verknüpfungen bekommen das Icon (morphr.exe selbst hat keines eingebettet).
//   - Laufendes morphr.exe wird ersetzt (Umbenennen nach .old), statt mit „Zugriff verweigert“ zu scheitern.
//   - Erst in eine Temp-Datei entpacken und prüfen, dann erst ersetzen (kaputte Installation vermeiden).
//   - Installieren-Knopf wird währenddessen gesperrt (kein doppelter Lauf), Fenster nicht schliessbar.
//   - Wird die Administrator-Abfrage abgelehnt, wird nach %LOCALAPPDATA%\Programs\MORPHR installiert.
//   - Start nach der Installation mit normalen Rechten (über explorer.exe), nicht erhöht.
//   - Standard-Schrift, DPI-Skalierung, Tab-Navigation, Standard-Häkchen, Option „Danach starten“.
//   - UIAccess (Option): Manifest mit uiAccess="true" wird in die EXE eingebettet (peman.go), ein lokales
//     Zertifikat erstellt, als vertrauenswürdig eingetragen und die EXE damit signiert (wie uiaccess/install-uiaccess.ps1).

package main

import (
	"bytes"
	"compress/gzip"
	"context"
	_ "embed"
	"errors"
	"fmt"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"strings"
	"sync/atomic"
	"syscall"
	"time"
	"unsafe"
)

//go:embed morphr.exe.gz
var appGzip []byte

//go:embed morphr.exe.manifest
var appManifest []byte

//go:embed morphr.ico
var appIcon []byte

func init() {
	// Alle Fenster und die Nachrichtenschleife gehören dem Hauptthread.
	runtime.LockOSThread()
}

var (
	user32   = syscall.NewLazyDLL("user32.dll")
	kernel32 = syscall.NewLazyDLL("kernel32.dll")
	shell32  = syscall.NewLazyDLL("shell32.dll")
	advapi32 = syscall.NewLazyDLL("advapi32.dll")
	ole32    = syscall.NewLazyDLL("ole32.dll")
	gdi32    = syscall.NewLazyDLL("gdi32.dll")

	procRegisterClassEx  = user32.NewProc("RegisterClassExW")
	procCreateWindowEx   = user32.NewProc("CreateWindowExW")
	procDefWindowProc    = user32.NewProc("DefWindowProcW")
	procShowWindow       = user32.NewProc("ShowWindow")
	procUpdateWindow     = user32.NewProc("UpdateWindow")
	procGetMessage       = user32.NewProc("GetMessageW")
	procTranslateMsg     = user32.NewProc("TranslateMessage")
	procDispatchMsg      = user32.NewProc("DispatchMessageW")
	procIsDialogMessage  = user32.NewProc("IsDialogMessageW")
	procPostQuit         = user32.NewProc("PostQuitMessage")
	procDestroyWindow    = user32.NewProc("DestroyWindow")
	procSendMessage      = user32.NewProc("SendMessageW")
	procPostMessage      = user32.NewProc("PostMessageW")
	procSetWindowText    = user32.NewProc("SetWindowTextW")
	procGetWindowText    = user32.NewProc("GetWindowTextW")
	procEnableWindow     = user32.NewProc("EnableWindow")
	procSetFocus         = user32.NewProc("SetFocus")
	procLoadIcon         = user32.NewProc("LoadIconW")
	procLoadCursor       = user32.NewProc("LoadCursorW")
	procMessageBox       = user32.NewProc("MessageBoxW")
	procAdjustWindowRect = user32.NewProc("AdjustWindowRectEx")
	procGetDpiForSystem  = user32.NewProc("GetDpiForSystem")
	procGetModuleHandle  = kernel32.NewProc("GetModuleHandleW")
	procCreateFont       = gdi32.NewProc("CreateFontW")
	procShellExecute     = shell32.NewProc("ShellExecuteW")
	procIsUserAdmin      = shell32.NewProc("IsUserAnAdmin")
	procSHGetKnownFolder = shell32.NewProc("SHGetKnownFolderPath")
	procCoInitialize     = ole32.NewProc("CoInitializeEx")
	procCoUninitialize   = ole32.NewProc("CoUninitialize")
	procCoCreate         = ole32.NewProc("CoCreateInstance")
	procCoTaskMemFree    = ole32.NewProc("CoTaskMemFree")
	procRegCreate        = advapi32.NewProc("RegCreateKeyExW")
	procRegSet           = advapi32.NewProc("RegSetValueExW")
	procRegClose         = advapi32.NewProc("RegCloseKey")
)

const (
	WS_OVERLAPPED    = 0x00000000
	WS_CAPTION       = 0x00C00000
	WS_SYSMENU       = 0x00080000
	WS_MINIMIZEBOX   = 0x00020000
	WS_CHILD         = 0x40000000
	WS_VISIBLE       = 0x10000000
	WS_TABSTOP       = 0x00010000
	WS_BORDER        = 0x00800000
	ES_AUTOHSCROLL   = 0x0080
	BS_PUSHBUTTON    = 0x00000000
	BS_DEFPUSH       = 0x00000001
	BS_AUTOCHECK     = 0x00000003
	BS_GROUPBOX      = 0x00000007
	SS_LEFT          = 0x00000000
	WM_CREATE        = 0x0001
	WM_DESTROY       = 0x0002
	WM_CLOSE         = 0x0010
	WM_COMMAND       = 0x0111
	WM_SETFONT       = 0x0030
	BM_GETCHECK      = 0x00F0
	BM_SETCHECK      = 0x00F1
	BST_CHECKED      = 1
	BN_CLICKED       = 0
	CW_USEDEFAULT    = 0x80000000
	SW_SHOW          = 5
	SW_SHOWNORMAL    = 1
	MB_ICONERROR     = 0x10
	MB_ICONINFO      = 0x40
	MB_OK            = 0
	CLSCTX_INPROC    = 1
	COINIT_APARTMENT = 2

	HKEY_CURRENT_USER = 0x80000001
	REG_SZ            = 1
	KEY_SET_VALUE     = 0x0002

	idInstall = 1
	idCancel  = 2
	idPath    = 101
	idDesktop = 102
	idAuto    = 103
	idStart   = 104
	idStatus  = 105
	idLaunch  = 106
	idUIAcc   = 107
	idUpdate  = 108

	WM_APP         = 0x8000
	wmUpdateResult = WM_APP + 1 // Ergebnis der Versionsprüfung ist da
)

type point struct{ X, Y int32 }
type rect struct{ Left, Top, Right, Bottom int32 }
type msg struct {
	Hwnd    uintptr
	Message uint32
	WParam  uintptr
	LParam  uintptr
	Time    uint32
	Pt      point
}
type wndClassEx struct {
	Size       uint32
	Style      uint32
	WndProc    uintptr
	ClsExtra   int32
	WndExtra   int32
	Instance   uintptr
	Icon       uintptr
	Cursor     uintptr
	Background uintptr
	MenuName   *uint16
	ClassName  *uint16
	IconSm     uintptr
}
type guid struct {
	Data1 uint32
	Data2 uint16
	Data3 uint16
	Data4 [8]byte
}

var (
	folderDesktop  = guid{0xB4BFCC3A, 0xDB2C, 0x424C, [8]byte{0xB0, 0x29, 0x7F, 0xE9, 0x9A, 0x87, 0xC6, 0x41}}
	folderPrograms = guid{0xA77F5D77, 0x2E2B, 0x44C3, [8]byte{0xA6, 0xA2, 0xAB, 0xA6, 0x01, 0x05, 0x4A, 0x51}}
)

var (
	mainHWND      uintptr
	pathEdit      uintptr
	startBox      uintptr
	desktopBox    uintptr
	autoBox       uintptr
	launchBox     uintptr
	uiBox         uintptr
	statusText    uintptr
	versionText   uintptr
	updateButton  uintptr
	updateURL     string
	installButton uintptr
	cancelButton  uintptr

	fontUI, fontTitle uintptr
	dpi               int32 = 96
	installing        atomic.Bool
	isAdmin           bool
)

func w(s string) *uint16 {
	p, _ := syscall.UTF16PtrFromString(s)
	return p
}

// sc skaliert eine Pixelangabe auf die Bildschirm-DPI.
func sc(v int32) uintptr { return uintptr(v * dpi / 96) }

func makeControl(font uintptr, class, text string, style uint32, x, y, width, height int32, id uintptr) uintptr {
	r, _, _ := procCreateWindowEx.Call(
		0, uintptr(unsafe.Pointer(w(class))), uintptr(unsafe.Pointer(w(text))),
		uintptr(style|WS_CHILD|WS_VISIBLE), sc(x), sc(y), sc(width), sc(height),
		mainHWND, id, 0, 0)
	if r != 0 && font != 0 {
		procSendMessage.Call(r, WM_SETFONT, font, 1)
	}
	return r
}

func setText(hwnd uintptr, s string) {
	procSetWindowText.Call(hwnd, uintptr(unsafe.Pointer(w(s))))
}

func messageBox(hwnd uintptr, text, caption string, flags uintptr) {
	procMessageBox.Call(hwnd, uintptr(unsafe.Pointer(w(text))), uintptr(unsafe.Pointer(w(caption))), flags)
}

func getControlText(hwnd uintptr) string {
	buf := make([]uint16, 2048)
	procGetWindowText.Call(hwnd, uintptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)))
	return syscall.UTF16ToString(buf)
}

func checked(hwnd uintptr) bool {
	r, _, _ := procSendMessage.Call(hwnd, BM_GETCHECK, 0, 0)
	return r == BST_CHECKED
}

func setChecked(hwnd uintptr, on bool) {
	v := uintptr(0)
	if on {
		v = BST_CHECKED
	}
	procSendMessage.Call(hwnd, BM_SETCHECK, v, 0)
}

func showStatus(s string) { setText(statusText, s) }

func enableControls(on bool) {
	v := uintptr(0)
	if on {
		v = 1
	}
	for _, h := range []uintptr{pathEdit, startBox, desktopBox, autoBox, launchBox, installButton} {
		procEnableWindow.Call(h, v)
	}
	if isAdmin {
		procEnableWindow.Call(uiBox, v)
	}
}

func makeFont(height int32, weight int32) uintptr {
	// Segoe UI; Windows fällt bei Nichtverfügbarkeit selbst auf eine passende Schrift zurück.
	h := -height * dpi / 96
	f, _, _ := procCreateFont.Call(
		uintptr(h), 0, 0, 0, uintptr(weight), 0, 0, 0,
		1,    // DEFAULT_CHARSET
		0, 0, // OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS
		5, // CLEARTYPE_QUALITY
		0, // DEFAULT_PITCH
		uintptr(unsafe.Pointer(w("Segoe UI"))))
	return f
}

func defaultInstallDir() string {
	if isAdmin {
		pf := os.Getenv("ProgramW6432")
		if pf == "" {
			pf = os.Getenv("ProgramFiles")
		}
		if pf == "" {
			pf = `C:\Program Files`
		}
		return filepath.Join(pf, "MORPHR")
	}
	local := os.Getenv("LOCALAPPDATA")
	if local == "" {
		if home, err := os.UserHomeDir(); err == nil {
			local = filepath.Join(home, "AppData", "Local")
		}
	}
	return filepath.Join(local, "Programs", "MORPHR")
}

func buildUI() {
	fontUI = makeFont(15, 400)
	fontTitle = makeFont(30, 700)
	makeControl(fontTitle, "STATIC", "MORPHR", SS_LEFT, 28, 16, 500, 40, 0)
	versionText = makeControl(fontUI, "STATIC", "Version "+appVersion+" · prüfe auf neuere Version …", SS_LEFT, 30, 58, 490, 22, 0)
	updateButton = makeControl(fontUI, "BUTTON", "Neue Version ansehen", WS_TABSTOP|BS_PUSHBUTTON, 355, 22, 170, 30, idUpdate)
	procShowWindow.Call(updateButton, 0) // erst sichtbar, wenn GitHub eine neuere Version meldet
	makeControl(fontUI, "STATIC", "Installationsordner", SS_LEFT, 30, 100, 500, 20, 0)
	pathEdit = makeControl(fontUI, "EDIT", defaultInstallDir(), WS_BORDER|WS_TABSTOP|ES_AUTOHSCROLL, 30, 124, 490, 28, idPath)
	makeControl(fontUI, "BUTTON", "Optionen", BS_GROUPBOX, 25, 172, 500, 196, 0)
	startBox = makeControl(fontUI, "BUTTON", "Startmenü-Verknüpfung erstellen", WS_TABSTOP|BS_AUTOCHECK, 48, 200, 450, 24, idStart)
	desktopBox = makeControl(fontUI, "BUTTON", "Desktop-Verknüpfung erstellen", WS_TABSTOP|BS_AUTOCHECK, 48, 232, 450, 24, idDesktop)
	autoBox = makeControl(fontUI, "BUTTON", "Mit Windows starten (Autostart, im Hintergrund)", WS_TABSTOP|BS_AUTOCHECK, 48, 264, 450, 24, idAuto)
	launchBox = makeControl(fontUI, "BUTTON", "MORPHR nach der Installation starten", WS_TABSTOP|BS_AUTOCHECK, 48, 296, 450, 24, idLaunch)
	uiLabel := "UIAccess: Overlay auch über Task-Manager (lokales Zertifikat)"
	if !isAdmin {
		uiLabel += " – nur als Administrator"
	}
	uiBox = makeControl(fontUI, "BUTTON", uiLabel, WS_TABSTOP|BS_AUTOCHECK, 48, 328, 470, 24, idUIAcc)
	if !isAdmin {
		procEnableWindow.Call(uiBox, 0)
	}
	statusText = makeControl(fontUI, "STATIC", "Bereit zur Installation.", SS_LEFT, 30, 382, 490, 44, idStatus)
	installButton = makeControl(fontUI, "BUTTON", "Installieren", WS_TABSTOP|BS_DEFPUSH, 365, 452, 155, 38, idInstall)
	cancelButton = makeControl(fontUI, "BUTTON", "Beenden", WS_TABSTOP|BS_PUSHBUTTON, 195, 452, 145, 38, idCancel)
	setChecked(startBox, true)
	setChecked(desktopBox, true)
	setChecked(launchBox, true)
	if !isAdmin {
		showStatus("Ohne Administratorrechte: Standardordner ist dein Benutzerordner.")
	}
}

func wndProc(hwnd uintptr, message uint32, wp, lp uintptr) uintptr {
	switch message {
	case WM_CREATE:
		mainHWND = hwnd
		buildUI()
		return 0
	case WM_COMMAND:
		id := wp & 0xffff
		code := (wp >> 16) & 0xffff
		if id == idCancel && code == BN_CLICKED {
			if !installing.Load() {
				procDestroyWindow.Call(hwnd)
			}
			return 0
		}
		if id == idInstall && code == BN_CLICKED {
			startInstall(hwnd)
			return 0
		}
		if id == idUpdate && code == BN_CLICKED {
			openURL(updateURL)
			return 0
		}
	case wmUpdateResult:
		text, isNew, url := describeUpdate()
		updateURL = url
		setText(versionText, text)
		if isNew {
			procShowWindow.Call(updateButton, SW_SHOW)
		}
		return 0
	case WM_CLOSE:
		if installing.Load() {
			return 0 // während der Installation nicht schliessen
		}
	case WM_DESTROY:
		procPostQuit.Call(0)
		return 0
	}
	r, _, _ := procDefWindowProc.Call(hwnd, uintptr(message), wp, lp)
	return r
}

// openURL öffnet eine Adresse im Standardbrowser (leer = Release-Übersicht).
func openURL(url string) {
	if url == "" {
		url = releasesURL
	}
	procShellExecute.Call(0, uintptr(unsafe.Pointer(w("open"))), uintptr(unsafe.Pointer(w(url))), 0, 0, SW_SHOWNORMAL)
}

func startInstall(hwnd uintptr) {
	if installing.Load() {
		return
	}
	target := strings.Trim(strings.TrimSpace(getControlText(pathEdit)), `"`)
	if target == "" {
		messageBox(hwnd, "Bitte einen Installationspfad eingeben.", "MORPHR", MB_OK|MB_ICONERROR)
		return
	}
	// Checkbox-Zustände im GUI-Thread lesen, die Arbeit läuft in einer Goroutine.
	opts := installOptions{
		Dir:       filepath.Clean(target),
		StartMenu: checked(startBox),
		Desktop:   checked(desktopBox),
		Autostart: checked(autoBox),
		Launch:    checked(launchBox),
		UIAccess:  checked(uiBox),
	}
	if opts.UIAccess && !inSecureLocation(opts.Dir) {
		messageBox(hwnd, "UIAccess funktioniert nur, wenn MORPHR in einem geschützten Ordner liegt (z. B. C:\\Program Files\\MORPHR).\n\nÄndere den Installationsordner oder nimm das Häkchen bei UIAccess weg.", "MORPHR", MB_OK|MB_ICONERROR)
		return
	}
	installing.Store(true)
	enableControls(false)
	showStatus("Installiere MORPHR …")
	go func() {
		res, err := installApp(opts)
		installing.Store(false)
		enableControls(true)
		if err != nil {
			showStatus("Installation fehlgeschlagen.")
			hint := ""
			if errors.Is(err, os.ErrPermission) {
				hint = "\n\nTipp: Wähle einen Ordner, in den du schreiben darfst (z. B. in deinem Benutzerordner), oder starte den Installer als Administrator."
			}
			messageBox(hwnd, "Fehler bei der Installation:\n"+err.Error()+hint, "MORPHR", MB_OK|MB_ICONERROR)
			return
		}
		text := "MORPHR wurde installiert unter:\n" + opts.Dir
		if res.ReplacedRunning {
			text += "\n\nMORPHR lief noch. Die neue Version ist nach einem Neustart von MORPHR aktiv."
		}
		if res.UIAccess {
			text += "\n\nUIAccess ist eingerichtet. Im System-Tab von MORPHR sollte „UIAccess aktiv“ stehen."
		}
		if len(res.Warnings) > 0 {
			text += "\n\nHinweise:\n- " + strings.Join(res.Warnings, "\n- ")
		}
		showStatus("MORPHR wurde erfolgreich installiert.")
		messageBox(hwnd, text, "MORPHR", MB_OK|MB_ICONINFO)
		if opts.Launch && !res.ReplacedRunning {
			launchApp(filepath.Join(opts.Dir, "morphr.exe"), opts.Dir)
		}
	}()
}

type installOptions struct {
	Dir       string
	StartMenu bool
	Desktop   bool
	Autostart bool
	Launch    bool
	UIAccess  bool
}

type installResult struct {
	ReplacedRunning bool
	UIAccess        bool
	Warnings        []string
}

func installApp(o installOptions) (installResult, error) {
	var res installResult
	if !filepath.IsAbs(o.Dir) {
		return res, fmt.Errorf("der Installationspfad muss absolut sein")
	}
	if err := os.MkdirAll(o.Dir, 0o755); err != nil {
		return res, err
	}
	exePath := filepath.Join(o.Dir, "morphr.exe")
	tmpPath := exePath + ".new"
	_ = os.Remove(exePath + ".old") // Rest einer früheren Aktualisierung

	// 1) Programm in eine Temp-Datei entpacken und prüfen.
	if err := extractExe(tmpPath); err != nil {
		_ = os.Remove(tmpPath)
		return res, err
	}
	// 2) An die Stelle setzen; ein laufendes morphr.exe lässt sich umbenennen.
	replaced, err := replaceFile(tmpPath, exePath)
	if err != nil {
		_ = os.Remove(tmpPath)
		return res, err
	}
	res.ReplacedRunning = replaced

	// 3) Begleitdateien: Manifest und Icon (für Verknüpfungen).
	if len(appManifest) > 0 {
		if err := os.WriteFile(exePath+".manifest", appManifest, 0o644); err != nil {
			return res, err
		}
	}
	iconPath := ""
	if len(appIcon) > 0 {
		iconPath = filepath.Join(o.Dir, "morphr.ico")
		if err := os.WriteFile(iconPath, appIcon, 0o644); err != nil {
			iconPath = ""
			res.Warnings = append(res.Warnings, "Icon konnte nicht geschrieben werden: "+err.Error())
		}
	}

	// 3b) Optional UIAccess: eingebettetes Manifest + lokales Zertifikat + Signatur.
	if o.UIAccess {
		if err := setupUIAccess(o.Dir, exePath, &res); err != nil {
			res.Warnings = append(res.Warnings, "UIAccess: "+err.Error()+" MORPHR wurde ohne UIAccess installiert.")
		}
	}

	// 4) Verknüpfungen: Fehler hier brechen die Installation nicht ab, werden aber gemeldet.
	if o.StartMenu {
		dir, err := folderOrFallback(folderPrograms, func() (string, error) {
			cfg, err := os.UserConfigDir()
			return filepath.Join(cfg, "Microsoft", "Windows", "Start Menu", "Programs"), err
		})
		if err == nil {
			err = os.MkdirAll(dir, 0o755)
		}
		if err == nil {
			err = createShortcut(filepath.Join(dir, "MORPHR.lnk"), exePath, o.Dir, iconPath)
		}
		if err != nil {
			res.Warnings = append(res.Warnings, "Startmenü-Verknüpfung: "+err.Error())
		}
	}
	if o.Desktop {
		dir, err := folderOrFallback(folderDesktop, func() (string, error) {
			home, err := os.UserHomeDir()
			return filepath.Join(home, "Desktop"), err
		})
		if err == nil {
			err = createShortcut(filepath.Join(dir, "MORPHR.lnk"), exePath, o.Dir, iconPath)
		}
		if err != nil {
			res.Warnings = append(res.Warnings, "Desktop-Verknüpfung: "+err.Error())
		}
	}
	if o.Autostart {
		if err := setRunAtLogin(exePath); err != nil {
			res.Warnings = append(res.Warnings, "Autostart: "+err.Error())
		}
	}
	return res, nil
}

// inSecureLocation: Windows akzeptiert UIAccess nur aus Programme-Ordnern bzw. dem Windows-Ordner.
func inSecureLocation(dir string) bool {
	d := strings.ToLower(filepath.Clean(dir)) + `\`
	for _, env := range []string{"ProgramW6432", "ProgramFiles", "ProgramFiles(x86)", "SystemRoot"} {
		if base := os.Getenv(env); base != "" {
			if strings.HasPrefix(d, strings.ToLower(filepath.Clean(base))+`\`) {
				return true
			}
		}
	}
	return false
}

// readExe liefert das entpackte, eingebettete Programm im Speicher.
func readExe() ([]byte, error) {
	zr, err := gzip.NewReader(bytes.NewReader(appGzip))
	if err != nil {
		return nil, err
	}
	defer zr.Close()
	return io.ReadAll(zr)
}

// Entspricht uiaccess/install-uiaccess.ps1: Zertifikat (einmalig) erstellen, in „Vertrauenswürdige
// Stammzertifizierungsstellen“ und „Vertrauenswürdige Herausgeber“ eintragen, EXE signieren.
// Der private Schlüssel entsteht auf diesem Rechner und ist nicht exportierbar.
const signScript = `param([string]$Exe)
$ErrorActionPreference = 'Stop'
$subject = 'CN=MORPHR Local UIAccess'
$cert = Get-ChildItem Cert:\LocalMachine\My | Where-Object { $_.Subject -eq $subject -and $_.NotAfter -gt (Get-Date).AddDays(30) } | Select-Object -First 1
if (-not $cert) {
    $cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject $subject -CertStoreLocation Cert:\LocalMachine\My -KeyExportPolicy NonExportable -NotAfter (Get-Date).AddYears(10)
}
$cer = Join-Path $env:TEMP 'morphr-uiaccess.cer'
Export-Certificate -Cert $cert -FilePath $cer | Out-Null
Import-Certificate -FilePath $cer -CertStoreLocation Cert:\LocalMachine\Root | Out-Null
Import-Certificate -FilePath $cer -CertStoreLocation Cert:\LocalMachine\TrustedPublisher | Out-Null
Remove-Item $cer -Force
$r = Set-AuthenticodeSignature -FilePath $Exe -Certificate $cert -HashAlgorithm SHA256
if ($r.Status -ne 'Valid') { Write-Output ('Signatur: ' + $r.Status + ' ' + $r.StatusMessage); exit 2 }
exit 0
`

func runPowerShell(script string, args ...string) (string, error) {
	f, err := os.CreateTemp("", "morphr-*.ps1")
	if err != nil {
		return "", err
	}
	defer os.Remove(f.Name())
	if _, err := f.WriteString(script); err != nil {
		f.Close()
		return "", err
	}
	f.Close()
	ps := filepath.Join(os.Getenv("SystemRoot"), "System32", "WindowsPowerShell", "v1.0", "powershell.exe")
	ctx, cancel := context.WithTimeout(context.Background(), 3*time.Minute)
	defer cancel()
	cmd := exec.CommandContext(ctx, ps, append([]string{"-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", f.Name()}, args...)...)
	cmd.SysProcAttr = &syscall.SysProcAttr{HideWindow: true, CreationFlags: 0x08000000}
	out, err := cmd.CombinedOutput()
	return strings.TrimSpace(string(out)), err
}

// setupUIAccess ersetzt die frisch installierte morphr.exe durch eine signierte Fassung mit
// eingebettetem uiAccess-Manifest. Schlägt etwas fehl, bleibt die normale EXE unverändert.
func setupUIAccess(dir, exePath string, res *installResult) error {
	if !isAdmin {
		return errors.New("Dafür sind Administratorrechte nötig.")
	}
	if !inSecureLocation(dir) {
		return errors.New("MORPHR muss in C:\\Program Files liegen.")
	}
	exe, err := readExe()
	if err != nil {
		return err
	}
	manifest, err := manifestWithUIAccess(appManifest)
	if err != nil {
		return err
	}
	patched, err := embedManifest(exe, manifest)
	if err != nil {
		return err
	}
	tmp := exePath + ".ui"
	_ = os.Remove(tmp)
	if err := os.WriteFile(tmp, patched, 0o755); err != nil {
		return err
	}
	defer os.Remove(tmp)
	showStatus("UIAccess wird eingerichtet (Zertifikat, Signatur) …")
	if out, err := runPowerShell(signScript, "-Exe", tmp); err != nil {
		return fmt.Errorf("Signieren fehlgeschlagen (%v): %s", err, out)
	}
	replaced, err := replaceFile(tmp, exePath)
	if err != nil {
		return err
	}
	res.ReplacedRunning = res.ReplacedRunning || replaced
	_ = os.Remove(exePath + ".manifest") // das Manifest steckt jetzt in der EXE
	res.UIAccess = true
	return nil
}

// extractExe entpackt das eingebettete Programm und prüft, dass es wie eine EXE aussieht.
func extractExe(dst string) error {
	zr, err := gzip.NewReader(bytes.NewReader(appGzip))
	if err != nil {
		return fmt.Errorf("Programmarchiv kann nicht geöffnet werden: %w", err)
	}
	defer zr.Close()
	f, err := os.Create(dst)
	if err != nil {
		return err
	}
	n, copyErr := io.Copy(f, zr)
	closeErr := f.Close()
	if copyErr != nil {
		return fmt.Errorf("Programmarchiv ist beschädigt: %w", copyErr)
	}
	if closeErr != nil {
		return closeErr
	}
	head := make([]byte, 2)
	g, err := os.Open(dst)
	if err != nil {
		return err
	}
	_, _ = io.ReadFull(g, head)
	g.Close()
	if n < 1<<20 || head[0] != 'M' || head[1] != 'Z' {
		return fmt.Errorf("das entpackte Programm ist ungültig (%d Bytes)", n)
	}
	return nil
}

// replaceFile ersetzt dst durch tmp. Ist dst gesperrt (MORPHR läuft), wird es zu dst+".old"
// umbenannt – das ist bei laufenden EXE-Dateien erlaubt. Rückgabe true = es lief noch.
func replaceFile(tmp, dst string) (bool, error) {
	if err := os.Rename(tmp, dst); err == nil {
		return false, nil
	}
	old := dst + ".old"
	_ = os.Remove(old)
	if _, err := os.Stat(dst); err == nil {
		if err := os.Rename(dst, old); err != nil {
			return false, fmt.Errorf("morphr.exe kann nicht ersetzt werden (läuft MORPHR noch? Bitte beenden): %w", err)
		}
	}
	if err := os.Rename(tmp, dst); err != nil {
		_ = os.Rename(old, dst) // zurückrollen
		return false, err
	}
	return true, nil
}

func folderOrFallback(id guid, fallback func() (string, error)) (string, error) {
	if p, err := knownFolder(id); err == nil && p != "" {
		return p, nil
	}
	return fallback()
}

func knownFolder(id guid) (string, error) {
	if procSHGetKnownFolder.Find() != nil {
		return "", errors.New("SHGetKnownFolderPath nicht verfügbar")
	}
	var path *uint16
	hr, _, _ := procSHGetKnownFolder.Call(uintptr(unsafe.Pointer(&id)), 0, 0, uintptr(unsafe.Pointer(&path)))
	if int32(hr) < 0 || path == nil {
		return "", fmt.Errorf("Ordner nicht gefunden: 0x%08x", uint32(hr))
	}
	defer procCoTaskMemFree.Call(uintptr(unsafe.Pointer(path)))
	n := 0
	for *(*uint16)(unsafe.Add(unsafe.Pointer(path), n*2)) != 0 {
		n++
	}
	return syscall.UTF16ToString(unsafe.Slice(path, n)), nil
}

// comMethod liest Eintrag `index` aus der Methodentabelle eines COM-Objekts.
func comMethod(obj uintptr, index uintptr) uintptr {
	vtable := *(*uintptr)(unsafe.Pointer(obj))                                   //nolint:govet // Zeiger stammt von COM
	return *(*uintptr)(unsafe.Pointer(vtable + index*unsafe.Sizeof(uintptr(0)))) //nolint:govet
}

// createShortcut erstellt eine .lnk-Datei über die ShellLink-COM-Schnittstelle.
func createShortcut(linkPath, target, workDir, iconPath string) error {
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()
	hr, _, _ := procCoInitialize.Call(0, COINIT_APARTMENT)
	if int32(hr) < 0 {
		return fmt.Errorf("COM-Initialisierung fehlgeschlagen: 0x%08x", uint32(hr))
	}
	defer procCoUninitialize.Call()

	clsid := guid{0x00021401, 0, 0, [8]byte{0xC0, 0, 0, 0, 0, 0, 0, 0x46}}
	iid := guid{0x000214F9, 0, 0, [8]byte{0xC0, 0, 0, 0, 0, 0, 0, 0x46}}
	var shellLink uintptr
	hr, _, _ = procCoCreate.Call(uintptr(unsafe.Pointer(&clsid)), 0, CLSCTX_INPROC,
		uintptr(unsafe.Pointer(&iid)), uintptr(unsafe.Pointer(&shellLink)))
	if int32(hr) < 0 || shellLink == 0 {
		return fmt.Errorf("ShellLink konnte nicht erstellt werden: 0x%08x", uint32(hr))
	}
	defer comRelease(shellLink)

	// IShellLinkW-Methodentabelle: 0 QueryInterface, 2 Release, 7 SetDescription,
	// 9 SetWorkingDirectory, 17 SetIconLocation, 20 SetPath.
	if hr, _, _ = syscall.SyscallN(comMethod(shellLink, 20), shellLink, uintptr(unsafe.Pointer(w(target)))); int32(hr) < 0 {
		return fmt.Errorf("Shortcut-Ziel konnte nicht gesetzt werden: 0x%08x", uint32(hr))
	}
	if hr, _, _ = syscall.SyscallN(comMethod(shellLink, 9), shellLink, uintptr(unsafe.Pointer(w(workDir)))); int32(hr) < 0 {
		return fmt.Errorf("Arbeitsordner konnte nicht gesetzt werden: 0x%08x", uint32(hr))
	}
	syscall.SyscallN(comMethod(shellLink, 7), shellLink, uintptr(unsafe.Pointer(w("MORPHR – Cursor-Morphing"))))
	if iconPath != "" {
		syscall.SyscallN(comMethod(shellLink, 17), shellLink, uintptr(unsafe.Pointer(w(iconPath))), 0)
	}

	persistIID := guid{0x0000010b, 0, 0, [8]byte{0xC0, 0, 0, 0, 0, 0, 0, 0x46}}
	var persist uintptr
	if hr, _, _ = syscall.SyscallN(comMethod(shellLink, 0), shellLink, uintptr(unsafe.Pointer(&persistIID)), uintptr(unsafe.Pointer(&persist))); int32(hr) < 0 || persist == 0 {
		return fmt.Errorf("IPersistFile konnte nicht abgefragt werden: 0x%08x", uint32(hr))
	}
	defer comRelease(persist)
	// IPersistFile: 6 = Save(Dateiname, merken)
	if hr, _, _ = syscall.SyscallN(comMethod(persist, 6), persist, uintptr(unsafe.Pointer(w(linkPath))), 1); int32(hr) < 0 {
		return fmt.Errorf("Shortcut konnte nicht gespeichert werden: 0x%08x", uint32(hr))
	}
	return nil
}

func comRelease(obj uintptr) {
	if obj == 0 {
		return
	}
	syscall.SyscallN(comMethod(obj, 2), obj)
}

// setRunAtLogin schreibt den Autostart genauso wie die App selbst: "pfad" --autostart.
func setRunAtLogin(exePath string) error {
	var key uintptr
	var disposition uint32
	hr, _, _ := procRegCreate.Call(HKEY_CURRENT_USER,
		uintptr(unsafe.Pointer(w(`Software\Microsoft\Windows\CurrentVersion\Run`))), 0, 0,
		0, KEY_SET_VALUE, 0, uintptr(unsafe.Pointer(&key)), uintptr(unsafe.Pointer(&disposition)))
	if hr != 0 {
		return syscall.Errno(hr)
	}
	defer procRegClose.Call(key)
	value, err := syscall.UTF16FromString(`"` + exePath + `" --autostart`) // enthält schon die abschliessende 0
	if err != nil {
		return err
	}
	r, _, _ := procRegSet.Call(key, uintptr(unsafe.Pointer(w("MORPHR"))), 0, REG_SZ,
		uintptr(unsafe.Pointer(&value[0])), uintptr(len(value)*2))
	if r != 0 {
		return syscall.Errno(r)
	}
	return nil
}

// launchApp startet MORPHR mit normalen Rechten: Der Installer läuft (meist) erhöht, und ein
// direkt gestartetes Programm würde die erhöhten Rechte erben. Explorer startet es normal.
func launchApp(exe, dir string) {
	r, _, _ := procShellExecute.Call(0, uintptr(unsafe.Pointer(w("open"))),
		uintptr(unsafe.Pointer(w("explorer.exe"))), uintptr(unsafe.Pointer(w(`"`+exe+`"`))), 0, SW_SHOWNORMAL)
	if r > 32 {
		return
	}
	procShellExecute.Call(0, uintptr(unsafe.Pointer(w("open"))),
		uintptr(unsafe.Pointer(w(exe))), 0, uintptr(unsafe.Pointer(w(dir))), SW_SHOWNORMAL)
}

func main() {
	admin, _, _ := procIsUserAdmin.Call()
	isAdmin = admin != 0
	if !isAdmin {
		// Bei Bedarf Administratorrechte anfordern (für C:\Program Files). Wird abgelehnt,
		// läuft der Installer ohne und schlägt einen Ordner im Benutzerprofil vor.
		if exe, err := os.Executable(); err == nil {
			ret, _, _ := procShellExecute.Call(0, uintptr(unsafe.Pointer(w("runas"))),
				uintptr(unsafe.Pointer(w(exe))), 0, 0, SW_SHOWNORMAL)
			if ret > 32 {
				return
			}
		}
	}

	if procGetDpiForSystem.Find() == nil {
		if d, _, _ := procGetDpiForSystem.Call(); d >= 96 {
			dpi = int32(d)
		}
	}

	instance, _, _ := procGetModuleHandle.Call(0)
	className := w("MORPHRInstallerWindow")
	icon, _, _ := procLoadIcon.Call(0, 32512) // Standard-Anwendungssymbol
	cursor, _, _ := procLoadCursor.Call(0, 32512)
	cb := syscall.NewCallback(wndProc)
	wc := wndClassEx{
		Size: uint32(unsafe.Sizeof(wndClassEx{})), Style: 3, WndProc: cb,
		Instance: instance, Icon: icon, Cursor: cursor,
		Background: 16, // COLOR_BTNFACE + 1: passt zu den Steuerelementen
		ClassName:  className,
	}
	if atom, _, _ := procRegisterClassEx.Call(uintptr(unsafe.Pointer(&wc))); atom == 0 {
		messageBox(0, "Das Installationsfenster konnte nicht erstellt werden.", "MORPHR", MB_OK|MB_ICONERROR)
		return
	}
	// Fenstergrösse aus der gewünschten Innenfläche (inkl. Titelleiste und Rahmen) berechnen.
	style := uintptr(WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX)
	rc := rect{0, 0, int32(sc(556)), int32(sc(510))}
	procAdjustWindowRect.Call(uintptr(unsafe.Pointer(&rc)), style, 0, 0)
	hwnd, _, _ := procCreateWindowEx.Call(0, uintptr(unsafe.Pointer(className)),
		uintptr(unsafe.Pointer(w("MORPHR Setup"))), style,
		CW_USEDEFAULT, CW_USEDEFAULT, uintptr(rc.Right-rc.Left), uintptr(rc.Bottom-rc.Top), 0, 0, instance, 0)
	if hwnd == 0 {
		messageBox(0, "Das Installationsfenster konnte nicht erstellt werden.", "MORPHR", MB_OK|MB_ICONERROR)
		return
	}
	mainHWND = hwnd
	procShowWindow.Call(hwnd, SW_SHOW)
	procUpdateWindow.Call(hwnd)
	procSetFocus.Call(installButton)

	// Neueste Version bei GitHub erfragen, ohne das Fenster zu blockieren.
	go func() {
		info, err := fetchLatest()
		storeUpdateResult(info, err)
		procPostMessage.Call(hwnd, wmUpdateResult, 0, 0)
	}()

	var m msg
	for {
		r, _, _ := procGetMessage.Call(uintptr(unsafe.Pointer(&m)), 0, 0, 0)
		if int32(r) <= 0 {
			break
		}
		// Tab-Navigation, Enter = Installieren, Leertaste für Häkchen.
		if d, _, _ := procIsDialogMessage.Call(hwnd, uintptr(unsafe.Pointer(&m))); d != 0 {
			continue
		}
		procTranslateMsg.Call(uintptr(unsafe.Pointer(&m)))
		procDispatchMsg.Call(uintptr(unsafe.Pointer(&m)))
	}
}
