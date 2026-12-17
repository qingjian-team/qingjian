// 键盘上的轻量浮层：候选条轻提示、验证码胶囊与同步霓虹灯。

import CoreGraphics
import ImageIO
import QuartzCore
import UIKit

extension QingjianKeyboardView {
    /// 在键盘顶部候选条区域展示短时轻提示（按需懒创建并在 2.5 秒后或开始打字时释放，不占常驻显存）。
    func showBanner(_ message: String, duration: TimeInterval = 2.5) {
        bannerHideWorkItem?.cancel()
        let label: UILabel
        if let existing = bannerLabel {
            label = existing
        } else {
            let created = UILabel()
            created.font = .systemFont(ofSize: 12, weight: .medium)
            created.textColor = .white
            created.backgroundColor = UIColor(red: 0x1E / 255.0, green: 0x24 / 255.0, blue: 0x22 / 255.0, alpha: 0.92)
            created.textAlignment = .center
            created.numberOfLines = 2
            created.layer.cornerRadius = 8
            created.layer.masksToBounds = true
            created.isUserInteractionEnabled = false
            addSubview(created)
            bannerLabel = created
            label = created
        }
        label.text = "  \(message)  "
        bringOverlaysToFront()
        layoutBanner()
        label.alpha = 1.0
        let work = DispatchWorkItem { [weak self] in
            self?.hideBanner()
        }
        bannerHideWorkItem = work
        DispatchQueue.main.asyncAfter(deadline: .now() + duration, execute: work)
    }

    func hideBanner() {
        bannerHideWorkItem?.cancel()
        bannerHideWorkItem = nil
        bannerLabel?.removeFromSuperview()
        bannerLabel = nil
    }

    func layoutBanner() {
        guard let label = bannerLabel, bounds.width > 40 else { return }
        let horizontalInset: CGFloat = 14.0
        let maxW = bounds.width - horizontalInset * 2.0
        let fit = label.sizeThatFits(CGSize(width: maxW - 16.0, height: 44.0))
        let h = max(30.0, min(44.0, fit.height + 10.0))
        let w = min(maxW, max(140.0, fit.width + 20.0))
        let x = (bounds.width - w) * 0.5
        let y = surfaceTopOffsetPt + 8.0
        label.frame = CGRect(x: x, y: y, width: w, height: h)
    }

    /// 显示剪贴板识别到的短期验证码一键填入胶囊。
    func showOtpSuggestion(code: String, expiresIn: TimeInterval = 120.0, onCommit: @escaping () -> Void) {
        guard !code.isEmpty, expiresIn > 0 else {
            hideOtpSuggestion()
            return
        }
        otpExpireWorkItem?.cancel()
        otpCommitAction = onCommit

        let container: UIView
        let button: UIButton
        if let existing = otpChipContainer, let existingBtn = otpCodeButton {
            container = existing
            button = existingBtn
        } else {
            let wrap = UIView()
            wrap.backgroundColor = UIColor(red: 0x33 / 255.0, green: 0x6F / 255.0, blue: 0x33 / 255.0, alpha: 0.96)
            wrap.layer.cornerRadius = 15
            wrap.layer.shadowColor = UIColor.black.cgColor
            wrap.layer.shadowOpacity = 0.16
            wrap.layer.shadowRadius = 6
            wrap.layer.shadowOffset = CGSize(width: 0, height: 2)

            let fillBtn = UIButton(type: .system)
            fillBtn.setTitleColor(.white, for: .normal)
            fillBtn.titleLabel?.font = .systemFont(ofSize: 13.5, weight: .semibold)
            fillBtn.addTarget(self, action: #selector(handleOtpChipTapped), for: .touchUpInside)

            let closeBtn = UIButton(type: .system)
            closeBtn.setTitle("×", for: .normal)
            closeBtn.setTitleColor(UIColor.white.withAlphaComponent(0.82), for: .normal)
            closeBtn.titleLabel?.font = .systemFont(ofSize: 16, weight: .medium)
            closeBtn.tag = 701
            closeBtn.addTarget(self, action: #selector(handleOtpDismissTapped), for: .touchUpInside)

            wrap.addSubview(fillBtn)
            wrap.addSubview(closeBtn)
            addSubview(wrap)
            otpChipContainer = wrap
            otpCodeButton = fillBtn
            container = wrap
            button = fillBtn
        }
        button.setTitle("验证码 \(code)", for: .normal)
        container.isHidden = false
        layoutOtpChip()
        bringOverlaysToFront()

        let expire = DispatchWorkItem { [weak self] in
            self?.hideOtpSuggestion()
        }
        otpExpireWorkItem = expire
        DispatchQueue.main.asyncAfter(deadline: .now() + expiresIn, execute: expire)
    }

    func hideOtpSuggestion() {
        otpExpireWorkItem?.cancel()
        otpExpireWorkItem = nil
        otpCommitAction = nil
        otpChipContainer?.removeFromSuperview()
        otpChipContainer = nil
        otpCodeButton = nil
    }

    @objc private func handleOtpChipTapped() {
        let action = otpCommitAction
        hideOtpSuggestion()
        action?()
    }

    @objc private func handleOtpDismissTapped() {
        hideOtpSuggestion()
    }

    func layoutOtpChip() {
        guard let container = otpChipContainer, let button = otpCodeButton, bounds.width > 80 else { return }
        let titleSize = button.sizeThatFits(CGSize(width: bounds.width - 72.0, height: 30.0))
        let closeW: CGFloat = 28.0
        let h: CGFloat = 30.0
        let btnW = max(92.0, titleSize.width + 18.0)
        let w = min(bounds.width - 28.0, btnW + closeW + 4.0)
        let x = (bounds.width - w) * 0.5
        let y = surfaceTopOffsetPt + 6.0
        container.frame = CGRect(x: x, y: y, width: w, height: h)
        button.frame = CGRect(x: 6.0, y: 0, width: max(40.0, w - closeW - 6.0), height: h)
        if let closeBtn = container.viewWithTag(701) {
            closeBtn.frame = CGRect(x: w - closeW, y: 0, width: closeW, height: h)
        }
    }

    /// 触发局域网剪贴板同步边缘霓虹灯。
    func triggerSyncNeon(phase: String, speed: Int64 = 0) {
        guard SharedStore.clipboardSyncNeon else { return }
        let overlay: SyncNeonOverlayView
        if let existing = neonOverlay {
            overlay = existing
        } else {
            let created = SyncNeonOverlayView()
            created.onIdle = { [weak self] in
                self?.neonOverlay?.removeFromSuperview()
                self?.neonOverlay = nil
            }
            addSubview(created)
            neonOverlay = created
            overlay = created
        }
        let topOff = surfaceTopOffsetPt
        overlay.frame = CGRect(x: 0, y: topOff, width: bounds.width, height: max(0, bounds.height - topOff))
        bringOverlaysToFront()
        switch phase {
        case "started":
            overlay.start()
        case "progress":
            overlay.updateSpeed(speed)
        case "finished":
            overlay.finish(success: true)
        case "failed":
            overlay.finish(success: false)
        default:
            break
        }
    }
}
