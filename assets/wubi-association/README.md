# 五笔词语联想补充词条

`extra.tsv` 从 [极点五笔扩展词库](https://github.com/sxjudya/rime-wubi86-jidian/blob/513954b197907cb6c5892e6ca2c548c164f8caac/wubi86_jidian_extra.dict.yaml) 生成，来源仓库按 Apache-2.0 授权，许可原文见本目录 `LICENSE`。

仅保留 2 至 10 个汉字、1 至 4 位小写英文字母编码，去除重复词码。上游权重表示码表顺序，本表的词频统一写为 1。该表供 Windows 随包五笔方案的词语联想补充，普通编码候选仍使用原码表。

下载该修订的原始文件后，运行 `python assets/wubi-association/generate.py <原始文件路径>`。脚本先核对上游文件 SHA-256，再生成 `extra.tsv`。
