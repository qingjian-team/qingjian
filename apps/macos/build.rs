//! 编译 Apple Translation 框架的 Swift 桥——**只在显式启用且条件满足时**。
//!
//! 三层门控，缺一不编、不链：
//!   1. 打包平台：`CARGO_CFG_TARGET_OS == "macos"`；
//!   2. 显式启用：`QINGJIAN_NATIVE_TRANSLATE=1`（bundle.sh 打包时设，普通 cargo build/check 不设）；
//!   3. 编译期 SDK：Xcode SDK >= 15.0（Translation 框架的最低 SDK）。
//!
//! 运行期还有 `#available(macOS 15.0, *)` 与配置开关两道门（见 swift 桥与 host 装配）。
//!
//! 不满足时**不输出任何 link 指令**：Rust 侧用 `#[cfg(qingjian_native_translate)]` 只在启用时引用符号，
//! 两边严格配对，避免链接未定义或把 Swift runtime 链进不需要的构建。

use std::process::Command;

fn main() {
    // 声明自定义 cfg，避免 rustc 的 unexpected_cfgs 警告（workspace lints 开了 clippy -D warnings）。
    println!("cargo::rustc-check-cfg=cfg(qingjian_native_translate)");
    println!("cargo:rerun-if-changed=swift/QJTranslationBridge.swift");
    println!("cargo:rerun-if-changed=swift/QJTranslationBridge.h");
    println!("cargo:rerun-if-env-changed=QINGJIAN_NATIVE_TRANSLATE");
    println!("cargo:rerun-if-env-changed=MACOSX_DEPLOYMENT_TARGET");

    // 门控 1：只在 macOS 目标。
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    // 门控 2：只在显式启用（打包脚本设置）。
    if std::env::var("QINGJIAN_NATIVE_TRANSLATE").as_deref() != Ok("1") {
        return;
    }
    // 门控 3：SDK >= 15.0。Translation 框架在更低 SDK 上编译不过，提前跳过。
    if !sdk_at_least_15() {
        println!("cargo:warning=SDK < 15.0，跳过 Swift 翻译桥（本机翻译不可用）");
        return;
    }

    let out = std::env::var("OUT_DIR").expect("OUT_DIR set by cargo");
    let lib = std::path::Path::new(&out).join("libqjtranslation.a");
    let target = std::env::var("TARGET").unwrap_or_default();
    let arch = if target.starts_with("x86_64") {
        "x86_64"
    } else {
        "arm64"
    };
    let deploy = std::env::var("MACOSX_DEPLOYMENT_TARGET").unwrap_or_else(|_| "13.0".to_owned());

    let status = Command::new("swiftc")
        .args([
            "-emit-library",
            "-static",
            "-parse-as-library",
            "-O",
            "-target",
            &format!("{arch}-apple-macosx{deploy}"),
            "swift/QJTranslationBridge.swift",
            "-o",
            lib.to_str().expect("utf8 path"),
            "-framework",
            "Cocoa",
            "-framework",
            "SwiftUI",
            "-framework",
            "Translation",
        ])
        .status();

    match status {
        Ok(s) if s.success() => {
            println!("cargo:rustc-cfg=qingjian_native_translate");
            println!("cargo:rustc-link-search=native={out}");
            println!("cargo:rustc-link-lib=static=qjtranslation");
            println!("cargo:rustc-link-lib=framework=Cocoa");
            println!("cargo:rustc-link-lib=framework=SwiftUI");
            println!("cargo:rustc-link-lib=framework=Translation");
            // Swift 6 的 libswift_Concurrency 以 @rpath 链接（其它 Swift 库是绝对路径），
            // 不声明 rpath 的话 .app 里的二进制启动时 dyld 找不到它。系统 Swift 库在 /usr/lib/swift。
            println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
        }
        other => {
            // 编不过就不设 cfg、不链库：Rust 侧整块代码被 cfg 掉，输入法照常构建。
            println!("cargo:warning=Swift 翻译桥编译失败（{other:?}），本机翻译不可用");
        }
    }
}

/// Xcode SDK 版本是否 >= 15.0（Translation 框架最低要求）。读不到版本时保守跳过。
fn sdk_at_least_15() -> bool {
    let Ok(output) = Command::new("xcrun").args(["--show-sdk-version"]).output() else {
        return false;
    };
    let Ok(text) = String::from_utf8(output.stdout) else {
        return false;
    };
    let major = text
        .trim()
        .split('.')
        .next()
        .and_then(|v| v.parse::<u32>().ok());
    major.is_some_and(|m| m >= 15)
}
