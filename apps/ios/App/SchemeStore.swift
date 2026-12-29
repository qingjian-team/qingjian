import Compression
import Foundation

/// 宿主 App 的自定义双拼与形码方案管理桥接（走 `qj_host_schemes_json`）。
enum SchemeStore {
    struct Item: Decodable, Identifiable, Equatable {
        let id: String
        let label: String
        let author: String
        let version: String
        let description: String
        let license: String
        let builtin: Bool
        let removable: Bool
    }

    struct Page: Decodable {
        let shuangpin: [Item]
        let code: [Item]
        let message: String
        let imported_id: String?
        let imported_kind: String?
    }

    static var fallbackPage: Page {
        let sp = SharedStore.shuangpinSchemes.map {
            Item(id: $0.key, label: $0.name, author: "", version: "", description: "", license: "", builtin: true, removable: false)
        }
        let code = [
            Item(id: "wubi86", label: "五笔（86）", author: "", version: "", description: "", license: "", builtin: true, removable: false),
        ]
        return Page(shuangpin: sp, code: code, message: "", imported_id: nil, imported_kind: nil)
    }

    static func query(request: [String: Any] = [:]) -> Page {
        guard let dataDir = SharedStore.bundledDataDirectory()?.path,
              let userDir = SharedStore.userDataDirectory()?.path,
              let reqData = try? JSONSerialization.data(withJSONObject: request),
              let reqJSON = String(data: reqData, encoding: .utf8)
        else { return fallbackPage }

        let ptr: UnsafeMutablePointer<CChar>? = dataDir.withCString { dPtr in
            userDir.withCString { uPtr in
                reqJSON.withCString { rPtr in
                    qj_host_schemes_json(dPtr, uPtr, rPtr)
                }
            }
        }
        guard let ptr else { return fallbackPage }
        defer { qj_host_string_free(ptr) }
        let raw = String(cString: ptr)
        if let data = raw.data(using: .utf8),
           let decoded = try? JSONDecoder().decode(Page.self, from: data) {
            return decoded
        }
        return fallbackPage
    }

    static func remove(id: String) -> Page {
        query(request: ["remove": id])
    }

    /// 导入用户选中的文件（单个 `.toml` / `.zip` / 文件夹，或多选 `scheme.toml` + 码表）。
    static func importURLs(_ urls: [URL]) -> Page? {
        guard !urls.isEmpty else { return nil }
        let fm = FileManager.default
        let staging = fm.temporaryDirectory.appendingPathComponent("qj-scheme-\(UUID().uuidString)", isDirectory: true)
        do {
            try fm.createDirectory(at: staging, withIntermediateDirectories: true)
        } catch {
            return nil
        }
        defer { try? fm.removeItem(at: staging) }

        if urls.count == 1, let only = urls.first {
            let secured = only.startAccessingSecurityScopedResource()
            defer { if secured { only.stopAccessingSecurityScopedResource() } }

            var isDir: ObjCBool = false
            fm.fileExists(atPath: only.path, isDirectory: &isDir)
            if isDir.boolValue {
                let dst = staging.appendingPathComponent(only.lastPathComponent, isDirectory: true)
                guard (try? fm.copyItem(at: only, to: dst)) != nil else { return nil }
                return query(request: ["import": dst.path])
            }
            if only.pathExtension.lowercased() == "zip" {
                let unpacked = staging.appendingPathComponent("unpacked", isDirectory: true)
                do {
                    try fm.createDirectory(at: unpacked, withIntermediateDirectories: true)
                    let data = try Data(contentsOf: only)
                    try ZipExtractor.extract(data: data, to: unpacked)
                } catch {
                    return nil
                }
                let hint = only.deletingPathExtension().lastPathComponent
                return query(request: ["import": unpacked.path, "id_hint": hint])
            }
            let dst = staging.appendingPathComponent(only.lastPathComponent)
            guard (try? fm.copyItem(at: only, to: dst)) != nil else { return nil }
            return query(request: ["import": dst.path])
        }

        // 多选文件（例如同时选 scheme.toml 与码表文件）：放到同一个临时目录后导入
        let bundleDir = staging.appendingPathComponent("bundle", isDirectory: true)
        guard (try? fm.createDirectory(at: bundleDir, withIntermediateDirectories: true)) != nil else {
            return nil
        }
        for url in urls {
            let secured = url.startAccessingSecurityScopedResource()
            defer { if secured { url.stopAccessingSecurityScopedResource() } }
            let dst = bundleDir.appendingPathComponent(url.lastPathComponent)
            try? fm.copyItem(at: url, to: dst)
        }
        return query(request: ["import": bundleDir.path])
    }
}

