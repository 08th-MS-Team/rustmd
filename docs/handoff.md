# rustmd（Rust 版）ハンドオフ

> **【出典。更新しない】** 実装は Tauri ではなく Win32 + WebView2、名前は rustmd。Tauri 前提の章・`src-tauri`・`e2e-linux` は今と違う（当時の案の名前は rustmd に置き換えた）。仕様の正は `docs/basic-design.md`。

空のリポジトリから、Windows 向けのポータブルな Markdown エディタ **rustmd** を Rust で作る。
現行版（C++20 + Win32 + WebView2）は M7 まで実装済みで、要件・性能目標・実装で分かった落とし穴はこの文書にまとめた。
**現行版の設計を忠実に再現する必要はない。下の要件を満たせばよい。**

- 応答・設計書・コミットメッセージの本文は日本語。コード中の識別子とコメントは英語。
- この文書を元に、最初に `docs/basic-design.md`（設計書）と `CLAUDE.md`（作業ガイド）を書き起こしてから着手すること。

---

## 1. 要件

### 1.1 機能要件
| ID | 要件 |
|---|---|
| R01 | エディタとプレビューの 2 画面を同時に表示する（左右／上下／エディタのみ／プレビューのみ） |
| R02 | 軽く、入力への追従性が高いこと（1.3 の性能目標） |
| R03 | Rust + WebView2 の Windows ネイティブアプリ（Windows 10 1809 以降 / 11、x64 と ARM64） |
| R04 | インストール不要。exe 1 ファイルで動き、レジストリに書き込まない（ファイル関連付けを明示的に実行したときだけ HKCU に書く） |
| R05 | 設定は exe と同じフォルダの INI（`rustmd.ini`、UTF-8） |
| R06 | 配色とフォントを設定できる（テーマ：Light / Dark / System / 追加テーマファイル） |
| R07 | ショートカットキーを INI で変更できる |
| R08 | タブで複数の文書を開く |
| R09 | ツールバーとステータスバー |
| R10 | ドラッグ＆ドロップ（ファイルを開く、画像やファイルへのリンクを挿入、タブの並べ替え） |
| R11 | 見出しの一覧（アウトライン）をサイドバーに表示する |
| R12 | 数式（KaTeX）と図（Mermaid）の表示 |
| R13 | 印刷、HTML / PDF への書き出し |

対象外：Markdown 以外の形式、クラウド同期・共同編集、プラグイン機構、macOS / Linux 向けの配布、スペルチェック、PlantUML。

### 1.2 機能の詳細（現行版で実装済みの水準。原則として満たす）
**編集**
- エディタは CodeMirror 6。タブごとに `EditorState`（元に戻す履歴を含む）を持ち、1 つの `EditorView` で差し替えて表示する。
- Markdown の入力補助：リストの継続、インデント、表の整形（Tab で列移動）、括弧の補完、選択範囲の装飾トグル（太字・斜体・取消線・コード）、見出し H1〜H6、リンク、画像、表、コードブロック、数式ブロック、Mermaid 図、水平線、日付の挿入。
- 検索・置換（正規表現、大文字小文字の区別、単語単位）、行へ移動。
- 行番号、折り返し、空白文字の表示を切り替えられ、INI に保存する。現在行をハイライトする。
- vi モード（`@replit/codemirror-vim`。オンにしたときに初めて読み込む）。
- ズームはエディタとプレビューで別々に 50〜300%。Ctrl+Plus / Ctrl+- / Ctrl+0 は最後に操作した側に、Ctrl+ホイールはポインタの下の側に効く。

