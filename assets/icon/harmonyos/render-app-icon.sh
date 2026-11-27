#!/usr/bin/env bash
# 把鸿蒙应用图标栅格化进 ohos 工程的资源目录（生成物随仓库提交）。
#   assets/icon/harmonyos/render-app-icon.sh      # 需要 rsvg-convert 与 python(Pillow)
# 产出：
#   entry/.../media/background.png  分层图标背景层，1024×1024 纯方形（圆角由启动器统一裁切）
#   entry/.../media/foreground.png   分层图标前景层，1024×1024 透明底竹简 glyph
#   entry/.../media/startIcon.png    启动页图标，512×512 圆角方块（四角透明）
#   AppScope/.../background.png 与 foreground.png 同 entry 的两份
# 图形与 macOS / Windows 端 app.svg 同源：深绿底 + 五根白竹简 + 一根 #94BE52 点缀。
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
SRC="$ROOT/assets/icon/harmonyos"
ENTRY="$ROOT/apps/ohos/entry/src/main/resources/base/media"
APPSCOPE="$ROOT/apps/ohos/AppScope/resources/base/media"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

rsvg-convert -w 1024 -h 1024 "$SRC/background.svg" -o "$TMP/background.png"
rsvg-convert -w 1024 -h 1024 "$SRC/foreground.svg" -o "$TMP/foreground.png"
# 启动图标先按 1024 栅格化再缩到 512，圆角与曲线的锯齿更小
rsvg-convert -w 1024 -h 1024 "$SRC/startIcon.svg" -o "$TMP/startIcon_1024.png"

python3 -I - "$TMP" "$ENTRY" "$APPSCOPE" <<'PY'
import sys
from PIL import Image

tmp, entry, appscope = sys.argv[1:4]

bg = Image.open(f"{tmp}/background.png").convert("RGBA")
fg = Image.open(f"{tmp}/foreground.png").convert("RGBA")
assert bg.size == (1024, 1024) and fg.size == (1024, 1024)

start = Image.open(f"{tmp}/startIcon_1024.png").convert("RGBA").resize((512, 512), Image.LANCZOS)

for out_dir, with_start in ((entry, True), (appscope, False)):
    bg.save(f"{out_dir}/background.png")
    fg.save(f"{out_dir}/foreground.png")
    if with_start:
        start.save(f"{out_dir}/startIcon.png")
    print(f"wrote {out_dir}")
PY
