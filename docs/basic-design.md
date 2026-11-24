# mdview 基本設計書

- 対象：mdview（Rust 版）
- 出典：[handoff.md](handoff.md)（要件・性能目標・現行版の知見）。本書と食い違う場合は、合意のうえで本書を正とし、差分を「10. 決定の記録」に残す。
- 状態：初版（M0 前）。M0 の結果で更新する箇所には **[M0]** と記す。

---

## 1. 目的と範囲

Windows 10 1809 以降 / 11（x64・ARM64）向けの、インストール不要な Markdown エディタを作る。
エディタとプレビューを同時に表示し、軽く入力に追従することを最優先にする。

| 区分 | 内容 |
|---|---|
| 対象 | 機能要件 R01〜R13（handoff 1.1・1.2）、性能目標（handoff 1.3） |
| 対象外 | Markdown 以外の形式、クラウド同期・共同編集、プラグイン機構、macOS / Linux 向けの配布、スペルチェック、PlantUML |
| 開発時のみ | Linux（WebKitGTK）でのビルドと起動。配布はしないが、テストのために動く状態を保つ |

### 1.1 性能目標

| 指標 | 目標 | 主な手段 |
|---|---|---|
| 起動（ウィンドウ表示） | 200ms 以内 | ウィンドウを先に出し、WebView の背景色をテーマ色にする。重いモジュールは遅延読み込み |
| キー入力 → エディタ反映 | 16ms 以内 | 入力のたびに Rust へ送らない。変換は Worker |
| キー入力 → プレビュー反映（100KB） | 100ms 以内 | 適応デバウンス、ブロック差分、DOM 再利用（5.2） |
| 10MB を開く | 3 秒以内に編集可能 | `MaxChars` 超はプレビューしない。アウトラインは行走査＋仮想スクロール |
| タブ切替 | 50ms 以内 | タブごとの `EditorState` を `setState` で差し替え。プレビューは文書ごとの DOM を保持 |
| メモリ（1 タブ） | 150MB 以下 | `--disable-gpu` 既定、不要機能を止める起動引数、最小化時に `MemoryUsageTargetLevel=LOW` |

---

## 2. 全体構成

```
┌──────────────────────── mdview.exe（1 プロセス + WebView2 の子プロセス群）────────────────────────┐
│  Rust（src-tauri）                         │  Web（web/、1 つの WebView）                          │
│  ・サービス：ファイル、文字コード、INI、     │  ・shell：タブ、サイドバー、ツールバー、ステータス、   │
│    セッション、最近使ったファイル、監視、    │    ダイアログ、メニュー                               │
│    書き出し・印刷、多重起動、ログ、復帰、    │  ・editor：CodeMirror 6（1 つの EditorView）          │
│    ファイル関連付け、doc:// プロトコル       │  ・preview：DOM 差分反映、数式・図の遅延描画          │
│  ・crates/core（OS 非依存のロジック）        │  ・worker：markdown-it による変換とブロック差分       │
│                                            │  ・bridge.ts：Tauri API への唯一の依存点             │
│            ── invoke（Web→Rust）/ emit（Rust→Web）──                                              │
└──────────────────────────────────────────────────────────────────────────────────────────────────┘
```

- Tauri v2。ウィンドウ 1 つ、WebView 1 つ（PDF 用の非表示 WebView は必要時のみ。7.2）。
- **状態の持ち主**：タブ・エディタの内容・UI の状態は Web 側が持つ。Rust はファイルのメタ情報（パス、文字コード、BOM、改行、監視用の更新日時とサイズ）を `docId` ごとに持つ。
- **OS 依存の分離**：Windows 専用の処理は `src-tauri` の `#[cfg(windows)]` に置き、Linux では代替（`std::fs::rename` など）か何もしない実装にする。`crates/core` には OS 依存のコードを入れない。

### 2.1 リポジトリ構成

