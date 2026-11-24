# CLAUDE.md — mdview 作業ガイド

Windows 向けのポータブルな Markdown エディタ **mdview** を Rust（Tauri v2 + WebView2）で作る。
要件の出典は `docs/handoff.md`、設計は `docs/basic-design.md`。作業前に設計書の該当章を読むこと。

## 言語

- 応答・設計書・コミットメッセージの本文は日本語。
- コード中の識別子とコメントは英語。

## 構成の原則

- **UI はほぼすべて Web 側（`web/`、TypeScript）**。Rust（`src-tauri/`）はサービス役に徹する。
- **OS 依存のコードを `crates/core` に入れない。** Windows API は `src-tauri` の `#[cfg(windows)]` に置き、Linux では代替か何もしない実装にする（アプリ全体が Linux でもビルド・起動できる状態を保つ）。
- **Tauri API への依存は `web/bridge.ts` の 1 ファイルだけ。**
- **キー割当の正は Web 側のコマンド表（`commands.ts`）だけ。** メニュー・ツールバー・ショートカットは同じコマンド名を呼ぶ。
- プレビューに入れる HTML は必ず DOMPurify を通す。`doc` プロトコルは URL 検証と実パスの配下判定の両方を行う。
- 大きなテキストは開く・保存・スナップショットのときだけ Rust と送受信する。

## 依存

- **コピーレフト系（GPL / LGPL / AGPL / EPL / MPL など）のライセンスの依存は入れない。** 本体は MIT。
- 依存を足したら `THIRD-PARTY-NOTICES.txt` を更新する（npm 分は自動生成）。
- Mermaid の ELK、`lang-html` の JS/CSS 文法、vi モードの CodeMirror の import は差し替える（設計書 5.6）。

## テスト

上の段で確かめられるものは上の段で確かめる。各スキルは成功なら 1 行、失敗ならログの末尾だけを出し、全ログは `build/logs/` に残す（`tools/run-logged.sh`）。

| スキル | 内容 | 状態 |
|---|---|---|
| `test-core` | `crates/core` の fmt・clippy・テスト | 使える |
| `test-web` | 型チェック、ESLint、Prettier、vitest | M1 で作る |
| `check-preview` | Playwright（ヘッドレス Chromium）＋モックのブリッジでページを確認 | M1 で作る |
| `e2e-linux` | Xvfb ＋ `tauri-driver` でアプリ全体 | M0 で作る |
| `ci-windows` | GitHub Actions `windows-latest` の結果確認 | M0 で作る |

- `crates/core` を変えたら `test-core` を流してからコミットする。
- Linux で通っても、WebView2 の性能・印刷・PDF・IME・Windows API を確かめたことにはならない。
- 大きなフィクスチャは `tools/` のスクリプトで `tests/fixtures/generated/` に作り、コミットしない。
- このコンテナでは Chromium と Playwright が導入済み。`playwright install` はしない。

## 進め方

- マイルストーンは設計書 11 章（M0〜M5）。M0 の結果は設計書 12 章に記録する。要件を満たせない項目が見つかったら作り込む前に相談する。
- 設計を変えたら設計書を更新し、13 章「決定の記録」に 1 行足す。
- 性能目標（設計書 1.1）に関わる変更は計測値を添える。