/// 基于 Apple 系统 `Compression` 框架的轻量 PKZIP 解压器（支持 Stored 与 Deflate，带 zip-slip 与体积上限保护）。
private enum ZipExtractor {
    enum Error: Swift.Error {
        case invalidArchive
        case unsupportedMethod
        case limitExceeded
        case decompressFailed
    }

    private static let maxFiles = 200
    private static let maxTotalBytes = 64 * 1024 * 1024

    static func extract(data: Data, to destDir: URL) throws {
        let bytes = [UInt8](data)
        guard let eocdOffset = findEOCD(bytes) else {
            throw Error.invalidArchive
        }
        let cdCount = Int(readU16(bytes, eocdOffset + 10))
        let cdSize = Int(readU32(bytes, eocdOffset + 12))
        let cdOffset = Int(readU32(bytes, eocdOffset + 16))
        guard cdOffset >= 0, cdOffset + cdSize <= bytes.count else {
            throw Error.invalidArchive
        }

        let fm = FileManager.default
        let rootPath = destDir.standardizedFileURL.path + "/"
        var cursor = cdOffset
        var extractedFiles = 0
        var totalBytes = 0

        for _ in 0..<cdCount {
            guard cursor + 46 <= cdOffset + cdSize,
                  readU32(bytes, cursor) == 0x0201_4b50 else {
                throw Error.invalidArchive
            }
            let method = readU16(bytes, cursor + 10)
            let compSize = Int(readU32(bytes, cursor + 20))
            let uncompSize = Int(readU32(bytes, cursor + 24))
            let nameLen = Int(readU16(bytes, cursor + 28))
            let extraLen = Int(readU16(bytes, cursor + 30))
            let commentLen = Int(readU16(bytes, cursor + 32))
            let localOffset = Int(readU32(bytes, cursor + 42))

            let nameStart = cursor + 46
            guard nameStart + nameLen <= bytes.count else {
                throw Error.invalidArchive
            }
            let name = String(bytes: bytes[nameStart..<(nameStart + nameLen)], encoding: .utf8) ?? ""
            cursor = nameStart + nameLen + extraLen + commentLen

            if name.isEmpty || name.hasSuffix("/") {
                continue
            }
            extractedFiles += 1
            if extractedFiles > maxFiles {
                throw Error.limitExceeded
            }
            totalBytes += uncompSize
            if totalBytes > maxTotalBytes {
                throw Error.limitExceeded
            }

            let target = destDir.appendingPathComponent(name).standardizedFileURL
            guard target.path.hasPrefix(rootPath) else {
                continue
            }

            guard localOffset + 30 <= bytes.count,
                  readU32(bytes, localOffset) == 0x0403_4b50 else {
                throw Error.invalidArchive
            }
            let localNameLen = Int(readU16(bytes, localOffset + 26))
            let localExtraLen = Int(readU16(bytes, localOffset + 28))
            let payloadStart = localOffset + 30 + localNameLen + localExtraLen
            guard payloadStart + compSize <= bytes.count else {
                throw Error.invalidArchive
            }

            let outData: Data
            switch method {
            case 0:
                outData = Data(bytes[payloadStart..<(payloadStart + compSize)])
            case 8:
                if uncompSize == 0 {
                    outData = Data()
                } else {
                    var dst = [UInt8](repeating: 0, count: uncompSize)
                    let decoded = bytes.withUnsafeBufferPointer { srcBuf -> Int in
                        guard let base = srcBuf.baseAddress else { return 0 }
                        return compression_decode_buffer(
                            &dst,
                            uncompSize,
                            base.advanced(by: payloadStart),
                            compSize,
                            nil,
                            COMPRESSION_ZLIB
                        )
                    }
                    guard decoded == uncompSize else {
                        throw Error.decompressFailed
                    }
                    outData = Data(dst)
                }
            default:
                throw Error.unsupportedMethod
            }

            try fm.createDirectory(at: target.deletingLastPathComponent(), withIntermediateDirectories: true)
            try outData.write(to: target)
        }
    }

    private static func findEOCD(_ bytes: [UInt8]) -> Int? {
        guard bytes.count >= 22 else { return nil }
        let minOffset = max(0, bytes.count - 65557)
        var i = bytes.count - 22
        while i >= minOffset {
            if readU32(bytes, i) == 0x0605_4b50 {
                return i
            }
            if i == minOffset { break }
            i -= 1
        }
        return nil
    }

    private static func readU16(_ bytes: [UInt8], _ offset: Int) -> UInt16 {
        UInt16(bytes[offset]) | (UInt16(bytes[offset + 1]) << 8)
    }

    private static func readU32(_ bytes: [UInt8], _ offset: Int) -> UInt32 {
        UInt32(bytes[offset])
            | (UInt32(bytes[offset + 1]) << 8)
            | (UInt32(bytes[offset + 2]) << 16)
            | (UInt32(bytes[offset + 3]) << 24)
    }
}
