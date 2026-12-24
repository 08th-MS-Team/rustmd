---
name: check-preview
description: rustmd の Web UI（web/dist）をヘッドレス Chromium で起動し、モックブリッジ経由で文書を開いて、プレビュー描画・数式・Mermaid・スクロール同期・アウトライン・描画時間を自動確認する。描画パイプライン、プレビュー、エディタ、テーマを変更した後に使う。
---

# check-preview

```sh
.claude/skills/check-preview/run.sh                 # 全シナリオ
.claude/skills/check-preview/run.sh math mermaid    # シナリオ名で絞り込み
SHOT=1 .claude/skills/check-preview/run.sh          # スクリーンショットも保存
```

## 前提
CI の `preview` ジョブ（`.github/workflows/ci.yml`）が PR と main への push のたびに全シナリオを回す（`SHOT=1`。ログとスクリーンショットは成果物 `check-preview`）。
`run.cjs` は `require('playwright')` する。Playwright は `web/package.json` にも `justfile` にも入っていない。
- Linux の開発コンテナにはプリインストール済み（`playwright install` はしない）。
- それ以外の環境（Windows 実機や素のクローン）では入っていないので、`npm install playwright`（別のフォルダでよい）と `npx playwright install chromium` で入れ、`NODE_PATH` にその `node_modules` を指して実行する（例：`NODE_PATH=<そのフォルダ>/node_modules .claude/skills/check-preview/run.sh`）。`run.sh` は bash なので、Windows では Git Bash で動かす。

## 何をするか
1. `web/dist` が `web/src` より古ければ `npm run build` を実行（新しければ省略）。
2. `web/dist` を内蔵の簡易 HTTP サーバで配信し、Playwright で開く。
3. `window.chrome.webview` をモックに置き換え（`mock-bridge.js`）、Rust 側の代わりに `doc.open` を送る。
4. シナリオごとに JS→Rust メッセージ（`render.done`, `outline.changed` 等）とコンソールエラーを収集して判定。

