#!/bin/sh
# Builds the two contracts and the engine the web page runs.
set -e
cd "$(dirname "$0")/.."
stellar contract build --package greenbar-sheet --optimize
stellar contract build --package greenbar-play-money --optimize
cargo build --release --target wasm32-unknown-unknown -p greenbar-engine-wasm
mkdir -p web/public
cp target/wasm32v1-none/release/greenbar_sheet.wasm web/public/sheet.wasm
cp target/wasm32-unknown-unknown/release/greenbar_engine_wasm.wasm web/public/engine.wasm
node web/scripts/spec.ts
