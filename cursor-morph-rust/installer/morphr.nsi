; MORPHR-Installer (NSIS 3, Unicode) - normaler Setup-Assistent, ganz ohne PowerShell.
;
; Wird von installer\build-installer.ps1 gebaut. Parameter (/D...):
;   VERSION   z. B. 0.18.1          (aus Cargo.toml)
;   VERSION4  z. B. 0.18.1.0        (4-teilig, fuer die Dateiinfo)
;   BUILDID   Hash der EXE          (erkennt neuen Build bei gleicher Versionsnummer)
;   PAYLOAD   Pfad zur morphr.exe   (target\release\morphr.exe)
;   OUTFILE   Pfad der Setup.exe
;   ICON      optional: .ico fuer Installer, Verknuepfungen und Deinstallation
;   CERTFILE  public code-signing CER embedded in setup
;   CERTTHUMBPRINT  thumbprint of the MORPHR signing certificate
;
; Seiten: Willkommen -> Komponenten -> Zielordner -> Installation -> Fertig.
; Ist MORPHR schon installiert, wird am gleichen Ort aktualisiert; Einstellungen, Profile und
; Cursor in %LOCALAPPDATA%\MORPHR bleiben unberuehrt. Protokoll: %TEMP%\MORPHR-Setup.log

Unicode true
SetCompressor /SOLID lzma
RequestExecutionLevel admin
ManifestDPIAware true
ManifestSupportedOS Win10

!ifndef VERSION
  !define VERSION "0.0.0"
!endif
!ifndef VERSION4
  !define VERSION4 "0.0.0.0"
!endif
!ifndef BUILDID
  !define BUILDID "dev"
!endif
!ifndef PAYLOAD
  !define PAYLOAD "..\target\release\morphr.exe"
!endif
!ifndef OUTFILE
  !define OUTFILE "..\dist\MORPHR-Setup-${VERSION}.exe"
!endif
!ifndef CERTFILE
  !define CERTFILE "..\dist\MORPHR-CodeSigning.cer"
!endif
!ifndef CERTTHUMBPRINT
  !define CERTTHUMBPRINT ""
!endif

!define APPNAME   "MORPHR"
!define UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\MORPHR"
!define RUNKEY    "Software\Microsoft\Windows\CurrentVersion\Run"

Name "${APPNAME}"
OutFile "${OUTFILE}"
InstallDir "$PROGRAMFILES64\${APPNAME}"
BrandingText "${APPNAME} ${VERSION}"

VIProductVersion "${VERSION4}"
VIAddVersionKey "ProductName" "${APPNAME}"
VIAddVersionKey "FileDescription" "${APPNAME} Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "${APPNAME}"

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"
!include "WordFunc.nsh"
!include "FileFunc.nsh"
!include "WinMessages.nsh"
!include "Sections.nsh"
!include "StrFunc.nsh"
${StrStr}
!insertmacro VersionCompare
!insertmacro GetSize

Var Mode          ; install | update | repair | downgrade
Var InstVer       ; bereits installierte Version (leer = nicht installiert)
Var InstBuild     ; bereits installierter Build
Var WasRunning    ; 1 = MORPHR lief vor der Installation

!ifdef ICON
  !define MUI_ICON "${ICON}"
  !define MUI_UNICON "${ICON}"
!endif
!define MUI_ABORTWARNING

; --- Hilfsmakros --------------------------------------------------------------------------------

; Meldung im Installationsfenster und im Protokoll %TEMP%\MORPHR-Setup.log.
!macro Log text
  DetailPrint "${text}"
  FileOpen $9 "$TEMP\MORPHR-Setup.log" a
  ${IfNot} ${Errors}
    FileSeek $9 0 END
    FileWrite $9 "${text}$\r$\n"
    FileClose $9
  ${EndIf}
  ClearErrors
!macroend

; Beendet MORPHR samt Waechter und gibt die Windows-Cursor zurueck, falls MORPHR sie gerade
; durch transparente ersetzt hatte (sonst waere die Maus nach dem Beenden unsichtbar).
!macro StopMorphr
  nsExec::Exec '"$SYSDIR\taskkill.exe" /F /IM morphr.exe'
  Pop $R8
  Sleep 1500
  ${If} ${FileExists} "$LOCALAPPDATA\MORPHR\blank-cursors-active"
    ${If} ${FileExists} "$LOCALAPPDATA\MORPHR\previous-cursors.reg"
      nsExec::Exec '"$SYSDIR\reg.exe" import "$LOCALAPPDATA\MORPHR\previous-cursors.reg"'
      Pop $R8
    ${EndIf}
    Delete "$LOCALAPPDATA\MORPHR\blank-cursors-active"
    System::Call 'user32::SystemParametersInfo(i 0x57, i 0, p 0, i 0)'
  ${EndIf}
