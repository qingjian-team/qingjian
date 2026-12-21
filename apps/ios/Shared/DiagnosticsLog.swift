import Darwin
import Foundation
import os.log
import UIKit

/// 生产级隐私安全运行日志：按天写入 App Group `logs/qingjian-YYYY-MM-DD.log`（自动保留 7 天、单文件 512 KB 上限），
/// 隐私规则与安卓日志相同：
/// - 默认模式只记录生命周期、配置摘要、内存水位、异常与上屏计数，**绝不记录用户打字内容**；
/// - 用户在「设置 → 诊断与日志」手动开启「详细诊断日志」后，才会逐键记录非私密输入框的触控位移与命令轨迹；
/// - 密码框与私密输入框（`privateInput == true`）在任何模式下均严格跳过，零记录。
enum DiagnosticsLog {
    private static let osLog = OSLog(subsystem: "app.qingjian.inputmethod", category: "Diagnostics")
    private static let queue = DispatchQueue(label: "app.qingjian.diagnostics", qos: .utility)
    private static let maxFileBytes: UInt64 = 512 * 1024
    private static let retentionDays: Int = 7

    private static var processTag: String = "app"
    private static var didStart: Bool = false

    private static let dayFormatter: DateFormatter = {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.dateFormat = "yyyy-MM-dd"
        return f
    }()

    private static let timeFormatter: DateFormatter = {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.dateFormat = "HH:mm:ss.SSS"
        return f
    }()

    private static let exportStampFormatter: DateFormatter = {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.dateFormat = "yyyyMMdd-HHmmss"
        return f
    }()

    static var isVerbose: Bool {
        SharedStore.verboseLog
    }

    static func configure(process: String) {
        processTag = process
        guard !didStart else { return }
        didStart = true
        let pid = ProcessInfo.processInfo.processIdentifier
        let fp = MemoryProbe.physFootprintMB()
        let ver = appVersionString()
        let osVer = ProcessInfo.processInfo.operatingSystemVersionString
        let hw = hardwareModel()
        let verbose = isVerbose
        info("start proc=\(process) pid=\(pid) app=\(ver) device=\(hw) ios=\"\(osVer)\" fp=\(String(format: "%.2f", fp))MB verbose=\(verbose ? 1 : 0)")
        queue.async {
            pruneOldLogsLocked()
        }
    }

    static func info(_ message: String) {
        write(level: "I", message: message)
    }

    static func warn(_ message: String) {
        write(level: "W", message: message)
    }

    static func error(_ message: String) {
        write(level: "E", message: message)
    }

    /// 仅在开启「详细诊断日志」且当前非私密输入框时写入。
    static func verbose(_ message: String, isPrivate: Bool) {
        guard !isPrivate, isVerbose else { return }
        write(level: "D", message: message)
    }

    private static func write(level: String, message: String) {
        let now = Date()
        let proc = processTag
        let pid = ProcessInfo.processInfo.processIdentifier
        let sanitized = message.replacingOccurrences(of: "\n", with: "\\n")
        queue.async {
            let line = "\(timeFormatter.string(from: now)) [\(level)][\(proc):\(pid)] \(sanitized)\n"
            appendLineLocked(line, date: now)
        }
        if level == "E" {
            os_log("%{public}@", log: osLog, type: .error, sanitized)
        } else if level == "W" {
            os_log("%{public}@", log: osLog, type: .default, sanitized)
        }
    }

    static func logsDirectory() -> URL? {
        guard let base = SharedStore.userDataDirectory() else { return nil }
        let dir = base.appendingPathComponent("logs", isDirectory: true)
        if !FileManager.default.fileExists(atPath: dir.path) {
            try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        }
        return dir
    }

    static func totalLogBytes() -> UInt64 {
        queue.sync {
            guard let dir = logsDirectory(),
                  let files = try? FileManager.default.contentsOfDirectory(
                      at: dir,
                      includingPropertiesForKeys: [.fileSizeKey],
                      options: .skipsHiddenFiles
                  ) else {
                return 0
            }
            var total: UInt64 = 0
            for url in files where url.pathExtension == "log" {
                if let size = (try? url.resourceValues(forKeys: [.fileSizeKey]))?.fileSize {
                    total += UInt64(max(0, size))
                }
            }
            return total
        }
    }

    static func totalLogSizeText() -> String {
        let bytes = totalLogBytes()
        if bytes == 0 { return "0 KB" }
        if bytes < 1024 { return "\(bytes) B" }
        if bytes < 1024 * 1024 {
            return String(format: "%.1f KB", Double(bytes) / 1024.0)
        }
        return String(format: "%.2f MB", Double(bytes) / (1024.0 * 1024.0))
    }

    static func clearLogs() {
        queue.sync {
            guard let dir = logsDirectory(),
                  let files = try? FileManager.default.contentsOfDirectory(
                      at: dir,
                      includingPropertiesForKeys: nil,
                      options: .skipsHiddenFiles
                  ) else {
                return
            }
            for url in files where url.pathExtension == "log" {
                try? FileManager.default.removeItem(at: url)
            }
        }
        info("logs cleared by user")
    }

