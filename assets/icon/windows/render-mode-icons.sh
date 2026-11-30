#!/usr/bin/env bash
# 把任务栏中 / 英 / 越 / A 图标的 SVG 栅格化成四档 DPI 的 8 位 alpha 蒙版，DLL 用 include_bytes! 嵌入，运行时按主题填色。
# 16 / 20 用 Medium 字重的 mode-<名>-small.svg，24 / 32 用 Regular 的 mode-<名>.svg：同一字重在小档偏虚、大档偏粗。
#   assets/icon/windows/render-mode-icons.sh      # 需要 rsvg-convert 与 magick
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
OUT="$ROOT/apps/windows/tsf/resources/mode"
mkdir -p "$OUT"
for name in zh en vi caps; do
  for size in 16 20 24 32; do
    svg="$ROOT/assets/icon/windows/mode-$name.svg"
    [ "$size" -le 20 ] && svg="$ROOT/assets/icon/windows/mode-$name-small.svg"
    rsvg-convert -w "$size" -h "$size" "$svg" -o "$OUT/tmp.png"
    magick "$OUT/tmp.png" -alpha extract -depth 8 "gray:$OUT/$name-$size.alpha"
  done
done
rm -f "$OUT/tmp.png"
ls -l "$OUT"
