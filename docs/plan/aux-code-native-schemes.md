# 辅码的原生方案：笔画 / 部首

> 现状：两套原生码表都已实现（`tools/dict-convert stroke` / `radical` + `pack codes --scheme`），
> 设置页可选、可调、可关，与已导入的第三方码表并存。
> **还没做完的是打包**：各平台安装包里目前只有笔画码表 `codes/stroke.qj`，部首码表与两套的
> `schemes/aux-<方案>/` 目录都还没进打包清单（`tools/release/dicts.lock`），见「二、5」。
>
> 拼音首字母那一套按评审去掉：简拼与双拼本来就已经敲了声母或首字母，再按拼音首字母补码
> 几乎筛不出新信息，同音词的码还完全相同。

## 一、两套原生方案的定义

| 方案 | 单字取码 | 词组取码 | 数据来源 | 许可 |
|---|---|---|---|---|
| `stroke` 笔画 | 前 4 笔 + 末笔（`h/s/p/n/z`，点并入 `n`，提并入横） | 每字首笔：二字 2 码、三字 3 码、四字以上前三字首笔 + 末字首笔 | CNS11643 筆順資料 + 大陆序覆盖表（`stroke` 子命令） | OFL-1.1 |
| `radical` 部首 | 拆字表第一块部件（即部首）的读音首字母（`你` → 人 → `r`） | 每字部首首字母 | Core 的 `chaizi.tsv`（開放詞典網漢語拆字字典，CC BY 3.0）第 4 列拆法读音 | CC BY 3.0 |

两套都落成 `字\t码` 的表，由 `pack codes --scheme <方案>` 打成 `.qj`，
与导入的第三方码表走同一套加载路径（`crates/qingjian-platform/src/code_tables/sources.rs`
的 `AuxCodeSources`），在设置里就是两张可选码表。

**没有拆法读音的字不出码**：部首那一套只认拆字表第 4 列（拆法读音）的首字母；那一列缺项、
或首字母不是 ASCII 字母的字直接跳过并计数，不拿第 3 列的部件**字符**顶
（`pack codes` 只认单个小写字母，汉字会让它报错）。

## 二、实现落点（按依赖顺序）

1. **数据与工具**（`tools/dict-convert`）
   - `stroke`：CNS11643「筆順資料」+ 大陆序覆盖表 → `codes/stroke.tsv`
   - `radical`：读 Core 的 `chaizi.tsv` → `codes/radical.tsv`；`--filter` 与 `stroke` 同源
     （缺省用随包笔画码表的字表），`--out` 写在 `--out-dir` 下
   - `pack codes`：`--scheme stroke|radical`（缺省 `stroke`），缺省读 `<out-dir>/codes/<方案>.tsv`、
     写 `<out-dir>/codes/<方案>.qj`，并在**输出目录**下写出 `schemes/aux-<方案>/`
     （`scheme.toml` + `table.qj`）；名称 / 许可 / 署名 / 来源按方案给缺省值
     （部首记真实来源：開放詞典網漢語拆字字典，CC BY 3.0）
2. **平台层**（`crates/qingjian-platform/src/aux_schemes`）
   - 扫随包方案目录（macOS `Resources/schemes/`，其他平台 `data/generated/schemes/`）与
     用户数据目录的 `custom/schemes/`；每个方案一个子目录，带 `scheme.toml`
     （`type = "aux"`、`name`、`table = "table.qj"`、`[words]` 公式 `2 = AaBa`、`3 = AaBaCa`、`4 = AaBaCaZa`）
   - `AuxCodeConfig::pick`：配置里选了且在 → 它；否则随包的笔画（`aux-stroke`）；
     否则第一套没被关掉的（码表被删了也不会让辅码整个不可用）
3. **Core**（`crates/qingjian-core/src/engine/aux_code.rs`）
   - 表驱动：触发键消歧、逐键即筛、词级过滤、辅码态隐藏无码词，两套走同一条路
     （`crates/qingjian-core/src/engine/tests/aux_code.rs` 的 `the_builtin_schemes_filter_the_same_way`）
4. **设置界面**：三平台共用的 `apps/settings`（画在 bamboo-slip 上，按平台画三种外观）
   - 「码表」组列出随包码表、导入的码表与方案，每行「条数 · 许可 · 随包 / 导入」；随包笔画带笔顺写法的说明链接
   - 「辅码方案」下拉框列随包的、导入的与方案，同一时间只用一套
   - 触发键、候选上是否显示码、码删空是否留在辅码，沿用既有三项配置
5. **打包（未完成）**
   - `tools/release/dicts.lock` 现在只有 `stroke-v1.0.0 … codes/stroke.qj`
   - 待办：把 `schemes/aux-stroke/`、`schemes/aux-radical/`（含 `table.qj`）与 `codes/radical.qj` 加进去，
     并确认 macOS `apps/macos/scripts/bundle.sh` 的 `Resources/schemes/`、Windows 安装器与 Linux 包都带上
   - Linux 与 Android 暂不接辅码（平台支持表 `docs/user/platforms/differences.md` 保持 `—`）

## 三、兼容性要求

- 已导入的第三方码表不受影响：导入路径、`.qj` 格式、`config.aux_code.scheme` 指向都不变
- `config.aux_code.scheme` 空着时用随包笔画；已有配置不改也能跑
- 同一时间只用一套，不做跨表合并（合并会产生互相矛盾的码）
- Core 侧不做平台分支

## 四、验收

```
cargo test -p qingjian-dictionary aux_code_table
cargo test -p qingjian-core aux_code
cargo test -p qingjian-platform aux_schemes
cargo deny check bans                      # 新数据来源不引入新依赖
```

设备侧：macOS / Windows 的设置页能看到随包笔画与导入的码表并标出来源；打字时笔画与部首两套都能逐键筛出候选。
打包补完后，两台机器装上安装包即可直接选到 `aux-stroke` / `aux-radical`。
