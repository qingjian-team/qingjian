# 辅码的原生方案：拼音 / 笔画 / 部首

> 现状：随包的只有**笔画**一套（CNS11643 笔顺 + 大陆序覆盖，`tools/dict-convert stroke` → `codes/stroke.qj`）。
> 目标：拼音、笔画、部首三套都随包，设置页可选、可调、可关，互不干扰，且不破坏已导入的第三方码表。

## 一、三套原生方案的定义

| 方案 | 单字取码 | 词组取码 | 数据来源 |
|---|---|---|---|
| `stroke` 笔画 | 前 4 笔 + 末笔（`h/s/p/n/z`，点并入 `n`，提并入横） | 每字首笔：二字 2 码、三字 3 码、四字以上前三字首笔 + 末字首笔 | CNS11643 筆順 + 大陆序覆盖（已实现） |
| `pinyin` 拼音 | 拼音首字母（多音字取常用读音） | 每字拼音首字母 | `data/generated/opensource/pinyin-data.txt`（mozillazg/pinyin-data，已有 44442 行） |
| `radical` 部首 | 部首的康熙编号 → 两位数字码，或一级部首字母码 | 每字部首码的首位 | 需引入 Unihan `kRSUnicode`（Unicode License），与现有 `data/opensource` 的许可登记一致 |

三套都以「`字\t码` 表 → 打包成 `.qj`」的形式随包，与笔画同一套加载路径（`aux_code_table`），
所以设置里它们就是三张可选码表，第三方导入的表与之并列。

## 二、要动的地方（按依赖顺序）

1. **数据与工具**（`tools/dict-convert`）
   - 新子命令 `pinyin`：读 `pinyin-data.txt` → `codes/pinyin.tsv`（`字\t首字母`），多音字取第一个读音并记录告警
   - 新子命令 `radical`：读 Unihan `Unihan_IRGSources.txt` 的 `kRSUnicode` → `codes/radical.tsv`（`字\t部首编号`），
     繁体/异体取其本身条目，缺字不猜
   - `pack codes` 扩展：把 `stroke` / `pinyin` / `radical` 三张 TSV 各自打成 `.qj`，元数据里记 `name` 与 `source`
   - `data/opensource` 里登记 Unihan 的许可与来源（与现有条目同格式）

2. **平台层**（`crates/qingjian-platform/src/aux_schemes`）
   - 随包的三个方案目录：`schemes/stroke/`、`schemes/pinyin/`、`schemes/radical/`，各带 `scheme.toml`
     （`type = "aux"`、`name`、`table = "*.qj"`、`words` 公式）
   - `AuxCodeConfig.pick` 已支持多本共存；只补「缺省启用哪本」与「方案缺失时回退」的规则

3. **Core**（`crates/qingjian-core/src/engine/aux_code.rs`）
   - 无需改语义：三套都是表驱动，触发键、逐键即筛、词级过滤、辅码态隐藏无码词的逻辑不变
   - 补一条约束：同一辅码键在不同方案下含义相同（都是 `h/s/p/n/z` 以外的字母或数字），换方案不清空输入

4. **设置界面**（Windows `apps/windows/settings/src/panel/pages/aux_code.rs`、macOS `apps/macos/src/host/aux_code.rs`）
   - 码表列表里列出随包三本 + 用户导入的表，每本可单独启停（`config.aux_code.disabled`）
   - 显示：方案名、来源（随包 / 导入）、条目数、「有词无码」条数
   - 触发键、候选上是否显示码、辅码对排序的权重，沿用现有三项配置

5. **测试**
   - 每套各一组：`cargo test -p qingjian-core aux_code`、`-p qingjian-dictionary aux_code_table`、
     `-p qingjian-platform aux_schemes`
   - 端到端：`dongguaxigua;ppph` 这类「整句 + 辅码」仍按设计文档「后续」处理（当前不做，整句不出候选）

## 三、兼容性要求

- 已导入的第三方码表不受影响：导入路径、`.qj` 格式、`config.aux_code.scheme` 指向都不变
- `config.aux_code.scheme` 缺省值改为 `stroke`（原来就是笔画），已有配置不改也能跑
- 三本同时启用时按「方案优先级」取第一个命中的码，不做跨表合并（合并会产生互相矛盾的码）
- Linux 与 Android 暂不接（平台支持表 `docs/user/platforms/differences.md` 保持 `—`），Core 侧不做平台分支

## 四、验收

```
cargo test -p qingjian-dictionary aux_code_table
cargo test -p qingjian-core aux_code
cargo test -p qingjian-platform aux_schemes
cargo deny check bans                      # 新数据来源不引入新依赖
```

设备侧：Windows 设置页能看到三本码表并可分别启停；打字时三类辅码都能逐键筛出候选。
