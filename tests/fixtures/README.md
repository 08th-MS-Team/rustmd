# tests/fixtures

表示確認・単体テスト・モックのブリッジが共通で使うサンプル文書を置く。

- 文字コード・BOM・改行コードのフィクスチャはバイト列をそのまま保つ（`.gitattributes` で `-text`）。
- 大きな文書（1MB / 10MB など）は `tools/` のスクリプトで `tests/fixtures/generated/` に作り、コミットしない。
- `toc-emoji.md`：目次（`[TOC]`）と絵文字ショートコードの見本。変換しない例も入れてある（実機での確認用、`markdown.test.ts`）。
