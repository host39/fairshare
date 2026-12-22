#!/usr/bin/env bash
# Compiles packages/vault to WebAssembly for the web app. Phones link it through
# packages/vault/hook/build.dart instead.
set -euo pipefail
cd "$(dirname "$0")/.."

target=wasm32-unknown-unknown
rustup target add "$target" >/dev/null 2>&1 || true
cargo build --release --locked -p fairshare-vault --target "$target"
cp "${CARGO_TARGET_DIR:-target}/$target/release/fairshare_vault.wasm" apps/web/web/vault.wasm
