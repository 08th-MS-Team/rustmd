---
name: test-core
description: Run the OS-independent Rust tests (cargo fmt check, clippy, cargo test) on Linux, and type-check the Windows app (src-win) with clippy for x86_64-pc-windows-msvc. Use after changing anything under crates/core or src-win.
---

# test-core

`crates/core` の検査とテストに加え、Windows 本体（`src-win`）を Windows ターゲットで型検査する。成功なら 1 行、失敗ならログの末尾だけが出る（全ログは `build/logs/`）。

```bash
tools/run-logged.sh core-fmt cargo fmt --all --check
```

```bash
tools/run-logged.sh core-clippy cargo clippy --workspace --all-targets -- -D warnings
```

```bash
tools/run-logged.sh core-test cargo test --workspace
```

```bash
tools/run-logged.sh win-clippy cargo clippy -p mdview --target x86_64-pc-windows-msvc -- -D warnings
```

- `win-clippy` は Linux 上の型検査だけで、リソースのコンパイルとリンクはしない（`src-win/build.rs` は Windows のホストでだけ npm・pack-assets.ps1・rc.exe を動かす）。ターゲットが無ければ `rustup target add x86_64-pc-windows-msvc`。
- 依存クレートを変えたら `python3 tools/rust-notices.py` で `THIRD-PARTY-NOTICES.txt` の Rust 節を作り直す（`--check` で差分検出。`aarch64-pc-windows-msvc` のターゲットも要る）。
- 失敗したら、出力された末尾で足りなければ `build/logs/core-*.log` を読む。
