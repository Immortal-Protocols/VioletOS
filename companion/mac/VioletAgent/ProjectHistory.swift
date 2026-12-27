// Local source checkpoints. This repository is private app data, never the editable
// project directory. Built checkpoints and source-only restorations have separate write paths.
import Foundation

final class ProjectHistory {
    struct Metadata: Codable, Equatable {
        var artifactSHA256: String
        var toolchain: String
        var dependencies: [String: String]
        var createdAt: Date
        // A source-only revision has no artifact or compiler invocation.
        // Optional so existing build metadata still decodes.
        var restoredFrom: String?

        init(artifactSHA256: String, toolchain: String, dependencies: [String: String] = [:], createdAt: Date = Date()) {
            self.artifactSHA256 = artifactSHA256
            self.toolchain = toolchain
            self.dependencies = dependencies
            self.createdAt = createdAt
        }
    }

    struct Revision: Equatable {
        let commit: String
        let metadata: Metadata
    }

    enum Failure: Error, LocalizedError {
        case unsafePath, invalidSource(String), invalidMetadata, missingRevision, destinationExists, gitUnavailable, gitFailed
        var errorDescription: String? {
            switch self {
            case .unsafePath: return "Project history must stay in its private app directory without links."
            case .invalidSource(let path): return "This file is not eligible for source history: \(path)"
            case .invalidMetadata: return "A successful build needs its artifact hash and toolchain record."
            case .missingRevision: return "That source checkpoint is not in this project's history."
            case .destinationExists: return "Restore needs a fresh folder; existing edits are preserved."
            case .gitUnavailable: return "The bundled source history tool is unavailable."
            case .gitFailed: return "The local source checkpoint could not be completed."
            }
        }
    }

    private let root: URL
    private let git: URL
    // Serialize our own writers. update-ref's expected old value also prevents a
    // second process from replacing a revision it did not observe.
    private static let lock = NSLock()
    private let fm = FileManager.default
    private static let ref = "refs/heads/history"
    private static let configuration = Data("[core]\n\trepositoryformatversion = 0\n\tfilemode = true\n\tbare = true\n".utf8)