!macroend

; Raeumt eine fruehere Installation in einem ANDEREN Ordner auf (nur bekannte Dateien), damit
; keine alte morphr.exe uebrig bleibt, die ueber eine alte Verknuepfung weiter startet.
!macro CleanOldDir dir
  ${If} "${dir}" != ""
  ${AndIf} "${dir}" != "$INSTDIR"
    ${If} ${FileExists} "${dir}\morphr.exe"
      !insertmacro Log "Alte Installation gefunden und entfernt: ${dir}"
      Delete "${dir}\morphr.exe"
      Delete "${dir}\morphr.exe.old"
      Delete "${dir}\morphr.exe.bak"
      Delete "${dir}\morphr.ico"
      Delete "${dir}\helper.ps1"
      Delete "${dir}\install-uiaccess.ps1"
      Delete "${dir}\Uninstall.exe"
      RMDir "${dir}"
    ${EndIf}
  ${EndIf}
!macroend

; Entfernt alte Startmenue-Verknuepfungen (aktueller Benutzer und alle Benutzer), die noch auf eine
; alte morphr.exe zeigen koennten. Die neue Verknuepfung wird danach angelegt.
!macro CleanOldShortcuts
  SetShellVarContext current
  Delete "$SMPROGRAMS\${APPNAME}.lnk"
  Delete "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk"
  RMDir "$SMPROGRAMS\${APPNAME}"
  SetShellVarContext all
  Delete "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk"
  RMDir "$SMPROGRAMS\${APPNAME}"
!macroend

; --- Seiten ------------------------------------------------------------------------------------
!define MUI_PAGE_CUSTOMFUNCTION_SHOW WelcomeShow
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_TEXT "MORPHR jetzt starten"
!define MUI_FINISHPAGE_RUN_FUNCTION LaunchApp
!define MUI_PAGE_CUSTOMFUNCTION_SHOW FinishShow
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "German"

; --- UIAccess publisher trust -----------------------------------------------------------------
; Das Zertifikat wird nur nach ausdruecklicher Zustimmung des Nutzers in die Computer-Speicher
; Root und TrustedPublisher importiert. Die private PFX-Datei ist NICHT Bestandteil des Setups.
Section "UIAccess-Zertifikat vertrauen (erforderlich fuer UIAccess)" SecTrust
  SectionIn RO
  ${If} ${Silent}
    DetailPrint "Stille Installation: Zertifikatsvertrauen wird nicht automatisch eingerichtet."
    Goto TrustDone
  ${EndIf}
  MessageBox MB_YESNO|MB_ICONEXCLAMATION|MB_DEFBUTTON2 "MORPHR verwendet ein selbstsigniertes UIAccess-Code-Signing-Zertifikat. Wenn du zustimmst, wird genau dieses MORPHR-Zertifikat in den Windows-Zertifikatsspeichern 'Vertrauenswuerdige Stammzertifizierungsstellen' und 'Vertrauenswuerdige Herausgeber' dieses Computers eingetragen. Dadurch vertraut Windows diesem Herausgeber. Fahre nur fort, wenn du MORPHR aus einer Quelle erhalten hast, der du vertraust. Fortfahren?" /SD IDNO IDYES +2
    Goto TrustSkipped
  SetOutPath "$PLUGINSDIR"
  File /oname=MORPHR-CodeSigning.cer "${CERTFILE}"
  !insertmacro Log "Installiere MORPHR-Code-Signing-Zertifikat nach Zustimmung ..."
  ExecWait '"$SYSDIR\certutil.exe" -addstore -f Root "$PLUGINSDIR\MORPHR-CodeSigning.cer"' $0
  ${If} $0 != 0
    MessageBox MB_OK|MB_ICONSTOP "Das MORPHR-Zertifikat konnte nicht in 'Trusted Root' installiert werden. UIAccess wird nicht funktionieren. Fehlercode: $0" /SD IDOK
    Abort
  ${EndIf}
  ExecWait '"$SYSDIR\certutil.exe" -addstore -f TrustedPublisher "$PLUGINSDIR\MORPHR-CodeSigning.cer"' $0
  ${If} $0 != 0
    MessageBox MB_OK|MB_ICONSTOP "Das MORPHR-Zertifikat konnte nicht in 'Trusted Publishers' installiert werden. UIAccess wird nicht funktionieren. Fehlercode: $0" /SD IDOK
    Abort
  ${EndIf}
  WriteRegStr HKLM "Software\MORPHR" "UIAccessCertThumbprint" "${CERTTHUMBPRINT}"
  !insertmacro Log "MORPHR-Zertifikat wurde in beiden Computer-Speichern installiert."
  Goto TrustDone