**プレビュー**
- markdown-it に次のプラグインを入れる：GFM の表、タスクリスト、脚注、取消線、自動リンク、定義リスト、フロントマター（表示しない）、アラート（`> [!NOTE]` など）、見出し ID。
- コードは highlight.js でハイライトする（主要な 26 言語程度）。
- 数式は `$...$`、`$$...$$`、` ```math `。`$5 と $10` は数式にしない（閉じの `$` の直後が数字なら閉じとみなさない）。エラーは赤字でソースを出し、メッセージはツールチップに出す。
- Mermaid は flowchart、sequence、class、state、ER、gantt、pie など。テーマに連動させる。
- スクロール同期（双方向、オン／オフ可）。カーソル行に対応する要素を薄くハイライトする。プレビューをダブルクリックすると該当するソース行へ移る。
- タスクリストのチェックボックスをクリックすると、元の文書の `[ ]` と `[x]` を入れ替える（元に戻すで取り消せる）。
- ローカル画像は文書フォルダの配下だけを表示する（2.4）。
- **大きな文書はプレビューしない**：`[Preview] MaxChars`（既定 200 万文字、0 で無制限）を超えたら、プレビューには案内だけを出す。見出しの一覧は行を走査して作り、出し続ける。

**タブ・セッション**
- 同じファイルを開いたら既存のタブに切り替える。未保存のタブには `●` を付け、閉じるときに保存を確認する。
- タブの右クリックメニュー：閉じる／他を閉じる／右を閉じる／パスをコピー／エクスプローラーで表示。閉じたタブを再び開く。
- 最後のタブを閉じたらアプリを終了する。
- 終了時に、開いていたタブ、カーソル位置、スクロール位置（先頭行）を保存し、次回に復元する。無題タブの内容も退避し、終了時に保存を確認しない（設定でオフにできる）。
- 多重起動したら既存のウィンドウのタブで開く（設定で切り替えられる）。

**ファイル**
- 文字コードの判定は BOM → UTF-8 として妥当か → Shift_JIS（CP932）の順。UTF-8 / UTF-16 LE / UTF-16 BE / Shift_JIS を指定して読み直せる（不正なバイト列は U+FFFD）。
- 保存時は元の文字コード、BOM の有無、改行コード（CRLF / LF）を保つ。新規は UTF-8（BOM なし）/ CRLF（INI で変更可）。
- 保存はアトミックに行う：同じフォルダの一時ファイルに書いてから `ReplaceFileW`。`Backup=1` で直前の内容を `.bak` に残す。
- 外部での変更検知：2 秒ごとと、ウィンドウがアクティブになったときに更新日時とサイズを確認する。未編集なら自動で読み直し、編集中なら確認する（「いいえ」なら次の変更まで聞かない）。読み直しは変わった範囲だけを置き換え、カーソルと元に戻す履歴を保つ。削除・移動はステータスバーで知らせ、タブは残す。
- 自動保存（秒数、0 で無効、最短 5 秒。保存済みのファイルだけ）。失敗したときや文字が欠落する場合は保存せず、ステータスバーに出す。
- 最近使ったファイルを 10 件。対応する拡張子は `.md; .markdown; .mdown; .mkd; .txt`（INI で変更可）。

**出力**
- HTML 書き出し：単一の HTML。プレビュー用 CSS と配色をインラインにし、数式と図は未描画のものも描いて埋め込む。画像とフォントは Base64 で埋め込むか参照のままにするかを選べる。
- PDF 書き出し：用紙、向き、余白、ヘッダ（文書名）、フッタ（ページ番号）を指定できる。
- 印刷と印刷プレビュー。改ページの制御（見出しの直後、表・図・コードの途中で改ページしない。`<!-- pagebreak -->` で強制改ページ）。
- 印刷の配色は `Light`（組み込みのライト）か `Current`（表示中のテーマ）。
- 「HTML としてコピー」：選択範囲に掛かるブロック（選択がなければ全体）を HTML とテキストでクリップボードに入れる。
- 書き出しダイアログ：用紙・余白・配色・埋め込みを確認し、選んだ値を次回の既定にする（`ShowDialog=0` で出さない）。

**その他**
- 表示言語は日本語（既定）と英語（`[General] Language`）。
- 設定ダイアログ（主要な設定だけ。詳細は INI を直接編集）、設定ファイルを開く、設定の再読込（再起動なしで反映）。
- ショートカット一覧、バージョン情報（第三者ライセンスの表示を含む）。
- ログ（`[General] Log=1`、`rustmd.data\rustmd.log`。1MB を超えたら起動時に `.old` へ移す）。
- WebView2 のプロセスが落ちたら、作り直して全タブを開き直す。未保存のタブは定期的に取ったスナップショットから戻す。1 分に 3 回を超えて落ちたら諦める。
- WebView2 Runtime がない環境では、ダウンロード先と Fixed Version Runtime の使い方を案内する。

### 1.3 性能目標
| 指標 | 目標 |
|---|---|
| 起動（ウィンドウ表示） | 200ms 以内 |
| キー入力 → エディタ反映 | 16ms 以内（1 フレーム） |
| キー入力 → プレビュー反映（100KB の文書） | 100ms 以内 |
| 10MB のテキストを開く | 編集できるまで 3 秒以内（プレビューは出さない。入力を妨げないこと） |
| タブ切替 | 50ms 以内 |
| メモリ（1 タブ、小さな文書） | 150MB 以下（WebView2 のプロセス合計） |

参考（現行版、実機 x64）：小さな文書で起動から編集可能まで約 0.55 秒、Private 合計は約 124MB。1MB の文書（見出し約 1 万）でプレビュー全体の反映は約 1 秒。

---

## 2. 方針（決定済み）

### 2.1 構成
- **Tauri v2** を使う（Windows では WebView2）。ウィンドウは 1 つ、WebView も 1 つ。
- **UI はほぼすべて Web 側（TypeScript）で作る**：タブ、サイドバー、ツールバー、ステータスバー、設定・書き出しのダイアログ、確認メッセージ。
  現行版は Win32 でこれらを作っていて、それがネイティブ側のコードの大半だった。Web に寄せればヘッドレス Chromium で確認でき、Windows 実機との往復が減る。
- **Rust 側はサービス役に徹する**：ファイル入出力、文字コード、INI、セッション、最近使ったファイル、外部変更の監視、書き出し・印刷、多重起動、ログ、クラッシュからの復帰、ファイル関連付け。
- メニューバー：Tauri のネイティブメニューか Web 側で作るかは実装者が決めてよい。**キー割当の正は 1 か所**（Web 側の keymap）にし、メニューのアクセラレーターと二重に処理しないこと。
- Markdown の変換は Web Worker で行う。結果はトップレベルのブロック単位で差分を取り、DOM に反映する（3.1）。

### 2.2 推奨する依存
| 区分 | 候補 | 備考 |
|---|---|---|
| アプリ | `tauri` v2、`tauri-plugin-single-instance`、`tauri-plugin-dialog` | |
| Windows API | `windows` crate、`webview2-com` | `ReplaceFileW`、`PrintToPdf`、`ProcessFailed` など Tauri が出していないもの |
| 文字コード | `encoding_rs` | Shift_JIS / UTF-16 |
| JSON | `serde` / `serde_json` | |
| INI | 自前で実装する | コメント・未知のキー・キーの順序を保って書き戻す必要がある |
| Web | CodeMirror 6、markdown-it（＋プラグイン）、KaTeX、Mermaid、DOMPurify、highlight.js、`@replit/codemirror-vim` | |
| Web ビルド | TypeScript + esbuild（または Vite） | |

- **コピーレフト系のライセンスの依存は入れない。** 本体は MIT License。
- 依存を足したら `THIRD-PARTY-NOTICES.txt` を更新する（npm 分は自動生成にする）。exe にも埋め込み、バージョン情報から表示できるようにする。

### 2.3 ポータブル配置
| 項目 | 場所 |
|---|---|
| 設定 | `<exe のフォルダ>\rustmd.ini`。無ければ既定値で起動し、終了時にコメント付きで書き出す |
| WebView2 のユーザーデータ | `<exe のフォルダ>\rustmd.data\WebView2\`（`data_directory` で指定）。書き込めなければ `%LOCALAPPDATA%\rustmd\` に退避し、ステータスバーで知らせる |
| セッション | `<exe のフォルダ>\rustmd.data\session.json`（同じく退避あり） |
| Fixed Version Runtime | `[WebView] RuntimePath` を指定したら、WebView を作る前に環境変数 `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER` を設定する |
| CRT | `.cargo/config.toml` で `x86_64-pc-windows-msvc` と `aarch64-pc-windows-msvc` に `-C target-feature=+crt-static` を付ける |
| WebView2 Loader | 追加の DLL を置かずに済むことを最初に確認する（M0） |

### 2.4 セキュリティ
- プレビューに入れる HTML は必ず DOMPurify を通す（`<script>` とイベント属性を除く）。Mermaid の SVG も通す（ラベルは `htmlLabels: false`）。
- アプリのページ以外への遷移は拒否する。外部リンクは既定のブラウザで開き、`.md` へのリンクはタブで開く。
- ローカル画像はカスタムプロトコル（例：`doc` スキーム、タブ ID をパスの先頭に置く）で、**文書フォルダの配下だけ**を返す。
  URL を検証し（`..`、ドライブ指定、`\`、`:`、制御文字、エンコードされた `/` を拒否）、さらに正規化した実パスが配下にあるかを確かめる。無題の文書では読み込まない。
- CSP を設定する。リリースビルドでは DevTools、既定の右クリックメニュー、WebView2 のズームを無効にする。
- 既定では外部と通信しない（リモート画像を表示するかは設定）。

---

## 3. 現行版で分かったこと（同じ失敗をしないために）

### 3.1 描画パイプライン
- **適応デバウンス**：Worker の直近の処理時間が 100ms 未満なら待たずに送り、それ以上なら最大 150ms 間引く。Worker への要求は常に 1 件だけにし、処理中に来た変更は終わってからまとめて 1 回送る。
- **ブロック差分**：トップレベルのブロックのソースのハッシュで比較する。Worker は「先頭の一致数・末尾の一致数・その間のブロックの HTML」をパッチとして返す。変わっていないブロックの DOM と、数式・図・ハイライトの結果は再利用する。
- **段階的な反映**：開いた直後に多数のブロックを入れるときは、最初の一塊だけをすぐに出し、残りは約 12ms の時間枠に分けてサニタイズし、最後にまとめて挿入する。
- **数式・図は UI スレッドで、表示範囲の前後（上下 600px）だけを描く。** Worker は目印（例 `.md-pending`）とソースだけを出す。全部を描くと数式 1 つが `<span>` 約 55 個になり、1MB の文書ではプレビューの要素の 7 割を数式が占めた。目印が 500 個以下の文書だけ、残りをアイドル時間に描く。
- KaTeX（`katex.js` と CSS）と Mermaid は初めて必要になったときに読み込む。Mermaid は ES モジュールにして図の種類ごとに分けると、最初に読む量が全体（約 3.7MB）の約 2 割になる。
- **メモリの大半はプレビューの DOM と、Worker が全文を解析するたびに作るトークン列**で、どちらも文書の大きさに比例する。10MB をプレビューすると約 1.9GB になった。これが `MaxChars` を入れた理由で、上限を超えた文書をプレビューしないことで、現行版にある「遠い部分を休眠させる仕組み」は要らなくなる。

### 3.2 WebView2
- `--disable-gpu`（既定。`[General] HardwareAcceleration=0`）で Private 合計が約 190MB から約 131MB に減る。大きな文書のスクロールが重い環境のために 1 で GPU を使えるようにする。
- 使わない機能を止める起動引数で、さらに約 7MB 減った：バックグラウンド通信と ping、コンポーネントの更新、翻訳、自動入力、SmartScreen の照会、次のナビゲーション用の予備レンダラー。`--disable-site-isolation-trials` は効果がなかった。
  **Tauri の `additional_browser_args` を指定すると、Tauri が既定で付ける引数が置き換わる**ので、既定の分も含めて指定すること（実際の既定値は使う版で確認する）。
- 最小化中はページを非表示扱いにし、`MemoryUsageTargetLevel=LOW` を指示する。
- 起動時の白いちらつきを避けるため、WebView の既定の背景色をテーマ色にする。
- **システムの印刷ダイアログを一度出すと、終了後も WebView2 のブラウザープロセスが残り、次に起動したアプリがそれに接続して何も表示されなくなる**ことがあった。現行版は終了時にブラウザープロセスの終了を最大 3 秒待ち、残っていれば終了させている（同じアプリが他に動いているときは何もしない）。Rust 版でも同じことが起きないか確かめる。
- 印刷ダイアログは非表示の WebView からは確実に出せない。印刷・印刷プレビューは表示したウィンドウから出す。PDF は非表示の WebView でよい（`PrintToPdf`）。PDF にする前に `document.fonts.ready` を待つ。

### 3.3 Web 資産
- Mermaid が持つ ELK レイアウトは EPL-2.0 / GPL なので、ビルドで空の実装に差し替えて除く（既定の dagre だけを使う）。
- `@codemirror/lang-markdown` が読み込む `lang-html` は JavaScript と CSS の文法まで引き込んでバンドルが大きくなる。現行版はそれを空の言語に差し替えている（HTML タグの色分けと補完は残り、`<script>` / `<style>` の中は色分けしない）。vitest でも同じ差し替えをする。
- vi モードのモジュールは、本体と同じ CodeMirror のモジュールを使うように import を差し替える必要がある（別々に入ると動かない）。

### 3.4 ファイル・セッション
- 終了時にページからタブの位置を集めるが、3 秒応答がなければ位置なしで保存して終了する。
- 見つからなくなったファイルは、復元するときに黙って飛ばす。起動引数のファイルは復元したタブの後に開く。
- クラッシュに備えたスナップショットは、変更回数（rev）が変わったタブだけを 5 秒ごとに取る（100 万文字を超える文書は 30 秒ごと）。
- 無題の文書に画像をドロップしたら絶対パス（`file:///`）で挿入する。Shift を押しながらのドロップは常に「タブで開く」。

