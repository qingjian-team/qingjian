#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
OUT_DIR="$SCRIPT_DIR/RustBridge"
TARGET="${1:-aarch64-apple-ios}"
PROFILE="${2:-release}"
# 与 Xcode 工程的最低系统一致；不设的话依赖里的 C / 汇编按 SDK 版本编
export IPHONEOS_DEPLOYMENT_TARGET=16.0

mkdir -p "$OUT_DIR"

if [[ "$PROFILE" == "release" ]]; then
  CARGO_FLAGS=(--release)
  PROFILE_DIR="release"
else
  CARGO_FLAGS=()
  PROFILE_DIR="debug"
fi

echo "==> Building qingjian-mobile (extension, network-free) for $TARGET ($PROFILE)"
cargo build \
  --manifest-path "$REPO_ROOT/Cargo.toml" \
  -p qingjian-mobile \
  --locked \
  --target "$TARGET" \
  "${CARGO_FLAGS[@]}"

cp "$REPO_ROOT/target/$TARGET/$PROFILE_DIR/libqingjian_mobile.a" "$OUT_DIR/libqingjian_mobile.a"
cp "$REPO_ROOT/crates/qingjian-mobile/include/qingjian_mobile.h" "$OUT_DIR/qingjian_mobile.h"

echo "==> Building qingjian-mobile (host-services) for $TARGET ($PROFILE)"
cargo build \
  --manifest-path "$REPO_ROOT/Cargo.toml" \
  -p qingjian-mobile \
  --locked \
  --features host-services \
  --target "$TARGET" \
  "${CARGO_FLAGS[@]}"

cp "$REPO_ROOT/target/$TARGET/$PROFILE_DIR/libqingjian_mobile.a" "$OUT_DIR/libqingjian_mobile_host.a"
cp "$REPO_ROOT/crates/qingjian-mobile/include/qingjian_mobile_host.h" "$OUT_DIR/qingjian_mobile_host.h"

ls -lh "$OUT_DIR/libqingjian_mobile.a" "$OUT_DIR/libqingjian_mobile_host.a"
echo "==> Done: $OUT_DIR"