| シナリオ | 確認内容 |
|---|---|
| `basic` | 見出し・リスト・表・コード（ハイライト）・アラート・脚注・タスクリスト・見出し ID が描画される、コンソールエラー 0 |
| `copy` | コードブロックにマウスを乗せるとコピーボタンが右上に出て、押すとコードがクリップボードに入る。ボタンはプレビューの中身（書き出し）に入らず、印刷では隠れ、マウスが離れると消える |
| `find` | プレビューで Ctrl+F を押すとプレビュー用の検索バーが開き（エディタでは従来どおり CodeMirror のパネル）、数式を除いた一致を数え、Enter で次へ移り、一致を CSS のハイライトで示す。書き出しに入らず、Esc で閉じるとキーボードがプレビューに戻る。大きな文書では休眠中のセクションの一致も数え、そこを起こして画面に出す |
| `math` | `$..$` / `$$..$$` が `.katex` になる、誤記はエラー表示になる |
| `mermaid` | ` ```mermaid ` が `svg` になる、2回目の入力で再描画されない（キャッシュ）。クラス図の文字が枠に収まり、`.mermaid` は図 1 つにつき 1 つだけ（書き出しが図をこれで数える） |
| `outline` | `outline.changed` の見出し数・レベル・行番号が正しい |
| `maxChars` | `config.apply` の `preview.maxChars` を超えた文書は、プレビューに `.preview-notice` だけを出して描画せず、見出しは `outline.changed` で届く。`export.getHtml` は拒否される。`maxChars: 0` に戻すと描画され、案内は消える |
| `tabs` | 2 タブの本文・プレビュー・未保存状態が独立している、`config.apply` / `editor.command` / `view.setMode` / `status.update` が効く |
| `focus` | 表示の切り替え（`view.setMode`）で隠れるペインに入力先を残さない。プレビュー（検索バーを含む）を使っているときにエディタのみへ切り替えるとそのまま入力でき、エディタ（検索パネルを含む）からプレビューのみへ切り替えるとプレビューに移る。プレビューのみの表示では `doc.open` / `doc.activate` / `outline.jump` のあともプレビューが入力先になる |
| `focusmode` | `config.apply` の `editor.focusMode` で集中モードにすると、カーソルの段落以外の行が薄くなり（`.cm-focus-dim`）、クリックでは画面が動かず、矢印キー・入力・Ctrl+End（文書の終わり）でカーソルの行が縦の中央に来る。オフに戻すと薄い行が無くなる |
| `palette` | `palette.open` でコマンドパレットが両ペインの上に開いて入力欄に入力先が移り、入力で絞り込み（一致なしの案内も出る）、Enter で `palette.run` を送ってエディタへ入力先を戻す。もう一度開くと実行したものが先頭に来て、Esc では何も実行しない |
| `toc` | `[TOC]` の段落が見出しへのリンクの入れ子のリストになり（h1 の下に h2）、`:tada:` が絵文字になる（見出しの id は `目次-tada`）。リンクのクリックでプレビューがその見出しへ移り、見出しを足すとリストに入り、書き出しの HTML にもリストが入る |
| `drop` | ファイルのドロップが `drop.files`（File オブジェクト付き）として通知され、`editor.insert` がカーソル位置に入る |
| `paste` | 選択した文字の上に URL を貼るとリンク `[文字](URL)` になり、プレビューにリンクが出る。カーソルはリンクの後ろ、1 回の元に戻すで元の文字に戻る。URL でない文字はそのまま貼られ、`paste.image` は送られない |
| `links` | リンク先（`](` の後）でパスの補完が出る（`fs.list` で一覧を求め、画像ならフォルダと画像だけ、フォルダを選ぶと中身を続けて出し、空白は `%20` で入る）。見つからないファイルへのリンクに波線の印が付き、URL や存在するファイルには付かない（`fs.exists` は画面のリンクだけをまとめて聞く） |
| `theme` | `config.apply` の配色・追加 CSS がエディタとプレビューに反映され、Mermaid がダークテーマで描き直される |
| `jump` | `outline.jump` でエディタとプレビューが見出しへ移動し、`outline.current` が届く。エディタのみの表示で見出しへ移るとエディタが見出しを先頭に出し（スクロール同期 ON でもずれない）、片方だけの表示で見出しへ移ってから 2 画面に戻すと、隠れていたペインも見出しを表示する（エディタはカーソルが画面内。スクロール同期 ON / OFF の両方）。`doc.open` の直後の `link.jump` で、描画の後に両方のペインが見出しへ移る |
| `session` | `doc.open` の `cursor` / `scroll` / `dirty` で位置と未保存状態が復元され（プレビューも同じ位置へ）、`doc.reload` がカーソルを保ったまま内容を差し替えて未保存を解除し、`session.get` が位置と指定タブの本文を返す |
| `zoom` | `config.apply` の `view.zoom` と `editor.showWhitespace`、`ZoomIn` / `ZoomReset` が最後に使ったペインだけに効き `view.zoomChanged` が届くこと、書き出し HTML にズームが入らないこと |
| `export` | `export.getHtml` の単一 HTML（数式・図・画像・フォント埋め込み、`@page`、改ページ）と、選択範囲だけの断片。出力 HTML を別ページで開いてエラーなく表示されること |
| `sync` | エディタを 50% までスクロール → プレビューも対応位置（±5%）へ追従。最初の描画が終わる前にスクロールしても、描画の後に同じ位置へ合う（`lateRatio`。`__holdRender` で Worker の結果を止めて確かめる）。別のタブを表示している間に描画が終わったタブも、表示したときに開いた位置へ移る（同期 OFF でも。`hiddenRatio`） |
| `typing` | 100KB 文書で 1 文字入力 → プレビュー反映までの時間（目標 100ms 以内） |
| `large` | 10MB 文書を開いて編集可能になるまで `openMs`（目標 3 秒以内）。プレビュー全体の反映 `previewMs`（10 秒以内）と、その間のメインスレッド最大停止時間 `stallMs`（500ms 以内）も確認 |

## 出力と使い方
- 各シナリオ1行（`OK/FAIL 名前 計測値`）。計測値は `build/logs/preview-metrics.json` に保存し、前回値との差分を表示する。性能が 20% 以上悪化したら `WARN` を出す。
- `SHOT=1` のとき `build/logs/shots/<シナリオ>.png`（deviceScaleFactor 1）。ユーザーに見せる場合は 2 で撮り直す。
- 画像を確認したいときだけ Read で開く（毎回は開かない）。
- テスト用文書は `tests/fixtures/*.md`。大容量文書はスクリプトが生成する（リポジトリに置かない）。

## 実装状況との対応
M7 までの機能と、その後に加えた機能（設計書 14 章）はすべて実装済みで、引数なしで全シナリオが通る状態を保つ。
