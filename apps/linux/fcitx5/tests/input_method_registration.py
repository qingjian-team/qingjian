#!/usr/bin/env python3
"""静态检查：QingjianEngine 必须声明 addon 依赖并覆盖 listInputMethods。

没有 Fcitx5 开发头文件时编不了 addon，这里只读源码确认注册输入法的两处约定还在：
缺任何一处，fcitx5 会打印 `Found 0 input method(s)` 并卸载 addon（#543）。
"""
import pathlib
import re
import sys

root = pathlib.Path(__file__).resolve().parent.parent / "src"
header = (root / "qingjian.h").read_text(encoding="utf-8")
source = (root / "qingjian.cpp").read_text(encoding="utf-8")

failures = []

if not re.search(r"FCITX_ADDON_DEPENDENCY_LOADER\s*\(\s*\w+\s*,\s*\*addonManager_\s*\)", header):
    failures.append("header: missing FCITX_ADDON_DEPENDENCY_LOADER(..., *addonManager_)")

if not re.search(r"AddonManager\s*\*\s*addonManager_", header):
    failures.append("header: missing AddonManager *addonManager_ member")

if not re.search(r"std::vector<InputMethodEntry>\s+listInputMethods\s*\(\s*\)\s*override\s*;", header):
    failures.append("header: missing listInputMethods() override")

if not re.search(r"QingjianEngine::listInputMethods\s*\(\s*\)", source):
    failures.append("source: missing QingjianEngine::listInputMethods() definition")

if not re.search(r"addonManager_\s*\(\s*manager\s*\)", source):
    failures.append("source: constructor does not initialise addonManager_(manager)")

if not re.search(r"#include\s*<fcitx/addoninstance\.h>", header + source):
    failures.append("missing #include <fcitx/addoninstance.h>")

if not re.search(r"#include\s*<fcitx/addonmanager\.h>", header + source):
    failures.append("missing #include <fcitx/addonmanager.h>")

conf = (root.parent / "data" / "inputmethod" / "qingjian.conf").read_text(encoding="utf-8")
conf_values = dict(re.findall(r"^(\w+)=(.*)$", conf, flags=re.MULTILINE))

if not re.search(r"setIcon\(\"" + re.escape(conf_values.get("Icon", "")) + r"\"\)", source):
    failures.append("source: icon does not match Icon= in qingjian.conf")

if not re.search(r"setLabel\(\"" + re.escape(conf_values.get("Label", "")) + r"\"\)", source):
    failures.append("source: label does not match Label= in qingjian.conf")

configurable = "true" if conf_values.get("Configurable") == "True" else "false"
if not re.search(r"setConfigurable\(" + configurable + r"\)", source):
    failures.append(f"source: setConfigurable must be {configurable} to match qingjian.conf")

if failures:
    for line in failures:
        print(f"ASSERTION FAILED: {line}")
    sys.exit(1)

print("input method registration: all checks passed")
