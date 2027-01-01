import Foundation

/// The same registered-project history is used by typed and voice builder tools.
enum VoiceBuildHistory {
    enum Failure: LocalizedError {
        case managedBuildRequired
        var errorDescription: String? {
            "This authored app needs a verified source checkpoint before installation. For an existing project, call app_source with its exact package or project UUID and edit the returned workingPath. For a new app, keep its source in the current workspace. Call emulator_apps_build with that build workspace and install its returned artifact. A shell ./build alone does not create the required checkpoint."
        }
    }

    static func isVoiceBuilder(caller: String) -> Bool {
        ["emulatorBuilder", "unifiedBuilder"].contains(caller)
    }
    @TaskLocal static var authoring: BuildCardHistory.VoiceWorkspace?

    static func nativeSDKRoots(caller: String, activeWorkspace: URL?, ownFolders: [URL]) -> [URL] {
        if caller == "macChat" { return ownFolders }
        return isVoiceBuilder(caller: caller) ? activeWorkspace.map { [$0] } ?? [] : []
    }

    static func tracksTools(caller: String) -> Bool {
        ["macChat", "emulatorBuilder", "unifiedBuilder"].contains(caller)
    }

    /// Check before an install side effect. Never infer compiled source from
    /// today's files or manufacture a checkpoint after an arbitrary shell build.
    @discardableResult
    static func requireTrackedInstall(_ build: PreviewToolBuild?, package: String, bytes: Data?, bundleSHA256: String? = nil,
                                      support: URL, history: BuildCardHistory, requiresCheckpoint: Bool = false) throws -> Bool {
        let file = support.standardizedFileURL.appendingPathComponent("project-history/catalog.json")
        guard FileManager.default.fileExists(atPath: file.path) else {
            if requiresCheckpoint { throw Failure.managedBuildRequired }
            return false
        }
        guard file.resolvingSymlinksInPath().path == file.path,
              (try FileManager.default.attributesOfItem(atPath: file.path)[.type]) as? FileAttributeType == .typeRegular
        else { throw Failure.managedBuildRequired }
        let catalog = try ProjectCatalog(file: file, workspaceRoot: AgentIsolation.macBuildsDirectory(support: support))
        guard let project = catalog.projects.first(where: { $0.packageName == package }) else {
            if requiresCheckpoint { throw Failure.managedBuildRequired }
            return false
        }
        guard let build, build.projectID == project.id,
              build.verified(package: package, bytes: bytes, bundleSHA256: bundleSHA256, history: history)
        else { throw Failure.managedBuildRequired }
        return true
    }

    static func freshSource(caller: String, workspace: URL, package: String, title: String?) -> BuildCardHistory.FreshSource? {
        guard caller == "emulatorBuilder" || caller == "unifiedBuilder" else { return nil }
        return authoring?.fresh(in: workspace, package: package, title: title)
    }

    /// Inkling reports the successful compiler attempt's exact inputs before
    /// handing off its output. Never infer those inputs from a binary alone.
    static func checkpointLocal(_ snapshot: BuildCardHistory.Snapshot, scope: BuildCardHistory.VoiceWorkspace,
                                title: String, artifact: URL, history: BuildCardHistory,
                                toolchain: @autoclosure () throws -> String) throws -> PreviewToolBuild {
        let fresh = scope.fresh(in: snapshot.root, package: snapshot.package, title: title)
        guard let build = try history.beginToolBuild(workspace: snapshot.root, package: snapshot.package,
                                                     fresh: fresh) else { throw Failure.managedBuildRequired }
        defer { history.cancelToolBuild(build) }
        guard build.inputs.language == snapshot.language,
              build.inputs.files.filter({ $0.key != "Cargo.lock" }) == snapshot.files.filter({ $0.key != "Cargo.lock" })
        else { throw BuildCardHistory.Failure.changedSource }
        let receipt = try history.completeToolBuild(build, artifact: artifact, toolchain: toolchain())
        return PreviewToolBuild(buildID: receipt.buildID, projectID: receipt.projectID, package: receipt.package,
            checkpoint: receipt.checkpoint, artifactSHA256: receipt.artifactSHA256, workspace: snapshot.root, artifact: artifact)
    }

    /// A copied program can have another safe install path, but must have the
    /// exact bytes of the host-issued build result captured by this worker.
    static func recordConfirmedInstall(_ build: PreviewToolBuild?, package: String, bytes: Data,
                                       confirmed: Bool, before: String?, after: String?,
                                       history: BuildCardHistory) throws -> Bool {
        guard confirmed, let build,
              let device = PreviewToolBuild.confirmedTarget(requested: nil, before: before, after: after),
              build.verified(package: package, bytes: bytes, history: history) else { return false }
        try history.recordInstalled(buildID: build.buildID, device: device, artifact: bytes)
        return true
    }
}

private extension PreviewToolBuild {
    func verified(package: String, bytes: Data?, bundleSHA256: String? = nil, history: BuildCardHistory) -> Bool {
        if let bundleSHA256 {
            guard bytes == nil, self.package == package, bundleSHA256 == artifactSHA256 else { return false }
        } else {
            guard matches(package: package, bytes: bytes) else { return false }
        }
        guard let (receipt, _) = history.verifiedReceipt(id: buildID, package: package) else { return false }
        return receipt.projectID == projectID && receipt.checkpoint == checkpoint && receipt.artifactSHA256 == artifactSHA256
    }
}
