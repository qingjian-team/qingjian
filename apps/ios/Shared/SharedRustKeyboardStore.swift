import CoreGraphics
import ImageIO
import QuartzCore
import UIKit

/// 进程级唯一 Rust 键盘句柄管理器：
/// iOS 多次收起/重开键盘时，系统会在同一 `.appex` 进程内创建新的 `UIInputViewController`
/// 而不一定立即释放旧实例。共享唯一 `QjMobileHandle` 并在收起时释放可重建像素缓冲，
/// 既彻底杜绝每次重开叠加 ~10MB 内存，又让二次弹出毫秒级热启。
final class SharedRustKeyboardStore {
    static let shared = SharedRustKeyboardStore()

    private(set) var handle: OpaquePointer?
    private weak var activeOwner: QingjianKeyboardView?

    /// 句柄装配时的 `SharedStore.learningGeneration`。
    private var handleGeneration = 0

    private init() {
        let center = CFNotificationCenterGetDarwinNotifyCenter()
        CFNotificationCenterAddObserver(
            center,
            Unmanaged.passUnretained(self).toOpaque(),
            { _, observer, _, _, _ in
                guard let observer else { return }
                let store = Unmanaged<SharedRustKeyboardStore>.fromOpaque(observer).takeUnretainedValue()
                DispatchQueue.main.async {
                    store.discardIfStale(reattach: true)
                }
            },
            SharedStore.darwinLearningClearedName as CFString,
            nil,
            .deliverImmediately
        )
    }

    func activeHandleIfAvailable() -> OpaquePointer? {
        discardIfStale(reattach: true)
        return handle
    }

    /// 清空学习数据：先把句柄里没落盘的落盘（只清一类时另一类不丢），再销毁句柄、由 `remove` 删文件，
    /// 最后换代号通知键盘扩展丢掉它内存里的旧数据。返回 `remove` 的结果（删掉的文件数）。
    func clearLearning(remove: () -> UInt32) -> UInt32 {
        let owner = activeOwner
        if let h = handle {
            qj_mobile_reset(h)
            dropHandle()
        }
        let removed = remove()
        SharedStore.bumpLearningGeneration()
        owner?.reattachToSharedHandle()
        return removed
    }

    /// 别的进程清空过学习数据：丢掉旧句柄（不落盘），`reattach` 时让正在用的视图重新装配。
    func discardIfStale(reattach: Bool) {
        guard handle != nil, handleGeneration != SharedStore.learningGeneration else { return }
        let owner = activeOwner
        dropHandle()
        if reattach {
            owner?.reattachToSharedHandle()
        }
    }

    private func dropHandle() {
        activeOwner?.detachFromSharedHandle()
        activeOwner = nil
        if let h = handle {
            qj_mobile_destroy(h)
        }
        handle = nil
    }

    func acquire(
        for view: QingjianKeyboardView,
        dataDir: URL,
        userDir: URL?,
        metrics: QjMetrics,
        dark: Bool
    ) -> OpaquePointer? {
        if let prev = activeOwner, prev !== view {
            prev.detachFromSharedHandle()
        }
        discardIfStale(reattach: false)
        activeOwner = view

        if let existing = handle {
            qj_mobile_reset(existing)
            qj_mobile_resize(existing, metrics)
            return existing
        }

        let created: OpaquePointer? = dataDir.path.withCString { dataCStr in
            if let userPath = userDir?.path {
                return userPath.withCString { userCStr in
                    qj_mobile_create(dataCStr, userCStr, metrics, dark ? 1 : 0)
                }
            } else {
                return qj_mobile_create(dataCStr, nil, metrics, dark ? 1 : 0)
            }
        }
        if let created {
            handle = created
            handleGeneration = SharedStore.learningGeneration
        }
        return created
    }

    func memoryWarning(from view: QingjianKeyboardView) {
        guard activeOwner === view || activeOwner == nil else { return }
        discardIfStale(reattach: true)
        if let h = handle {
            qj_mobile_memory_warning(h)
        }
        MemoryProbe.reclaimMallocCaches()
    }

    func detach(_ view: QingjianKeyboardView) {
        if activeOwner === view {
            activeOwner = nil
        }
    }
}
