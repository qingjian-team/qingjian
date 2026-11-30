plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.android)
}

// 仓库根（ime/）：Rust workspace 与随包数据都从这里取。
val repoRoot = rootDir.resolve("../..").canonicalFile
val nativeLibs = layout.buildDirectory.dir("native/jniLibs")
val bundledAssets = layout.buildDirectory.dir("bundled/assets")
val androidAbis = providers.gradleProperty("androidAbis").orElse("arm64-v8a").get()
    .split(",").map(String::trim).filter(String::isNotEmpty)
require(androidAbis.isNotEmpty() && androidAbis.all { it in setOf("arm64-v8a", "x86_64") }) {
    "androidAbis must contain arm64-v8a or x86_64"
}

// 版本号取 core/Cargo.toml；versionCode = 主*10000 + 次*100 + 修订，-dev 与正式版同号
val appVersion = rootDir.resolve("core/Cargo.toml").readLines()
    .first { it.startsWith("version = ") }
    .substringAfter('"').substringBefore('"')
val appVersionCode = appVersion.substringBefore('-').split('.').map(String::toInt)
    .let { (major, minor, patch) -> major * 10000 + minor * 100 + patch }

// 开发版的版本名接 git 短哈希（0.4.2-dev-1a2b3c4，工作区有改动加 +），与桌面安装包、「关于」页一致，
// 看得出装的是哪个提交；拿不到 git 时只写版本号，正式版不接
fun git(vararg args: String): String = providers.exec {
    commandLine("git", "-C", repoRoot.path, *args)
    isIgnoreExitValue = true
}.standardOutput.asText.get().trim()
val appVersionName = if (appVersion.endsWith("-dev")) {
    val rev = git("rev-parse", "--short", "HEAD")
    when {
        rev.isEmpty() -> appVersion
        git("status", "--porcelain").isNotEmpty() -> "$appVersion-$rev+"
        else -> "$appVersion-$rev"
    }
} else {
    appVersion
}

// 发版 CI 从 Secrets 注入，见 docs/notes/release.md
val releaseKeystore = System.getenv("QINGJIAN_ANDROID_KEYSTORE")?.takeIf { it.isNotEmpty() }

android {
    namespace = "app.qingjian.inputmethod"
    compileSdk = 36
    ndkVersion = "29.0.13599879"

    defaultConfig {
        applicationId = "app.qingjian.inputmethod"
        minSdk = 26
        targetSdk = 36
        versionCode = appVersionCode
        versionName = appVersionName
        ndk { abiFilters += androidAbis }
    }

    if (releaseKeystore != null) {
        signingConfigs {
            create("release") {
                storeFile = file(releaseKeystore)
                storePassword = System.getenv("QINGJIAN_ANDROID_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("QINGJIAN_ANDROID_KEY_ALIAS")
                keyPassword = System.getenv("QINGJIAN_ANDROID_KEY_PASSWORD")
            }
        }
    }

    buildFeatures {
        buildConfig = true
    }

    testOptions {
        // 拖删步数这类纯函数用 JVM 单测覆盖，不调 Android API；让 android.jar 的桩返回默认值即可
        unitTests.isReturnDefaultValues = true
    }

    buildTypes {
        debug {
            // 手机上装着发版签名的包时并排装调试版（-PsideBySide），不用卸载、不丢数据；改叫「青简测试」，桌面与输入法列表里分得清
            if (project.hasProperty("sideBySide")) {
                applicationIdSuffix = ".dev"
                versionNameSuffix = "-test"
            }
        }
        release {
            isMinifyEnabled = false
            if (releaseKeystore != null) signingConfig = signingConfigs.getByName("release")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    sourceSets["main"].apply {
        jniLibs.srcDir(nativeLibs)
        assets.srcDir(bundledAssets)
    }
    if (project.hasProperty("sideBySide")) sourceSets["debug"].res.srcDir("src/sideBySide/res")
}

kotlin {
    compilerOptions {
        jvmTarget = org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17
    }
}

// Rust 侧：cargo ndk 编出 libqingjian_android.so，放进 jniLibs 源目录。要先 `cargo install cargo-ndk`。
val cargoNdk by tasks.registering(Exec::class) {
    group = "qingjian"
    description = "cargo ndk 编译 qingjian-android（${androidAbis.joinToString()}，release）"
    workingDir = repoRoot
    // 与 android.defaultConfig.ndk.abiFilters 用同一个开关，-Pabi 决定编哪个 ABI
    val abi = (project.findProperty("abi") as String?) ?: "arm64-v8a"
    val ndkDir = android.sdkDirectory.resolve("ndk/${android.ndkVersion}")
    environment("ANDROID_NDK_HOME", ndkDir.absolutePath)
    commandLine(
        "cargo", "ndk",
        *androidAbis.flatMap { listOf("-t", it) }.toTypedArray(),
        "--platform", "26",
        "-o", nativeLibs.get().asFile.absolutePath,
        "build", "-p", "qingjian-android", "--release", "--locked",
    )
    // 增量交给 cargo 判断，这里每次都跑
    outputs.upToDateWhen { false }
}

// 随包数据：data/generated/ 的产品数据优先，没有就退回 assets/sample/ 样例（与 mac 的 bundle.sh 同一规矩）。
val stageData by tasks.registering(Sync::class) {
    group = "qingjian"
    description = "把随包数据放进 assets/data/"
    val generated = repoRoot.resolve("data/generated")
    val hasGenerated = generated.resolve("dict.qj").isFile
    into(bundledAssets.map { it.dir("data") })
    if (hasGenerated) {
        // 随包词库按 tools/release/dicts.lock 从词库仓库取，语言模型（含章·章句轻量版 zhangju-lite.qjm）按 models.lock 取（data-fetch.sh 解到 data/generated/）；安卓没有越南语输入，不带越南语两本。
        // 其他释义表与领域词库在设置里下载
        from(generated) { include("dict.qj", "zhangju-lite.qjm", "glossary-en.qj", "glossary-zh.qj", "english.qj", "dicts/idioms.qj", "dicts/general.qj") }
        // 五笔码表（形码方案用，与 PC 随包的同一本），放在数据目录顶层
        from(generated.resolve("schemes")) { include("wubi86.qj") }
    } else {
        from(repoRoot.resolve("assets/sample")) { include("dict.tsv", "glossary-en.tsv", "english.tsv") }
    }
    from(repoRoot.resolve("assets/emoji")) { include("emoji-zh.tsv", "emoji-en.tsv") }
    // 词汇等级表（英语 CEFR、日语 JLPT），生词本按级筛与统计页按级分用
    from(repoRoot.resolve("assets/levels")) { include("levels-*.tsv") }
}

tasks.named("preBuild") {
    dependsOn(cargoNdk, stageData)
}

dependencies {
<<<<<<< HEAD
    implementation("androidx.autofill:autofill:1.3.0")
=======
>>>>>>> 49b8117a (feat(android): 删除键划键统一成一套（按位移删词、右滑放回、上划清空、下滑删整行）)
    testImplementation("junit:junit:4.13.2")
}
