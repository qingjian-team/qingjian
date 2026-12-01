#!/usr/bin/env python3
"""把 CHANGELOG.md 里较早的版本挪进往期目录，可顺手在顶上加下一版的「未发布」节。

  rotate_changelog.py                     # 只留「未发布」与最近发布的一版，更早的每版写成 docs/changelog/<版本>.md
  rotate_changelog.py --next 0.3.7        # 同上，再在顶上加「## 0.3.7 · 未发布 · stable」

发版后改成下一个开发版的那个提交里跑（docs/notes/release.md 第 6 步）。每节原样搬走，文件内容就是那一节；
目标文件已存在、或顶上已有「未发布」节又给了 --next 时报错退出，什么都不改。
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

HEADING = re.compile(r"^##\s+(?P<version>\S+)\s*·\s*(?P<date>\S+)\s*·\s*(?P<channel>\S+)\s*$")


def split_sections(text: str) -> tuple[str, list[tuple[str, bool, str]]]:
    """开头的说明，与每节的 (版本, 是否未发布, 原文)；原文从标题行起、到下一节标题前，去掉末尾空行。"""
    lines = text.splitlines()
    starts = [i for i, line in enumerate(lines) if line.startswith("## ")]
    if not starts:
        return text, []
    preamble = "\n".join(lines[: starts[0]]).rstrip() + "\n"
    sections = []
    for index, start in enumerate(starts):
        end = starts[index + 1] if index + 1 < len(starts) else len(lines)
        m = HEADING.match(lines[start])
        if not m:
            sys.exit(f"标题格式不对：{lines[start]}")
        body = "\n".join(lines[start:end]).rstrip() + "\n"
        sections.append((m["version"], m["date"] == "未发布", body))
    return preamble, sections


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--changelog", type=Path, default=Path("CHANGELOG.md"))
    ap.add_argument("--next", metavar="VERSION", help="在顶上加这一版的「未发布」节（渠道 stable）")
    args = ap.parse_args()

    preamble, sections = split_sections(args.changelog.read_text(encoding="utf-8"))
    history = args.changelog.parent / "docs" / "changelog"
    released = [section for section in sections if not section[1]]
    keep_released = released[:1]
    moving = released[1:]
    unreleased = [section for section in sections if section[1]]

    if args.next and unreleased:
        sys.exit(f"顶上已经有未发布的 {unreleased[0][0]}，不再加 {args.next}")
    clashes = [history / f"{version}.md" for version, _, _ in moving if (history / f"{version}.md").exists()]
    if clashes:
        sys.exit("这些往期文件已存在，先核对再挪：" + "、".join(str(path) for path in clashes))

    if moving:
        history.mkdir(parents=True, exist_ok=True)
    for version, _, body in moving:
        (history / f"{version}.md").write_text(body, encoding="utf-8")

    head = [f"## {args.next} · 未发布 · stable\n"] if args.next else []
    kept = head + [body for _, _, body in unreleased + keep_released]
    args.changelog.write_text(preamble + "\n" + "\n".join(kept), encoding="utf-8")
    print(f"挪出 {len(moving)} 个版本到 {history}；{args.changelog} 留下 {len(kept)} 节")


if __name__ == "__main__":
    main()
