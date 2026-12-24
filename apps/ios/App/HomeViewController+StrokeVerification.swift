// 笔画键盘的真机端到端验收（`--parity-verify` 的一项，仅 Debug 编译）。

import UIKit

#if DEBUG
extension HomeViewController {
    /// 验单字、高频部首、通配、分隔词组连打、全角标点；返回做完时的内存占用（MB）。
    func verifyStrokeKeyboard(
        savedLayout: String,
        clock: inout UInt64,
        check: (_ name: String, _ ok: Bool, _ detail: String) -> Void
    ) -> Double {
        let kb = embeddedKeyboard
        SharedStore.keyboardLayout = "STROKE"
        SharedStore.language = "CHINESE"
        SharedStore.traditional = false
        kb.configure(needsGlobeKey: true, themeId: SharedStore.themeId, traditional: false)
        textView.text = ""
        textView.selectedRange = NSRange(location: 0, length: 0)

        func tapStrokeKey(_ label: String) -> Bool {
            clock += 45
            return kb.debugTapNode(label: label, role: "key", timeMs: clock)
        }

        // 1) 空闲态左侧栏是标点，且九键区存在笔画 + 通配 + 分隔 + 标点
        let strokeIdleNodes = kb.debugNodeRects()
        let strokeIdleSide = strokeIdleNodes.filter { $0.role == "side_item" }.map(\.label)
        let strokeKeyLabels = Set(strokeIdleNodes.filter { $0.role == "key" }.map(\.label))
        let hasAllStrokeKeys = ["一", "丨", "丿", "丶", "乛", "通配", "分隔", ":", ";"].allSatisfy { strokeKeyLabels.contains($0) }

        // 2) 单字 + 左列高频部首补全：点「一」→ 左侧出「木」→ 点「木」补全为「一丨丿丶」→ 候选首字为「木」→ 空格上屏并出联想
        let tappedH = tapStrokeKey("一")
        let preAfterH = kb.debugLastMarkedPreedit
        let radSide = kb.debugNodeRects().filter { $0.role == "side_item" }.map(\.label)
        clock += 45
        let tappedWoodRad = kb.debugTapNode(label: "木", role: "side_item", timeMs: clock)
        let preAfterWood = kb.debugLastMarkedPreedit
        let candsWood = kb.debugNodeRects().filter { $0.role == "candidate" }.map(\.label)
        let tappedSpaceWood = tapStrokeKey("空格")
        let textAfterWood = textView.text ?? ""
        let followUpsWood = kb.debugNodeRects().filter { $0.role == "candidate" }.map(\.label)

        // 3) 通配 `?`：点「通配」「乛」「一」「丨」→ preedit「？乛一丨」，候选含「中」
        let wildOk = ["通配", "乛", "一", "丨"].allSatisfy { tapStrokeKey($0) }
        let preWild = kb.debugLastMarkedPreedit
        let candsWild = kb.debugNodeRects().filter { $0.role == "candidate" }.map(\.label)
        _ = tapStrokeKey("重输")

        // 4) 分隔符多字连打：`丨乛一丨'丨乛一` → 候选含「中国」并上屏
        let multiOk = ["丨", "乛", "一", "丨", "分隔", "丨", "乛", "一"].allSatisfy { tapStrokeKey($0) }
        let preMulti = kb.debugLastMarkedPreedit
        let candsMulti = kb.debugNodeRects().filter { $0.role == "candidate" }.map(\.label)
        clock += 45
        let tappedZG = kb.debugTapNode(label: "中国", role: "candidate", timeMs: clock)
        let textAfterZG = textView.text ?? ""

        // 5) 标点键 `:` / `;` 输出全角 `：` / `；`
        let tappedColon = tapStrokeKey(":")
        let tappedSemi = tapStrokeKey(";")
        let textAfterPunct = textView.text ?? ""
        let fpAfterStroke = MemoryProbe.physFootprintMB()

        kb.suspendSession()
        SharedStore.keyboardLayout = savedLayout
        kb.configure(needsGlobeKey: true, themeId: SharedStore.themeId, traditional: false)

        let strokeAllOk = hasAllStrokeKeys
            && strokeIdleSide.first == "，"
            && tappedH && preAfterH == "一"
            && radSide.contains("木")
            && tappedWoodRad && preAfterWood == "一丨丿丶"
            && candsWood.first == "木"
            && tappedSpaceWood && textAfterWood == "木"
            && !followUpsWood.isEmpty
            && wildOk && preWild == "？乛一丨" && candsWild.contains("中")
            && multiOk && preMulti == "丨乛一丨'丨乛一" && candsMulti.contains("中国")
            && tappedZG && textAfterZG == "木中国"
            && tappedColon && tappedSemi && textAfterPunct == "木中国：；"
        check(
            "7H_mobile_stroke_907",
            strokeAllOk,
            String(
                format: "keys=%d side=%@ wood=%@->%@ follow=%d wild=%@(%d) multi=%@(%d) text='%@' fp=%.1fMB",
                hasAllStrokeKeys ? 1 : 0,
                radSide.prefix(4).joined(separator: ","),
                preAfterH,
                preAfterWood,
                followUpsWood.count,
                preWild,
                candsWild.contains("中") ? 1 : 0,
                preMulti,
                candsMulti.contains("中国") ? 1 : 0,
                textAfterPunct,
                fpAfterStroke
            )
        )
        return fpAfterStroke
    }
}
#endif
