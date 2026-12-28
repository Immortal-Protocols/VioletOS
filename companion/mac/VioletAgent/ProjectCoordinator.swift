// The trusted app's bridge between project identity, successful source history,
// and acknowledged installs. No UI, device, network or save-data operations.
import Foundation

final class ProjectCoordinator {
    struct BuildTicket: Equatable {
        let id: UUID
        let projectID: UUID
        let packageName: String
        let language: ProjectCatalog.Language
        let sourceFolder: URL
        let basedOnCheckpoint: String?
    }

    struct StagedRestore {
        let project: ProjectCatalog.Project
        let revision: ProjectHistory.Revision
        let sourceFolder: URL
    }

    enum Failure: Error, Equatable {
        case busy, invalidTicket, staleBuild, artifactMismatch, packageMismatch
        case unknownCheckpoint, unsafeStaging, catalogWriteFailed(checkpoint: String)
    }

    private let catalog: ProjectCatalog
    private let history: ProjectHistory
    private let stagingRoot: URL
    private let lock = NSRecursiveLock()
    private var active: [UUID: BuildTicket] = [:]

    /// stagingRoot must be an app-selected directory in the existing authorized
    /// workspace. It is never a phone save directory or a path chosen by a model.
    init(catalog: ProjectCatalog, history: ProjectHistory, stagingRoot: URL) throws {
        let folder = stagingRoot.standardizedFileURL
        guard folder.isFileURL, folder.resolvingSymlinksInPath().path == folder.path else { throw Failure.unsafeStaging }
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        self.catalog = catalog
        self.history = history
        self.stagingRoot = folder
    }

    var projects: [ProjectCatalog.Project] { synchronized { catalog.projects } }

    func project(id: UUID) -> ProjectCatalog.Project? { synchronized { catalog.project(id: id) } }

    @discardableResult
    func create(title: String, sourceFolder: URL, language: ProjectCatalog.Language = .rust,
                existingPackageName: String? = nil, origin: ProjectCatalog.Origin? = nil,
                trustedUpdateSource: ProjectCatalog.TrustedUpdateSource? = nil) throws -> ProjectCatalog.Project {
        try synchronized {
            try catalog.create(title: title, sourceFolder: sourceFolder, language: language,
                existingPackageName: existingPackageName, origin: origin, trustedUpdateSource: trustedUpdateSource)
        }
    }

    /// Returns the same permanent UUID, package, language and folder for every model.
    func edit(projectID: UUID) throws -> ProjectCatalog.Project {
        try synchronized {
            guard active[projectID] == nil else { throw Failure.busy }
            return try catalog.edit(id: projectID)
        }
    }

    func resolve(explicitID: UUID? = nil, currentID: UUID? = nil, title: String? = nil) -> ProjectCatalog.Resolution {
        synchronized { catalog.resolve(explicitID: explicitID, currentID: currentID, title: title) }
    }

    func rename(projectID: UUID, title: String) throws {
        try synchronized { try catalog.rename(id: projectID, title: title) }
    }

    /// The caller supplies a distinct authorized source folder containing the selected
    /// release's source; no publisher update trust, installs or saves are copied.
    @discardableResult
    func fork(projectID: UUID, title: String, sourceFolder: URL, reservedID: UUID? = nil) throws -> ProjectCatalog.Project {
        try synchronized {
            guard active[projectID] == nil else { throw Failure.busy }
            return try catalog.fork(from: projectID, title: title, sourceFolder: sourceFolder, reservedID: reservedID)
        }
    }

    /// Mod works without Get or installing the publisher's app first.
    @discardableResult
    func fork(title: String, sourceFolder: URL, language: ProjectCatalog.Language,
              origin: ProjectCatalog.Origin, reservedID: UUID? = nil) throws -> ProjectCatalog.Project {
        try synchronized { try catalog.fork(title: title, sourceFolder: sourceFolder, language: language, origin: origin, reservedID: reservedID) }
    }

