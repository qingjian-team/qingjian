# handwriting/ — 手写识别模型（ochwpro）

鸿蒙端手写输入（K21 面板）的本地识别模型，随 HAP 打包（`apps/ohos/scripts/stage-data.py`
拷进 rawfile，DataBootstrap 解到沙箱 data 目录）。Rust 侧推理在
`crates/qingjian-neural/src/ochw/`，转换脚本在 `tools/ochw-convert/convert.py`。

## 文件

- `ochw_model_fp16.safetensors`（3.3 MB）— StrokeTransformer 权重（FP16），键名与上游
  `model_state_dict` 一致。
- `char_index.json` — 字符表 `{"chars": [...]}`，下标即模型输出的 7356 个类别。

## 来源

- 模型与训练代码：ochwpro（github.com/ximeiorg/ochwpro，Xime 输入法的手写模型）。
- 权重取自 ModelScope `bikeand/ochwpro` 的 `ochwpro-final.pt`（FP32）转 FP16；
  字符表同仓库的 `char_index.json`。
- 架构：StrokeTransformer — 5 维笔画特征（x/y 归一 + dx/dy + pen_down）→ 线性投影
  192 维 → [CLS] + 可学习位置编码 → 3 层 pre-norm Transformer（4 头、FFN 384）→
  两层 MLP 分类头，约 1.72M 参数；CASIA-OLHWDB 离线手写汉字数据训练，7356 类。

## 许可

- 模型仓库上游未标许可，训练数据 CASIA-OLHWDB 由中科院发布，**再分发条款发布前要确认一次**
  （设计文档 docs/design/harmony-handwriting.md 已记为待办）。
- 转换脚本与本仓库的推理实现为原创代码，随仓库许可。
