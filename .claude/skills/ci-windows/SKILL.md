---
name: ci-windows
description: Linux の開発コンテナではリンクまでできない rustmd の Windows 本体（src-win、WebView2、リソース埋め込み、+crt-static ビルド）を GitHub Actions の ci ワークフロー（windows ジョブ）で確認し、失敗ログから原因箇所だけを抽出する。src-win、build.rs、.rc、ワークフローを変更して push した後に使う。
---

# ci-windows

ワークフロー：`.github/workflows/ci.yml` の `windows` ジョブ（PR・main への push・タグで自動実行、`workflow_dispatch` で手動実行も可）。PR を作る前のブランチで Windows を確かめるときは、そのブランチを ref にして `ci` を手動実行する。同じワークフローに `web`・`core`・`preview`（`check-preview`）・`pr-title` ジョブもある。
- `gh` CLI が使えるなら：`gh workflow run ci.yml --ref <ブランチ>` で実行し、`gh run list --workflow ci.yml --branch <ブランチ>` で探し、失敗は `gh run view <run-id> --log-failed` でログを読む。
- `gh` が使えない環境だけ GitHub の MCP ツールを使う（ツール名は入れているサーバーによって違う。未ロードなら ToolSearch でロードする）。

## 手順
1. **push 前に Linux で確認できるものは済ませる**：`just ci`（または `test-core`・`test-web`）。CI の待ち時間を無駄にしない。
2. push 後、最新の `ci` 実行を探す（`gh run list`、または GitHub MCP の Actions の実行一覧（owner `08th-MS-Team`, repo `rustmd`, 対象ブランチ））。
   - 実行中なら、待つ間に他の作業を進める。短い間隔のポーリングや sleep はしない。ビルドは数分かかるので、待つ場合は 5 分程度空けて 1 回確認する（CI を見張る仕組みが環境にあればそれに任せる）。
3. 失敗したら `gh run view --log-failed`（または GitHub MCP のジョブログ取得）で失敗ジョブのログだけを取得し、全文を読まずに以下で絞り込む：
   - rustc / リンカ：`error\[E\d+\]`、`error: linking with`、`LNK\d+`
   - build.rs / rc.exe：`failed to run custom build command`、`RC\d+`、`RC.EXE failed`
   - テスト：`FAILED`、`panicked at`
   該当行の前後数行とファイル:行番号だけをユーザーへの報告に使う。
4. 直して push → 2 に戻る。同じ原因で 3 回失敗したら手を止めてユーザーに相談する。

## よくある原因
| 症状 | 確認箇所 |
|---|---|
| `unresolved external symbol CreateCoreWebView2EnvironmentWithOptions` | `src-win/src/web_host.rs` の `WebView2LoaderStatic` の `#[link]` と、webview2-com-sys のリンク検索パス |
| `RC1015 cannot open include file 'winres.h'` など | Windows SDK の有無（embed-resource が INCLUDE に SDK を足す） |
| リソースに `web/dist` が無い | build.rs の npm 実行（`RUSTMD_WEB_BUILD=0` になっていないか）、`web/dist` の生成 |
| 実行時に WebView2Loader.dll を要求される | webview2-com の関数を直接呼んでいないか（静的ローダーの宣言だけを使う） |

## 成果物
成功時は `rustmd-<版>-win-x64` アーティファクト（`rustmd.exe`、`THIRD-PARTY-NOTICES.txt`、`WebView2-LICENSE.txt`）がアップロードされる（14 日で消える）。`v<版>` タグを push したときだけ、`release` ワークフローが x64・ARM64 の exe とチェックサム、ライセンス文を添付したリリースを公開する（タグと `Cargo.toml`・`web/package.json` の版が一致しないと失敗する）。ユーザーに実機確認を頼むときはこの実行の URL を伝える。
