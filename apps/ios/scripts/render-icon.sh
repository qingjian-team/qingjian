#!/usr/bin/env bash
# 从 assets/icon/qingjian-mark.svg 生成 iOS 桌面图标（Any / Dark / Tinted 三套 1024×1024 不透明 PNG）。
# iOS 自动裁切超椭圆圆角，因此源图必须铺满整张 1024×1024 画布且去除 alpha 通道。
# 用法：apps/ios/scripts/render-icon.sh（需要 rsvg-convert 与 magick）
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../../.." && pwd)"
SRC_SVG="$REPO_ROOT/assets/icon/qingjian-mark.svg"
OUT_DIR="$SCRIPT_DIR/../App/Assets.xcassets/AppIcon.appiconset"
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

mkdir -p "$OUT_DIR"

# 提取标准「青」矢量组，确保与品牌图标 100% 同源
MARK_GROUP="$(sed -n 's/.*\(<g [^>]*>.*<\/g>\).*/\1/p' "$SRC_SVG")"
if [[ -z "$MARK_GROUP" ]]; then
  echo "error: failed to extract <g> mark from $SRC_SVG" >&2
  exit 1
fi

# 1. 标准 / 浅色图标（竹青 #336F33 铺满底 + 白字 + #A9D98B 燕尾）
cat > "$TMP_DIR/light.svg" <<EOF
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">
  <rect x="0" y="0" width="1024" height="1024" fill="#336F33"/>
  $MARK_GROUP
</svg>
EOF
rsvg-convert -w 1024 -h 1024 "$TMP_DIR/light.svg" -o "$TMP_DIR/light-raw.png"
magick "$TMP_DIR/light-raw.png" -background "#336F33" -alpha remove -alpha off PNG24:"$OUT_DIR/AppIcon-1024.png"

# 2. 深色桌面图标（深竹墨底 #1A281D + 柔和亮竹青字形，适配 iOS 18+ 深色图标模式）
DARK_GROUP="${MARK_GROUP//stroke=\"#FFFFFF\"/stroke=\"#E6F2E6\"}"
DARK_GROUP="${DARK_GROUP//fill=\"#A9D98B\"/fill=\"#8ED178\"}"
cat > "$TMP_DIR/dark.svg" <<EOF
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">
  <rect x="0" y="0" width="1024" height="1024" fill="#1A281D"/>
  $DARK_GROUP
</svg>
EOF
rsvg-convert -w 1024 -h 1024 "$TMP_DIR/dark.svg" -o "$TMP_DIR/dark-raw.png"
magick "$TMP_DIR/dark-raw.png" -background "#1A281D" -alpha remove -alpha off PNG24:"$OUT_DIR/AppIcon-1024-dark.png"

# 3. 色调桌面图标（纯黑底 + 灰度字形，适配 iOS 18+ Tinted 模式）
TINTED_GROUP="${MARK_GROUP//fill=\"#A9D98B\"/fill=\"#CCCCCC\"}"
cat > "$TMP_DIR/tinted.svg" <<EOF
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">
  <rect x="0" y="0" width="1024" height="1024" fill="#000000"/>
  $TINTED_GROUP
</svg>
EOF
rsvg-convert -w 1024 -h 1024 "$TMP_DIR/tinted.svg" -o "$TMP_DIR/tinted-raw.png"
magick "$TMP_DIR/tinted-raw.png" -background "#000000" -alpha remove -alpha off PNG24:"$OUT_DIR/AppIcon-1024-tinted.png"

echo "==> Rendered iOS AppIcon assets into $OUT_DIR"
magick identify "$OUT_DIR"/AppIcon-1024*.png
