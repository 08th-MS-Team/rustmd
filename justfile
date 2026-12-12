# push 前の確認（CI の Linux ジョブと同じ検査）と、依存を変えたあとの作業をまとめる。
# PR では Windows のジョブが走らないので、push 前に `just ci` を一度回す。
#   just            一覧
#   just ci         web・core・ライセンス表記の検査（CI の web / core / lint の prettier と同じ）
#   just notices    依存を変えたあと（Dependabot の PR も）THIRD-PARTY-NOTICES.txt を作り直す
#   just build-win  Windows で build.cmd --test（CI の windows ジョブと同じ）

set windows-shell := ["powershell.exe", "-NoLogo", "-NoProfile", "-Command"]

python := if os_family() == "windows" { "python" } else { "python3" }

default:
    @just --list

# web/node_modules を package-lock.json どおりに入れ直す
[working-directory: 'web']
install:
    npm ci --no-audit --no-fund

# push 前の一括確認（CI の Linux ジョブと同じ）
ci: web core notices-check

# Web：型チェック、lint、整形、vitest とカバレッジ、本番バンドル
[working-directory: 'web']
web:
    npm run typecheck
    npm run lint
    npm run format:check
    npm run coverage
    npm run build

# Rust：fmt、clippy、テスト、Windows ターゲットでの型検査
core: targets
    cargo fmt --all --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace
    cargo clippy -p rustmd --target x86_64-pc-windows-msvc -- -D warnings

# THIRD-PARTY-NOTICES.txt が依存と合っているか（web の本番バンドルが要る。`just ci` は先に作る）
notices-check: targets
    cd web; node tools/notices.mjs
    git diff --exit-code -- THIRD-PARTY-NOTICES.txt
    {{python}} tools/rust-notices.py --check

# 依存を変えたあとに THIRD-PARTY-NOTICES.txt を作り直す（npm 節と Rust 節）
notices: targets
    cd web; npm run notices
    {{python}} tools/rust-notices.py

# Windows：exe をビルドしてテストも回す
[windows]
build-win:
    cmd /c .\build.cmd --test

# Windows ターゲット（ライセンス表記の Rust 節と型検査に要る）
[private]
targets:
    rustup target add x86_64-pc-windows-msvc aarch64-pc-windows-msvc
