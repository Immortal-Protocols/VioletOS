import Foundation

/// Synchronous disk work. The caller should run this away from the main actor.
/// No build, install, launch or saved-data dependency belongs in this path.
struct ProjectSourceRestore {
    struct Version: Equatable {
        let checkpoint: String
        let createdAt: Date
        let restoredFrom: String?

        init(checkpoint: String, createdAt: Date, restoredFrom: String? = nil) {
            self.checkpoint = checkpoint
            self.createdAt = createdAt
            self.restoredFrom = restoredFrom
        }

        init(_ revision: ProjectHistory.Revision) {
            checkpoint = revision.commit
            createdAt = revision.metadata.createdAt
            restoredFrom = revision.metadata.restoredFrom
        }
    }

    struct Versions: Equatable {
        let projectID: UUID
        let package: String
        let title: String
        let currentCheckpoint: String
        let versions: [Version]
    }

    enum Failure: LocalizedError {
        case unavailable, stale, invalidSelection
        var errorDescription: String? {
            switch self {
            case .unavailable: return "This project has no available source history."
            case .stale: return "The current version changed. Refresh the history and select a version again."
            case .invalidSelection: return "Choose a previous version from this project."
            }
        }
    }

    let history: any ProjectSourceRestoreAccess

    func versions(projectID: UUID) throws -> Versions {
        try history.withSourceRestore(projectID: projectID) { coordinator in
            try list(projectID, coordinator)
        }
    }

    func restore(projectID: UUID, checkpoint: String, expectedCurrent: String) throws -> Versions {
        try history.withSourceRestore(projectID: projectID) { coordinator in
            let before = try list(projectID, coordinator)
            guard before.currentCheckpoint == expectedCurrent else { throw Failure.stale }
            guard checkpoint != expectedCurrent, before.versions.contains(where: { $0.checkpoint == checkpoint })
            else { throw Failure.invalidSelection }
            let revision = try coordinator.restoreSource(projectID: projectID, checkpoint: checkpoint,
                expectedCurrent: expectedCurrent, prepare: history.prepareRestoredFolder)
            // Once published, no fallible refresh can make a completed restore
            // appear to have failed or invite a duplicate retry.
            return Versions(projectID: projectID, package: before.package, title: before.title,
                currentCheckpoint: revision.commit, versions: [Version(revision)] + before.versions)
        }
    }

    private func list(_ id: UUID, _ coordinator: ProjectCoordinator) throws -> Versions {
        guard let project = coordinator.project(id: id), let current = project.currentCheckpoint
        else { throw Failure.unavailable }
        let rows = try coordinator.revisions(projectID: id).map(Version.init)
        guard rows.first?.checkpoint == current else { throw Failure.stale }
        return Versions(projectID: id, package: project.packageName, title: project.title,
                        currentCheckpoint: current, versions: rows)
    }
}
