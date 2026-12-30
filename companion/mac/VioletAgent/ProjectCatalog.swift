import Foundation

/// Local project identity. Source history owns checkpoint contents; this catalog owns selection and installs.
/// Callers serialize mutations on their owning queue. No network or device operation happens here.
final class ProjectCatalog {
    enum Language: String, Codable, CaseIterable { case rust, python, c }
    enum Creation: String, Codable { case original, fork, duplicate }

    struct Origin: Codable, Equatable {
        var attribution: String
        var repository: String?
        var release: String?
        var sourceRevision: String?
    }

    /// A publisher's trusted update channel is separate from project identity and attribution.
    struct TrustedUpdateSource: Codable, Equatable {
        var repository: String
        var packageName: String
    }

    struct Project: Codable, Equatable {
        let id: UUID
        let packageName: String
        var title: String
        var sourceFolder: URL
        let language: Language
        let creation: Creation
        let parentProjectID: UUID?
        let origin: Origin?
        let trustedUpdateSource: TrustedUpdateSource?
        var currentCheckpoint: String?
        var successfulCheckpoints: Set<String>
        var installedRevisions: [String: String]
        var sourceRestores: Set<String>?
        var sourceGeneration: UUID?

        func containsSource(_ hash: String) -> Bool {
            successfulCheckpoints.contains(hash) || sourceRestores?.contains(hash) == true
        }
    }

    enum Resolution: Equatable {
        case selected(Project)
        case ambiguous([UUID])
        case notFound
    }

    enum Failure: Error, Equatable {
        case unknownProject, invalidTitle, invalidPackageName, packageAlreadyUsed
        case sourceOutsideWorkspace, sourceAlreadyUsed, invalidCheckpoint, unknownCheckpoint, invalidDevice
        case invalidCatalog
    }

    private struct State: Codable {
        var version = 1
        var projects: [Project] = []
        var reservedPackageNames: Set<String> = []
    }

    private let file: URL
    private let workspaceRoot: URL
    private var state: State
    private var loadedBytes: Data?
    var projects: [Project] { state.projects }

    init(file: URL, workspaceRoot: URL, reservedPackageNames: Set<String> = []) throws {
        self.file = file.standardizedFileURL
        self.workspaceRoot = try Self.canonical(workspaceRoot)
        if FileManager.default.fileExists(atPath: file.path) {
            let bytes = try Data(contentsOf: file)
            state = try JSONDecoder().decode(State.self, from: bytes)
            loadedBytes = bytes
        } else {
            state = State()
        }
        let sourcePaths = try state.projects.map { try Self.canonical($0.sourceFolder).path }
        guard state.version == 1,
              Set(state.projects.map(\.id)).count == state.projects.count,
              Set(state.projects.map(\.packageName)).count == state.projects.count,
              Set(sourcePaths).count == state.projects.count,
              state.projects.allSatisfy({ Self.validPackage($0.packageName) && !$0.title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty &&
                  $0.installedRevisions.values.allSatisfy($0.successfulCheckpoints.contains) &&
                  ($0.sourceRestores ?? []).isDisjoint(with: $0.successfulCheckpoints) &&
                  ($0.currentCheckpoint == nil || $0.containsSource($0.currentCheckpoint!)) }),
              state.reservedPackageNames.union(reservedPackageNames).allSatisfy(Self.validPackage) else { throw Failure.invalidCatalog }
        for project in state.projects { try requireSource(project.sourceFolder) }
        state.reservedPackageNames.formUnion(reservedPackageNames)
    }

    func isReserved(_ package: String) -> Bool { state.reservedPackageNames.contains(package) }

    func project(id: UUID) -> Project? { state.projects.first { $0.id == id } }

    /// Reopen the exact project; edits never create a new package or silently change language.
    func edit(id: UUID) throws -> Project {
        guard let project = project(id: id) else { throw Failure.unknownProject }
        try requireSource(project.sourceFolder)
        return project
    }

    @discardableResult
    func create(title: String, sourceFolder: URL, language: Language = .rust,
                existingPackageName: String? = nil, origin: Origin? = nil,
                trustedUpdateSource: TrustedUpdateSource? = nil) throws -> Project {
        try add(title: title, sourceFolder: sourceFolder, language: language, existingPackageName: existingPackageName,
                creation: .original, parent: nil, origin: origin, trustedUpdateSource: trustedUpdateSource)
    }

    /// New private project; attribution survives, but the publisher cannot update this fork.
    @discardableResult
    func fork(from id: UUID, title: String, sourceFolder: URL, reservedID: UUID? = nil) throws -> Project {
        let original = try edit(id: id)
        return try add(title: title, sourceFolder: sourceFolder, language: original.language, existingPackageName: nil,
                       creation: .fork, parent: id, origin: original.origin, trustedUpdateSource: nil, reservedID: reservedID)
    }

