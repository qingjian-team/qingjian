#!/usr/bin/env bash
# //! 打预编译包 target/linux-package/qingjian-<版本>-linux-<cpu>.tar.gz：Server、设置程序、Fcitx5 插件、产品数据与安装脚本。
# //! 先跑 tools/release/data-fetch.sh；包里按仓库相对路径放文件，解开后的 install.sh 与源码安装共用 files.py 的清单与校验。
set -euo pipefail
root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../../.." && pwd)
cd "$root"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' apps/linux/server/Cargo.toml | head -1)
if [[ "$version" == *-* ]]; then
  version+="-$(git rev-parse --short=7 HEAD)"
  git diff --quiet HEAD || version+='+'
fi
tools/release/data-fetch.sh --verify --platform linux
[[ -f data/models/hanzhang-tongbian/hanzhang-tongbian-small.qjm && -f data/generated/zhangju-full.qjm && -f data/generated/dict.qj ]] || { echo '缺少产品数据或含章模型，先运行 tools/release/data-fetch.sh --platform linux' >&2; exit 1; }

cargo_output=$(python3 -c 'import os, sys; print(os.path.realpath(sys.argv[1]))' "${CARGO_TARGET_DIR:-$root/target}")
# 构建标识进设置程序的「关于」页：git 短哈希（工作区有改动加 +）与日期，与 macOS 的 bundle.sh 一致；不是 git 仓库就不设
if rev=$(git -C "$root" rev-parse --short HEAD 2>/dev/null); then
  [[ -z "$(git -C "$root" status --porcelain 2>/dev/null)" ]] || rev+='+'
  QINGJIAN_BUILD="$rev · $(date +%Y-%m-%d)"
  export QINGJIAN_BUILD
fi
cargo build --release --locked -p qingjian-linux-server -p qingjian-settings -p qingjian-render-ffi --target-dir "$cargo_output"
cmake_output="$root/target/fcitx5-package"
x11_backend=OFF
if pkg-config --exists xcb xcb-render xcb-randr; then x11_backend=ON; fi
wayland_backend=OFF
if pkg-config --exists wayland-client wayland-protocols && command -v wayland-scanner >/dev/null 2>&1; then
  wayland_backend=ON
fi
cmake -S apps/linux/fcitx5 -B "$cmake_output" -DCMAKE_BUILD_TYPE=Release -DBUILD_TESTING=OFF \
  -DQINGJIAN_RENDER_FFI=ON -DQINGJIAN_GNOME_BACKEND=ON -DQINGJIAN_X11_BACKEND="$x11_backend" \
  -DQINGJIAN_WAYLAND_BACKEND="$wayland_backend" \
  -DQINGJIAN_RENDER_FFI_LIB="$cargo_output/release/libqingjian_render_ffi.a"
cmake --build "$cmake_output" --parallel "${CMAKE_BUILD_PARALLEL_LEVEL:-2}"

name="qingjian-$version-linux-$(uname -m)"
out="$root/target/linux-package"
stage="$out/$name"
rm -rf "$stage" "$out/$name.tar.gz"
mkdir -p "$stage/bin" "$stage/lib"
install -m 755 "$cargo_output/release/qingjian-linux-server" "$cargo_output/release/qingjian-settings" "$stage/bin/"
install -m 755 "$cmake_output/qingjian.so" "$stage/lib/"
install -m 755 apps/linux/scripts/package-install.sh "$stage/install.sh"
install -m 755 apps/linux/scripts/uninstall.sh "$stage/"
install -m 644 apps/linux/scripts/files.py "$stage/"
# 产品数据只带下载缓存，install.sh 装前不联网解开（files.py 按 dicts.lock / models.lock 校验缓存与解出的文件）
cp -r --parents LICENSE apps/settings/linux assets/icon/linux/hicolor apps/linux/fcitx5/data assets/sample assets/levels assets/emoji \
  apps/linux/gnome/extension tools/release/mirror.py tools/release/dicts.lock tools/release/dicts-fetch.py target/release-data/dicts \
  tools/release/models.lock tools/release/models-fetch.py "$stage/"
# 只带 Linux 随包的模型缓存，避免把其他平台（如安卓轻量版）的缓存打进包
mkdir -p "$stage/target/release-data/models"
while read -r tag _ _ _ platforms; do
  if [[ -z "$platforms" || " $platforms " == *" linux "* ]]; then
    cp "target/release-data/models/$tag.tar.gz" "$stage/target/release-data/models/"
  fi
done < <(grep -Ev '^[[:space:]]*(#|$)' tools/release/models.lock)
tar -C "$out" -czf "$out/$name.tar.gz" "$name"
echo "已打包：$out/$name.tar.gz"