### 3.5 サイドバー
- 見出しが 1 万件を超えることがある（10MB の文書）。**一覧は仮想スクロールにする**。現行版は Win32 の TreeView を一度に作っていて、UI が 2〜20 秒止まった。
- 木構造は「直前にある、より浅いレベルの見出し」を親にする。折り畳みの状態は見出しテキストの経路をキーに持ち、編集で作り直しても保つ。
- 上部の入力欄で絞り込む（大文字小文字を区別しない部分一致。一致した見出しの親も出す）。表示する見出しレベル（1〜6）、すべて展開／すべて折りたたむ。
- カーソル位置の見出しを自動で選ぶ。隠れている（折り畳み・絞り込み・レベル制限）ときは、表示されている最も近い祖先を選ぶ。
- 見出しをクリックしたら、スクロール同期の設定にかかわらずエディタとプレビューの両方を動かす。

---

## 4. 設定（INI）

UTF-8（BOM の有無はどちらでも可）。書き戻すときはコメント・未知のキー・キーの順序を保つ。不正な値は既定値に戻し、ステータスバーで警告する。
ウィンドウ位置・サイズ・最大化、表示モード、スプリッタの比率、各バーの表示、スクロール同期の状態、ズームは終了時にアプリが書き戻す。

```ini
[General]
SingleInstance=1
RestoreSession=1
RestoreUntitled=1
AutoReload=1
AutoSave=0              ; 秒。0 で無効（最短 5）
Backup=0
Log=0
HardwareAcceleration=0
Language=ja             ; ja / en
DefaultEncoding=UTF-8   ; UTF-8 / UTF-8-BOM / UTF-16LE / Shift_JIS
DefaultEol=CRLF         ; CRLF / LF
Extensions=.md;.markdown;.mdown;.mkd;.txt

[Window]
X= / Y= / Width= / Height= / Maximized=
ViewMode=Split          ; Split / SplitVertical / EditorOnly / PreviewOnly
SplitRatio=0.5
SidebarWidth=220
OutlineLevel=6
ShowSidebar=1
ShowToolbar=1
ShowStatusbar=1
EditorZoom=100
PreviewZoom=100

[Editor]
FontFamily=BIZ UDGothic, Consolas, monospace
FontSize=14
LineHeight=1.6
TabSize=4
UseSpaces=1
WordWrap=1
LineNumbers=1
ShowWhitespace=0
ViMode=0

[Preview]
FontFamily=Yu Gothic UI, Segoe UI, sans-serif
CodeFontFamily=Consolas, monospace
FontSize=16
MaxWidth=900            ; px。0 で無制限
SyncScroll=1
MaxChars=2000000        ; これより長い文書はプレビューしない。0 で無制限
HighlightCursorLine=1
CustomCss=              ; exe からの相対パス可

[Theme]
Name=Dark               ; Light / Dark / System / themes\*.ini のファイル名
; 個別の色の上書き（#RRGGBB）：EditorBackground, EditorForeground, EditorSelection, EditorCursor,
; SyntaxHeading, SyntaxEmphasis, SyntaxCode, SyntaxLink, PreviewBackground, PreviewForeground,
; PreviewLink, UiBackground, UiForeground, Accent

[Export]
ShowDialog=1
PaperSize=A4
Orientation=Portrait
Margin=15,15,15,15      ; mm 上,右,下,左
HeaderFooter=1
EmbedImages=1
EmbedFonts=1
PrintTheme=Light        ; Light / Current

[Keys]
; コマンド名=キー（複数は | 区切り、空で無効化）。同じキーを複数に割り当てたら後の行が有効
FileSave=Ctrl+S

[WebView]
RuntimePath=            ; 空なら Evergreen。Fixed Version を使うときはフォルダを指定
UserDataFolder=rustmd.data\WebView2

[Recent]
File1= ... File10=
```

