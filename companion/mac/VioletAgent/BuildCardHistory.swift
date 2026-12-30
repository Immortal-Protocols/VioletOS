// Exact source history for host-written Build cards. The writer returns one file;
// this captures its known inputs before compilation, never a recursive workspace.
import Foundation
import CryptoKit

final class BuildCardHistory: ProjectSourceRestoreAccess {
    struct Snapshot {
        let root: URL
        let package: String
        let language: AppLanguagePolicy.Language
        let files: [String: Data]
        var extendedSourceSet = false
        var layout: BuildCardSource.Layout = .standard
    }
    struct SourceSeed {
        let buildID: UUID
        let project: ProjectCatalog.Project
        let checkpoint: String
        let inputs: Snapshot
        let writerContext: String
        let hasPendingEdits: Bool
    }
    struct ToolBuild {
        let id: UUID
        let projectID: UUID
        let basedOnCheckpoint: String?
        let inputs: Snapshot
        fileprivate let leaseKey: String
        fileprivate let folderIdentity: String
    }
    struct DeviceBuild: Codable {
        let recipe: String
        let compiledSHA256: String
        let toolchain: String
    }
    struct Receipt: Codable {
        let buildID: UUID
        let projectID: UUID
        let package: String
        let checkpoint: String
        let artifactSHA256: String
        /// Distinct from the full build/transfer digest when VMF1 metadata is present.
        var twinProgramSHA256: String? = nil
        /// Deterministic phone packaging of this same compiler output.
        var phoneBundleSHA256: String? = nil
        let preservedPendingSource: Bool
        var sourceFolderIdentity: String?
        var deviceBuild: DeviceBuild? = nil
    }
    enum Failure: Error, LocalizedError {
        case unsafePath, changedSource, languageMismatch, missingGit, missingSource, projectBusy, staleBuild, unregisteredWorkspace, sourceTooLarge
        var errorDescription: String? {
            switch self {
            case .unsafePath: return "The project source or history path failed its access check."
            case .changedSource: return "The project source changed while compiling. Pending edits were preserved; build again from the latest source."
            case .languageMismatch: return "The requested package or language does not match this registered project."
            case .missingGit: return "The bundled source-history tool is unavailable."
            case .missingSource: return "The expected project source, artifact or toolchain metadata is unavailable."
            case .projectBusy: return "Another build of this project is still running. Retry after it finishes."
            case .staleBuild: return "A newer build has completed. Pending source was preserved; rebuild from the current project."
            case .unregisteredWorkspace: return "Use app_source for this registered project, then build its returned buildWorkspace. Existing files were preserved."
            case .sourceTooLarge: return "This project is too large for the single-file writer. Its source was preserved; use project editing tools instead."
            }
        }
    }
    struct NativeSource {
        let project: ProjectCatalog.Project
        let checkpoint: String?
        let workspace: URL
        let primaryPath: String
        let files: [String: Data]
        let checkpointFiles: [String: Data]
        let workingChanged: Bool
        let canonicalWorkingChanged: Bool
        var payload: [String: Any] {
            let primary = files[primaryPath] ?? Data()
            var result: [String: Any] = ["projectID": project.id.uuidString.lowercased(), "package": project.packageName,
                "language": project.language.rawValue,
                "buildWorkspace": workspace.path,
                "workingPath": workspace.appendingPathComponent(primaryPath).path,
                "sourcePath": workspace.appendingPathComponent(primaryPath).path,
                "sourceSha256": BuildCardHistory.hash(primary),
                "source": String((String(data: primary, encoding: .utf8) ?? "").prefix(64_000)),
                "sourceTruncated": primary.count > 64_000, "fileCount": files.count, "filesTruncated": files.count > 128,
                "workingChanged": workingChanged, "canonicalWorkingChanged": canonicalWorkingChanged,
                "files": files.keys.sorted().prefix(128).map { path in
                    ["path": path, "workingPath": workspace.appendingPathComponent(path).path,
                     "sha256": BuildCardHistory.hash(files[path]!)]
                }]
            if let checkpoint {
                result["checkpoint"] = checkpoint
                result["checkpointSourceSha256"] = BuildCardHistory.hash(checkpointFiles[primaryPath] ?? Data())
            }
            return result
        }
    }
    enum SourceFailure: Error, LocalizedError {
        case unknownProject, noCheckpoint, unmanagedCopy, removedEntry, missingEntry
        var errorDescription: String? {
            switch self {
            case .unknownProject: return "No registered project has that exact identity. Select the project or use its exact package name."
            case .noCheckpoint: return "This project has no successful source checkpoint yet."
            case .unmanagedCopy: return "An existing folder conflicts with the project's managed editable copy; it was preserved."
            case .removedEntry: return "The working source entry was removed. Pending edits were preserved; choose whether to recover its checkpoint."
            case .missingEntry: return "The registered checkpoint is missing its expected source entry. Do not substitute another project or guessed folder."
            }
        }
    }
    private struct EditableState: Codable {
        let projectID: UUID
        let checkpoint: String?
        let hashes: [String: String]
        var generation: UUID?
    }
    private struct SourceState: Codable { let hashes: [String: String] }
    private struct SeededSourceState: Codable {
        let projectID: UUID
        let sourceFolder: URL
        let hashes: [String: String]
    }
    private struct Allocation: Codable {
        let buildID: UUID
        let projectID: UUID
        var generation: UUID?
        var expectedCheckpoint: String?
        var bindsCheckpoint: Bool?
    }
    private static let lock = NSRecursiveLock()
    private static var activeToolBuilds: [String: UUID] = [:]
    private static var toolSourceRoots: [UUID: String] = [:]
    private let support: URL
    private let workspace: URL
    private let git: URL
    private let additionalSourceRoots: [URL]
    private var privateRoot: URL { support.appendingPathComponent("project-history", isDirectory: true) }

    /// Production always passes Contents/Helpers/git; injection is only for isolated tests.
    init(support: URL, workspace: URL, gitExecutable: URL, additionalSourceRoots: [URL] = []) {
        self.support = support.standardizedFileURL
        self.workspace = workspace.standardizedFileURL
        self.git = gitExecutable
        self.additionalSourceRoots = additionalSourceRoots.map { $0.standardizedFileURL }
    }

    static func bundledGit(in bundle: URL = Bundle.main.bundleURL) -> URL {
        bundle.appendingPathComponent("Contents/Helpers/git")
    }

    static func capture(_ source: BuildCardSource, in root: URL) throws -> Snapshot {
        guard plain(root), root.resolvingSymlinksInPath().path == root.standardizedFileURL.path else { throw Failure.unsafePath }
        if source.layout != .standard { return try captureResolvedSource(source, in: root) }
        var paths = [source.entry, source.directory + "/app.txt"]
        if source.language == .rust { paths.append(source.directory + "/Cargo.toml") }
        if FileManager.default.fileExists(atPath: root.appendingPathComponent(source.directory + "/backend_url.txt").path) {
            paths.append(source.directory + "/backend_url.txt")
        }
        let permissions = source.directory + "/manifest.txt"
        if FileManager.default.fileExists(atPath: root.appendingPathComponent(permissions).path) { paths.append(permissions) }
        var files: [String: Data] = [:]
        for path in paths { files[path] = try read(path, in: root, limit: 8 * 1024 * 1024) }
        return Snapshot(root: root.standardizedFileURL, package: source.package, language: source.language, files: files)
    }

