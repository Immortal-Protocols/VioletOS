import Foundation

@main enum VoiceTaskLifecycleHost {
    static func main() throws {
        let bridge = VoiceTaskLifecycle()
        let first = bridge.worker
        let t = Date(timeIntervalSince1970: 1_700_000_000)
        func row(_ id: Int, _ kind: String, _ status: String, _ detail: String = "") -> [String: Any] {
            ["id": id, "kind": kind, "status": status, "goal": "private goal", "detail": detail,
             "server": "same server", "started": t.timeIntervalSince1970, "activity": ["sample": 123],
             "ready_to_send": ["approval": "private approval"]]
        }
        func receive(_ id: Int, _ kind: String, _ status: String, _ detail: String = "") -> VoiceTaskLifecycle.Attempt {
            bridge.receive(row(id, kind, status, detail), from: bridge.worker, device: "preview", provider: "codex", owner: "original", at: t)!
        }
        let phone = receive(1, "phone", "running")
        let life = receive(2, "think", "running")
        let complete = receive(3, "phone", "done")
        let failed = receive(4, "phone", "failed")
        let build = receive(5, "build", "queued")
        precondition(build.task.status == .queued && build.task.nextStep == .start)
        precondition(receive(5, "build", "running", "Writing") === build)
        let beat = bridge.receive(row(5, "build", "running", "Checking"), from: first, device: "preview",
                                  provider: "claude", owner: "changed", at: t.addingTimeInterval(2))
        precondition(beat === build && build.task.updated == t && build.task.provider == "codex" && build.task.owner == "original")
        precondition(bridge.receive(row(1, "build", "done"), from: first, device: "preview", provider: "local", owner: "changed") == nil)
        precondition(bridge.receive(row(1, "phone", "done"), from: first, device: "other", provider: "local", owner: "changed") == nil)
        precondition(receive(4, "phone", "running").task.status == .failed)
        let pending = receive(11, "build", "running")
        precondition(bridge.endWorker(surviving: build) == [11])
        precondition(bridge.endWorker(surviving: build).isEmpty && pending.task.status == .interrupted)
        precondition(phone.task.status == .cancelled && life.task.status == .cancelled)
        precondition(complete.task.status == .completed && failed.task.status == .failed)
        precondition(build.task.status == .running)
        precondition(bridge.receive(row(1, "phone", "done"), from: first, device: "preview", provider: "local", owner: "changed") == nil)
        bridge.beginWorker()
        let replacement = receive(5, "phone", "running")
        precondition(replacement.cardID != build.cardID && replacement.task.kind == .phone)
        precondition(bridge.receive(row(5, "build", "failed"), from: first, device: "preview", provider: "codex", owner: "original") == nil)
        build.finishBuild(status: "done", delivery: .installed, target: "preview")
        precondition(replacement.task.status == .running && bridge.attempts[5] === replacement)
        precondition(build.install?.status == .completed && build.install?.dependency == build.task.id)
        precondition(build.install?.attemptID == build.cardID && build.install?.target == "preview")
        print("PASS Worker shutdown, late events, scoped IDs, captured provider, surviving Mac builder")

        let approval = receive(6, "build", "running")
        approval.finishBuild(status: "done", delivery: .awaitingApproval, target: "handset")
        precondition(approval.install?.status == .waiting && approval.install?.nextStep == .install)
        precondition(approval.install?.canStart(after: [build.task]) == false)
        precondition(approval.install?.canStart(after: [approval.task]) == true)
        precondition(receive(6, "build", "running").task.status == .completed)
        let prose = receive(7, "build", "done", "Installed")
        precondition(prose.install == nil && prose.task.status == .completed)
        precondition(!prose.accepts("running") && !prose.accepts("failed"))
        let failedInstall = receive(10, "build", "running")
        failedInstall.finishBuild(status: "failed", delivery: .failed, target: "preview")
        precondition(failedInstall.install?.status == .failed && failedInstall.install?.nextStep == .reconcile)
        precondition(!failedInstall.accepts("done"))
        let stop = receive(8, "build", "cancelled")
        stop.finishBuild(status: "done", delivery: .installed, target: "other")
        precondition(stop.install == nil && stop.task.status == .cancelled)
        let interrupted = receive(9, "build", "running")
        interrupted.interrupt()
        precondition(interrupted.task.status == .interrupted && interrupted.task.nextStep == .retry)
        let bytes = try JSONEncoder().encode(approval.records)
        let restored = try JSONDecoder().decode([TaskLifecycle.Record].self, from: bytes)
        precondition(restored == approval.records)
        precondition(!String(decoding: bytes, as: UTF8.self).contains("private"))
        precondition(restored.allSatisfy { $0.model == nil && $0.projectID == nil && $0.revision == nil })
        print("PASS Approval pending, verified install only, cancellation, interruption, private payload excluded")
    }
}