TrustSkipped:
  !insertmacro Log "Nutzer hat das Zertifikatsvertrauen abgelehnt; UIAccess bleibt inaktiv."
TrustDone:
SectionEnd

; --- Installation / Update --------------------------------------------------------------------
Section "MORPHR" SecMain
  SectionIn RO
  SetRegView 64
  SetShellVarContext all
  SetOverwrite on

  Delete "$TEMP\MORPHR-Setup.log"
  !insertmacro Log "MORPHR ${VERSION} (Build ${BUILDID}), Modus: $Mode"
  !insertmacro Log "Zielordner: $INSTDIR"

  ; War MORPHR gestartet? (fuer den Neustart nach einer stillen Installation)
  StrCpy $WasRunning "0"
  nsExec::ExecToStack '"$SYSDIR\tasklist.exe" /FI "IMAGENAME eq morphr.exe" /NH /FO CSV'
  Pop $R8
  Pop $R7
  ${StrStr} $R6 "$R7" "morphr.exe"
  ${If} $R6 != ""
    StrCpy $WasRunning "1"
  ${EndIf}

  !insertmacro Log "Beende laufendes MORPHR ..."
  !insertmacro StopMorphr

  CreateDirectory "$INSTDIR"
  SetOutPath "$INSTDIR"

  ; Alte Datei entfernen. Laesst sie sich nicht loeschen (noch in Benutzung), wird sie umbenannt
  ; und beim naechsten Neustart geloescht.
  ${If} ${FileExists} "$INSTDIR\morphr.exe"
    !insertmacro Log "Ersetze vorhandene Version ..."
    Delete "$INSTDIR\morphr.exe.old"
    Delete "$INSTDIR\morphr.exe"
    ${If} ${FileExists} "$INSTDIR\morphr.exe"
      Rename "$INSTDIR\morphr.exe" "$INSTDIR\morphr.exe.old"
      Delete /REBOOTOK "$INSTDIR\morphr.exe.old"
    ${EndIf}
  ${EndIf}

  ; Alte Kopien an anderen Orten suchen und entfernen (Ordner aus den Eintraegen frueherer
  ; Installer, aus beiden Registry-Sichten, und die uebliche Standardorte).
  ReadRegStr $R2 HKCU "${RUNKEY}" "MORPHR"
  !insertmacro Log "Autostart-Eintrag vorher: $R2"
  ReadRegStr $R2 HKCU "${UNINSTKEY}" "InstallLocation"
  !insertmacro CleanOldDir "$R2"
  SetRegView 32
  ReadRegStr $R2 HKLM "${UNINSTKEY}" "InstallLocation"
  DeleteRegKey HKLM "${UNINSTKEY}"
  SetRegView 64
  !insertmacro CleanOldDir "$R2"
  DeleteRegKey HKCU "${UNINSTKEY}"
  !insertmacro CleanOldDir "$PROGRAMFILES32\${APPNAME}"
  !insertmacro CleanOldDir "$PROGRAMFILES64\${APPNAME}"
  !insertmacro CleanOldDir "$LOCALAPPDATA\Programs\${APPNAME}"
  !insertmacro CleanOldShortcuts

  !insertmacro Log "Kopiere Programmdateien ..."
  ClearErrors
  SetOverwrite try
  File "/oname=morphr.exe" "${PAYLOAD}"
  ${If} ${Errors}
  ${OrIfNot} ${FileExists} "$INSTDIR\morphr.exe"
    !insertmacro Log "FEHLER: morphr.exe konnte nicht nach $INSTDIR geschrieben werden."
    MessageBox MB_OK|MB_ICONSTOP "MORPHR konnte nicht installiert werden.$\r$\n$\r$\nDie Datei $INSTDIR\morphr.exe lässt sich nicht schreiben. Bitte MORPHR beenden und die Installation wiederholen.$\r$\n$\r$\nDetails: $TEMP\MORPHR-Setup.log" /SD IDOK
    SetErrorLevel 21
    Abort
  ${EndIf}
  SetOverwrite on
  FileOpen $R5 "$INSTDIR\morphr.exe" r
  FileSeek $R5 0 END $R4
  FileClose $R5
  !insertmacro Log "Installiert: $INSTDIR\morphr.exe ($R4 Bytes)"

  ; Symbol fuer Verknuepfungen und die Deinstallation (die EXE selbst enthaelt keins).
  StrCpy $R1 "$INSTDIR\morphr.exe"
  !ifdef ICON
    File "/oname=morphr.ico" "${ICON}"
    ${If} ${FileExists} "$INSTDIR\morphr.ico"
      StrCpy $R1 "$INSTDIR\morphr.ico"
    ${EndIf}
  !endif

  ; Reste frueherer Installer aufraeumen (PowerShell-Helfer und Sicherungen).
  Delete "$INSTDIR\helper.ps1"
  Delete "$INSTDIR\install-uiaccess.ps1"
  Delete "$INSTDIR\morphr.exe.bak"

  !insertmacro Log "Lege Startmenü-Eintrag und Deinstallation an ..."
  CreateShortcut "$SMPROGRAMS\${APPNAME}.lnk" "$INSTDIR\morphr.exe" "" "$R1" 0
  ${If} ${FileExists} "$SMPROGRAMS\${APPNAME}.lnk"
    !insertmacro Log "Startmenue-Verknuepfung: $SMPROGRAMS\${APPNAME}.lnk -> $INSTDIR\morphr.exe"
  ${Else}
    !insertmacro Log "WARNUNG: Startmenue-Verknuepfung konnte nicht angelegt werden."
  ${EndIf}
  ; Eine alte Desktop-Verknuepfung des Benutzers auf die neue Datei umstellen.
  SetShellVarContext current
  ${If} ${FileExists} "$DESKTOP\${APPNAME}.lnk"
    CreateShortcut "$DESKTOP\${APPNAME}.lnk" "$INSTDIR\morphr.exe" "" "$R1" 0
    !insertmacro Log "Desktop-Verknuepfung des Benutzers aktualisiert."
  ${EndIf}
  SetShellVarContext all
  ; Explorer und Windows-Suche ueber geaenderte Verknuepfungen informieren.
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  ; Eintrag unter "Apps & Features" (zugleich die Erkennung fuer spaetere Updates).
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegStr HKLM "${UNINSTKEY}" "DisplayName" "${APPNAME}"
  WriteRegStr HKLM "${UNINSTKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "${UNINSTKEY}" "BuildId" "${BUILDID}"
  WriteRegStr HKLM "${UNINSTKEY}" "Publisher" "${APPNAME}"
  WriteRegStr HKLM "${UNINSTKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "${UNINSTKEY}" "DisplayIcon" "$R1"
  WriteRegStr HKLM "${UNINSTKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKLM "${UNINSTKEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKLM "${UNINSTKEY}" "NoModify" 1
  WriteRegDWORD HKLM "${UNINSTKEY}" "NoRepair" 1
  WriteRegDWORD HKLM "${UNINSTKEY}" "EstimatedSize" $0

  ; Alten Autostart-Eintrag (evtl. mit anderem Pfad) entfernen; der Abschnitt
  ; "Mit Windows starten" setzt ihn bei Bedarf neu auf den Zielordner.
  DeleteRegValue HKCU "${RUNKEY}" "MORPHR"

  !insertmacro Log "Fertig."
SectionEnd

Section "Desktop-Verknüpfung" SecDesktop
  SetShellVarContext all
  ${If} ${FileExists} "$INSTDIR\morphr.ico"
    CreateShortcut "$DESKTOP\${APPNAME}.lnk" "$INSTDIR\morphr.exe" "" "$INSTDIR\morphr.ico" 0
  ${Else}
    CreateShortcut "$DESKTOP\${APPNAME}.lnk" "$INSTDIR\morphr.exe" "" "$INSTDIR\morphr.exe" 0
  ${EndIf}
SectionEnd

Section /o "Mit Windows starten" SecAutostart
  WriteRegStr HKCU "${RUNKEY}" "MORPHR" '"$INSTDIR\morphr.exe" --autostart'
SectionEnd

Section "-Neustart" SecRestart
  ; Bei einer stillen Installation (/S) lief MORPHR vorher: wieder starten.
  ${If} ${Silent}
  ${AndIf} $WasRunning == "1"
    Exec '"$WINDIR\explorer.exe" "$INSTDIR\morphr.exe"'
  ${EndIf}
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecMain} "Das Programm selbst und der Eintrag im Startmenü."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "Legt ein Symbol auf dem Desktop an."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecAutostart} "Startet MORPHR beim Anmelden im Hintergrund (Tray-Symbol)."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

