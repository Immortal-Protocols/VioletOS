import Foundation
import CryptoKit
import Vision

/// A model chooses a package for this turn. The host verifies device, source and artifact separately.
enum VoiceAppEdit {
    enum DiagnosticStage: String { case turn, foreground, worker, manifest, inventory, project, source, export }
    enum DiagnosticReason: String {
        case started, ready, stale, unavailable, ambiguous, missing, changed, unregistered, rejected, failed
        case notVoice, unpaired, preview, phoneChanged, offline, notSynced, cancelled, noWorkspace, builtIn
        case checkpointMismatch, pendingChanges, canonicalChanges, noCheckpoint, unmanagedCopy, removedEntry, missingEntry
        case gitUnavailable, sourceMissing, projectBusy, metadataInvalid
    }

    /// Fixed vocabulary only: no transcripts, package names, paths, keys or screenshots.
    static func diagnostic(_ stage: DiagnosticStage, _ reason: DiagnosticReason, turn: Int? = nil) -> String {
        "voice-check turn=\(turn.map(String.init) ?? "-") stage=\(stage.rawValue) reason=\(reason.rawValue)"
    }

    static func diagnosticReason(_ error: Error) -> DiagnosticReason {
        switch error {
        case BuildCardHistory.Failure.staleBuild: return .stale
        case BuildCardHistory.Failure.changedSource: return .changed
        case BuildCardHistory.Failure.missingGit: return .gitUnavailable
        case BuildCardHistory.Failure.missingSource: return .sourceMissing
        case BuildCardHistory.Failure.projectBusy: return .projectBusy
        case BuildCardHistory.Failure.unsafePath, BuildCardHistory.Failure.languageMismatch: return .rejected
        case BuildCardHistory.SourceFailure.unknownProject: return .unregistered
        case BuildCardHistory.SourceFailure.noCheckpoint: return .noCheckpoint
        case BuildCardHistory.SourceFailure.unmanagedCopy: return .unmanagedCopy
        case BuildCardHistory.SourceFailure.removedEntry: return .removedEntry
        case BuildCardHistory.SourceFailure.missingEntry: return .missingEntry
        case is DecodingError: return .metadataInvalid
        default: return .failed
        }
    }

    static let clarify = "I couldn’t verify the open app and its source. Which project or source should I use?"

    enum Foreground: Equatable {
        case home
        case app(package: String, title: String)

        var package: String? {
            if case let .app(package, _) = self { return package }
            return nil
        }
    }

    /// The compositor answers "ok" only while unlocked, focused, awake and uncovered.
    /// Home has an inventory but no implicit edit target. Never promote an error to Home.
    static func foreground(_ result: [String: Any], apps: [(String, String)]) -> Foreground? {
        guard result["status"] as? String == "ok", let name = result["packageName"] as? String else { return nil }
        if name == "home" || name == "apps" { return .home }
        guard let info = screen(result, apps: apps) else { return nil }
        return .app(package: info.package, title: info.title)
    }

    static func screen(_ result: [String: Any], apps: [(String, String)]) -> (package: String, title: String)? {
        guard result["status"] as? String == "ok", let package = result["packageName"] as? String,
              !["home", "agent", "apps"].contains(package),
              package.range(of: "^[a-z0-9_-]{1,12}$", options: .regularExpression) != nil else { return nil }
        let matches = apps.filter { $0.0 == package }
        guard matches.count == 1, let title = matches.first?.1, !title.isEmpty else { return nil }
        return (package, title)
    }

    // OS22 labels granted captures "display", not the app's package. Check
    // the compositor on both sides. Never use a legacy per-app screenshot.
    static func display(_ result: [String: Any], before: String, after: String?) -> Data? {
        guard before == after, result["status"] as? String == "ok", result["scope"] as? String == "phone_display",
              result["packageName"] as? String == "display", let encoded = result["imageBase64"] as? String,
              !encoded.isEmpty, encoded.count < 4_000_000 else { return nil }
        return Data(base64Encoded: encoded)
    }

