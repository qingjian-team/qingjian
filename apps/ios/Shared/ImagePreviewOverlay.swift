import ImageIO
import UIKit

/// 剪贴板图片长按全键盘预览浮层（ImageIO 低内存降采样，关闭即释放）。
final class ImagePreviewOverlay: UIView {
    let imagePath: String
    var onClose: (() -> Void)?
    var onSave: ((String) -> Void)?
    var onCopy: ((String) -> Void)?

    private let imageView = UIImageView()
    private let backButton = UIButton(type: .system)
    private let saveButton = UIButton(type: .system)
    private let copyButton = UIButton(type: .system)

    init(path: String, maxPixelSize: Int) {
        self.imagePath = path
        super.init(frame: .zero)
        backgroundColor = UIColor(white: 0.06, alpha: 0.94)

        imageView.contentMode = .scaleAspectFit
        imageView.image = Self.decodeThumbnail(path: path, maxPixelSize: maxPixelSize)
        addSubview(imageView)

        configureButton(backButton, title: "返回", bg: UIColor(white: 0.22, alpha: 0.95), action: #selector(handleClose))
        configureButton(saveButton, title: "保存相册", bg: UIColor(white: 0.22, alpha: 0.95), action: #selector(handleSave))
        configureButton(copyButton, title: "复制图片", bg: UIColor(red: 0x2F / 255.0, green: 0x8F / 255.0, blue: 0x62 / 255.0, alpha: 1.0), action: #selector(handleCopy))
        addSubview(backButton)
        addSubview(saveButton)
        addSubview(copyButton)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    private func configureButton(_ button: UIButton, title: String, bg: UIColor, action: Selector) {
        button.setTitle(title, for: .normal)
        button.setTitleColor(.white, for: .normal)
        button.titleLabel?.font = .systemFont(ofSize: 13, weight: .semibold)
        button.backgroundColor = bg
        button.layer.cornerRadius = 8.0
        button.addTarget(self, action: action, for: .touchUpInside)
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let barH: CGFloat = 44.0
        let pad: CGFloat = 10.0
        imageView.frame = CGRect(
            x: pad,
            y: pad,
            width: max(1.0, bounds.width - pad * 2.0),
            height: max(1.0, bounds.height - barH - pad * 2.0)
        )
        let btnY = bounds.height - barH + 5.0
        let btnH: CGFloat = 34.0
        let gap: CGFloat = 10.0
        let btnW = max(64.0, (bounds.width - pad * 2.0 - gap * 2.0) / 3.0)
        backButton.frame = CGRect(x: pad, y: btnY, width: btnW, height: btnH)
        saveButton.frame = CGRect(x: pad + btnW + gap, y: btnY, width: btnW, height: btnH)
        copyButton.frame = CGRect(x: pad + (btnW + gap) * 2.0, y: btnY, width: btnW, height: btnH)
    }

    @objc private func handleClose() {
        onClose?()
    }

    @objc private func handleSave() {
        onSave?(imagePath)
    }

    @objc private func handleCopy() {
        onCopy?(imagePath)
    }

    static func decodeThumbnail(path: String, maxPixelSize: Int) -> UIImage? {
        let url = URL(fileURLWithPath: path) as CFURL
        guard let source = CGImageSourceCreateWithURL(url, nil) else { return nil }
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceShouldCacheImmediately: true,
            kCGImageSourceThumbnailMaxPixelSize: max(64, maxPixelSize),
        ]
        guard let cg = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary) else {
            return nil
        }
        return UIImage(cgImage: cg)
    }
}
