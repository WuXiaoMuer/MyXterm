---
title: Die ersten Nutzer probieren MyXterm aus. Das wünschen sie sich
slug: first-user-feedback-and-plans
publish: 2026-12-02
kind: announcement
summary: Eingebautes RDP als Standard ist behoben; Copy on select, Mac-Symbol, Passwortwechsel und eigene Labels in Arbeit. Dazu RC-Testbefunde und ein Plan.
source: fc05b2b763f2
---

Menschen außerhalb des Projekts nutzen inzwischen die Vorschau-Builds und schreiben uns in [GitHub Discussions](https://github.com/adramelech/MyXterm/discussions). Am 1. und 2. Dezember 2026 kamen sechs Threads. Danke. Hier der Stand am Abend des 2. Dezember.

## Was sich die Tester wünschen

| Wunsch | Status |
|---|---|
| RDP-Sessions auf dem Mac ohne die App von Microsoft öffnen ([#89](https://github.com/adramelech/MyXterm/discussions/89)) | **Behoben** in [#93](https://github.com/adramelech/MyXterm/pull/93) |
| Copy on select wie in PuTTY ([#90](https://github.com/adramelech/MyXterm/discussions/90)) | In Arbeit, im Review ([#95](https://github.com/adramelech/MyXterm/pull/95)) |
| Leeres Dock-Symbol unter dem neuesten macOS ([#88](https://github.com/adramelech/MyXterm/discussions/88)) | In Arbeit, im Review ([#96](https://github.com/adramelech/MyXterm/pull/96)) |
| Ein gespeichertes Passwort ändern oder vergessen lassen ([#87](https://github.com/adramelech/MyXterm/discussions/87)) | In Arbeit |
| Eigene Umgebungslabels neben PROD ([#86](https://github.com/adramelech/MyXterm/discussions/86)) | In Arbeit |
| Ein Git-Plugin ([#66](https://github.com/adramelech/MyXterm/discussions/66)) | Kommt mit dem Plugin-System, später |

„Behoben“ schreiben wir erst, wenn der Pull Request gemergt ist.

**RDP.** Ein Tester öffnete auf dem Mac eine gespeicherte RDP-Session und sollte zuerst Windows App installieren, obwohl MyXterm einen eigenen RDP-Tab hat. Jetzt öffnen sich RDP-Sessions standardmäßig in diesem Tab. **Settings → Remote desktop → RDP client** wechselt zwischen Built-in und System app, und jede Session hat ihre eigene Auswahl **Open in**. Zwei Grenzen bleiben: Eine Session durch einen SSH-Tunnel braucht weiterhin die System-App, und VNC öffnet sich noch im Viewer des Systems. Die Änderung kommt mit dem nächsten Vorschau-Build.

**In Arbeit.** Copy on select wird eine Einstellung, standardmäßig aus, mit optionalem Einfügen per Maustaste; Einfügen in PROD fragt weiterhin vorher nach. Das neue Symbol bringt das Format mit, das neuere macOS-Versionen erwarten. Wir entwickeln unter macOS 26 und haben das leere Symbol selbst nicht gesehen, deshalb bitten wir den Melder, die Korrektur zu bestätigen. **Change password** und **Forget password** kommen in den Session-Editor und ins Fenster Credentials. Eigene Labels (DEV, QA, DR, ein Kundenname) bekommen eine eigene Farbe und optional eine Kennzeichnung „wie Produktion“ mit denselben Rückfragen wie PROD. Bis es Plugins gibt, laufen `git`, `lazygit` und `tig` in jedem Tab.

## Was der Testlauf des Release Candidate gefunden hat

Der erste Release-Candidate-Build wurde unabhängig und von Hand unter macOS, Windows und Linux getestet. Dabei kamen echte Probleme ans Licht, und mit ihnen wird RC1 nicht veröffentlicht:

- Unter macOS konnte das Speichern von Zugangsdaten die App einfrieren.
- **Remember password** funktionierte nicht immer.
- Ein Weg zum Einfügen in eine PROD-Session umging den Einfügeschutz.
- Die portablen Linux-Pakete stürzten beim Start ab.
- Ein RDP-Tab wurde nach einer Größenänderung nicht immer neu gezeichnet.

Nichts davon ist bisher behoben.

## Signierte Mac-Downloads: in Arbeit

MyXterm hat jetzt einen Apple-Developer-Account und ein Developer-ID-Zertifikat. Signierung und Notarisierung in der CI sind im Review ([#98](https://github.com/adramelech/MyXterm/pull/98)). Ab dem nächsten Build, nachdem diese Änderung gemergt ist, werden Mac-Downloads mit Developer ID signiert und von Apple notarisiert, sodass sie sich ohne die Warnung „beschädigt“ oder „nicht verifizierter Entwickler“ öffnen. Den Mac App Store nutzen wir nicht: Seine Sandbox blockiert Shells, ssh-agent, serielle Schnittstellen und `~/.ssh`. Stattdessen planen wir Homebrew.

## Was als Nächstes kommt und wann

All das ist **geplant**. Die Termine sind grob, und Termine können sich verschieben.

| Wann (grob) | Was |
|---|---|
| Dezember 2026 | **RC1**, nach den Korrekturen oben und dem neuen Mac-Symbol. |
| Dezember 2026 oder Januar 2027 | **RC2**, um signierte Update-Hinweise in der App zu testen. Die Signaturschlüssel des Projektinhabers für Updates sind jetzt eingebaut ([#94](https://github.com/adramelech/MyXterm/pull/94)), damit RC1 erfahren kann, dass es RC2 gibt. |
| 1. Quartal 2027 | Der Microsoft Store; Homebrew für macOS. |
| 2027 | Das Plugin-System (und damit Git), eine Oberfläche für den Vault, eingebautes VNC. |

Die [Roadmap](/roadmap) enthält denselben Plan.

## Sagen Sie uns, was fehlt

Haben Sie einen Vorschau-Build ausprobiert? Schreiben Sie uns in [GitHub Discussions](https://github.com/adramelech/MyXterm/discussions), was kaputt ist oder was fehlt. Bitte schwärzen Sie Hostnamen und Adressen in Screenshots.
