#!/usr/bin/env python3
"""打测试版（beta）时把版本号临时写进各平台壳的 Cargo.toml 与 Cargo.lock。只在 release.yml 里跑，不提交。

  stamp_version.py 0.4.3-beta.1

仓库里一直是 `0.4.3-dev`，测试版的版本号只在标签上。改过的文件标成 assume-unchanged，
打包脚本与 build.rs 才不会把工作区当成有改动、给短哈希加 `+`。
Cargo.lock 直接改文本：`cargo update --offline` 要本机有全部依赖的索引，干净的 runner 上没有。
"""

from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

MANIFESTS = [
    "apps/macos/Cargo.toml",
    "apps/windows/server/Cargo.toml",
    "apps/windows/tsf/Cargo.toml",
    "apps/windows/settings/Cargo.toml",
    "apps/linux/server/Cargo.toml",
    "apps/android/core/Cargo.toml",
    "apps/settings/Cargo.toml",
]


def replace_once(text: str, pattern: str, new: str, where: str) -> str:
    text, count = re.subn(pattern, lambda m: m[1] + new + m[2], text, flags=re.MULTILINE)
    if count != 1:
        sys.exit(f"{where}：应当正好改一处版本号，实际 {count} 处")
    return text


def read(path: Path) -> str:
    return path.read_bytes().decode("utf-8")


def main() -> None:
    if len(sys.argv) != 2 or not re.fullmatch(r"\d+\.\d+\.\d+-beta\.[1-9]\d*", sys.argv[1]):
        sys.exit("用法：stamp_version.py <主.次.补丁-beta.N>")
    version = sys.argv[1]
    dev = re.escape(version.split("-")[0] + "-dev")

    lock_path = ROOT / "Cargo.lock"
    lock = read(lock_path)
    changed = ["Cargo.lock"]
    for manifest in MANIFESTS:
        path = ROOT / manifest
        text = read(path)
        # 单平台的测试版里，别的平台可以停在另一个版本号上
        if not re.search(rf'^version = "{dev}"', text, re.MULTILINE):
            print(f"{manifest} 不是 {version.split('-')[0]}-dev，不动")
            continue
        name = re.search(r'^name = "([^"]+)"', text, re.MULTILINE)[1]
        path.write_bytes(replace_once(text, rf'^(version = "){dev}(")', version, manifest).encode("utf-8"))
        entry = rf'^(name = "{re.escape(name)}"\r?\nversion = "){dev}(")'
        lock = replace_once(lock, entry, version, f"Cargo.lock 的 {name}")
        changed.append(manifest)
    lock_path.write_bytes(lock.encode("utf-8"))
    subprocess.run(["git", "update-index", "--assume-unchanged", *changed], cwd=ROOT, check=True)
    print(f"{version}：改了 {len(changed) - 1} 个 Cargo.toml 与 Cargo.lock")


if __name__ == "__main__":
    main()
