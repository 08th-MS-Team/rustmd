# rustmd（Rust 版）— Claude 向け作業ガイド

Windows 向けポータブル Markdown エディタ（Rust + Win32 + WebView2、エディタ/プレビューは CodeMirror 6 + markdown-it）。
C++ 版 0.4.0（M7 まで）を移植したもの。仕様の正は `docs/basic-design.md`（移植で変えた点は 3.5 章）。仕様変更を伴う実装をしたら設計書も同じコミットで更新し、決定は 15 章の表に 1 行足す。
`docs/handoff.md` は Rust 版を始めたときの要件メモ（出典。更新しない）。中身は Tauri v2・`src-tauri` 前提で、実装は Tauri ではなく Win32 + WebView2 なので、今のコードとは違う。仕様は設計書を読む。

**現状：C++ 版の M7 までを移植済み。** Linux では `test-core`（Windows ターゲットでの型検査を含む）、`test-web`、`check-preview` が通る。Windows CI で `build.cmd --test` と起動・描画の計測が通った（設計書 14 章）。Linux でも xwin＋lld-link でリンクまで確かめられる（test-core スキル）。実機で確かめた範囲は設計書 14 章にあり、未確認の範囲も 14 章に従う。
`check-preview` は引数なしで全シナリオが通る状態を保つ（Playwright が要る。下の「効率化の指針」）。

## 応答・文書
- ユーザーへの応答、設計書、コミットメッセージ本文は日本語。コード中の識別子・コメントは英語。

## ディレクトリ
| パス | 内容 | Linux で検証可 |
|---|---|---|
| ルート | `justfile`（`just ci` / `just notices` / `just build-win`）、`build.cmd`（Windows のビルド）、`rustmd.ini.sample`（設定の見本。`settings.rs` の既定値と合わせる） | — |
| `crates/core/` | OS 非依存ロジック（INI、エンコード判定、キー解析、パス検証、セッション、設定、テーマ）。テストは `crates/core/tests/` | ○ |
| `src-win/src/` | Win32 / WebView2 依存（main_window, web_host, tab_bar, sidebar, toolbar, dialogs, print_*）。C++ 版の `src/win/*.cpp` と 1 対 1。`main_window.rs` のメソッドは役割ごとに `main_window/*.rs` に分けてある（設計書 5.1） | 型検査のみ |
| `src-win/build.rs` | CMake の役：npm のビルド、`tools/pack-assets.ps1` での圧縮、RCDATA の列挙、rc.exe（Windows のホストでだけ動く） | 一部 |
| `src-win/resources/` | `.rc`（日英）、`resource.h`・`command_ids.h`（Rust の定数とテストで照合）、アイコン、マニフェスト、WebView2 SDK のライセンス | × |
| `web/` | TypeScript（editor, preview, worker, ext, theme）。`npm run build` → `web/dist/`。C++ 版と同じ。`web/tools/` は `notices.mjs`（`npm run notices` が使う）と `coverage-summary.mjs`（CI のカバレッジ要約） | ○ |
| `web/test/` | Web 単体テスト（vitest）。実ブラウザでの確認は `check-preview` スキル | ○ |
| `tests/fixtures/` | 表示確認用のサンプル文書 | ○ |
| `tools/` | `run-logged.sh` / `test-lib.sh`：スキル共通処理。`cache-keys.sh`：CI のキャッシュのキー。`rust-notices.py`：`THIRD-PARTY-NOTICES.txt` の Rust 節。`perf-probe.ps1` / `perf-report.ps1` / `perf-baseline.ps1` / `make-large-doc.ps1`：Windows での計測。`pack-assets.ps1`：exe に埋め込む Web 資産の圧縮（build.rs が呼ぶ）。`make_icon.py`：アプリのアイコン（`src-win/resources/app.ico`）の生成 | ○（ps1 は ×） |
| `themes/` | 同梱テーマ（`*.ini` 色定義 + `*.css`） | — |

## ビルド

### Web 資産（Linux / Windows 共通）
```sh
cd web && npm ci && npm run build      # dist/ を生成（exe に RCDATA として埋め込まれる）
```

### Rust（Linux の開発コンテナ）
```sh
cargo test --workspace                                            # crates/core の単体テストなど
cargo clippy -p rustmd --target x86_64-pc-windows-msvc -- -D warnings   # src-win の型検査（リンクしない）
```
手で組み立てず `test-core` スキルを使う。Windows ターゲットが無ければ `rustup target add x86_64-pc-windows-msvc aarch64-pc-windows-msvc`（ライセンス表記の Rust 節の確認が ARM64 も要る）。

