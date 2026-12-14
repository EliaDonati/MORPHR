# MORPHR UIAccess

Der Installer bettet `installer/morphr.manifest` in `morphr.exe` ein. Das Manifest setzt
`uiAccess="true"` und `asInvoker`. NSIS installiert weiterhin unter `C:\Program Files\MORPHR`,
einem von Windows geschuetzten Installationsort.

## Signatur ist zwingend

Windows gewaehrt UIAccess nur, wenn die App eine Signatur besitzt, der Windows auf diesem PC
vertraut. Ein Manifest allein oder ein selbstsigniertes Zertifikat, das nicht zentral als
vertrauenswuerdig bereitgestellt wurde, reicht nicht. UIAccess hebt ausserdem nicht den sicheren
Desktop auf: UAC-Abfragen, Sperrbildschirm und Strg+Alt+Entf bleiben geschuetzt.

Der Release-Build erwartet zwei GitHub Actions Secrets:

- `MORPHR_SIGNING_CERT_BASE64`: Inhalt der PFX-Datei als Base64 (z. B. lokal mit
  `[Convert]::ToBase64String([IO.File]::ReadAllBytes('codesign.pfx'))` erzeugen).
- `MORPHR_SIGNING_CERT_PASSWORD`: Passwort der PFX-Datei.

Das Zertifikat muss ein geeignetes Code-Signing-Zertifikat sein und auf Ziel-PCs als vertrauenswuerdig
anerkannt werden. Ein oeffentlich vertrauenswuerdiges Zertifikat ist fuer eine allgemeine Verteilung
erforderlich. PFX und Passwort niemals ins Repository committen. Bei fehlenden Secrets bricht
der Build absichtlich ab, statt einen Installer ohne funktionierendes UIAccess zu veroeffentlichen.

Der Installer entfernt keine alten UIAccess-Zertifikate mehr. Zertifikatsvertrauen wird nicht
automatisch auf Benutzer-PCs installiert oder veraendert.