    /// Mod a selected publisher release without first installing or cataloging the original.
    @discardableResult
    func fork(title: String, sourceFolder: URL, language: Language, origin: Origin, reservedID: UUID? = nil) throws -> Project {
        try add(title: title, sourceFolder: sourceFolder, language: language, existingPackageName: nil,
                creation: .fork, parent: nil, origin: origin, trustedUpdateSource: nil, reservedID: reservedID)
    }

    /// A second editable project; no successful build or installed-device state is copied.
    @discardableResult
    func duplicate(id: UUID, title: String, sourceFolder: URL) throws -> Project {
        let original = try edit(id: id)
        return try add(title: title, sourceFolder: sourceFolder, language: original.language, existingPackageName: nil,
                       creation: .duplicate, parent: id, origin: original.origin, trustedUpdateSource: nil)
    }

    func rename(id: UUID, title: String) throws {
        let clean = try checkedTitle(title)
        try update(id: id) { $0.title = clean }
    }

    /// Explicit identity wins. A title collision always asks the caller to disambiguate.
    func resolve(explicitID: UUID? = nil, currentID: UUID? = nil, title: String? = nil) -> Resolution {
        if let explicitID { return project(id: explicitID).map(Resolution.selected) ?? .notFound }
        if let title {
            let clean = title.trimmingCharacters(in: .whitespacesAndNewlines)
            let matches = state.projects.filter { $0.title.compare(clean, options: [.caseInsensitive, .diacriticInsensitive]) == .orderedSame }
            if matches.count == 1 { return .selected(matches[0]) }
            if matches.count > 1 { return .ambiguous(matches.map(\.id)) }
            return .notFound
        }
        if let currentID { return project(id: currentID).map(Resolution.selected) ?? .notFound }
        return .notFound
    }

    /// Called only after source history has durably checkpointed a successful build.
    func recordSuccessfulBuild(id: UUID, checkpoint: String) throws {
        guard !checkpoint.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
              project(id: id)?.sourceRestores?.contains(checkpoint) != true else { throw Failure.invalidCheckpoint }
        try update(id: id) { project in
            project.successfulCheckpoints.insert(checkpoint)
            project.currentCheckpoint = checkpoint
        }
    }

    func restoreDestination(for project: Project, generation: UUID) throws -> URL {
        let folder = project.sourceFolder.deletingLastPathComponent()
            .appendingPathComponent(generation.uuidString.lowercased(), isDirectory: true)
        try requireSource(folder)
        return folder
    }

    /// Publish the new folder and checkpoint in a single catalog write. Never
    /// reclassify a restoration as a successful build or an installation.
    func recordSourceRestore(id: UUID, expectedCurrent: String, checkpoint: String,
                             folder: URL, generation: UUID) throws {
        try requireSource(folder)
        guard let project = project(id: id), project.currentCheckpoint == expectedCurrent,
              !checkpoint.isEmpty, !project.containsSource(checkpoint),
              !state.projects.contains(where: { $0.sourceFolder.path == folder.path }) else {
            throw Failure.invalidCheckpoint
        }
        try update(id: id) { next in
            next.sourceRestores = (next.sourceRestores ?? []).union([checkpoint])
            next.sourceGeneration = generation
            next.sourceFolder = folder
            next.currentCheckpoint = checkpoint
        }
    }

    /// Called after a successful device install acknowledgment, never merely because a build succeeded.
    func recordInstalled(id: UUID, device: String, checkpoint: String) throws {
        guard !device.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { throw Failure.invalidDevice }
        guard let project = project(id: id) else { throw Failure.unknownProject }
        guard project.successfulCheckpoints.contains(checkpoint) else { throw Failure.unknownCheckpoint }
        try update(id: id) { $0.installedRevisions[device] = checkpoint }
    }

