#!/usr/bin/env python3
"""从指定版本的极点五笔扩展码表生成联想词表。"""

import hashlib
import sys
from pathlib import Path

EXPECTED = "67883c870e0e1cfa3eeb74712cd605868e90d741b3a386a351afdf06bd87b05d"


def main() -> None:
    source = Path(sys.argv[1]).read_bytes()
    if hashlib.sha256(source).hexdigest() != EXPECTED:
        raise SystemExit("upstream SHA-256 mismatch")
    rows = {}
    for line in source.decode("utf-8").splitlines():
        fields = line.split("\t")
        if len(fields) < 2:
            continue
        word, code = fields[:2]
        if not 2 <= len(word) <= 10 or not all("\u3400" <= c <= "\u9fff" for c in word):
            continue
        if not 1 <= len(code) <= 4 or not all("a" <= c <= "z" for c in code):
            continue
        rows[(word, code)] = None
    output = "".join(f"{word}\t{code}\t1\n" for word, code in rows)
    Path(__file__).with_name("extra.tsv").write_bytes(output.encode("utf-8"))


if __name__ == "__main__":
    main()