```
rustmd/
├─ Cargo.toml              workspace（crates/core, src-tauri）
├─ .cargo/config.toml      Windows MSVC ターゲットに +crt-static
├─ crates/core/            mdview-core：OS 非依存のロジック（3 章）。Linux で cargo test
├─ src-tauri/              アプリ本体（Tauri、Windows API）  [M0 で作成]
├─ web/                    TypeScript（5 章）              [M0/M1 で作成]
├─ themes/                 同梱テーマ（*.ini, *.css）
├─ tests/fixtures/         サンプル文書（core のテストとモックのブリッジで共用）
├─ tools/                  計測・生成スクリプト、run-logged.sh
├─ docs/                   basic-design.md（本書）、handoff.md
├─ CLAUDE.md               作業ガイド
└─ .claude/skills/         テスト手順（test-core, test-web, check-preview, e2e-linux, ci-windows）
```

---

## 3. Rust コア（crates/core）

OS に依存しない処理をすべてここに置き、単体テストで確かめる。外部クレートは `encoding_rs`、`serde`、`serde_json` 程度に抑える。

| モジュール | 責務 |
|---|---|
| `ini` | 自前の INI パーサとライタ。コメント・空行・未知のキー・キーの順序を保って書き戻す。BOM 有無を受け付ける。値の型付き取得と、不正値の既定値への置換と警告の収集 |
| `config` | 設定のスキーマ（節・キー・型・既定値・範囲）。`ini` からの読み込み、変更の差分適用、コメント付きの既定 INI の生成 |
| `encoding` | 判定（BOM → UTF-8 妥当性 → CP932）、指定での読み直し（不正は U+FFFD）、書き込み時の欠落文字の検出、改行コードの判定と正規化・復元 |
| `keymap` | キー文字列の解析と正規化（`Ctrl+Shift+S`、`Ctrl++`、`Alt+1` など）、`[Keys]` の適用（`|` 区切り、空で無効、後勝ち）。**コマンド表の正は Web 側**（5.4）だが、INI の検証と既定 INI の出力のために、同じ表を JSON で共有する |
| `docpath` | `doc` スキームの URL 検証（`..`、ドライブ指定、`\`、`:`、制御文字、`%2F` / `%5C` を拒否）と、正規化後の実パスが文書フォルダの配下かの判定（正規化そのものは呼び出し側が渡す） |
| `session` | `session.json` の型と読み書き（タブ、カーソル、先頭行、無題タブの本文、スナップショットの rev） |
| `recent` | 最近使ったファイル（10 件、重複は先頭へ、大文字小文字を区別しないパス比較） |
| `outline` | 行走査による見出し抽出（ATX / Setext、コードブロック・フロントマター内は除外）。木の構築（直前のより浅い見出しを親） |
| `watch` | 外部変更の判定（更新日時とサイズの比較、削除・移動、「いいえ」と答えた版の記憶） |
| `textdiff` | 読み直し時に変わった範囲（先頭一致・末尾一致）を求める。Web 側でも同じ規則で適用する |
| `theme` | テーマ INI の解決（組み込み → `themes\*.ini` → `mdview.ini` の色）と `#RRGGBB` 検証 |

---

## 4. Rust アプリ（src-tauri）

### 4.1 起動の流れ