### Windows 本体（Windows + Rust MSVC ツールチェーン + VS / Build Tools、または GitHub Actions `windows-latest`）
```bat
build.cmd                 :: target\x86_64-pc-windows-msvc\release\rustmd.exe（+crt-static、LTO、WebView2LoaderStatic）
build.cmd --test          :: テストも実行（CI と同じ）
build.cmd --arch arm64    :: ARM64 版
```
- WebView2 の静的ローダーとバインディングは `webview2-com-sys` に入っている。`webview2-com-sys` はローダー関数を DLL の import として宣言するので、使うのは `web_host.rs` の `WebView2LoaderStatic` 向けの宣言だけにする（webview2-com のローダー関数を直接呼ばない。追加 DLL を作らないこと）。
- `web/dist/` の全ファイルが RCDATA として列挙される。Web 資産のファイル名は固定（`index.html`, `main.js`, `main.css`, `render.worker.js`, `mermaid.js` と `mermaid/*.js`（ハッシュ付きチャンク）, `katex.js`, `vim.js`, `katex.css`, `fonts/*.woff2`）。
- 依存パッケージを変えたら、CI が `THIRD-PARTY-NOTICES.txt` の差分を検出する（npm 節と Rust 節）。作り直しは `just notices`（Linux では `python3`、Windows では `python` を `justfile` が選ぶ。下の「Windows 実機」）。ELK（EPL/GPL）は `build.mjs` でスタブに、lang-html の JavaScript / CSS 文法は `src/editor/plain-lang.ts` に置き換えている。
- UI に出す文字列は `src-win/resources/rustmd.rc`（日本語）と `rustmd_en.rc`（英語）の STRINGTABLE に同じ ID で置き、`load_string()` で読む（Rust ソースに日本語の UI 文言を直書きしない）。ダイアログも両方に同じレイアウトで置く。ページ側の文言は `web/src/i18n.ts`。
- コマンドを追加するときは 5 か所を揃える：`crates/core/src/command_ids.rs` と `src-win/resources/command_ids.h`（ID。テストが一致を確かめる）、`crates/core/src/keymap.rs`（名前・既定キー・実行先）、`rustmd.rc` と `rustmd_en.rc`（ID と同じ番号の STRINGTABLE にタイトル。同じメニューの中でアクセスキーを重ねない。`menu_test` が確かめる）、`crates/core/src/menu.rs`（メニュー配置）と `main_window.rs`（ネイティブ実行なら `on_command`）。エディタ側で実行するものは `web/src/editor/commands.ts` に同名で実装する。リソース ID を足したら `resource.h` と `src-win/src/resource.rs` の両方に書く（同じくテストで照合）。
- **Linux の開発コンテナでは Windows 本体を実行できない**（リンクまでは `test-core` の xwin 手順で確かめられる）。 `src-win` を変えたら `test-core` の `win-clippy` で型検査し、動作は `ci-windows` スキルで CI に確かめさせる（CI の回数には上限があるので、まとめて 1 回にする）。

### Windows 実機（PowerShell / コマンドプロンプト）
スキル（`.claude/skills/*/run.sh`、`tools/run-logged.sh`）は bash 前提なので、Windows 実機では Git Bash で動かすか、下の `just` と npm のスクリプトを直接実行する。`python3` は Windows では Microsoft Store のスタブで失敗するので、直書きせず `just` を使うか `python`（`justfile` が OS で切り替える）と書く。
```bat
build.cmd                 :: exe をビルド（上のとおり。開発者コマンドプロンプトは不要）
build.cmd --test          :: ビルドしてテストも実行
build.cmd --arch arm64    :: ARM64 版のクロスビルド
just build-win            :: build.cmd --test と同じ
just ci                   :: push 前の一括確認（web・core・ライセンス表記。CI の Linux ジョブと同じ）
just notices              :: 依存を変えたあと THIRD-PARTY-NOTICES.txt を作り直す（npm 節と Rust 節）
```
- `just` が無ければ `winget install Casey.Just`。`just notices` / `just ci` は先に `rustup target add x86_64-pc-windows-msvc aarch64-pc-windows-msvc` を実行する（ライセンス表記の Rust 節と型検査に両方のターゲットが要る）。
- `just` を使わず web だけ確かめるときは `cd web; npm ci; npm run typecheck; npm run lint; npm run format:check; npm run coverage; npm run build`（`just web` と同じ）。`npm ci` は `node_modules` が無いとき・`package-lock.json` を変えたときだけでよい。
- ライセンス表記を手で作り直すなら `cd web; npm run notices` と `python tools/rust-notices.py`（`python3` ではない）。`--check` で差分だけ確かめられる。
- `check-preview` は Playwright が要る。この手順だけでは動かないので、Windows では CI（`preview` ジョブが全シナリオを回す）に任せるか、Playwright を入れた環境で実行する。

