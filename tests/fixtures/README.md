# tests/fixtures

表示確認・単体テスト・モックのブリッジが共通で使うサンプル文書を置く。

- 文字コード・BOM・改行コードのフィクスチャはバイト列をそのまま保つ（`.gitattributes` で `-text`）。
- 大きな文書（1MB / 10MB など）は `tools/` のスクリプトで `tests/fixtures/generated/` に作り、コミットしない。
