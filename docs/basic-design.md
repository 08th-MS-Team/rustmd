# rustmd 概要設計書

| 項目 | 内容 |
|---|---|
| 文書 | 概要設計書（基本設計） |
| 版 | 1.0（Rust 版。C++ 版 mdview 0.4.0（M7）の移植） |
| 作成日 | 2026-11-16 |
| 対象 | rustmd — Windows 向けポータブル Markdown エディタ |

---

## 1. 目的と範囲

### 1.1 目的
軽量で入力への追従性が高い、2 画面（エディタ＋プレビュー）構成の Markdown エディタを、
Rust と WebView2 を用いてインストール不要の Windows アプリとして提供する。
C++ 版（mdview 0.4.0、M7 まで実装済み）の構成と機能をそのまま移し、言語の違いで必要になった変更だけを加えた（3.5）。

### 1.2 要求一覧

| ID | 要求 | 本書での対応章 |
|---|---|---|
| R01 | 2 画面（エディタ／プレビュー）同時表示 | 4.2, 6.3 |
| R02 | 軽量・高追従性 | 3, 6.4, 9 |
| R03 | Rust + WebView2、Windows ネイティブアプリ（C++ 版から移植） | 3, 4 |
| R04 | インストール不要（ポータブル） | 3.3, 10 |
| R05 | 設定は exe と同一ディレクトリの INI | 7 |
| R06 | 配色・フォント等の設定 | 7.3 |
| R07 | ショートカットキー（変更可能） | 8 |
| R08 | タブ（複数文書） | 6.2 |
| R09 | ツールバー・ステータスバー | 4.2, 5 |
| R10 | ドラッグ＆ドロップ | 6.6 |
| R11 | 見出しブックマーク（アウトライン）をサイドバー表示 | 6.5 |
| R12 | 数式・図の表示 | 6.7 |
| R13 | 印刷、HTML / PDF エクスポート | 6.8 |

### 1.3 対象外（初版）
- Markdown 以外の形式（reStructuredText 等）の編集
- クラウド同期、共同編集
- プラグイン機構（将来拡張として考慮のみ）
- macOS / Linux 対応

---

## 2. 動作環境

| 項目 | 内容 |
|---|---|
| OS | Windows 10 (1809 以降) / Windows 11、x64 / ARM64（`rustmd-arm64.exe`） |
| ランタイム | Microsoft Edge WebView2 Runtime（Evergreen）。Windows 11 は標準搭載 |
| 追加ランタイム | 不要（CRT は静的リンク） |
| 配置 | 任意フォルダ（USB メモリ可）。レジストリ書き込みなし |

> WebView2 Runtime が無い環境向けに、**Fixed Version Runtime** を exe 同梱フォルダに置いて使う方式も設定で選択可能とする（7.3 `[WebView] RuntimePath`）。

---

## 3. アーキテクチャ方針

### 3.1 基本方針
1. **ネイティブ外枠 ＋ 単一 WebView2**
   ウィンドウ枠・メニュー・ツールバー・タブ・ステータスバー・サイドバーは Win32 API で実装し、
   エディタとプレビューは **1 つの WebView2 内の 1 ページ** に同居させる。
   - エディタ↔プレビュー間がプロセス間通信を経由しないため、描画・スクロール同期の遅延が最小。
   - タブごとに WebView2 を生成しないため、メモリ使用量とタブ切替時間を抑える。
2. **エディタは CodeMirror 6**
   - 大きなファイルでも仮想描画で軽い、IME（日本語入力）対応が良好、キーマップ差し替えが容易。
   - タブごとに `EditorState` を保持し、1 つの `EditorView` に差し替えて表示する。
3. **Markdown 変換は Web Worker**
   - markdown-it による解析・HTML 生成を Worker で行い、UI スレッド（入力）を塞がない。
   - 結果はブロック単位の差分で DOM に反映（6.4）。
4. **ファイル I/O・設定・印刷・エクスポートは Rust 側**
   - JS からはメッセージ経由で要求する。JS 側はファイルシステムに直接触れない。
5. **単一 exe**
   - Web 資産（HTML/JS/CSS/フォント）は exe のリソース（RCDATA）に埋め込み、
     `WebResourceRequested` で仮想ホストから配信する。

### 3.2 全体構成図

```mermaid
flowchart LR
  subgraph Native["rustmd.exe（Rust / Win32）"]
    MW[MainWindow]
    TB[Toolbar]
    TAB[TabBar]
    SB[StatusBar]
    SIDE[Sidebar<br/>アウトライン]
    DM[DocumentManager]
    CFG[Config / INI]
    KEY[KeyMap]
    IO[FileIO / Encoding]
    FW[FileWatcher]
    EXP[Exporter / Printer]
    PWV[印刷用 WebView2<br/>（非表示・遅延生成）]
    BR[Bridge<br/>JSON メッセージ]
    RES[ResourceServer<br/>埋め込み資産配信]
  end
  subgraph WV["WebView2（1 インスタンス）"]
    ED[Editor<br/>CodeMirror 6]
    PV[Preview]
    WK[Render Worker<br/>markdown-it]
    MATH[KaTeX]
    MER[Mermaid（遅延読込）]
  end
  MW --- TB & TAB & SB & SIDE
  MW --> BR
  BR <-->|postMessage| ED
  ED -->|テキスト| WK -->|HTML ブロック| PV
  PV --> MATH & MER
  RES -->|https://app.rustmd/| WV
  DM --> IO & FW
  EXP -->|エクスポート HTML| PWV
```

### 3.3 ポータブル性の担保

| 項目 | 方式 |
|---|---|
| 設定 | `<exe dir>\rustmd.ini` |
| WebView2 ユーザーデータ | `<exe dir>\rustmd.data\WebView2\`（書込不可時は `%LOCALAPPDATA%\rustmd\` にフォールバックし、ステータスバーに通知） |
| セッション（開いていたタブ等） | `<exe dir>\rustmd.data\session.json`（WebView2 ユーザーデータと同じくフォールバックあり） |
| レジストリ | 使用しない（ファイル関連付けは任意機能として「ツール > ファイルの関連付け」で明示実行したときだけ、`HKCU\Software\Classes` に「プログラムから開く」の候補として登録する。既定のアプリは変更しない。値の一覧は `crates/core/src/association.rs`） |
| 依存 DLL | なし（`WebView2LoaderStatic.lib` を静的リンク、CRT は `+crt-static`） |

### 3.4 採用技術

| 区分 | 技術 | 理由 |
|---|---|---|
| 言語 | Rust（stable、edition 2021） | C++ 版からの移植。OS 非依存部は `crates/core`、Windows 部は `src-win` |
| UI | Win32 API + Common Controls v6 | 軽量・起動高速。MFC/WTL 等は使わない |
| Win32 / COM | `windows` クレート、`webview2-com`（WebView2 の COM バインディングとコールバック） | Microsoft 製の公式バインディング。WebView2 のローダーは静的ライブラリを直接リンクする（3.5） |
| JSON | `serde_json` | Bridge メッセージ、セッション |
| Web | CodeMirror 6, markdown-it (+プラグイン), KaTeX, Mermaid, DOMPurify, highlight.js | 実績・軽量性 |
| Web ビルド | TypeScript + esbuild | バンドルを最小化 |
| ビルド | cargo + MSVC ツールチェーン（`build.rs` が Web 資産と .rc を扱う） | WebView2 SDK のヘッダ・静的ローダーは `webview2-com-sys` に同梱 |

### 3.5 C++ 版からの移植で変えたこと

構成・画面・設定・Bridge の形式・Web 側（`web/` はそのまま）は C++ 版と同じ。言語の違いから次だけを変えた。

| 事項 | C++ 版 | Rust 版 |
|---|---|---|
| WebView2 ローダー | `WebView2LoaderStatic.lib` を静的リンク | `webview2-com-sys` はローダーの関数を `WebView2Loader.dll` の import として宣言するため、`web_host.rs` で同じ関数を `WebView2LoaderStatic.lib` に対して宣言し直し、そちらだけを使う（DLL を増やさない） |
| 子ウィンドウからの通知 | `std::function` のコールバックで親（MainWindow）を呼ぶ | 親が子を所有するため、呼び戻すと借用が重なる。タブバーは親へのメッセージ（`WM_TAB_*`）を、子の処理を終えてから送る。サイドバーは `on_notify` の戻り値で出来事（ジャンプ、レベル変更）を返す |
| 窓手続きへの再入 | メッセージボックスなどの後で文書を探し直す | 同じく探し直す。加えて、モーダルループ・ダイアログ・`DestroyWindow` などの前に `util::reentrant(self)` で self を逃がし、コンパイラが「外の `&mut self` は変わらない」と見なして値を使い回さないようにする |
| 例外 | 窓手続き・ダイアログ・Bridge の受信で `catch` | Rust は例外を使わない。ページからの JSON は型を確かめて読み、不正でも panic しない（リリースビルドは `panic = "abort"`） |
| 文字列 | 内部は UTF-16（`std::wstring`）、境界で UTF-8 | 内部は UTF-8（`String`）、Win32 の境界で UTF-16。不正な UTF-8 を含む JSON を置き換える処理は不要になった（`String` は常に UTF-8） |
| Win32 に渡す文字列・配列 | `std::wstring` は空でも NUL のある実在のバッファ | 空の Rust スライスのポインタは実在しない番地（u16 なら 0x2）を指し、長さ 0 でもポインタを読む API（`DrawTextW` など）で落ちた。`util::utf16_buffer` / `draw_text` / `equal_ignore_case` で常に NUL 付きのバッファから渡し、空のバイト列は渡さない |
| 印刷用ビューの完了通知 | `std::function` を複製して呼ぶ | 一度だけ呼ぶクロージャを取り出して呼び、ジョブの終わりは別のフラグで持つ |
| アプリ名 | mdview（`mdview.exe`、`mdview.ini`、`mdview.data`） | rustmd（`rustmd.exe`、`rustmd.ini`、`rustmd.data`）。C++ 版の設定・セッションは引き継がない（別アプリとして扱う） |
| ビルド | CMake（`web_assets.cmake` など） | `src-win/build.rs` が同じ手順（npm、`pack-assets.ps1`、RCDATA の列挙、rc.exe）を行う。Linux では `cargo check --target x86_64-pc-windows-msvc` で型検査だけを行う |
| 単体テスト | doctest（`tests/core`） | `cargo test`（`crates/core/tests`）。`resource.h` / `command_ids.h` と Rust 側の定数が一致することもテストする |

---

## 4. 画面設計

### 4.1 画面一覧

| 画面 | 種別 | 概要 |
|---|---|---|
| メインウィンドウ | メイン | 本アプリの唯一のトップレベルウィンドウ |
| 設定ダイアログ | モーダル | 主要設定の GUI 編集（詳細は INI 直接編集）。「ツール > 設定」（Ctrl+,） |
| 検索・置換バー | エディタ内パネル | CodeMirror の検索パネルを使用（正規表現対応） |
| プレビュー内検索バー | プレビュー右上 | プレビューに表示された文字を探す（`web/src/preview/find.ts`、6.10） |
| エクスポートダイアログ | モーダル | 形式（HTML/PDF）、用紙、余白、テーマ選択 |
| 再読込確認 | メッセージ | 外部でファイルが変更された場合（編集中、または自動再読込が無効のとき） |
| 保存確認 | メッセージ | 未保存タブを閉じる／終了時 |

### 4.2 メインウィンドウ レイアウト

```
┌──────────────────────────────────────────────────────────────┐
│ メニューバー  ファイル 編集 表示 挿入 ツール ヘルプ            │
├──────────────────────────────────────────────────────────────┤
│ ツールバー [新][開][保] | [B][I][S][H▾][≡][1.][☑][</>][🔗][🖼][表] | [□|□][□][|□] [⎙] │
├──────────────────────────────────────────────────────────────┤
│ タブ  [README.md ●][design.md][無題1]                     [+] │
├────────────┬───────────────────────────┬─────────────────────┤
│ サイドバー  │ エディタ                  ║ プレビュー           │
│ ▼ 1. 目的   │ # 1. 目的                 ║ 1. 目的              │
│   1.1 背景  │ ...                       ║ ...                  │
│ ▶ 2. 環境   │                           ║                      │
│            │                           ║                      │
├────────────┴───────────────────────────┴─────────────────────┤
│ ステータス 12:34 | 選択 5 | 1,234 文字 | UTF-8 | CRLF | Markdown | 120ms │
└──────────────────────────────────────────────────────────────┘
          ↑スプリッタ(ネイティブ)        ↑スプリッタ(Web 内)
