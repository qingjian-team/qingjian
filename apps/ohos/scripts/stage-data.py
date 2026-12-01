#!/usr/bin/env python3
"""鸿蒙随包数据：data/generated/ 的产品数据优先，没有就退回 assets/sample/ 样例（与安卓 stageData、mac bundle.sh 同一规矩）。

    python apps/ohos/scripts/stage-data.py   # 取好产品数据后（tools/release/data-fetch.sh）构建前跑一次

把文件拷进 entry/src/main/resources/rawfile/data/ 并写 manifest.json（文件名 → 字节数）；
DataBootstrap 启动时按 manifest 比对沙箱里已解的版本，变了才重解（产品数据上百 MB，不能每次启动都重写）。
"""

from __future__ import annotations

import json
import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent.parent
GENERATED = ROOT / "data/generated"
RAWFILE = ROOT / "apps/ohos/entry/src/main/resources/rawfile"
DATA = RAWFILE / "data"
# 随包词库按 tools/release/dicts.lock 从词库仓库取；鸿蒙没有越南语输入，不带越南语两本，
# 其余释义表与领域词库在设置里下载。wubi86 从 schemes/ 拿出来放数据目录顶层（壳找 data_dir/wubi86.qj）。
PRODUCT = ["dict.qj", "lm.qj", "glossary-en.qj", "glossary-zh.qj", "english.qj", "dicts/idioms.qj", "dicts/general.qj"]
SAMPLE = ["dict.tsv", "glossary-en.tsv", "english.tsv"]
ALWAYS = ["emoji-zh.tsv", "emoji-en.tsv"]
# 手写识别模型（ochwpro，assets/handwriting，转换脚本 tools/ochw-convert）：没转出来就跳过，
# 手写面板提示「模型未就绪」，入口不灰（docs/design/harmony-handwriting.md）
HANDWRITING = ["handwriting/ochw_model_fp16.safetensors", "handwriting/char_index.json"]


def copy_into(source: Path, rel: str, target_rel: str | None = None) -> None:
    origin = source / rel
    if not origin.is_file():
        sys.exit(f"{origin} 缺失；先跑 tools/release/data-fetch.sh 或检查 assets/")
    target = DATA / (target_rel or rel)
    target.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(origin, target)


def main() -> int:
    generated = (GENERATED / "dict.qj").is_file()
    DATA.mkdir(parents=True, exist_ok=True)
    # 换回样例时清掉残留的产品 .qj（.qj 优先于同名 TSV，留着会压过样例）；样例 TSV 入库，与产品并存不冲突
    if not generated:
        for stale in DATA.rglob("*.qj"):
            stale.unlink()
    if generated:
        for rel in PRODUCT:
            copy_into(GENERATED, rel)
        copy_into(GENERATED / "schemes", "wubi86.qj")
    else:
        for rel in SAMPLE:
            copy_into(ROOT / "assets/sample", rel)
    for rel in ALWAYS:
        copy_into(ROOT / "assets/emoji", rel)
    for rel in HANDWRITING:
        if (ROOT / "assets" / rel).is_file():
            copy_into(ROOT / "assets", rel)
    for rel in sorted((ROOT / "assets/levels").glob("levels-*.tsv")):
        copy_into(ROOT / "assets/levels", rel.name)
    # 键一律 / 分隔（鸿蒙 rawfile 路径不认 Windows 反斜杠）；manifest 不算自己
    manifest = {p.relative_to(DATA).as_posix(): p.stat().st_size
                for p in sorted(DATA.rglob("*")) if p.is_file() and p.name != "manifest.json"}
    (DATA / "manifest.json").write_text(json.dumps(manifest), "utf-8")
    total = sum(manifest.values())
    print(f"随包数据 {len(manifest)} 个文件，共 {total / 1048576:.1f} MB：\n  " + "\n  ".join(manifest))
    return 0


if __name__ == "__main__":
    sys.exit(main())
