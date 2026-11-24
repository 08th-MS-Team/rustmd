---
name: test-core
description: Run the OS-independent Rust tests (cargo fmt check, clippy, cargo test -p mdview-core) on Linux. Use after changing anything under crates/core.
---

# test-core

`crates/core` の検査とテストを流す。成功なら 1 行、失敗ならログの末尾だけが出る（全ログは `build/logs/`）。

```bash
tools/run-logged.sh core-fmt cargo fmt -p mdview-core --check
```

```bash
tools/run-logged.sh core-clippy cargo clippy -p mdview-core --all-targets -- -D warnings
```

```bash
tools/run-logged.sh core-test cargo test -p mdview-core
```

失敗したら、出力された末尾で足りなければ `build/logs/core-*.log` を読む。