    private func add(title: String, sourceFolder: URL, language: Language, existingPackageName: String?,
                     creation: Creation, parent: UUID?, origin: Origin?, trustedUpdateSource: TrustedUpdateSource?, reservedID: UUID? = nil) throws -> Project {
        let title = try checkedTitle(title)
        try requireSource(sourceFolder)
        let source = try Self.canonical(sourceFolder)
        guard !state.projects.contains(where: { $0.sourceFolder == source }) else { throw Failure.sourceAlreadyUsed }
        let id = reservedID ?? UUID()
        guard !state.projects.contains(where: { $0.id == id }) else { throw Failure.invalidCatalog }
        let package: String
        if creation == .fork, let staged = try stagedModPackage(in: source) {
            guard !state.reservedPackageNames.contains(staged),
                  !state.projects.contains(where: { $0.packageName == staged }) else { throw Failure.packageAlreadyUsed }
            package = staged
        } else if let existingPackageName {
            guard Self.validPackage(existingPackageName) else { throw Failure.invalidPackageName }
            guard !state.projects.contains(where: { $0.packageName == existingPackageName }) else { throw Failure.packageAlreadyUsed }
            package = existingPackageName
        } else {
            let used = state.reservedPackageNames.union(state.projects.map(\.packageName))
            var candidate = "p" + id.uuidString.replacingOccurrences(of: "-", with: "").lowercased().prefix(11)
            while used.contains(candidate) {
                candidate = "p" + UUID().uuidString.replacingOccurrences(of: "-", with: "").lowercased().prefix(11)
            }
            package = candidate
        }
        let project = Project(id: id, packageName: package, title: title, sourceFolder: source, language: language,
                              creation: creation, parentProjectID: parent, origin: origin, trustedUpdateSource: trustedUpdateSource,
                              currentCheckpoint: nil, successfulCheckpoints: [], installedRevisions: [:])
        var next = state
        next.projects.append(project)
        try save(next)
        return project
    }

    /// ModRequest has already named the package, manifest and storage paths. Never
    /// silently allocate a different name for an incomplete or conflicting Mod.
    private func stagedModPackage(in source: URL) throws -> String? {
        let name = source.lastPathComponent
        let modName = name.range(of: "^mod[0-9a-f]{9}$", options: .regularExpression) != nil && name.utf8.count == 12
        let marker = source.appendingPathComponent(".violet-mod.json")
        let fm = FileManager.default
        guard modName || fm.fileExists(atPath: marker.path) else { return nil }
        // A source file can identify only the matching Mod folder. It grants
        // neither publisher trust nor permission to reclaim an existing package.
        guard modName, let attributes = try? fm.attributesOfItem(atPath: marker.path),
              attributes[.type] as? FileAttributeType == .typeRegular,
              let size = attributes[.size] as? NSNumber, size.intValue <= 64 * 1024,
              let data = try? Data(contentsOf: marker),
              let record = try? JSONDecoder().decode([String: String].self, from: data),
              record["privateDerivative"] == "true", record["package"] == name,
              let original = record["originalPackage"], !original.isEmpty, original != name
        else { throw Failure.invalidPackageName }
        return name
    }

    private func update(id: UUID, change: (inout Project) -> Void) throws {
        guard let index = state.projects.firstIndex(where: { $0.id == id }) else { throw Failure.unknownProject }
        var next = state
        change(&next.projects[index])
        try save(next)
    }

    private func save(_ next: State) throws {
        let data = try JSONEncoder().encode(next)
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        // A second coordinator may have loaded this catalog before a restore.
        // Lock the stable directory, since atomic replacement changes the file inode.
        let fd = open(file.deletingLastPathComponent().path, O_RDONLY | O_DIRECTORY | O_CLOEXEC)
        guard fd >= 0 else { throw Failure.invalidCatalog }
        defer { close(fd) }
        guard flock(fd, LOCK_EX | LOCK_NB) == 0 else { throw Failure.invalidCatalog }
        let current = FileManager.default.fileExists(atPath: file.path) ? try Data(contentsOf: file) : nil
        guard current == loadedBytes else { throw Failure.invalidCatalog }
        try data.write(to: file, options: .atomic)
        loadedBytes = data
        state = next
    }

    private func requireSource(_ folder: URL) throws {
        let source = try Self.canonical(folder).path
        let root = workspaceRoot.path
        guard source == root || source.hasPrefix(root.hasSuffix("/") ? root : root + "/") else { throw Failure.sourceOutsideWorkspace }
    }

    /// Foundation's whole-path resolver may leave a symlink unresolved when its child does not exist yet.
    /// Resolve each component, including dangling links, before checking workspace authority.
    private static func canonical(_ folder: URL, depth: Int = 0) throws -> URL {
        guard folder.isFileURL, depth < 40 else { throw Failure.sourceOutsideWorkspace }
        var result = URL(fileURLWithPath: "/", isDirectory: true)
        for component in folder.pathComponents where component != "/" && component != "." {
            if component == ".." { result.deleteLastPathComponent(); continue }
            result.appendPathComponent(component)
            if let destination = try? FileManager.default.destinationOfSymbolicLink(atPath: result.path) {
                let target = destination.hasPrefix("/") ? URL(fileURLWithPath: destination) :
                    result.deletingLastPathComponent().appendingPathComponent(destination)
                result = try canonical(target, depth: depth + 1)
            }
        }
        return result.standardizedFileURL
    }

    private func checkedTitle(_ title: String) throws -> String {
        let clean = title.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !clean.isEmpty else { throw Failure.invalidTitle }
        return clean
    }

    private static func validPackage(_ name: String) -> Bool {
        name.range(of: "^[a-z0-9_-]{1,12}$", options: .regularExpression) != nil
    }
}
