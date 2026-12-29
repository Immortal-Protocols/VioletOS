import Foundation
import CryptoKit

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
        case connection = "Pairing or connection", build = "Building an app", update = "Updating Violet Agent"

        var handset: Bool { self == .phone || self == .app }

        var operation: String? {
            switch self {
            case .connection: "V1-C01"
            case .build: "V1-C02"
            case .update: "V1-C03"
            case .preview: "V1-C04"
            default: nil
            }
        }
    }
    enum Code: String, CaseIterable {
        case access = "V1-A11", instruction = "V1-A04", abort = "V1-A06", fault = "V1-A00"
        case memory = "V1-M01", recovered = "V1-R01", python = "V1-P01"
        case service = "V1-S01", stall = "V1-S02", panic = "V1-S03", deadline = "V1-B01"

        var location: String? {
            switch self {
            case .python: "Script line"
            case .access, .instruction, .abort, .fault: "Linked PC"
            case .service, .panic: "Service PC"
            default: nil
            }
        }

        var advice: String {
            switch self {
            case .python: "The Python app stopped. Its author can check the script line in Technical details."
            case .service: "A system service stopped. Try the action once more after saving your work."
            case .stall: "A service stopped responding. Note the last screen. Save your work before restarting."
            case .panic: "A service reported a panic. Check for an update and note what happened just before it."
            case .deadline: "The trial system missed its startup deadline. Check which version is running before retrying."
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

    // Bounded, in-memory grouping of files a person explicitly opens in this window.
    // Reopening one file must never inflate the count. Neither key goes into the report.
    struct Inspections {
        private struct Key: Equatable {
            let image: UUID
            let arch: String
            let type: String
            let first: UInt64
        }
        private var recent: [(SHA256.Digest, Key)] = []

        mutating func inspect(_ data: Data) -> (Crash, Int)? {
            guard let crash = Crash(data) else { return nil }
            guard let offset = crash.offsets.first else { return (crash, 1) }
            let key = Key(image: crash.uuid, arch: crash.arch, type: crash.exception, first: offset)
            let id = SHA256.hash(data: data)
            if !recent.contains(where: { $0.0 == id }) {
                if recent.count == 16 { recent.removeFirst() }
                recent.append((id, key))
            }
            return (crash, recent.filter { $0.1 == key }.count)
        }
    }

    struct PhoneDetails {
        var architecture = "aarch64"
        var commit = ""
        var sha = ""
        var value = ""

        var hasInput: Bool { !commit.isEmpty || !sha.isEmpty || !value.isEmpty }

        private func hex(_ text: String, size: Int) -> String? {
            let joined = text.filter { !$0.isWhitespace }
            guard joined.utf8.count == size, joined.allSatisfy({ $0.isASCII && $0.isHexDigit }) else { return nil }
            return joined.lowercased()
        }

        func lines(for code: Code?) -> [String]? {
            guard hasInput, ["aarch32", "aarch64"].contains(architecture) else { return nil }
            var lines = ["Architecture: \(architecture)"]
            if !commit.isEmpty {
                guard let revision = hex(commit, size: 40) else { return nil }
                lines.append("OS commit: \(revision)")
            }
            if !sha.isEmpty || !value.isEmpty {
                guard let code, let label = code.location, let digest = hex(sha, size: 64) else { return nil }
                let site: String
                if code == .python {
                    guard let line = UInt32(value), (1...1_000_000).contains(line) else { return nil }
                    site = String(line)
                } else {
                    guard value.hasPrefix("0x"), (3...18).contains(value.utf8.count),
                          let pc = UInt64(value.dropFirst(2), radix: 16), pc > 0,
                          architecture != "aarch32" || pc <= UInt32.max,
                          label != "Service PC" || (0x100000..<0x1c0000).contains(pc) else { return nil }
                    site = "0x" + String(pc, radix: 16)
                }
                lines += ["SHA-256: \(digest)", "\(label): \(site)"]
            }
            return lines
        }
    }

    var area: Area = .mac {
        didSet {
            guard oldValue != area else { return }
            includeFrames = false
            includePhone = false
            code = nil
            phone = PhoneDetails()
            crash = nil
            previewRestartRequested = false
        }
    }
    var code: Code? {
        didSet {
            if oldValue != code {
                phone.sha = ""
                phone.value = ""
                includePhone = false
            }
        }
    }
    var phone = PhoneDetails()
    var includePhone = false
    var crash: Crash?
    static let noteLimit = 4000
    var notes = ""
    var includeBuild = true {
        didSet { if !includeBuild { includeFrames = false } }
    }
    var includeFrames = false
    var destination: Destination = .local {
        didSet { if destination != .email { includeFrames = false; includePhone = false } }
    }
    var previewRestartRequested = false

    var advice: String {
        switch area {
        case .phone, .app: code?.advice ?? "Check Settings → System → Report a problem for a code. On classic phones look under About. If the phone froze, describe the last thing you saw."
        case .connection: "Check that both devices are online. Open pairing again and use a fresh code. Never share a pairing code or key."
        case .build: "Check the local build tools, then retry from the build card. Keep project files and compiler output private."
        case .update: "Check the connection and available disk space, then retry in Updates. Leave security settings unchanged."
        case .preview: "Save your work before restarting Preview. A restart closes running apps and keeps installed apps."
        case .mac: crash == nil ? "If Violet quit unexpectedly, select its .ips file from DiagnosticReports to inspect it locally." :
            "Check for updates and try the last action once. Only the crashed build and its own matching frames are available for review."
        }
    }

    // A convenience for the user's own description, never a guarantee that free text is safe.
    var cleanedNotes: String {
        var text = String(notes.prefix(Self.noteLimit))
        for pattern in [
            #"(?is)-----BEGIN [^-\n]*PRIVATE KEY-----.*?(?:-----END [^-\n]*PRIVATE KEY-----|\z)"#,
            #"(?im)^.*(?:authorization|bearer\s+|password|passphrase|secret|(?:api|private)[-_ ]?key|token|pairing code|cookie|BEGIN [A-Z ]*KEY).*$"#,
            #"(?i)\b(?:https?|file|ssh)://\S+|(?<!\S)\S+@\S+|(?:/Users/|/home/)\S+"#,
            #"(?i)\b(?:[0-9a-f]{32,}|0x[0-9a-f]{5,}|gh[pousr]_[a-z0-9_]+|github_pat_[a-z0-9_]+|sk-[a-z0-9_-]{10,})\b"#
        ] {
            text = text.replacingOccurrences(of: pattern, with: "[removed]", options: .regularExpression)
        }
        return text
    }

    func body(currentBuild: String?) -> String {
        var lines = ["Violet report v1", "Area: \(area.rawValue)"]
        if let operation = area.operation { lines.append("Operation: \(operation)") }
        if area.handset {
            if let code { lines.append("Runtime: \(code.rawValue)") }
            if destination == .email, includePhone, let fields = phone.lines(for: code) { lines += fields }
        }
        if area == .preview && previewRestartRequested { lines.append("Tried: requested Preview restart") }
        if area == .mac, let crash {
            lines.append("Failure: \(crash.exception)")
            if includeBuild {
                if let version = crash.build { lines.append("Crashed build: \(version)") }
                if destination != .github { lines.append("Image: \(crash.uuid.uuidString) \(crash.arch)") }
                if destination == .email && includeFrames && !crash.offsets.isEmpty {
                    lines.append("Offsets: " + crash.offsets.map { "0x" + String($0, radix: 16) }.joined(separator: " "))
                }
            }
        } else if includeBuild, !area.handset, let currentBuild,
                  currentBuild.range(of: #"^[0-9]{1,12}\z"#, options: .regularExpression) != nil {
            lines.append("Violet Agent build: \(currentBuild)")
        }
        if !notes.isEmpty {
            lines += ["", "Description"]
            lines += cleanedNotes.components(separatedBy: .newlines).map { "  " + $0 }
        }
        return lines.joined(separator: "\n")
    }
}
