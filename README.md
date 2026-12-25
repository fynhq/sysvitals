<p align="center">
  <img src="logo/sysvitals_logo_1024.png" alt="SysVitals logo" width="160" />
</p>

# SysVitals

SysVitals is a lightweight CPU / memory / network monitor for the Windows taskbar and macOS menu bar. It shows live percentages and transfer rates, follows system font, DPI, and light/dark appearance, and opens a CPU / memory history chart when clicked.

The status bar is thin native code and stays small — about 10 MB on Windows 11, release build with default settings. It runs on Windows 10 2004+ / 11 (x64, arm64) and macOS 14+ (Apple Silicon, Intel).

English | [中文](doc/README.zh.md) | [Русский](doc/README.ru.md) | [Español](doc/README.es.md) | [日本語](doc/README.ja.md) | [한국어](doc/README.ko.md) | [Français](doc/README.fr.md) | [Português](doc/README.pt.md) | [Deutsch](doc/README.de.md) | [العربية](doc/README.ar.md)

## Install

**Windows** — Download `SysVitals_Windows_<arch>_v<version>_setup.exe` from [Releases](https://github.com/fynhq/sysvitals/releases) and run it. Setup installs per-user under `%LOCALAPPDATA%\Programs\SysVitals` and needs no administrator rights. The portable `..._portable.zip` extracts to one `SysVitals/` folder with two executables; run `SysVitals.exe` and keep both together. The build is unsigned: if SmartScreen appears, choose **More info → Run anyway**.

**macOS** — Download the dmg, drag `SysVitals.app` to `/Applications` (or `~/Applications`), and launch the app, not the binaries inside `Contents/MacOS`. The build is ad-hoc signed without notarization; if macOS blocks it, remove the quarantine flag:

```sh
xattr -d -r com.apple.quarantine /Applications/SysVitals.app
```

Use your actual path when installed in `~/Applications`; add `sudo` on permission errors. SysVitals runs in the menu bar with no Dock icon (Settings may show one while open).

**Upgrade and uninstall** — Settings, history, and logs live in `%APPDATA%\SysVitals` on Windows and `~/Library/Application Support/SysVitals` on macOS, and are kept across upgrades. There is no auto-update: run the new Windows setup over the existing install (or replace the portable folder), or replace the macOS app and run the quarantine command again. To uninstall, use Settings → Apps on Windows (or delete the portable folder) and move the app to the Trash on macOS; delete the data folder too to erase settings, history, and logs. On macOS, turn off Launch at login first.

## Usage

- Click the indicator to open the CPU / memory history chart; click again, click away, or press Esc to close. The Settings window and the chart also close with Ctrl+W / Ctrl+Q on Windows and Cmd+W / Cmd+Q on macOS.
- Right-click for Task Manager (Windows) or Activity Monitor (macOS), Settings, Restart, and Quit.
- Settings save immediately. The interface follows the system language on first launch (English fallback) and can be changed in Settings. Configure sampling interval (1/2/3 s; default 2 s), layout, prefixes, indicator theme, and Windows taskbar anchor/margin; vertical taskbars are supported.
- Settings and history follow system appearance and accent color; the Windows indicator theme can be auto, light, or dark.
- Launch at login is off by default; on macOS the first enable may need approval in **System Settings → General → Login Items & Extensions**.
- History ranges are 5 minutes, 1 hour, 1 day, and 1 month; data is retained for up to one month, and logs older than 7 days are removed. The copy button — or Ctrl+C on Windows / Cmd+C on macOS — exports the visible range as TSV with a UTF-8 BOM; network rates are live-only. History retention is an advanced `config.toml` setting (`history.retention_days`), not a settings-window control.
- On Windows, each visible taskbar gets its own indicator; enable "Show my taskbar on all displays" to show it on secondary screens.
- All data stays local; there is no telemetry, cloud service, or account.

## Build from source

Requires a stable Rust toolchain (MSVC on Windows, Xcode command-line tools on macOS). `cargo build` and `cargo test` cover the cross-platform core:

```sh
cargo build
cargo test
cargo run -p sysvitals-core --example monitor
```

Official packages are built by CI. To build a platform crate on its native OS:

```sh
cargo build -p app-win
cargo build -p app-mac
cargo build -p app-panel
```

## License

Released under the MIT License. See [LICENSE](LICENSE).
