#!/usr/bin/env bash
set -euo pipefail

# Unified Rust <-> Swift FFI build script.
# Usage:
#   ./scripts/build-ios-ffi.sh                # Full XCFramework (macOS + iOS Sim + iOS Device)
#   ./scripts/build-ios-ffi.sh --macos-only   # Fast macOS-only build + swift test
#   ./scripts/build-ios-ffi.sh --release      # Release XCFramework

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"

PROFILE="debug"
CARGO_FLAG=""
MACOS_ONLY=false

for arg in "$@"; do
    case "$arg" in
        --release) PROFILE="release"; CARGO_FLAG="--release" ;;
        --macos-only) MACOS_ONLY=true ;;
        *) echo "Unknown option: $arg" >&2; exit 1 ;;
    esac
done

SWIFT_DIR="$ROOT_DIR/crates/focal-ffi/swift"
GEN_DIR="$SWIFT_DIR/Generated"
HEADERS_DIR="$GEN_DIR/Headers"
XCFRAMEWORK="$GEN_DIR/FocalCoreFFI.xcframework"

mkdir -p "$GEN_DIR" "$HEADERS_DIR" "$SWIFT_DIR/Sources/FocalCore" "$SWIFT_DIR/Sources/focal_ffiFFI/include"

echo "==> Building focal-ffi for macOS ($PROFILE)..."
cargo build -p focal-ffi $CARGO_FLAG --target aarch64-apple-darwin

echo "==> Generating Swift bindings via uniffi-bindgen..."
cargo run -p focal-ffi --bin uniffi-bindgen -- generate \
    --library "$ROOT_DIR/target/aarch64-apple-darwin/$PROFILE/libfocal_ffi.dylib" \
    --language swift \
    --out-dir "$GEN_DIR"

cp "$GEN_DIR/focal_ffi.swift" "$SWIFT_DIR/Sources/FocalCore/focal_ffi.swift"
cp "$GEN_DIR/focal_ffiFFI.h" "$HEADERS_DIR/focal_ffiFFI.h"
cp "$GEN_DIR/focal_ffiFFI.modulemap" "$HEADERS_DIR/module.modulemap"
cp "$GEN_DIR/focal_ffiFFI.h" "$SWIFT_DIR/Sources/focal_ffiFFI/include/focal_ffiFFI.h"
cp "$GEN_DIR/focal_ffiFFI.modulemap" "$SWIFT_DIR/Sources/focal_ffiFFI/include/module.modulemap"
cp "$ROOT_DIR/target/aarch64-apple-darwin/$PROFILE/libfocal_ffi.a" "$GEN_DIR/libfocal_ffi.a"

if [[ "$MACOS_ONLY" == "true" ]]; then
    # Remove any stale XCFramework so Package.swift links the freshly built libfocal_ffi.a.
    rm -rf "$XCFRAMEWORK"
    echo "==> Running swift test in crates/focal-ffi/swift..."
    (cd "$SWIFT_DIR" && swift test)
    exit 0
fi

echo "==> Building focal-ffi for iOS Simulator and iOS Device ($PROFILE)..."
cargo build -p focal-ffi $CARGO_FLAG --target aarch64-apple-ios-sim
cargo build -p focal-ffi $CARGO_FLAG --target aarch64-apple-ios

echo "==> Creating FocalCoreFFI.xcframework..."
rm -rf "$XCFRAMEWORK"
xcodebuild -create-xcframework \
    -library "$ROOT_DIR/target/aarch64-apple-darwin/$PROFILE/libfocal_ffi.a" -headers "$HEADERS_DIR" \
    -library "$ROOT_DIR/target/aarch64-apple-ios-sim/$PROFILE/libfocal_ffi.a" -headers "$HEADERS_DIR" \
    -library "$ROOT_DIR/target/aarch64-apple-ios/$PROFILE/libfocal_ffi.a" -headers "$HEADERS_DIR" \
    -output "$XCFRAMEWORK"

echo "==> Running swift test in crates/focal-ffi/swift..."
(cd "$SWIFT_DIR" && swift test)

echo "==> Done: $XCFRAMEWORK"
