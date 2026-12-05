/-
差分测试的 Lean 侧：清单尺寸判定。

Rust 侧 `crates/qingjian-download/src/fetch.rs` 的 `sizes_match_the_lean_spec`
用同一张尺寸表、同一种枚举顺序打印同样的 0/1（480 行）：
`n` 块同尺寸（`n = 0..=9`），再补上两块不同尺寸的全部组合；整包声明值取
「和、和 −1、和 +1、512 MiB、512 MiB + 1」，顺序与 `archivesFor` 一致。
-/
import Qingjian.Download.Manifest

open Qingjian.Download.Manifest

/-- 单块尺寸的取样点：0、1、1 KiB、比 64 MiB 少一、正好 64 MiB、多一。 -/
def sizes : List Nat := [0, 1, 1024, MAX_PART - 1, MAX_PART, MAX_PART + 1]

/-- 整包声明值的取样点，顺序要与 Rust 侧 `archives_for` 相同。 -/
def archivesFor (sum : Nat) : List Nat :=
  (if sum > 0 then [sum - 1] else []) ++ [sum, sum + 1, MAX_ARCHIVE, MAX_ARCHIVE + 1]

def verdict (parts : List Nat) (archive : Nat) : String :=
  if checkSizes parts archive then "1" else "0"

def main : IO Unit := do
  for count in List.range 10 do
    for size in sizes do
      for archive in archivesFor (count * size) do
        IO.println (verdict (List.replicate count size) archive)
  for first in sizes do
    for second in sizes do
      for archive in archivesFor (first + second) do
        IO.println (verdict [first, second] archive)

#eval main
