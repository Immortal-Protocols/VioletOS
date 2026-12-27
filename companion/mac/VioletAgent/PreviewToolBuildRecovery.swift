import Foundation

extension PreviewToolBuild {
    /// The install attempt may be a retry. Only its original build supplies the bytes.
    static func delivery(card: String, package: String, workspace: URL, artifact: URL?,
                         task: TaskLifecycle.Record, support: URL, history: BuildCardHistory) -> Self? {
        guard task.kind == .install, (task.dependencyAttemptID ?? task.attemptID) == card,
              let artifact, let id = UUID(uuidString: card),
              let (receipt, project) = verifiedReceipt(id: id, package: package, support: support, history: history),
              task.projectID == project.id.uuidString, task.revision == receipt.checkpoint,
              project.currentCheckpoint == receipt.checkpoint else { return nil }
        return Self(buildID: id, projectID: project.id, package: package, checkpoint: receipt.checkpoint,
                    artifactSHA256: receipt.artifactSHA256, workspace: workspace, artifact: artifact)
    }

    /// Recover only from the current conversation's own tool card. A title,
    /// package, or matching bytes alone cannot select a build.
    static func recover(cards: [ChatFile.Card], package: String, artifact: URL, support: URL,
                        history: BuildCardHistory) -> Self? {
        let path = artifact.standardizedFileURL.path
        guard let card = cards.last(where: { $0.name == package && $0.built == path }),
              card.brief == "", !card.system, ["built", "installed"].contains(card.stage),
              let id = UUID(uuidString: card.id), let folder = card.folder,
              folder.hasPrefix("/"), path.hasPrefix(folder + "/"),
              let (receipt, project) = verifiedReceipt(id: id, package: package, support: support, history: history),
              project.currentCheckpoint == receipt.checkpoint else { return nil }
        return Self(buildID: id, projectID: project.id, package: package, checkpoint: receipt.checkpoint,
                    artifactSHA256: receipt.artifactSHA256, workspace: URL(fileURLWithPath: folder, isDirectory: true),
                    artifact: artifact)
    }

    /// The staged draft sends a binary without its original tool result.
    /// Pin only the live chat delivery that owns this exact Preview artifact.
    static func sendingPromotion(cards: [ChatFile.Card], package: String, artifactPath: String,
                                 digest: String, device: String, origin: HandsetInstallOrigin?,
                                 support: URL, history: BuildCardHistory) -> UUID? {
        let candidates = cards.filter {
            $0.name == package && $0.built == artifactPath && $0.brief == "" && !$0.system &&
            $0.preview == .installed && $0.handset == .installing
        }
        guard candidates.count == 1, let card = candidates.first, let id = UUID(uuidString: card.id),
              let (receipt, project) = verifiedReceipt(id: id, package: package, support: support, history: history),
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

    /// A sent card is neither a failed transfer nor an installation. Require
    /// the exact staged attempt, its checked dependency and the current receipt.
    static func recordAcceptedOffer(_ confirmation: PromotionService.AppInstallConfirmation,
                                    current: ChatFile, card: ChatFile.Card, support: URL,
                                    history: BuildCardHistory) -> Bool {
        guard let key = confirmation.chatOffer, key.owner == current.id,
              key.phone == confirmation.phoneKey, !["", "unknown", "preview"].contains(key.phone),
              key.package == confirmation.name else { return false }
        // Persisted timestamps can round on a SQLite round trip. Compare the
        // attempt identities and dependencies of both copies, not timestamps.
        func waiting(_ value: ChatFile.Card) -> Bool {
            guard value.id == key.card, value.name == key.package, !value.system, value.handset == .sent,
                  let path = value.built,
                  URL(fileURLWithPath: path).resolvingSymlinksInPath().standardizedFileURL.path == confirmation.artifactPath,
                  let tasks = value.tasks,
                  let task = tasks.first(where: { $0.kind == .install && $0.target == key.phone }) else { return false }
            return task.attemptID == key.attempt && task.status == .waiting && task.owner == key.owner &&
                task.projectID == key.project && task.revision == key.revision && task.dependency != nil &&
                (task.dependencyAttemptID ?? task.attemptID) == key.card && task.canStart(after: tasks)
        }
        guard waiting(card), let saved = current.cards.first(where: { $0.id == key.card }), waiting(saved),
              let id = UUID(uuidString: key.card),
              let (receipt, project) = verifiedReceipt(id: id, package: key.package, support: support, history: history),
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
              let (receipt, project) = verifiedReceipt(id: id, package: card.name, support: support, history: history),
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

    private static func verifiedReceipt(id: UUID, package: String, support: URL, history: BuildCardHistory)
        -> (BuildCardHistory.Receipt, ProjectCatalog.Project)? {
        guard history.hasReceipt(buildID: id) else { return nil }
        // hasReceipt checks private path ownership. The receipt, not the chat,
        // supplies the digest. The installer still checks the exact payload.
        let file = support.appendingPathComponent("project-history/builds/" + id.uuidString.lowercased() + ".json")
        guard file.resolvingSymlinksInPath().path == file.standardizedFileURL.path,
              let attributes = try? FileManager.default.attributesOfItem(atPath: file.path),
              attributes[.type] as? FileAttributeType == .typeRegular,
              let size = attributes[.size] as? NSNumber, size.intValue <= 16384,
              let data = try? Data(contentsOf: file),
              let receipt = try? JSONDecoder().decode(BuildCardHistory.Receipt.self, from: data),
              receipt.buildID == id, receipt.package == package,
              let project = try? history.projectForBuild(buildID: id),
              project.id == receipt.projectID, project.packageName == package,
              project.successfulCheckpoints.contains(receipt.checkpoint) else { return nil }
        return (receipt, project)
    }
}