    @discardableResult
    func duplicate(projectID: UUID, title: String, sourceFolder: URL) throws -> ProjectCatalog.Project {
        try synchronized {
            guard active[projectID] == nil else { throw Failure.busy }
            return try catalog.duplicate(id: projectID, title: title, sourceFolder: sourceFolder)
        }
    }

    /// Take before generation/build starts. Later edits to this project must wait;
    /// independent projects can obtain tickets immediately. The app owns its queue.
    func beginBuild(projectID: UUID) throws -> BuildTicket {
        try synchronized {
            guard active[projectID] == nil else { throw Failure.busy }
            let project = try catalog.edit(id: projectID)
            let ticket = BuildTicket(id: UUID(), projectID: project.id, packageName: project.packageName,
                language: project.language, sourceFolder: project.sourceFolder, basedOnCheckpoint: project.currentCheckpoint)
            active[projectID] = ticket
            return ticket
        }
    }

    /// Call only with the explicit source bytes used by this successful build.
    /// Git is durable first; a failed catalog save returns a recoverable commit ID.
    @discardableResult
    func completeBuild(ticket: BuildTicket, files: [String: Data], metadata: ProjectHistory.Metadata) throws -> ProjectHistory.Revision {
        try synchronized {
            try validate(ticket)
            defer { active.removeValue(forKey: ticket.projectID) }
            let project = try catalog.edit(id: ticket.projectID)
            guard project.currentCheckpoint == ticket.basedOnCheckpoint else { throw Failure.staleBuild }
            let revision = try history.checkpoint(projectID: ticket.projectID, files: files, metadata: metadata, basedOn: ticket.basedOnCheckpoint)
            do { try catalog.recordSuccessfulBuild(id: ticket.projectID, checkpoint: revision.commit) }
            catch { throw Failure.catalogWriteFailed(checkpoint: revision.commit) }
            return revision
        }
    }

    func failBuild(ticket: BuildTicket) throws {
        try synchronized {
            try validate(ticket)
            active.removeValue(forKey: ticket.projectID)
            // In-progress files remain where their author left them; history is unchanged.
        }
    }

    /// For existing serialized success callbacks. Long-running jobs should acquire a
    /// ticket before they start, so a second model cannot edit the same base meanwhile.
    @discardableResult
    func recordSuccessfulBuild(projectID: UUID, files: [String: Data], metadata: ProjectHistory.Metadata) throws -> ProjectHistory.Revision {
        try synchronized {
            let ticket = try beginBuild(projectID: projectID)
            return try completeBuild(ticket: ticket, files: files, metadata: metadata)
        }
    }

    /// Retry only the catalog half of a durable build after a disk-write failure.
    /// An older successful commit cannot silently replace a newer current revision.
    @discardableResult
    func recoverSuccessfulBuild(projectID: UUID, checkpoint requested: String? = nil) throws -> ProjectHistory.Revision {
        try synchronized {
            guard active[projectID] == nil else { throw Failure.busy }
            let project = try catalog.edit(id: projectID)
            let revisions = try history.revisions(projectID: projectID)
            guard let checkpoint = requested ?? revisions.first?.commit,
                  let revision = revisions.first(where: { $0.commit == checkpoint }) else { throw Failure.unknownCheckpoint }
            guard revision.metadata.restoredFrom == nil else { throw Failure.unknownCheckpoint }
            if project.successfulCheckpoints.contains(checkpoint) { return revision }
            guard revisions.first?.commit == checkpoint else { throw Failure.staleBuild }
            do { try catalog.recordSuccessfulBuild(id: projectID, checkpoint: checkpoint) }
            catch { throw Failure.catalogWriteFailed(checkpoint: checkpoint) }
            return revision
        }
    }

