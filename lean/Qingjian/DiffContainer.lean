/-
差分测试的 Lean 侧：分节表项的判定。
Rust 侧 `crates/qingjian-format/src/file/container.rs` 的单元测试用同样的三层循环打印同样的 0/1。
-/
import Qingjian.Format.Container

open Qingjian.Format.Container

def verdict (fileLen offset length : Nat) : String :=
  if entryFits fileLen offset length then "1" else "0"

def main : IO Unit := do
  for fileLen in List.range 33 do
    for offset in List.range 33 do
      for length in List.range 33 do
        IO.println (verdict fileLen offset length)

#eval main