## 効率化の指針
1. **テストは用意済みスキルを使う。** 手でコマンドを組み立てない。
   - `test-core`：Rust の fmt・clippy・テストと、`src-win` の Windows ターゲットでの clippy
   - `test-web`：型チェック + lint + vitest
   - `check-preview`：ヘッドレス Chromium で実ページを動かし、表示・同期・描画時間を確認（Linux の開発コンテナ向け。`playwright` を `require` できることが前提で、`web/package.json` には入っていない。入れ方はスキルの説明）
   - `ci-windows`：Windows ビルド/テストを CI で走らせて結果を読む
   各スクリプトは成功時に1行の要約だけを出し、失敗時のみログ末尾を表示する。全ログは `build/logs/` に残るので、必要な部分だけ `grep`/`sed -n` で読む。
   コミット・push 前の一括確認は `just ci`（`justfile`。CI の Linux ジョブと同じ検査）。PR でも Windows のジョブ（x64・ARM64）と `check-preview`（`preview` ジョブ）が走るので、PR のチェックで結果を読む（`ci-windows`）。依存を変えたら（Dependabot の PR も）`just notices`。
2. **変更範囲に応じて最小のテストだけ回す。** `crates/core` / `src-win` → `test-core`、`web/` → `test-web`（描画・スクロール・D&D に触れたら `check-preview` も）、Windows でしか分からないもの → `ci-windows`。コミット前に全体を一度だけ回す。
3. **OS 依存を `crates/core` に持ち込まない。** `windows` クレートが要るものは `src-win` に置き、`crates/core` のトレイト（`LegacyCodec` など）を実装する。
4. **Web 側は `bridge.ts` 以外で `chrome.webview` に触れない。** テストではモックブリッジに差し替える。
5. **依存の再インストールを避ける。** `npm ci` はロックファイルのハッシュが変わった時だけ（スクリプトと build.rs が判定済み）。`target/` は消さない。
6. **大きなファイルを丸ごと読まない。** 設計書は章見出しで `grep -n '^## '` してから該当章だけ読む。生成物（`web/dist/`, `build/`, `target/`, `node_modules/`）は読まない・検索しない（`build/logs/` のログは除く）。
7. **性能目標（設計書 6.4）を壊さない。** 描画パイプライン・Worker・差分適用を触ったら `check-preview` の計測値を前回と比較して報告する。

