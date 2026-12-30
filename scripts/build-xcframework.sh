#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"

PROFILE="debug"
CARGO_FLAG=""
if [[ "${1:-}" == "--release" ]]; then
    PROFILE="release"
    CARGO_FLAG="--release"
fi

echo "==> Building focal-ffi for macOS, iOS Simulator, and iOS Device ($PROFILE)..."
cargo build -p focal-ffi $CARGO_FLAG --target aarch64-apple-darwin
cargo build -p focal-ffi $CARGO_FLAG --target aarch64-apple-ios-sim
cargo build -p focal-ffi $CARGO_FLAG --target aarch64-apple-ios

GEN_DIR="$ROOT_DIR/crates/focal-ffi/swift/Generated"
HEADERS_DIR="$GEN_DIR/Headers"
XCFRAMEWORK="$GEN_DIR/FocalCoreFFI.xcframework"

rm -rf "$HEADERS_DIR" "$XCFRAMEWORK"
mkdir -p "$HEADERS_DIR"

echo "==> Generating Swift bindings via uniffi-bindgen..."
cargo run -p focal-ffi --bin uniffi-bindgen -- generate \
    --library "$ROOT_DIR/target/aarch64-apple-darwin/$PROFILE/libfocal_ffi.dylib" \
    --language swift \
    --out-dir "$GEN_DIR"

cp "$GEN_DIR/focal_ffi.swift" "$ROOT_DIR/crates/focal-ffi/swift/Sources/FocalCore/focal_ffi.swift"
cp "$GEN_DIR/focal_ffiFFI.h" "$HEADERS_DIR/focal_ffiFFI.h"
cp "$GEN_DIR/focal_ffiFFI.modulemap" "$HEADERS_DIR/module.modulemap"
cp "$GEN_DIR/focal_ffiFFI.h" "$ROOT_DIR/crates/focal-ffi/swift/Sources/focal_ffiFFI/include/focal_ffiFFI.h"
cp "$GEN_DIR/focal_ffiFFI.modulemap" "$ROOT_DIR/crates/focal-ffi/swift/Sources/focal_ffiFFI/include/module.modulemap"
cp "$ROOT_DIR/target/aarch64-apple-darwin/$PROFILE/libfocal_ffi.a" "$GEN_DIR/libfocal_ffi.a"

echo "==> Creating FocalCoreFFI.xcframework..."
xcodebuild -create-xcframework \
    -library "$ROOT_DIR/target/aarch64-apple-darwin/$PROFILE/libfocal_ffi.a" -headers "$HEADERS_DIR" \
    -library "$ROOT_DIR/target/aarch64-apple-ios-sim/$PROFILE/libfocal_ffi.a" -headers "$HEADERS_DIR" \
    -library "$ROOT_DIR/target/aarch64-apple-ios/$PROFILE/libfocal_ffi.a" -headers "$HEADERS_DIR" \
    -output "$XCFRAMEWORK"

echo "==> Done: $XCFRAMEWORK"
