#!/usr/bin/env bash
# 测试版的 Release 说明，两段分开取，中间由 release.yml 插各平台的安装提示：
#
#   tools/release/beta-notes.sh highlights <标签>   # 标签说明（git tag -a -m），一行一条
#   tools/release/beta-notes.sh commits <标签>      # 「### 提交」与上一个版本标签以来的提交
#
# releases_json.py 把第一个标题之前的条目当成这一版的更新日志，所以 commits 那段要以标题开头。
set -euo pipefail

mode="$1"
tag="$2"
case "$mode" in
  highlights)
    if [[ "$(git cat-file -t "refs/tags/$tag")" != tag ]]; then
      echo "$tag 没有说明：用 git tag -a $tag -m '这次重点试什么' 打标签" >&2
      exit 1
    fi
    git for-each-ref --format='%(contents)' "refs/tags/$tag" |
      sed -E -e '/^-----BEGIN /,$d' -e 's/^[[:space:]]*(- )?//' -e '/^[[:space:]]*$/d' -e 's/^/- /'
    ;;
  commits)
    previous=$(git describe --tags --abbrev=0 --match 'v[0-9]*' --match 'macos-v*' --match 'windows-v*' \
      --match 'linux-v*' --match 'android-v*' "$tag^{commit}^")
    printf '\n### 提交（%s 以来）\n\n' "$previous"
    git log --no-merges --format='- %s（%h）' "$previous..$tag"
    ;;
  *)
    echo "只认 highlights / commits：$mode" >&2
    exit 2
    ;;
esac
