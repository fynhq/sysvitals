<p align="center">
  <img src="../logo/sysvitals_logo_1024.png" alt="SysVitals logo" width="160" />
</p>

# SysVitals

SysVitals ist ein schlanker CPU-/Arbeitsspeicher-/Netzwerk-Monitor für die Windows-Taskleiste und die macOS-Menüleiste. Er zeigt Live-Prozentsätze und Übertragungsraten, folgt Systemschrift, DPI und hellem/dunklem Erscheinungsbild und öffnet per Klick einen CPU-/Arbeitsspeicher-Verlaufsgraphen.

Die Statusleiste besteht aus schlankem nativem Code und bleibt klein — etwa 10 MB unter Windows 11, Release-Build mit Standardeinstellungen. Läuft unter Windows 10 2004+ / 11 (x64, arm64) und macOS 14+ (Apple Silicon, Intel).

[English](../README.md) | [中文](README.zh.md) | [Русский](README.ru.md) | [Español](README.es.md) | [日本語](README.ja.md) | [한국어](README.ko.md) | [Français](README.fr.md) | [Português](README.pt.md) | Deutsch | [العربية](README.ar.md)

## Installation

**Windows** — Lade `SysVitals_Windows_<arch>_v<version>_setup.exe` von [Releases](https://github.com/fynhq/sysvitals/releases) herunter und führe sie aus. Das Setup installiert pro Benutzer unter `%LOCALAPPDATA%\Programs\SysVitals` und benötigt keine Administratorrechte. Die portable `..._portable.zip` entpackt sich in einen einzigen Ordner `SysVitals/` mit zwei ausführbaren Dateien; starte `SysVitals.exe` und halte beide Dateien zusammen. Der Build ist nicht signiert: Erscheint SmartScreen, wähle **Weitere Informationen → Trotzdem ausführen**.

**macOS** — Lade die dmg herunter, ziehe `SysVitals.app` nach `/Applications` (oder `~/Applications`) und starte die App, nicht die Binärdateien in `Contents/MacOS`. Der Build ist nur ad-hoc signiert, ohne Notarisierung; falls macOS ihn blockiert, entferne das Quarantäne-Attribut:

```sh
xattr -d -r com.apple.quarantine /Applications/SysVitals.app
```

Verwende den tatsächlichen Pfad bei Installation in `~/Applications`; ergänze `sudo` bei Berechtigungsfehlern. SysVitals läuft in der Menüleiste ohne Dock-Symbol (das Einstellungsfenster kann eines anzeigen, solange es geöffnet ist).

**Upgrade und Deinstallation** — Einstellungen, Verlauf und Protokolle liegen unter `%APPDATA%\SysVitals` (Windows) bzw. `~/Library/Application Support/SysVitals` (macOS) und bleiben bei Upgrades erhalten. Es gibt keine automatische Aktualisierung: Führe das neue Windows-Setup über die bestehende Installation aus (oder ersetze den portablen Ordner) bzw. ersetze die macOS-App und führe den Quarantäne-Befehl erneut aus. Zum Deinstallieren nutze Einstellungen → Apps unter Windows (oder lösche den portablen Ordner) und verschiebe die App unter macOS in den Papierkorb; lösche zusätzlich den Datenordner, um Einstellungen, Verlauf und Protokolle zu entfernen. Deaktiviere unter macOS zuerst „Bei Anmeldung öffnen“.

## Verwendung

- Klicke auf den Indikator, um den CPU-/Arbeitsspeicher-Verlaufsgraphen zu öffnen; erneutes Klicken, Klicken daneben oder Esc schließt ihn. Das Einstellungsfenster und der Graph schließen auch mit Strg+W / Strg+Q unter Windows und Cmd+W / Cmd+Q unter macOS.
- Rechtsklick für Task-Manager (Windows) bzw. Aktivitätsanzeige (macOS), Einstellungen, Neustart und Beenden.
- Einstellungen werden sofort gespeichert. Die Oberflächensprache folgt beim ersten Start dem System (englischer Fallback) und lässt sich in den Einstellungen ändern. Konfigurierbar sind Abtastintervall (1/2/3 s; Standard 2 s), Layout, Präfixe, Indikator-Theme sowie Taskleisten-Anker/-Rand unter Windows; vertikale Taskleisten werden unterstützt.
- Einstellungen und Verlauf folgen dem System-Erscheinungsbild und der Akzentfarbe; das Windows-Indikator-Theme kann automatisch, hell oder dunkel sein.
- „Bei Anmeldung öffnen“ ist standardmäßig aus; unter macOS kann die erste Aktivierung eine Bestätigung in **Systemeinstellungen → Allgemein → Anmeldeobjekte & Erweiterungen** erfordern.
- Verlaufsbereiche sind 5 Minuten, 1 Stunde, 1 Tag und 1 Monat; Daten werden bis zu einen Monat aufbewahrt, Protokolle älter als 7 Tage werden entfernt. Die Kopier-Schaltfläche — oder Strg+C unter Windows / Cmd+C unter macOS — exportiert den sichtbaren Bereich als TSV mit UTF-8-BOM; Netzwerkraten gibt es nur live. Die Verlaufsaufbewahrung ist eine erweiterte `config.toml`-Einstellung (`history.retention_days`), kein Bedienelement im Einstellungsfenster.
- Unter Windows hat jede sichtbare Taskleiste ihren eigenen Indikator; aktiviere „Taskleiste auf allen Anzeigen anzeigen“, um ihn auf sekundären Bildschirmen zu sehen.
- Alle Daten bleiben lokal; es gibt keine Telemetrie, keinen Cloud-Dienst und kein Konto.

## Aus dem Quellcode bauen

Erfordert eine stabile Rust-Toolchain (MSVC unter Windows, Xcode-Kommandozeilentools unter macOS). `cargo build` und `cargo test` decken den plattformübergreifenden Kern ab:

```sh
cargo build
cargo test
cargo run -p sysvitals-core --example monitor
```

Offizielle Pakete werden von der CI gebaut. Um eine Plattform-Crate auf ihrem nativen System zu bauen:

```sh
cargo build -p app-win
cargo build -p app-mac
cargo build -p app-panel
```

## Lizenz

Veröffentlicht unter der MIT-Lizenz. Siehe [LICENSE](../LICENSE).
