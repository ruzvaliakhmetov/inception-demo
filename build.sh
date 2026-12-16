#!/bin/sh
# Rebuilds docs/shaper.wasm and docs/Inception-VF.ttf.
# Needs: Rust with the wasm32-unknown-unknown target, wasm-opt (binaryen),
# Python 3 with fonttools.
set -eu
cd "$(dirname "$0")"
TARGET=wasm32-unknown-unknown

cargo build --release --target $TARGET --manifest-path shaper/Cargo.toml
wasm-opt -O3 --all-features -o docs/shaper.wasm \
  shaper/target/$TARGET/release/inception_shaper.wasm

# The font's module runs in other people's interpreters (wasmi, wamr), so only
# the features that Rust itself already emits are allowed here.
cargo build --release --target $TARGET --manifest-path inception/Cargo.toml
wasm-opt -O3 --enable-bulk-memory --enable-sign-ext \
  --enable-nontrapping-float-to-int --enable-mutable-globals \
  --enable-reference-types --enable-multivalue \
  -o inception/inception.wasm inception/target/$TARGET/release/inception.wasm
python3 inception/build_font.py font/Inception-original.ttf \
  inception/inception.wasm docs/Inception-VF.ttf
