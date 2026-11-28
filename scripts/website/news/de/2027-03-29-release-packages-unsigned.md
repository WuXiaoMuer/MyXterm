---
title: Release-Pakete für jedes Betriebssystem und warum sie vorerst unsigniert sind
slug: release-packages-unsigned
publish: 2027-03-29
summary: Der Release-Workflow baut .deb, .rpm, AppImage, .dmg und .msi mit einer gemeinsamen SHA256SUMS. Signiert ist noch nichts. Was das bedeutet und was geplant ist.
source: 10ea9aafcf84
---

Seit dem 28. November 2026 erzeugt der Release-Workflow von MyXterm echte installierbare Pakete, nicht nur Zip-Dateien ([503740a](https://github.com/adramelech/MyXterm/commit/503740a)). Sie sind alle unsigniert, und dieser Beitrag erklärt, warum.

## Was gebaut wird

Aus einem Lauf von `release-build.yml`, mit dem Profil `release` und vollständiger Link-Time-Optimierung:

| Betriebssystem | Dateien |
|---|---|
| Linux x86_64 | `.tar.gz`, `.deb`, `.rpm`, AppImage |
| macOS Apple silicon | `.zip` und `.dmg` (MyXterm.app mit einem Link auf „Programme“) |
| Windows x86_64 | `.zip` und `.msi` (Installation für alle Benutzer mit Eintrag im Startmenü) |

Eine Datei `SHA256SUMS` deckt sie alle ab. Unter Linux gibt es einen Desktop-Eintrag und AppStream-Metadaten, und das Fenster meldet die ID `org.myxterm.MyXterm`, damit Docks es seinem Starter zuordnen ([d2ab4b7](https://github.com/adramelech/MyXterm/commit/d2ab4b7)). Release-Builds zeigen die Version des Tags in `--version`, auf der About-Seite und in der Info.plist unter macOS. Die Paketierungswerkzeuge sind auf exakte Versionen festgelegt, und das AppImage-Werkzeug samt Laufzeit wird vor der Verwendung gegen hinterlegte SHA-256-Summen geprüft.

Der Workflow testet auch, was er auf den CI-Runnern baut. Er prüft die Metadaten von `.deb` und `.rpm`, führt das AppImage mit `--version` aus, hängt das `.dmg` ein und startet die App darin, und er installiert, startet und deinstalliert das MSI. Ein manueller Lauf am 28. November [war erfolgreich](https://github.com/adramelech/MyXterm/actions/runs/46162473662). Eine Korrektur am selben Tag entfernte doppelte Bibliotheksabhängigkeiten, die die Werkzeuge für `.deb` und `.rpm` ohnehin selbst erkennen ([9d1aa43](https://github.com/adramelech/MyXterm/commit/9d1aa43)).

Das Pushen eines `v*`-Tags endet in einem **Entwurf** eines Pre-Release, der privat bleibt, bis er geprüft und von Hand veröffentlicht wird. Ein manueller Lauf veröffentlicht nichts. Wie das alles funktioniert, beschreibt der [Build-Leitfaden](https://github.com/adramelech/MyXterm/blob/f9b76f6e4d3b69458f12ea57a6480626d7d6d765/docs/BUILD_GUIDE.md).

Stand 28. November 2026 gibt es kein `v*`-Tag, also auch kein Release von MyXterm. Die Vorschau-Builds auf GitHub Releases sind CI-Test-Builds und sagen das auch.

## Warum unsigniert

Unter Windows meldet SmartScreen bei einem unsignierten Programm „Der Computer wurde durch Windows geschützt“ und „Unbekannter Herausgeber“. Unter macOS weigert sich Gatekeeper, eine heruntergeladene App zu öffnen, bis Sie sie unter Systemeinstellungen > Datenschutz & Sicherheit zulassen. Nur eine Signatur mit einem Zertifikat, dem das Betriebssystem vertraut, entfernt diese Warnungen, und jeder Weg zu einem solchen Zertifikat braucht die Identität des Maintainers, bei Apple zusätzlich eine kostenpflichtige Mitgliedschaft. Das Signieren ist also ein Schritt, den der Maintainer gehen muss; die CI kann das nicht allein.

Der Plan steht in [SIGNING.md](https://github.com/adramelech/MyXterm/blob/f9b76f6e4d3b69458f12ea57a6480626d7d6d765/docs/release/SIGNING.md):

- **Windows:** SignPath Foundation, die Open-Source-Projekte kostenlos signiert. Der Antrag wurde am 28. November 2026 eingereicht. Ein Paket für den Microsoft Store und winget sind ebenfalls geplant, und ein Generator für winget-Manifeste existiert bereits ([0747db9](https://github.com/adramelech/MyXterm/commit/0747db9)).
- **macOS:** ein Developer-ID-Zertifikat und die Notarisierung durch Apple.
- **Linux:** keine Hürde. Signierte apt- und dnf-Repositorys sowie Flathub sind später möglich.

Die CI-Schritte für das Signieren sind in diesem Dokument beschrieben. Sie werden eingeschaltet, sobald die Zertifikate vorliegen.

Bis dahin kennzeichnet die Download-Seite Vorschau-Builds mit „Unsignierte Vorschau herunterladen“, und jeder Vorschau-Build auf GitHub Releases kommt mit einer Datei `SHA256SUMS`, gegen die Sie den Download prüfen können. „Weitere Informationen > Trotzdem ausführen“ unter Windows oder „Dennoch öffnen“ unter macOS ist für einen Vorschau-Build in Ordnung, den Sie verifiziert haben. Schalten Sie SmartScreen oder Gatekeeper nicht ab, um MyXterm auszuführen, und nutzen Sie keinen Vorschau-Build für Produktiv-Hosts.
