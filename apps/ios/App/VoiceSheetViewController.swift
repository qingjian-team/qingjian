import UIKit

/// 宿主 App 语音识别交互面板（竹青径向光晕 + 24 根动态波形 + 撤回/话筒/完成三圆钮）。
///
/// 从外部 App 经 `qingjian://voice` 跳转而来时，同时自动激活 `VoiceRelayHost` 后台音频待命（5 分钟）：
/// 用户既可以直接在这里说完返回上屏，也可以直接切回原来的应用，在键盘里拉起 Rust 全自绘语音面板无缝说话。
final class VoiceSheetViewController: UIViewController {
    var onCommitInline: ((String) -> Void)?

    private let manager = VoiceInputManager()
    private let relayBadgeLabel = UILabel()
    private let transcriptView = UITextView()
    private let waveView = VoiceWaveBarsView()
    private let hintLabel = UILabel()
    private let cancelRoundButton = UIButton(type: .system)
    private let micRoundButton = UIButton(type: .system)
    private let doneRoundButton = UIButton(type: .system)
    private let glowLayer = CAGradientLayer()

    override func viewDidLoad() {
        super.viewDidLoad()
        title = "语音输入"
        view.backgroundColor = .systemGroupedBackground

        navigationItem.leftBarButtonItem = UIBarButtonItem(
            title: "关闭",
            style: .plain,
            target: self,
            action: #selector(didTapClose)
        )
        navigationItem.rightBarButtonItem = UIBarButtonItem(
            title: "识别设置",
            style: .plain,
            target: self,
            action: #selector(openVoiceSettings)
        )

        setupUI()
        bindManager()
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        // 从系统键盘跳回宿主时，顺带激活后台音频待命，后续返回原应用可直接在键盘里用 Rust 语音面板
        if onCommitInline == nil {
            VoiceRelayHost.shared.armBackgroundRelay { [weak self] armed, _ in
                self?.relayBadgeLabel.text = armed
                    ? "后台语音已待命（5 分钟）· 返回原应用可直接在键盘内说话"
                    : "当前引擎：\(self?.providerDisplayName() ?? "系统语音")"
            }
        } else {
            relayBadgeLabel.text = "当前引擎：\(providerDisplayName())"
        }
        if manager.state == .idle {
            manager.keepAudioSessionActive = (onCommitInline == nil)
            manager.start()
        }
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        manager.cancel()
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        glowLayer.frame = view.bounds
    }

    private func providerDisplayName() -> String {
        SharedStore.voiceProviderOptions.first(where: { $0.id == SharedStore.voiceProvider })?.label ?? "系统语音识别"
    }

