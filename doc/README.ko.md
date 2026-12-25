<p align="center">
  <img src="../logo/sysvitals_logo_1024.png" alt="SysVitals logo" width="160" />
</p>

# SysVitals

SysVitals는 Windows 작업 표시줄과 macOS 메뉴 막대를 위한 가벼운 CPU / 메모리 / 네트워크 모니터입니다. 실시간 사용률과 전송 속도를 표시하고, 시스템 글꼴·DPI·밝은/어두운 테마를 따르며, 클릭하면 CPU / 메모리 기록 차트가 열립니다.

상태 표시줄은 가벼운 네이티브 코드로 그려지며 상주 크기가 작습니다. Windows 11에서 기본 설정의 릴리스 빌드 기준 약 10 MB입니다. Windows 10 2004+ / 11(x64, arm64)과 macOS 14+(Apple Silicon, Intel)에서 동작합니다.

[English](../README.md) | [中文](README.zh.md) | [Русский](README.ru.md) | [Español](README.es.md) | [日本語](README.ja.md) | 한국어 | [Français](README.fr.md) | [Português](README.pt.md) | [Deutsch](README.de.md) | [العربية](README.ar.md)

## 설치

**Windows** — [Releases](https://github.com/fynhq/sysvitals/releases)에서 `SysVitals_Windows_<arch>_v<version>_setup.exe`를 내려받아 실행하세요. 설치 프로그램은 현재 사용자 기준으로 `%LOCALAPPDATA%\Programs\SysVitals`에 설치하며 관리자 권한이 필요 없습니다. 포터블 `..._portable.zip`은 실행 파일 두 개가 든 `SysVitals/` 폴더 하나로 풀립니다. `SysVitals.exe`를 실행하고 두 파일을 같은 폴더에 유지하세요. 빌드는 서명되지 않았습니다. SmartScreen이 나타나면 **추가 정보 → 실행**을 선택하세요.

**macOS** — dmg를 내려받아 `SysVitals.app`을 `/Applications`(또는 `~/Applications`)로 끌어다 놓고, 앱을 실행하세요. `Contents/MacOS` 안의 바이너리를 직접 실행하지 마세요. 빌드는 ad-hoc 서명만 되어 있고 공증되지 않았습니다. macOS가 차단하면 격리 속성을 제거하세요:

```sh
xattr -d -r com.apple.quarantine /Applications/SysVitals.app
```

`~/Applications`에 설치한 경우 실제 경로로 바꾸고, 권한 오류가 나면 `sudo`를 붙이세요. SysVitals는 Dock 아이콘 없이 메뉴 막대에서 실행됩니다(설정 창이 열려 있는 동안에는 표시될 수 있음).

**업그레이드와 제거** — 설정, 기록, 로그는 Windows에서는 `%APPDATA%\SysVitals`, macOS에서는 `~/Library/Application Support/SysVitals`에 저장되며 업그레이드 후에도 유지됩니다. 자동 업데이트는 없습니다. Windows는 기존 설치 위에 새 setup을 실행하거나(포터블은 폴더 교체), macOS는 앱을 교체한 뒤 격리 명령을 다시 실행하세요. 제거는 Windows에서 설정 → 앱(포터블은 폴더 삭제), macOS에서 앱을 휴지통으로 이동합니다. 설정·기록·로그까지 지우려면 데이터 폴더도 삭제하세요. macOS에서는 먼저 로그인 시 열기를 끄세요.

## 사용

- 인디케이터를 클릭하면 CPU / 메모리 기록 차트가 열립니다. 다시 클릭하거나 바깥을 클릭하거나 Esc를 누르면 닫힙니다. 설정 창과 차트는 Windows의 Ctrl+W / Ctrl+Q, macOS의 Cmd+W / Cmd+Q로도 닫을 수 있습니다.
- 오른쪽 클릭 메뉴: 작업 관리자(Windows) / 활성 상태 보기(macOS), 설정, 재시작, 종료.
- 설정은 즉시 저장됩니다. UI 언어는 첫 실행 시 시스템을 따르며(영어로 대체), 설정에서 변경할 수 있습니다. 샘플링 간격(1/2/3초, 기본 2초), 레이아웃, 접두사, 인디케이터 테마, Windows 작업 표시줄 앵커/여백을 설정할 수 있으며 세로 작업 표시줄도 지원합니다.
- 설정과 기록은 시스템 테마와 강조 색을 따릅니다. Windows 인디케이터 테마는 자동·라이트·다크 중 선택할 수 있습니다.
- 로그인 시 열기는 기본적으로 꺼져 있습니다. macOS에서 처음 켤 때 **시스템 설정 → 일반 → 로그인 항목 및 확장 프로그램**에서 승인이 필요할 수 있습니다.
- 기록 범위는 5분, 1시간, 1일, 1개월이며 데이터는 최대 1개월 보관되고 7일이 지난 로그는 삭제됩니다. 복사 버튼(또는 Windows의 Ctrl+C / macOS의 Cmd+C)은 보이는 범위를 UTF-8 BOM이 있는 TSV로 내보냅니다. 네트워크 속도는 실시간 표시만 됩니다. 기록 보관 기간은 고급 `config.toml` 설정(`history.retention_days`)이며 설정 창에는 항목이 없습니다.
- Windows에서는 보이는 작업 표시줄마다 인디케이터가 따로 표시됩니다. 보조 화면에도 표시하려면 "모든 디스플레이에 내 작업 표시줄 표시"를 켜세요.
- 모든 데이터는 로컬에만 저장됩니다. 텔레메트리, 클라우드 서비스, 계정이 없습니다.

## 소스에서 빌드

안정 버전 Rust 툴체인이 필요합니다(Windows는 MSVC, macOS는 Xcode 명령줄 도구). `cargo build`와 `cargo test`는 크로스 플랫폼 core를 다룹니다:

```sh
cargo build
cargo test
cargo run -p sysvitals-core --example monitor
```

공식 패키지는 CI가 빌드합니다. 플랫폼 크레이트를 해당 OS에서 빌드하려면:

```sh
cargo build -p app-win
cargo build -p app-mac
cargo build -p app-panel
```

## 라이선스

MIT 라이선스로 배포됩니다. [LICENSE](../LICENSE)를 참고하세요.