## テストが前提とする契約（変更時はスキルも合わせて直す）
`check-preview`（`.claude/skills/check-preview/run.cjs`）は以下に依存する。
- DOM：プレビュー領域 `.preview`（タブごとに 1 つ、非アクティブは `hidden`）、CodeMirror の `.cm-content` / `.cm-scroller`、数式エラー `.math-error`、Mermaid は `.mermaid svg`。
- JS→Rust：起動完了で `app.ready`、プレビュー反映毎に `render.done`（`params.renderMs`）、見出し変化で `outline.changed`（`params.items`）。
- Rust→JS：`doc.open`（`tabId, text, baseUrl, cursor, scroll`）、`doc.activate` / `doc.close`（`tabId`）、`doc.saved`（`tabId, rev`）、`config.apply`、`view.setMode`、`editor.command`（`name`）、`editor.insert`、要求 `doc.getText`（応答 `{ tabId, text, rev }`）。
- JS→Rust：`doc.changed`、`status.update`（`line, column, selected, chars`）、`drop.files`。
- 画像の貼り付け：JS→Rust `paste.image`（`tabId, images`：base64 の配列）。Rust が保存して `editor.insert` でリンクを返す。
- 書き出し：Rust→JS 要求 `export.getHtml`（応答 `{ html }` / `fragment` 時 `{ html, text }`。PDF 出力では `printOnly`：画面では中身を描かない）、`doc.baseUrl`。プレビュー内容の CSS は `web/src/theme/preview.css`（書き出し HTML にもそのまま埋め込まれる。アプリ固有のスタイルは `base.css` へ）。
- 表示：`config.apply` の `editor.showWhitespace` と `view.zoom`（`editor`, `preview`、%）、JS→Rust `view.zoomChanged`。`editor.command` の `ZoomIn` / `ZoomOut` / `ZoomReset` はページ側で処理する。プレビューの倍率は CSS 変数 `--preview-zoom`（書き出しに含めない）。
- プレビュー内検索：`#preview` 直下の `.preview-find`（入力 `.preview-find-input`、件数 `.preview-find-count`）。プレビューの中身・書き出しに入れない。強調は `CSS.highlights` の `rustmd-find` / `rustmd-find-current`。
- コマンドパレット：Rust→JS `palette.open`（`items`）、JS→Rust `palette.run`（`id`）。DOM は `body` 直下の `.palette`（入力 `.palette-input`、行 `.palette-item`（`data-name`）、一致なし `.palette-empty`）。
- 目次：Worker は `[TOC]` を空の `nav.md-toc` で出し、ページが Worker の `headings`（`level, text, line` と、`slugify(text)` と違うときだけの `id`。読むのは `headingId`）からリスト（`ul > li > a[href="#id"]`）を作る。`outline.changed` の `items` には `id` を入れない。
- パスの補完と切れたリンク：JS→Rust 要求 `fs.list`（`tabId, dir`。応答 `{ entries: [{ name, dir }] | null }`）、`fs.exists`（`tabId, paths`。応答 `{ exists: (boolean | null)[] }`）。印は CodeMirror の `.cm-missing-link`。
- 集中モード：`config.apply` の `editor.focusMode`。薄くした行は CodeMirror の `.cm-line.cm-focus-dim`。
- コードのコピーボタン：`#preview` 直下の `.code-copy`（プレビューの中身 `.preview` には入れない。書き出しに含めない）。
- JS→Rust `status.update` の `rev`（タブの変更回数）。
- `config.apply` の `preview.maxChars`（`[Preview] MaxChars`、0 で無制限）。超えた文書はプレビューに `.preview-notice` だけを出し、`outline.changed` は送る（Worker 要求の `outlineOnly`）。`check-preview` の `large` は `maxChars: 0` にして描画を測る。
- 性能計測：JS→Rust `perf.load`（`tabId, editableMs, previewMs, maxStallMs`。`doc.open` から測る）。Rust 側はログに `perf: load.<名前> N ms` と書き、`tools/perf-probe.ps1` が読む。アクティブなタブの最初の `render.done` で `perf: active.render`（`perf-probe.ps1 -Tabs` が待つ）。
- セッション：Rust→JS `doc.open` の `scroll`（先頭行）/ `dirty`、`doc.reload`（`tabId, text`）、要求 `session.get`（`withText`、応答 `{ tabs: [{ tabId, cursor, scroll, text? }] }`）。`doc.open` の `activate: false` のタブは、`doc.activate` か `export.getHtml` まで描画しない（`render.done` も来ない）。
- 別の文書の見出しへのリンク：JS→Rust `link.open`（`tabId, href`）、Rust→JS `link.jump`（`tabId, fragment`）。`doc.open` の直後に届き、描画が終わってから見出しへ移る。
- アウトラインとテーマ：Rust→JS `outline.jump`（`tabId, line`）、`config.apply` の `theme`（`dark, colors, css`）。JS→Rust `outline.current`（`index`）。
- 数式・図の未描画の目印は `.md-pending`（Worker が出力し、UI スレッドが描画後に外す）。
- デバッグ用カウンタ `window.__mermaidRenders`（Mermaid 描画回数）。
- サンプル文書は `tests/fixtures/`。大容量文書はスクリプトで生成し、コミットしない。

## コーディング規約（要点）
- Rust：`cargo fmt`（既定の設定）、`cargo clippy -- -D warnings`。Win32 の窓手続き・ダイアログ手続きは `unsafe extern "system" fn`。ウィンドウに結び付けるオブジェクトは Box などで番地を固定し、`GWLP_USERDATA` に置く。
- 窓手続きに再入する呼び出し（MessageBox、ダイアログ、TrackPopupMenu、DestroyWindow、自分への SendMessage）の前には `util::reentrant(self)` を置き、呼び出しの後は文書を id で探し直す（設計書 3.5）。子ウィンドウから親へはコールバックではなくメッセージか戻り値で知らせる。
- ページから来る JSON は型を確かめて読み、panic しない（`main_window/bridge_json.rs` の `int_or` など）。
- `src-win` の `match` でメッセージ定数を使うので、名前が解決できないと全てを受ける束縛になる。`main.rs` で `unreachable_patterns` などを error にしている。
- TypeScript：`strict`、ESLint + Prettier（`npm run format` / `format:check`。CI で検査）。プレビューに入る HTML は必ず DOMPurify を通す。
- コミットは機能単位。テストが通らない状態でコミットしない。
- 依存ライブラリを追加・更新したら `THIRD-PARTY-NOTICES.txt` に反映する（設計書 12.3）。コピーレフト系ライセンス（GPL / LGPL / AGPL / EPL / MPL など）の依存は追加しない。

## Git
- 指示された作業ブランチ以外へ push しない。
- PR はユーザーの指示があるときだけ作る。
