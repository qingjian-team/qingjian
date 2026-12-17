// 从 Rust 取回的几种 JSON 数据的解码结构。

import CoreGraphics
import ImageIO
import QuartzCore
import UIKit

struct RawAccessibilityNode: Decodable {
    let id: UInt32
    let label: String
    let role: String
    let x: Float
    let y: Float
    let width: Float
    let height: Float
    let active: Bool
}

struct RawClipboardImageSlot: Decodable {
    let path: String
    let x: Float
    let y: Float
    let w: Float
    let h: Float
    let clipTop: Float
    let clipBottom: Float

    enum CodingKeys: String, CodingKey {
        case path, x, y, w, h
        case clipTop = "clip_top"
        case clipBottom = "clip_bottom"
    }
}

struct RawPhraseEditorSeed: Decodable {
    let text: String
    let group: String
    let code: String
    let groups: [String]
}

final class KeyboardAccessibilityElement: UIAccessibilityElement {
    weak var keyboardView: QingjianKeyboardView?
    var centerPx: CGPoint = .zero

    override func accessibilityActivate() -> Bool {
        keyboardView?.activateAccessibilityPoint(centerPx) ?? false
    }
}
