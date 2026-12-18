<!-- PR タイトルは Conventional Commits 形式（例: fix(editor): ...）。種類ごとのラベルが自動で付き、リリースノートの分類に使われる。 -->

## 背景
<!-- 必須。関連 Issue があれば #番号。 -->

## 仕様・動作説明
<!-- ふるまいを変えない変更なら省略可。 -->

## 影響範囲
<!-- わかる範囲で。 -->

## スクリーンショット
<!-- 必須。実機で動かした画面。PR では Windows のジョブが走らないので、ブランチを ref に `ci` を手動実行した成果物の exe でもよい。UI に変化がない変更でも、動作確認した画面を貼る。 -->

## テスト内容
<!-- 必須。どのように確認したか。 -->
- [ ] `build.cmd --test`
- [ ] `just ci`（web：型チェック・lint・整形・カバレッジ・ビルド、core：fmt・clippy・テスト、ライセンス表記の確認。CI の Linux ジョブと同じ）
- [ ] web だけなら：`cd web && npm run typecheck && npm run lint && npm run format:check && npm run coverage && npm run build`
- [ ] 実機で確認
