# rustmd

Windows 向けの軽量な 2 画面 Markdown エディタです。Rust と WebView2 で動作し、インストール不要で使えます。

C++ で書いた前の版（0.4.0）を Rust に移植したものです（設計書 3.5 章に変更点）。

> **状態**：移植を終え、[リリース](https://github.com/08th-MS-Team/rustmd/releases)で公開しています。Linux ではコアの単体テスト、Web 側のテストとブラウザでの表示確認、Windows 向けの型検査とクロスリンクが通り、Windows CI でビルド・テスト・起動（WebView2 での文書の描画まで）を確かめています。主な機能は実機でも確かめています。確かめきれていない範囲（日本語 IME・高 DPI・印刷など）は[設計書](docs/basic-design.md) 14 章を参照してください。

![rustmd の画面。左にエディタ、右に数式・図・表を描画したプレビュー、左端に見出しの一覧](docs/images/screenshot-light.png)

**[rustmd.exe をダウンロード（Windows 10/11 x64）](https://github.com/08th-MS-Team/rustmd/releases/latest/download/rustmd.exe)** / [ARM64 版](https://github.com/08th-MS-Team/rustmd/releases/latest/download/rustmd-arm64.exe) — インストール不要、exe 1 つで動きます。

> 初めて起動すると「Windows によって PC が保護されました」と表示されることがあります。exe にコード署名をしていないためです。「詳細情報」→「実行」で起動できます（[使い方](#使い方)の 2）。

## 特長

- **2 画面表示** — エディタとプレビューを左右または上下に並べ、スクロールを双方向に同期
- **軽量・高追従** — 入力は止めずに裏で変換し、変更のあった部分だけプレビューを書き換え。大きな文書では数式・図を表示範囲の近くだけ描く。既定では GPU を使わずにメモリを抑える（スクロールが重く感じる環境では「ツール > 設定」の「GPU で描画する」をオンに）
- **インストール不要** — exe 1 つで動作。設定は exe と同じフォルダの `rustmd.ini` に保存し、レジストリは使いません
- **カスタマイズ** — 配色、フォント、ショートカットキーを INI で変更可能
- **タブ** — 複数文書をタブで切り替え、前回開いていた文書を復元
- **ツールバー / ステータスバー / サイドバー** — サイドバーに見出しの一覧を表示し、クリックで移動
- **ドラッグ＆ドロップ** — ファイルを落として開く、画像を落としてリンクを挿入
- **画像の貼り付け** — スクリーンショットなどを Ctrl+V で貼ると、文書の隣の `images` フォルダに保存してリンクを挿入
- **URL の貼り付け** — 文字を選んで URL を貼ると、その文字がリンク `[文字](URL)` になる
- **数式と図** — KaTeX による数式、Mermaid による図
- **表の編集** — 表の中で Tab / Shift+Tab を押すとセルを移り、列の幅をそろえる（全角文字も考慮）
- **挿入メニュー** — 表・数式ブロック・Mermaid 図・コードブロック・今日の日付などをメニューから入れる
- **全画面表示** — F11 でタイトルバーと枠を消して画面いっぱいに表示
- **集中モード** — F8 で今の段落以外を薄くし、入力中の行を画面の中央に保つ
- **コマンドパレット** — Ctrl+Shift+P で全コマンドを名前で探して実行（日本語のタイトルでも英語のコマンド名でも探せる）
- **タスクリスト** — プレビューのチェックボックスをクリックすると、文書の `[ ]` と `[x]` が切り替わる
- **補完** — コードブロックの言語名、数式の TeX コマンド、文書内の見出しへのリンク
- **vi モード** — 「表示 > vi モード」で vi のキー操作（使うときだけ読み込むので、普段は軽いまま）
- **日本語 / English** — メニューや画面の言語を「ツール > 設定」で切り替え（既定は日本語）
- **出力** — 印刷プレビュー、印刷、HTML エクスポート、PDF エクスポート
- **安心して使える** — 自動保存と .bak、外部での変更の検知、表示部分が落ちても編集内容を復元

## 動作環境

| 項目 | 内容 |
|---|---|
| OS | Windows 10 (1809 以降) / Windows 11、x64 / ARM64 |
| 必要なもの | Microsoft Edge WebView2 Runtime（Windows 11 には標準で入っています） |

## 使い方

1. **[rustmd.exe をダウンロード](https://github.com/08th-MS-Team/rustmd/releases/latest/download/rustmd.exe)**（最新リリースの exe を直接取得します。過去の版やチェックサムは [Releases](https://github.com/08th-MS-Team/rustmd/releases)）し、任意のフォルダに置きます。
2. `rustmd.exe` を起動します。Markdown ファイルを exe やウィンドウにドロップして開くこともできます。
   - 初回は Windows Defender SmartScreen が「Windows によって PC が保護されました」と表示することがあります。exe にコード署名をしていないためで、「詳細情報」を押すと出る「実行」で起動できます。気になる場合は、[Releases](https://github.com/08th-MS-Team/rustmd/releases) の `rustmd.exe.sha256`（ARM64 版は `rustmd-arm64.exe.sha256`）とファイルのハッシュ（PowerShell の `Get-FileHash rustmd.exe`、ARM64 版は `Get-FileHash rustmd-arm64.exe`）が一致することを確かめてください。
   - ブラウザがダウンロードを「一般的にダウンロードされていない」と止めた場合も、同じ理由です。ダウンロード一覧から「保存」を選んでください。
3. 主な設定は「ツール > 設定」（Ctrl+,）で変えられます。キー割り当てや配色の個別指定など、それ以外の項目は同じフォルダの `rustmd.ini` を編集します（`rustmd.ini.sample` を参考にしてください）。
4. 終了時に開いていたタブは次回の起動時に復元されます。強制終了や電源断のときも、保存していない内容（数秒前までのもの）を次の起動時に復元できます。作業データ（WebView2 のデータ、`session.json`）は exe と同じフォルダの `rustmd.data` に置かれます（書き込めない場合は `%LOCALAPPDATA%\rustmd`）。

「ツール > ファイルの関連付け」で、エクスプローラーの「プログラムから開く」に rustmd を登録できます（レジストリは HKCU のみ、明示的に実行したときだけ書き込みます）。

`rustmd.exe` は 1 ファイルで動作します（インストール不要）。リリースには、`rustmd.exe`・`rustmd-arm64.exe`・それぞれの `.sha256` に加えて、ライセンス文（`THIRD-PARTY-NOTICES.txt`、`WebView2-LICENSE.txt`）を別のファイルとして添付しています。リリースのほか、GitHub Actions の ci ワークフローの成果物（`rustmd-<版>-win-x64` / `rustmd-<版>-win-arm64`）からも入手できます。x64 の成果物には `THIRD-PARTY-NOTICES.txt` と `WebView2-LICENSE.txt` が入り、ARM64 の成果物は exe だけです。

## ビルド

詳細は [CLAUDE.md](CLAUDE.md) と設計書 12 章を参照してください。

必要なもの：Windows、[Rust](https://rustup.rs/)（MSVC ツールチェーン）、Visual Studio 2022 以降または Build Tools（「C++ によるデスクトップ開発」：MSVC のリンカと Windows SDK の rc.exe を使います。ARM64 版も作るなら「ARM64 用 C++ ビルド ツール」）、Node.js 22

通常のコマンドプロンプトで、リポジトリのルートから `build.cmd` を実行します。Web 資産（`npm ci` / `npm run build` は必要なときだけ）と exe をビルドします。

```bat
build.cmd
```

`target\x86_64-pc-windows-msvc\release\rustmd.exe` が生成されます。

| コマンド | 内容 |
|---|---|
| `build.cmd --test` | ビルドしてから単体テストも実行する（CI と同じ） |
| `build.cmd --arch arm64` | x64 の PC で ARM64 版をクロスビルドする（`target\aarch64-pc-windows-msvc\release\rustmd.exe`。テストは ARM64 の実機が必要なため実行しない） |

cargo を直接使う場合：

```bat
cargo build --release --target x86_64-pc-windows-msvc -p rustmd
```

OS に依存しない部分（`crates/core`）と Web 側（`web/`）は Linux でもビルド・テストできます。Windows 本体（`src-win`）も Linux から `cargo clippy -p rustmd --target x86_64-pc-windows-msvc` で型検査できます。

## リポジトリ構成

| パス | 内容 |
|---|---|
| `docs/basic-design.md` | 概要設計書（仕様の正） |
| `build.cmd` | Windows のビルド（`--test`、`--arch arm64`） |
| `justfile` | `just ci`（push 前の一括確認）、`just notices`（ライセンス表記の作り直し）、`just build-win` |
| `rustmd.ini.sample` | 設定ファイルの見本（全項目とコメント） |
| `crates/core/` | OS 非依存の Rust ロジックと単体テスト |
| `src-win/` | Win32 / WebView2 依存の Rust コード、リソース（.rc）、`build.rs` |
| `web/` | エディタ・プレビューの TypeScript コード |
| `tests/fixtures/` | 表示確認用のサンプル文書 |
| `themes/` | テーマの例（`Sepia.ini` / `Sepia.css`）。`rustmd.ini` の `[Theme] Name=Sepia` で使えます |
| `tools/` | 開発用スクリプト（ライセンス表記の生成、性能の計測、アイコンの生成など） |
| `.claude/skills/` | テスト手順をまとめたスキル |
| `.github/workflows/` | CI（Web、コア、Windows ビルド）とリリース |

## ドキュメント

- [概要設計書](docs/basic-design.md)
- [開発ガイド（Claude 向け作業指針・ビルド方法）](CLAUDE.md)

## ライセンス

[MIT License](LICENSE)

本ソフトウェアは CodeMirror、markdown-it、KaTeX、Mermaid、DOMPurify、highlight.js、windows / webview2-com クレートなどの第三者ライブラリを利用しています。各ライブラリのライセンス表示は `THIRD-PARTY-NOTICES.txt` に記載しています。リリースに別のファイルとして添付し、exe にも埋め込んでいるので、「ヘルプ > バージョン情報」から開けます（起動後に `rustmd.data` フォルダへ書き出します）。
