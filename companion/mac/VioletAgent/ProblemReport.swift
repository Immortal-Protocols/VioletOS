import Foundation

/// The only machine-generated fields the report preview can show. Never retain the IPS
/// document, its filename, log output, descriptions, device metadata or arbitrary JSON.
struct ProblemReport {
    static let email = "bugs@tellviolet.com"
    static let issues = "https://github.com/Immortal-Protocols/VioletOS/issues/new?template=bug.md"
    static let fileLimit = 4 * 1024 * 1024

    enum Destination: String, CaseIterable {
        case local = "Keep local", github = "Public GitHub issue", email = "Private email"

        var guidance: String {
            switch self {
            case .local: "Inspect here without sharing. Other apps and devices may read anything you copy."
            case .github: "Anyone can read a submitted issue. Remove personal information, credentials and security vulnerabilities."
            case .email: "To \(ProblemReport.email). Email can identify you. Remove passwords, personal information and logs."
            }
        }

        var url: URL? {
            switch self {
            case .local: nil
            case .github: URL(string: ProblemReport.issues)
            case .email: URL(string: "mailto:" + ProblemReport.email)
            }
        }
    }

    enum Area: String, CaseIterable {
        case phone = "Violet phone", app = "Phone app", preview = "Preview", mac = "Violet Agent for Mac"
    }
    enum Code: String, CaseIterable {
        case access = "V1-A11", instruction = "V1-A04", abort = "V1-A06", fault = "V1-A00"
        case memory = "V1-M01", recovered = "V1-R01"

        var advice: String {
            switch self {
            case .memory: "An app ran out of memory. Close unused apps, then reopen it."
            case .recovered: "The app runtime restarted. Try reopening the interrupted app from Home."
            case .access: "An app had a memory access fault. Reopen it once and note which action triggers it."
            case .instruction: "An app hit an illegal instruction. Check that your build targets this phone."
            case .abort: "An app aborted. If you built it, try the last working build in Preview."
            case .fault: "An app ended unexpectedly. Try it once more and note the last step."
            }
        }
    }

    struct Crash {
        let uuid: UUID
        let arch: String
        let offsets: [UInt64]
        let exception: String
        let build: String?

        // Modern Apple crash reports have a one-line header and a JSON body.
        init?(_ data: Data) {
            guard data.count <= ProblemReport.fileLimit, let newline = data.firstIndex(of: 10),
                  let header = try? JSONSerialization.jsonObject(with: data[..<newline]) as? [String: Any],
                  let bundle = header["bundleID"] as? String,
                  ["com.immortal.violet.agent", "com.immortal.violet.agent.dev",
                   "com.immortal.violet.agent.preview"].contains(bundle),
                  let slice = header["slice_uuid"] as? String, let uuid = UUID(uuidString: slice),
                  let report = try? JSONDecoder().decode(IPS.self, from: data.dropFirst(newline + 1 - data.startIndex)),
                  report.bundleInfo.CFBundleIdentifier == bundle,
                  let index = report.usedImages.firstIndex(where: { $0.uuid == uuid }),
                  let arch = report.usedImages[index].arch, ["arm64", "arm64e", "x86_64"].contains(arch),
                  let size = report.usedImages[index].size,
                  report.threads.indices.contains(report.faultingThread) else { return nil }
            self.uuid = uuid
            self.arch = arch
            let version = report.bundleInfo.CFBundleVersion ?? ""
            build = version.range(of: #"^[0-9]{1,12}(\.[0-9]{1,8}){0,2}\z"#, options: .regularExpression) == nil ? nil : version
            let type = report.exception?.type ?? ""
            exception = ["EXC_BAD_ACCESS", "EXC_BREAKPOINT", "EXC_CRASH", "EXC_BAD_INSTRUCTION",
                         "EXC_RESOURCE", "EXC_ARITHMETIC"].contains(type) ? type : "Other crash"
            offsets = Array((report.threads[report.faultingThread].frames ?? []).compactMap { frame -> UInt64? in
                guard frame.imageIndex == index, let offset = frame.imageOffset, offset < size else { return nil }
                return offset
            }.prefix(8))
        }

        private struct IPS: Decodable {
            struct BundleInfo: Decodable { let CFBundleIdentifier: String; let CFBundleVersion: String? }
            struct Image: Decodable { let uuid: UUID?; let arch: String?; let size: UInt64? }
            struct Frame: Decodable { let imageIndex: Int?; let imageOffset: UInt64? }
            struct ThreadInfo: Decodable { let frames: [Frame]? }
            struct Exception: Decodable { let type: String? }
            let bundleInfo: BundleInfo
            let faultingThread: Int
            let threads: [ThreadInfo]
            let usedImages: [Image]
            let exception: Exception?
        }
    }

    var area: Area = .mac
    var code: Code?
    var crash: Crash?
    var notes = ""
    var includeBuild = true
    var includeFrames = false
    var destination: Destination = .local {
        didSet { if destination != .email { includeFrames = false } }
    }
    var previewRestartRequested = false

    var advice: String {
        switch area {
        case .phone, .app: code?.advice ?? "Check Settings → About → Report a problem for a runtime code. If the phone froze, describe the last thing you saw."
        case .preview: "Save your work before restarting Preview. A restart closes running apps and keeps installed apps."
        case .mac: crash == nil ? "If Violet quit unexpectedly, select its .ips file from DiagnosticReports to inspect it locally." :
            "Check for updates and try the last action once. Only the crashed build and its own matching frames are available for review."
        }
    }

    func body(currentBuild: String?) -> String {
        var lines = ["Violet report v1", "Area: \(area.rawValue)"]
        if let code, area == .phone || area == .app { lines.append("Runtime: \(code.rawValue)") }
        if area == .preview && previewRestartRequested { lines.append("Tried: requested Preview restart") }
        if area == .mac, let crash {
            lines.append("Failure: \(crash.exception)")
            if includeBuild {
                if let version = crash.build { lines.append("Crashed build: \(version)") }
                lines.append("Image: \(crash.uuid.uuidString) \(crash.arch)")
                if destination == .email && includeFrames && !crash.offsets.isEmpty {
                    lines.append("Offsets: " + crash.offsets.map { "0x" + String($0, radix: 16) }.joined(separator: " "))
                }
            }
        } else if includeBuild, area == .mac || area == .preview, let currentBuild,
                  currentBuild.range(of: #"^[0-9]{1,12}\z"#, options: .regularExpression) != nil {
            lines.append("Violet Agent build: \(currentBuild)")
        }
        if !notes.isEmpty { lines += ["", notes] }
        return lines.joined(separator: "\n")
    }
}