    private func setupUI() {
        let brand = UIColor(red: 0x33 / 255.0, green: 0x6F / 255.0, blue: 0x33 / 255.0, alpha: 1.0)
        glowLayer.type = .radial
        glowLayer.colors = [brand.withAlphaComponent(0.22).cgColor, UIColor.clear.cgColor]
        glowLayer.startPoint = CGPoint(x: 0.5, y: 0.62)
        glowLayer.endPoint = CGPoint(x: 1.1, y: 1.15)
        view.layer.insertSublayer(glowLayer, at: 0)

        relayBadgeLabel.font = .systemFont(ofSize: 12, weight: .medium)
        relayBadgeLabel.textColor = brand
        relayBadgeLabel.textAlignment = .center
        relayBadgeLabel.numberOfLines = 2
        relayBadgeLabel.text = "正在激活麦克风与后台语音协同…"

        transcriptView.font = .systemFont(ofSize: 19)
        transcriptView.backgroundColor = .secondarySystemGroupedBackground
        transcriptView.layer.cornerRadius = 18
        transcriptView.textContainerInset = UIEdgeInsets(top: 16, left: 16, bottom: 16, right: 16)
        transcriptView.text = ""

        hintLabel.font = .systemFont(ofSize: 13)
        hintLabel.textColor = .secondaryLabel
        hintLabel.textAlignment = .center
        hintLabel.numberOfLines = 2
        hintLabel.text = "正在聆听，说完点中间话筒…"

        configureSideButton(cancelRoundButton, title: "撤回输入", tint: .secondaryLabel)
        cancelRoundButton.addTarget(self, action: #selector(didTapResetOrCancel), for: .touchUpInside)

        micRoundButton.backgroundColor = .secondarySystemGroupedBackground
        micRoundButton.tintColor = brand
        micRoundButton.layer.cornerRadius = 34
        micRoundButton.layer.borderWidth = 2
        micRoundButton.layer.borderColor = brand.withAlphaComponent(0.55).cgColor
        micRoundButton.setImage(
            UIImage(systemName: "mic.fill", withConfiguration: UIImage.SymbolConfiguration(pointSize: 26, weight: .semibold)),
            for: .normal
        )
        micRoundButton.addTarget(self, action: #selector(didTapMicToggle), for: .touchUpInside)

        configureSideButton(doneRoundButton, title: onCommitInline == nil ? "完成上屏" : "直接上屏", tint: brand)
        doneRoundButton.addTarget(self, action: #selector(didTapCommitManual), for: .touchUpInside)

        let controlsRow = UIStackView(arrangedSubviews: [cancelRoundButton, micRoundButton, doneRoundButton])
        controlsRow.axis = .horizontal
        controlsRow.alignment = .center
        controlsRow.distribution = .equalCentering
        controlsRow.spacing = 24

        for v in [relayBadgeLabel, transcriptView, waveView, hintLabel, controlsRow] {
            v.translatesAutoresizingMaskIntoConstraints = false
            view.addSubview(v)
        }

        NSLayoutConstraint.activate([
            relayBadgeLabel.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor, constant: 10),
            relayBadgeLabel.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 16),
            relayBadgeLabel.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -16),

            transcriptView.topAnchor.constraint(equalTo: relayBadgeLabel.bottomAnchor, constant: 12),
            transcriptView.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 16),
            transcriptView.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -16),
            transcriptView.heightAnchor.constraint(greaterThanOrEqualToConstant: 150),

            waveView.topAnchor.constraint(equalTo: transcriptView.bottomAnchor, constant: 22),
            waveView.centerXAnchor.constraint(equalTo: view.centerXAnchor),
            waveView.widthAnchor.constraint(equalTo: view.widthAnchor, multiplier: 0.62),
            waveView.heightAnchor.constraint(equalToConstant: 44),

            hintLabel.topAnchor.constraint(equalTo: waveView.bottomAnchor, constant: 12),
            hintLabel.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 20),
            hintLabel.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -20),

            micRoundButton.widthAnchor.constraint(equalToConstant: 68),
            micRoundButton.heightAnchor.constraint(equalToConstant: 68),
            cancelRoundButton.widthAnchor.constraint(equalToConstant: 96),
            cancelRoundButton.heightAnchor.constraint(equalToConstant: 44),
            doneRoundButton.widthAnchor.constraint(equalToConstant: 96),
            doneRoundButton.heightAnchor.constraint(equalToConstant: 44),

            controlsRow.topAnchor.constraint(equalTo: hintLabel.bottomAnchor, constant: 22),
            controlsRow.centerXAnchor.constraint(equalTo: view.centerXAnchor),
            controlsRow.bottomAnchor.constraint(lessThanOrEqualTo: view.safeAreaLayoutGuide.bottomAnchor, constant: -24),
        ])
    }

    private func configureSideButton(_ btn: UIButton, title: String, tint: UIColor) {
        btn.setTitle(title, for: .normal)
        btn.setTitleColor(tint, for: .normal)
        btn.titleLabel?.font = .systemFont(ofSize: 14, weight: .semibold)
        btn.backgroundColor = .secondarySystemGroupedBackground
        btn.layer.cornerRadius = 22
    }

    private func bindManager() {
        manager.onPartial = { [weak self] text in
            self?.transcriptView.text = text
        }
        manager.onLevel = { [weak self] level in
            self?.waveView.push(level: level)
        }
        manager.onStateChanged = { [weak self] state in
            guard let self else { return }
            let brand = UIColor(red: 0x33 / 255.0, green: 0x6F / 255.0, blue: 0x33 / 255.0, alpha: 1.0)
            switch state {
            case .idle:
                self.waveView.reset()
                self.micRoundButton.tintColor = brand
                self.micRoundButton.layer.borderColor = brand.withAlphaComponent(0.55).cgColor
            case .recording:
                self.hintLabel.text = "正在聆听，说完点中间话筒"
                self.micRoundButton.tintColor = .systemRed
                self.micRoundButton.layer.borderColor = UIColor.systemRed.withAlphaComponent(0.6).cgColor
            case .finishing:
                self.waveView.reset()
                self.hintLabel.text = "正在识别…"
            }
        }
        manager.onFinal = { [weak self] text in
            guard let self else { return }
            let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
            if !trimmed.isEmpty {
                self.transcriptView.text = trimmed
                self.deliverResult(trimmed)
            } else {
                self.hintLabel.text = "没有听到清晰语音，点话筒重试"
            }
        }
        manager.onError = { [weak self] message in
            self?.hintLabel.text = message
        }
    }

    private func deliverResult(_ text: String) {
        if let onCommitInline {
            onCommitInline(text)
            dismiss(animated: true)
            return
        }
        SharedStore.savePendingVoiceText(text)
        UIPasteboard.general.string = text
        hintLabel.text = "已就绪！点击左上角返回原应用，键盘将自动上屏"
    }

    @objc private func didTapMicToggle() {
        switch manager.state {
        case .idle:
            manager.start()
        case .recording:
            manager.finish()
        case .finishing:
            break
        }
    }

    @objc private func didTapResetOrCancel() {
        manager.cancel()
        transcriptView.text = ""
        hintLabel.text = "已撤回，点中间话筒重新说话"
    }

    @objc private func didTapCommitManual() {
        manager.cancel()
        let text = transcriptView.text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else {
            hintLabel.text = "当前没有可上屏的文字"
            return
        }
        deliverResult(text)
    }

    @objc private func didTapClose() {
        manager.cancel()
        dismiss(animated: true)
    }

    @objc private func openVoiceSettings() {
        manager.cancel()
        navigationController?.pushViewController(VoiceSettingsViewController(), animated: true)
    }
}

