---
title: RDP und VNC: der System-Client und der neue Modus im Tab
slug: rdp-and-vnc
publish: 2027-03-15
summary: RDP- und VNC-Sessions öffnen im Client Ihres Systems, ohne Passwortübergabe. RDP geht auch in einem MyXterm-Tab: experimentell und standardmäßig aus.
source: b12888da9dde
---

Wer Server verwaltet, verwaltet selten nur Linux. MyXterm speichert RDP- und VNC-Sessions neben SSH-Sessions und kann sie seit dem 27. November 2026 öffnen ([5c7f4b9](https://github.com/adramelech/MyXterm/commit/5c7f4b9)). Standardmäßig öffnen sie im Client Ihres Systems. Seit dem 28. November 2026 kann eine RDP-Session als experimentelle Option auch in einem MyXterm-Tab öffnen. Dieser Beitrag behandelt beides.

## Die Vorgabe: der Client Ihres Systems

RDP und VNC sind Kacheln im Session-Editor: Host, Port, ein RDP-Benutzername, Vollbild und Vertrauen bei der ersten Verbindung für FreeRDP. Sie haben eigene Symbole in der Seitenleiste, auf den Karten der Seite Hosts und in der Palette. Das Öffnen startet den Client der Plattform:

| | RDP | VNC |
|---|---|---|
| macOS | Windows App über eine temporäre `.rdp`-Datei; FreeRDP aus Homebrew, wenn keine App von Microsoft installiert ist | Bildschirmfreigabe (`vnc://`) |
| Windows | `mstsc.exe` | TigerVNC, RealVNC, TightVNC oder UltraVNC |
| Linux | Remmina oder FreeRDP | `vncviewer` oder Remmina |

Ein Banner sagt, welcher Client geöffnet wurde, oder genau, warum keiner öffnen konnte und was zu installieren ist.

**An den Client wird nie ein Passwort geschrieben oder übergeben.** Die `.rdp`-Datei enthält nur Adresse, Benutzername und Bildschirmmodus. Sie liegt in einem privaten Ordner (0700, die Datei 0600) und wird nach dem Start gelöscht. Jeder Start bekommt einen eigenen Ordner, und die Datei ist nach der Session benannt, sodass der Titel des Remote-Fensters den Namen der Session zeigt ([86c81bb](https://github.com/adramelech/MyXterm/commit/86c81bb)). Produktiv-Sessions brauchen ein zweites Öffnen.

Eine optionale Einstellung „via SSH“ startet über eine gespeicherte SSH-Session eine lokale Weiterleitung mit der Tunnel-Engine und richtet den Client auf `127.0.0.1` aus.

Auf dem Entwicklungs-Mac starteten Bildschirmfreigabe und Windows App mit den richtigen Adressen, und die `.rdp`-Datei war 22 Sekunden nach dem Start verschwunden. Stand 28. November 2026 sind die Starts unter Windows und Linux und der vollständige Weg „via SSH“ nur durch Unit-Tests der erzeugten Argumente abgedeckt, nicht auf echten Maschinen geprüft.

## Neu: RDP in einem MyXterm-Tab (experimentell)

Der [Modus im Tab](/news/rdp-in-a-tab) zeigt den Windows-Desktop in einem eigenen Tab, mit demselben Identitätsstreifen und denselben Tastaturregeln wie ein SSH-Bereich. Standardmäßig ist er aus: Schalten Sie ihn unter **Settings → Remote desktop → „Open RDP sessions in a tab“** ein oder pro Session mit **„Open in: MyXterm tab“**. VNC öffnet weiterhin im System-Client.

- Das Protokoll übernimmt [IronRDP](https://github.com/Devolutions/IronRDP) in einem eigenen Hilfsprozess pro Tab, ein fehlerhafter Server kostet also einen Tab.
- MyXterm prüft das Zertifikat des Servers selbst. Bei der ersten Verbindung sehen Sie es mit seinem SHA-256-Fingerprint, bevor irgendetwas gesendet wird; danach ist es festgeschrieben, und ein geändertes Zertifikat führt zum harten Abbruch.
- Das Passwort wird erst gelesen, nachdem das Zertifikat akzeptiert wurde, und nur innerhalb der Authentifizierung auf Netzwerkebene (NLA), die standardmäßig Pflicht ist.
- Getestet in der CI gegen xrdp und von Hand von macOS zu Windows Server 2022 am 28. November 2026; zwei dabei gefundene Tastaturfehler werden behoben. Noch nicht getestet: der Tab auf Windows- und Linux-Desktops.
- Noch nicht da: Zwischenablage, Laufwerks- und Druckerfreigabe, Audio, mehrere Monitore, RD Gateway, automatisches Wiederverbinden und der Tab durch einen SSH-Tunnel (eine getunnelte Session öffnet im System-Client).

Für alles, was der Tab noch nicht kann, bleibt der System-Client einen Klick entfernt.