- テーマは `themes\*.ini`（`[Theme]` 節に `Base=Light|Dark` と変えたい色だけ）と `themes\*.css` で追加できる。適用順は「組み込み → テーマファイル → rustmd.ini の色指定」で、`CustomCss` は最後。
- `Name=System` は Windows のアプリモード（ライト/ダーク）に従い、切り替えにも追従する。タイトルバーもダークにする。
- 「設定ファイルを開く」でタブに開いた `rustmd.ini` を保存したら、その場で再読込する。

---

## 5. ショートカットキー（既定）

| 分類 | 操作 | 既定キー |
|---|---|---|
| ファイル | 新規 / 開く / 保存 / 名前を付けて保存 | Ctrl+N / Ctrl+O / Ctrl+S / Ctrl+Shift+S |
| | すべて保存 / 印刷 / PDF 書き出し | Ctrl+Alt+S / Ctrl+P / Ctrl+Shift+E |
| タブ | 閉じる / 閉じたタブを再び開く | Ctrl+W / Ctrl+Shift+T |
| | 次 / 前のタブ / n 番目 | Ctrl+Tab / Ctrl+Shift+Tab / Alt+1〜9 |
| 編集 | 検索 / 置換 / 次を検索 / 行へ移動 | Ctrl+F / Ctrl+H / F3 / Ctrl+G |
| 書式 | 太字 / 斜体 / 取消線 / インラインコード | Ctrl+B / Ctrl+I / Ctrl+Shift+X / Ctrl+` |
| | 見出し H1〜H6 / リンク / 画像 | Ctrl+Alt+1〜6 / Ctrl+K / Ctrl+Shift+I |
| 表示 | 2 画面左右 / 上下 / エディタのみ / プレビューのみ | Ctrl+1 / Ctrl+2 / Ctrl+3 / Ctrl+4 / Ctrl+Eで送る|
| | サイドバー / スクロール同期 / 折り返し | Ctrl+Shift+B / Ctrl+Shift+Y / Alt+Z |
| | ズーム拡大 / 縮小 / 既定 | Ctrl++ / Ctrl+- / Ctrl+0 |
| | 全画面 | F11 |
| ツール | 設定 | Ctrl+, |

- すべての操作をコマンド名（`FileSave`、`Bold`、`ViewSplit` など）で 1 か所に登録し、メニュー・ツールバー・ショートカットが共通で呼ぶ。
- コマンドの一覧（名前・既定キー・表示名の日英）は 1 つの表にまとめ、キー文字列の解析と一緒に単体テストする。

---

## 6. Rust ⇔ Web の境界（案）

Web 側が UI とタブの状態を持ち、Rust は要求に応える。Web からは Tauri の `invoke`、Rust からは `emit` を使う。
**Tauri API への依存は Web 側の 1 ファイル（`bridge.ts`）に閉じ込め**、テストでは `@tauri-apps/api/mocks` の `mockIPC` か自前のモックに差し替える。

| 方向 | 名前 | 内容 |
|---|---|---|
| Web→Rust | `app_init` | 設定、テーマ、言語、起動時に開く文書（セッション＋起動引数）を返す |
| Web→Rust | `doc_open` | パス（省略時は開くダイアログ）→ `docId`、本文、文字コード、BOM、改行、`baseUrl` |
| Web→Rust | `doc_save` | `docId`、本文、保存先（省略時は上書き。「名前を付けて保存」はダイアログ）→ 結果、欠落文字の有無 |
| Web→Rust | `doc_reload` | `docId`、文字コードの指定（任意）→ 本文 |
| Web→Rust | `doc_close` | 監視とメタ情報を破棄する |
| Web→Rust | `config_set` | 変更した設定（ウィンドウ状態、ズーム、表示の切替など）を INI に書く |
| Web→Rust | `session_save` | タブ、カーソル、スクロール、無題タブの本文 |
| Web→Rust | `snapshot_put` | クラッシュ復帰用の本文（変更のあったタブだけ） |
| Web→Rust | `export_html` / `export_pdf` / `print` | 書き出し用 HTML と用紙設定を渡す |
| Web→Rust | `open_external` / `reveal_in_explorer` | 外部リンク、エクスプローラーで表示 |
| Web→Rust | `app_exit` | 未保存の確認を済ませたあとに終了する |
| Rust→Web | `files.open` | 2 つめの起動、ファイルのドロップ（パスと位置、Shift の状態）から開く |
| Rust→Web | `file.changed` / `file.missing` | 外部での変更・削除 |
| Rust→Web | `config.changed` | 設定の再読込、システムのテーマ変更 |
| Rust→Web | `window.closeRequested` | 閉じる操作。Web 側が未保存を確認し、`app_exit` を呼ぶ |

- 大きなテキストは開く・保存・スナップショットのときだけ送り、入力のたびには送らない。
- ファイルのドロップは Tauri のドラッグ＆ドロップのイベントでパスを受け取る。エディタ上へのドロップかどうかは位置で判定する。テキストのドロップが CodeMirror に普通に届くか、M0 で確かめる。
- 「HTML としてコピー」はページ側の Clipboard API（`text/html` と `text/plain`）で足りるはず。

---

## 7. リポジトリ構成（案）

```
rustmd/
├─ Cargo.toml              workspace
├─ .cargo/config.toml      +crt-static
├─ crates/core/            OS に依存しないロジック：INI、文字コード、キー解析、コマンド表、パス検証、
│                          セッション、見出しの木、外部変更の判定、最近使ったファイル。Linux で cargo test
├─ src-tauri/              アプリ本体（Tauri、Windows API）
├─ web/                    TypeScript：shell（タブ・サイドバー・ツールバー・ステータス・ダイアログ）、
│                          editor、preview、worker、ext（math、diagram）、theme、i18n、bridge.ts
├─ themes/                 同梱テーマ
├─ tests/fixtures/         表示確認用のサンプル文書（大きな文書はスクリプトで作り、コミットしない）
├─ tools/                  計測スクリプトなど
├─ docs/basic-design.md
└─ CLAUDE.md, .claude/skills/   テスト手順をスキルにする（test-core、test-web、check-preview、e2e-linux、ci-windows）
```

- **OS 依存のコードを `crates/core` に入れない。** Windows API が要るものは `src-tauri` 側に置く。こうすれば大半を Linux で即座にテストできる。
- テストの実行はスキルにして、成功したら 1 行の要約だけ、失敗したらログの末尾だけを出す（全ログは `build/logs/` に残す）。

---

## 8. テストと CI

| 種別 | 方法 | 環境 |
|---|---|---|
| Rust コア | `cargo test -p rustmd-core` | Linux |
| Web 単体 | 型チェック、ESLint、Prettier、vitest（変換、ブロック差分、行マップ、キー解析） | Linux |
| ページ | Playwright（ヘッドレス Chromium）でモックのブリッジを使って実ページを動かす：描画、数式、Mermaid、スクロール同期、アウトライン、タブ、ダイアログ、描画時間 | Linux |
| アプリ全体（Linux） | Xvfb 上で起動し、`tauri-driver` で操作する（8.1） | Linux |
| 本体 | `cargo build --release`（x64 / ARM64）、E2E（8.2）、起動して計測（起動時間、`doc.open` から編集可能まで、最長停止、プロセス合計の Private Bytes。小文書・1MB・10MB） | GitHub Actions `windows-latest` |
| 手動 | 日本語 IME、高 DPI（100〜200%）、マルチモニタ、ダークモード、印刷 | 実機 |

### 8.1 headless での確認（Linux の開発コンテナ）
UI を Web 側に寄せたので、Windows の実機や CI を待たずに確かめられる範囲が広い。次の 3 段で確認し、上の段で済むものは上の段で確かめる。

1. **コア：** `cargo test -p rustmd-core`。OS に依存しない処理はすべてここで確かめる。
2. **ページ：** `web/dist` をヘッドレス Chromium（Playwright）で開く。Rust 側は `mockIPC`（またはモックの `bridge.ts`）に差し替える。UI の操作、描画、同期、描画時間はここで見る。
   - モックが返す値は、`crates/core` のテストと同じフィクスチャ（`tests/fixtures/`）から作り、Rust 側の実装とずれないようにする。
3. **アプリ全体（Linux）：** Tauri アプリを Linux 向けにビルドし、仮想ディスプレイ（Xvfb）上で起動して、`tauri-driver` と `WebKitWebDriver` の WebDriver で操作する。
   - Rust と Web の通信、開く・保存（文字コード・改行・BOM が保たれるか）、タブ、外部変更の検知、セッションの保存と復元、多重起動、INI の書き戻しを確かめる。
   - 必要なパッケージ（WebKitGTK の開発パッケージ、`webkit2gtk-driver`、`xvfb` など）は M0 で入れ方を確かめ、スキル（例 `e2e-linux`）にまとめる。入れられなかったら、この段は Windows CI の E2E（下）で代わりにする。
   - Windows 専用の処理（`ReplaceFileW`、`PrintToPdf`、WebView2 の起動引数、`ProcessFailed`、ファイル関連付け）は `#[cfg(windows)]` で分け、Linux では代わりの実装（`std::fs::rename` など）か何もしない実装にする。こうしてアプリ全体が Linux でもビルド・起動できる状態を保つ。

