#!/usr/bin/env bash
set -euo pipefail

# 上传前检查归档：隐私清单齐不齐、两个包版本是否一致、有没有非公开接口和测试入口。
# 用法：apps/ios/scripts/check-archive.sh <Qingjian.xcarchive>

IOS_DIR="$(cd "$(dirname "$0")/.." && pwd)"
APP="$1/Products/Applications/QingjianIOS.app"
APPEX="$APP/PlugIns/QingjianKeyboard.appex"
SDK="$(xcrun --sdk iphoneos --show-sdk-path)"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
failed=0
fail() { echo "不通过：$*" >&2; failed=1; }

plist() { /usr/libexec/PlistBuddy -c "Print :$2" "$1/Info.plist"; }
for key in CFBundleShortVersionString CFBundleVersion; do
  [[ "$(plist "$APP" "$key")" == "$(plist "$APPEX" "$key")" ]] || fail "App 与键盘的 $key 不一致"
done

# 公开头文件里出现过的全部名字（WebKit 等框架在 SDK 里是链接，要跟进去）；Swift、ObjC 运行时与扩展入口由工具链自动带上，头文件里没有，下面单独放行
{ find -L "$SDK/usr/include" "$SDK/System/Library/Frameworks" -name '*.h' ! -name '*_spi*.h' -print0 | xargs -0 cat; } 2>/dev/null \
  | LC_ALL=C grep -aoE '[A-Za-z_][A-Za-z0-9_]+' | LC_ALL=C sort -u > "$TMP/public"

for bundle in "$APP" "$APPEX"; do
  name="$(basename "$bundle")"
  binary="$bundle/$(plist "$bundle" CFBundleExecutable)"
  [[ -f "$bundle/PrivacyInfo.xcprivacy" ]] || fail "$name 缺 PrivacyInfo.xcprivacy"

  # shellcheck disable=SC2016
  nm -u "$binary" | awk '{print $NF}' | sed -E 's/^_//; s/^OBJC_(CLASS|METACLASS|EHTYPE)_\$_//' \
    | grep -vE '^(\$s|_?swift_|_swift|__swift|_TtCs|OS_|_*objc_|_*chkstk_darwin$|__stack_chk_|__(memcpy|memset|memmove|strcpy|strlcpy)_chk$|_Unwind_|NSExtensionMain$|realpath\$)' \
    | LC_ALL=C sort -u > "$TMP/used"
  unknown="$(LC_ALL=C comm -23 "$TMP/used" "$TMP/public")"
  [[ -z "$unknown" ]] || fail "$name 引用了公开头文件里没有的符号：$(tr '\n' ' ' <<<"$unknown")"

  strings - "$binary" > "$TMP/strings"
  ! grep -qE 'M1BenchRunner|HomeViewController' "$TMP/strings" || fail "$name 带着测试入口"
done

# 短字符串会被 Swift 编进指令，在二进制里搜不到，只能查源码
if hits="$(grep -rnE 'AppleKeyboards|LSApplicationWorkspace|App-prefs|prefs:root|NSSelectorFromString|NSClassFromString|dlsym' "$IOS_DIR" --include='*.swift')"; then
  fail "源码里有非公开用法：$hits"
fi
if hits="$(grep -rnE '\.open\(|UIApplication\.shared' "$IOS_DIR/KeyboardExtension" "$IOS_DIR/Shared" --include='*.swift')"; then
  fail "键盘里有打开其他 App 的调用：$hits"
fi

(( failed == 0 )) && echo "==> 归档检查通过"
exit "$failed"