; --- Start: vorhandene Installation erkennen ----------------------------------------------------
Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "MORPHR benötigt ein 64-Bit-Windows." /SD IDOK
    SetErrorLevel 2
    Abort
  ${EndIf}
  SetRegView 64
  SetShellVarContext all

  ; Nur ein Installer gleichzeitig.
  System::Call 'kernel32::CreateMutex(p 0, i 1, t "MORPHR-Setup-Mutex") p .r1 ?e'
  Pop $R0
  ${If} $R0 = 183
    MessageBox MB_OK|MB_ICONEXCLAMATION "Die MORPHR-Installation läuft bereits." /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}

  StrCpy $Mode "install"
  ReadRegStr $InstVer HKLM "${UNINSTKEY}" "DisplayVersion"
  ReadRegStr $InstBuild HKLM "${UNINSTKEY}" "BuildId"

  ; Update: am bisherigen Ort installieren (auch wenn er nicht der Standardordner ist).
  ReadRegStr $R0 HKLM "${UNINSTKEY}" "InstallLocation"
  ${If} $R0 != ""
    StrCpy $INSTDIR $R0
  ${EndIf}
  ${If} $InstVer == ""
    ; Eintrag eines frueheren Installers koennte in der 32-Bit-Sicht stehen.
    SetRegView 32
    ReadRegStr $InstVer HKLM "${UNINSTKEY}" "DisplayVersion"
    ReadRegStr $InstBuild HKLM "${UNINSTKEY}" "BuildId"
    ReadRegStr $R0 HKLM "${UNINSTKEY}" "InstallLocation"
    SetRegView 64
    ${If} $R0 != ""
      StrCpy $INSTDIR $R0
    ${EndIf}
  ${EndIf}

  ${If} $InstVer != ""
    ${VersionCompare} "$InstVer" "${VERSION}" $R0
    ${If} $R0 = 2
      StrCpy $Mode "update"
    ${ElseIf} $R0 = 0
      ${If} $InstBuild == "${BUILDID}"
        StrCpy $Mode "repair"
      ${Else}
        StrCpy $Mode "update" ; gleiche Versionsnummer, aber neuer Build
      ${EndIf}
    ${Else}
      StrCpy $Mode "downgrade"
      MessageBox MB_YESNO|MB_ICONEXCLAMATION "Es ist eine neuere Version installiert ($InstVer).$\r$\n$\r$\nTrotzdem die ältere Version ${VERSION} installieren?" /SD IDNO IDYES +3
      SetErrorLevel 3
      Abort
    ${EndIf}
  ${EndIf}

  ; Bei einem Update die bisherigen Einstellungen uebernehmen: keine neue Desktop-Verknuepfung,
  ; wenn bisher keine existierte.
  ${If} $InstVer != ""
  ${AndIfNot} ${FileExists} "$DESKTOP\${APPNAME}.lnk"
    SectionSetFlags ${SecDesktop} 0
  ${EndIf}

  ; Autostart vorwaehlen, wenn MORPHR schon beim Anmelden startet.
  ReadRegStr $R0 HKCU "${RUNKEY}" "MORPHR"
  ${If} $R0 != ""
    SectionSetFlags ${SecAutostart} ${SF_SELECTED}
  ${EndIf}
