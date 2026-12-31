#!/usr/bin/env python3
"""从 CHANGELOG.md 与 GitHub Releases 生成官网下载页用的 releases.json。

  releases_json.py --changelog CHANGELOG.md --repo owner/name --api-json releases.api.json --meta-dir meta/ --out releases.json
  releases_json.py --changelog CHANGELOG.md --notes-for 0.1.0      # 只打印某版本的更新日志（给 gh release create 用）
  releases_json.py --check                                         # 按写法约定检查全部版本，有问题打警告

CHANGELOG.md 只留「未发布」与最近发布的一版，更早的每版一个文件放在往期目录（缺省是它旁边的 docs/changelog/，
不存在就只读 CHANGELOG.md），文件内容就是原来那一节；两处的版本合起来读，同一个版本出现两次直接报错。

CHANGELOG.md 的格式（一个版本一节，日期与发布渠道写在标题里，正文是一行一条的列表）：

  ## 0.1.3 · 2026-09-18 · stable

  网盘：[夸克网盘](https://pan.quark.cn/s/…)

  - 整句输入……
  - 候选旁有词性和译词……

「网盘：」一行可选，放 GitHub 下载不方便时的镜像（Markdown 链接，多个用空格隔开）：不进 notes，单独输出成 mirrors，
官网单独渲染成按钮；--notes-for 把它放在更新日志前面，GitHub Release 页照样看得到。

条目的写法约定（官网下载页按它分块，见 docs/notes/release.md「更新日志的写法」）：开头加粗的是重点，
只属于一个平台的加 `Windows：` `macOS：` `Linux：` `Android：` 前缀，修复合成一条「修：」用「；」隔开。
--notes-for 与 --check 会对不合约定的写法打警告，不拦发版。

渠道只能是 alpha / beta / rc / stable，是**更新渠道**：定期发的版本标 stable，中间放给测试者的版本标 alpha / beta / rc，
版本号带对应的预发布后缀（`0.1.4-beta.1`）。CHANGELOG 里没有的测试版，更新日志取 GitHub Release 说明里第一个标题之前的条目，
渠道取版本号后缀（见 beta-notes.sh）。latest 是最新的正式版。api-json 是 `gh api repos/<repo>/releases --paginate` 的输出（数组）。
只取 tag 形如 [平台-]v<版本> 的非草稿发布（平台前缀可选：macos- / windows- / linux- / android-，各平台壳版本号独立），安装包按文件名识别平台与架构，其他附件（SHA256SUMS、build-info.json、releases.json 本身）不列。
meta-dir 下每个 tag 一个目录，放那次发布的 SHA256SUMS（每个包的 sha256）与 build-info.json（提交哈希、构建时间、工具链），
没有就对应字段留空。输出结构与官网 src/lib/releases.ts 的 Release / Asset 类型对应：

  {
    "schema_version": 1,
    "generated": "2026-09-07T12:00:00Z",
    "repository": "owner/name",
    "latest": "0.1.0",
    "releases": [
      {
        "version": "0.1.3", "date": "2026-09-18", "channel": "stable", "notes": ["…"],
        "mirrors": [{"name": "夸克网盘", "url": "https://pan.quark.cn/s/…"}],
        "commit": "869ad00…（40 位）", "built_at": "2026-09-07T08:38:12Z", "toolchain": "rustc 1.96.0 (…)",
        "assets": [
          {"platform": "macos", "arch": "Apple Silicon", "cpu": "arm64", "file": "qingjian-0.1.3-macos-arm64.pkg",
           "url": "https://github.com/…/releases/download/macos-v0.1.3/qingjian-0.1.3-macos-arm64.pkg",
           "mirror_urls": ["https://gitlab.com/…/qingjian-0.1.3-macos-arm64.pkg"], "size": 123456, "sha256": "…"}
        ]
      }
    ]
  }
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from datetime import datetime, timezone
from pathlib import Path

HEADING = re.compile(r"^##\s+(?P<version>\d+\.\d+\.\d+(?:-[0-9A-Za-z.]+)?)\s*·\s*(?P<date>\d{4}-\d{2}-\d{2}|未发布)\s*·\s*(?P<channel>\S+)\s*$")
MIRROR_LINE = re.compile(r"^网盘[：:]")
MIRROR_LINK = re.compile(r"\[(?P<name>[^\]]+)\]\((?P<url>https?://[^)\s]+)\)")
TAG = re.compile(r"^(?:(?:macos|windows|linux|android)-)?v(\d+\.\d+\.\d+(?:-[0-9A-Za-z.]+)?)$")
CHANNELS = ("alpha", "beta", "rc", "stable")
# 写法检查：平台前缀只认这四个英文名加全角冒号，下面这些近似写法官网认不出或不统一
PLATFORM_PREFIX = re.compile(r"^(Windows|macOS|Linux|Android)：")
LOOSE_PREFIX = re.compile(r"^(安卓|苹果|Win|Mac|windows|macos|MacOS|linux|android|Windows|macOS|Linux|Android)\s*[：:]")
# 同一个包在 GitLab 上的地址（发版后手动传，见 docs/notes/release.md）；还没传或没有的，客户端连不上就用 GitHub 的
GITLAB_PACKAGE = "https://gitlab.com/api/v4/projects/qingjian-team%2Fqingjian/packages/generic/qingjian/{tag}/{file}"
# 只加字段不用动；改了已有字段的含义或结构才加一，旧客户端见到不认识的号就不读
SCHEMA_VERSION = 1

# 安装包文件名 → 平台、架构说明（给人看）、CPU（给程序比对）；不匹配的附件不进列表。
# 同一平台的包按这里的先后排，官网主按钮给排在前面的那个（Linux 给 AppImage，tar.gz 作小字链接）。
# 0.1.3 起文件名是 qingjian-<版本>-<平台>-<cpu>[-setup].<扩展名>，AppImage、deb、rpm 也一样（deb、rpm 不进列表）；
# 最后三条认 0.1.2 及更早的旧名。
ASSET_KINDS = [
    (re.compile(r"^qingjian-.+-macos-arm64\.pkg$"), "macos", "Apple Silicon", "arm64"),
    (re.compile(r"^qingjian-.+-macos-x86_64\.pkg$"), "macos", "Intel", "x86_64"),
    (re.compile(r"^qingjian-.+-windows-x86_64-setup\.exe$"), "windows", "x64", "x86_64"),
    (re.compile(r"^qingjian-.+-linux-x86_64\.AppImage$"), "linux", "x64 AppImage", "x86_64"),
    (re.compile(r"^qingjian-.+-linux-x86_64\.tar\.gz$"), "linux", "x64 tar.gz", "x86_64"),
    (re.compile(r"^qingjian-.+-android-arm64\.apk$"), "android", "arm64", "arm64"),
    (re.compile(r"^Qingjian-.+-arm64\.pkg$"), "macos", "Apple Silicon", "arm64"),
    (re.compile(r"^Qingjian-.+-x86_64\.pkg$"), "macos", "Intel", "x86_64"),
    (re.compile(r"^Qingjian-.+-Setup\.exe$"), "windows", "x64", "x86_64"),
]


def parse_changelog(path: Path, unreleased: bool = False) -> dict[str, dict]:
    """按版本号收集 {version: {date, channel, notes, mirrors, stray}}；unreleased 时连「未发布」那节也收（日期为空）。
    stray 是节里既不是条目也不是「网盘：」的非空行，这些行不会进任何地方，检查时提示。"""
    entries: dict[str, dict] = {}
    current: dict | None = None
    for raw in path.read_text(encoding="utf-8").splitlines():
        line = raw.rstrip()
        if line.startswith("## "):
            m = HEADING.match(line)
            if not m:
                sys.exit(f"CHANGELOG 标题格式不对，应为「## 版本 · YYYY-MM-DD/未发布 · 渠道」：{line}")
            if m["channel"] not in CHANNELS:
                sys.exit(f"渠道只能是 {' / '.join(CHANNELS)}：{line}")
            if m["date"] == "未发布" and not unreleased:
                current = None
                continue
            if m["version"] in entries:
                sys.exit(f"{path} 里 {m['version']} 出现了两次")
            date = "" if m["date"] == "未发布" else m["date"]
            current = {"date": date, "channel": m["channel"], "notes": [], "mirrors": [], "stray": []}
            entries[m["version"]] = current
        elif current is None:
            continue
        elif line.startswith("- "):
            current["notes"].append(line[2:].strip())
        elif MIRROR_LINE.match(line):
            current["mirrors"] += [{"name": m["name"], "url": m["url"]} for m in MIRROR_LINK.finditer(line)]
        elif line.strip():
            current["stray"].append(line.strip())
    return entries


def history_dir(changelog: Path) -> Path:
    """往期目录：CHANGELOG 旁边的 docs/changelog/。"""
    return changelog.parent / "docs" / "changelog"


def load_changelog(changelog: Path, unreleased: bool = False) -> dict[str, dict]:
    """CHANGELOG.md 加往期目录里的每版一个文件，合成一个 {version: …}。"""
    entries = parse_changelog(changelog, unreleased)
    history = history_dir(changelog)
    for path in sorted(history.glob("*.md")) if history.is_dir() else []:
        for version, entry in parse_changelog(path).items():
            if version in entries:
                sys.exit(f"{version} 同时出现在 {changelog} 与 {path}")
            if path.stem != version:
                sys.exit(f"{path} 的文件名应与里面的版本号一致：{version}.md")
            entries[version] = entry
    return entries


def lint(version: str, entry: dict) -> list[str]:
    """不合写法约定的地方，一条一句；官网认不出这些写法时会把条目归进「新功能与改进」，所以只警告。"""
    problems = [f"{version}：这一行不是条目，不会出现在任何地方（条目要以「- 」开头、一条一行）：{line}" for line in entry["stray"]]
    for note in entry["notes"]:
        loose = LOOSE_PREFIX.match(note)
        if loose and not PLATFORM_PREFIX.match(note):
            problems.append(f"{version}：平台前缀写成「Windows：」「macOS：」「Linux：」「Android：」（英文名、全角冒号）：{note[:40]}")
        # 反引号里的 `***` 之类是原文，不算加粗
        if "**" in re.sub(r"`[^`]*`", "", note) and not note.startswith("**"):
            problems.append(f"{version}：加粗只用在开头标重点，中间加粗会被当成重点卡片：{note[:40]}")
        if re.match(r"^修:", note):
            problems.append(f"{version}：「修」后面用全角冒号：{note[:40]}")
    return problems


def semver_key(version: str) -> tuple:
    core, _, pre = version.partition("-")
    nums = tuple(int(x) for x in core.split("."))
    # 带预发布后缀的排在同号正式版前面；后缀里的序号按数值比（beta.2 < beta.10）
    parts = tuple((0, int(x), "") if x.isdigit() else (1, 0, x) for x in pre.split(".")) if pre else ()
    return (*nums, 0 if pre else 1, parts)


def classify(name: str) -> tuple[str, str, str, int] | None:
    """平台、架构说明、CPU 与在 ASSET_KINDS 里的先后（同平台的包按它排）。"""
    for rank, (pattern, platform, arch, cpu) in enumerate(ASSET_KINDS):
        if pattern.match(name):
            return platform, arch, cpu, rank
    return None


def load_api_pages(text: str) -> list[dict]:
    """`gh api --paginate` 会把每页的数组直接拼在一起输出（不是一个大数组），逐个解码后合并。"""
    decoder = json.JSONDecoder()
    items: list[dict] = []
    pos = 0
    while True:
        while pos < len(text) and text[pos].isspace():
            pos += 1
        if pos >= len(text):
            return items
        page, pos = decoder.raw_decode(text, pos)
        items.extend(page if isinstance(page, list) else [page])


def read_meta(meta_dir: Path | None, tag: str) -> tuple[dict[str, str], dict]:
    """某次发布的 SHA256SUMS（文件名 → 摘要）与 build-info.json；没有就空。"""
    if meta_dir is None:
        return {}, {}
    sums: dict[str, str] = {}
    sums_file = meta_dir / tag / "SHA256SUMS"
    if sums_file.is_file():
        for line in sums_file.read_text(encoding="utf-8").splitlines():
            parts = line.split()
            if len(parts) == 2:
                sums[parts[1].lstrip("*").removeprefix("./")] = parts[0]
    info_file = meta_dir / tag / "build-info.json"
    info = json.loads(info_file.read_text(encoding="utf-8")) if info_file.is_file() else {}
    return sums, info


def log_from_release(version: str, item: dict) -> dict:
    """CHANGELOG 里没有的测试版：从 GitHub Release 的说明里取日期、渠道与条目。"""
    notes = []
    for line in (item.get("body") or "").splitlines():
        if line.startswith("#"):
            break
        if line.startswith("- "):
            notes.append(line[2:].strip())
    channel = version.partition("-")[2].split(".")[0]
    return {"date": item.get("published_at", "")[:10], "channel": channel, "notes": notes, "mirrors": []}


def build(changelog: dict[str, dict], api: list[dict], repo: str, meta_dir: Path | None) -> dict:
    releases = []
    for item in api:
        if item.get("draft"):
            continue
        m = TAG.match(item.get("tag_name", ""))
        if not m:
            continue
        version = m.group(1)
        log = changelog.get(version)
        if log is None and version.partition("-")[2].split(".")[0] in CHANNELS:
            log = log_from_release(version, item)
        elif log is None:
            print(f"警告：CHANGELOG 里没有 {version}，更新日志留空", file=sys.stderr)
            log = {"date": item.get("published_at", "")[:10], "channel": "beta", "notes": [], "mirrors": []}
        sums, info = read_meta(meta_dir, item["tag_name"])
        assets = []
        ranks: dict[str, int] = {}
        for asset in item.get("assets", []):
            kind = classify(asset["name"])
            if kind is None:
                continue
            assets.append({
                "platform": kind[0],
                "arch": kind[1],
                "cpu": kind[2],
                "file": asset["name"],
                "url": asset["browser_download_url"],
                "mirror_urls": [GITLAB_PACKAGE.format(tag=item["tag_name"], file=asset["name"])],
                "size": asset.get("size", 0),
                "sha256": sums.get(asset["name"], ""),
            })
            ranks[asset["name"]] = kind[3]
        assets.sort(key=lambda a: (a["platform"], ranks[a["file"]]))
        releases.append({
            "version": version,
            "date": log["date"],
            "channel": log["channel"],
            "notes": log["notes"],
            "mirrors": log["mirrors"],
            "commit": info.get("commit", ""),
            "built_at": info.get("built_at", ""),
            "toolchain": info.get("toolchain", ""),
            "assets": assets,
        })
    releases.sort(key=lambda r: semver_key(r["version"]), reverse=True)
    latest = next((r for r in releases if r["channel"] == "stable"), releases[0] if releases else None)
    return {
        "schema_version": SCHEMA_VERSION,
        "generated": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "repository": repo,
        "latest": latest["version"] if latest else None,
        "releases": releases,
    }


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--changelog", type=Path, default=Path("CHANGELOG.md"))
    ap.add_argument("--repo", help="owner/name，写进输出")
    ap.add_argument("--api-json", type=Path, help="gh api repos/<repo>/releases --paginate 的输出")
    ap.add_argument("--meta-dir", type=Path, help="每个 tag 一个子目录，放 SHA256SUMS 与 build-info.json")
    ap.add_argument("--out", type=Path, help="releases.json 输出路径，缺省打印到 stdout")
    ap.add_argument("--notes-for", metavar="VERSION", help="只打印这个版本的更新日志（Markdown 列表）")
    ap.add_argument("--check", action="store_true", help="按写法约定检查全部版本（含未发布那节），有问题打警告")
    args = ap.parse_args()
    # Windows 上 stdout 缺省是 cp1252，打印中文更新日志会 UnicodeEncodeError；这里的输出全走 UTF-8。
    sys.stdout.reconfigure(encoding="utf-8")
    sys.stderr.reconfigure(encoding="utf-8")

    if args.check:
        problems = [p for version, entry in load_changelog(args.changelog, unreleased=True).items() for p in lint(version, entry)]
        for problem in problems:
            print(f"警告：{problem}", file=sys.stderr)
        print(f"写法检查：{len(problems)} 处警告")
        return

    changelog = load_changelog(args.changelog)
    if args.notes_for:
        log = changelog.get(args.notes_for)
        if log is None:
            sys.exit(f"CHANGELOG 里没有 {args.notes_for}")
        for problem in lint(args.notes_for, log):
            print(f"警告：{problem}", file=sys.stderr)
        if log["mirrors"]:
            links = " · ".join(f"[{m['name']}]({m['url']})" for m in log["mirrors"])
            print(f"**GitHub 下载慢可以用网盘：** {links}\n")
        print("\n".join(f"- {n}" for n in log["notes"]))
        return

    if not args.repo or not args.api_json:
        ap.error("生成 releases.json 需要 --repo 与 --api-json")
    api = load_api_pages(args.api_json.read_text(encoding="utf-8"))
    result = build(changelog, api, args.repo, args.meta_dir)
    text = json.dumps(result, ensure_ascii=False, indent=2) + "\n"
    if args.out:
        args.out.write_text(text, encoding="utf-8")
        print(f"{args.out}：{len(result['releases'])} 个版本，最新 {result['latest']}")
    else:
        sys.stdout.write(text)


if __name__ == "__main__":
    main()