1. exe のフォルダを求め、`mdview.ini` を読む（無ければ既定値）。ログを開始（`Log=1` のとき）。
2. 多重起動の確認（`tauri-plugin-single-instance`）。`SingleInstance=1` で既存があれば引数を渡して終了。
3. データフォルダを決める：`<exe>\mdview.data\`。書き込めなければ `%LOCALAPPDATA%\mdview\` に退避し、Web 側へ通知する。
4. `RuntimePath` があれば `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER` を設定。WebView2 Runtime が無ければ案内を出して終了。
5. WebView2 の起動引数（4.4）とユーザーデータフォルダを指定し、テーマ色を背景にしてウィンドウを作る。
6. Web 側が `app_init` を呼び、設定・テーマ・言語・起動時に開く文書（セッション → 起動引数の順）を受け取る。

### 4.2 サービス

| サービス | 内容 |
|---|---|
| ファイル | 開く・保存・読み直し。保存は同じフォルダの一時ファイルに書いて `ReplaceFileW`（新規は `MoveFileExW`）。`Backup=1` で `.bak`。Linux では `rename` |
| 監視 | 2 秒ごとと、ウィンドウのアクティブ化時に更新日時とサイズを確認し、`file.changed` / `file.missing` を送る |
| 設定 | `config_set` を受けて INI を書き戻す。`mdview.ini` をタブで保存したら再読込して `config.changed` |
| セッション | 終了時に `session_save`。スナップショットは `snapshot_put` を `mdview.data\snapshots\` に保存 |
| `doc` プロトコル | `doc://<tabId>/<相対パス>` を検証し、文書フォルダの配下のファイルだけを返す（6 章） |
| 書き出し | HTML の書き込み、PDF（非表示 WebView の `PrintToPdf`）、印刷（表示中の WebView から） |
| 終了 | `window.closeRequested` を送り、Web 側の確認後に `app_exit`。3 秒応答がなければ位置なしで保存して終了 |
| 復帰 | `ProcessFailed` で WebView を作り直し、スナップショットから全タブを戻す（1 分に 3 回を超えたら諦める） |
| その他 | 外部リンク・エクスプローラーで表示、ファイル関連付け（明示実行時のみ HKCU）、ログの退避（1MB 超で `.old`） |

### 4.3 Tauri に無い Windows API

`windows` crate と `webview2-com` で、Tauri の `with_webview` から `ICoreWebView2` を取って呼ぶ。
対象：`ReplaceFileW`、`PrintToPdf`、`ProcessFailed`、`MemoryUsageTargetLevel`、`IsVisible`、既定の背景色、DevTools・既定のコンテキストメニュー・ズームの無効化、ダークのタイトルバー（`DwmSetWindowAttribute`）。**[M0]** 呼べることを確かめる。

### 4.4 WebView2 の起動引数

`HardwareAcceleration=0` なら `--disable-gpu`。加えて、バックグラウンド通信・ping、コンポーネントの更新、翻訳、自動入力、SmartScreen の照会、予備レンダラーを止める。
**`additional_browser_args` は Tauri の既定の引数を置き換えるので、既定の分も含めて指定する。** **[M0]** 使う Tauri の版での既定値を確認して記録する。

---

## 5. Web 側（web/）

TypeScript + esbuild（バンドルの差し替えが要るため。3 つの差し替えは 5.6）。フレームワークは使わず、素の DOM で書く（起動時間とバンドルの大きさを優先）。

| ディレクトリ | 内容 |
|---|---|
| `shell/` | タブバー、サイドバー（アウトライン）、ツールバー、ステータスバー、メニュー、ダイアログ（確認、設定、書き出し、ショートカット一覧、バージョン情報） |
| `editor/` | CodeMirror 6 の構成、Markdown の入力補助、検索・置換、vi モードの遅延読み込み、ズーム |
| `preview/` | パッチの DOM への適用、スクロール同期、行マップ、カーソル行のハイライト、タスクリストのクリック |
| `worker/` | markdown-it とプラグイン、highlight.js、ブロック分割とハッシュ、差分パッチの生成 |
| `ext/` | `math`（KaTeX、遅延読み込み）、`diagram`（Mermaid、ES モジュールで図の種類ごとに分割） |
| `theme/`, `i18n/` | 配色の CSS 変数、日英の文言 |
| `commands.ts` | コマンド表（名前・既定キー・表示名の日英・実行関数）。メニュー・ツールバー・ショートカットの唯一の入口 |
| `bridge.ts` | Tauri API への唯一の依存点。テストでは `mockIPC` かモックの実装に差し替える |

