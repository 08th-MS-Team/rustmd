# tests/fixtures

表示確認・単体テスト・モックのブリッジが共通で使うサンプル文書を置く。

- 文字コード・BOM・改行コードのフィクスチャはバイト列をそのまま保つ（`.gitattributes` で `-text`）。
- 大きな文書（1MB / 10MB など）はスクリプトで作り、コミットしない。`tools/make-large-doc.ps1` で `tests/fixtures/generated/` に作る（例：`pwsh tools/make-large-doc.ps1 -Out tests/fixtures/generated/large.md -TargetKB 1024`。`-Out` は必須）。`check-preview` の `large` はページの中で生成するので、このスクリプトは使わない。
- `toc-emoji.md`：目次（`[TOC]`）と絵文字ショートコードの見本。変換しない例も入れてある（実機での確認用、`markdown.test.ts`）。
