#!/usr/bin/env bash
# 打 Linux 发行包：deb（Debian 13 / Ubuntu 25.04+）、rpm（Fedora 42+）。
#
#   apps/linux/packaging/build.sh               两种都打
#   apps/linux/packaging/build.sh deb rpm       只打给出的几种
#   QINGJIAN_SAMPLE=1 apps/linux/packaging/build.sh   只带样例词库（没有产品数据时）
#
# 产物在 target/linux-pkg/out/。全部在容器里编，只要 docker（免 sudo）：
# - Rust 的 Server、IBus 前端与设置程序在 Ubuntu 22.04 里编一次（glibc 2.35），两种包共用，老一点的发行版也跑得起来；
# - fcitx5 插件要对着目标发行版自己的 fcitx5 编（CMakeLists 要 5.1.8+），deb 在 Debian 13、rpm 在 Fedora 42 里编。
# 每种包里 Server 与数据一个包、fcitx5 插件一个包（IBus 前端没有额外依赖，跟 Server 同包）。
# 设计与限制见 docs/notes/linux-packaging.md；打完用 smoke/run.sh 在几个发行版的干净容器里装一遍自检。
set -euo pipefail
root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../../.." && pwd)
work="$root/target/linux-pkg"
out="$work/out"
formats=("$@")
((${#formats[@]})) || formats=(deb rpm)
for format in "${formats[@]}"; do
  case "$format" in deb|rpm) ;; *) echo "只认 deb / rpm：$format" >&2; exit 2 ;; esac
done
command -v docker >/dev/null || { echo '要 docker' >&2; exit 1; }

# 版本：Server 的 Cargo.toml 是 0.1.0-dev 或 0.1.0-beta.1 这种；发行格式各有各的写法，都要排在同号正式版之前
cargo_version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/apps/linux/server/Cargo.toml" | head -1)
upstream=${cargo_version%%-*}
git_rev=$(git -C "$root" rev-parse --short HEAD)
if [[ "$cargo_version" == *-dev ]]; then
  deb_version="${upstream}~dev+git${git_rev}"   # ~ 排在正式版之前
  rpm_release="0.dev.git${git_rev}"
elif [[ "$cargo_version" == *-* ]]; then
  deb_version="${upstream}~${cargo_version#*-}"
  rpm_release="0.${cargo_version#*-}"
else
  deb_version="$upstream"
  rpm_release=1
fi
# 发版附件的文件名照全平台的 qingjian-<版本>-<平台>-<cpu>.<扩展名>（docs/notes/release.md），
# 包里的包名与版本仍照各发行格式；开发版与测试版的版本接 7 位短哈希，与 tar.gz、AppImage 一致
file_version=$cargo_version
if [[ "$cargo_version" == *-* ]]; then
  file_version+="-$(git -C "$root" rev-parse --short=7 HEAD)"
  git -C "$root" diff --quiet HEAD || file_version+='+'
fi
echo "==> 版本 $cargo_version（$git_rev）"
mkdir -p "$out"

# 镜像只装编译工具，按内容打标签，改了才重建
image() {
  local name=$1 dockerfile=$2 tag
  tag="qingjian-pkg-$name:$(printf '%s' "$dockerfile" | sha256sum | cut -c1-12)"
  docker image inspect "$tag" >/dev/null 2>&1 || printf '%s' "$dockerfile" | docker build -q -t "$tag" - >/dev/null
  echo "$tag"
}
# in_container 镜像 [KEY=值…] 命令…：以本机用户身份跑，产物不会变成 root 的；仓库挂在 /src
in_container() {
  local tag=$1 env=()
  shift
  while [[ "${1:-}" == *=* ]]; do env+=(-e "$1"); shift; done
  docker run --rm --user "$(id -u):$(id -g)" -e HOME=/tmp "${env[@]}" -v "$root:/src" -w /src "$tag" "$@"
}

# 构建标识进设置程序的「关于」页：git 短哈希（工作区有改动加 +）与日期，与 macOS 的 bundle.sh 一致；不是 git 仓库就不设
if rev=$(git -C "$root" rev-parse --short HEAD 2>/dev/null); then
  [[ -z "$(git -C "$root" status --porcelain 2>/dev/null)" ]] || rev+='+'
  QINGJIAN_BUILD="$rev · $(date +%Y-%m-%d)"
  export QINGJIAN_BUILD
fi
echo '==> Rust：Server、IBus 前端与设置程序（Ubuntu 22.04）'
rust_image=$(image rust 'FROM ubuntu:22.04
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends build-essential pkg-config libssl-dev ca-certificates && rm -rf /var/lib/apt/lists/*')
# 工具链与 crate 缓存直接用本机的（rustc 自己只要 glibc 2.17），仓库的 rust-toolchain.toml 照样生效
cargo_home=${CARGO_HOME:-$HOME/.cargo}
rustup_home=${RUSTUP_HOME:-$HOME/.rustup}
docker run --rm --user "$(id -u):$(id -g)" -e HOME=/tmp -e CARGO_HOME=/cargo -e RUSTUP_HOME=/rustup \
  -e CARGO_TARGET_DIR=/src/target/linux-pkg/cargo -e QINGJIAN_BUILD -v "$root:/src" -v "$cargo_home:/cargo" -v "$rustup_home:/rustup" -w /src \
  "$rust_image" /cargo/bin/cargo build --release --locked -p qingjian-linux-server -p qingjian-linux-ibus -p qingjian-settings -p qingjian-render-ffi
bin="$work/cargo/release"

echo '==> 随包资源'
resources="$work/resources"
sample_flag=()
[[ "${QINGJIAN_SAMPLE:-}" != 1 ]] || sample_flag=(--sample)
python3 "$root/apps/linux/scripts/files.py" resources "$resources" --root "$root" "${sample_flag[@]}"

# Server 与数据那个包的公共部分摆进 $1（系统布局，前缀 /usr）
stage_core() {
  local dest=$1
  install -Dm755 "$bin/qingjian-linux-server" "$dest/usr/bin/qingjian-linux-server"
  install -Dm755 "$bin/qingjian-linux-ibus" "$dest/usr/bin/qingjian-linux-ibus"
  install -Dm755 "$bin/qingjian-settings" "$dest/usr/bin/qingjian-settings"
  install -Dm644 "$root/apps/settings/linux/qingjian-settings.desktop" \
    "$dest/usr/share/applications/qingjian-settings.desktop"
  mkdir -p "$dest/usr/share/qingjian"
  cp -r "$resources" "$dest/usr/share/qingjian/resources"
  mkdir -p "$dest/usr/share/gnome-shell/extensions/qingjian@qingjian.local"
  cp "$root"/apps/linux/gnome/extension/*.js "$root"/apps/linux/gnome/extension/metadata.json \
    "$dest/usr/share/gnome-shell/extensions/qingjian@qingjian.local/"
  # 系统目录下的组件 IBus 直接认，不用 install.sh 那套 environment.d
  mkdir -p "$dest/usr/share/ibus/component"
  "$bin/qingjian-linux-ibus" --ibus-xml /usr/bin/qingjian-linux-ibus > "$dest/usr/share/ibus/component/qingjian.xml"
  mkdir -p "$dest/usr/lib/systemd/user"
  sed 's|@EXEC@|/usr/bin/qingjian-linux-server|' "$root/apps/linux/scripts/qingjian-server.service.in" \
    > "$dest/usr/lib/systemd/user/qingjian-server.service"
  # 托盘按名义尺寸挑图，目录名与像素必须一致（#547），与 files.py 装的同一套
  local size
  for size in 16 22 24 32 48 64 128 256; do
    install -Dm644 "$root/assets/icon/linux/hicolor/${size}x${size}/apps/qingjian.png" \
      "$dest/usr/share/icons/hicolor/${size}x${size}/apps/qingjian.png"
  done
}

# 发行格式文件名里的包名：deb 是「包名_版本_架构」，rpm 是「包名-版本-发布.发行版.架构」
package_of() {
  local base
  base=$(basename "$1")
  printf '%s' "${base%%"$2"*}"
}

build_deb() {
  echo '==> deb（Debian 13）'
  local tag stage="$work/deb" core
  tag=$(image deb 'FROM debian:trixie
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends cmake g++ make pkg-config dpkg-dev file libfcitx5core-dev libfcitx5utils-dev libfcitx5config-dev nlohmann-json3-dev libxcb1-dev libxcb-render0-dev libxcb-randr0-dev libwayland-dev wayland-protocols && rm -rf /var/lib/apt/lists/*')
  rm -rf "$stage"
  core="$stage/qingjian"
  stage_core "$core"
  install -Dm644 "$root/LICENSE" "$core/usr/share/doc/qingjian/copyright"
  in_container "$tag" DEB_VERSION="$deb_version" bash /src/apps/linux/packaging/deb/assemble.sh
  rm -f "$out"/*.deb
  local deb
  for deb in "$stage"/*.deb; do
    cp "$deb" "$out/$(package_of "$deb" _)-$file_version-linux-x86_64.deb"
  done
}

build_rpm() {
  echo '==> rpm（Fedora 42）'
  local tag stage="$work/rpm"
  tag=$(image rpm 'FROM fedora:42
RUN dnf install -y --setopt=install_weak_deps=False rpm-build cmake gcc-c++ make pkgconf-pkg-config fcitx5-devel json-devel libxcb-devel wayland-devel wayland-protocols-devel systemd-rpm-macros && dnf clean all')
  rm -rf "$stage"
  stage_core "$stage/root"
  install -Dm644 "$root/LICENSE" "$stage/root/usr/share/licenses/qingjian/LICENSE"
  in_container "$tag" RPM_VERSION="$upstream" RPM_RELEASE="$rpm_release" bash /src/apps/linux/packaging/rpm/assemble.sh
  rm -f "$out"/*.rpm
  local rpm
  for rpm in "$stage"/rpms/x86_64/*.rpm; do
    cp "$rpm" "$out/$(package_of "$rpm" "-$upstream-")-$file_version-linux-x86_64.rpm"
  done
}

for format in "${formats[@]}"; do "build_$format"; done
echo "==> 产物（$out）："
ls -lh "$out"