**Linux で確かめられないこと**：Linux で動くのは WebView2 ではなく WebKitGTK なので、性能・メモリの数値、印刷と PDF、WebView2 固有の挙動、IME、Windows API は確かめたことにならない。これらは Windows CI と実機で見る。

### 8.2 Windows CI での E2E
- `windows-latest` で `tauri-driver` と Microsoft Edge Driver（WebView2 の版に合わせる）を使い、8.1 の 3 段目と同じシナリオを WebView2 で流す。
- 加えて PDF 書き出し（出力されたファイルのページ数と文字列を確かめる）と、起動時の計測を行う。
- E2E のシナリオは Linux と Windows で共通にし、片方だけで通る状態を作らない。

- ページ側の計測：`doc.open` から、エディタに本文が出た最初のフレーム（`editableMs`）、プレビュー全体の反映（`previewMs`）、その間のフレームの最長間隔（`maxStallMs`）を測ってログに書く。
- CI では main の直近の値と比べ、Private Bytes が 10% を超えて増えたら警告する（時間はランナーのぶれが大きいので参考値）。
- リリース：`v<版>` のタグを push したときだけ、`rustmd.exe`、`rustmd-arm64.exe`、`*.sha256`、`THIRD-PARTY-NOTICES.txt`、WebView2 のライセンスを GitHub Release に添付する。zip もインストーラも作らない。
- 非公開リポジトリでは Windows ランナーの時間が 2 倍に数えられる。10MB の計測は手動実行か、読み込み・描画に関わるファイルを変えたときだけ走らせる。