FunctionEnd

Function WelcomeShow
  ${If} $Mode == "update"
    SendMessage $mui.WelcomePage.Title ${WM_SETTEXT} 0 "STR:MORPHR aktualisieren"
    StrCpy $R0 "MORPHR $InstVer ist bereits installiert.$\r$\n$\r$\nDieser Assistent aktualisiert auf Version ${VERSION}. Einstellungen, Profile und Cursor bleiben erhalten. Ein laufendes MORPHR wird kurz beendet.$\r$\n$\r$\nKlicke auf Weiter, um fortzufahren."
  ${ElseIf} $Mode == "repair"
    SendMessage $mui.WelcomePage.Title ${WM_SETTEXT} 0 "STR:MORPHR reparieren"
    StrCpy $R0 "MORPHR ${VERSION} ist bereits in dieser Version installiert. Der Assistent installiert die Programmdateien neu. Einstellungen, Profile und Cursor bleiben erhalten.$\r$\n$\r$\nKlicke auf Weiter, um fortzufahren."
  ${ElseIf} $Mode == "downgrade"
    SendMessage $mui.WelcomePage.Title ${WM_SETTEXT} 0 "STR:Ältere Version installieren"
    StrCpy $R0 "Installiert ist MORPHR $InstVer. Es wird auf Version ${VERSION} zurückgesetzt. Einstellungen, Profile und Cursor bleiben erhalten.$\r$\n$\r$\nKlicke auf Weiter, um fortzufahren."
  ${Else}
    SendMessage $mui.WelcomePage.Title ${WM_SETTEXT} 0 "STR:MORPHR ${VERSION} installieren"
    StrCpy $R0 "Dieser Assistent installiert MORPHR auf deinem Computer.$\r$\n$\r$\nKlicke auf Weiter, um fortzufahren."
  ${EndIf}
  SendMessage $mui.WelcomePage.Text ${WM_SETTEXT} 0 "STR:$R0"