    static func visibleText(_ png: Data) -> String? {
        let request = VNRecognizeTextRequest()
        request.recognitionLevel = .fast
        request.usesLanguageCorrection = false
        do { try VNImageRequestHandler(data: png, options: [:]).perform([request]) }
        catch { return nil }
        let text = (request.results ?? []).compactMap { $0.topCandidates(1).first?.string }.joined(separator: "\n")
        return text.isEmpty ? nil : String(text.prefix(2048))
    }

    /// The model chooses the target, including a different installed app.
    /// A title, prefix or model-created package cannot authorize an edit.
    static func selected(_ id: String, installed: [String]) -> Bool {
        !id.isEmpty && installed.filter { $0 == id }.count == 1
    }

    static func permits(_ id: String, front: String?, listed: Set<String>) -> Bool {
        id == front || listed.contains(id)
    }

    /// Only live builder installs carry an ID. Store and mission transfers
    /// keep their own existing delivery checks.
    static func canTransfer(_ id: UUID?, active: UUID?, cancelled: Bool?) -> Bool {
        guard let id else { return true }
        return id == active && cancelled == false
    }

    struct Request {
        let turn: Int
        let peer: String
        let words: String

        func matches(turn: Int, peer: String?, selected: String?) -> Bool {
            !self.peer.isEmpty && self.turn == turn && self.peer == peer && peer == selected
        }
    }

    /// The same turn can start from retained history or an unregistered private import.
    /// A pending import keeps its reserved identity when its first build registers it.
    struct Source {
        let project: UUID
        let package: String
        let folder: URL
        let language: String
        let title: String
        let checkpoint: String?
        let phoneOnly: Bool

        init(_ source: BuildCardHistory.NativeSource) {
            project = source.project.id
            package = source.project.packageName
            folder = source.workspace
            language = source.project.language.rawValue
            title = source.project.title
            checkpoint = source.checkpoint
            phoneOnly = source.primaryPath.hasSuffix("/tools/vulkan/dead-west/app.c")
        }

        init(_ source: BuildCardHistory.PendingModSource) {
            project = source.id
            package = source.package
            folder = source.workspace
            language = "undetermined"
            title = source.title
            checkpoint = nil
            phoneOnly = false
        }
    }

    struct Target {
        let peer: String
        let project: UUID
        let package: String
        let folder: URL
        let language: String
        let title: String
        let original: String
        let originalDigest: String?
        let base: String
        var phoneOnly = false

        // A follow-up may start with the Store original still foreground. Pin the
        // installed fork before the build advances the project's current checkpoint.
        struct InstalledFork {
            let checkpoint: String
            let digest: String
        }
        var installedFork: InstalledFork? = nil

        mutating func bindInstalledFork(digests: [String], sourceCheckpoint: String?, history: BuildCardHistory) throws {
            guard package != original, installedFork == nil, digests.count == 1, let digest = digests.first,
                  let originalDigest,
                  let installed = try history.installedVoiceProject(package: package, phone: peer,
                      digest: digest, confirmedPromotion: false),
                  installed.id == project, installed.creation == .fork,
                  let checkpoint = installed.installedRevisions[peer], installed.currentCheckpoint == sourceCheckpoint,
                  try history.registeredModCandidates(original: original, sourceDigest: originalDigest).map(\.id) == [project]
            else { throw BuildCardHistory.Failure.staleBuild }
            installedFork = InstalledFork(checkpoint: checkpoint, digest: digest)
        }

        func verifyDestination(base: String, originalDigests: [String], destinationDigests: [String],
                               outputCheckpoint: String, history: BuildCardHistory) throws {
            guard self.base == base, originalDigests == (originalDigest.map { [$0] } ?? []) else {
                throw BuildCardHistory.Failure.staleBuild
            }
            if package == original { return }
            guard let installedFork else {
                guard destinationDigests.isEmpty else { throw BuildCardHistory.Failure.staleBuild }
                return
            }
            guard destinationDigests == [installedFork.digest], let originalDigest else {
                throw BuildCardHistory.Failure.staleBuild
            }
            let forks = try history.registeredModCandidates(original: original, sourceDigest: originalDigest)
            guard forks.count == 1, let fork = forks.first, fork.id == project, fork.packageName == package,
                  fork.installedRevisions[peer] == installedFork.checkpoint, fork.currentCheckpoint == outputCheckpoint
            else { throw BuildCardHistory.Failure.staleBuild }
        }