### 5.1 タブと文書

- タブごとに `EditorState`（履歴を含む）、`docId`、パス、文字コード・BOM・改行、rev（変更回数）、保存済み rev、プレビューの DOM（ブロックの配列）を持つ。
- 表示は 1 つの `EditorView` に `setState` で差し替える。スクロール位置はタブごとに覚えて戻す。
- 同じパスは既存のタブに切り替える。最後のタブを閉じたら終了する。

### 5.2 描画パイプライン

```
入力 → (適応デバウンス) → Worker: parse → ブロック分割・ハッシュ → パッチ {head, tail, html[]}
     → UI: サニタイズ（DOMPurify）→ 変わったブロックだけ差し替え → 表示範囲±600px の数式・図を描画
```

- **適応デバウンス**：直近の Worker の処理時間が 100ms 未満なら即送信、それ以上なら最大 150ms 間引く。要求は常に 1 件だけで、処理中の変更は終わってから 1 回にまとめる。
- **ブロック差分**：トップレベルのブロックのソースのハッシュで比べ、先頭一致数・末尾一致数・間の HTML を返す。変わらないブロックの DOM と、数式・図・ハイライトの結果は再利用する。
- **段階的な反映**：多数のブロックを入れるときは最初の一塊だけをすぐ出し、残りは約 12ms の枠でサニタイズして最後にまとめて挿入する。
- **数式・図**：Worker は目印（`.md-pending`）とソースだけを出し、UI スレッドが表示範囲の前後 600px だけを描く。目印が 500 個以下ならアイドル時間に残りを描く。
- **行マップ**：各ブロックに `data-line`（開始行・終了行）を付け、スクロール同期、カーソル行のハイライト、ダブルクリックでのソース行への移動、タスクリストの切替に使う。
- **MaxChars**：上限を超えた文書はプレビューに案内だけを出し、Worker に送らない。アウトラインは行走査で作り続ける。

### 5.3 アウトライン

行走査で見出しを抽出し（Worker か UI のアイドル時間。1 万件を想定）、仮想スクロールで表示する。
折り畳みは見出しテキストの経路をキーに保持し、絞り込み（大文字小文字を区別しない部分一致、親も表示）とレベル制限を持つ。
カーソル位置の見出しを自動で選び、隠れていれば表示されている最も近い祖先を選ぶ。クリックではエディタとプレビューの両方を動かす。

### 5.4 コマンドとキー割当

- すべての操作をコマンド名（`FileSave`、`Bold`、`ViewSplit` など）で `commands.ts` に登録する。既定キーと日英の表示名も同じ表に置く。
- **キー割当の正は Web 側の keymap だけ**。メニューを Tauri のネイティブメニューで作る場合も、アクセラレーターは表示だけにして処理しない。
  - **決定**：メニューバーは Web 側で作る（二重処理を構造的に避けられ、ヘッドレスで確認でき、テーマとも揃う）。
- `[Keys]` の上書きを適用する。コマンド表は JSON に書き出して `crates/core` のテストでも検証する（既定キーの重複、解析できないキーの検出）。

### 5.5 ドラッグ＆ドロップ

Tauri のドラッグ＆ドロップのイベントでパスと位置を受け取り、エディタ上なら画像・ファイルへのリンクを挿入、それ以外はタブで開く。Shift を押していたら常にタブで開く。
無題の文書への画像は `file:///` の絶対パスで挿入する。テキストのドロップが CodeMirror に届くかは **[M0]**。

### 5.6 バンドルの差し替え（esbuild プラグイン、vitest でも同じ設定）

1. Mermaid の ELK レイアウト（EPL-2.0 / GPL）を空の実装に差し替える。
2. `@codemirror/lang-markdown` が読む `lang-html` の JavaScript / CSS 文法を空の言語に差し替える。
3. `@replit/codemirror-vim` の CodeMirror の import を本体と同じモジュールに解決させる。

---

