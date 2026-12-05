/-
差分测试的 Lean 侧：把同一批输入喂给规范，逐行打印 0/1。
Rust 侧 `crates/qingjian-download/tests/diff_table.rs` 用同样的字母表与长度枚举打印同样的 0/1，
两份输出 diff 为空即说明实现在这批输入上与该规范完全一致。
-/
import Qingjian.Download.Path

open Qingjian.Download.Path

/-- 与 Rust 侧共用的字母表（ASCII，避免编码差异）。 -/
def alphabet : List Char := ['a', '.', '/', '-', '_', 'N', 'U', 'L', 'C', 'O', '1']

/-- 恰好长度 k 的全部串，字典序。 -/
def exactLen : Nat → List (List Char)
  | 0 => [[]]
  | k + 1 => (exactLen k).flatMap fun pre => alphabet.map fun c => pre ++ [c]

/-- 长度 0…n 的串依次排开，两侧必须用同一顺序。 -/
def cases : List (List Char) := (List.range 4).flatMap exactLen

/-- `(相对路径判定, 单段名字判定)`，与 Rust 侧打印顺序一致。 -/
def verdict (s : List Char) : String :=
  (if safeRel s then "1" else "0") ++ " " ++ (if safeName s then "1" else "0")

def main : IO Unit := do
  for s in cases do
    IO.println (verdict s)

#eval main