        func accepts(peer: String?, selected: String?, name: String?) -> Bool {
            self.peer == peer && peer == selected && package == name
        }

        /// The physical installer accepts only files under this handset's target/.
        /// Stage the registered output ourselves, independent of any model-supplied path.
        func stage(_ output: PreviewToolBuild, in workspace: URL) throws -> URL {
            let data = try Data(contentsOf: output.artifact)
            guard matches(output, data: data) else { throw BuildCardHistory.Failure.staleBuild }
            let directory = workspace.resolvingSymlinksInPath().appendingPathComponent("target")
            try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
            guard directory.resolvingSymlinksInPath().path == directory.path else { throw BuildCardHistory.Failure.unsafePath }
            let url = directory.appendingPathComponent(UUID().uuidString)
            try data.write(to: url, options: .withoutOverwriting)
            return url
        }

        func sourceDirectory(_ output: PreviewToolBuild?, data: Data) throws -> URL {
            guard matches(output, data: data) else { throw BuildCardHistory.Failure.staleBuild }
            if let language = AppLanguagePolicy.Language(rawValue: language) {
                return folder.appendingPathComponent(BuildCardSource(language: language, package: package).directory)
            }
            guard let prepared = BuildCardSource.resolved(package: package, in: folder) else {
                throw BuildCardHistory.Failure.staleBuild
            }
            return folder.appendingPathComponent(prepared.directory)
        }

        func matches(_ output: PreviewToolBuild?, data: Data) -> Bool {
            guard let output, output.projectID == project,
                  output.workspace.standardizedFileURL.path == folder.standardizedFileURL.path else { return false }
            return output.matches(package: package, bytes: data)
        }
    }
}

extension VoiceAppEdit {
    static func hash(_ data: Data) -> String {
        SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
    }

    /// Read only tracked regular files from the phone's exact OS commit.
    /// No fetch, checkout, repository script, or links into the original app.
    static func builtinSource(package: String, base: String, repo: URL, destination: URL,
                              git: URL = BuildCardHistory.bundledGit()) throws -> URL {
        guard base.range(of: "^[0-9a-f]{40}$", options: .regularExpression) != nil,
              package.range(of: "^[a-z0-9_-]{1,12}$", options: .regularExpression) != nil else {
            throw BuildCardHistory.Failure.missingSource
        }
        func read(_ args: [String]) throws -> Data {
            let process = Process(), pipe = Pipe()
            process.executableURL = git
            process.currentDirectoryURL = repo
            process.environment = ["GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": "/dev/null",
                                   "GIT_ALLOW_PROTOCOL": "", "GIT_TERMINAL_PROMPT": "0", "PATH": "/usr/bin:/bin"]
            process.arguments = ["--no-replace-objects", "--no-pager"] + args
            process.standardOutput = pipe
            process.standardError = FileHandle.nullDevice
            try process.run()
            let bytes = pipe.fileHandleForReading.readDataToEndOfFile()
            process.waitUntilExit()
            guard process.terminationStatus == 0 else { throw BuildCardHistory.Failure.missingSource }
            return bytes
        }
        let tree = try read(["ls-tree", "-rlz", base + ":apps/open/" + package])
        let entries = tree.split(separator: 0)
        guard !entries.isEmpty, entries.count <= 512 else { throw BuildCardHistory.Failure.missingSource }
        let fm = FileManager.default
        try fm.createDirectory(at: destination, withIntermediateDirectories: false)
        var budget = 32 << 20
        for entry in entries {
            let parts = String(decoding: entry, as: UTF8.self).split(separator: "\t", maxSplits: 1)
            let info = parts[0].split(separator: " ")
            guard parts.count == 2, info.count == 4, ["100644", "100755"].contains(info[0]), info[1] == "blob",
                  let size = Int(info[3]), size >= 0, size <= budget,
                  !parts[1].hasPrefix("/"), !parts[1].split(separator: "/").contains("..")
            else { throw BuildCardHistory.Failure.unsafePath }
            budget -= size
            let url = destination.appendingPathComponent(String(parts[1]))
            try fm.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
            try read(["cat-file", "blob", String(info[2])]).write(to: url, options: .withoutOverwriting)
        }
        return destination
    }
}
