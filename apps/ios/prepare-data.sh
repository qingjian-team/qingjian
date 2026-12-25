#!/usr/bin/env bash
set -euo pipefail

# 准备随包只读词库与语言模型数据到 apps/ios/Resources/Data/（iOS 扩展只读 mmap，不拷进内存）
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
OUT_DIR="$SCRIPT_DIR/Resources/Data"

# 优先用当前仓库的 data/generated，其次在 worktree 场景回退到主仓库 ime/data/generated
if [[ -d "${QINGJIAN_DATA_DIR:-}" ]]; then
  GEN_DIR="$QINGJIAN_DATA_DIR"
elif [[ -d "$REPO_ROOT/data/generated" ]]; then
  GEN_DIR="$REPO_ROOT/data/generated"
elif [[ -d "$REPO_ROOT/../../ime/data/generated" ]]; then
  GEN_DIR="$(cd "$REPO_ROOT/../../ime/data/generated" && pwd)"
else
  GEN_DIR=""
fi

rm -rf "$OUT_DIR"
mkdir -p "$OUT_DIR"

if [[ -n "$GEN_DIR" && -f "$GEN_DIR/dict.qj" ]]; then
  echo "==> Bundling real mmap data from $GEN_DIR"
  for file in dict.qj zhangju-lite.qjm english.qj glossary-en.qj glossary-zh.qj reigns.tsv misreadings.tsv; do
    if [[ -f "$GEN_DIR/$file" ]]; then
      cp "$GEN_DIR/$file" "$OUT_DIR/$file"
    fi
  done
  # 五笔码表（顶层路径与 Android 及 qingjian-mobile WUBI_TABLE_FILE 一致）
  if [[ -f "$GEN_DIR/schemes/wubi86.qj" ]]; then
    cp "$GEN_DIR/schemes/wubi86.qj" "$OUT_DIR/wubi86.qj"
  fi
  # 默认启用的成语领域词库（与 qingjian-mobile default_domains = ["idioms"] 一致）
  if [[ -f "$GEN_DIR/dicts/idioms.qj" ]]; then
    mkdir -p "$OUT_DIR/dicts"
    cp "$GEN_DIR/dicts/idioms.qj" "$OUT_DIR/dicts/idioms.qj"
  fi
  # 拆字表与笔顺表
  if [[ -d "$GEN_DIR/chars" ]]; then
    cp -R "$GEN_DIR/chars" "$OUT_DIR/chars"
  fi
else
  echo "==> data/generated/dict.qj not found; falling back to assets/sample/"
  cp -R "$REPO_ROOT/assets/sample/chars" "$OUT_DIR/chars"
  for file in dict.tsv english.tsv glossary-en.tsv; do
    if [[ -f "$REPO_ROOT/assets/sample/$file" ]]; then
      cp "$REPO_ROOT/assets/sample/$file" "$OUT_DIR/$file"
    fi
  done
fi

for emoji in emoji-zh.tsv emoji-en.tsv; do
  if [[ -f "$REPO_ROOT/assets/emoji/$emoji" ]]; then
    cp "$REPO_ROOT/assets/emoji/$emoji" "$OUT_DIR/$emoji"
  fi
done

# 词汇等级表（英语 CEFR、日语 JLPT），供生词本按级筛选与统计页分级展示
for level in "$REPO_ROOT"/assets/levels/levels-*.tsv; do
  if [[ -f "$level" ]]; then
    cp "$level" "$OUT_DIR/$(basename "$level")"
  fi
done

ls -lh "$OUT_DIR"
