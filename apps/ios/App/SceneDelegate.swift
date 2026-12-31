import SwiftUI
import UIKit

final class SceneDelegate: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?

    func scene(
        _ scene: UIScene,
        willConnectTo session: UISceneSession,
        options connectionOptions: UIScene.ConnectionOptions
    ) {
        guard let windowScene = scene as? UIWindowScene else { return }
        let window = UIWindow(windowScene: windowScene)

        window.rootViewController = Self.automationRoot()
            ?? UIHostingController(rootView: HomeView().environmentObject(AppStore.shared))

        window.makeKeyAndVisible()
        self.window = window
        #if DEBUG
        M1BenchRunner.runIfRequested()
        #endif
    }

    func sceneDidBecomeActive(_ scene: UIScene) {
        AppStore.shared.refreshSummary()
        ClipboardSyncManager.shared.startIfEnabled()
    }

    func sceneDidEnterBackground(_ scene: UIScene) {
        ClipboardSyncManager.shared.stop()
    }

    /// 真机验收与压测用的启动参数；正式构建不带这个入口。
    private static func automationRoot() -> UIViewController? {
        #if DEBUG
        let automation: Set = ["--parity-verify", "--dump-diag-log", "--m1-bench"]
        guard !automation.isDisjoint(with: ProcessInfo.processInfo.arguments) else { return nil }
        return UINavigationController(rootViewController: HomeViewController())
        #else
        return nil
        #endif
    }
}