    init(root: URL, gitExecutable: URL, writableRoots: [URL] = []) throws {
        let path = root.standardizedFileURL
        guard path.resolvingSymlinksInPath().path == path.path,
              !writableRoots.contains(where: {
                  let writable = $0.resolvingSymlinksInPath().standardizedFileURL.path
                  return path.path == writable || path.path.hasPrefix(writable + "/")
              }) else { throw Failure.unsafePath }
        self.root = path
        self.git = gitExecutable
        guard fm.isExecutableFile(atPath: gitExecutable.path) else { throw Failure.gitUnavailable }
        try fm.createDirectory(at: path, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        try fm.setAttributes([.posixPermissions: 0o700], ofItemAtPath: path.path)
        try ensurePlainDirectory(path)
    }

    /// Each key is a relative source path selected from the actual successful build.
    /// Never pass a recursive workspace listing, save data, credentials or outputs.
    func checkpoint(projectID: UUID, files: [String: Data], metadata: Metadata, basedOn: String? = nil) throws -> Revision {
        Self.lock.lock(); defer { Self.lock.unlock() }
        guard !files.isEmpty, files.count <= 2_000,
              files.values.reduce(0, { $0 + $1.count }) <= 64 * 1024 * 1024 else { throw Failure.invalidSource("source set") }
        for (path, bytes) in files {
            guard Self.sourcePathAllowed(path), bytes.count <= 8 * 1024 * 1024 else { throw Failure.invalidSource(path) }
        }
        guard metadata.restoredFrom == nil, Self.validHash(metadata.artifactSHA256, length: 64), !metadata.toolchain.isEmpty,
              let note = try? JSONEncoder().encode(metadata), note.count <= 64 * 1024 else { throw Failure.invalidMetadata }
        let repo = try repository(projectID, create: true)
        let parent = try current(repo)
        if let basedOn, basedOn != parent { throw Failure.missingRevision }
        var tree = SourceTree()
        for path in files.keys.sorted() {
            let object = try output(repo, ["hash-object", "-w", "--stdin"], input: files[path]!)
            guard Self.validObject(object) else { throw Failure.gitFailed }
            try tree.insert(path.split(separator: "/").map(String.init), object: object)
        }
        let treeID = try writeTree(tree, repo: repo)
        var args = ["commit-tree", treeID]
        if let parent { args += ["-p", parent] }
        let commit = try output(repo, args, input: note + Data("\n".utf8))
        guard Self.validObject(commit) else { throw Failure.gitFailed }
        try run(repo, ["update-ref", Self.ref, commit, parent ?? String(repeating: "0", count: 40)])
        return Revision(commit: commit, metadata: metadata)
    }

    /// Reuse the exact selected Git tree, including its lockfile, without
    /// staging or hashing any caller-supplied working files. Advance only if
    /// the history still matches the selection the owner saw.
    func appendRestore(projectID: UUID, from selected: String, expectedCurrent: String,
                       publish: (Revision) throws -> Void) throws -> Revision {
        Self.lock.lock(); defer { Self.lock.unlock() }
        let repo = try repository(projectID, create: false)
        guard Self.validObject(selected), Self.validObject(expectedCurrent), selected != expectedCurrent,
              try current(repo) == expectedCurrent,
              try runStatus(repo, ["merge-base", "--is-ancestor", selected, expectedCurrent]) == 0 else {
            throw Failure.missingRevision
        }
        let tree = try output(repo, ["rev-parse", "--verify", selected + "^{tree}"])
        guard Self.validObject(tree) else { throw Failure.gitFailed }
        var metadata = Metadata(artifactSHA256: "", toolchain: "")
        metadata.restoredFrom = selected
        let note = try JSONEncoder().encode(metadata)
        let commit = try output(repo, ["commit-tree", tree, "-p", expectedCurrent], input: note + Data("\n".utf8))
        guard Self.validObject(commit) else { throw Failure.gitFailed }
        let revision = Revision(commit: commit, metadata: metadata)
        try run(repo, ["update-ref", Self.ref, commit, expectedCurrent])
        do { try publish(revision) }
        catch {
            // Never rewind another writer that advanced after this commit.
            try run(repo, ["update-ref", Self.ref, expectedCurrent, commit])
            throw error
        }
        return revision
    }

    func revisions(projectID: UUID) throws -> [Revision] {
        Self.lock.lock(); defer { Self.lock.unlock() }
        let repo = try repository(projectID, create: false)
        guard try current(repo) != nil else { return [] }
        let hashes = try output(repo, ["rev-list", Self.ref]).split(separator: "\n").map(String.init)
        return try hashes.map { try revision($0, repo: repo) }
    }

    /// Restore exact source to a new staging directory. No refs are moved, so later
    /// checkpoints remain available. Build this source before changing an installed app.
    @discardableResult
    func restore(projectID: UUID, revision hash: String, to destination: URL,
                 prepare: (URL) throws -> Void = { _ in }) throws -> Revision {
        Self.lock.lock(); defer { Self.lock.unlock() }
        let repo = try repository(projectID, create: false)
        guard Self.validObject(hash), try runStatus(repo, ["merge-base", "--is-ancestor", hash, Self.ref]) == 0 else {
            throw Failure.missingRevision
        }
        let result = try revision(hash, repo: repo)
        let dest = destination.standardizedFileURL
        guard dest.resolvingSymlinksInPath().path == dest.path,
              !dest.path.hasPrefix(root.path + "/"), dest.path != root.path else { throw Failure.unsafePath }
        guard !fm.fileExists(atPath: dest.path) else { throw Failure.destinationExists }
        let parent = dest.deletingLastPathComponent()
        try ensurePlainDirectory(parent)
        let pending = parent.appendingPathComponent(".violet-restore-" + UUID().uuidString, isDirectory: true)
        try fm.createDirectory(at: pending, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
        defer { try? fm.removeItem(at: pending) }
        let listing = try data(repo, ["ls-tree", "-rz", "--full-tree", hash])
        let entries = listing.split(separator: 0)
        guard entries.count <= 2_000 else { throw Failure.gitFailed }
        var total = 0
        for entry in entries {
            guard let tab = entry.firstIndex(of: 9),
                  let header = String(data: entry[..<tab], encoding: .utf8),
                  let path = String(data: entry[entry.index(after: tab)...], encoding: .utf8), Self.sourcePathAllowed(path) else {
                throw Failure.gitFailed
            }
            let fields = header.split(separator: " ")
            guard fields.count == 3, fields[0] == "100644", fields[1] == "blob", Self.validObject(String(fields[2])) else {
                throw Failure.gitFailed
            }
            let bytes = try data(repo, ["cat-file", "blob", String(fields[2])])
            total += bytes.count
            guard bytes.count <= 8 * 1024 * 1024, total <= 64 * 1024 * 1024 else { throw Failure.invalidSource(path) }
            let file = pending.appendingPathComponent(path)
            try fm.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            try bytes.write(to: file, options: .withoutOverwriting)
        }
        try prepare(pending)
        // FileManager refuses an existing destination instead of replacing user edits.
        try fm.moveItem(at: pending, to: dest)
        return result
    }

    static func sourcePathAllowed(_ path: String) -> Bool {
        guard !path.isEmpty, path.utf8.count <= 512, !path.hasPrefix("/"), !path.contains("\\"),
              !path.unicodeScalars.contains(where: { $0.value < 32 || $0.value == 127 }) else { return false }
        let components = path.split(separator: "/", omittingEmptySubsequences: false).map(String.init)
        // Only these fixed Dead West source inputs live in build/. Keep all other build output excluded.
        if components.count >= 4, components[0] == "apps",
           components[1].range(of: "^[a-z0-9_-]{1,12}$", options: .regularExpression) != nil,
           components[2] == "build" {
            let relative = components.dropFirst(2).joined(separator: "/")
            let fixed = ["build/west.js", "build/timing.z", "build/bank.ul", "build/textures.h", "build/west_art.h"]
            return fixed.contains(relative) || (components.count == 5 && components[3] == "west-art"
                && !components[4].hasPrefix(".") && components[4].hasSuffix(".z"))
        }
        let excluded: Set<String> = ["target", "build", "dist", "node_modules", "data", "saves", "logs", "credentials", "secrets"]
        guard components.allSatisfy({ !$0.isEmpty && !$0.hasPrefix(".") && !excluded.contains($0.lowercased()) }) else { return false }
        let name = components.last!.lowercased()
        guard !["credentials.json", "secrets.json", "auth.json", "pairing-keys.json", "package-lock.json"].contains(name) else { return false }
        // Rust games embed WAV assets with include_bytes!. Keep the exception inside
        // app source trees so it cannot broaden chat attachment handling.
        if name.hasSuffix(".wav"), components.count >= 3, components[0] == "apps" {
            return components[1].range(of: "^[a-z0-9_-]{1,12}$", options: .regularExpression) != nil
        }
        let allowed: Set<String> = ["rs", "py", "c", "h", "cpp", "hpp", "swift", "js", "ts", "json", "toml", "yaml", "yml", "txt", "md", "html", "css", "svg", "png", "jpg", "jpeg", "gif", "ttf", "otf"]
        return name == "cargo.lock" || allowed.contains((name as NSString).pathExtension)
    }

    private struct SourceTree {
        var blobs: [String: String] = [:]
        var trees: [String: SourceTree] = [:]
        mutating func insert(_ path: [String], object: String) throws {
            guard let first = path.first else { throw Failure.invalidSource("") }
            if path.count == 1 {
                guard trees[first] == nil else { throw Failure.invalidSource(first) }
                blobs[first] = object
            } else {
                guard blobs[first] == nil else { throw Failure.invalidSource(first) }
                var child = trees[first] ?? SourceTree()
                try child.insert(Array(path.dropFirst()), object: object)
                trees[first] = child
            }
        }
    }

    private func writeTree(_ tree: SourceTree, repo: URL) throws -> String {
        var entries = tree.blobs.map { "100644 blob \($0.value)\t\($0.key)\n" }
        for name in tree.trees.keys.sorted() {
            entries.append("040000 tree \(try writeTree(tree.trees[name]!, repo: repo))\t\(name)\n")
        }
        let hash = try output(repo, ["mktree"], input: Data(entries.sorted().joined().utf8))
        guard Self.validObject(hash) else { throw Failure.gitFailed }
        return hash
    }

    private func repository(_ id: UUID, create: Bool) throws -> URL {
        try ensurePlainDirectory(root)
        let repo = root.appendingPathComponent(id.uuidString.lowercased() + ".git", isDirectory: true)
        if !fm.fileExists(atPath: repo.path) {
            guard create else { throw Failure.missingRevision }
            try fm.createDirectory(at: repo, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
            do {
                try run(nil, ["init", "--bare", "--template=", "--object-format=sha1", repo.path])
                try Self.configuration.write(to: repo.appendingPathComponent("config"), options: .atomic)
            } catch {
                try? fm.removeItem(at: repo)
                throw error
            }
        }
        try ensurePlainDirectory(repo)
        // These are app-created repositories. Reject links in their control paths.
        for path in ["config", "objects", "refs", "HEAD", "objects/info/alternates", "info/grafts", "shallow"] {
            let file = repo.appendingPathComponent(path)
            guard file.resolvingSymlinksInPath().path == file.path else { throw Failure.unsafePath }
        }
        guard !fm.fileExists(atPath: repo.appendingPathComponent("objects/info/alternates").path),
              !fm.fileExists(atPath: repo.appendingPathComponent("info/grafts").path),
              !fm.fileExists(atPath: repo.appendingPathComponent("shallow").path),
              (try? Data(contentsOf: repo.appendingPathComponent("config"))) == Self.configuration else { throw Failure.unsafePath }
        return repo
    }

    private func revision(_ hash: String, repo: URL) throws -> Revision {
        guard Self.validObject(hash), let metadata = try? JSONDecoder().decode(Metadata.self,
            from: data(repo, ["show", "--no-patch", "--format=%B", hash])) else { throw Failure.gitFailed }
        return Revision(commit: hash, metadata: metadata)
    }

    private func current(_ repo: URL) throws -> String? {
        let (status, bytes) = try execute(repo, ["rev-parse", "--verify", "--quiet", Self.ref])
        if status == 1 { return nil }
        guard status == 0, let value = String(data: bytes, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines),
              Self.validObject(value) else { throw Failure.gitFailed }
        return value
    }

    private static func validObject(_ value: String) -> Bool { validHash(value, length: 40) }
    private static func validHash(_ value: String, length: Int) -> Bool {
        value.utf8.count == length && value.utf8.allSatisfy { (48...57).contains($0) || (97...102).contains($0) }
    }

    private func ensurePlainDirectory(_ folder: URL) throws {
        guard folder.resolvingSymlinksInPath().path == folder.path,
              (try? fm.attributesOfItem(atPath: folder.path)[.type]) as? FileAttributeType == .typeDirectory else {
            throw Failure.unsafePath
        }
    }

    @discardableResult private func run(_ repo: URL?, _ args: [String]) throws -> Data {
        let (status, bytes) = try execute(repo, args)
        guard status == 0 else { throw Failure.gitFailed }
        return bytes
    }
    private func runStatus(_ repo: URL, _ args: [String]) throws -> Int32 { try execute(repo, args).0 }
    private func data(_ repo: URL, _ args: [String]) throws -> Data { try run(repo, args) }
    private func output(_ repo: URL, _ args: [String], input: Data? = nil) throws -> String {
        let (status, bytes) = try execute(repo, args, input: input)
        guard status == 0, let text = String(data: bytes, encoding: .utf8) else { throw Failure.gitFailed }
        return text.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private func execute(_ repo: URL?, _ args: [String], input: Data? = nil) throws -> (Int32, Data) {
        if let repo {
            guard (try? Data(contentsOf: repo.appendingPathComponent("config"))) == Self.configuration else { throw Failure.unsafePath }
        }
        let process = Process()
        process.executableURL = git
        process.currentDirectoryURL = root
        process.environment = ["PATH": "/usr/bin:/bin", "HOME": root.path,
            "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": "/dev/null", "GIT_CONFIG_SYSTEM": "/dev/null",
            "GIT_CONFIG_COUNT": "0", "GIT_TERMINAL_PROMPT": "0", "GIT_ALLOW_PROTOCOL": "",
            "GIT_AUTHOR_NAME": "Violet", "GIT_AUTHOR_EMAIL": "local@violet.invalid",
            "GIT_COMMITTER_NAME": "Violet", "GIT_COMMITTER_EMAIL": "local@violet.invalid", "LC_ALL": "C"]
        process.arguments = ["--no-pager", "--no-replace-objects", "-c", "core.hooksPath=/dev/null",
            "-c", "commit.gpgsign=false", "-c", "core.autocrlf=false", "-c", "core.attributesFile=/dev/null",
            "-c", "protocol.allow=never", "-c", "gc.auto=0"] + (repo.map { ["--git-dir=" + $0.path] } ?? []) + args
        let stdout = Pipe(), stdin = Pipe()
        process.standardOutput = stdout
        process.standardError = FileHandle.nullDevice
        process.standardInput = stdin
        do { try process.run() } catch { throw Failure.gitUnavailable }
        do {
            if let input { try stdin.fileHandleForWriting.write(contentsOf: input) }
            try stdin.fileHandleForWriting.close()
        } catch {
            if process.isRunning { process.terminate() }
            process.waitUntilExit()
            throw Failure.gitFailed
        }
        let bytes = stdout.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        return (process.terminationStatus, bytes)
    }
}
