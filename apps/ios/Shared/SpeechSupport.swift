import Foundation

/// 宿主与键盘两边的语音输入共用的换算。
enum SpeechSupport {
    /// 键盘当前语言对应的识别语言。
    static var locale: Locale {
        switch SharedStore.language.uppercased() {
        case "ENGLISH", "EN": return Locale(identifier: "en-US")
        case "JAPANESE", "JA": return Locale(identifier: "ja-JP")
        default: return Locale(identifier: "zh-CN")
        }
    }

    /// 一段采样的音量，-55..-15 dB 映射到 0..1，供波形用。
    static func level(_ samples: UnsafeBufferPointer<Float>) -> Float {
        guard !samples.isEmpty else { return 0 }
        let energy = samples.reduce(Float(0)) { $0 + $1 * $1 } / Float(samples.count)
        let decibels = 20 * log10(max(energy.squareRoot(), 1e-6))
        return max(0, min(1, (decibels + 55) / 40))
    }
}