    /// 汇总设备信息、非敏感配置与最近 7 天日志，生成可供系统分享面板发送给开发者的单文件诊断报告。
    static func exportDiagnosticsFile() -> URL? {
        queue.sync {
            let now = Date()
            var report = ""
            report += "Qingjian iOS Diagnostics Report\n"
            report += "Generated: \(ISO8601DateFormatter().string(from: now))\n"
            report += "App Version: \(appVersionString())\n"
            report += "Device: \(hardwareModel())\n"
            report += "iOS: \(ProcessInfo.processInfo.operatingSystemVersionString)\n"
            report += String(format: "Host Footprint: %.2f MB\n", MemoryProbe.physFootprintMB())
            report += "Settings: layout=\(SharedStore.keyboardLayout) lang=\(SharedStore.language)/\(SharedStore.languagePartner) "
            report += "theme=\(SharedStore.themeId) height=\(SharedStore.heightPercent)% "
            report += "textSize=\(SharedStore.textSize)/\(SharedStore.keyTextSize) arrangement=\(SharedStore.arrangement) "
            report += "flickSymbols=\(SharedStore.flickSymbols) flickDownEdit=\(SharedStore.flickDownEdit) flickClear=\(SharedStore.flickClear) flickDeleteLine=\(SharedStore.flickDeleteLine) flickDeleteWord=\(SharedStore.flickDeleteWord) byCharZh=\(SharedStore.flickDeleteByCharChinese) byCharEn=\(SharedStore.flickDeleteByCharEnglish) "
            report += "spaceCursor=\(SharedStore.spaceCursor) traditional=\(SharedStore.traditional) "
            report += "learningLang=\(SharedStore.learningLanguage) verboseLog=\(SharedStore.verboseLog)\n"
            report += "----------------------------------------\n"

            if let dir = logsDirectory(),
               let files = try? FileManager.default.contentsOfDirectory(
                   at: dir,
                   includingPropertiesForKeys: nil,
                   options: .skipsHiddenFiles
               ) {
                let sorted = files
                    .filter { $0.pathExtension == "log" }
                    .sorted { $0.lastPathComponent < $1.lastPathComponent }
                if sorted.isEmpty {
                    report += "(no log files)\n"
                } else {
                    for file in sorted {
                        report += "\n===== \(file.lastPathComponent) =====\n"
                        if let text = try? String(contentsOf: file, encoding: .utf8) {
                            report += text
                        }
                    }
                }
            } else {
                report += "(logs directory unavailable)\n"
            }

            let fileName = "qingjian-ios-diagnostics-\(exportStampFormatter.string(from: now)).txt"
            let outUrl = FileManager.default.temporaryDirectory.appendingPathComponent(fileName)
            do {
                try report.write(to: outUrl, atomically: true, encoding: .utf8)
                return outUrl
            } catch {
                return nil
            }
        }
    }

    static func readRecentText(maxBytes: Int = 64 * 1024) -> String {
        queue.sync {
            guard let dir = logsDirectory(),
                  let files = try? FileManager.default.contentsOfDirectory(
                      at: dir,
                      includingPropertiesForKeys: nil,
                      options: .skipsHiddenFiles
                  ) else {
                return "(no logs)"
            }
            let sorted = files
                .filter { $0.pathExtension == "log" }
                .sorted { $0.lastPathComponent < $1.lastPathComponent }
            var combined = ""
            for file in sorted {
                if let text = try? String(contentsOf: file, encoding: .utf8) {
                    combined += "===== \(file.lastPathComponent) =====\n" + text
                }
            }
            if combined.utf8.count > maxBytes {
                let tailData = Data(combined.utf8.suffix(maxBytes))
                return String(decoding: tailData, as: UTF8.self)
            }
            return combined.isEmpty ? "(empty)" : combined
        }
    }

    private static func appendLineLocked(_ line: String, date: Date) {
        guard let dir = logsDirectory() else { return }
        let file = dir.appendingPathComponent("qingjian-\(dayFormatter.string(from: date)).log")
        guard let data = line.data(using: .utf8) else { return }
        let fm = FileManager.default
        if !fm.fileExists(atPath: file.path) {
            fm.createFile(atPath: file.path, contents: data)
            return
        }
        if let attrs = try? fm.attributesOfItem(atPath: file.path),
           let size = attrs[.size] as? UInt64,
           size + UInt64(data.count) > maxFileBytes {
            // 超过单文件 512 KB 上限时保留后半段，保证始终留住最新现场且磁盘有界
            if let existing = try? Data(contentsOf: file) {
                let keepBytes = Int(maxFileBytes / 2)
                var trimmed = Data(existing.suffix(keepBytes))
                if let nl = trimmed.firstIndex(of: 0x0A) {
                    trimmed = trimmed.subdata(in: (nl + 1)..<trimmed.count)
                }
                trimmed.append(data)
                try? trimmed.write(to: file, options: .atomic)
                return
            }
        }
        if let fh = try? FileHandle(forWritingTo: file) {
            defer { try? fh.close() }
            _ = try? fh.seekToEnd()
            try? fh.write(contentsOf: data)
        }
    }

    private static func pruneOldLogsLocked() {
        guard let dir = logsDirectory(),
              let files = try? FileManager.default.contentsOfDirectory(
                  at: dir,
                  includingPropertiesForKeys: [.contentModificationDateKey],
                  options: .skipsHiddenFiles
              ) else {
            return
        }
        let cutoff = Date().addingTimeInterval(-Double(retentionDays) * 86_400.0)
        for url in files where url.pathExtension == "log" {
            if let mtime = (try? url.resourceValues(forKeys: [.contentModificationDateKey]))?.contentModificationDate,
               mtime < cutoff {
                try? FileManager.default.removeItem(at: url)
            }
        }
    }

    private static func appVersionString() -> String {
        let info = Bundle.main.infoDictionary
        let short = info?["CFBundleShortVersionString"] as? String ?? "?"
        let build = info?["CFBundleVersion"] as? String ?? "?"
        return "\(short)(\(build))"
    }

    private static func hardwareModel() -> String {
        var sysinfo = utsname()
        uname(&sysinfo)
        return withUnsafePointer(to: &sysinfo.machine) { ptr in
            ptr.withMemoryRebound(to: CChar.self, capacity: Int(_SYS_NAMELEN)) {
                String(cString: $0)
            }
        }
    }
}