FunctionEnd

Function FinishShow
  StrCpy $R0 "MORPHR ${VERSION} wurde installiert nach:$\r$\n$INSTDIR$\r$\n$\r$\nDu findest MORPHR im Startmenü (Windows-Taste, „MORPHR“ tippen)."
  SendMessage $mui.FinishPage.Text ${WM_SETTEXT} 0 "STR:$R0"
FunctionEnd

Function LaunchApp
  ; Ueber den Explorer starten, damit MORPHR mit normalen (nicht erhoehten) Rechten laeuft.
  Exec '"$WINDIR\explorer.exe" "$INSTDIR\morphr.exe"'
FunctionEnd

; --- Deinstallation -----------------------------------------------------------------------------
Function un.onInit
  SetRegView 64
  SetShellVarContext all
FunctionEnd

Section "Uninstall"
  SetRegView 64
  SetShellVarContext all

  StrCpy $R9 "0"
  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Sollen auch deine MORPHR-Einstellungen, Profile und Cursor-Sicherungen gelöscht werden?$\r$\n$\r$\n(Ordner: $LOCALAPPDATA\MORPHR)$\r$\n$\r$\nNein = behalten (empfohlen, falls du MORPHR später wieder installierst)." /SD IDNO IDNO +2
  StrCpy $R9 "1"

  DetailPrint "Beende MORPHR und gebe die Windows-Cursor zurück ..."
  !insertmacro StopMorphr

  Delete "$SMPROGRAMS\${APPNAME}.lnk"
  Delete "$DESKTOP\${APPNAME}.lnk"
  Delete "$INSTDIR\morphr.exe"
  Delete "$INSTDIR\morphr.exe.old"
  Delete "$INSTDIR\morphr.exe.bak"
  Delete "$INSTDIR\morphr.ico"
  Delete "$INSTDIR\helper.ps1"
  Delete "$INSTDIR\install-uiaccess.ps1"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"

  DeleteRegValue HKCU "${RUNKEY}" "MORPHR"
  DeleteRegKey HKLM "${UNINSTKEY}"

  ; Nur das von MORPHR registrierte Zertifikat entfernen (kein globaler Zertifikat-Reset).
  ReadRegStr $R0 HKLM "Software\MORPHR" "UIAccessCertThumbprint"
  ${If} $R0 != ""
    ExecWait '"$SYSDIR\certutil.exe" -delstore Root "$R0"' $R1
    ExecWait '"$SYSDIR\certutil.exe" -delstore TrustedPublisher "$R0"' $R1
    DeleteRegValue HKLM "Software\MORPHR" "UIAccessCertThumbprint"
    DeleteRegKey /ifempty HKLM "Software\MORPHR"
  ${EndIf}

  ${If} $R9 == "1"
    RMDir /r "$LOCALAPPDATA\MORPHR"
  ${EndIf}
SectionEnd
