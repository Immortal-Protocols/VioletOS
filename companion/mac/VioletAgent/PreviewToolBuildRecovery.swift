import Foundation

extension PreviewToolBuild {
    /// The install attempt may be a retry. Only its original build supplies the bytes.
    static func delivery(card: String, package: String, workspace: URL, artifact: URL?,
                         task: TaskLifecycle.Record, support: URL, history: BuildCardHistory) -> Self? {
        guard task.kind == .install, (task.dependencyAttemptID ?? task.attemptID) == card,
              let artifact, let build = current(card, package: package, workspace: workspace, artifact: artifact,
                                                support: support, history: history),
              task.projectID == build.projectID.uuidString, task.revision == build.checkpoint else { return nil }
        return build
    }

    /// Recover only from the current conversation's own tool card. A title,
    /// package, or matching bytes alone cannot select a build.
    static func recover(cards: [ChatFile.Card], package: String, artifact: URL, support: URL,
                        history: BuildCardHistory) -> Self? {
        let path = artifact.standardizedFileURL.path
        guard let card = cards.last(where: { $0.name == package && $0.built == path }),
              card.brief == "", !card.system, ["built", "installed"].contains(card.stage),
              let folder = card.folder, folder.hasPrefix("/"), path.hasPrefix(folder + "/") else { return nil }
        return current(card.id, package: package, workspace: URL(fileURLWithPath: folder, isDirectory: true),
                       artifact: artifact, support: support, history: history)
    }

    private static func current(_ card: String, package: String, workspace: URL, artifact: URL,
                                support: URL, history: BuildCardHistory) -> Self? {
        guard let id = UUID(uuidString: card),
              let (receipt, project) = history.verifiedReceipt(id: id, support: support, package: package),
              project.currentCheckpoint == receipt.checkpoint else { return nil }
        return Self(buildID: id, projectID: project.id, package: package, checkpoint: receipt.checkpoint,
                    artifactSHA256: receipt.artifactSHA256, workspace: workspace, artifact: artifact)
    }

    /// Bind Preview's retained copy to the original build before crossing the promotion callback.
    func promoting(_ draft: StagedPromotion, bytes: Data?, device: String,
                   origin: HandsetInstallOrigin?) -> HandsetInstallOrigin? {
        guard var origin, origin.phoneKey == device, origin.name == package,
              case let .chat(card, _, _, project, revision) = origin.owner,
              UUID(uuidString: card) == buildID, project == projectID.uuidString, revision == checkpoint,
              let path = draft.artifactPath, matches(package: draft.targetName, bytes: bytes) else { return nil }
        origin.draft = .init(id: draft.id, revision: draft.revision, localSeq: draft.localSeq,
            path: URL(fileURLWithPath: path).resolvingSymlinksInPath().standardizedFileURL.path,
            built: artifact.standardizedFileURL.path, digest: artifactSHA256)
        return origin
    }

    static func sendingPromotion(cards: [ChatFile.Card], confirmation: PromotionService.AppInstallConfirmation,
                                 origin: HandsetInstallOrigin?, support: URL, history: BuildCardHistory) -> UUID? {
        let package = confirmation.name, device = confirmation.phoneKey, digest = confirmation.sha256
        if let draft = origin?.draft {
            guard draft.id == confirmation.id, draft.revision == confirmation.revision,
                  draft.localSeq == confirmation.localSeq, draft.path == confirmation.artifactPath,
                  draft.digest == digest, confirmation.chatOffer == nil else { return nil }
        }
        let built = origin?.draft?.built ?? confirmation.artifactPath
        let candidates = cards.filter {
            $0.name == package && $0.built == built && $0.brief == "" && !$0.system &&
            $0.preview == .installed && $0.handset == .installing
        }
        guard candidates.count == 1, let card = candidates.first, let id = UUID(uuidString: card.id),
              let (receipt, project) = history.verifiedReceipt(id: id, support: support, package: package),
              receipt.artifactSHA256 == digest, project.currentCheckpoint == receipt.checkpoint,
              let task = card.tasks?.first(where: {
                  $0.kind == .install && $0.status == .running && $0.target == device &&
                  ($0.dependencyAttemptID ?? $0.attemptID) == card.id &&
                  $0.projectID == project.id.uuidString && $0.revision == receipt.checkpoint
              }) else { return nil }
        if let origin {
            guard origin.phoneKey == device, origin.name == package,
                  origin.owner == .chat(card: card.id, attempt: task.attemptID, taskOwner: task.owner,
                                        project: project.id.uuidString, revision: receipt.checkpoint) else { return nil }
        }
        return id
    }

    // Persisted timestamps can round on a SQLite round trip. Retry and
    // confirmation must both match the original waiting task and its build.
    static func waitingForOffer(_ key: PromotionService.InstallEvidence.Identity, card value: ChatFile.Card,
                                artifactPath: String) -> Bool {
        guard value.id == key.card, value.name == key.package, !value.system, value.handset == .sent,
              let path = value.built,
              URL(fileURLWithPath: path).resolvingSymlinksInPath().standardizedFileURL.path == artifactPath,
              let tasks = value.tasks,
              let task = tasks.first(where: { $0.kind == .install && $0.target == key.phone }) else { return false }
        return task.attemptID == key.attempt && task.status == .waiting && task.owner == key.owner &&
            task.projectID == key.project && task.revision == key.revision && task.dependency != nil &&
            (task.dependencyAttemptID ?? task.attemptID) == key.card && task.canStart(after: tasks)
    }

