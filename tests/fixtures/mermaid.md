# 図

```mermaid
flowchart LR
  A[入力] --> B{判定}
  B -->|Yes| C[処理]
  B -->|No| D[終了]
```

```mermaid
sequenceDiagram
  participant U as ユーザー
  participant A as アプリ
  U->>A: 保存
  A-->>U: 完了
```

末尾の段落
