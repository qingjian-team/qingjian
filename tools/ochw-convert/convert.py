#!/usr/bin/env python3
"""ochwpro 手写模型权重转换：PyTorch checkpoint → FP16 safetensors（鸿蒙随包）。

    # 下载（网络不通走镜像，如 https://ghproxy.net/https://raw.githubusercontent.com/...）
    curl -L -o ochwpro-final.pt https://www.modelscope.cn/models/bikeand/ochwpro/resolve/master/ochwpro-final.pt
    curl -L -o char_index.json  https://www.modelscope.cn/models/bikeand/ochwpro/resolve/master/char_index.json

    python tools/ochw-convert/convert.py ochwpro-final.pt char_index.json

输出到 assets/handwriting/（stage-data.py 随包拷进 HAP，Rust 侧 qingjian-neural::ochw 加载）：
  - ochw_model_fp16.safetensors  FP16 权重，键名与上游 model_state_dict 一致
  - char_index.json              字符表 {"chars": [...]}，下标即类别下标
脚本末尾用上游同结构模型随机输入自检（形状 / 有限值 / top-5 打印）。
"""

from __future__ import annotations

import json
import math
import sys
from pathlib import Path

import torch
import torch.nn as nn
from safetensors.torch import save_file

ROOT = Path(__file__).resolve().parent.parent.parent
OUT = ROOT / "assets" / "handwriting"

D_MODEL, NHEAD, NUM_LAYERS, DIM_FF = 192, 4, 3, 384


def load_state_dict(path: Path) -> dict[str, torch.Tensor]:
    obj = torch.load(path, map_location="cpu", weights_only=True)
    if "model_state_dict" in obj:
        meta = {k: obj[k] for k in obj if k not in ("model_state_dict", "char_index")}
        print(f"checkpoint 超参：{meta}")
        return obj["model_state_dict"]
    return obj


def convert(state: dict[str, torch.Tensor]) -> dict[str, torch.Tensor]:
    out: dict[str, torch.Tensor] = {}
    for key, value in state.items():
        tensor = value.detach().contiguous()
        if tensor.is_floating_point():
            tensor = tensor.to(torch.float16)
        out[key] = tensor
    return out


class StrokeTransformer(nn.Module):
    """上游 ochwpro/model.py 的同结构副本（dropout 置 0，推理用）。"""

    def __init__(self, num_classes: int, max_seq_len: int = 512):
        super().__init__()
        self.input_proj = nn.Linear(5, D_MODEL)
        self.pe = nn.Parameter(torch.zeros(1, max_seq_len + 1, D_MODEL))
        self.cls_token = nn.Parameter(torch.zeros(1, 1, D_MODEL))
        layer = nn.TransformerEncoderLayer(
            d_model=D_MODEL, nhead=NHEAD, dim_feedforward=DIM_FF,
            dropout=0.0, activation="gelu", batch_first=True, norm_first=True,
        )
        self.transformer = nn.TransformerEncoder(layer, num_layers=NUM_LAYERS)
        self.norm = nn.LayerNorm(D_MODEL)
        self.classifier = nn.Sequential(
            nn.Dropout(0.0), nn.Linear(D_MODEL, D_MODEL // 2), nn.GELU(),
            nn.Dropout(0.0), nn.Linear(D_MODEL // 2, num_classes),
        )

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        h = self.input_proj(x)
        cls = self.cls_token.expand(x.size(0), -1, -1)
        h = torch.cat([cls, h], dim=1)
        h = h + self.pe[:, : h.size(1), :]
        h = self.transformer(h)
        return self.classifier(self.norm(h[:, 0, :]))


def self_check(state: dict[str, torch.Tensor], chars: list[str]) -> None:
    # 副本里位置编码参数叫 pe，上游叫 pos_encoder.pe，对齐后再装
    renamed = {("pe" if k == "pos_encoder.pe" else k): v for k, v in state.items()}
    model = StrokeTransformer(num_classes=len(chars))
    model.eval()
    missing, unexpected = model.load_state_dict(renamed, strict=False)
    print(f"missing={list(missing)} unexpected={list(unexpected)}")
    if missing or unexpected:
        sys.exit("权重对不上模型结构，检查键名")
    with torch.no_grad():
        x = torch.rand(1, 37, 5)
        logits = model(x)
        assert logits.shape == (1, len(chars)), logits.shape
        assert torch.isfinite(logits).all(), "logits 出现非有限值"
        probs = torch.softmax(logits, dim=-1)
        top = torch.topk(probs, 5, dim=-1)
        for idx, p in zip(top.indices[0].tolist(), top.values[0].tolist()):
            print(f"  {chars[idx]} {p:.4f}")
    print("自检通过")


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__)
        return 2
    pt_path, json_path = Path(sys.argv[1]), Path(sys.argv[2])
    state = load_state_dict(pt_path)
    chars = json.loads(json_path.read_text("utf-8"))["chars"]
    print(f"字符表 {len(chars)} 类；权重 {len(state)} 个键")

    OUT.mkdir(parents=True, exist_ok=True)
    tensors = convert(state)
    total = sum(t.numel() * t.element_size() for t in tensors.values())
    save_file(tensors, str(OUT / "ochw_model_fp16.safetensors"))
    (OUT / "char_index.json").write_text(
        json.dumps({"chars": chars}, ensure_ascii=False), encoding="utf-8")
    print(f"写出 {OUT / 'ochw_model_fp16.safetensors'}（{total / 1048576:.2f} MB FP32 等效）")

    fp32 = {k: v.to(torch.float32) for k, v in tensors.items()}
    self_check(fp32, chars)
    return 0


if __name__ == "__main__":
    sys.exit(main())
