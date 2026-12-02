# 含章模型名称与检查点

「含章」是青简本地神经模型系列。下面的检查点编号来自现有模型配置，用于追溯权重；两款模型尚未指定正式发行版本。应用版本和数据 Release 标签也不充当模型版本。

| 模型 | 英文名 | 标识 | 用途 | 当前检查点 / 版本 |
| --- | --- | --- | --- | --- |
| 含章·章句 | Hanzhang Zhangju — word-level trigram language model | `hanzhang-zhangju` | 青简自训中文词级三元语言模型（`.qjm`，`Kind::TrigramModel`）：负责整句词图打分、上屏后继联想与选词重排短语分；桌面端随包完整版（`zhangju-full.qjm`），移动端随包轻量版（`zhangju-lite.qjm`） | `v1.0.0`（20261201） |
| 含章·通变 | Hanzhang Tongbian — neural pinyin decoding and correction | `hanzhang-tongbian` | 拼音到汉字解码：直接生成整句（干净拼音 ≥ 6 个音节时为首选，更短、没打完、纠正过的排在词图后面）与词图未覆盖时的生成 | `small-15000` |
| 含章·知微 | Hanzhang Zhiwei — context-aware candidate rescoring | `hanzhang-zhiwei` | 依据光标前文给整句候选重排。**2026-10-27 下线**：同是看前文排序，知意强得多（开发集首选 75.0 对 58.0），产品不再加载 | `small-155478` |

`tools/release/pack-model.sh` 把正式名称写进 `.qjm` 的 `name` 元数据，`version` 暂记型号 `hanzhang-tongbian-small` / `hanzhang-zhiwei-small`，不附检查点编号。文件名与型号相同，分别放在 `models/hanzhang-tongbian/` 与 `models/hanzhang-zhiwei/`；检查点仍记录在上表和原始配置中，模型仓库的 Release 标签与主仓库的 `tools/release/models.lock` 锁定具体字节。

改名称或元数据时，两份模型都要重新打包并重算哈希；不能只改脚本而沿用旧 `.qjm`。发布时在模型仓库发新版本，随包的（含章·通变）再更新 `tools/release/models.lock`。