    /// A sent card is neither a failed transfer nor an installation. Require
    /// the exact staged attempt, its checked dependency and the current receipt.
    static func recordAcceptedOffer(_ confirmation: PromotionService.AppInstallConfirmation,
                                    current: ChatFile, card: ChatFile.Card, support: URL,
                                    history: BuildCardHistory) -> Bool {
        guard let key = confirmation.chatOffer, key.owner == current.id,
              key.phone == confirmation.phoneKey, !["", "unknown", "preview"].contains(key.phone),
              key.package == confirmation.name else { return false }
        guard waitingForOffer(key, card: card, artifactPath: confirmation.artifactPath),
              let saved = current.cards.first(where: { $0.id == key.card }),
              waitingForOffer(key, card: saved, artifactPath: confirmation.artifactPath),
              let id = UUID(uuidString: key.card),
              let (receipt, project) = history.verifiedReceipt(id: id, support: support, package: key.package),
              receipt.projectID.uuidString == key.project, receipt.checkpoint == key.revision,
              project.currentCheckpoint == key.revision, receipt.artifactSHA256 == confirmation.sha256 else { return false }
        return (try? history.recordInstalled(buildID: id, device: key.phone)) != nil
    }

    /// Delivery retries keep the original build dependency but have a new
    /// attempt ID. Check both identities against the same card in both paths.
    private static func installReceipt(card: ChatFile.Card, task: TaskLifecycle.Record,
                                       support: URL, history: BuildCardHistory)
        -> (BuildCardHistory.Receipt, ProjectCatalog.Project)? {
        let buildAttempt = task.dependencyAttemptID ?? task.attemptID
        guard !card.system, buildAttempt == card.id, let id = UUID(uuidString: buildAttempt),
              task.kind == .install, task.nextStep == .reconcile,
              task.status == .interrupted || task.status == .failed,
              let projectID = task.projectID.flatMap({ UUID(uuidString: $0) }),
              let revision = task.revision, !revision.isEmpty, let dependency = task.dependency,
              card.tasks?.contains(where: {
                  $0.kind == .install && $0.id == task.id && $0.attemptID == task.attemptID &&
                  ($0.dependencyAttemptID ?? $0.attemptID) == buildAttempt &&
                  $0.target == task.target && $0.dependency == dependency && $0.owner == task.owner &&
                  $0.projectID == task.projectID && $0.revision == revision && $0.nextStep == .reconcile
              }) == true,
              card.tasks?.contains(where: {
                  $0.kind == .build && $0.id == dependency && $0.attemptID == buildAttempt &&
                  $0.status == .completed && $0.owner == task.owner &&
                  $0.projectID == task.projectID && $0.revision == revision
              }) == true,
              let (receipt, project) = history.verifiedReceipt(id: id, support: support, package: card.name),
              receipt.projectID == projectID, receipt.checkpoint == revision else { return nil }
        return (receipt, project)
    }

    /// A saved positive installation record can resolve an interrupted delivery.
    /// Missing evidence is never a negative acknowledgment.
    @discardableResult
    static func reconcileInstalled(card: ChatFile.Card, task: inout TaskLifecycle.Record,
                                   previewKey: String?, support: URL, history: BuildCardHistory) -> Bool {
        guard task.target == "preview" || task.target != previewKey,
              let device = task.target == "preview" ? previewKey : task.target,
              !device.isEmpty, device != "unknown", device != "preview",
              let (receipt, project) = installReceipt(card: card, task: task, support: support, history: history),
              project.installedRevisions[device] == receipt.checkpoint else { return false }
        return task.reconcileInstalled(attemptID: task.attemptID, target: task.target, revision: receipt.checkpoint)
    }

    // Clear moves retained cards into a fresh conversation. The original task
    // owner stays on both records. An account switch retains neither card.
    static func transferReceipt(_ entry: UnconfirmedAppInstallTracker.Entry, current: ChatFile,
                                task: TaskLifecycle.Record, support: URL, history: BuildCardHistory) -> BuildCardHistory.Receipt? {
        guard case let .chat(cardID, attempt, taskOwner, project, revision)? = entry.confirmedOwner,
              let card = current.cards.first(where: { $0.id == cardID }),
              card.name == entry.name, card.handset == .failed, task.owner == taskOwner,
              task.attemptID == attempt, task.projectID == project, task.revision == revision,
              task.target == entry.phoneKey, !["", "unknown", "preview"].contains(task.target),
              let (receipt, _) = installReceipt(card: card, task: task, support: support, history: history),
              receipt.artifactSHA256 == entry.artifactSHA256 else { return nil }
        return receipt
    }

    static func reconcileLateInstall(_ entry: UnconfirmedAppInstallTracker.Entry, current: ChatFile,
                                     task: inout TaskLifecycle.Record, support: URL, history: BuildCardHistory) -> Bool {
        guard let receipt = transferReceipt(entry, current: current, task: task,
                                            support: support, history: history) else { return false }
        var completed = task
        guard completed.reconcileInstalled(attemptID: task.attemptID, target: entry.phoneKey, revision: receipt.checkpoint),
              (try? history.recordInstalled(buildID: receipt.buildID, device: entry.phoneKey)) != nil else { return false }
        task = completed
        return true
    }
}