/// 24 根居中渐变竹青波形条（对齐 `crates/qingjian-mobile/src/panel/voice.rs`）。
private final class VoiceWaveBarsView: UIView {
    private static let barCount = 24
    private var levels = [Float](repeating: 0, count: barCount)

    override init(frame: CGRect) {
        super.init(frame: frame)
        backgroundColor = .clear
        isOpaque = false
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func push(level: Float) {
        levels.removeFirst()
        levels.append(max(0, min(1, level)))
        setNeedsDisplay()
    }

    func reset() {
        levels = [Float](repeating: 0, count: Self.barCount)
        setNeedsDisplay()
    }

    override func draw(_ rect: CGRect) {
        guard let ctx = UIGraphicsGetCurrentContext() else { return }
        let barW: CGFloat = 3.0
        let maxHalf = rect.height * 0.46
        let step = rect.width / CGFloat(Self.barCount)
        let mid = CGFloat(Self.barCount - 1) * 0.5
        let cy = rect.midY
        for (i, raw) in levels.enumerated() {
            let edge = 1.0 - abs(CGFloat(i) - mid) / CGFloat(Self.barCount)
            let half = barW * 0.5 + (maxHalf - barW * 0.5) * CGFloat(raw) * edge
            let cx = step * (CGFloat(i) + 0.5)
            let alpha = min(1.0, (140.0 + 115.0 * edge) / 255.0)
            let color = UIColor(red: 0x33 / 255.0, green: 0x6F / 255.0, blue: 0x33 / 255.0, alpha: alpha)
            ctx.setFillColor(color.cgColor)
            let barRect = CGRect(x: cx - barW * 0.5, y: cy - half, width: barW, height: half * 2.0)
            ctx.addPath(UIBezierPath(roundedRect: barRect, cornerRadius: barW * 0.5).cgPath)
            ctx.fillPath()
        }
    }
}