    /// A saved card outlives its in-memory job. Its ID still identifies the
    /// allocation even when the first attempt failed before writing a receipt.
    func prepareCard(buildID: UUID, title: String, proposedPackage: String, brief: String,
                     replacing: String?, liveLanguage: AppLanguagePolicy.Language?,
                     reservedPackages: Set<String>, editingProjectID: UUID? = nil,
                     expectedCheckpoint: String? = nil, expectedSourceGeneration: UUID? = nil,
                     requestedLanguage: AppLanguagePolicy.Language? = nil) throws -> ProjectCatalog.Project {
        if let editingProjectID {
            Self.lock.lock(); defer { Self.lock.unlock() }
            let coordinator = try makeCoordinator()
            let project = try coordinator.edit(projectID: editingProjectID)
            guard project.currentCheckpoint == expectedCheckpoint, project.sourceGeneration == expectedSourceGeneration else { throw Failure.staleBuild }
            if let requested = AppLanguagePolicy.requested(in: brief), requested.rawValue != project.language.rawValue {
                throw Failure.languageMismatch
            }
            let file = allocationURL(buildID)
            try requirePrivate(file)
            if FileManager.default.fileExists(atPath: file.path) {
                let existing = try allocated(buildID, coordinator: coordinator)
                guard existing.id == project.id else { throw Failure.staleBuild }
                return existing
            }
            try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true,
                                                    attributes: [.posixPermissions: 0o700])
            try JSONEncoder().encode(Allocation(buildID: buildID, projectID: project.id, generation: project.sourceGeneration,
                expectedCheckpoint: expectedCheckpoint, bindsCheckpoint: true)).write(to: file, options: .atomic)
            return project
        }
        return try prepare(buildID: buildID, title: title, proposedPackage: proposedPackage,
                    language: requestedLanguage ?? AppLanguagePolicy.requested(in: brief) ?? liveLanguage,
                    previousBuildID: replacing.flatMap { UUID(uuidString: $0) }, reservedPackages: reservedPackages,
                    knownLegacyPackage: liveLanguage != nil)
    }

    /// A fresh app is a new project even when its title matches an older one.
    /// Only an explicit previous build identity can reopen an existing project.
    func prepare(buildID: UUID, title: String, proposedPackage: String, language: AppLanguagePolicy.Language?,
                 previousBuildID: UUID? = nil, reservedPackages: Set<String> = [], knownLegacyPackage: Bool = true) throws -> ProjectCatalog.Project {
        Self.lock.lock(); defer { Self.lock.unlock() }
        guard FileManager.default.isExecutableFile(atPath: git.path) else { throw Failure.missingGit }
        let coordinator = try makeCoordinator(reservedPackages: reservedPackages)
        if FileManager.default.fileExists(atPath: allocationURL(buildID).path) { return try allocated(buildID, coordinator: coordinator) }
        let project: ProjectCatalog.Project
        if let previousBuildID, FileManager.default.fileExists(atPath: allocationURL(previousBuildID).path) {
            project = try allocated(previousBuildID, coordinator: coordinator)
            if let language, project.language.rawValue != language.rawValue { throw Failure.languageMismatch }
        } else {
            let language = AppLanguagePolicy.choose(requested: language)
            let used = reservedPackages.union(coordinator.projects.map(\.packageName))
            // An explicit legacy retry can adopt its known package only if no
            // project already owns it. Never guess an existing UUID by name.
            let adoptLegacy = previousBuildID != nil && knownLegacyPackage
            if adoptLegacy, coordinator.projects.contains(where: { $0.packageName == proposedPackage }) { throw Failure.unsafePath }
            project = try coordinator.create(title: title,
                sourceFolder: workspace.appendingPathComponent("project-sources/" + UUID().uuidString.lowercased(), isDirectory: true),
                language: ProjectCatalog.Language(rawValue: language.rawValue)!,
                existingPackageName: !adoptLegacy && used.contains(proposedPackage) ? nil : proposedPackage)
        }
        let file = allocationURL(buildID)
        try requirePrivate(file)
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true,
                                                attributes: [.posixPermissions: 0o700])
        try JSONEncoder().encode(Allocation(buildID: buildID, projectID: project.id, generation: project.sourceGeneration)).write(to: file, options: .atomic)
        return project
    }

    /// At actual writer start, use this project's current source (including pending
    /// owner edits), never a similarly named or older installed app. Queue successors
    /// bind to the latest completed checkpoint when they reach their turn. File-based
    /// writers stage the snapshot directly and omit the legacy inline text context.
    func sourceSeedForBuild(buildID: UUID, includeWriterContext: Bool = true) throws -> SourceSeed? {
        Self.lock.lock(); defer { Self.lock.unlock() }
        let coordinator = try makeCoordinator()
        let project = try allocated(buildID, coordinator: coordinator)
        var allocation = try JSONDecoder().decode(Allocation.self, from: Data(contentsOf: allocationURL(buildID)))
        guard Self.activeToolBuilds[privateRoot.path + "/" + project.id.uuidString.lowercased()] == nil else { throw Failure.projectBusy }
        allocation.generation = project.sourceGeneration
        allocation.expectedCheckpoint = project.currentCheckpoint
        allocation.bindsCheckpoint = true
        guard let checkpoint = project.currentCheckpoint else {
            guard project.sourceGeneration == nil else { throw SourceFailure.noCheckpoint }
            try JSONEncoder().encode(allocation).write(to: allocationURL(buildID), options: .atomic)
            return nil
        }
        guard project.containsSource(checkpoint) else { throw SourceFailure.noCheckpoint }
        try requireOwned(project.sourceFolder)
        let inputs = try Self.captureProject(project, in: project.sourceFolder)
        let source = BuildCardSource(language: inputs.language, package: inputs.package, layout: inputs.layout)
        guard let primary = inputs.files[source.entry], String(data: primary, encoding: .utf8) != nil else { throw Failure.missingSource }
        var context = "Current project source is authoritative. Preserve its behavior, dependencies and metadata; apply only the requested change. Do not substitute installed code or a fresh example.\n"
        let order = [source.entry] + inputs.files.keys.sorted().filter { $0 != source.entry && $0 != "Cargo.lock" }
        for path in includeWriterContext ? order : [] {
            guard let bytes = inputs.files[path] else { continue }
            let ext = (path as NSString).pathExtension.lowercased()
            let textual: Set<String> = ["rs", "py", "c", "h", "cpp", "hpp", "swift", "js", "ts", "toml", "txt", "json", "yaml", "yml", "html", "css"]
            if textual.contains(ext), let text = String(data: bytes, encoding: .utf8) {
                context += "\nCurrent file: " + path + "\n" + text + "\n"
            } else { context += "\nExisting asset retained: " + path + " (" + String(bytes.count) + " bytes)\n" }
        }
        guard context.utf8.count <= 128 * 1024 else { throw Failure.sourceTooLarge }
        let state = sourceStateURL(project.sourceGeneration ?? project.id)
        try requirePrivate(state)
        let managed = (try? JSONDecoder().decode(SourceState.self, from: Data(contentsOf: state)))?.hashes ?? [:]
        let pending = inputs.files.filter { $0.key != "Cargo.lock" }.mapValues(Self.hash) != managed
        try JSONEncoder().encode(allocation).write(to: allocationURL(buildID), options: .atomic)
        return SourceSeed(buildID: buildID, project: project, checkpoint: checkpoint, inputs: inputs,
                          writerContext: context, hasPendingEdits: pending)
    }

    /// Stage only into this newly allocated card's fresh workspace, after its SDK
    /// clone. This never rewrites canonical source, installed source, or an old draft.
    func stageSourceSeed(_ seed: SourceSeed, in destination: URL) throws {
        Self.lock.lock(); defer { Self.lock.unlock() }
        let expected = workspace.appendingPathComponent(seed.project.packageName + "-" + seed.buildID.uuidString.prefix(6))
        guard destination.standardizedFileURL.path == expected.path, Self.plain(destination) else { throw Failure.unsafePath }
        let current = try makeCoordinator().edit(projectID: seed.project.id)
        guard current.currentCheckpoint == seed.checkpoint, current.sourceGeneration == seed.project.sourceGeneration else { throw Failure.staleBuild }
        let marker = privateRoot.appendingPathComponent("seeded-builds/" + seed.buildID.uuidString.lowercased() + ".json")
        try requirePrivate(marker)
        guard !FileManager.default.fileExists(atPath: marker.path) else { throw Failure.changedSource }
        let app = destination.appendingPathComponent(BuildCardSource(language: seed.inputs.language, package: seed.inputs.package).directory)
        guard Self.plain(app) else { throw Failure.unsafePath }
        if FileManager.default.fileExists(atPath: app.path) { try FileManager.default.removeItem(at: app) }
        for (path, bytes) in seed.inputs.files {
            guard ProjectHistory.sourcePathAllowed(path) else { throw Failure.unsafePath }
            let file = destination.appendingPathComponent(path)
            guard Self.plain(file) else { throw Failure.unsafePath }
            try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            try bytes.write(to: file, options: .atomic)
        }
        try FileManager.default.createDirectory(at: marker.deletingLastPathComponent(), withIntermediateDirectories: true,
                                                attributes: [.posixPermissions: 0o700])
        try JSONEncoder().encode(SeededSourceState(projectID: seed.project.id, sourceFolder: seed.project.sourceFolder,
            hashes: seed.inputs.files.filter { $0.key != "Cargo.lock" }.mapValues(Self.hash))).write(to: marker, options: .atomic)
    }

    func captureCurrentInputs(buildID: UUID, in root: URL) throws -> Snapshot {
        Self.lock.lock(); defer { Self.lock.unlock() }
        let project = try allocated(buildID, coordinator: makeCoordinator())
        return try Self.captureProject(project, in: root)
    }

    static func captured(root: URL, package: String, language: AppLanguagePolicy.Language, files: [String: Data]) throws -> Snapshot {
        let source = BuildCardSource(language: language, package: package)
        let required = [source.entry] + (language == .rust ? [source.directory + "/Cargo.toml"] : [])
        let allowed = Set(required + [source.directory + "/app.txt", source.directory + "/manifest.txt",
                                      source.directory + "/backend_url.txt", "Cargo.lock"])
        guard required.allSatisfy({ files[$0] != nil }), !files.isEmpty, files.keys.allSatisfy(allowed.contains),
              files.keys.allSatisfy(ProjectHistory.sourcePathAllowed),
              files.values.allSatisfy({ $0.count <= 8 * 1024 * 1024 }) else { throw Failure.missingSource }
        return Snapshot(root: root.standardizedFileURL, package: package, language: language, files: files)
    }

    /// The host has observed a successful build. Source must still match the captured
    /// bytes; otherwise no checkpoint is associated with an unproven artifact.
    func record(buildID: UUID, title: String, snapshot: Snapshot, artifact: URL, toolchain: String) throws -> Receipt {
        Self.lock.lock(); defer { Self.lock.unlock() }
        guard FileManager.default.isExecutableFile(atPath: git.path) else { throw Failure.missingGit }
        if snapshot.extendedSourceSet {
            let source = BuildCardSource(language: snapshot.language, package: snapshot.package, layout: snapshot.layout)
            guard snapshot.files[source.entry] != nil, snapshot.files.keys.allSatisfy({
                ($0 == "Cargo.lock" || $0.hasPrefix(source.directory + "/")) && ProjectHistory.sourcePathAllowed($0)
            }) else { throw Failure.missingSource }
        } else {
            _ = try Self.captured(root: snapshot.root, package: snapshot.package, language: snapshot.language, files: snapshot.files)
        }
        let toolAuthorized = snapshot.extendedSourceSet && Self.toolSourceRoots[buildID] == snapshot.root.path
        if !toolAuthorized && !additionalSourceRoots.contains(where: { $0.path == snapshot.root.path }) { try requireOwned(snapshot.root) }
        for (path, expected) in snapshot.files where path != "Cargo.lock" {
            guard try Self.read(path, in: snapshot.root, limit: 8 * 1024 * 1024) == expected else { throw Failure.changedSource }
        }
        // A newly added permission declaration is also a changed input, not an
        // excuse to silently checkpoint less than the app was built from.
        let manifest = BuildCardSource(language: snapshot.language, package: snapshot.package, layout: snapshot.layout).directory + "/manifest.txt"
        if snapshot.files[manifest] == nil,
           FileManager.default.fileExists(atPath: snapshot.root.appendingPathComponent(manifest).path) { throw Failure.changedSource }
        guard artifact.standardizedFileURL.path.hasPrefix(snapshot.root.path + "/") else { throw Failure.unsafePath }
        let artifactBytes = try Self.read(String(artifact.standardizedFileURL.path.dropFirst(snapshot.root.path.count + 1)),
                                         in: snapshot.root, limit: 128 * 1024 * 1024)
        guard !artifactBytes.isEmpty else { throw Failure.missingSource }
        let artifactHash = Self.hash(artifactBytes)
        guard let twinProgram = BuildCardSource.twinProgramBytes(raw: artifactBytes) else { throw Failure.missingSource }
        let twinProgramHash = Self.hash(twinProgram)
        var files = snapshot.files
        var dependencies: [String: String] = [:]
        if snapshot.language == .rust, FileManager.default.fileExists(atPath: snapshot.root.appendingPathComponent("Cargo.lock").path) {
            let lockfile = try Self.read("Cargo.lock", in: snapshot.root, limit: 8 * 1024 * 1024)
            files["Cargo.lock"] = lockfile
            dependencies["Cargo.lock.sha256"] = Self.hash(lockfile)
        }
        let coordinator = try makeCoordinator()
        let project = try allocated(buildID, coordinator: coordinator)
        let allocation = try JSONDecoder().decode(Allocation.self, from: Data(contentsOf: allocationURL(buildID)))
        guard allocation.generation == project.sourceGeneration,
              allocation.bindsCheckpoint != true || allocation.expectedCheckpoint == project.currentCheckpoint else { throw Failure.staleBuild }
        guard project.packageName == snapshot.package, project.language.rawValue == snapshot.language.rawValue else {
            throw Failure.languageMismatch
        }
        if snapshot.extendedSourceSet {
            let after = try Self.captureProject(project, in: snapshot.root)
            guard after.files.filter({ $0.key != "Cargo.lock" }) == snapshot.files.filter({ $0.key != "Cargo.lock" }) else { throw Failure.changedSource }
        }
        let sourceFolderIdentity = try Self.folderIdentity(snapshot.root)
        let revision = try coordinator.recordSuccessfulBuild(projectID: project.id, files: files,
            metadata: .init(artifactSHA256: artifactHash, toolchain: toolchain, dependencies: dependencies))
        let dirty = try updateCanonicalSource(project: project, buildID: buildID, files: snapshot.files.filter { $0.key != "Cargo.lock" })
        let receipt = Receipt(buildID: buildID, projectID: project.id, package: snapshot.package,
            checkpoint: revision.commit, artifactSHA256: artifactHash, twinProgramSHA256: twinProgramHash,
            phoneBundleSHA256: artifactBytes.starts(with: AppBundleDelivery.magic) ? artifactHash :
                Self.hash(try EmulatorVBDL1.packSingleApp(name: snapshot.package, binaryData: artifactBytes)),
            preservedPendingSource: dirty,
            sourceFolderIdentity: sourceFolderIdentity)
        let destination = receiptURL(buildID)
        try FileManager.default.createDirectory(at: destination.deletingLastPathComponent(), withIntermediateDirectories: true,
                                                attributes: [.posixPermissions: 0o700])
        try requirePrivate(destination)
        try JSONEncoder().encode(receipt).write(to: destination, options: .atomic)
        return receipt
    }

    /// Only the managed local West3D recipe success callback calls this; generic
    /// record/import/JSON cannot confer device-build authority.
    func completeWest3DPhoneBuild(_ build: ToolBuild, compiled: URL, packaged: URL, toolchain: String) throws -> Receipt {
        Self.lock.lock(); defer { Self.lock.unlock() }
        guard build.inputs.layout == .west3d,
              compiled.standardizedFileURL.path == build.inputs.root.appendingPathComponent("target/agent-out/" + build.inputs.package).path,
              packaged.standardizedFileURL.path.hasPrefix(build.inputs.root.appendingPathComponent("target/").path),
              !toolchain.isEmpty else { throw Failure.unsafePath }
        let compiledBytes = try Self.read("target/agent-out/" + build.inputs.package, in: build.inputs.root, limit: 128 << 20)
        let packagedBytes = try Self.read(String(packaged.path.dropFirst(build.inputs.root.path.count + 1)), in: build.inputs.root, limit: 128 << 20)
        guard try West3DPhoneBuild.package(compiled: compiledBytes, package: build.inputs.package) == packagedBytes else { throw Failure.changedSource }
        var receipt = try completeToolBuild(build, artifact: packaged, toolchain: toolchain)
        receipt.deviceBuild = .init(recipe: "west3d-phone-v1", compiledSHA256: Self.hash(compiledBytes), toolchain: toolchain)
        try JSONEncoder().encode(receipt).write(to: receiptURL(build.id), options: .atomic)
        return receipt
    }

    func verifiedDeviceReceipt(package: String, bytes: Data, buildID: UUID? = nil) throws -> Receipt? {
        Self.lock.lock(); defer { Self.lock.unlock() }
        guard bytes.starts(with: Data("VBDL1\0\0\0".utf8)) else { return nil }
        let folder = privateRoot.appendingPathComponent("builds")
        try requirePrivate(folder)
        guard FileManager.default.fileExists(atPath: folder.path) else { return nil }
        let hash = Self.hash(bytes), coordinator = try makeCoordinator()
        var match: Receipt?
        var owner: UUID?
        for file in try FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil) where file.pathExtension == "json" {
            try requirePrivate(file)
            let receipt = try JSONDecoder().decode(Receipt.self, from: Data(contentsOf: file))
            guard receipt.package == package, receipt.artifactSHA256 == hash,
                  receiptURL(receipt.buildID).lastPathComponent == file.lastPathComponent,
                  let device = receipt.deviceBuild, device.recipe == "west3d-phone-v1", !device.toolchain.isEmpty,
                  !receipt.preservedPendingSource,
                  let project = coordinator.project(id: receipt.projectID), project.packageName == package,
                  project.successfulCheckpoints.contains(receipt.checkpoint) else { continue }
            // Rebuilding identical bytes can create several historical receipts.
            // Keep the cross-project rejection even when only one revision is current.
            guard owner == nil || owner == project.id else { throw Failure.staleBuild }
            owner = project.id
            guard receipt.checkpoint == project.currentCheckpoint,
                  buildID == nil || receipt.buildID == buildID else { continue }
            guard match == nil, try allocated(receipt.buildID, coordinator: coordinator).id == project.id else {
                throw Failure.staleBuild
            }
            let revisions = try coordinator.revisions(projectID: project.id)
            guard let revision = revisions.first(where: { $0.commit == receipt.checkpoint }),
                  revision.metadata.restoredFrom == nil, revision.metadata.artifactSHA256 == hash,
                  revision.metadata.toolchain == device.toolchain else { throw Failure.staleBuild }
            match = receipt
        }
        return match
    }

    func verifiedReceipt(id: UUID, support expected: URL? = nil, package: String)
        -> (BuildCardHistory.Receipt, ProjectCatalog.Project)? {
        guard expected == nil || expected?.standardizedFileURL.path == support.path, hasReceipt(buildID: id) else { return nil }
        // hasReceipt checks private path ownership. The receipt, not the chat,
        // supplies the digest. The installer still checks the exact payload.
        let file = receiptURL(id)
        guard file.resolvingSymlinksInPath().path == file.standardizedFileURL.path,
              let attributes = try? FileManager.default.attributesOfItem(atPath: file.path),
              attributes[.type] as? FileAttributeType == .typeRegular,
              let size = attributes[.size] as? NSNumber, size.intValue <= 16384,
              let data = try? Data(contentsOf: file),
              let receipt = try? JSONDecoder().decode(BuildCardHistory.Receipt.self, from: data),
              receipt.buildID == id, receipt.package == package,
              let project = try? projectForBuild(buildID: id),
              project.id == receipt.projectID, project.packageName == package,
              project.successfulCheckpoints.contains(receipt.checkpoint) else { return nil }
        return (receipt, project)
    }

    func hasReceipt(buildID: UUID) -> Bool {
        let file = receiptURL(buildID)
        return (try? requirePrivate(file)) != nil && FileManager.default.fileExists(atPath: file.path)
    }

    /// A package can be reused outside this Mac. Require the live installed
    /// artifact, an exact local build receipt and confirmation for this device.
    /// Only an absent catalog entry may fall through to external Mod resolution.
    /// Delivery can legitimately lag one or more builds. Match the handset to its
    /// recorded install, then independently verify the bytes at the current head.
    func retryReceipt(package: String, phone: String, installedDigest: String, bytes: Data) throws -> Receipt {
        Self.lock.lock(); defer { Self.lock.unlock() }
        let file = privateRoot.appendingPathComponent("catalog.json")
        try requirePrivate(file)
        let projects = try ProjectCatalog(file: file, workspaceRoot: workspace).projects.filter { $0.packageName == package }
        guard projects.count == 1, let project = projects.first, !phone.isEmpty,
              let installed = project.installedRevisions[phone], let head = project.currentCheckpoint,
              project.successfulCheckpoints.contains(installed), project.successfulCheckpoints.contains(head),
              installedDigest.count == 64, !bytes.isEmpty else { throw Failure.staleBuild }
        let folder = privateRoot.appendingPathComponent("builds")
        try requirePrivate(folder)
        let hash = Self.hash(bytes)
        var current: Receipt?
        var knownInstall = false
        for url in try FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil) where url.pathExtension == "json" {
            try requirePrivate(url)
            let r = try JSONDecoder().decode(Receipt.self, from: Data(contentsOf: url))
            guard r.projectID == project.id, r.package == package, receiptURL(r.buildID).lastPathComponent == url.lastPathComponent else { continue }
            if (r.checkpoint == installed || r.checkpoint == head) &&
                [r.twinProgramSHA256 ?? r.artifactSHA256, r.phoneBundleSHA256].contains(installedDigest) {
                knownInstall = true
            }
            if r.checkpoint == head, r.artifactSHA256 == hash, !r.preservedPendingSource {
                guard current == nil else { throw Failure.staleBuild }
                current = r
            }
        }
        guard knownInstall, let current, verifiedReceipt(id: current.buildID, package: package) != nil else {
            throw Failure.staleBuild
        }
        return current
    }

    func installedVoiceProject(package: String, phone: String, digest: String,
                               confirmedPromotion: Bool) throws -> ProjectCatalog.Project? {
        Self.lock.lock(); defer { Self.lock.unlock() }
        let catalogFile = privateRoot.appendingPathComponent("catalog.json")
        try requirePrivate(catalogFile)
        guard FileManager.default.fileExists(atPath: catalogFile.path) else { return nil }
        let matches = try ProjectCatalog(file: catalogFile, workspaceRoot: workspace).projects.filter { $0.packageName == package }
        guard let project = matches.first else { return nil }
        guard !phone.isEmpty, digest.count == 64, matches.count == 1,
              let current = project.currentCheckpoint else { throw Failure.staleBuild }
        let checkpoint: String
        if project.successfulCheckpoints.contains(current) {
            guard project.installedRevisions[phone] == current || confirmedPromotion else { throw Failure.staleBuild }
            checkpoint = current
        } else {
            // Validate the original install receipt while editing the restored head.
            guard project.sourceRestores?.contains(current) == true,
                  let installed = project.installedRevisions[phone],
                  project.successfulCheckpoints.contains(installed) else { throw Failure.staleBuild }
            let history = try ProjectHistory(root: privateRoot.appendingPathComponent("git"),
                                             gitExecutable: git, writableRoots: [workspace])
            guard try history.isExactRestore(projectID: project.id, head: current, of: installed)
            else { throw Failure.staleBuild }
            checkpoint = installed
        }
        let folder = privateRoot.appendingPathComponent("builds")
        try requirePrivate(folder)
        let receipts = try FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)
        for url in receipts where url.pathExtension == "json" {
            try requirePrivate(url)
            let receipt = try JSONDecoder().decode(Receipt.self, from: Data(contentsOf: url))
            guard receipt.projectID == project.id, receipt.package == package, receipt.checkpoint == checkpoint,
                  [(receipt.twinProgramSHA256 ?? receipt.artifactSHA256), receipt.phoneBundleSHA256].contains(digest), receiptURL(receipt.buildID).lastPathComponent == url.lastPathComponent else { continue }
            return project
        }
        throw Failure.staleBuild
    }

    /// A title can veto an ambiguous proposal, never supply its identity.
    func allowsLocalProposal(id: UUID, title: String, request: String) throws -> Bool {
        Self.lock.lock(); defer { Self.lock.unlock() }
        let file = privateRoot.appendingPathComponent("catalog.json")
        try requirePrivate(file)
        let catalog = try ProjectCatalog(file: file, workspaceRoot: workspace)
        guard case .selected(let selected) = catalog.resolve(title: title), selected.id == id else { return false }
        for other in catalog.projects where other.id != id {
            let literal = NSRegularExpression.escapedPattern(for: other.title)
            let pattern = #"(?<![\p{L}\p{N}])"# + literal + #"(?![\p{L}\p{N}])"#
            if request.range(of: pattern, options: [.regularExpression, .caseInsensitive]) != nil { return false }
        }
        return true
    }

    func hasEmptyProjectCatalog() throws -> Bool {
        let file = privateRoot.appendingPathComponent("catalog.json")
        try requirePrivate(file)
        return try ProjectCatalog(file: file, workspaceRoot: workspace).projects.isEmpty
    }

    func projectForBuild(buildID: UUID) throws -> ProjectCatalog.Project {
        Self.lock.lock(); defer { Self.lock.unlock() }
        return try allocated(buildID, coordinator: makeCoordinator())
    }

    static func toolchainDescription(manifest: URL?, version: String, bundle: URL = Bundle.main.bundleURL) throws -> String {
        guard let manifest else { throw Failure.missingSource }
        var readable = manifest.standardizedFileURL
        if readable.resolvingSymlinksInPath().path != readable.path {
            let helper = bundle.appendingPathComponent("Contents/Helpers/toolchain/manifest.json").standardizedFileURL
            let resources = bundle.appendingPathComponent("Contents/Resources/toolchain/manifest.json").standardizedFileURL
            // Packaging intentionally places this one alias beside the helper binaries.
            // Do not treat arbitrary discovered manifests or links as trusted metadata.
            guard readable.path == helper.path, plain(helper.deletingLastPathComponent()), plain(resources),
                  (try? FileManager.default.destinationOfSymbolicLink(atPath: helper.path)) == "../../Resources/toolchain/manifest.json",
                  helper.resolvingSymlinksInPath().path == resources.path else { throw Failure.missingSource }
            readable = resources
        }
        guard plain(readable), readable.resolvingSymlinksInPath().path == readable.path,
              let attrs = try? FileManager.default.attributesOfItem(atPath: readable.path),
              attrs[.type] as? FileAttributeType == .typeRegular,
              let size = attrs[.size] as? NSNumber, size.intValue <= 1024 * 1024,
              let data = try? Data(contentsOf: readable), data.count <= 1024 * 1024 else { throw Failure.missingSource }
        return "Violet " + version + "; toolchain manifest sha256 " + hash(data)
    }

    /// Called only by an actual installer success, not a build result or sent card.
    func recordInstalled(buildID: UUID, device: String, artifact: Data? = nil) throws {
        Self.lock.lock(); defer { Self.lock.unlock() }
        let file = receiptURL(buildID)
        try requirePrivate(file)
        var receipt = try JSONDecoder().decode(Receipt.self, from: Data(contentsOf: file))
        guard receipt.buildID == buildID else { throw Failure.unsafePath }
        try bindPhoneBundle(&receipt, artifact: artifact, file: file)
        try makeCoordinator().recordInstalled(projectID: receipt.projectID, device: device, packageName: receipt.package,
            checkpoint: receipt.checkpoint, artifactSHA256: receipt.artifactSHA256)
    }

    /// Enrich receipts created before automatic packaging when their exact old
    /// compiler output is sent again. The original build digest stays intact.
    private func bindPhoneBundle(_ receipt: inout Receipt, artifact: Data?, file: URL) throws {
        guard let artifact else { return }
        guard Self.hash(artifact) == receipt.artifactSHA256 else { throw Failure.staleBuild }
        let digest = artifact.starts(with: AppBundleDelivery.magic) ? receipt.artifactSHA256 :
            Self.hash(try EmulatorVBDL1.packSingleApp(name: receipt.package, binaryData: artifact))
        if receipt.phoneBundleSHA256 != digest {
            receipt.phoneBundleSHA256 = digest
            try JSONEncoder().encode(receipt).write(to: file, options: .atomic)
        }
    }

    /// Only after an exact phone ACK. Keep the installed pointer truthful
    /// even when the phone workspace contains edits we must leave alone.
    func recordPromotedInstall(buildID: UUID, digest: String, device: String, artifact: Data? = nil) throws -> Bool {
        Self.lock.lock(); defer { Self.lock.unlock() }
        let file = receiptURL(buildID)
        try requirePrivate(file)
        var receipt = try JSONDecoder().decode(Receipt.self, from: Data(contentsOf: file))
        let coordinator = try makeCoordinator()
        let project = try allocated(buildID, coordinator: coordinator)
        guard !device.isEmpty, !device.contains("/"), device != ".", device != "..",
              receipt.buildID == buildID, receipt.projectID == project.id,
              receipt.artifactSHA256 == digest, receipt.checkpoint == project.currentCheckpoint else {
            throw Failure.staleBuild
        }
        try bindPhoneBundle(&receipt, artifact: artifact, file: file)
        let previous = project.installedRevisions[device]
        try coordinator.recordInstalled(projectID: project.id, device: device, packageName: receipt.package,
            checkpoint: receipt.checkpoint, artifactSHA256: digest)

        // The binary is already in target/. Export the checked source, never
        // the editable Preview folder, and replace only a pristine app subtree.
        let fm = FileManager.default
        let source = BuildCardSource(language: AppLanguagePolicy.Language(rawValue: project.language.rawValue)!,
                                     package: receipt.package)
        let root = support.appendingPathComponent("phones/\(device)/workspace")
        let destination = root.appendingPathComponent(source.directory)
        guard Self.plain(destination), fm.fileExists(atPath: root.path) else { throw Failure.unsafePath }
        let scratch = privateRoot.appendingPathComponent("source-exports/" + UUID().uuidString)
        try requirePrivate(scratch)
        try fm.createDirectory(at: scratch, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        defer { try? fm.removeItem(at: scratch) }
        let gitHistory = try ProjectHistory(root: privateRoot.appendingPathComponent("git"), gitExecutable: git,
                                            writableRoots: [workspace])
        func export(_ revision: String) throws -> URL {
            let path = scratch.appendingPathComponent(revision)
            try gitHistory.restore(projectID: project.id, revision: revision, to: path)
            return path.appendingPathComponent(source.directory)
        }
        let next = try export(receipt.checkpoint)
        guard fm.fileExists(atPath: next.path) else { throw Failure.missingSource }
        if fm.fileExists(atPath: destination.path) {
            if fm.contentsEqual(atPath: next.path, andPath: destination.path) { return true }
            guard let previous, previous != receipt.checkpoint,
                  fm.contentsEqual(atPath: try export(previous).path, andPath: destination.path) else { return false }
            _ = try fm.replaceItemAt(destination, withItemAt: next)
        } else {
            try fm.createDirectory(at: destination.deletingLastPathComponent(), withIntermediateDirectories: true)
            try fm.moveItem(at: next, to: destination)
        }
        return true
    }

    func withSourceRestore<T>(projectID: UUID, _ body: (ProjectCoordinator) throws -> T) throws -> T {
        Self.lock.lock(); defer { Self.lock.unlock() }
        let key = privateRoot.path + "/" + projectID.uuidString.lowercased()
        guard Self.activeToolBuilds[key] == nil else { throw Failure.projectBusy }
        return try body(makeCoordinator())
    }

    private func sourceStateURL(_ id: UUID) -> URL {
        privateRoot.appendingPathComponent("source-state/" + id.uuidString.lowercased() + ".json")
    }

    func prepareRestoredFolder(project: ProjectCatalog.Project, folder: URL, generation: UUID) throws {
        try requireOwned(project.sourceFolder)
        try requireOwned(folder)
        let currentState = sourceStateURL(project.sourceGeneration ?? project.id)
        try requirePrivate(currentState)
        let previous = try JSONDecoder().decode(SourceState.self, from: Data(contentsOf: currentState))
        let current = try Self.captureProject(project, in: project.sourceFolder)
        guard current.files.filter({ $0.key != "Cargo.lock" }).mapValues(Self.hash) == previous.hashes else {
            throw Failure.changedSource
        }
        let restored = try Self.captureProject(project, in: folder)
        // Provenance is host metadata, outside the checkpoint's editable source set.
        // Carry it across source-only restores so exact original-byte matching remains available.
        if project.creation == .fork,
           let marker = try? Self.read(".violet-mod.json", in: project.sourceFolder, limit: 64 * 1024) {
            let destination = folder.appendingPathComponent(".violet-mod.json")
            guard Self.plain(destination), !FileManager.default.fileExists(atPath: destination.path) else { throw Failure.unsafePath }
            try marker.write(to: destination, options: .withoutOverwriting)
        }
        let hashes = restored.files.filter { $0.key != "Cargo.lock" }.mapValues(Self.hash)
        let state = sourceStateURL(generation)
        try requirePrivate(state)
        try JSONEncoder().encode(SourceState(hashes: hashes)).write(to: state, options: .withoutOverwriting)
    }

    private func makeCoordinator(reservedPackages: Set<String> = []) throws -> ProjectCoordinator {
        guard Self.plain(privateRoot), Self.plain(workspace), privateRoot.resolvingSymlinksInPath().path == privateRoot.path,
              workspace.resolvingSymlinksInPath().path == workspace.path else { throw Failure.unsafePath }
        try FileManager.default.createDirectory(at: privateRoot, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let catalogFile = privateRoot.appendingPathComponent("catalog.json")
        try requirePrivate(catalogFile)
        let catalog = try ProjectCatalog(file: catalogFile, workspaceRoot: workspace, reservedPackageNames: reservedPackages)
        let history = try ProjectHistory(root: privateRoot.appendingPathComponent("git"), gitExecutable: git,
                                         writableRoots: [workspace] + additionalSourceRoots)
        return try ProjectCoordinator(catalog: catalog, history: history, stagingRoot: workspace.appendingPathComponent("project-staging"))
    }

    /// Export only the selected registered project's source into the caller's
    /// already authorized working root. Never grant the model access to private Git
    /// repositories, other projects or canonical folders beside them.
    func nativeSource(identity: String, editableRoot: URL, chatScratch: URL? = nil) throws -> NativeSource? {
        Self.lock.lock(); defer { Self.lock.unlock() }
        let catalogFile = privateRoot.appendingPathComponent("catalog.json")
        try requirePrivate(catalogFile)
        guard FileManager.default.fileExists(atPath: catalogFile.path) else { return nil }
        let catalog = try ProjectCatalog(file: catalogFile, workspaceRoot: workspace)
        let explicitID = UUID(uuidString: identity)
        let project = explicitID.flatMap { catalog.project(id: $0) } ??
            (explicitID == nil ? catalog.projects.first(where: { $0.packageName == identity }) : nil)
        guard let project else {
            if explicitID != nil { throw SourceFailure.unknownProject }
            return nil
        }
        guard Self.activeToolBuilds[privateRoot.path + "/" + project.id.uuidString.lowercased()] == nil else { throw Failure.projectBusy }
        let root = editableRoot.standardizedFileURL
        guard Self.plain(root), root.resolvingSymlinksInPath().path == root.path,
              root.path != privateRoot.path, !root.path.hasPrefix(privateRoot.path + "/"),
              (try? FileManager.default.attributesOfItem(atPath: root.path)[.type]) as? FileAttributeType == .typeDirectory else { throw Failure.unsafePath }
        let language = AppLanguagePolicy.Language(rawValue: project.language.rawValue)!
        var source = BuildCardSource(language: language, package: project.packageName)
        guard let checkpoint = project.currentCheckpoint else {
            // A new Mod has a host-registered private copy but no successful build yet.
            // Bind it to the exact chat and directory registered by registerMod.
            guard project.creation == .fork, project.successfulCheckpoints.isEmpty,
                  project.sourceGeneration == nil, let chatScratch else { throw SourceFailure.noCheckpoint }
            let staged = chatScratch.appendingPathComponent("projects/" + project.packageName, isDirectory: true)
            guard try canonicalToolRoot(staged, package: project.packageName).path == project.sourceFolder.path,
                  try Self.read(source.directory + "/.violet-mod.json", in: staged, limit: 64 * 1024)
                    == Self.read(".violet-mod.json", in: project.sourceFolder, limit: 64 * 1024)
            else { throw Failure.unsafePath }
            let inputs = try Self.captureProject(project, in: staged)
            source = BuildCardSource(language: language, package: project.packageName, layout: inputs.layout)
            let files = inputs.files.filter { $0.key.hasPrefix(source.directory + "/") }
            return try editableCopy(project, root: root, source: source, baseline: [:], desired: files, canonicalChanged: false)
        }
        guard project.containsSource(checkpoint) else { throw SourceFailure.noCheckpoint }
        let history = try ProjectHistory(root: privateRoot.appendingPathComponent("git"), gitExecutable: git,
                                         writableRoots: [workspace, root] + additionalSourceRoots)
        let exports = privateRoot.appendingPathComponent("source-exports", isDirectory: true)
        try requirePrivate(exports)
        try FileManager.default.createDirectory(at: exports, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let export = exports.appendingPathComponent(UUID().uuidString, isDirectory: true)
        defer { try? FileManager.default.removeItem(at: export) }
        try history.restore(projectID: project.id, revision: checkpoint, to: export)
        let prefix = source.directory + "/"
        var baseline: [String: Data] = [:]
        guard let entries = FileManager.default.enumerator(atPath: export.path) else { throw SourceFailure.missingEntry }
        for case let path as String in entries {
            let file = export.appendingPathComponent(path)
            guard path.hasPrefix(prefix), ProjectHistory.sourcePathAllowed(path),
                  (try? FileManager.default.attributesOfItem(atPath: file.path)[.type]) as? FileAttributeType == .typeRegular else { continue }
            baseline[path] = try Self.read(path, in: export, limit: 8 * 1024 * 1024)
        }
        guard let resolved = BuildCardSource.resolved(package: project.packageName, language: language, files: baseline) else { throw SourceFailure.missingEntry }
        source = resolved
        var desired = baseline
        let canonicalState = sourceStateURL(project.sourceGeneration ?? project.id)
        try requirePrivate(canonicalState)
        let managed = (try? JSONDecoder().decode(SourceState.self, from: Data(contentsOf: canonicalState)))?.hashes ?? [:]
        var canonicalChanged = false
        // Read only checkpoint-selected app paths, plus earlier selected paths whose
        // deletion may be an unfinished owner edit. Never scan another project.
        for path in Set(baseline.keys).union(managed.keys.filter { $0.hasPrefix(prefix) && ProjectHistory.sourcePathAllowed($0) }) {
            let file = project.sourceFolder.appendingPathComponent(path)
            guard Self.plain(file) else { throw Failure.unsafePath }
            if FileManager.default.fileExists(atPath: file.path) {
                let current = try Self.read(path, in: project.sourceFolder, limit: 8 * 1024 * 1024)
                if current != baseline[path] { desired[path] = current; canonicalChanged = true }
            } else if managed[path] != nil {
                desired[path] = nil
                canonicalChanged = true
            }
        }
        return try editableCopy(project, root: root, source: source, baseline: baseline, desired: desired, canonicalChanged: canonicalChanged)
    }

    private func editableCopy(_ project: ProjectCatalog.Project, root: URL, source: BuildCardSource,
                              baseline: [String: Data], desired: [String: Data], canonicalChanged: Bool) throws -> NativeSource {
        let prefix = source.directory + "/"
        let checkpoint = project.currentCheckpoint
        // Leave every pre-restore editing folder intact, including open drafts.
        let generationRoot = project.sourceGeneration.map {
            root.appendingPathComponent("source-restores/" + $0.uuidString.lowercased(), isDirectory: true)
        } ?? root
        let copy = generationRoot.appendingPathComponent("project-edits/" + project.id.uuidString.lowercased(), isDirectory: true)
        guard Self.plain(copy) else { throw Failure.unsafePath }
        let stateFile = privateRoot.appendingPathComponent("source-copies/" + project.id.uuidString.lowercased() + "-" + Self.hash(Data(generationRoot.path.utf8)) + ".json")
        try requirePrivate(stateFile)
        let stateExists = FileManager.default.fileExists(atPath: stateFile.path)
        let old: EditableState?
        if stateExists {
            old = try JSONDecoder().decode(EditableState.self, from: Data(contentsOf: stateFile))
            guard old?.projectID == project.id else { throw Failure.unsafePath }
        } else {
            old = nil
            guard !FileManager.default.fileExists(atPath: copy.path) else { throw SourceFailure.unmanagedCopy }
        }
        var nextHashes = old?.hashes ?? [:]
        try FileManager.default.createDirectory(at: copy, withIntermediateDirectories: true)
        for path in Set(desired.keys).union(old?.hashes.keys.map { $0 } ?? []) {
            guard path.hasPrefix(prefix), ProjectHistory.sourcePathAllowed(path) else { throw Failure.unsafePath }
            let destination = copy.appendingPathComponent(path)
            guard Self.plain(destination) else { throw Failure.unsafePath }
            let exists = FileManager.default.fileExists(atPath: destination.path)
            let current = exists ? try Self.read(path, in: copy, limit: 8 * 1024 * 1024) : nil
            if let previous = old?.hashes[path] {
                // Missing or changed files are pending owner/model edits, not an
                // invitation to replace them with an older checkpoint.
                guard current.map(Self.hash) == previous else {
                    if current == desired[path] { nextHashes[path] = current.map(Self.hash) }
                    continue
                }
            } else if exists {
                if current == desired[path] { nextHashes[path] = current.map(Self.hash) }
                continue
            }
            if let bytes = desired[path] {
                try FileManager.default.createDirectory(at: destination.deletingLastPathComponent(), withIntermediateDirectories: true)
                try bytes.write(to: destination, options: .atomic)
                nextHashes[path] = Self.hash(bytes)
            } else {
                if exists { try FileManager.default.removeItem(at: destination) }
                nextHashes[path] = nil
            }
        }
        try FileManager.default.createDirectory(at: stateFile.deletingLastPathComponent(), withIntermediateDirectories: true,
                                                attributes: [.posixPermissions: 0o700])
        try JSONEncoder().encode(EditableState(projectID: project.id, checkpoint: checkpoint, hashes: nextHashes, generation: project.sourceGeneration)).write(to: stateFile, options: .atomic)
        var working: [String: Data] = [:]
        for path in Set(desired.keys).union(nextHashes.keys) where FileManager.default.fileExists(atPath: copy.appendingPathComponent(path).path) {
            working[path] = try Self.read(path, in: copy, limit: 8 * 1024 * 1024)
        }
        guard working[source.entry] != nil else { throw SourceFailure.removedEntry }
        return NativeSource(project: project, checkpoint: checkpoint, workspace: copy, primaryPath: source.entry,
            files: working, checkpointFiles: baseline, workingChanged: working != baseline, canonicalWorkingChanged: canonicalChanged)
    }

    struct FreshSource {
        fileprivate let folder: URL
        fileprivate let package: String
        fileprivate let language: AppLanguagePolicy.Language
        fileprivate let title: String
    }

    /// A device builder writes into an existing SDK with many sibling apps.
    /// Capture names before the worker sees this request. Existing directories
    /// and installed packages are never evidence of a new project.
    struct VoiceWorkspace: Sendable {
        private let identity: String
        private let occupied: Set<String>

        init?(root: URL, installed: [String]) {
            guard let key = try? folderIdentity(root) else { return nil }
            let fm = FileManager.default
            var names = Set(installed)
            for parent in ["apps", "python"] {
                let folder = root.appendingPathComponent(parent)
                guard plain(folder) else { return nil }
                if fm.fileExists(atPath: folder.path) {
                    guard let entries = try? fm.contentsOfDirectory(atPath: folder.path) else { return nil }
                    names.formUnion(entries.map { $0.lowercased() })
                }
            }
            identity = key
            occupied = names
        }

        func fresh(in folder: URL, package: String, title: String?) -> FreshSource? {
            guard !occupied.contains(package), (try? folderIdentity(folder)) == identity,
                  let source = freshCandidate(in: folder, package: package, title: title),
                  BuildCardSource.resolved(package: package, in: folder)?.language == source.language else { return nil }
            return source
        }
    }

    /// Check before SDK setup adds generated files. The host supplies the current
    /// chat's writable roots, never the model's requested path as a grant.
    static func freshSource(in folder: URL, package: String, work: URL?, scratch: URL, title: String?) -> FreshSource? {
        let path = folder.standardizedFileURL.path
        let fm = FileManager.default
        let roots = [scratch, work].compactMap { $0 }
        guard path == scratch.path || roots.contains(where: { path.hasPrefix($0.standardizedFileURL.path + "/") }),
              !folder.pathComponents.contains("project-edits"),
              !folder.pathComponents.contains("source-restores"),
              let candidate = freshCandidate(in: folder, package: package, title: title) else { return nil }
        let source = BuildCardSource(language: candidate.language, package: package)
        let app = folder.appendingPathComponent(source.directory)
        guard let siblings = try? fm.contentsOfDirectory(atPath: app.deletingLastPathComponent().path),
              Set(siblings).subtracting([".DS_Store"]) == [package],
              let entries = try? fm.contentsOfDirectory(atPath: path) else { return nil }
        if candidate.language == .python {
            guard path == scratch.path || Set(entries).isSubset(of: ["python", ".DS_Store"]) else { return nil }
        } else {
            guard Set(entries).isSubset(of: ["apps", ".DS_Store"]) else { return nil }
        }
        return candidate
    }

    private static func freshCandidate(in folder: URL, package: String, title: String?) -> FreshSource? {
        let fm = FileManager.default
        guard plain(folder), folder.resolvingSymlinksInPath().path == folder.standardizedFileURL.path,
              package.range(of: "^[a-z0-9_-]{1,12}$", options: .regularExpression) != nil,
              package.range(of: "^mod[0-9a-f]{9}$", options: .regularExpression) == nil,
              let source = BuildCardSource.resolved(package: package, in: folder) else { return nil }
        let language = source.language
        let app = folder.appendingPathComponent(source.directory)
        guard Self.plain(app), Self.plain(folder.appendingPathComponent(source.entry)),
              !fm.fileExists(atPath: app.appendingPathComponent(".violet-mod.json").path),
              !fm.fileExists(atPath: app.appendingPathComponent(".violet-source.json").path) else { return nil }
        if language == .rust {
            guard (try? read(source.directory + "/Cargo.toml", in: folder, limit: 8 * 1024 * 1024)) != nil else { return nil }
        }
        let clean = title?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        return FreshSource(folder: folder, package: package, language: language, title: clean.isEmpty ? package : clean)
    }

    /// Bind the canonical source to one host-selected working directory. Recreating
    /// a directory at the same path or restoring a new generation breaks the binding.
    private static func folderIdentity(_ folder: URL) throws -> String {
        let attrs = try FileManager.default.attributesOfItem(atPath: folder.path)
        guard Self.plain(folder), folder.resolvingSymlinksInPath().path == folder.path,
              attrs[.type] as? FileAttributeType == .typeDirectory,
              let volume = attrs[.systemNumber] as? NSNumber, let inode = attrs[.systemFileNumber] as? NSNumber,
              let created = attrs[.creationDate] as? Date else { throw Failure.unsafePath }
        let identity = "\(folder.path)\0\(volume):\(inode):\(created.timeIntervalSinceReferenceDate.bitPattern)"
        return Self.hash(Data(identity.utf8))
    }

    private func canonicalToolRoot(_ folder: URL, package: String) throws -> URL {
        let key = try Self.folderIdentity(folder)
        let root = workspace.appendingPathComponent("project-sources/" + key + "/" + package, isDirectory: true)
        try requireOwned(root)
        return root
    }

    struct PendingModSource {
        let id: UUID
        let package: String
        let title: String
        let workspace: URL
        let original: String
        var payload: [String: Any] {
            ["projectID": id.uuidString.lowercased(), "package": package, "title": title,
             "buildWorkspace": workspace.path, "originalPackage": original, "pendingRegistration": true]
        }
    }
    private struct PendingMod: Codable {
        let id: UUID
        let package: String
        let original: String
        let title: String
        let folder: URL
        let folderIdentity: String
        let marker: Data
        let origin: ProjectCatalog.Origin
        let parentWorkspace: URL?
        let parentBuildID: UUID?
        var source: PendingModSource {
            PendingModSource(id: id, package: package, title: title, workspace: folder, original: original)
        }
    }

    /// The host reserves a private mod before it knows how the source builds.
    /// Neither a model-written marker nor a guessed folder creates this authority.
    func prepareMod(workspace folder: URL, leaf: URL, package: String, original: String,
                    title: String, origin: ProjectCatalog.Origin, parentWorkspace: URL?,
                    parentBuildID: UUID? = nil, requiresPreparation: Bool = false) throws {
        Self.lock.lock(); defer { Self.lock.unlock() }
        if !requiresPreparation, BuildCardSource.resolved(package: package, in: folder) != nil {
            try registerMod(workspace: folder, leaf: leaf, package: package, original: original,
                title: title, origin: origin, parentWorkspace: parentWorkspace, parentBuildID: parentBuildID)
            return
        }
        guard package.range(of: "^mod[0-9a-f]{9}$", options: .regularExpression) != nil,
              folder.lastPathComponent == package, original != package, !original.isEmpty,
              leaf.standardizedFileURL.path.hasPrefix(folder.standardizedFileURL.path + "/") else { throw Failure.unsafePath }
        let marker = try Self.read(".violet-mod.json", in: leaf, limit: 64 << 10)
        let record = try JSONDecoder().decode([String: String].self, from: marker)
        guard record["package"] == package, record["originalPackage"] == original,
              record["privateDerivative"] == "true", record["title"] == title else { throw Failure.unsafePath }
        let file = pendingModURL(package)
        try requirePrivate(file)
        guard !FileManager.default.fileExists(atPath: file.path),
              !((try makeCoordinator()).projects.contains(where: { $0.packageName == package })) else { throw Failure.unregisteredWorkspace }
        let pending = try PendingMod(id: UUID(), package: package, original: original, title: title,
            folder: folder.standardizedFileURL,
            folderIdentity: Self.folderIdentity(folder),
            marker: marker, origin: origin, parentWorkspace: parentWorkspace, parentBuildID: parentBuildID)
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true,
                                               attributes: [.posixPermissions: 0o700])
        try JSONEncoder().encode(pending).write(to: file, options: .atomic)
    }

    func pendingMod(identity: String, chatScratch: URL) throws -> PendingModSource? {
        Self.lock.lock(); defer { Self.lock.unlock() }
        let explicitID = UUID(uuidString: identity)
        let files: [URL]
        if explicitID != nil {
            let folder = privateRoot.appendingPathComponent("pending-mods", isDirectory: true)
            try requirePrivate(folder)
            files = (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)) ?? []
        } else {
            guard identity.range(of: "^mod[0-9a-f]{9}$", options: .regularExpression) != nil else { return nil }
            files = [pendingModURL(identity)]
        }
        for file in files where file.pathExtension == "json" {
            guard let pending = try readPendingMod(file),
                  explicitID.map({ pending.id == $0 }) ?? (pending.package == identity) else { continue }
            let expected = chatScratch.appendingPathComponent("projects/" + pending.package).standardizedFileURL
            guard pending.folder.path == expected.path else { throw Failure.unsafePath }
            try validatePendingMod(pending)
            return pending.source
        }
        return nil
    }

    func pendingModCandidates(original: String, sourceDigest: String, chatScratch: URL) throws -> [PendingModSource] {
        Self.lock.lock(); defer { Self.lock.unlock() }
        let folder = privateRoot.appendingPathComponent("pending-mods", isDirectory: true)
        try requirePrivate(folder)
        var result: [PendingModSource] = []
        for file in (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)) ?? [] where file.pathExtension == "json" {
            guard let pending = try readPendingMod(file), pending.original == original,
                  let marker = try? JSONDecoder().decode([String: String].self, from: pending.marker),
                  marker["originalArtifactSHA256"] == sourceDigest,
                  pending.folder.path == chatScratch.appendingPathComponent("projects/" + pending.package).standardizedFileURL.path else { continue }
            try validatePendingMod(pending)
            result.append(pending.source)
        }
        return result
    }

    private func pendingModURL(_ package: String) -> URL {
        privateRoot.appendingPathComponent("pending-mods/" + package + ".json")
    }

    private func readPendingMod(_ file: URL) throws -> PendingMod? {
        try requirePrivate(file)
        guard FileManager.default.fileExists(atPath: file.path) else { return nil }
        let pending = try JSONDecoder().decode(PendingMod.self, from: Data(contentsOf: file))
        guard pending.package.range(of: "^mod[0-9a-f]{9}$", options: .regularExpression) != nil,
              file.lastPathComponent == pending.package + ".json" else { throw Failure.unsafePath }
        if try makeCoordinator().projects.contains(where: { $0.id == pending.id && $0.packageName == pending.package }) { return nil }
        return pending
    }

    private func validatePendingMod(_ pending: PendingMod) throws {
        guard try Self.folderIdentity(pending.folder) == pending.folderIdentity else { throw Failure.unsafePath }
    }

    private func registerPendingMod(workspace folder: URL, package: String) throws {
        guard package.range(of: "^mod[0-9a-f]{9}$", options: .regularExpression) != nil else { return }
        guard let pending = try readPendingMod(pendingModURL(package)) else { return }
        guard pending.folder.path == folder.path else { throw Failure.unregisteredWorkspace }
        try validatePendingMod(pending)
        guard let source = BuildCardSource.resolved(package: package, in: folder) else { throw Failure.missingSource }
        if source.language == .rust {
            let cargo = try Self.read(source.directory + "/Cargo.toml", in: folder, limit: 8 << 20)
            let text = String(decoding: cargo, as: UTF8.self)
            let section = text.components(separatedBy: "[package]").dropFirst().first?.components(separatedBy: "\n[").first ?? ""
            let name = NSRegularExpression.escapedPattern(for: package)
            guard section.range(of: "(?m)^\\s*name\\s*=\\s*[\"']" + name + "[\"']\\s*(?:#.*)?$", options: .regularExpression) != nil else { throw Failure.missingSource }
        }
        let leaf = folder.appendingPathComponent(source.directory)
        let marker = leaf.appendingPathComponent(".violet-mod.json")
        if FileManager.default.fileExists(atPath: marker.path) {
            guard try Self.read(".violet-mod.json", in: leaf, limit: 64 << 10) == pending.marker else { throw Failure.unsafePath }
        } else {
            guard Self.plain(leaf), leaf.resolvingSymlinksInPath().path == leaf.path else { throw Failure.unsafePath }
            try pending.marker.write(to: marker, options: .withoutOverwriting)
        }
        try registerMod(workspace: pending.folder, leaf: leaf, package: pending.package,
            original: pending.original, title: pending.title, origin: pending.origin,
            parentWorkspace: pending.parentWorkspace, parentBuildID: pending.parentBuildID, reservedID: pending.id)
        try FileManager.default.removeItem(at: pendingModURL(package))
    }

    /// Called by ModRequest after copying the app. Only this host callback may
    /// register a fork. A marker in an arbitrary tool workspace is never authority.
    func registerMod(workspace folder: URL, leaf: URL, package: String, original: String,
                     title: String, origin: ProjectCatalog.Origin, parentWorkspace: URL?, parentBuildID: UUID? = nil, reservedID: UUID? = nil) throws {
        Self.lock.lock(); defer { Self.lock.unlock() }
        guard package.range(of: "^mod[0-9a-f]{9}$", options: .regularExpression) != nil,
              package.utf8.count == 12, folder.lastPathComponent == package,
              original != package, !original.isEmpty else { throw Failure.unsafePath }
        let marker = try Self.read(".violet-mod.json", in: leaf, limit: 64 * 1024)
        let record = try JSONDecoder().decode([String: String].self, from: marker)
        guard record["package"] == package, record["originalPackage"] == original,
              record["privateDerivative"] == "true", record["title"] == title else { throw Failure.unsafePath }
        // Special source-only imports may not have a supported build entry yet.
        guard let source = BuildCardSource.resolved(package: package, in: folder) else { throw Failure.missingSource }
        let language = source.language
        guard folder.appendingPathComponent(source.directory).path == leaf.path else { throw Failure.unsafePath }
        for path in source.requiredPaths { _ = try Self.read(path, in: folder, limit: 8 * 1024 * 1024) }
        let canonical = try canonicalToolRoot(folder, package: package)
        let coordinator = try makeCoordinator()
        let parent = try parentWorkspace.flatMap { parent -> ProjectCatalog.Project? in
            // A Build card points at the build's working directory, not the catalog source folder.
            // Resolve the full ID from the selected card before trusting that directory.
            if let id = parentBuildID, hasReceipt(buildID: id) {
                let project = try allocated(id, coordinator: coordinator)
                let receipt = try JSONDecoder().decode(Receipt.self, from: Data(contentsOf: receiptURL(id)))
                guard receipt.buildID == id, receipt.projectID == project.id, receipt.package == original,
                      project.packageName == original, project.successfulCheckpoints.contains(receipt.checkpoint)
                else { throw Failure.unregisteredWorkspace }
                if let identity = receipt.sourceFolderIdentity {
                    guard try Self.folderIdentity(parent) == identity else { throw Failure.unregisteredWorkspace }
                    return project
                }
                // Older receipts predate folder identities. Accept the exact standard card path
                // or fall through to the existing canonical/tool workspace proof.
                let expected = workspace.appendingPathComponent("\(original)-\(id.uuidString.prefix(6))")
                if parent.path == expected.path {
                    try requireOwned(parent)
                    return project
                }
            }
            guard let candidate = coordinator.projects.first(where: { $0.packageName == original }) else { return nil }
            if candidate.sourceFolder.path == parent.path { return candidate }
            let bound = try canonicalToolRoot(parent, package: original)
            return candidate.sourceFolder.path == bound.path ? candidate : nil
        }
        let fm = FileManager.default
        try fm.createDirectory(at: canonical.deletingLastPathComponent(), withIntermediateDirectories: true)
        try fm.createDirectory(at: canonical, withIntermediateDirectories: false)
        do {
            try marker.write(to: canonical.appendingPathComponent(".violet-mod.json"), options: .withoutOverwriting)
            if let parent {
                guard parent.language.rawValue == language.rawValue else { throw Failure.languageMismatch }
                try coordinator.fork(projectID: parent.id, title: title, sourceFolder: canonical, reservedID: reservedID)
            } else {
                try coordinator.fork(title: title, sourceFolder: canonical,
                                     language: ProjectCatalog.Language(rawValue: language.rawValue)!, origin: origin, reservedID: reservedID)
            }
        } catch {
            try? fm.removeItem(at: canonical)
            throw error
        }
    }

    /// Only the chat build entry point can supply a freshly authored source root.
    /// Existing packages must prove their canonical, bound or app_source identity.
    /// Match only host-registered private derivatives of these exact installed bytes.
    /// The caller must refuse ambiguity; a title or the most recently viewed source is never authority.
    func registeredModCandidates(original: String, sourceDigest: String) throws -> [ProjectCatalog.Project] {
        Self.lock.lock(); defer { Self.lock.unlock() }
        guard original.range(of: "^[a-z0-9_-]{1,12}$", options: .regularExpression) != nil,
              sourceDigest.range(of: "^[0-9a-f]{64}$", options: .regularExpression) != nil else { throw Failure.unsafePath }
        let file = privateRoot.appendingPathComponent("catalog.json")
        try requirePrivate(file)
        guard FileManager.default.fileExists(atPath: file.path) else { return [] }
        let catalog = try ProjectCatalog(file: file, workspaceRoot: workspace)
        var matches: [ProjectCatalog.Project] = []
        for project in catalog.projects where project.creation == .fork {
            try requireOwned(project.sourceFolder)
            guard let data = try? Self.read(".violet-mod.json", in: project.sourceFolder, limit: 64 * 1024),
                  let marker = try? JSONDecoder().decode([String: String].self, from: data),
                  marker["originalPackage"] == original, marker["originalArtifactSHA256"] == sourceDigest,
                  marker["privateDerivative"] == "true", marker["package"] == project.packageName else { continue }
            matches.append(project)
        }
        return matches
    }

    func beginToolBuild(workspace folder: URL, package: String, fresh: FreshSource? = nil) throws -> ToolBuild? {
        Self.lock.lock(); defer { Self.lock.unlock() }
        let folder = folder.standardizedFileURL
        guard Self.plain(folder), folder.resolvingSymlinksInPath().path == folder.path else { throw Failure.unsafePath }
        try registerPendingMod(workspace: folder, package: package)
        let catalogFile = privateRoot.appendingPathComponent("catalog.json")
        try requirePrivate(catalogFile)
        guard fresh != nil || FileManager.default.fileExists(atPath: catalogFile.path) else {
            if package.range(of: "^mod[0-9a-f]{9}$", options: .regularExpression) != nil { throw Failure.unregisteredWorkspace }
            return nil
        }
        let catalog = try ProjectCatalog(file: catalogFile, workspaceRoot: workspace)
        let project: ProjectCatalog.Project
        if let projectID = UUID(uuidString: folder.lastPathComponent), folder.deletingLastPathComponent().lastPathComponent == "project-edits" {
            let authorizedRoot = folder.deletingLastPathComponent().deletingLastPathComponent()
            let stateFile = privateRoot.appendingPathComponent("source-copies/" + projectID.uuidString.lowercased() + "-" + Self.hash(Data(authorizedRoot.path.utf8)) + ".json")
            try requirePrivate(stateFile)
            guard FileManager.default.fileExists(atPath: stateFile.path) else {
                if catalog.projects.contains(where: { $0.packageName == package }) { throw Failure.unregisteredWorkspace }
                return nil
            }
            let copyState = try JSONDecoder().decode(EditableState.self, from: Data(contentsOf: stateFile))
            guard copyState.projectID == projectID, let selected = catalog.project(id: projectID) else { throw Failure.unsafePath }
            guard copyState.generation == selected.sourceGeneration else { throw Failure.staleBuild }
            project = selected
        } else if let existing = catalog.projects.first(where: { $0.packageName == package }) {
            if existing.sourceFolder.path != folder.path {
                guard existing.sourceGeneration == nil,
                      try canonicalToolRoot(folder, package: package).path == existing.sourceFolder.path
                else { throw Failure.unregisteredWorkspace }
            }
            project = existing
        } else {
            guard let fresh else {
                if package.range(of: "^mod[0-9a-f]{9}$", options: .regularExpression) != nil { throw Failure.unregisteredWorkspace }
                return nil
            }
            guard fresh.folder.standardizedFileURL.path == folder.path, fresh.package == package, !catalog.isReserved(package),
                  BuildCardSource.existing(package, in: folder) == fresh.language,
                  let language = ProjectCatalog.Language(rawValue: fresh.language.rawValue) else { throw Failure.unregisteredWorkspace }
            let canonical = try canonicalToolRoot(folder, package: package)
            project = try makeCoordinator().create(title: fresh.title, sourceFolder: canonical,
                language: language, existingPackageName: package)
        }
        let projectID = project.id
        guard project.packageName == package else { throw Failure.languageMismatch }
        let key = privateRoot.path + "/" + projectID.uuidString.lowercased()
        guard Self.activeToolBuilds[key] == nil else { throw Failure.projectBusy }
        let folderID = try Self.folderIdentity(folder)
        let capture = try Self.captureProject(project, in: folder)
        let buildID = UUID()
        let allocation = allocationURL(buildID)
        try requirePrivate(allocation)
        try FileManager.default.createDirectory(at: allocation.deletingLastPathComponent(), withIntermediateDirectories: true,
                                                attributes: [.posixPermissions: 0o700])
        try JSONEncoder().encode(Allocation(buildID: buildID, projectID: projectID, generation: project.sourceGeneration,
            expectedCheckpoint: project.currentCheckpoint, bindsCheckpoint: true)).write(to: allocation, options: .atomic)
        Self.activeToolBuilds[key] = buildID
        Self.toolSourceRoots[buildID] = folder.path
        return ToolBuild(id: buildID, projectID: projectID, basedOnCheckpoint: project.currentCheckpoint, inputs: capture, leaseKey: key, folderIdentity: folderID)
    }

    func cancelToolBuild(_ build: ToolBuild) {
        Self.lock.lock(); defer { Self.lock.unlock() }
        if Self.activeToolBuilds[build.leaseKey] == build.id { Self.activeToolBuilds[build.leaseKey] = nil }
        Self.toolSourceRoots[build.id] = nil
    }

    /// Call only after the compiler reports success and its output path was validated.
    func completeToolBuild(_ build: ToolBuild, artifact: URL, toolchain: String) throws -> Receipt {
        Self.lock.lock(); defer { Self.lock.unlock() }
        defer { cancelToolBuild(build) }
        guard Self.activeToolBuilds[build.leaseKey] == build.id else { throw Failure.staleBuild }
        let project = try makeCoordinator().edit(projectID: build.projectID)
        guard project.currentCheckpoint == build.basedOnCheckpoint,
              try Self.folderIdentity(build.inputs.root) == build.folderIdentity else { throw Failure.staleBuild }
        let after = try Self.captureProject(project, in: build.inputs.root)
        let beforeSources = build.inputs.files.filter { $0.key != "Cargo.lock" }
        guard after.files.filter({ $0.key != "Cargo.lock" }) == beforeSources else { throw Failure.changedSource }
        return try record(buildID: build.id, title: project.title, snapshot: build.inputs, artifact: artifact, toolchain: toolchain)
    }

    private static func captureProject(_ project: ProjectCatalog.Project, in root: URL) throws -> Snapshot {
        let language = AppLanguagePolicy.Language(rawValue: project.language.rawValue)!
        guard let source = BuildCardSource.resolved(package: project.packageName, language: language, in: root) else { throw Failure.missingSource }
        return try captureResolvedSource(source, in: root)
    }

    private static func captureResolvedSource(_ source: BuildCardSource, in root: URL) throws -> Snapshot {
        let language = source.language
        let app = root.appendingPathComponent(source.directory, isDirectory: true)
        guard plain(app), let entries = FileManager.default.enumerator(atPath: app.path) else { throw Failure.missingSource }
        if source.layout == .west3d {
            var files: [String: Data] = [:]
            for path in source.requiredPaths { files[path] = try read(path, in: root, limit: 8 << 20) }
            return Snapshot(root: root.standardizedFileURL, package: source.package, language: source.language,
                            files: files, extendedSourceSet: true, layout: .west3d)
        }
        var files: [String: Data] = [:]
        for case let relative as String in entries {
            let path = source.directory + "/" + relative
            guard ProjectHistory.sourcePathAllowed(path) else { entries.skipDescendants(); continue }
            if source.layout == .deadWest && relative.hasPrefix("build/") &&
                relative != "build/west-art" && !BuildCardSource.gameBuildInput(relative) {
                entries.skipDescendants()
                continue
            }
            let file = root.appendingPathComponent(path)
            guard plain(file) else { throw Failure.unsafePath }
            guard (try? FileManager.default.attributesOfItem(atPath: file.path)[.type]) as? FileAttributeType == .typeRegular else { continue }
            files[path] = try read(path, in: root, limit: 8 * 1024 * 1024)
        }
        guard source.requiredPaths.allSatisfy({ files[$0] != nil }) else { throw Failure.missingSource }
        if language == .rust, FileManager.default.fileExists(atPath: root.appendingPathComponent("Cargo.lock").path) {
            files["Cargo.lock"] = try read("Cargo.lock", in: root, limit: 8 * 1024 * 1024)
        }
        guard files.count <= 2_000, files.values.reduce(0, { $0 + $1.count }) <= 64 * 1024 * 1024 else { throw Failure.missingSource }
        return Snapshot(root: root.standardizedFileURL, package: source.package, language: language, files: files, extendedSourceSet: true, layout: source.layout)
    }

    private func allocationURL(_ id: UUID) -> URL { privateRoot.appendingPathComponent("allocations/" + id.uuidString.lowercased() + ".json") }
    private func allocated(_ buildID: UUID, coordinator: ProjectCoordinator) throws -> ProjectCatalog.Project {
        let file = allocationURL(buildID)
        try requirePrivate(file)
        let allocation = try JSONDecoder().decode(Allocation.self, from: Data(contentsOf: file))
        guard allocation.buildID == buildID, let project = coordinator.project(id: allocation.projectID) else { throw Failure.unsafePath }
        return project
    }

    private func updateCanonicalSource(project: ProjectCatalog.Project, buildID: UUID, files: [String: Data]) throws -> Bool {
        try requireOwned(project.sourceFolder)
        let stateFile = sourceStateURL(project.sourceGeneration ?? project.id)
        try requirePrivate(stateFile)
        let old = (try? JSONDecoder().decode(SourceState.self, from: Data(contentsOf: stateFile)))?.hashes ?? [:]
        var next = old
        let seedFile = privateRoot.appendingPathComponent("seeded-builds/" + buildID.uuidString.lowercased() + ".json")
        try requirePrivate(seedFile)
        let seed = try? JSONDecoder().decode(SeededSourceState.self, from: Data(contentsOf: seedFile))
        let accepted = seed?.projectID == project.id && seed?.sourceFolder.path == project.sourceFolder.path ? seed?.hashes ?? old : old
        var dirty = false
        for (path, bytes) in files {
            let destination = project.sourceFolder.appendingPathComponent(path)
            guard ProjectHistory.sourcePathAllowed(path), Self.plain(destination), destination.resolvingSymlinksInPath().path == destination.path else { throw Failure.unsafePath }
            if FileManager.default.fileExists(atPath: destination.path) {
                let existing = try Self.read(path, in: project.sourceFolder, limit: 8 * 1024 * 1024)
                let current = Self.hash(existing)
                if current != accepted[path] && current != Self.hash(bytes) { dirty = true; continue }
            }
            try FileManager.default.createDirectory(at: destination.deletingLastPathComponent(), withIntermediateDirectories: true)
            try bytes.write(to: destination, options: .atomic)
            next[path] = Self.hash(bytes)
        }
        for (path, expected) in old where files[path] == nil {
            let destination = project.sourceFolder.appendingPathComponent(path)
            if FileManager.default.fileExists(atPath: destination.path) {
                guard try Self.hash(Self.read(path, in: project.sourceFolder, limit: 8 * 1024 * 1024)) == (accepted[path] ?? expected) else { dirty = true; continue }
                try FileManager.default.removeItem(at: destination)
            }
            next[path] = nil
        }
        try FileManager.default.createDirectory(at: stateFile.deletingLastPathComponent(), withIntermediateDirectories: true,
                                                attributes: [.posixPermissions: 0o700])
        try JSONEncoder().encode(SourceState(hashes: next)).write(to: stateFile, options: .atomic)
        return dirty
    }

    private func requireOwned(_ folder: URL) throws {
        let path = folder.standardizedFileURL.path
        guard Self.plain(folder), folder.resolvingSymlinksInPath().path == path, path.hasPrefix(workspace.path + "/") else { throw Failure.unsafePath }
    }
    private func requirePrivate(_ file: URL) throws {
        guard Self.plain(file), file.resolvingSymlinksInPath().path == file.standardizedFileURL.path,
              file.standardizedFileURL.path.hasPrefix(privateRoot.path + "/") else { throw Failure.unsafePath }
    }
    private func receiptURL(_ id: UUID) -> URL { privateRoot.appendingPathComponent("builds/" + id.uuidString.lowercased() + ".json") }
    private static func hash(_ data: Data) -> String { SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined() }
    private static func plain(_ url: URL) -> Bool {
        var checked = URL(fileURLWithPath: "/")
        for component in url.standardizedFileURL.pathComponents where component != "/" {
            checked.appendPathComponent(component)
            if let target = try? FileManager.default.destinationOfSymbolicLink(atPath: checked.path) {
                // Foundation preserves macOS's root-owned /var and /tmp spellings.
                // Permit only those fixed OS aliases, never a workspace link.
                let known = ["/var": "private/var", "/tmp": "private/tmp"]
                if known[checked.path] == target.trimmingCharacters(in: CharacterSet(charactersIn: "/")) { continue }
                return false
            }
        }
        return true
    }
    private static func read(_ path: String, in root: URL, limit: Int) throws -> Data {
        let file = root.appendingPathComponent(path).standardizedFileURL
        guard plain(root), plain(file), !path.hasPrefix("/"), !path.split(separator: "/").contains(".."),
              root.resolvingSymlinksInPath().path == root.standardizedFileURL.path,
              file.path.hasPrefix(root.standardizedFileURL.path + "/"), file.resolvingSymlinksInPath().path == file.path,
              let attrs = try? FileManager.default.attributesOfItem(atPath: file.path),
              attrs[.type] as? FileAttributeType == .typeRegular,
              let size = attrs[.size] as? NSNumber, size.intValue <= limit else { throw Failure.missingSource }
        let data = try Data(contentsOf: file)
        guard data.count <= limit else { throw Failure.missingSource }
        return data
    }
}
