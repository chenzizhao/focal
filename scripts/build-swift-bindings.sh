#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SWIFT_DIR="$ROOT/crates/focal-ffi/swift"
GEN_DIR="$SWIFT_DIR/Generated"
FFI_INCLUDE_DIR="$SWIFT_DIR/Sources/focal_ffiFFI/include"
SWIFT_SRC_DIR="$SWIFT_DIR/Sources/FocalCore"

PROFILE="debug"
if [[ "${1:-}" == "--release" ]]; then
    PROFILE="release"
fi

cd "$ROOT"

echo "==> Building focal-ffi ($PROFILE)..."
if [[ "$PROFILE" == "release" ]]; then
    cargo build -p focal-ffi --lib --release
else
    cargo build -p focal-ffi --lib
fi

LIB_DIR="$ROOT/target/$PROFILE"
DYLIB="$LIB_DIR/libfocal_ffi.dylib"
STATICLIB="$LIB_DIR/libfocal_ffi.a"

mkdir -p "$GEN_DIR" "$FFI_INCLUDE_DIR" "$SWIFT_SRC_DIR"

echo "==> Generating Swift bindings via uniffi-bindgen..."
cargo run -p focal-ffi --bin uniffi-bindgen -- generate \
    --library "$DYLIB" \
    --language swift \
    --out-dir "$GEN_DIR"

cp "$GEN_DIR/focal_ffiFFI.h" "$FFI_INCLUDE_DIR/focal_ffiFFI.h"
cp "$GEN_DIR/focal_ffiFFI.modulemap" "$FFI_INCLUDE_DIR/module.modulemap"
cp "$GEN_DIR/focal_ffi.swift" "$SWIFT_SRC_DIR/focal_ffi.swift"
cp "$STATICLIB" "$GEN_DIR/libfocal_ffi.a"

echo "==> Running swift test in crates/focal-ffi/swift..."
(cd "$SWIFT_DIR" && swift test)
