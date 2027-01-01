import Foundation

/// A successful direct tool build survives quitting before the separate install call.
@main enum PreviewToolBuildRecoveryHost {
    enum Failure: Error { case unexpected(String) }
    static func main() throws {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent(UUID().uuidString)
        defer { try? fm.removeItem(at: root) }
        let workspace = root.appendingPathComponent("mac-builds")
        let scratch = root.appendingPathComponent("scratch")
        for folder in [workspace, scratch] { try fm.createDirectory(at: folder, withIntermediateDirectories: true) }
        func history() -> BuildCardHistory {
            BuildCardHistory(support: root, workspace: workspace, gitExecutable: URL(fileURLWithPath: "/usr/bin/git"))
        }
        let name = "aspen", first = UUID(), bytes = Data("version two".utf8)
        let original = try history().prepare(buildID: first, title: "Aspen", proposedPackage: name, language: .python)
        let source = BuildCardSource(language: .python, package: name)
        let folder = workspace.appendingPathComponent("initial")
        try source.write("count = 1", title: "Aspen", caps: [], in: folder)
        let binary = folder.appendingPathComponent("binary")
        try Data("first".utf8).write(to: binary)
        let start = try history().record(buildID: first, title: "Aspen", snapshot: BuildCardHistory.capture(source, in: folder),
                                         artifact: binary, toolchain: "test")
        try history().recordInstalled(buildID: first, device: "preview-device")
        guard let edit = try history().nativeSource(identity: original.id.uuidString, editableRoot: scratch) else {
            throw Failure.unexpected("source")
        }
        try Data("count = 3".utf8).write(to: edit.workspace.appendingPathComponent(source.entry))
        guard let tool = try history().beginToolBuild(workspace: edit.workspace, package: name) else {
            throw Failure.unexpected("allocation")
        }
        let artifact = edit.workspace.appendingPathComponent("binary")
        try bytes.write(to: artifact)
        let receipt = try history().completeToolBuild(tool, artifact: artifact, toolchain: "test")
        do {
            let store = ChatStore(folder: root)
            guard let chat = store.currentID else { throw Failure.unexpected("conversation") }
            let card = ChatFile.Card(id: tool.id.uuidString, title: "Aspen", name: name, stage: "built",
                                     at: Date(), folder: edit.workspace.path, built: artifact.path, brief: "")
            store.setCards([card], chat: chat)
            guard store.persistenceError == nil else { throw Failure.unexpected("card storage") }
        }
        let reopened = ChatStore(folder: root), disk = history()
        let cards = reopened.current?.cards ?? []
        func recover(_ records: [ChatFile.Card]) -> PreviewToolBuild? {
            PreviewToolBuild.recover(cards: records, package: name, artifact: artifact, support: root, history: disk)
        }
        guard cards.count == 1, let output = recover(cards), output.buildID == receipt.buildID,
              output.projectID == original.id, output.checkpoint == receipt.checkpoint,
              try disk.projectForBuild(buildID: tool.id).installedRevisions["preview-device"] == start.checkpoint,
              !output.matches(package: name, file: artifact, binary: Data("replaced".utf8)),
              output.matches(package: name, file: artifact, binary: bytes) else { throw Failure.unexpected("restart identity") }
        var wrong = cards[0]
        wrong.id = first.uuidString
        guard recover([]) == nil, recover([wrong]) == nil else { throw Failure.unexpected("stale identity") }
        wrong = cards[0]
        wrong.built = binary.path
        guard recover([wrong]) == nil else { throw Failure.unexpected("wrong output") }
        // Use an exactly representable timestamp across SQLite's Unix epoch conversion.
        let stamp = Date(timeIntervalSince1970: 1_800_000_000)
        guard let current = reopened.currentID else { throw Failure.unexpected("reopened conversation") }
        let attempt = output.buildID.uuidString
        let build = TaskLifecycle.Record(id: attempt, attemptID: attempt, kind: .build, owner: current,
            provider: "test", projectID: original.id.uuidString, revision: output.checkpoint, target: "mac",
            status: .completed, nextStep: .none, updated: stamp)
        func interrupted(_ id: String, target: String = "preview") -> TaskLifecycle.Record {
            TaskLifecycle.Record(id: id + "/install", attemptID: id, kind: .install, owner: current,
                provider: "test", projectID: original.id.uuidString, revision: output.checkpoint, target: target,
                dependency: build.id, status: .running, nextStep: .wait).interrupted(at: stamp)
        }
        var uncertain = cards[0]
        uncertain.tasks = [build, interrupted(attempt)]
        uncertain.stage = "failed"
        uncertain.preview = .failed
        reopened.setCards([uncertain], chat: current)
        let restarted = ChatStore(folder: root)
        guard let persisted = restarted.current?.cards.first, persisted.tasks == uncertain.tasks else {
            throw Failure.unexpected("pending attempt not saved")
        }
        func reconcile(_ task: inout TaskLifecycle.Record, key: String?) -> Bool {
            PreviewToolBuild.reconcileInstalled(card: persisted, task: &task, previewKey: key, support: root, history: disk)
        }
        var pending = persisted.tasks![1]
        let before = pending
        guard !reconcile(&pending, key: "preview-device"), pending == before, !pending.canRetry else {
            throw Failure.unexpected("older installed version cannot resolve this attempt")
        }
        try disk.recordInstalled(buildID: output.buildID, device: "preview-device")
        // A direct tool edit can travel via the staged Preview draft, without
        // a sourceBuild parameter on the physical installer.
        let device = "promotion-phone"
        let mirror = root.appendingPathComponent("phones/\(device)/workspace")
        try source.write("count = 1", title: "Aspen", caps: [], in: mirror)
        try disk.recordInstalled(buildID: first, device: device)
        var sending = cards[0]
        sending.stage = "installing"
        sending.preview = .installed
        sending.handset = .installing
        sending.tasks = [build, TaskLifecycle.Record(id: attempt + "/install", attemptID: attempt, kind: .install,
            owner: current, provider: "test", projectID: original.id.uuidString, revision: output.checkpoint,
            target: device, dependency: build.id, status: .running, nextStep: .wait)]
        func pin(_ candidates: [ChatFile.Card], _ phone: String, _ hash: String, _ origin: HandsetInstallOrigin? = nil) -> UUID? {
            let confirmation = PromotionService.AppInstallConfirmation(id: "legacy", revision: 1, localSeq: 1,
                name: name, phoneKey: phone, artifactPath: artifact.path, bytes: bytes.count, sha256: hash)
            return PreviewToolBuild.sendingPromotion(cards: candidates, confirmation: confirmation,
                origin: origin, support: root, history: disk)
        }
        let digest = receipt.artifactSHA256
        let delivery = sending.tasks![1]
        guard PreviewToolBuild.delivery(card: attempt, package: name, workspace: edit.workspace, artifact: artifact,
                  task: delivery, support: root, history: disk) == output,
              PreviewToolBuild.delivery(card: first.uuidString, package: name, workspace: edit.workspace, artifact: artifact,
                  task: delivery, support: root, history: disk) == nil,
              !output.matches(package: name, bytes: Data("newer same-package draft".utf8))
        else { throw Failure.unexpected("card and managed delivery must agree on the exact build") }
        // The same build can succeed in Preview while the first phone offer
        // disappears. A resend needs a new approval, not a prior phone receipt.
        for scenario in ["normal", "dismissed", "failed"] {
            let phone = "approval-phone-" + scenario
            let key = PromotionService.InstallEvidence.Identity(card: attempt, attempt: attempt, owner: current,
                project: original.id.uuidString, revision: output.checkpoint, package: name, phone: phone)
            let service = PromotionService(supportDirectory: root.appendingPathComponent(scenario))
            let item = service.stage(kind: .app, targetName: name, title: "Aspen", summary: "App",
                                     artifactPath: artifact.path, chatOffer: key)
            service.sendPhoneJSON = { _, _ in true }
            let offer = try service.offerToPhone(id: item.id, phoneKey: phone, macName: "Mac", isPhoneOnline: true)
            var awaiting = cards[0]
            awaiting.asked = phone
            awaiting.handset = .sent
            awaiting.stage = "waiting"
            let install = TaskLifecycle.Record(id: attempt + "/phone", attemptID: attempt, kind: .install,
                owner: current, provider: build.provider, projectID: key.project, revision: key.revision,
                target: phone, dependency: build.id, status: .waiting, nextStep: .install)
            awaiting.tasks = [build, install]
            func capture(_ snapshot: StagedPromotion) -> PromotionService.AppInstallConfirmation? {
                PromotionService.$acceptedOffer.withValue(snapshot) {
                    service.appInstallConfirmation(phoneKey: phone, name: name, data: bytes)
                }
            }
            guard offer.state == .offered, capture(offer) == nil,
                  try JSONDecoder().decode(StagedPromotion.self, from: JSONEncoder().encode(offer)).chatOffer == key
            else { throw Failure.unexpected("unaccepted offer or lost owner") }
            var sends = 0
            var ack: PromotionService.AppInstallConfirmation?
            service.onExecuteAcceptedOffer = { snapshot, _, _, done in
                sends += 1
                var other = snapshot
                other.localSeq += 1
                guard capture(other) == nil, let exact = capture(snapshot),
                      !service.reconcileConfirmedAppInstall(exact, phoneKey: "wrong"),
                      service.reconcileConfirmedAppInstall(exact, phoneKey: phone),
                      !service.reconcileConfirmedAppInstall(exact, phoneKey: phone) else { return done(false, "identity") }
                ack = exact
                done(true, "installed")
            }
            var activeID = item.id
            if scenario != "normal" {
                restarted.setCards([awaiting], chat: current)
                guard let saved = ChatStore(folder: root).current else { throw Failure.unexpected("missing card") }
                if scenario == "dismissed" {
                    service.handlePhoneMessage(["t": "dismiss_offer", "offer_id": item.id], fromPhoneKey: phone)
                } else {
                    service.markFailed(id: item.id, error: "transfer stopped")
                }
                let reopenedOffers = PromotionService(supportDirectory: root.appendingPathComponent(scenario))
                guard reopenedOffers.pendingAppOffer(package: name, phone: phone, chat: saved)?.id == item.id,
                      let ended = service.pendingAppOffer(package: name, phone: phone, chat: saved),
                      service.pendingAppOffer(package: name, phone: "elsewhere", chat: saved) == nil
                else { throw Failure.unexpected("missing or misdirected retry") }
                func retry() throws -> StagedPromotion {
                    try service.retryFirstOffer(ended, phone: phone, chat: saved, history: disk, support: root)
                }
                try Data("different build".utf8).write(to: artifact)
                guard (try? retry()) == nil else { throw Failure.unexpected("changed artifact") }
                try bytes.write(to: artifact)
                let fresh = try retry()
                let resent = try service.offerToPhone(id: fresh.id, phoneKey: phone, macName: "Mac", isPhoneOnline: true)
                service.handlePhoneMessage(["t": "accept_offer", "offer_id": item.id], fromPhoneKey: phone)
                guard fresh.id != item.id, resent.state == .offered, resent.chatOffer == key,
                      sends == 0, (try? retry()) == nil,
                      try disk.projectForBuild(buildID: tool.id).installedRevisions[phone] == nil
                else { throw Failure.unexpected("resend must wait for its own approval") }
                activeID = fresh.id
            }
            for target in ["wrong", phone, phone] {
                service.handlePhoneMessage(["t": "accept_offer", "offer_id": activeID], fromPhoneKey: target)
            }
            guard sends == 1, let ack, ack.chatOffer == key else { throw Failure.unexpected("one exact acceptance") }
            restarted.setCards([awaiting], chat: current)
            guard let chat = ChatStore(folder: root).current, chat.cards.first?.handset == .sent else {
                throw Failure.unexpected("waiting offer did not survive reload")
            }
            func record(_ confirmation: PromotionService.AppInstallConfirmation, _ card: ChatFile.Card) -> Bool {
                PreviewToolBuild.recordAcceptedOffer(confirmation, current: chat, card: card,
                                                     support: root, history: disk)
            }
            var missing = ack
            missing.chatOffer = nil
            var wrongAttempt = ack
            wrongAttempt.chatOffer = .init(card: key.card, attempt: "old", owner: current, project: key.project,
                                            revision: key.revision, package: key.package, phone: phone)
            var wrongOwner = ack
            wrongOwner.chatOffer = .init(card: key.card, attempt: attempt, owner: "other", project: key.project,
                                           revision: key.revision, package: name, phone: phone)
            var stale = ack
            stale.chatOffer = .init(card: key.card, attempt: attempt, owner: current, project: key.project,
                                    revision: start.checkpoint, package: name, phone: phone)
            let wrongBytes = PromotionService.AppInstallConfirmation(id: ack.id, revision: ack.revision,
                localSeq: ack.localSeq, name: name, phoneKey: phone, artifactPath: ack.artifactPath,
                bytes: ack.bytes, sha256: start.artifactSHA256, chatOffer: key)
            var wrongFile = awaiting
            wrongFile.built = binary.path
            var broken = awaiting
            broken.tasks = [install]
            guard !record(missing, awaiting), !record(wrongAttempt, awaiting), !record(wrongOwner, awaiting),
                  !record(ack, wrongFile), !record(ack, broken), !record(stale, awaiting), !record(wrongBytes, awaiting),
                  try disk.projectForBuild(buildID: tool.id).installedRevisions[phone] == nil,
                  record(ack, awaiting),
                  try disk.projectForBuild(buildID: tool.id).installedRevisions[phone] == receipt.checkpoint
            else { throw Failure.unexpected("accepted offer crossed identity or missed installation") }
            awaiting.handset = .installed
            guard !record(ack, awaiting) else { throw Failure.unexpected("duplicate acceptance") }
        }
        let retained = root.appendingPathComponent("preview/.violet-installed-python/aspen/revision/installed.py")
        try FileManager.default.createDirectory(at: retained.deletingLastPathComponent(), withIntermediateDirectories: true)
        try bytes.write(to: retained)
        let drafts = PromotionService(supportDirectory: root.appendingPathComponent("direct"))
        let staged = drafts.stage(kind: .app, targetName: name, title: "Aspen", summary: "App", artifactPath: retained.path)
        let sender = HandsetInstallOrigin(phoneKey: device, name: name,
            owner: .chat(card: attempt, attempt: attempt, taskOwner: current, project: original.id.uuidString, revision: output.checkpoint))
        guard drafts.appInstallConfirmation(phoneKey: device, name: name, data: Data("different".utf8)) == nil,
              let draft = drafts.appInstallConfirmation(phoneKey: device, name: name, data: bytes),
              draft.artifactPath != artifact.path else { throw Failure.unexpected("retained draft bytes") }
        let otherProject = HandsetInstallOrigin(phoneKey: device, name: name,
            owner: .chat(card: attempt, attempt: attempt, taskOwner: current, project: UUID().uuidString, revision: output.checkpoint))
        guard let checked = output.promoting(staged, bytes: bytes, device: device, origin: sender),
              output.promoting(staged, bytes: Data("wrong".utf8), device: device, origin: sender) == nil,
              output.promoting(staged, bytes: bytes, device: "other", origin: sender) == nil,
              output.promoting(staged, bytes: bytes, device: device, origin: otherProject) == nil,
              output.promoting(staged, bytes: bytes, device: device, origin: nil) == nil else {
            throw Failure.unexpected("only the checked build and target can bind the retained copy")
        }
        func retainedPin(_ confirmation: PromotionService.AppInstallConfirmation, _ origin: HandsetInstallOrigin?) -> UUID? {
            PreviewToolBuild.sendingPromotion(cards: [sending], confirmation: confirmation, origin: origin,
                support: root, history: disk)
        }
        let otherPhone = drafts.appInstallConfirmation(phoneKey: "other", name: name, data: bytes)
        try Data("changed".utf8).write(to: retained)
        guard drafts.appInstallConfirmation(phoneKey: device, name: name, data: bytes) == nil,
              let changedDraft = drafts.appInstallConfirmation(phoneKey: device, name: name, data: Data("changed".utf8)),
              retainedPin(changedDraft, checked) == nil, let otherPhone, retainedPin(otherPhone, checked) == nil,
              retainedPin(draft, nil) == nil, retainedPin(draft, sender) == nil else {
            throw Failure.unexpected("retained file, phone, or owner changed")
        }
        try bytes.write(to: retained)
        var retainedBuildID: UUID?
        drafts.onExecuteAcceptedOffer = { snapshot, phone, _, done in
            guard snapshot.state == .promoting,
                  let actual = drafts.appInstallConfirmation(phoneKey: phone, name: name, data: bytes) else {
                return done(false, "missing transfer")
            }
            retainedBuildID = retainedPin(actual, HandsetInstallOrigin.current)
            done(retainedBuildID != nil, "")
        }
        HandsetInstallOrigin.$current.withValue(checked) {
            drafts.executeAcceptedOffer(id: staged.id, phoneKey: device, targetArch: "aarch64") { _, _ in }
        }
        let foreign = HandsetInstallOrigin(phoneKey: device, name: name,
            owner: .chat(card: attempt, attempt: "unrelated", taskOwner: current, project: original.id.uuidString, revision: output.checkpoint))
        guard pin([sending], device, "wrong") == nil, pin([sending], "other", digest) == nil,
              pin([sending], device, digest, foreign) == nil, pin([sending, sending], device, digest) == nil,
              pin(cards, device, digest) == nil,
              pin([sending], device, digest) == output.buildID,
              let pinned = retainedBuildID, pinned == output.buildID,
              try disk.projectForBuild(buildID: first).installedRevisions[device] == start.checkpoint,
              try disk.recordPromotedInstall(buildID: pinned, digest: digest, device: device) else {
            throw Failure.unexpected("exact pending draft only, no write before ACK")
        }
        guard try history().projectForBuild(buildID: first).installedRevisions[device] == receipt.checkpoint,
              try Data(contentsOf: mirror.appendingPathComponent(source.entry)) == Data("count = 3".utf8) else {
            throw Failure.unexpected("confirmed promotion left old handset revision or workspace")
        }
        let dirty = root.appendingPathComponent("phones/dirty/workspace")
        try source.write("unsaved edit", title: "Aspen", caps: [], in: dirty)
        try disk.recordInstalled(buildID: first, device: "dirty")
        guard try !disk.recordPromotedInstall(buildID: pinned, digest: digest, device: "dirty"),
              try Data(contentsOf: dirty.appendingPathComponent(source.entry)) == Data("unsaved edit".utf8),
              try disk.projectForBuild(buildID: first).installedRevisions["dirty"] == receipt.checkpoint else {
            throw Failure.unexpected("preserve edits while recording the actual installation")
        }
        var different = interrupted(UUID().uuidString)
        var redirected = interrupted(attempt, target: "preview-device")
        guard !reconcile(&redirected, key: "preview-device") else { throw Failure.unexpected("redirected task") }
        guard !reconcile(&different, key: "preview-device"), !different.canRetry,
              !reconcile(&pending, key: nil), !reconcile(&pending, key: "other"), pending == before,
              reconcile(&pending, key: "preview-device"), pending.status == .completed,
              pending.nextStep == .none, !pending.canRetry, !pending.canStart(after: [build]) else {
            throw Failure.unexpected("only an exact receipt completes the interrupted task without dispatch")
        }
        guard try history().projectForBuild(buildID: first).installedRevisions["preview-device"] == receipt.checkpoint else {
            throw Failure.unexpected("install pointer")
        }
        // Two failed deliveries can have the same package, phone, project and
        // bytes. A late receipt still belongs to just one delivery attempt.
        let phone = "handset"
        var a = interrupted(attempt, target: phone)
        var negative = a
        guard negative.reconcileNotInstalled(attemptID: attempt, target: phone, revision: output.checkpoint),
              var retry = negative.retry(attemptID: UUID().uuidString),
              retry.transition(to: .failed, nextStep: .reconcile) else { throw Failure.unexpected("retry") }
        func transfer(_ owner: HandsetInstallOrigin.Owner) -> UnconfirmedAppInstallTracker.Entry {
            let origin = HandsetInstallOrigin(phoneKey: phone, name: name, owner: owner)
            return .init(request: origin.request, phoneKey: phone, name: name, title: "Aspen",
                         bytes: bytes.count, storedSize: UInt64(bytes.count), storedSha256: output.artifactSHA256,
                         origin: origin, artifactSHA256: output.artifactSHA256)
        }
        func chatTransfer(_ delivery: String, owner: String = current) -> UnconfirmedAppInstallTracker.Entry {
            transfer(.chat(card: attempt, attempt: delivery, taskOwner: owner,
                           project: original.id.uuidString, revision: output.checkpoint))
        }
        var tracker = UnconfirmedAppInstallTracker()
        let sent = chatTransfer(attempt)
        tracker.recordUnconfirmed(sent)
        guard tracker.reconcileReceipt(phoneKey: "other", name: name, request: sent.request, ok: true) == nil,
              let late = tracker.reconcileReceipt(phoneKey: phone, name: name, request: sent.request, ok: true),
              tracker.reconcileReceipt(phoneKey: phone, name: name, request: sent.request, ok: true) == nil else {
            throw Failure.unexpected("request receipt")
        }
        func accept(_ proof: UnconfirmedAppInstallTracker.Entry, _ task: inout TaskLifecycle.Record,
                    cardID: String = attempt) -> Bool {
            var card = uncertain
            card.id = cardID
            card.handset = .failed
            card.tasks = [build, task]
            guard var timeline = reopened.current else { return false }
            timeline.cards = [card]
            return PreviewToolBuild.reconcileLateInstall(proof, current: timeline, task: &task, support: root, history: disk)
        }
        var changed = late
        changed.artifactSHA256 = String(repeating: "0", count: 64)
        var mismatched = late
        mismatched.origin = chatTransfer(attempt).origin
        var missing = late
        missing.origin = nil
        var otherRevision = a
        _ = otherRevision.bind(projectID: original.id.uuidString, revision: start.checkpoint)
        let beforeRetry = retry
        guard !accept(late, &retry), retry == beforeRetry, !accept(late, &negative),
              !accept(late, &otherRevision), !accept(late, &a, cardID: first.uuidString),
              !accept(changed, &a), !accept(mismatched, &a), !accept(missing, &a),
              try disk.projectForBuild(buildID: tool.id).installedRevisions[phone] == nil,
              accept(late, &a), a.status == .completed, !accept(late, &a),
              try disk.projectForBuild(buildID: tool.id).installedRevisions[phone] == output.checkpoint,
              accept(chatTransfer(retry.attemptID), &retry), retry.status == .completed else {
            throw Failure.unexpected("late receipt crossed delivery, revision or artifact boundary")
        }
        let secondary = transfer(.secondary(task: 1, card: "worker-A"))
        let reused = transfer(.secondary(task: 1, card: "worker-A"))
        guard secondary.matchesSecondary(secondary.origin, cardID: "worker-A"),
              !secondary.matchesSecondary(reused.origin, cardID: "worker-A"),
              !secondary.matchesSecondary(secondary.origin, cardID: "worker-B"),
              !secondary.matchesSecondary(transfer(.secondary(task: 2, card: "worker-B")).origin, cardID: "worker-B") else {
            throw Failure.unexpected("late secondary receipt crossed tasks")
        }
        var retryCard = uncertain
        retryCard.tasks = [build, beforeRetry]
        retryCard.handset = .failed
        restarted.setCards([retryCard], chat: current)
        let retryStore = ChatStore(folder: root)
        guard let restoredCard = retryStore.current?.cards.first, var restored = restoredCard.tasks?.last,
              restored.attemptID != restoredCard.id, restored.dependencyAttemptID == restoredCard.id else {
            throw Failure.unexpected("retry lost original build after restart")
        }
        var stale = interrupted(attempt, target: phone)
        guard !PreviewToolBuild.reconcileInstalled(card: restoredCard, task: &stale, previewKey: nil,
                                                  support: root, history: disk),
              PreviewToolBuild.reconcileInstalled(card: restoredCard, task: &restored, previewKey: nil,
                                                 support: root, history: disk),
              restored.status == .completed, restored.attemptID == retry.attemptID, !restored.canRetry else {
            throw Failure.unexpected("same card must recover only the saved retry")
        }
        var installed = persisted
        installed.tasks = [build, pending]
        installed.preview = .installed
        installed.stage = "installed"
        retryStore.setCards([installed], chat: current)
        let saved = ChatStore(folder: root)
        // A Unix epoch round trip can shift a Date by a fraction of a microsecond.
        var expected = before
        guard saved.current?.cards.count == 1, let stored = saved.current?.cards.first?.tasks,
              let timestamp = stored.last?.updated, abs(timestamp.timeIntervalSince(pending.updated)) < 0.000001,
              expected.reconcileInstalled(attemptID: attempt, target: "preview", revision: output.checkpoint, at: timestamp),
              stored == [build, expected], recover(saved.current?.cards ?? []) == output else {
            throw Failure.unexpected("same card after install")
        }
        // Clear rotates the conversation and keeps the card. Signing into a
        // different account rotates the conversation and drops the card.
        let inFlight = chatTransfer(beforeRetry.attemptID)
        saved.setCards([retryCard], chat: current)
        saved.deleteCurrent()
        guard let cleared = saved.current, cleared.id != current,
              var retained = cleared.cards.first?.tasks?.last, retained.owner == current,
              !PreviewToolBuild.reconcileLateInstall(chatTransfer(retained.attemptID, owner: cleared.id),
                  current: cleared, task: &retained, support: root, history: disk),
              PreviewToolBuild.reconcileLateInstall(inFlight, current: cleared, task: &retained,
                  support: root, history: disk), retained.status == .completed else {
            throw Failure.unexpected("clear lost original delivery ownership")
        }
        _ = saved.beginAccountBoundary()
        var previous = beforeRetry
        guard let fresh = saved.current, fresh.id != cleared.id, saved.persistenceError == nil,
              !PreviewToolBuild.reconcileLateInstall(inFlight, current: fresh, task: &previous,
                  support: root, history: disk), previous == beforeRetry, recover(fresh.cards) == nil else {
            throw Failure.unexpected("previous account's card")
        }
        print("PreviewToolBuildRecoveryHost passed")
    }
}
