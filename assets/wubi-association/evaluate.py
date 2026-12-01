#!/usr/bin/env python3
"""评估冻结样本在发行五笔码表和联想补充词条中的覆盖与首屏位置。"""

import hashlib
import struct
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
EXPECTED = "514257c812c506cdf1184cc7b65ccfccc87e1cdd37f5c4a3ea422b8c2e67d2dd"


def text_section(path):
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != EXPECTED:
        raise ValueError("发行五笔码表的 SHA-256 与冻结基线不同")
    magic, version, _kind, count = struct.unpack_from("<8sHHI", data)
    if magic != b"QINGJIAN" or version != 1:
        raise ValueError("不是受支持的青简数据格式")
    for index in range(count):
        tag, _, offset, length = struct.unpack_from("<4sIQQ", data, 32 + index * 24)
        if tag == b"TEXT":
            return data[offset : offset + length].decode("utf-8")
    raise ValueError("码表缺少 TEXT 分节")


def rows(text):
    for raw in text.splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        fields = line.split("\t")
        word, code = fields[:2]
        if code.isascii() and code.isalpha():
            yield word, code.lower(), int(fields[2]) if len(fields) > 2 else 1


def is_han(text):
    return all(
        "\u3400" <= c <= "\u4dbf"
        or "\u4e00" <= c <= "\u9fff"
        or "\uf900" <= c <= "\ufaff"
        or 0x20000 <= ord(c) <= 0x323AF
        for c in text
    )


def main():
    main_table = list(rows(text_section(ROOT / "data/generated/schemes/wubi86.qj")))
    extra_path = ROOT / "assets/wubi-association/extra.tsv"
    sample_path = ROOT / "assets/wubi-association/evaluation-samples.tsv"
    extra = list(rows(extra_path.read_text(encoding="utf-8")))
    samples = [
        line.split("\t")
        for line in sample_path.read_text(encoding="utf-8").splitlines()
        if line and not line.startswith("#")
    ]
    seeds = {word for word, _, _ in main_table}
    covered = hit = 0
    print("| 种子 | 目标 | 种子在主码表 | 候选排名 | 五笔码 |")
    print("| --- | --- | --- | ---: | --- |")
    for prefix, target in samples:
        best = {}
        for word, code, frequency in main_table + extra:
            if word == prefix or not word.startswith(prefix) or not is_han(word):
                continue
            previous = best.get(word)
            if previous is None or (-len(code), -frequency, code) < (
                -len(previous[0]),
                -previous[1],
                previous[0],
            ):
                best[word] = (code, frequency)
        ranked = sorted(best.items(), key=lambda item: (-item[1][1], item[0], item[1][0]))
        rank = next(
            (index for index, (word, _) in enumerate(ranked, 1) if word == target),
            None,
        )
        covered += rank is not None
        hit += rank is not None and rank <= 9
        code = best[target][0] if rank else "—"
        print(
            f"| {prefix} | {target} | {'是' if prefix in seeds else '否'} "
            f"| {rank or '缺词'} | {code} |"
        )
    print(f"\n样本 {len(samples)} 条，候选覆盖 {covered} 条，前 9 名 {hit} 条。")


if __name__ == "__main__":
    main()
