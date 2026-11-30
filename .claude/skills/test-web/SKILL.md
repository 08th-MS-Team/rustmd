---
name: test-web
description: rustmd の Web 側（web/、TypeScript）の型チェック・lint・vitest 単体テストを実行する。web/ 以下を変更した後、コミット前に使う。
---

# test-web

```sh
.claude/skills/test-web/run.sh               # typecheck + lint + 全 vitest
.claude/skills/test-web/run.sh worker/diff   # vitest をパス/名前で絞り込み
.claude/skills/test-web/run.sh --build       # 上記に加えて本番バンドル（npm run build）とサイズ報告
```

- `npm ci` は `web/package-lock.json` のハッシュが変わった時だけ実行する（`web/node_modules/.lock-hash`）。
- typecheck / lint / test は各1行で結果表示。失敗時のみログ末尾を表示、全ログは `build/logs/web-*.log`。
- `--build` 時は `web/dist` の合計サイズと主要バンドル（main / worker / mermaid）のサイズを表示する。前回値（`build/logs/web-size.prev`）より 10% 以上増えたら警告する。バンドルサイズは起動時間に直結するので、増加理由を報告すること。
- 描画結果や操作を実ブラウザで確かめたいときは `check-preview` を使う。

`--build` 時はバンドルに入った npm パッケージから `THIRD-PARTY-NOTICES.txt` の npm 節を再生成し、差分があれば `WARN` を出す。
