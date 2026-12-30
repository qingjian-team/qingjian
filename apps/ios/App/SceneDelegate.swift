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

        let args = ProcessInfo.processInfo.arguments
        let automationMode = args.contains("--parity-verify")
            || args.contains("--dump-diag-log")
            || args.contains("--m1-bench")

        if automationMode {
            let home = HomeViewController()
            window.rootViewController = UINavigationController(rootViewController: home)
        } else {
            let root = HomeView().environmentObject(AppStore.shared)
            window.rootViewController = UIHostingController(rootView: root)
        }

        window.makeKeyAndVisible()
        self.window = window
        M1BenchRunner.runIfRequested()

        if let url = connectionOptions.urlContexts.first?.url {
            DispatchQueue.main.async {
                AppStore.shared.handleDeepLink(url)
            }
        }
    }

    func scene(_ scene: UIScene, openURLContexts URLContexts: Set<UIOpenURLContext>) {
        guard let url = URLContexts.first?.url else { return }
        AppStore.shared.handleDeepLink(url)
    }

    func sceneDidBecomeActive(_ scene: UIScene) {
        AppStore.shared.refreshSummary()
        ClipboardSyncManager.shared.startIfEnabled()
    }

    func sceneDidEnterBackground(_ scene: UIScene) {
        ClipboardSyncManager.shared.stop()
    }
}
