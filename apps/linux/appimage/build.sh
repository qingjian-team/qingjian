#!/usr/bin/env bash
# //! 打 Linux AppImage：target/appimage/qingjian-<版本>-linux-x86_64.AppImage（Server、设置程序、Fcitx5 插件、产品数据）。
# //! 在 Debian 13 容器里编（见同目录 Dockerfile），先跑 tools/release/data-fetch.sh；支持 Docker 与 Podman。装法与限制见 docs/notes/linux-appimage.md。
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
root=$(cd -- "$here/../../.." && pwd)
out="$root/target/appimage"
# AppImage 官方的 type2 runtime（静态链接，宿主不用装 libfuse2）。换版本时：下载 runtime-x86_64、.sig 与 signing-pubkey.asc，
# gpg --verify 过了（主密钥指纹 570C 77AC EA40 C0F1 B758 902C BF96 CCA5 6490 F695）再改这两行
runtime_tag=20251108
runtime_sha256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d

sha256() { sha256sum "$1" | cut -d' ' -f1; }

# 容器里：编、摆 AppDir、打 squashfs，最后接上 runtime
in_container() {
  local version=$1 build_commit=${2:-unknown} target="$out/build" appdir="$out/AppDir" scratch
  cd "$root"
  cargo build --release --locked -p qingjian-linux-server -p qingjian-settings -p qingjian-render-ffi --target-dir "$target"
  cmake -S apps/linux/fcitx5 -B "$out/fcitx5" -DCMAKE_BUILD_TYPE=Release -DBUILD_TESTING=OFF \
    -DQINGJIAN_RENDER_FFI=ON -DQINGJIAN_X11_BACKEND=ON -DQINGJIAN_GNOME_BACKEND=ON \
    -DQINGJIAN_RENDER_FFI_LIB="$target/release/libqingjian_render_ffi.a"
  cmake --build "$out/fcitx5" --parallel "${CMAKE_BUILD_PARALLEL_LEVEL:-4}"
  rm -rf "$appdir"
  scratch=$(mktemp -d)
  # 与源码安装共用 files.py 的清单与产品数据校验：装进 AppDir/usr，XDG 目录指到 usr/share 与临时目录
  XDG_DATA_HOME="$appdir/usr/share" XDG_CONFIG_HOME="$scratch" python3 apps/linux/scripts/files.py install "$appdir/usr" --root "$root" \
    --server "$target/release/qingjian-linux-server" --settings "$target/release/qingjian-settings" \
    --plugin "$out/fcitx5/qingjian.so" --flavor fcitx5
  rm -rf "$scratch" "$appdir/usr/share/qingjian/install-manifest.json" "$appdir/usr/share/applications"
  install -d "$appdir/usr/share/qingjian/gnome-extension"
  install -m 644 apps/linux/gnome/extension/*.js apps/linux/gnome/extension/metadata.json \
    "$appdir/usr/share/qingjian/gnome-extension/"
  # files.py 按安装位置改写了 Library= / Exec=，AppImage 的位置要到用户机器上才知道：放回原样，由 AppRun install 再填
  install -m 644 apps/linux/fcitx5/data/addon/qingjian.conf "$appdir/usr/share/fcitx5/addon/qingjian.conf"
  install -m 644 apps/linux/fcitx5/data/inputmethod/qingjian.conf "$appdir/usr/share/fcitx5/inputmethod/qingjian.conf"
  install -m 755 "$here/AppRun" "$appdir/AppRun"
  sed "s/@VERSION@/$version/" "$here/qingjian.desktop" > "$appdir/qingjian.desktop"
  cp "$appdir/usr/share/icons/hicolor/256x256/apps/qingjian.png" "$appdir/qingjian.png"
  ln -s qingjian.png "$appdir/.DirIcon"
  printf '%s\n' "$version" > "$appdir/usr/share/qingjian/appimage-version"
  printf '%s\n' "$build_commit" > "$appdir/usr/share/qingjian/appimage-build-commit"
  local name="qingjian-$version-linux-x86_64.AppImage"
  rm -f "$out/AppDir.squashfs" "$out/$name"
  mksquashfs "$appdir" "$out/AppDir.squashfs" -root-owned -noappend -comp zstd -Xcompression-level 19 -b 1M -quiet
  cat "$out/cache/runtime-$runtime_tag" "$out/AppDir.squashfs" > "$out/$name"
  chmod 755 "$out/$name"
  rm -f "$out/AppDir.squashfs"
  echo "已打包：$out/$name（$(du -h "$out/$name" | cut -f1)）"
}

if [[ "${1:-}" == --in-container ]]; then
  in_container "$2" "${3:-unknown}"
  exit
fi

engine=${CONTAINER_ENGINE:-docker}
if [[ -z "${CONTAINER_ENGINE:-}" ]] && ! command -v docker >/dev/null; then engine=podman; fi
command -v "$engine" >/dev/null || { echo "找不到容器引擎 $engine（需要 Docker 或 Podman）" >&2; exit 1; }
cd "$root"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' apps/linux/server/Cargo.toml | head -1)
build_commit=$(git rev-parse --short=12 HEAD)
if [[ "$version" == *-* ]]; then
  version+="-$(git rev-parse --short=7 HEAD)"
  git diff --quiet HEAD || version+='+'
fi
# 构建标识进设置程序的「关于」页：git 短哈希（工作区有改动加 +）与日期，与 macOS 的 bundle.sh 一致；不是 git 仓库就不设
if rev=$(git -C "$root" rev-parse --short HEAD 2>/dev/null); then
  [[ -z "$(git -C "$root" status --porcelain 2>/dev/null)" ]] || rev+='+'
  QINGJIAN_BUILD="$rev · $(date +%Y-%m-%d)"
  export QINGJIAN_BUILD
fi
tools/release/data-fetch.sh --verify --platform linux
mkdir -p "$out/cache" "$out/cargo-home"
runtime="$out/cache/runtime-$runtime_tag"
if [[ ! -f "$runtime" || "$(sha256 "$runtime")" != "$runtime_sha256" ]]; then
  curl -sSfL -o "$runtime.part" "https://github.com/AppImage/type2-runtime/releases/download/$runtime_tag/runtime-x86_64"
  [[ "$(sha256 "$runtime.part")" == "$runtime_sha256" ]] || { echo 'type2 runtime 校验值不符' >&2; exit 1; }
  mv "$runtime.part" "$runtime"
fi
image="qingjian-appimage-build:$(sha256 "$here/Dockerfile" | cut -c1-12)"
"$engine" image inspect "$image" >/dev/null 2>&1 || "$engine" build -t "$image" "$here"
# 以宿主用户跑，产物归宿主用户；registry 缓存放 target/appimage/cargo-home，第二次起不用重下依赖
user_namespace=()
if [[ "${engine##*/}" == podman && "$(id -u)" != 0 ]]; then user_namespace=(--userns=keep-id); fi
"$engine" run --rm "${user_namespace[@]}" --user "$(id -u):$(id -g)" -e HOME=/tmp -e CARGO_HOME=/cargo \
  -e CARGO_BUILD_JOBS -e CMAKE_BUILD_PARALLEL_LEVEL -e QINGJIAN_BUILD \
  -v "$out/cargo-home:/cargo" -v "$root:$root" -w "$root" "$image" \
  bash "$here/build.sh" --in-container "$version" "$build_commit"
