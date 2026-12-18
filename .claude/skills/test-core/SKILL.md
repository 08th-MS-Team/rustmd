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
tools/run-logged.sh win-clippy cargo clippy -p rustmd --target x86_64-pc-windows-msvc -- -D warnings
```

- `win-clippy` は Linux 上の型検査だけで、リソースのコンパイルとリンクはしない（`src-win/build.rs` は Windows のホストでだけ npm・pack-assets.ps1・rc.exe を動かす）。ターゲットが無ければ `rustup target add x86_64-pc-windows-msvc`。
- 依存クレートを変えたら `just notices`（または `python3 tools/rust-notices.py`。Windows 実機では `python`）で `THIRD-PARTY-NOTICES.txt` の Rust 節を作り直す（`--check` で差分検出）。`rustup target add x86_64-pc-windows-msvc aarch64-pc-windows-msvc` で両方のターゲットを入れておく（CLAUDE.md と同じ）。
- 失敗したら、出力された末尾で足りなければ `build/logs/core-*.log` を読む。

## Windows 向けのリンク（任意。exe をこのコンテナで作って確かめる）

`xwin`（`cargo install xwin`）で MSVC の CRT と Windows SDK を取得してあれば、lld-link で exe までリンクできる。取得には aka.ms・download.visualstudio.microsoft.com・download.microsoft.com への接続が要る（環境「rustmd (Windows cross-link)」で許可済み）。起動はできないので、動作は Windows CI か実機で確かめる。

```bash
xwin --accept-license --arch x86_64,aarch64 --cache-dir /tmp/xwin-cache splat --output /tmp/xwin-sdk   # 初回だけ（約 1.1GB）
```

```bash
X=/tmp/xwin-sdk RUSTMD_XWIN_SDK=/tmp/xwin-sdk CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER=lld-link \
RUSTFLAGS="-C target-feature=+crt-static -Lnative=/tmp/xwin-sdk/crt/lib/x86_64 -Lnative=/tmp/xwin-sdk/sdk/lib/um/x86_64 -Lnative=/tmp/xwin-sdk/sdk/lib/ucrt/x86_64" \
tools/run-logged.sh win-link cargo build --release -p rustmd --target x86_64-pc-windows-msvc
```

- `RUSTMD_XWIN_SDK` があると `build.rs` は llvm-rc でリソースを作る（Web 資産は圧縮しない。`pack-assets.ps1` は Windows でしか動かないため。exe は約 6.4MB になる）。
- `RUSTFLAGS` は `.cargo/config.toml` の `rustflags` を置き換えるので、`+crt-static` もここに書く。
- 確かめること：`llvm-readobj --coff-imports` に WebView2Loader.dll と VC++ ランタイムの DLL が無いこと、`--coff-resources` に RCDATA・DIALOG・STRINGTABLE・MANIFEST があること。ARM64 は `aarch64` に置き換える。