## 6. Rust ⇔ Web の境界

| 方向 | 名前 | 引数 → 戻り値 |
|---|---|---|
| Web→Rust | `app_init` | → 設定、テーマ、言語、開く文書の一覧、データフォルダの退避の有無 |
| Web→Rust | `doc_open` | `path?`（省略時はダイアログ）→ `docId`、本文、文字コード、BOM、改行、`baseUrl` |
| Web→Rust | `doc_save` | `docId`、本文、`saveAs?` → 結果、新しいパス、欠落文字の有無 |
| Web→Rust | `doc_reload` | `docId`、`encoding?` → 本文 |
| Web→Rust | `doc_close` | `docId` |
| Web→Rust | `config_set` | 変更した設定のキーと値 |
| Web→Rust | `session_save` / `snapshot_put` | タブの位置と無題の本文 / 変更のあったタブの本文と rev |
| Web→Rust | `export_html` / `export_pdf` / `print` | 書き出し用 HTML と用紙設定 |
| Web→Rust | `open_external` / `reveal_in_explorer` / `app_exit` | |
| Rust→Web | `files.open` | パスの一覧、位置、Shift の状態 |
| Rust→Web | `file.changed` / `file.missing` | `docId` |
| Rust→Web | `config.changed` | 新しい設定とテーマ |
| Rust→Web | `window.closeRequested` | |

- 大きなテキストは開く・保存・スナップショットのときだけ送る。
- 引数と戻り値の型は Rust（serde）を正とし、TypeScript の型は手で揃え、フィクスチャを使った往復テストでずれを検出する。

## 7. 出力

### 7.1 HTML 書き出し・HTML としてコピー
プレビュー用 CSS と配色をインラインにした単一 HTML。未描画の数式・図も描いて埋め込む。画像・フォントは Base64 で埋め込むか参照のままかを選べる。
「HTML としてコピー」は選択範囲に掛かるブロック（選択がなければ全体）を Clipboard API で `text/html` と `text/plain` に入れる。

### 7.2 PDF・印刷
- PDF：非表示の WebView に書き出し用 HTML を読み込み、`document.fonts.ready` を待って `PrintToPdf`（用紙、向き、余白、ヘッダ・フッタ）。
- 印刷・印刷プレビュー：表示中のウィンドウから出す（非表示の WebView からは確実に出せない）。
- 改ページ：見出しの直後、表・図・コードの途中で改ページしない。`<!-- pagebreak -->` で強制改ページ。配色は `Light` か `Current`。
- 印刷ダイアログ後にブラウザープロセスが残る問題（handoff 3.2）が Rust 版でも起きるか確かめ、起きるなら終了時に最大 3 秒待って終了させる（他の mdview が動いていれば何もしない）。

## 8. セキュリティ

- プレビューに入れる HTML はすべて DOMPurify を通す。Mermaid の SVG も通す（`htmlLabels: false`）。
- アプリのページ以外への遷移は拒否。外部リンクは既定のブラウザで、`.md` へのリンクはタブで開く。
- `doc` プロトコルは URL の検証と、正規化した実パスの配下判定の両方を行う。無題の文書では読み込まない。
- CSP を設定する。リリースビルドでは DevTools、既定の右クリックメニュー、WebView2 のズームを無効にする。
- 既定では外部と通信しない（リモート画像は設定で許可）。
- コピーレフト系のライセンスの依存は入れない。

## 9. ポータブル配置・設定

handoff 2.3・4 章のとおり。要点：