    /// A successful build is not an install. Call only after the device acknowledges
    /// this package and artifact; the caller supplies the stable device identity.
    func recordInstalled(projectID: UUID, device: String, packageName: String, checkpoint: String, artifactSHA256: String) throws {
        try synchronized {
            let project = try catalog.edit(id: projectID)
            guard packageName == project.packageName else { throw Failure.packageMismatch }
            guard project.successfulCheckpoints.contains(checkpoint),
                  let revision = try history.revisions(projectID: projectID).first(where: { $0.commit == checkpoint }) else {
                throw Failure.unknownCheckpoint
            }
            guard revision.metadata.artifactSHA256 == artifactSHA256 else { throw Failure.artifactMismatch }
            try catalog.recordInstalled(id: projectID, device: device, checkpoint: checkpoint)
        }
    }

    func revisions(projectID: UUID) throws -> [ProjectHistory.Revision] {
        try synchronized {
            let project = try catalog.edit(id: projectID)
            guard !project.successfulCheckpoints.isEmpty else { return [] }
            return try history.revisions(projectID: projectID).filter { project.containsSource($0.commit) }
        }
    }

    /// A rollback is staged source only: it neither changes currentCheckpoint nor
    /// installs anything. Rebuild it, append the success, back up saves, then install.
    func stageRestore(projectID: UUID, checkpoint: String) throws -> StagedRestore {
        try synchronized {
            guard active[projectID] == nil else { throw Failure.busy }
            let project = try catalog.edit(id: projectID)
            guard project.containsSource(checkpoint) else { throw Failure.unknownCheckpoint }
            guard stagingRoot.resolvingSymlinksInPath().path == stagingRoot.path else { throw Failure.unsafeStaging }
            let destination = stagingRoot.appendingPathComponent(projectID.uuidString.lowercased() + "-" + UUID().uuidString,
                                                                isDirectory: true)
            let revision = try history.restore(projectID: projectID, revision: checkpoint, to: destination)
            return StagedRestore(project: project, revision: revision, sourceFolder: destination)
        }
    }

    /// Prepare a fresh source generation before switching the catalog. The
    /// previous generation stays intact even if an editor still has it open.
    func restoreSource(projectID: UUID, checkpoint: String, expectedCurrent: String,
                       prepare: (ProjectCatalog.Project, URL, UUID) throws -> Void) throws -> ProjectHistory.Revision {
        try synchronized {
            guard active[projectID] == nil else { throw Failure.busy }
            let project = try catalog.edit(id: projectID)
            guard project.currentCheckpoint == expectedCurrent else { throw Failure.staleBuild }
            guard project.containsSource(checkpoint), checkpoint != expectedCurrent else { throw Failure.unknownCheckpoint }
            let generation = UUID()
            let folder = try catalog.restoreDestination(for: project, generation: generation)
            try history.restore(projectID: projectID, revision: checkpoint, to: folder) { pending in
                try prepare(project, pending, generation)
            }
            return try history.appendRestore(projectID: projectID, from: checkpoint, expectedCurrent: expectedCurrent) { revision in
                try catalog.recordSourceRestore(id: projectID, expectedCurrent: expectedCurrent,
                    checkpoint: revision.commit, folder: folder, generation: generation)
            }
        }
    }

    private func validate(_ ticket: BuildTicket) throws {
        guard active[ticket.projectID] == ticket else { throw Failure.invalidTicket }
    }

    private func synchronized<T>(_ action: () throws -> T) rethrows -> T {
        lock.lock(); defer { lock.unlock() }
        return try action()
    }
}

/// The build registry owns serialization, active build leases and editable
/// folder bookkeeping. Keep those details out of the source history UI.
protocol ProjectSourceRestoreAccess {
    func withSourceRestore<T>(projectID: UUID, _ body: (ProjectCoordinator) throws -> T) throws -> T
    func prepareRestoredFolder(project: ProjectCatalog.Project, folder: URL, generation: UUID) throws
}