```

- **表示モード**：`2 画面（左右）` / `2 画面（上下）` / `エディタのみ` / `プレビューのみ`（Ctrl+1〜4 想定）。
- サイドバー・ツールバー・ステータスバーはそれぞれ表示/非表示切替可能。
- スプリッタ位置は INI に保存。
- エディタ／プレビュー間のスプリッタは WebView2 内（CSS Grid）で実装し、再レイアウトを Web 側のみで完結させる。

### 4.3 メニュー構成（抜粋）

| メニュー | 項目 |
|---|---|
| ファイル | 新規, 開く, 最近使ったファイル▶, 保存, 名前を付けて保存, すべて保存, 再読込, エンコード指定で再読込▶, エクスポート▶(HTML, PDF), 印刷プレビュー, 印刷, タブを閉じる, 閉じたタブを開き直す, 終了 |
| 編集 | 元に戻す, やり直し, 切り取り, コピー, 貼り付け, HTML としてコピー, 検索, 置換, 次を検索, 行へ移動, すべて選択 |
| 表示 | 表示モード▶, サイドバー, ツールバー, ステータスバー, スクロール同期, 行番号, 折り返し, ズーム▶, テーマ▶ |
| 挿入 | 見出し▶, 太字, 斜体, 取消線, コード, コードブロック, リンク, 画像, 表, 数式ブロック, Mermaid 図, 水平線, 日付 |
| ツール | 設定, 設定ファイルを開く, 設定の再読込, 関連付け▶ |
| ヘルプ | ショートカット一覧, バージョン情報 |

---

## 5. モジュール構成

### 5.1 ネイティブ（Rust、`src-win/src`）

| モジュール | 責務 |
|---|---|
| `App` | エントリポイント、多重起動制御、コマンドライン解析、メッセージループ |
| `MainWindow` | トップレベルウィンドウ、子コントロールのレイアウト、メニュー |
| `Toolbar` | ToolbarWindow32、アイコン（埋め込み SVG→ビットマップ化 or Segoe Fluent Icons） |
| `TabBar` | タブの描画（オーナードロー）、並べ替え（ドラッグ）、未保存マーク、中クリックで閉じる |
| `StatusBar` | 行:列、選択数、文字数、エンコード、改行コード、レンダリング時間 |
| `Sidebar` | アウトライン TreeView、見出しジャンプ、折り畳み、フィルタ |
| `WebHost` | WebView2 環境/コントローラ生成、資産配信、ナビゲーション制御、アクセラレータキー転送 |
| `Bridge` | Rust⇔JS の JSON メッセージ送受信・ディスパッチ |
| `DocumentManager` | タブ＝`Document` の生成・破棄・保存状態管理、セッション保存/復元 |
| `Document` | パス、エンコード、BOM、改行コード、更新フラグ、最終更新時刻 |
| `FileIO` | 読み書き、エンコード判定・変換、アトミック保存（一時ファイル→`ReplaceFileW`） |
| `FileWatcher` | `ReadDirectoryChangesW` による外部変更検知 |
| `Config` | UTF-8 INI の読込・書込（コメント・未知キー保持） |
| `KeyMap` | ショートカット定義の解析、コマンド ID への解決 |
| `CommandRegistry` | 全コマンドの一元管理（メニュー・ツールバー・ショートカットが共通利用） |
| `Exporter` | HTML 生成、PDF 出力（`PrintToPdf`） |
| `Printer` | 印刷（`ShowPrintUI` / `Print`） |
| `ResourceServer` | RCDATA からの資産取得、文書フォルダの画像配信 |

### 5.2 Web（TypeScript）

| モジュール | 責務 |
|---|---|
| `main.ts` | 初期化、Bridge 受信処理 |
| `editor/` | CodeMirror 構成、タブ別 `EditorState` 管理、Markdown 入力補助コマンド |
| `preview/` | ブロック差分適用、スクロール同期、リンク処理 |
| `worker/render.worker.ts` | markdown-it 変換、ソース行マップ付与、見出し抽出 |
| `ext/math.ts` | KaTeX レンダリング（キャッシュ付） |
| `ext/diagram.ts` | Mermaid 遅延読込とレンダリング（キャッシュ付） |
| `theme/` | CSS 変数によるテーマ適用 |
| `bridge.ts` | `chrome.webview.postMessage` ラッパ、要求/応答の ID 管理 |

---

## 6. 機能設計

### 6.1 起動シーケンス

```mermaid
sequenceDiagram
  participant U as ユーザー
  participant A as App
  participant W as MainWindow
  participant H as WebHost
  participant J as Web(JS)
  U->>A: rustmd.exe [files...]
  A->>A: 多重起動チェック（既存あればWM_COPYDATAで転送し終了）
  A->>A: INI 読込
  A->>W: ウィンドウ生成・表示（ネイティブ部のみ先に描画）
  W->>H: CreateCoreWebView2Environment（非同期）
  H->>J: https://app.rustmd/index.html 読込
  J-->>H: ready
  H->>J: config（テーマ・フォント・キーマップ）
  A->>J: openDocument（引数ファイル or セッション復元）
```

- ネイティブ枠を先に表示し、WebView2 初期化を待つ間は背景色をテーマ色で塗る（白フラッシュ防止：`DefaultBackgroundColor` を設定）。
- Mermaid は**初回必要時に遅延読込**し、起動時間を短縮（highlight.js は Worker に同梱。6.7）。

### 6.2 タブ
- 1 タブ＝1 `Document`。タブ ID を Rust/JS で共有。
- JS 側でタブごとに `EditorState`（Undo 履歴含む）とプレビュー DOM コンテナを保持。
  切替時は `EditorView.setState()` とコンテナの表示切替のみで、再レンダリングしない。
- 既に開いているファイルを開いた場合は既存タブをアクティブ化。
- 未保存タブは `●` 表示。閉じる時に保存確認。
- タブが 1 つのときにそのタブを閉じると（メニュー・Ctrl+W・× ボタン・中クリック）、アプリを終了する。セッションはタブなしで保存し、次回は無題タブ 1 つで起動する。
- タブのドラッグ並べ替え、右クリックメニュー（閉じる／他を閉じる／右を閉じる／閉じたタブを開き直す／パスをコピー／エクスプローラで表示）。
- 閉じたタブを開き直す（`TabReopen`、既定 Ctrl+Shift+T）：ファイルのあるタブを閉じると、パス・タブの位置・カーソル位置・スクロール位置（先頭行）を新しい順に 20 件まで覚え（`crates/core/src/closed_tabs.rs`）、最後に閉じたものを元の位置に開き直す。位置は `doc.close` の前に `session.get` で受け取る。同じファイルは 1 件にまとめ、すでに開いていればそのタブに切り替え、消えたファイルは飛ばして次を開く。無題タブは閉じると内容を捨てるので対象外。履歴はアプリの終了で消える。
- 終了時に開いていたタブ・カーソル位置・スクロール位置（先頭行）を `session.json` に保存し、次回復元（`[General] RestoreSession`）。
  終了時に Rust 側が `session.get` で各タブの位置を集めて書き出す（3 秒応答がなければ位置なしで保存して終了）。
  見つからなくなったファイルは復元時に黙って飛ばす。起動引数のファイルは復元したタブの後に開く。
- 無題タブの内容もセッションに退避し、終了時に保存を確認しない（`[General] RestoreUntitled`）。復元した無題タブは未保存（●）として開く。
  空の無題タブは保存しない。

### 6.3 2 画面表示
- 左右／上下分割、比率可変。
- **スクロール同期**（双方向、ON/OFF 可）
  - Worker がトップレベルブロックごとにソース開始行を返し、プレビュー側がブロック要素と対応付けた行マップ（配列）として保持する。
  - エディタ→プレビュー：エディタ表示先頭行を挟む 2 ブロックの位置を線形補間してスクロール。
  - プレビュー→エディタ：逆写像。ループ防止のため、同期でスクロールさせた側のイベントを短時間（約 120ms）無視する。
  - どちらかが末尾までスクロールしたら、もう一方も末尾に合わせる。
  - 非常に大きな文書（数千ブロック超）は画面外のレイアウトを省略しているため、同期位置は近似になる。
- カーソル行に対応するプレビュー要素を薄くハイライト（設定で ON/OFF）。
- プレビュー内ダブルクリック→該当ソース行へジャンプ。

### 6.4 レンダリングパイプライン（追従性の要）

```mermaid
flowchart LR
  A[入力] --> B{デバウンス<br/>適応 0〜150ms}
  B --> C[Worker へ全文送信]
  C --> D[markdown-it 解析<br/>トップレベルブロック分割]
  D --> E[ブロック毎にハッシュ]
  E --> F[変更ブロックのみ HTML 返却]
  F --> G[DOMPurify でサニタイズ]
  G --> H[DOM 差分適用<br/>追加/削除/置換]
  H --> I[数式・図は新規ブロックのみ処理<br/>結果キャッシュ再利用]
