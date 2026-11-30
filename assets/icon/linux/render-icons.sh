#!/usr/bin/env bash
# 把应用图标栅格化成 freedesktop hicolor 各档 PNG，字形分档同 Windows（windows/render-app-icon.sh）：
# 16 用像素版 app-16.svg，22–32 用小尺寸版 app-small.svg，48 起用 app.svg。
# 生成物随仓库提交（hicolor/ 下八档），安装与 AUR 打包都不依赖栅格化工具；只有改了源图才需要重跑。
#   assets/icon/linux/render-icons.sh        # 需要 rsvg-convert
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
SRC="$ROOT/assets/icon/windows"
OUT="$ROOT/assets/icon/linux/hicolor"
# 16/22/24 是状态栏托盘实际会查的尺寸，32/48/64 给菜单与通知，128/256 给应用中心与高分屏。
for size in 16 22 24 32 48 64 128 256; do
  if [ "$size" -le 16 ]; then svg=app-16.svg; elif [ "$size" -le 32 ]; then svg=app-small.svg; else svg=app.svg; fi
  dir="$OUT/${size}x${size}/apps"
  mkdir -p "$dir"
  rsvg-convert -w "$size" -h "$size" "$SRC/$svg" -o "$dir/qingjian.png"
done
