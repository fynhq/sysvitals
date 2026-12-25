<p align="center">
  <img src="../logo/sysvitals_logo_1024.png" alt="SysVitals logo" width="160" />
</p>

# SysVitals

SysVitals は Windows タスクバー / macOS メニューバー向けの軽量な CPU・メモリ・ネットワークモニターです。使用率と通信速度をリアルタイム表示し、システムのフォント・DPI・ライト/ダーク表示に追従します。クリックすると CPU / メモリの履歴グラフが開きます。

ステータスバーは軽量なネイティブコードで描画され、常駐サイズは小さく抑えられています（Windows 11、既定設定のリリースビルドで約 10 MB）。Windows 10 2004+ / 11（x64、arm64）と macOS 14+（Apple Silicon、Intel）で動作します。

[English](../README.md) | [中文](README.zh.md) | [Русский](README.ru.md) | [Español](README.es.md) | 日本語 | [한국어](README.ko.md) | [Français](README.fr.md) | [Português](README.pt.md) | [Deutsch](README.de.md) | [العربية](README.ar.md)

## インストール

**Windows** — [Releases](https://github.com/fynhq/sysvitals/releases) から `SysVitals_Windows_<arch>_v<version>_setup.exe` をダウンロードして実行します。インストーラーは現在のユーザー向けに `%LOCALAPPDATA%\Programs\SysVitals` へインストールし、管理者権限は不要です。ポータブル版 `..._portable.zip` は 2 つの exe を含む `SysVitals/` フォルダー 1 つに展開されます。`SysVitals.exe` を実行し、2 つのファイルは同じ場所に置いたままにしてください。ビルドは署名されていません。SmartScreen が表示された場合は、**詳細情報 → 実行** を選択してください。

**macOS** — dmg をダウンロードし、`SysVitals.app` を `/Applications`（または `~/Applications`）へドラッグして、`.app` を起動します（`Contents/MacOS` 内のバイナリは直接実行しないでください）。ビルドは ad-hoc 署名のみで、公証はありません。macOS にブロックされた場合は検疫属性を削除します:

```sh
xattr -d -r com.apple.quarantine /Applications/SysVitals.app
```

`~/Applications` にインストールした場合は実際のパスに置き換えてください。権限エラーが出る場合は `sudo` を付けて実行します。SysVitals はメニューバーに常駐し、Dock アイコンは表示されません（設定ウィンドウを開いている間は表示されることがあります）。

**アップグレードとアンインストール** — 設定・履歴・ログは Windows では `%APPDATA%\SysVitals`、macOS では `~/Library/Application Support/SysVitals` に保存され、アップグレード後も保持されます。自動更新はありません。Windows は新しい setup を既存のインストールに上書き実行する（ポータブル版はフォルダーを置き換える）か、macOS は app を置き換えて検疫コマンドを再実行してください。アンインストールは、Windows は「設定 → アプリ」（ポータブル版はフォルダー削除）、macOS は app をゴミ箱へ移動します。設定・履歴・ログも消す場合はデータフォルダーも削除してください。macOS では先に「ログイン時に開く」をオフにしてください。

## 使い方

- インジケーターをクリックすると CPU / メモリの履歴グラフが開きます。もう一度クリックする、別の場所をクリックする、または Esc を押すと閉じます。設定ウィンドウとグラフは Windows の Ctrl+W / Ctrl+Q、macOS の Cmd+W / Cmd+Q でも閉じられます。
- 右クリックでタスク マネージャー（Windows）/ アクティビティモニタ（macOS）、設定、再起動、終了にアクセスできます。
- 設定は即時に保存されます。UI 言語は初回起動時にシステムに従い（英語にフォールバック）、設定で変更できます。サンプリング間隔（1/2/3 秒、既定 2 秒）、レイアウト、プレフィックス、インジケーターのテーマ、Windows タスクバーのアンカー/余白を設定できます。縦向きタスクバーにも対応します。
- 設定と履歴はシステムの外観とアクセントカラーに追従します。Windows のインジケーターテーマは自動・ライト・ダークから選択できます。
- 「ログイン時に開く」は既定でオフです。macOS では初回有効化時に **システム設定 → 一般 → ログイン項目と拡張機能** での承認が必要になる場合があります。
- 履歴の範囲は 5 分、1 時間、1 日、1 か月です。データは最大 1 か月保持され、7 日を超えたログは削除されます。コピーボタン（Windows は Ctrl+C / macOS は Cmd+C）で表示中の範囲を UTF-8 BOM 付き TSV としてエクスポートできます。ネットワーク速度はリアルタイム表示のみです。履歴の保持期間は `config.toml` の詳細設定（`history.retention_days`）で、設定ウィンドウには項目がありません。
- Windows では表示中の各タスクバーに個別のインジケーターが付きます。セカンダリ画面にも表示するには「すべてのディスプレイでタスクバーを表示する」を有効にしてください。
- データはすべてローカルに保存されます。テレメトリ、クラウドサービス、アカウントはありません。

## ソースからのビルド

安定版 Rust ツールチェーンが必要です（Windows は MSVC、macOS は Xcode コマンドラインツール）。`cargo build` と `cargo test` はクロスプラットフォームの core を対象とします:

```sh
cargo build
cargo test
cargo run -p sysvitals-core --example monitor
```

公式パッケージは CI がビルドします。プラットフォーム crate をネイティブ OS でビルドするには:

```sh
cargo build -p app-win
cargo build -p app-mac
cargo build -p app-panel
```

## ライセンス

MIT ライセンスで公開されています。[LICENSE](../LICENSE) を参照してください。
