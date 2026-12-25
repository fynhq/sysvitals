<p align="center">
  <img src="../logo/sysvitals_logo_1024.png" alt="SysVitals logo" width="160" />
</p>

# SysVitals

SysVitals 是常驻 Windows 任务栏 / macOS 菜单栏的轻量 CPU、内存、网速监控：实时显示占用百分比与上下行速度，字号、DPI 与亮暗跟随系统，点击即可查看 CPU / 内存历史走势图。

状态栏由轻量原生代码绘制，后台常驻约 10 MB（Windows 11，默认设置的 release 构建）。支持 Windows 10 2004+ / 11（x64 / arm64）与 macOS 14+（Apple Silicon / Intel）。

[English](../README.md) | 中文 | [Русский](README.ru.md) | [Español](README.es.md) | [日本語](README.ja.md) | [한국어](README.ko.md) | [Français](README.fr.md) | [Português](README.pt.md) | [Deutsch](README.de.md) | [العربية](README.ar.md)

## 安装

**Windows** — 从 [Releases 页面](https://github.com/fynhq/sysvitals/releases) 下载 `SysVitals_Windows_<arch>_v<version>_setup.exe` 并运行。安装器按当前用户安装到 `%LOCALAPPDATA%\Programs\SysVitals`，无需管理员权限。便携版 `..._portable.zip` 解压后为单一 `SysVitals/` 目录，含两个 exe；运行 `SysVitals.exe`，两个文件请保持在一起。构建未签名；如出现 SmartScreen，选择“更多信息”→“仍要运行”。

**macOS** — 下载 dmg，把 `SysVitals.app` 拖到 `/Applications`（或 `~/Applications`），启动 `.app`，不要直接运行 `Contents/MacOS` 内的二进制。构建只有 ad-hoc 签名、未公证；如被系统拦截，移除隔离标记：

```sh
xattr -d -r com.apple.quarantine /Applications/SysVitals.app
```

装在 `~/Applications` 时请替换路径；权限不足可在命令前加 `sudo`。SysVitals 常驻菜单栏，无 Dock 图标（设置窗打开时可能显示）。

**升级与卸载** — 设置、历史与日志保存在 `%APPDATA%\SysVitals`（Windows）或 `~/Library/Application Support/SysVitals`（macOS），升级后保留。没有自动更新：Windows 运行新的 setup 覆盖安装（便携版替换目录），macOS 替换 app 后需重新执行隔离命令。卸载时，Windows 在“设置 → 应用”中卸载（便携版直接删除目录），macOS 把 app 移到废纸篓；如需清除设置、历史与日志，再删除数据目录。macOS 请先关闭开机自启。

## 使用

- 单击指示器打开 CPU / 内存走势图；再次单击、点击别处或按 Esc 关闭。设置窗和走势图也支持 Windows 的 Ctrl+W / Ctrl+Q 以及 macOS 的 Cmd+W / Cmd+Q 关闭。
- 右键菜单：任务管理器（Windows）/ 活动监视器（macOS）、设置、重启、退出。
- 设置即时保存。界面语言首启动跟随系统（回退英文），可在设置中切换。可配置采样间隔（1/2/3 秒，默认 2 秒）、布局、前缀、指示器主题、Windows 任务栏锚位/边距；支持垂直任务栏。
- 设置与走势图跟随系统亮暗与强调色；Windows 指示器主题可选自动/亮色/暗色。
- 开机自启默认关闭；macOS 首次开启可能需要在“系统设置 → 通用 → 登录项与扩展”中允许。
- 走势图范围：5 分钟、1 小时、1 天、1 个月，历史最多保留一个月，日志超过 7 天自动清理。复制按钮（或 Windows 的 Ctrl+C / macOS 的 Cmd+C）导出当前可视范围为 TSV（UTF-8 BOM）；网速只实时显示。历史保留天数是 `config.toml` 的高级配置（`history.retention_days`），设置窗不提供入口。
- Windows 上每个可见任务栏都有独立指示器；开启“在所有显示器上显示任务栏”后副屏才会出现。
- 所有数据都在本地；无遥测、云服务或账号。

## 从源码构建

要求 stable Rust 工具链（Windows 用 MSVC，macOS 用 Xcode 命令行工具）。`cargo build` 与 `cargo test` 覆盖跨平台 core：

```sh
cargo build
cargo test
cargo run -p sysvitals-core --example monitor
```

官方包由 CI 构建。贡献者可在对应系统编译平台 crate：

```sh
cargo build -p app-win
cargo build -p app-mac
cargo build -p app-panel
```

## 许可

基于 MIT 许可发布，见 [LICENSE](../LICENSE)。