- 設定は `<exe>\mdview.ini`（UTF-8）。無ければ既定値で起動し、終了時にコメント付きで書き出す。不正値は既定値に戻してステータスバーで警告する。
- データは `<exe>\mdview.data\`（WebView2、`session.json`、スナップショット、ログ）。書き込めなければ `%LOCALAPPDATA%\mdview\`。
- テーマの適用順：組み込み → `themes\*.ini` → `mdview.ini` の色 → `CustomCss`。`System` は OS のアプリモードに追従する。
- CRT は静的リンク。WebView2 Loader の DLL を置かずに済むかは **[M0]**。

## 10. テスト

| 段 | 方法 | スキル |
|---|---|---|
| コア | `cargo test -p mdview-core`（fmt・clippy を含む） | `test-core` |
| Web 単体 | 型チェック、ESLint、Prettier、vitest（変換、ブロック差分、行マップ、キー解析） | `test-web` |
| ページ | Playwright（ヘッドレス Chromium）＋モックのブリッジ | `check-preview` |
| アプリ全体（Linux） | Xvfb ＋ `tauri-driver` ＋ `WebKitWebDriver` | `e2e-linux` |
| 本体（Windows） | GitHub Actions `windows-latest`：x64 / ARM64 のビルド、E2E（Edge Driver）、PDF、起動・メモリの計測 | `ci-windows` |
| 手動 | IME、高 DPI、マルチモニタ、ダークモード、印刷（handoff 10 章） | — |

- 上の段で確かめられるものは上の段で確かめる。Linux の結果は WebView2 の性能・印刷・IME・Windows API を確かめたことにならない。
- E2E のシナリオは Linux と Windows で共通にする。
- ページ側の計測（`editableMs`、`previewMs`、`maxStallMs`）をログに書く。CI では main と比べて Private Bytes が 10% を超えて増えたら警告する。

## 11. マイルストーン

| M | 内容 | 終わりの条件 |
|---|---|---|
| M0 確認 | 下の確認項目 | 結果を「12. M0 の結果」に記録し、方針を確定する |
| M1 骨格 | エディタ＋プレビュー（単一文書）、Worker、ブロック差分、開く／保存、INI | 100KB で入力からプレビューまで 100ms 以内 |
| M2 基本 | タブ、ツールバー、ステータスバー、キー割当、D&D、スクロール同期、表示モード、多重起動 | |
| M3 表現 | KaTeX、Mermaid、ハイライト、サイドバー、テーマ | 見出し 1 万件でもタブ切替 50ms 以内 |
| M4 出力 | HTML / PDF、印刷、印刷プレビュー、HTML としてコピー、書き出しダイアログ | |
| M5 仕上げ | セッション、外部変更、設定ダイアログ、最近使ったファイル、自動保存、復帰、関連付け、ズーム、vi、日英、ログ、配布 | 性能目標を CI と実機で確認 |

### 11.1 M0 の確認項目

- [ ] Tauri v2 の最小アプリが exe 単体で動く（追加 DLL なし、`+crt-static`、WebView2 Loader）
- [ ] ユーザーデータフォルダの指定、起動引数の受け取り、Fixed Version Runtime
- [ ] `additional_browser_args` の既定値の確認と、指定したときの挙動
- [ ] 起動時間とメモリ（Windows CI）
- [ ] ファイルのドロップ（パス・位置・Shift）と、テキストのドロップが CodeMirror に届くか
- [ ] `with_webview` から `PrintToPdf`・`ProcessFailed` などを呼べるか
- [ ] Linux の開発コンテナで Xvfb ＋ `tauri-driver` による E2E が動くか（パッケージの入れ方をスキルに）

## 12. M0 の結果

（未実施）

## 13. 決定の記録

| 日付 | 決定 | 理由 |
|---|---|---|
| 2026-11-24 | メニューバーは Web 側で作る | キー割当の正を 1 か所にし、ネイティブのアクセラレーターとの二重処理を避ける。ヘッドレスで確認できる |
| 2026-11-24 | Web ビルドは esbuild、UI フレームワークは使わない | バンドルの差し替えが要り、起動時間とバンドルの大きさを優先する |
| 2026-11-24 | `src-tauri` は M0 で workspace に加える | 初期化の時点では Tauri の依存を入れず、core のテストだけを即座に回せる状態にする |
