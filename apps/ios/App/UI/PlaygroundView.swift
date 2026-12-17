import SwiftUI
import UIKit

/// 内置键盘试打区（复用既有 `HomeViewController` 的完整 `UITextView` 委托、内嵌 Rust 自绘键盘与 Debug 遥测）。
struct PlaygroundView: View {
    var body: some View {
        PlaygroundRepresentable()
            .ignoresSafeArea(edges: .bottom)
            .navigationTitle("键盘试打区")
            .navigationBarTitleDisplayMode(.inline)
    }
}

private struct PlaygroundRepresentable: UIViewControllerRepresentable {
    func makeUIViewController(context: Context) -> HomeViewController {
        HomeViewController()
    }

    func updateUIViewController(_ uiViewController: HomeViewController, context: Context) {}
}

/// 包装宿主语音识别面板，供 SwiftUI `.sheet` 与 `qingjian://voice` 直接拉起。
struct VoiceSheetRepresentable: UIViewControllerRepresentable {
    let onCommitInline: ((String) -> Void)?

    func makeUIViewController(context: Context) -> UINavigationController {
        let vc = VoiceSheetViewController()
        vc.onCommitInline = onCommitInline
        return UINavigationController(rootViewController: vc)
    }

    func updateUIViewController(_ uiViewController: UINavigationController, context: Context) {}
}
