#!/usr/bin/env bash
# 代码文件长度门禁（docs/contributing.md「代码组织」）：单个 .rs 不超过 800 行，写在文件里的测试模块不超过 200 行。
# 用法：check-file-length.sh [文件…]；不给文件就查仓库里所有的 .rs。
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"

if [[ $# -eq 0 ]]; then
  git ls-files -z '*.rs' | xargs -0 "$0"
  exit
fi

awk -v max_file=800 -v max_tests=200 '
  function finish() {
    if (lines > max_file) {
      printf "%s：%d 行，超过 %d 行，按职责拆成子模块\n", name, lines, max_file
      failed = 1
    }
  }
  FNR == 1 { if (name != "") finish(); name = FILENAME; start = 0; cfg_test = 0 }
  { lines = FNR; sub(/\r$/, "") }
  /^#\[cfg\(test\)\]$/ { cfg_test = 1; next }
  cfg_test && /^#\[/ { next }
  cfg_test && /^(pub(\([^)]*\))? )?mod [a-z0-9_]+ \{$/ { start = FNR }
  { cfg_test = 0 }
  start && /^\}$/ {
    if (FNR - start + 1 > max_tests) {
      printf "%s:%d：测试模块 %d 行，超过 %d 行，搬到 tests.rs\n", name, start, FNR - start + 1, max_tests
      failed = 1
    }
    start = 0
  }
  END { if (name != "") finish(); exit failed }
' "$@" >&2
