#!/usr/bin/env bash
set -euo pipefail

# 打 TestFlight 用的归档：编 Rust、备数据、xcodebuild archive，再检查包里有没有不该出现的东西。只归档，不上传。
# 用法：apps/ios/scripts/archive.sh [--unsigned] [输出目录，缺省 target/ios]
# --unsigned：不签名、允许用样例词库，给没有证书和产品数据的机器（CI）验证能不能编过。

UNSIGNED=0
if [[ "${1:-}" == "--unsigned" ]]; then
  UNSIGNED=1
  shift
fi

IOS_DIR="$(cd "$(dirname "$0")/.." && pwd)"
REPO_ROOT="$(cd "$IOS_DIR/../.." && pwd)"
OUT_DIR="${1:-$REPO_ROOT/target/ios}"
ARCHIVE="$OUT_DIR/Qingjian.xcarchive"

# 构建号要逐次变大：用 main 上的提交数
BUILD_NUMBER="$(git -C "$REPO_ROOT" rev-list --count HEAD)"
REVISION="$(git -C "$REPO_ROOT" rev-parse --short=7 HEAD)"
[[ -z "$(git -C "$REPO_ROOT" status --porcelain)" ]] || REVISION="$REVISION+"

"$IOS_DIR/build-rust.sh"
"$IOS_DIR/prepare-data.sh"
(( UNSIGNED )) || [[ -f "$IOS_DIR/Resources/Data/dict.qj" ]] || { echo "缺随包词库，打出来的是样例数据" >&2; exit 1; }

SIGNING=()
(( UNSIGNED )) && SIGNING=(CODE_SIGNING_ALLOWED=NO)

mkdir -p "$OUT_DIR"
rm -rf "$ARCHIVE"
xcodebuild archive \
  -project "$IOS_DIR/QingjianIOS.xcodeproj" \
  -scheme QingjianIOS \
  -configuration Release \
  -destination generic/platform=iOS \
  -archivePath "$ARCHIVE" \
  CURRENT_PROJECT_VERSION="$BUILD_NUMBER" \
  QJ_SOURCE_REVISION="$REVISION" \
  ${SIGNING[@]+"${SIGNING[@]}"} \
  -quiet

"$IOS_DIR/scripts/check-archive.sh" "$ARCHIVE"
echo "==> ${ARCHIVE}（构建 ${BUILD_NUMBER}，${REVISION}）"