---

## 9. マイルストーン（目安）

| M | 内容 | 終わりの条件 |
|---|---|---|
| M0 確認 | Tauri v2 の最小アプリ。exe 単体で動くか（追加 DLL なし、`+crt-static`）、データフォルダの指定、起動引数、Fixed Version Runtime、起動時間とメモリ、ファイルのドロップとテキストのドロップ、`with_webview` から `PrintToPdf` を呼べるか。Linux の開発コンテナで Xvfb と `tauri-driver` によるアプリ全体の E2E が動くか（8.1） | 結果を設計書に記録し、方針を確定する。ここで要件を満たせない項目が見つかったら作り込む前に相談する |
| M1 骨格 | エディタ＋プレビュー（単一文書）、Worker、ブロック差分、開く／保存（文字コード・改行・アトミック保存）、INI | 100KB の文書で入力からプレビューまで 100ms 以内 |
| M2 基本 | タブ、ツールバー、ステータスバー、キー割当、ドラッグ＆ドロップ、スクロール同期、表示モード、多重起動 | |
| M3 表現 | KaTeX、Mermaid、ハイライト、サイドバー（仮想スクロール、絞り込み、レベル）、テーマ | 見出し 1 万件でもタブ切替 50ms 以内 |
| M4 出力 | HTML / PDF 書き出し、印刷、印刷プレビュー、HTML としてコピー、書き出しダイアログ | |
| M5 仕上げ | セッション、外部変更の検知、設定ダイアログ、最近使ったファイル、自動保存とバックアップ、クラッシュからの復帰、ファイル関連付け、ズーム、vi モード、日英、ログ、配布 | 1.3 の性能目標を CI と実機で確認する |

Claude の作業量の目安は合計で 4〜7 日（実機確認の往復の回数しだい）。

---

## 10. 実機で確認してもらうこと

CI で確認できるのはビルド、単体テスト、E2E、起動して計測するところまで。次はユーザーに実機で見てもらう必要がある。
- 日本語 IME での入力（変換中の表示、確定時のプレビュー）
- 高 DPI とモニタをまたいだ移動、ダークモード（タイトルバー・メニュー）
- 印刷と印刷プレビュー、PDF の見た目
- 印刷ダイアログを出した後に終了し、再び起動して正しく表示されるか（3.2）
- 10MB の文書を開いたときの体感と、入力が止まらないか