```

- **適応デバウンス**：直近の Worker 処理時間に応じて待ち時間を自動調整（100ms 未満なら待たずに開始、それ以上は最大 150ms 間引き）。
  Worker への要求は常に 1 件だけとし、処理中に入った変更は完了後にまとめて 1 回送る。
- **ブロック単位差分**：トップレベルブロックのソース文字列ハッシュをキーとし、変化のないブロックの DOM は保持。
  KaTeX・Mermaid・シンタックスハイライトの再実行を避ける。
  Worker は前回結果とのブロック列の差を「先頭の一致数・末尾の一致数・その間を置き換えるブロックの HTML」というパッチで返す。
  転送量と DOM 操作は文書全体ではなく変更箇所の大きさに比例する。
- **段階的な反映**：ファイルを開いた直後など多数のブロックを一度に追加する場合は、最初の一塊だけを即座に表示し、
  残りは短い時間枠（約 12ms）に分けてサニタイズして、最後にまとめて文書へ挿入する。反映中も入力は止まらない。
  大量のブロックは `content-visibility: auto` を指定したグループ要素にまとめ、画面外のレイアウト計算を省く。
  さらに 4,000 ブロックを超える文書では、画面から 2 画面分より遠いグループを「休眠」させる（`preview.ts`）。休眠中のグループは高さだけを持ち、中のブロックは空の要素と Worker の HTML（文字列）だけを保持する。開いた直後は先頭の 2 グループだけを作り、残りは最初から休眠状態で置く（高さは計測済みのブロックの平均から見積もる）。`IntersectionObserver` で画面に近づいたグループを、通常と同じ手順（無害化→画像パス→数式・図の保留）で作り直し、遠ざかったグループは高さを固定して中身を外す。書き出し・印刷・HTML としてコピーは、休眠中のブロックを Worker の HTML から作り直して全文を出力する。見出し一覧・リンク・セッション復元による移動は、移動先の周りのグループを先に起こして実際の高さでレイアウトし、数フレームのあいだ位置を合わせ直す（エディタからの連続したスクロール同期は合わせ直さない）。約 1MB の文書で初回描画が約 1.1 秒から約 0.7 秒に、Private 合計が約 410MB から約 306MB に減った（手元の計測、2026-11-21）。
- **ビューポート優先**：KaTeX・Mermaid は表示範囲の前後（上下 600px）から実行する。残りをアイドル時間に処理するのは目印が 500 個以下の文書だけ（6.7）。
- **受け渡しの軽量化**：Worker は置き換えるブロックの HTML を 1 本の文字列とオフセット配列（Transferable）で返し、
  巨大文書でも受信時の複製コストを抑える。
- 入力処理（CodeMirror）は UI スレッドで、変換は Worker で行うため、変換中も入力は止まらない。
- 解析結果から見出し一覧を同時に抽出し、サイドバーへ送る（6.5）。
- **大きすぎる文書はプレビューしない**：本文が `[Preview] MaxChars`（既定 200 万文字。UTF-16 の長さ。0 で無制限）を超えたら、プレビューに理由と設定名を書いた案内だけを出し、Worker は markdown-it を通さず行を走査して見出しだけを返す（`outlineOnly`）。サイドバーとカーソル位置の見出し追従はそのまま使える。編集して上限を下回れば、次の反映からプレビューを作り直す。設定を変えたときも開いているタブすべてに反映する。
  プレビューを止めている間は書き出し・印刷・HTML としてコピーはできない（エラーとして知らせる）。
  理由：メモリの大半はプレビューの DOM（文書全体を要素にする）と、Worker が全文を解析するたびに作るトークン列（一時的だが数百 MB）で、どちらも文書の大きさに比例する（下の計測）。
- **部分的な解析**（`worker/incremental.ts`）：2 万文字以上の文書では、Worker は全文を markdown-it に通さない。
  - 編集後は、前回の本文との共通の先頭と末尾から変わった行を求め、その前後のブロックだけを解析し直す。範囲は変更箇所の 2 ブロック前から 2 ブロック後まで。範囲の先頭のブロックと末尾の 2 ブロックが前回と同じ結果（鍵と行）になったら、そこで解析が合流したとみなす。合わなければ範囲を 8、32 ブロックに広げ、それでも合わなければ全文を解析する。閉じていないコードフェンスなどがこれで拾える。
  - 全文の解析に戻す場合：範囲内（新旧どちらか）に `]:`（リンク参照・脚注の定義）がある。変更した行か描き直すブロックに脚注の参照（`[^`、`^[`）がある（番号が文書全体で通しのため）。先頭行の `---` が閉じていない（後の `---` で front matter になる）。閉じる行のない `$$` がある文書で、変更した行に `$$` がある（`$$` は文書の末尾まで閉じる行を探すため）。範囲の外のリンク参照は前回の表を渡して解決し、末尾の脚注一覧ブロックはそのまま残す。全文を解析し直すときも、約 512KB 以上の文書は開くときと同じく片に分けて解析し（下）、前回と同じブロックを差分から外す。10MB の脚注入り文書で脚注の参照を 1 つ消すと、全文の一括解析（約 2.4 秒、Node で 600MB のヒープ上限で足りない）が分割解析（約 3.6 秒、600MB で収まる）になる（2026-11-30）。
  - 開いた直後は、文書を約 256KB ずつ行の境目で切って解析し、切れ目の手前の 3 ブロックは次の片で解析し直す。片ごとに HTML にしてトークン列を捨てるので、全文のトークン列を同時に持たない。閉じない構造で片が終わるときは片を倍にする。
  - リンク参照・脚注の定義（`]:`）がある文書は 2 回に分けて片を回す。1 回目はブロックの解析だけを行い、各片の採用した範囲から定義（参照はラベルごとに最初のもの、脚注はラベル）を集める。2 回目は集めた定義を全片で共有してインラインを解析し、脚注の番号は片をまたいで文書の順に振る。脚注の定義は片ごとにブロック列から外して取っておき、最後に `footnote_tail` に渡して脚注一覧を作る。片の切れ目はブロックの解析だけで決まるので、2 回とも同じになる。脚注の定義が入れ子になっているときは全文を解析する。定義（`]:`）も脚注の参照（`[^`、`^[`）もない文書は、片ごとに `parseDoc` を 1 回呼ぶだけの経路（`parsePlainSlices`）を通す（汎用の経路より約 0.1〜0.2 秒速い。14 章）。
  - 結果は全文を解析したときと同じになる（`web/test/incremental.test.ts` がランダムな編集で照合する）。10MB の文書では、1 回の編集の解析が約 1.6〜3 秒から約 25〜60ms に、そのときのヒープの増加が約 1GB から約 70MB になった。開いた直後の解析は、Node で約 700MB のヒープ上限でも足りなかったのが 500MB で収まる。実機（起動 15 秒後、`MaxChars=0`）の Private 合計は、脚注のない 10MB の文書で約 1,120MB から約 926MB になった。脚注のある文書（`tools/make-large-doc.ps1` の出力）は開くときに全文を解析するので約 1,150MB のままだった（2026-11-29、手元の計測）。脚注のある文書も分けて解析するようにした後（同日）、その 10MB の文書を開く解析は、Node で 600MB のヒープ上限で足りなかったのが 400MB で収まる。代わりに定義を集める 1 回目の分だけ時間が延び、Worker の解析は約 3.0 秒から約 4.4 秒になった（脚注のない文書は約 2.8 秒で変わらない）。実機（第 2 ディスプレイに背面表示、起動 15 秒後、`MaxChars=0`、main と交互に 3 回ずつ）では、脚注のある 10MB の文書の Private 合計が約 1,159MB から約 954MB になり、脚注のない文書（約 917MB）に近づいた。`doc.open` からプレビュー完了までは約 2.7 秒から約 3.6 秒に延びた。脚注のない文書は約 2.67 秒から約 2.77 秒。定義のない文書で空の `references` を env に渡すと、markdown-it が `[` のたびに参照リンクを探して遅くなる（約 0.25 秒）ので、定義があるときだけ渡す。

**性能目標**

| 指標 | 目標 |
|---|---|
| 起動（ウィンドウ表示） | 200ms 以内 |
| 起動（編集可能） | 1 秒以内（Runtime ウォーム時） |
| キー入力→エディタ反映 | 16ms 以内（1 フレーム） |
| キー入力→プレビュー反映（100KB 文書） | 100ms 以内 |
| 10MB テキストを開く | 編集可能まで 3 秒以内（プレビュー全体の反映はその後に段階的に完了してよいが、入力を妨げないこと） |
| タブ切替 | 50ms 以内 |
| メモリ（1 タブ、小文書） | 150MB 以下（WebView2 プロセス合計） |

計測は CI の windows ジョブ（main への push、タグ、手動実行のとき。PR では走らない）で行う（`tools/perf-probe.ps1`）。exe を `[General] Log=1` で起動し、`log::mark` が書く `perf: app.ready` / `perf: first.render`（プロセス生成からの経過 ms）と、`rustmd.exe` とその子孫プロセス（WebView2 のブラウザー・レンダラー・GPU など）の Private Bytes 合計を、小文書（`tests/fixtures/basic.md`）と約 1MB の生成文書で記録する。最小化して 5 秒後の値も記録する（最小化中はページを非表示にし、WebView2 に `MemoryUsageTargetLevel=LOW` を指示する）。main の直近の値と比べ、Private Bytes が 10% を超えて増えたら警告を出す。時間はホストランナーのぶれが大きいため参考値とする。
ページは `doc.open` を受けてから、エディタに本文が出た最初のフレーム（`editableMs`）、プレビュー全体の反映（`previewMs`）、その間のフレームの最長間隔（`maxStallMs`。この間は入力が待たされる）を測り、`perf.load` で Rust 側に送る。Rust 側はログに `perf: load.editableMs N ms` などと書き、perf-probe が読む（`web/src/load-probe.ts`）。
約 10MB の文書は `perf-large` ジョブで測る。Windows の実行時間が 2 倍に数えられる非公開リポジトリのため、手動実行（`workflow_dispatch`）と、文書の読み込み・描画に関わるファイル（`web/src/preview` / `worker` / `editor` / `ext`、`main.ts`、`web_host.rs`、`sidebar.rs` など）を変えた main への push のときだけ走らせる（`perf-scope` ジョブが判定）。main への push と main での手動実行の値を基準値として保存し（`actions/cache`、windows ジョブと同じ方式）、次の実行ではその最新の値と比べる。編集可能まで 3 秒を超えたら警告を出す。

実機（x64、2026-11-19、`HardwareAcceleration=0`）での計測：小文書で起動から編集可能まで約 0.55 秒、Private 合計約 130MB。約 1MB の文書（見出し約 1 万）で編集可能まで約 40ms（`doc.open` から）、プレビュー全体の反映約 1 秒、最長停止約 80ms、Private 合計約 430MB。
約 10MB の文書は CI（`perf-large`）で、`doc.open` から編集可能まで約 0.3 秒・最長停止約 0.35 秒・プレビュー全体の反映約 13 秒、Private 合計約 2GB。ただし起動からプレビュー完了までは約 44 秒かかっていた。差の大半はサイドバーのツリーを一度に作る間 UI スレッドが止まっていたためで、ツリーを少しずつ作るよう直した（6.5）。直した後は約 18 秒（ページの準備 3.6 秒＋プレビュー 13.9 秒、ネイティブ側の停止は約 1 秒）。数式・図を表示範囲の近くだけ描くようにした後（6.7）、手元の実機（空きメモリに余裕があるとき）で 10MB は起動からプレビュー完了まで約 9.3 秒、`doc.open` から編集可能まで約 0.14 秒、最長停止約 0.25 秒、Private 合計約 1.87GB（修正前 2.22GB）、最小化時約 0.95GB（同 1.61GB）。CI では同じ版で最長停止が 1.5 秒になった回があり、ランナーのぶれか GC の可能性がある（手元と 3MB では再現しない）。その後、プレビューの休眠と部分的な解析（上の「段階的な反映」「部分的な解析」）でメモリの主な要因（プレビューの DOM と Worker のトークン列）を減らした。
内訳（手元の実機、2026-11-20、CDP で計測）：ほぼすべてが WebView2 のレンダラープロセス 1 つ（最大約 1.78GB、約 30 秒後に約 0.88GB）。落ち着いた後の JS ヒープはページ約 54MB・Worker 約 25MB だけで、残り約 0.8GB はプレビューの DOM（要素約 117 万、テキストノード約 161 万、属性ノード約 92 万）。読み込み直後の山は Worker のヒープ（約 0.6GB。全文の markdown-it トークン列）とページのヒープ（約 0.19GB）で、入力のたびに全文を解析し直すため、10 文字打つとレンダラーは約 0.9GB から約 1.78GB に増えた（リークではなく、GC で戻る）。
これを受けて `[Preview] MaxChars` を入れた（上）。既定の上限で 10MB の文書を開くと、Private 合計約 0.38GB（同じ手元の実機で修正前 1.88GB）、起動からの `first.render` 約 2.3 秒（同 10.3 秒）、10 文字入力してもレンダラーは約 0.31GB。CI の `perf-large` はプレビューの描画を測り続けるため `MaxChars=0` で測る（`perf-probe.ps1 -Preview`）。ページ側の計測（`perf.load`）には ネイティブ側の停止が入らないため、`first.render` − `app.ready` と `previewMs` の差も見る。

`[General] HardwareAcceleration=0`（既定）は WebView2 を `--disable-gpu` で起動する（次回の起動から反映）。手元の計測（小文書）では Private 合計が約 190MB から約 131MB に減り（約 3 割）、上の目標を満たす。GPU による合成をしないため、大きな文書のスクロールが重く感じる環境では `1` にする（設定ダイアログの「GPU で描画する」でも切り替えられる。変更すると、起動し直すと反映される旨をステータスバーに出す）。
WebView2 は使わない機能を止めて起動する（`web_host.rs` の `LIGHT_BROWSER_ARGUMENTS`）：バックグラウンド通信と ping、コンポーネント更新、翻訳、自動入力、SmartScreen の照会、次のナビゲーション用の予備レンダラー。合わせて約 7MB 減る（約 131MB から約 124MB）。サイト分離の無効化（`--disable-site-isolation-trials`）は減らなかったので使わない。

M5 時点の計測（`check-preview`、Linux のヘッドレス Chromium。実機の値は別途確認が必要）：
約 10MB の文書を開いて編集可能になるまで約 0.2 秒、プレビュー全体の反映が約 5.5 秒（その間の UI スレッドの最長停止は約 0.2 秒）、
入力からプレビュー反映まで約 35ms。起動時間・タブ切替・メモリは Windows 実機での計測が必要。

### 6.5 見出しブックマーク（サイドバー）
- Worker が抽出した見出し（レベル、テキスト、ソース行）を Bridge 経由で Rust 側に送り、TreeView に反映。
  - 見出し一覧が変わったときだけ全体を送る（`outline.changed`）。行番号だけが変わった場合、Rust 側はツリーを作り直さない。
  - 木構造は「直前にある、より浅いレベルの見出し」を親とする（`crates/core/src/outline.rs`）。
  - プレビューを止めている大きな文書（6.4 `MaxChars`）では、Worker が行を走査して見出しを拾う（`scanHeadings`。ATX と setext、コードフェンスと front matter の中は除く）。見出し中の強調などの記法は書いたまま表示する。
- クリックでエディタ・プレビュー双方を該当位置へスクロール（`outline.jump`。スクロール同期の ON/OFF に関係なく両方動かす）。
- カーソル位置に対応する見出しを自動選択（現在位置表示、`outline.current`）。折り畳まれた枝の中なら表示されている祖先を選ぶ。
- 折り畳み状態は見出しテキストの経路をキーに保持し、編集でツリーを作り直しても維持する。
- ツリーの作り直しは UI スレッドを止めないよう少しずつ行う：最初の約 30ms で入る分（画面に見える分より多い）をすぐに入れ、残りは 10ms ごとのタイマーで約 12ms ずつ足す。展開状態は挿入時に付ける（挿入後に 1 件ずつ展開すると挿入と同じくらいかかる）。すべて展開／すべて折りたたむは、先に残りを入れてから行う。見出し約 1 万件で、一度に入れていたときは UI が約 1.9 秒止まっていた（10MB の文書では 20 秒前後）。
- 見出しが 2,000 件以上あるツリーを作り直すときは、空の新しい TreeView に差し替え、古い方は隠して 10ms ごとのタイマーで末尾から少しずつ項目を消し、空になってから破棄する。TreeView の項目の削除は消し方によらず 1 件あたり約 0.3〜0.5ms かかり（`TreeView_DeleteAllItems` では選択項目が移るたびにスクロールもする）、見出し約 1 万件のタブから切り替えると UI が約 11 秒止まっていた。いまのタブ切替は約 20〜70ms。
- 幅はサイドバー右端のスプリッタをドラッグして変更し、`[Window] SidebarWidth` に保存する。
- サイドバー上部の入力欄で見出しを絞り込む（大文字小文字を区別しない部分一致。一致した見出しの親も表示し、木の形を保つ）。
- 右クリックメニューで表示する見出しレベル（1〜6、`[Window] OutlineLevel`）と、すべて展開／すべて折りたたむを選べる。
  絞り込み・レベル制限で隠れた見出しにカーソルがあるときは、表示されている最も近い親を選択表示する。判定は `core::visibleOutline`。
- 見出しのドラッグで**セクション単位の移動**（将来拡張候補）。

### 6.6 ドラッグ＆ドロップ・画像の貼り付け

| ドロップ先 | 対象 | 動作 |
|---|---|---|
| タブバー／ツールバー／サイドバー（ネイティブ） | `.md` 等のファイル | 新しいタブで開く（`WM_DROPFILES`） |
| エディタ（WebView2） | `.md` / `.txt` | 新しいタブで開く |
| エディタ（WebView2） | 画像ファイル | カーソル位置に `![](相対パス)` を挿入 |
| エディタ（WebView2） | その他ファイル | `[ファイル名](相対パス)` を挿入 |
| エディタ（WebView2） | テキスト | 通常のテキスト挿入 |
| タブ | タブ | 並べ替え |

- WebView2 上のドロップは JS の `drop` イベントで受け、`chrome.webview.postMessageWithAdditionalObjects` で
  `File` を Rust 側に渡し、`ICoreWebView2File::get_Path` で実パスを取得する。
- 無題（未保存）文書への画像ドロップは絶対パス（`file:///`）で挿入する。
- Shift 押下時は常に「タブで開く」として扱う（挿入を抑止）。

**画像の貼り付け**（クリップボードの画像をエディタに Ctrl+V）
- クリップボードに画像（PNG / JPEG / GIF / WebP / BMP）があり、テキストが無いときだけ画像として扱う。Excel や Word のコピーはセルの絵とテキストの両方を持つので、テキストとして貼る。
- 保存先は文書のフォルダの下の `[Editor] PasteImageFolder`（既定 `images`、無ければ作る）。`.` で文書と同じフォルダ。絶対パスや `..` を含む値は不正値として既定に戻す（プレビューは文書フォルダの外の画像を表示しないため、10 章）。
- ファイル名は `image-YYYYMMDD-HHMMSS.<拡張子>`（ローカル時刻）。同名があれば `-2`, `-3` … を付け、既存のファイルは上書きしない。拡張子はクリップボードの型ではなくバイト列の先頭から決める。
- カーソル位置に `![](images/image-….png)` を挿入し（ドロップと同じ相対パスの規則）、ステータスバーに保存したファイルを出す。保存できなかったときはステータスバーに保存先を出す。32MB を超える画像は保存しない。
- 無題（未保存）文書では保存先が決まらないので何もせず、ステータスバーで先に保存するよう案内する（画像はクリップボードに残る）。
- ページ側は `paste` イベントで画像のバイト列を base64 にして `paste.image` で送り、ファイルの書き込みは Rust 側が行う（`crates/core/src/paste_image.rs`）。

### 6.7 数式・図
- **数式**：KaTeX。`$...$`（インライン）、`$$...$$`（ブロック）、` ```math ` に対応。
  エラー時は赤字でソースを表示し、エラーメッセージはツールチップに出す（`.math-error`）。
  - `$5 と $10` のような金額は数式にしない（閉じ `$` の直後が数字なら閉じとみなさない）。
  - KaTeX は `katex.js` と `katex.css` に分け、数式を含む文書を初めて表示したとき（または書き出しで数式を描くとき）に読み込む。数式のない文書では起動時間とメモリに影響しない。
- **図**：Mermaid（flowchart, sequence, class, state, ER, gantt, pie 等）。` ```mermaid ` で記述。
  - 初回利用時に `mermaid.js` を読み込む。描画結果 SVG はソースとテーマをキーにキャッシュ。
  - `mermaid.js` は ES モジュールで、図の種類ごとのコード（と、ラベル中の数式用に Mermaid が持つ KaTeX）を `mermaid/*.js` に分ける。使う図の分だけ読むので、最初に読む量は全体（約 3.7MB）の約 2 割になる。
  - テーマ（ライト/ダーク）に連動し、切り替えると描き直す。
  - ラベルは SVG テキストで描かせ（`htmlLabels: false`）、出力 SVG も DOMPurify を通す。
  - ELK レイアウトは EPL-2.0 / GPL のためバンドルから除外（既定の dagre レイアウトのみ）。
- **数式・図の描画場所**：Worker は目印（`.md-pending`）とソースだけを出力し、KaTeX / Mermaid は UI スレッドで
  表示範囲の前後（上下 600px）にあるものを、スクロール・タブ切替・ブロックの追加のたびに描画する。
  残りをアイドル時間に少しずつ描くのは、目印が 500 個以下の文書だけ（`BACKGROUND_LIMIT`。非表示のタブも含む。切り替えたときに描き終わっているように）。
  それより多い文書は、スクロールして近づくまで描かない。すべて描くと数式 1 つが `<span>` 約 55 個になり、1MB の試験文書（約 5,700 式）でプレビューの要素の 7 割（約 31 万個）を占めていた。
  書き出し（HTML・PDF・印刷・HTML としてコピー）は、まだ描いていない数式・図をその場で描く。
  いったん描いたものは画面から外れても消さない。
- **その他拡張**（markdown-it プラグイン）：GFM 表、タスクリスト、脚注、取消線、自動リンク、
  定義リスト、フロントマター（非表示）、アラート（`> [!NOTE]` 等。マーカーは単独行）、見出し ID（文書内リンク用）。
  絵文字ショートコードと `[TOC]` は未対応。
- **タスクリストの切り替え**：プレビューのチェックボックスをクリックすると、元の文書の `[ ]` と `[x]` を入れ替える
  （元に戻すで取り消せる）。クリックしたブロックの行範囲で n 番目のタスク行を探し、見つからなければ何もしない。
  書き出した HTML ではチェックボックスを操作できないようにする。
- **コードハイライト**：highlight.js。主要 26 言語を Worker に同梱し、Worker 内でハイライトする（遅延読込はしない）。
- **コードのコピー**：プレビューのコードブロック（`pre`）にマウスを乗せると、右上に「コピー」ボタンを出す。押すとブロックの表示テキスト（末尾の改行を除く）をクリップボードに入れ、約 1.5 秒「コピーしました」と出す。ボタンは全タブで 1 つだけ、プレビューの中身の外（`#preview` の子）に置いてブロックの上に重ねるので、書き出し・HTML としてコピー・スクロール同期には入らない。印刷では CSS で隠す（`web/src/preview/copy-code.ts`）。
- 画像のローカル参照：文書フォルダを仮想ホスト `https://doc.rustmd/<tabId>/` にマップし、
  `WebResourceRequested` で文書フォルダ配下のみ配信（フォルダ外アクセスは拒否）。
  - URL の検証は `crates/core/src/asset_path.rs`（`..`・ドライブ指定・`\`・`:`・制御文字・エンコードされた `/` を拒否）、
    実パスが文書フォルダ配下かの確認は Rust 側で正規化後にもう一度行う。
  - `../images/a.png` のような文書フォルダより上の画像は表示されない（この方針による制限）。
  - 無題文書では相対パスを解決せず読み込みもしない。保存して場所が決まった時点で `doc.baseUrl` を送る。

### 6.8 印刷・エクスポート

| 機能 | 方式 |
|---|---|
| HTML エクスポート | 現在のプレビューから**単一 HTML** を生成（`export.getHtml`）。プレビュー用 CSS（`preview.css`）と配色をインライン化、数式・図は画面外のブロックも含めて描画、Mermaid は SVG として埋め込み。KaTeX フォントは Base64 埋め込み（`EmbedFonts=1`）／jsDelivr CDN 参照、画像は Base64 埋め込み（`EmbedImages=1`）／文書に書かれた相対パスのまま、を INI で選択。埋め込むとき（PDF・印刷・HTML としてコピーは常に埋め込み）、文書フォルダの外（`../`）や見つからない画像は代替テキストに置き換えて外す（貼り付け先が元の場所から読んで表示することがないように、プレビューと揃える）。リモート画像は取得せず URL のまま残す |
| PDF エクスポート | 印刷用 WebView2（非表示、初回使用時に生成）にエクスポート HTML（画像・フォントは常に埋め込み）を読み込み、Web フォントの読み込み完了（`document.fonts.ready`）を待って `ICoreWebView2_7::PrintToPdf`。用紙サイズ・向き・余白・ヘッダ（文書名）/フッタ（ページ番号）は `[Export]` から |
| 印刷プレビュー | 印刷プレビューウィンドウ（メインウィンドウが所有するトップレベルウィンドウ、WebView2 を表示）にエクスポート HTML を読み込み、`ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER)` でブラウザの印刷プレビュー（ページ分割の確認、プリンター・用紙・向き・余白・ページ範囲の指定、そのまま印刷）を開く。用紙・余白は `@page` で初期値として渡す |
| 印刷 | 同じ印刷プレビューウィンドウで `ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_SYSTEM)`（システムの印刷ダイアログ）。非表示の WebView2 では印刷ダイアログを確実に出せないため、表示したウィンドウから呼ぶ |
| HTML としてコピー | 選択範囲の行に掛かるブロック（選択がなければ全体）の HTML を CF_HTML、選択テキストを CF_UNICODETEXT としてクリップボードへ |

- PDF・印刷の配色は `[Export] PrintTheme`（`Light`：組み込みライト／`Current`：表示中のテーマ）。図もその配色で描き直す。
- エクスポート・印刷用 CSS は `@media print` で改ページ制御（見出し直後・表や図やコードの途中での改ページを避ける、`<!-- pagebreak -->` で強制改ページ。画面では点線で表示）。
- 書き出し HTML は不活性な文書上で組み立て、相対パスの画像をアプリのページから読み込ませない。
- 印刷用 WebView2 は `https://print.rustmd/document.html` だけを読み込み、他への遷移は拒否する。
- 印刷プレビューウィンドウは、ページの `afterprint`（印刷ダイアログを閉じた＝印刷またはキャンセル）と Esc キーで自動的に閉じる。
  開いたまま再度実行すると、同じウィンドウに最新の内容を読み込み直す。メインウィンドウは操作できる（モーダルにしない）。
- システムの印刷ダイアログ（Windows 11 では PrintDialog.exe）を一度出すと、rustmd の終了後も WebView2 のブラウザープロセスが残り、次に起動した rustmd がそれに接続して何も表示されなくなる。このため終了時にブラウザープロセスの終了を最大 3 秒待ち、残っていれば終了させる（他の rustmd が動いているときは共有しているので何もしない）。
- エクスポートダイアログ：HTML / PDF 書き出しと印刷の前に、用紙・向き・余白・配色・ヘッダ/フッタ・画像とフォントの埋め込みを確認する
  （出力の種類に関係する項目だけ変更可）。選んだ値は `[Export]` に保存して次回の既定値にする。`[Export] ShowDialog=0` で表示しない。
- `EmbedImages=0` で文書と別のフォルダへ書き出すと、相対パスの画像はリンク切れになる。

### 6.9 ファイル入出力
- **エンコード判定**：BOM → UTF-8 妥当性検査 → Shift_JIS(CP932) の順。手動指定での再読込も可能。
- **保存**：元のエンコード・BOM 有無・改行コード（CRLF/LF）を保持。新規は INI の既定値（既定 UTF-8 BOM なし / CRLF）。
- **アトミック保存**：同フォルダの一時ファイルへ書込→`ReplaceFileW`。
- **外部変更検知**：開いている各ファイルの更新日時とサイズを 2 秒ごと、およびウィンドウがアクティブになったときに確認する。
  未編集なら自動再読込（`[General] AutoReload`）、編集中または自動再読込が無効なら確認ダイアログ（ウィンドウがアクティブなときだけ表示）。
  「いいえ」なら次の変更まで尋ねない。削除・移動はステータスバーで通知し、タブは残す（保存すれば書き戻す）。
  再読込（`doc.reload`）は変更された範囲だけを置き換えるため、カーソル・スクロール位置が保たれ、元に戻すで戻せる。
  「ファイル > 再読込」で手動でも読み直せる（未保存の変更があれば確認）。判定は `core/file_change`。
- **自動保存**：`[General] AutoSave`（秒、0 で無効、最短 5 秒）。保存済みのファイルで変更のあるタブだけを保存する（無題は対象外）。
  失敗や、文字コードで表せない文字があって欠落する場合は保存せず、ダイアログを出さずにステータスバーに表示する。
- **バックアップ**：`[General] Backup=1` で保存のたびに直前の内容を `<ファイル名>.bak` に残す（`ReplaceFileW` のバックアップ機能）。
- **最近使ったファイル**：開いた／名前を付けて保存したファイルを `[Recent] File1..File10` に新しい順で保持。見つからなくなったものは選んだときに一覧から外す。
- **エンコード指定で再読込**：UTF-8 / UTF-16 LE / UTF-16 BE / Shift_JIS を指定して読み直す（`core::decodeTextAs`。不正なバイト列は U+FFFD）。以後の保存もその文字コード。
- 対応拡張子（既定）：`.md; .markdown; .mdown; .mkd; .txt`（INI で変更可）。

### 6.10 その他編集支援
- Markdown 入力補助：リスト継続、インデント、表の整形（Tab で列移動）、括弧補完、選択範囲の装飾トグル。
- 表の編集（`web/src/editor/table.ts`）：カーソルが GFM の表の中にあるとき、Tab で次のセル、Shift+Tab で前のセルへ移り、そのたびに表全体の列幅をそろえる。表の外、複数の選択、行をまたぐ選択では従来どおりインデントになる。
  - 移った先のセルの中身を選択する（空のセルはカーソルだけ）。区切り行は飛ばす。最後のセルで Tab を押すと空の行を足してその先頭のセルへ移る。先頭のセルで Shift+Tab を押してもそのセルにとどまる。
  - 整形後の形は `| a   | b   |`（外側の `|` を付け、セルの前後に空白 1 つ）。区切り行の配置（`:---` / `:---:` / `---:`）を保ち、セルの中身をその向きに寄せる。列の幅は 3 以上。表のインデントは見出し行に合わせる（リスト項目の中の表）。
  - 列の数は一番多い行に合わせ、足りない行には空のセルを足す（見出しより多いセルも消さない）。`\|` はセルの区切りにしない。
  - 幅はエディタのフォントで文字を測って求める（`0` 何個分か。全角は 2、結合文字は 0）。○ や × のような幅が曖昧な文字も、使っているフォントでの見た目どおりにそろう。測れないときは East Asian Width の Wide / Fullwidth を 2 として数える。
  - 表とみなすのは、`|` を含む行が続き、見出し行と同じセル数の区切り行があるところ。カーソルが見出し行より上（表の直前の段落）にあるときは表の外とする。コードブロック・HTML ブロック・引用の中は表とみなさない（構文木で判定）。`|` を含まない本文の行（GFM では表の行になる）は表の終わりとみなす。
  - 書き換えるのは変わった行だけで、1 回の Tab は 1 回の元に戻すで戻る。調べるのはカーソルの行から上下に続く `|` の行だけなので、大きな文書でも表の外では何もしない。
- 検索・置換（正規表現、大文字小文字、単語単位）。
- プレビュー内検索（`web/src/preview/find.ts`、`find-bar.ts`）：プレビューに表示された文字を探す。置換はしない。
  - 開き方：プレビューをクリックした後（最後に操作したペインがプレビュー）か「プレビューのみ」表示で Ctrl+F。メニューの「編集 > 検索」も同じ判定で、エディタ側なら従来どおり CodeMirror の検索パネルを開く。「置換」は常にエディタ。プレビューで選択した 1 行（200 文字まで）があれば検索語にする。
  - 操作：入力のたびに表示中の位置から下へ最初の一致へ移る。Enter / F3 で次、Shift+Enter / Shift+F3 で前（端で折り返す）、Esc で閉じる。「Aa」で大文字小文字を区別（既定は区別しない）。正規表現・単語単位はない（表示された文章を探す用途のため）。件数は「現在 / 全体」で出す。
  - 対象：ブロックごとの表示テキスト。太字などの要素をまたいだ一致は拾い、段落・リスト項目・表のセルなどをまたいだ一致は拾わない。数式・Mermaid の図・`svg` の中は探さない（描画前後で文字が変わるため）。
  - 強調は CSS Custom Highlight API（`::highlight(rustmd-find)` / `rustmd-find-current`）で行い、プレビューの DOM は変えない（差分適用・書き出し・HTML としてコピーに影響しない）。強調するのは表示範囲の前後 1 画面のブロックだけで、スクロールに合わせて付け直す。
  - 休眠中のブロック（6.4）は Worker の HTML を挿入しない `<template>` で解析して数え、そこへ移るときにセクションを起こしてから位置を合わせる。数える処理と次の一致を探す処理は約 12ms ずつに分け、10MB の文書でも入力を止めない。数え終わるまで件数は「…」。
  - 文書を編集してプレビューが描き直されると、約 150ms 落ち着いてから数え直す。現在の一致は同じソース行の近くに保ち、スクロールはしない。タブを切り替えたときも数え直す。
  - 検索バーは `#preview` の子で、プレビューの中身（`.preview`）には入らない。印刷でも隠す。
- 行番号、折り返し（Alt+Z）、空白文字表示は「表示」メニューで切り替え、`[Editor]` に保存する。現在行ハイライト。
- ズーム（エディタ・プレビュー個別）：Ctrl+Plus / Ctrl+- / Ctrl+0 は最後に操作したペインに、Ctrl+ホイールはポインタの下のペインに効く。
  倍率は 50〜300% の段階で、`[Window] EditorZoom` / `PreviewZoom` に保存する。プレビューの倍率は書き出し HTML には含めない。
- スペルチェックは初版対象外。

---

## 7. 設定（INI）

### 7.1 方針
- ファイル：`<exe dir>\rustmd.ini`、**UTF-8（BOM 有無どちらも可）**。
  `GetPrivateProfileString` は UTF-8 非対応のため、独自の軽量パーサを実装する。
- 書き戻し時はコメント・未知キー・キー順を保持する。
- 存在しない場合は既定値で起動し、終了時に生成（既定値はコメント付きで出力）。
- 「設定の再読込」でアプリ再起動なしに反映（ウィンドウ位置等の一部を除く）。
  「設定ファイルを開く」でタブに開いた `rustmd.ini` を保存した場合も、その場で再読込する。
- ウィンドウ位置・サイズ（`[Window] X/Y/Width/Height/Maximized`）、表示モード、スプリッタ比率、各バーの表示、
  スクロール同期の状態は終了時にアプリが書き戻す。
- 不正値は既定値にフォールバックし、ステータスバーに警告。

### 7.2 セクション構成

| セクション | 内容 |
|---|---|
| `[General]` | 多重起動、セッション復元（`RestoreSession` / `RestoreUntitled`）、外部変更時の自動再読込（`AutoReload`）、自動保存（`AutoSave`）、バックアップ（`Backup`）、ログ（`Log`）、既定エンコード/改行、表示言語（`Language`） |
| `[Window]` | 位置・サイズ・最大化、表示モード、スプリッタ比率、各バー表示 |
| `[Editor]` | フォント、サイズ、行間、タブ幅、折り返し、行番号、空白表示、貼り付けた画像の保存先（`PasteImageFolder`） |
| `[Preview]` | フォント、サイズ、幅、スクロール同期、カスタム CSS |
| `[Theme]` | テーマ名、各色の上書き |
| `[Export]` | 用紙、余白、ヘッダ/フッタ、画像埋め込み、印刷用テーマ |
| `[Keys]` | ショートカット割当 |
| `[WebView]` | Runtime パス、ユーザーデータフォルダ、追加引数 |
| `[Recent]` | 最近使ったファイル |

### 7.3 設定例

```ini
; rustmd 設定ファイル (UTF-8)
[General]
SingleInstance=1
RestoreSession=1
RestoreUntitled=1
AutoReload=1
AutoSave=0              ; 秒。0 で無効（最短 5）
DefaultEncoding=UTF-8   ; UTF-8 / UTF-8-BOM / UTF-16LE / Shift_JIS
DefaultEol=CRLF         ; CRLF / LF
Extensions=.md;.markdown;.mdown;.mkd;.txt

[Window]
ViewMode=Split          ; Split / SplitVertical / EditorOnly / PreviewOnly
SplitRatio=0.5
SidebarWidth=220
ShowSidebar=1
ShowToolbar=1
ShowStatusbar=1

[Editor]
FontFamily=BIZ UDGothic, Consolas, monospace
FontSize=14
LineHeight=1.6
TabSize=4
UseSpaces=1
WordWrap=1
LineNumbers=1
ShowWhitespace=0
PasteImageFolder=images ; 貼り付けた画像の保存先（文書のフォルダからの相対パス）

[Preview]
FontFamily=Yu Gothic UI, Segoe UI, sans-serif
CodeFontFamily=Consolas, monospace
FontSize=16
MaxWidth=900            ; px。0 で無制限
SyncScroll=1
MaxChars=2000000        ; これより長い文書はプレビューしない（文字数）。0 で無制限（6.4）
HighlightCursorLine=1
CustomCss=themes\my.css ; exe からの相対パス可

[Theme]
Name=Dark               ; Light / Dark / System / themes\*.ini のファイル名
; 個別上書き（#RRGGBB）
EditorBackground=#1E1E1E
EditorForeground=#D4D4D4
EditorSelection=#264F78
EditorCursor=#AEAFAD
SyntaxHeading=#569CD6
SyntaxEmphasis=#CE9178
SyntaxCode=#D7BA7D
SyntaxLink=#4EC9B0
PreviewBackground=#1E1E1E
PreviewForeground=#E0E0E0
PreviewLink=#3794FF
UiBackground=#252526
UiForeground=#CCCCCC
Accent=#0078D4

[Export]
PaperSize=A4
Orientation=Portrait
Margin=15,15,15,15      ; mm 上,右,下,左
HeaderFooter=1
EmbedImages=1
EmbedFonts=1
PrintTheme=Light        ; Light / Current

[Keys]
; コマンド名=キー（複数は | 区切り、空で無効化）
FileSave=Ctrl+S
Bold=Ctrl+B
ToggleSidebar=Ctrl+Shift+B

[WebView]
RuntimePath=            ; 空: Evergreen。Fixed Version 使用時はフォルダを指定
UserDataFolder=rustmd.data\WebView2
```

- テーマは `themes\*.ini`（色定義）と `themes\*.css`（プレビュー用 CSS）を追加することで拡張可能。
  - テーマファイルは `[Theme]` 節に `Base=Light|Dark`（元にする組み込みテーマ）と変えたい色だけを書く（例：`themes\Sepia.ini`）。
  - 適用順は「組み込みテーマ → テーマファイル → rustmd.ini の `[Theme]` の色指定」。`[Preview] CustomCss` は最後に追加される。
  - `Name=System` は Windows の「アプリモード」（ライト/ダーク）に従い、Windows 側の切り替えにも追従する。
  - 不明なキー・不正な色・存在しないテーマ名はステータスバーに警告を出して無視する。
- 色は Rust 側（ツールバー・タブ・サイドバー・ステータスバー、タイトルバーのダークモード `DwmSetWindowAttribute`）と
  JS 側（CSS 変数）の両方に適用する。
- メニューはダーク系テーマのときだけダーク表示にする。Windows が公開している手段はないため、未公開の手段を使う：
  メニューバーは `WM_UAHDRAWMENU` / `WM_UAHDRAWMENUITEM` でテーマ色（背景・文字・ホバー）を使って自前で描き、
  ドロップダウンと右クリックメニューは uxtheme の `SetPreferredAppMode`（序数 135、Windows 10 1903 以降）でダークに切り替える。
  使えない環境ではシステムの色のまま。ライト系テーマではシステム標準の描画。実装は `src-win/src/dark_menu.rs`。

---

## 8. ショートカットキー

### 8.1 方式
- すべての操作を `CommandRegistry` にコマンド名で登録し、メニュー・ツールバー・ショートカットが共通で呼ぶ。
- WebView2 にフォーカスがある間のキーは、`ICoreWebView2Controller::AcceleratorKeyPressed` で
  Rust 側が先に判定し、登録済みアプリコマンドなら処理して `Handled=TRUE` とする。
  エディタ固有操作（カーソル移動・Undo 等）は CodeMirror 側で処理する。
- `[Keys]` のコマンド名は `FileSave`、`Bold`、`ViewSplit` など（一覧は `crates/core/src/keymap.rs`）。
  指定したコマンドの既定キーは置き換えられ、同じキーを複数のコマンドに割り当てた場合は後の行が有効になる。
- `[Keys]` で上書き可能。2 ストローク（例 `Ctrl+K, Ctrl+O`）は将来対応。
- 「ヘルプ > ショートカット一覧」で現在の割当を表示する（`src-win/src/shortcuts_dialog.rs`）。全コマンドを登録順に、操作名・キー（`[Keys]` を反映したもの全部）・`[Keys]` での名前の 3 列で並べる。元に戻す・やり直し・検索・すべて選択は CodeMirror が自分で受けるキー（Ctrl+Z など、`editor_builtin_keys`）も出す。ただしそのキーを `[Keys]` で別のコマンドに割り当てたときは出さない。

### 8.2 既定割当（抜粋）

| 分類 | 操作 | 既定キー |
|---|---|---|
| ファイル | 新規 / 開く / 保存 / 名前を付けて保存 | Ctrl+N / Ctrl+O / Ctrl+S / Ctrl+Shift+S |
| | すべて保存 / 印刷 / PDF エクスポート | Ctrl+Alt+S / Ctrl+P / Ctrl+Shift+E |
| タブ | 閉じる / 閉じたタブを再度開く | Ctrl+W / Ctrl+Shift+T |
| | 次 / 前のタブ / n 番目 | Ctrl+Tab / Ctrl+Shift+Tab / Alt+1〜9 |
| 編集 | 検索 / 置換 / 次を検索 / 行へ移動 | Ctrl+F / Ctrl+H / F3 / Ctrl+G（プレビューでは Ctrl+F / F3 がプレビュー内検索、6.10） |
| 書式 | 太字 / 斜体 / 取消線 / インラインコード | Ctrl+B / Ctrl+I / Ctrl+Shift+X / Ctrl+` |
| | 見出し H1〜H6 / リンク / 画像 | Ctrl+Alt+1〜6 / Ctrl+K / Ctrl+Shift+I |
| 表示 | 2 画面左右 / 上下 / エディタのみ / プレビューのみ | Ctrl+1 / Ctrl+2 / Ctrl+3 / Ctrl+4 |
| | サイドバー / スクロール同期 | Ctrl+Shift+B / Ctrl+Shift+Y |
| | ズーム拡大 / 縮小 / 既定 | Ctrl++ / Ctrl+- / Ctrl+0 |
| | 全画面 | F11 |

---

## 9. Rust ⇔ JS インタフェース（Bridge）

### 9.1 形式
- `chrome.webview.postMessage` / `PostWebMessageAsJson` による JSON。
- 要求/応答は `id` で対応付け。通知は `id` なし。

```json
{ "type": "request", "id": 42, "method": "file.save", "params": { "tabId": 3, "text": "..." } }
{ "type": "response", "id": 42, "result": { "ok": true } }
{ "type": "event", "method": "outline.changed", "params": { "tabId": 3, "items": [ ... ] } }
```

### 9.2 主なメッセージ

| 方向 | メソッド | 内容 |
|---|---|---|
| Rust→JS | `config.apply` | テーマ・フォント・エディタ設定・キーマップ |
| Rust→JS | `doc.open` | タブ ID、テキスト、ベース URL、カーソル位置、`scroll`（先頭に表示する行）、`dirty`（復元した無題タブ）。`activate: false` で裏で開く |
| Rust→JS | `doc.reload` | 外部で変更されたファイルの内容（`tabId`, `text`）。変更範囲だけを置き換え、未変更の基準も更新する |
| Rust→JS | `session.get`（要求） | 終了時のタブ位置。`withText` に挙げたタブは本文も返す。応答 `{ tabs: [{ tabId, cursor, scroll, text? }] }` |
| Rust→JS | `doc.activate` / `doc.close` | タブ切替・破棄 |
| Rust→JS | `editor.command` | 太字化・見出し・検索等の編集コマンド実行（`name` は `[Keys]` と同じコマンド名） |
| Rust→JS | `editor.insert` | アクティブタブのカーソル位置へテキスト挿入（ドロップされたファイルのリンク） |
| Rust→JS | `view.setMode` | 表示モード変更 |
| Rust→JS | `outline.jump` | 見出しへスクロール（`tabId`, `line`） |
| Rust→JS | `export.getHtml`（要求） | エクスポート用 HTML。`title`, `theme`, `images`, `fonts`, `page`（`@page`）, `fragment`。応答 `{ html }`（`fragment` 時は `{ html, text }`） |
| Rust→JS | `doc.baseUrl` | 相対パスの解決基準（無題文書を保存したとき） |
| JS→Rust | `app.ready` | 初期化完了 |
| JS→Rust | `doc.changed` | 更新フラグ変化（テキスト本体は送らない） |
| Rust→JS | `doc.getText`（要求） | 保存時にテキスト取得。JS は `{ tabId, text }` を応答する |
| Rust→JS | `doc.saved` | 保存完了。JS は現在の内容を「未変更」の基準にする |
| JS→Rust | `status.update` | 行・列・選択・文字数・`rev`（タブの変更回数。スナップショット要否の判定用）（カーソル移動・選択変更時） |
| JS→Rust | `render.done` | プレビュー反映完了（`tabId`, `seq`, `renderMs`）。ステータスバーの描画時間表示と自動テストの計測に使用 |
| JS→Rust | `outline.changed` | 見出し一覧（`items: [{ level, text, line }]`。変化したときだけ全体） |
| JS→Rust | `outline.current` | カーソル位置の見出しの番号（`index`、無ければ -1） |
| JS→Rust | `drop.files` | ドロップされたファイル（`File` オブジェクト添付、`shift`, `onEditor`） |
| JS→Rust | `paste.image` | 貼り付けられた画像（`tabId`, `images`: base64 の配列）。Rust が保存して `editor.insert` でリンクを返す（6.6） |
| JS→Rust | `view.zoomChanged` | ズーム倍率の変化（`editor`, `preview`、%）。INI に保存 |
| JS→Rust | `view.splitChanged` | スプリッタ操作後の比率（INI に保存） |
| JS→Rust | `link.open` | 外部リンク（既定ブラウザで開く）／ `.md` リンク（タブで開く） |

> 大きなテキストの転送は保存時・オープン時のみに限定し、入力毎の転送は行わない（追従性確保）。

---

## 10. セキュリティ

| 項目 | 対策 |
|---|---|
| プレビュー内の任意 HTML/スクリプト | DOMPurify でサニタイズ。`<script>`・イベント属性を除去 |
| ナビゲーション | `NavigationStarting` で `app.rustmd` 以外への遷移を拒否。外部リンクは既定ブラウザで開く |
| ローカルファイルアクセス | 文書フォルダ配下のみ配信。`..` を含むパスや外部フォルダは拒否 |
| CSP | `web/src/index.html` の meta で `default-src 'self'; script-src 'self' blob:; img-src * data: blob:; connect-src 'self' https://doc.rustmd` 等。`connect-src` の `doc.rustmd` は、書き出しと「HTML としてコピー」で文書フォルダの画像を data URL に埋め込むための `fetch` に要る（リモート画像は取得せず、URL のまま残す） |
| 開発者ツール等 | リリースビルドで DevTools・既定コンテキストメニュー・ステータスバー・ズーム（独自実装に置換）を無効化 |
| 外部通信 | 既定で行わない（リモート画像の表示は設定で許可/拒否） |

---

## 11. エラー処理・ログ
- WebView2 Runtime 不在：起動時に検出し、ダウンロード先 URL と Fixed Version の案内を表示。
- WebView2 プロセスクラッシュ（`ProcessFailed` のブラウザ／描画プロセス終了・応答なし）：WebView を作り直し、全タブを開き直す。
  未保存のタブは、Rust 側が 5 秒ごとに取得するスナップショット（`status.update` の `rev` が変わったタブだけ `doc.getText` で取得。100 万文字を超える文書は 30 秒ごと）から復元する。
  スナップショットのない未保存タブはファイルの内容で開き直し、ステータスバーで知らせる。1 分間に 3 回を超えて落ちた場合は再生成を中止する。
- ファイル読み書き失敗：メッセージダイアログで理由を表示、編集内容は保持。
- ログ：`rustmd.data\rustmd.log`（既定 OFF、`[General] Log=1` で有効化）。エラーダイアログの内容、WebView2 の初期化失敗・異常終了、
  受け付けなかった Bridge メッセージ、自動保存やセッション保存の失敗を時刻付きで記録する。1MB を超えたら起動時に `.old` へ移す。

---

## 12. ビルド・配布

### 12.1 ディレクトリ構成

```
rustmd/
├─ Cargo.toml        workspace（crates/core, src-win）。版はここと web/package.json
├─ .cargo/config.toml  Windows MSVC ターゲットに +crt-static
├─ crates/core/      rustmd-core：OS 非依存ロジック（Linux でもテスト可。tests/ に単体テスト）
├─ src-win/          rustmd.exe：Win32 / WebView2 依存（app, ui, webhost, export）
│  ├─ build.rs       Web 資産のビルド・圧縮・RCDATA 列挙、.rc のコンパイル
│  ├─ src/           Rust ソース（C++ 版の src/win/*.cpp と 1 対 1）
│  └─ resources/     .rc（日英）, resource.h, command_ids.h, アイコン, マニフェスト, WebView2 SDK のライセンス
├─ web/              TypeScript ソース, package.json（C++ 版と同じ）
│  └─ src/ editor/ preview/ worker/ ext/ theme/
├─ themes/           同梱テーマ
├─ docs/             設計書、要件の出典（handoff.md）
├─ tests/fixtures/   サンプル文書
├─ tools/            開発用スクリプト
└─ .claude/skills/   テスト手順スキル（test-core, test-web, check-preview, ci-windows）
```

### 12.2 ビルド手順（概要）
1. `web/` で `npm ci && npm run build` → `web/dist/`（minify 済みバンドル）。Windows 本体のビルドでは `src-win/build.rs` がこれを受け持つ（`RUSTMD_WEB_BUILD=0` で止められる）。`npm ci` は `package-lock.json` の SHA-1 が `node_modules/.lock-hash` と違うときだけ実行し（test-web スキルと同じ印）、`npm run build` は `dist/main.js` が `web/src` などより古いときに実行する。`web/` を直して `cargo build` だけを実行しても、古い `dist/` が埋め込まれることはない（`build.rs` は `web/src` と `web/dist` の変更で再実行される）
2. `build.rs` が `web/dist/` の全ファイルを `.rc` の RCDATA として列挙し（`OUT_DIR/assets.rc`）、Rust 側の対応表（`OUT_DIR/assets_table.rs`）を作り、`resources/rustmd.rc`・ライセンス・マニフェストとまとめて rc.exe でコンパイルする（`embed-resource`）
   - 通常のコマンドプロンプトからは `build.cmd`（cargo が MSVC のリンカを、`embed-resource` が Windows SDK の rc.exe を探すので、開発者コマンドプロンプトは要らない）。`build.cmd --test` はテストまで実行し、CI もこれを使う。`build.cmd --arch arm64` は x64 の PC で ARM64 版をクロスビルドする（`aarch64-pc-windows-msvc`、「ARM64 用 C++ ビルドツール」が必要。WebView2 の静的ローダーは `webview2-com-sys` がアーキテクチャに合わせて選ぶ）。CI は `windows-arm64` ジョブでビルドし、PE ヘッダが ARM64 であることを確かめる（ARM64 のテストと計測は ARM64 の実機が必要なため行わない）
3. `--release`（`opt-level = 3`、LTO、`codegen-units = 1`、`panic = "abort"`）、`+crt-static` でビルド → `target/<triple>/release/rustmd.exe` 単体
4. GitHub Actions の `ci` ワークフローで、Web（型チェック・lint・vitest とカバレッジ）、コア（Linux、fmt・clippy・テスト、Windows ターゲットでの clippy、ライセンス表記の確認）、Windows 本体（`build.cmd --test`）を並列に検証する。npm、`node_modules`、cargo のキャッシュは `actions/cache` で再利用する。Windows の実行時間が 2 倍に数えられる非公開リポジトリのため、PR では Linux のジョブ（`pr-title`・`web`・`core` と lint の `prettier`・`actionlint`）だけを走らせ、Windows のジョブ（`windows`・`windows-arm64`・`perf-large`、lint の `powershell-5`）は main への push、タグ（`release` が `ci` を呼ぶ）、手動実行のときに走らせる。push 前の確認は `just ci`（リポジトリ直下の `justfile`。CI の Linux ジョブと同じ検査）で行い、依存を変えたら `just notices` でライセンス表記を作り直す
5. `v<版>` タグの push で `release` ワークフローが `ci` を呼び、`rustmd.exe` を GitHub Release に公開する（12.3）

### 12.3 配布物

配布物は **`rustmd.exe` 1 ファイル**とする（zip にまとめない。インストーラも作らない）。Web 資産は RCDATA、CRT は `+crt-static`、WebView2 Loader は静的リンクなので exe 単体で動作する。リリースには次を添付する。

| ファイル | 内容 |
|---|---|
| `rustmd.exe` | 本体（x64） |
| `rustmd-arm64.exe` | 本体（ARM64。Snapdragon などの Windows on ARM 用） |
| `*.sha256` | チェックサム |
| `THIRD-PARTY-NOTICES.txt` | 第三者ライセンス表示 |
| `WebView2-LICENSE.txt` | WebView2 SDK のライセンス原文 |

exe にはコード署名をしない。初回起動時に SmartScreen の警告が出ることがあるため、README に「詳細情報 → 実行」で起動できることと、`*.sha256` で確かめる方法を書く。

`rustmd.ini.sample` と `themes/` はリポジトリから入手する。`rustmd.ini` が無いときは、既定値のテンプレート（コメント付き）を終了時に exe と同じフォルダへ書き出す（7 章）。

- 本体は MIT License。
- exe には第三者ライブラリ（CodeMirror, markdown-it, KaTeX, Mermaid, DOMPurify, highlight.js, windows / webview2-com / serde_json などのクレート, WebView2 SDK 等）を埋め込むため、
  各ライセンスの著作権表示を `THIRD-PARTY-NOTICES.txt` にまとめて同梱する。npm 依存分は `web/tools/notices.mjs`、Rust のクレート分は `tools/rust-notices.py`（`cargo metadata` から exe にリンクされるクレートを集める。手続き的マクロなどビルド時だけのものは除く）で生成し、WebView2 SDK の項は手書きで管理する。CI は両方の生成結果と差がないことを確かめる。
- `THIRD-PARTY-NOTICES.txt` と WebView2 SDK のライセンス原文は exe に RCDATA（900, 901）として埋め込む。「ヘルプ > バージョン情報」のボタンで両者をつないだテキストをデータフォルダ（`rustmd.data`）に書き出し、既定のアプリで開く。exe 単体で配布してもライセンス表記を表示できる。
- GPL 等のコピーレフト系ライセンスの依存は追加しない。
- Web 資産のうち js / css / html は、Windows の圧縮 API（`cabinet.dll`）で圧縮して埋め込む（`tools/pack-assets.ps1`）。ページが要求したときに exe が同じ API で展開して返す。起動時に読むものは展開の速い XPRESS_HUFF、初回利用時に読む `mermaid.js` / `katex.js` / `vim.js` は縮む LZMS を使う。追加のライブラリは要らず、exe は約 5.8 MB から約 2.8 MB になる。フォント（woff2）は圧縮済みなのでそのまま埋め込む。
  WebView2 は `WebResourceRequested` の応答に付けた `Content-Encoding` を展開しないため、ヘッダーでの圧縮配信は使えない。

---

- **配布物の作成**：CI（`.github/workflows/ci.yml` の windows ジョブ）が上記のファイルをアーティファクト `rustmd-<版>-win-x64` として毎回作る。
  リリースはタグの push でだけ行う。`Cargo.toml` の `[workspace.package] version` と `web/package.json` の `version` を上げて main にマージしたあと、そのコミットに `v<版>` タグを付けて push すると、`release` ワークフローがリリースを作り、x64 と ARM64 の exe、チェックサム、ライセンス原文を添付して公開する。版を上げてマージしただけではリリースしない。
  タグと 2 つの版が一致しないと失敗する。同じ版のリリースが既にあれば、そこへ添付する（再実行は Actions 画面から ref にタグを選んで手動実行する）。
- ローカルでは `build.cmd`（Web 資産と exe をビルド）を使う。
- アプリのアイコン（`src-win/resources/app.ico`）は `tools/make_icon.py` で生成する。

## 13. テスト方針

| 種別 | 内容 |
|---|---|
| 単体（Rust、`crates/core`） | INI パーサ、エンコード判定/変換、キー文字列解析、パス検証 |
| 単体（Web） | Markdown 変換（数式・図・拡張記法）、ブロック差分、行マップ |
| 結合 | Bridge 経由のオープン/保存/タブ切替/エクスポート |
| 性能 | 6.4 の目標値を計測するベンチマーク（大容量サンプル文書） |
| 手動 | 日本語 IME 入力、高 DPI（100〜200%）、マルチモニタ、ダークモード、印刷 |

---

## 14. 開発フェーズ（案）

| フェーズ | 内容 |
|---|---|
| M1 骨格（実装済み） | ウィンドウ、WebView2 ホスト、資産埋め込み、CodeMirror＋プレビュー（単一文書）、開く/保存 |
| M2 基本機能（実装済み） | タブ、ツールバー、ステータスバー、INI、ショートカット、D&D、スクロール同期 |
| M3 表現力（実装済み） | KaTeX、Mermaid、ハイライト、アウトラインサイドバー、テーマ |
| M4 出力（実装済み） | HTML/PDF エクスポート、印刷 |
| M5 仕上げ（実装済み） | セッション復元、外部変更検知、設定ダイアログ、性能確認、配布パッケージ |
| M6 使い勝手（実装済み） | 最近使ったファイル、エンコード指定で再読込、自動保存とバックアップ、WebView2 異常終了からの復帰、ファイル関連付け |
| M7 表示（実装済み） | ズーム、空白文字表示・行番号・折り返しの切替、サイドバーの絞り込みと表示レベル、エクスポートダイアログ、ログ出力 |

M7 以降に追加：メニューバーとドロップダウンのダーク表示（7.3 章のテーマの項）、印刷プレビュー（6.8 章）。

Rust 版：上の M1〜M7 を C++ 版から移植した（3.5）。Linux では `crates/core` のテスト、`web/` の test-web・check-preview、`src-win` の Windows ターゲットでの型検査が通ることに加え、xwin で取得した MSVC の CRT と Windows SDK、llvm-rc、lld-link で x64・ARM64 の exe をリンクできること（依存 DLL は OS 標準だけで WebView2Loader.dll と VC++ ランタイムを含まない、リソースがそろう）を確かめた（test-core スキルの「Windows 向けのリンク」）。Windows CI（PR #1、windows-latest）では `build.cmd --test` が通り、exe が起動して WebView2 がページを読み込み、文書の描画（`first.render`）まで届いた。計測値（初回の CI。main の基準値はまだない）：

| 文書 | 起動 ms | 初回描画 ms | 編集可能 ms | 最長停止 ms | Private MB | 最小化時 Private MB |
|---|---:|---:|---:|---:|---:|---:|
| basic | 6030 | 6574 | 484 | 484 | 118.4 | 117.5 |
| 1MB | 1698 | 3021 | 71 | 102 | 290.6 | 290.8 |
| 10MB（`MaxChars=0`） | 6371 | 11804 | 232 | 284 | 1092.6 | 414.7 |

basic は最初の計測で、WebView2 のプロファイルの作成を含む。画面の見た目・操作・IME・印刷・PDF は実機で確かめる必要がある。

移植後の Windows CI で見つけて直した言語の違いによる不具合：空の文字列を `DrawTextW` に渡したとき、空の Rust スライスの実在しない番地（0x2）を読ませて起動直後に落ちていた（3.5）。原因はログの例外記録（`[General] Log=1` のときアクセス違反などのスタックを書く。`log.rs`）で特定した。

実機の確認（2026-12-12）で見つけて直した不具合：タブを切り替えると、前のタブのスクロール位置が次のタブに持ち込まれ、切り替えるたびに位置がずれた（一度もスクロールしていないタブが途中から表示される、文書の末尾まで飛ぶ、など）。C++ 版から引き継いだもので、閉じたタブの開き直しとは関係ない。エディタは切り替えのとき `setState` の後に保存しておいた `scrollTop` を書き込んでいたが、CodeMirror が同じ計測の中で前のタブの位置を基準にした補正（スクロールアンカー）で上書きし、スクロール同期がプレビューもその位置へ動かしていた。切り替えでは `EditorView.scrollSnapshot()` を保存して戻す（`editor.ts`）。

表示言語：日本語（既定）と英語。`[General] Language=ja|en`（設定ダイアログの「言語 / Language」）で選び、次回の起動から反映する。英語の文字列とダイアログは `src-win/resources/rustmd_en.rc`（`LANGUAGE LANG_ENGLISH`）にあり、起動時に `SetThreadUILanguage` で使うリソースを選ぶ。ページ側（検索パネルなど）は `config.apply` の `language` で同じ言語にする（起動時の言語を送るので、ネイティブとページの言語は常に一致する）。

vi モード：「表示 > vi モード」（`[Editor] ViMode`）で CodeMirror に vi のキー操作（`@replit/codemirror-vim`）を加える。ライブラリは `dist/vim.js` に分け、オンにしたときに初めて読み込む（オフのままなら起動時間とメモリに影響しない）。`dist/vim.js` は本体と同じ CodeMirror のモジュールを使う必要があるため、`build.mjs` の `shared-codemirror` プラグインが `@codemirror/*` の import を `src/editor/cm-shared.ts` が公開する本体側のモジュールに差し替える。


### 既知の制限・未実装の候補

既知の制限（意図したもの）：
- 文書フォルダより上（`../`）の画像は表示しない（10 章）。
- 設定ダイアログに `[General] Log` と `[Export] ShowDialog` の項目はない（INI で変える）。
- 関連付けは HKCU の「プログラムから開く」に候補を足すだけで、既定のアプリは変えない。exe を移動したら登録し直す。
- メニューバーのダーク表示は未公開 API を使う（`src-win/src/dark_menu.rs`、7.3）。
- WebView2 SDK の版は `webview2-com-sys` の版で決まる（`Cargo.lock` で固定）。上げたら `tools/rust-notices.py` で表記を作り直す。

未実装の候補（性能、6.4）：
- 10MB の文書の残りのメモリ（Private 合計約 920〜950MB）の約半分は、開いたときの解析で Worker のヒープに残ったゴミ。手元の実機（2026-12-12、CDP で計測、脚注のない 10MB の文書、起動 30 秒後）で Private 合計約 915MB、Worker のヒープの使用量 259MB。Worker で GC すると使用量は 32MB、Private 合計は約 425MB になる。ページのヒープ（約 117MB）はほぼ生きているデータ（休眠中のブロックの HTML 文字列など）で、GC しても変わらない。DOM は約 28 万ノードで、起きているブロックは約 27 万のうち 256 だけ。Worker は解析を終えると何も割り当てないため、V8 の大きな GC が走らず、ゴミが残り続ける。最小化すると約 415MB に下がるのは `SetIsVisible(false)` でレンダラーが背面扱いになるためで、表示したまま `MemoryUsageTargetLevel` を LOW にしても下がらなかった（1 秒後に NORMAL に戻す試作で確かめた）。CDP のメモリ圧迫の通知（`Memory.simulatePressureNotification`）では下がる。重い解析の後で Worker を作り直し、解析済みの文書を `MessageChannel` で新しい Worker に引き継いで古い Worker を終了する試作（ブランチ `claude/worker-recycle`、2026-12-12）では、入れ替えは起動約 12 秒後に済んでいたのに、CI の `perf-large` で Private 合計は約 1,094MB から約 1,025MB（約 4%）にしか減らず、採用しなかった。Worker を終了しても、そのヒープの分がプロセスから返されないとみられる。
- CI で最長停止が 1.5 秒になった回がある。手元の実機（Ryzen 5 4600H、2026-12-12）では 10MB の文書で 3 回とも 161〜178ms で、再現しない。`perf-large` が main の値と比べるので、再発すれば分かる。

解決済み：脚注のない 10MB の文書で、プレビュー完了が分割解析の変更前より約 0.1 秒遅かった。脚注・リンク参照の定義（`]:`）も脚注の参照もない文書まで、定義を集めるための汎用の経路（ブロックの解析とインラインの解析を分け、トークン列を詰め替えて、最後に全文からキーを作る）を通っていたため。そうした文書は片ごとに `parseDoc` を呼ぶ以前の経路に戻した（`parsePlainSlices`）。手元の実機（main と交互に 8 回ずつ）で `doc.open` からプレビュー完了までが平均約 4.33 秒から約 4.20 秒に、Node での Worker の解析（初回、5 回ずつ）が約 5.25 秒から約 5.05 秒になった。メモリは変わらない。

---

## 15. 決定事項

2026-11-16 に以下のとおり決定した（旧「未決事項」）。

| No | 事項 | 決定 |
|---|---|---|
| Q1 | エディタ実装 | CodeMirror 6（WebView2 内） |
| Q2 | 新規ファイルの既定エンコード・改行コード | UTF-8（BOM なし）/ CRLF |
| Q3 | 多重起動時の挙動 | 既存ウィンドウのタブで開く（`[General] SingleInstance` で切替） |
| Q4 | 図の対応範囲 | 初版は Mermaid のみ（PlantUML は対象外） |
| Q5 | UI 言語 | 日本語（既定）と英語。文字列は日英のリソースに置く |
| Q6 | 対象アーキテクチャ | 初版は x64 のみ |
| Q7 | WebView2 Runtime 未導入環境 | 案内表示＋Fixed Version 利用手順をドキュメント化 |

Rust 版での決定：

| 日付 | 決定 | 理由 |
|---|---|---|
| 2026-11-29 | 初期化時の Tauri v2 による設計（UI をすべて Web 側に置く案）をやめ、C++ 版 mdview をそのまま移植する。Win32 の外枠と WebView2 1 つの構成、Bridge の形式、`web/` は C++ 版と同じにし、言語の違いで要る変更だけを加える（3.5） | 動いている実装と設計を引き継ぎ、作り直しの手戻りを避ける |
| 2026-11-29 | Win32 / WebView2 は `windows` と `webview2-com` クレート、ローダーは `WebView2LoaderStatic.lib` を自前の宣言で静的リンクする | DLL を増やさない（3.3）。`webview2-com-sys` のローダー宣言は DLL の import のため |
| 2026-11-29 | ビルドは cargo の `build.rs` に CMake の役を移す。Linux の開発コンテナでは Windows ターゲットの clippy で型検査し、実行は Windows CI で確かめる | Linux では exe を実行できない |
| 2026-11-30 | Linux からも xwin（MSVC の CRT と Windows SDK）＋llvm-rc＋lld-link で exe をリンクできるようにする（`RUSTMD_XWIN_SDK`）。静的 WebView2 ローダーは C++ 標準ライブラリを要るので libcpmt を明示的にリンクする | Windows CI の回数を抑えつつ、リンクとリソースの誤りを手元で見つける |
| 2026-12-12 | C++ 版にも無かった「閉じたタブを開き直す」（Ctrl+Shift+T）と「ヘルプ > ショートカット一覧」を v0.4.0 で加える（6.2、8.1） | 1.2 と 8.2 の仕様にあり、移植の確認（2026-12-12）で両版とも未実装と分かったため |
| 2026-12-12 | プレビューにも検索を付ける。エディタの CodeMirror の検索とは別の検索バーにし、Ctrl+F は最後に操作したペインで振り分ける。強調は CSS Custom Highlight API で付け、プレビューの DOM は変えない（6.10） | プレビューのみの表示や長い文書を読むときに探せなかった（WebView2 のブラウザーの Ctrl+F は無効にしている）。DOM を変えないので差分適用・休眠・書き出しと干渉しない |
| 2026-12-12 | クリップボードの画像の貼り付けを加える。保存先は文書のフォルダの下の `images`（`[Editor] PasteImageFolder` で変更、文書フォルダの外は不可）、名前は `image-日時.png`、無題文書では保存を案内して何もしない。テキストも持つクリップボードはテキストとして貼る（6.6） | Typora・Obsidian・VS Code などと同じく文書の近くに保存して相対リンクにするのが一般的で、プレビューが文書フォルダの中しか表示しないことにも合う。無題文書の一時フォルダに置くと保存後にリンクが壊れる |
| 2026-12-13 | 表の編集は Tab / Shift+Tab でのセル移動と、そのたびの表全体の整形にする。列の幅はエディタのフォントで文字を測ってそろえる（6.10） | 設計書 6.10 の「表の整形（Tab で列移動）」の実装。VS Code の Markdown All in One などと同じ操作。既定のフォント（BIZ UDゴシック）は ○ や × を全角で描くので、文字の種類だけで幅を決めると日本語の表がそろわない |
| 2026-12-12 | GitHub Actions の Windows のジョブは PR では走らせず、main への push・タグ・手動実行のときだけ走らせる。push 前の確認は `justfile`（`just ci`）にまとめ、push 時に自動で走らせる仕組み（lefthook など）は入れない | 非公開リポジトリでは Windows の実行時間が 2 倍に数えられる。main で性能の基準値は保存し続ける |
| 2026-11-30 | アプリ名を mdview から rustmd に変える。exe・設定ファイル・データフォルダ・関連付けの ProgID・内部の仮想ホスト（`app.rustmd` など）・クレート名もそろえる。`mdview.ini` / `mdview.data` は読まない | C++ 版 mdview と区別するため。移行処理は持たず、コードを単純に保つ |

## 16. 実装上の構成ルール（テスト容易性）

- OS 非依存のロジック（INI パーサ、エンコード判定、キー文字列解析、パス検証、セッション JSON 等）は
  `crates/core/` に置き、`windows` クレートに依存しない。Linux 上でも `cargo test` を実行できるようにする。
- Win32 / WebView2 依存コードは `src-win/` に置き、`crates/core/` のトレイト（`LegacyCodec` など）を実装する。`src-win` のモジュールは `#[cfg(windows)]`。Linux では `cargo clippy -p rustmd --target x86_64-pc-windows-msvc` で型検査する。
- Web 側は `chrome.webview` への依存を `bridge.ts` に閉じ込め、テスト時はモックに差し替えてヘッドレス Chromium で動作確認できるようにする。
