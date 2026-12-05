/-
差分测试的 Lean 侧：帧切分的出口分类。

Rust 侧 `crates/qingjian-platform/src/protocol/codec.rs` 的单元测试用同一张长度表、
同样的 6 种实际字节数，调用真正的 `read_message`（`&[u8]` 当 `Read`），打印同样的文本。
两边输出应逐行相同，整份文件的 SHA-256 也应相同。
-/
import Qingjian.Platform.Codec

open Qingjian.Platform.Codec

/-- 出口的名字，与 Rust 侧的分类字符串一一对应。 -/
def outcome : Step → String
  | .eof => "eof"
  | .shortPrefix => "short"
  | .tooLarge _ => "toolarge"
  | .truncated _ => "truncated"
  | .frame len _ => "frame " ++ toString len

/-- 前缀声明的长度：0/1/…、字节边界、`MAX_FRAME` 前后、`u32` 最大值。 -/
def declaredLens : List Nat :=
  [0, 1, 2, 3, 4, 5, 8, 255, 256, 65535, 65536, 65537, 16777215, 16777216, 16777217,
    4294967295]

/-- 实际能读到的帧体字节数：0–5。 -/
def bodySizes : List Nat := [0, 1, 2, 3, 4, 5]

def bodyOf (n : Nat) : List UInt8 := List.replicate n (UInt8.ofNat 0x34)

def main : IO Unit := do
  for d in declaredLens do
    for bl in bodySizes do
      IO.println s!"{d} {bl} {outcome (decode (leBytes d ++ bodyOf bl))}"

#eval main
