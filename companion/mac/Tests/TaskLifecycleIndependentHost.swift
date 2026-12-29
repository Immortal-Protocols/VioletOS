// Independent fixtures only: no app, compiler worker, phone, model or network starts.
import Foundation

@main
enum TaskLifecycleIndependentHost {
    static var checks = 0
    static func check(_ value: @autoclosure () -> Bool, _ reason: String) {
        checks += 1
        precondition(value(), reason)
    }
    static func build(_ attempt: String = "attempt-a") -> TaskLifecycle.Record {
        .init(id: "build", attemptID: attempt, kind: .build, owner: "owner-a", provider: "chatgpt",
              model: "exact-model-a", projectID: "project-a", revision: "revision-a", target: "preview-a")
    }
    static func install(status: TaskLifecycle.Status = .waiting) -> TaskLifecycle.Record {
        .init(id: "install", attemptID: "attempt-a", kind: .install, owner: "owner-a", provider: "chatgpt",
              model: "exact-model-a", projectID: "project-a", revision: "revision-a", target: "preview-a",
              dependency: "build", status: status, nextStep: .wait)
    }
    static func sameContext(_ a: TaskLifecycle.Record, _ b: TaskLifecycle.Record) -> Bool {
        a.id == b.id && a.kind == b.kind && a.owner == b.owner && a.provider == b.provider &&
        a.model == b.model && a.projectID == b.projectID && a.revision == b.revision && a.target == b.target
    }
    static func main() throws {
        let encoder = JSONEncoder(), decoder = JSONDecoder()
        var b = build(), i = install()
        var installerCalls = 0
        func dispatch(_ task: inout TaskLifecycle.Record, after dependencies: [TaskLifecycle.Record]) {
            guard task.canStart(after: dependencies) else { return }
            check(task.transition(to: .running, nextStep: .wait), "dispatch must acquire the task")
            installerCalls += 1
        }
        dispatch(&i, after: [])
        check(installerCalls == 0, "no install before any build")
        b.transition(to: .running, nextStep: .wait)
        dispatch(&i, after: [b])
        check(installerCalls == 0, "running build cannot authorize install")
        var foreignAttempt = build("older-attempt")
        foreignAttempt.transition(to: .completed, nextStep: .none)
        dispatch(&i, after: [foreignAttempt])
        check(installerCalls == 0, "an old successful build cannot authorize this attempt")
        b.transition(to: .completed, nextStep: .none)
        dispatch(&i, after: [b]); dispatch(&i, after: [b])
        check(installerCalls == 1, "install dispatch starts once even with duplicate scheduling")
        let runningContext = i
        let stopped = i.interrupted()
        check(stopped.status == .interrupted && stopped.nextStep == .reconcile, "uncertain install needs reconciliation")
        check(sameContext(runningContext, stopped), "interrupt retains exact captured context")
        check(!stopped.canRetry && stopped.retry(attemptID: "unsafe-replay") == nil,
              "even explicit retry must first reconcile an uncertain install")
        var absent = stopped
        check(!absent.reconcileNotInstalled(attemptID: "wrong", target: "preview-a", revision: "revision-a"), "absence proof belongs to exact attempt")
        check(!absent.reconcileNotInstalled(attemptID: "attempt-a", target: "phone-b", revision: "revision-a"), "absence proof belongs to exact target")
        check(!absent.reconcileNotInstalled(attemptID: "attempt-a", target: "preview-a", revision: "wrong"), "absence proof belongs to exact revision")
        check(absent.reconcileNotInstalled(attemptID: "attempt-a", target: "preview-a", revision: "revision-a"), "verified not-installed enables later retry")
        check(absent.canRetry && absent.retry(attemptID: "verified-retry") != nil,
              "retry becomes available only after negative reconciliation")
        var restored = try decoder.decode(TaskLifecycle.Record.self, from: encoder.encode(stopped))
        check(restored == stopped, "uncertain state survives persistence")
        dispatch(&restored, after: [b])
        check(installerCalls == 1, "restart never automatically repeats uncertain install")
        check(!restored.reconcileInstalled(attemptID: "wrong", target: "preview-a", revision: "revision-a"), "reject another attempt")
        check(!restored.reconcileInstalled(attemptID: "attempt-a", target: "phone-b", revision: "revision-a"), "reject another target")
        check(!restored.reconcileInstalled(attemptID: "attempt-a", target: "preview-a", revision: "revision-b"), "reject another revision")
        check(restored.reconcileInstalled(attemptID: "attempt-a", target: "preview-a", revision: "revision-a"), "exact installed proof resolves uncertainty")
        dispatch(&restored, after: [b])
        check(installerCalls == 1 && restored.status == .completed, "reconciliation completes without another install")
        let complete = restored
        check(!restored.transition(to: .running, nextStep: .install), "late callback cannot revive completed task")
        check(restored == complete && restored.retry(attemptID: "new") == nil, "completed context cannot retry")

        for terminal in [TaskLifecycle.Status.failed, .cancelled, .interrupted] {
            var failed = build(); failed.transition(to: terminal, nextStep: .retry)
            check(!failed.transition(to: .running, nextStep: .start), "terminal task cannot silently restart")
            check(failed.retry(attemptID: "attempt-a") == nil, "retry needs new explicit attempt")
            let retry = failed.retry(attemptID: "attempt-b")!
            check(sameContext(failed, retry), "retry preserves owner/provider/model/project/revision/target")
            check(retry.attemptID == "attempt-b" && retry.retryOf == "attempt-a" && retry.status == .queued, "retry has durable lineage")
        }
        var failedBuild = build(); failedBuild.transition(to: .failed, nextStep: .retry)
        var blockedInstall = install(); dispatch(&blockedInstall, after: [failedBuild])
        check(installerCalls == 1, "failed build never reaches installer")
        let queuedBuild = build().interrupted()
        check(queuedBuild.status == .interrupted && queuedBuild.nextStep == .retry, "interrupted build requires explicit retry")
        let authorizedWaiting = install().interrupted()
        check(authorizedWaiting.status == .waiting && authorizedWaiting.canStart(after: [b]), "restart keeps already-authorized not-started waiting install")
        var cancelledInstall = install(); cancelledInstall.transition(to: .cancelled, nextStep: .none)
        check(!cancelledInstall.reconcileInstalled(attemptID: "attempt-a", target: "preview-a", revision: "revision-a"), "cancelled installation stays cancelled")
        check(!b.reconcileInstalled(attemptID: "attempt-a", target: "preview-a", revision: "revision-a"), "build task cannot accept installation proof")

        var bound = build()
        check(!bound.bind(projectID: "different-project", revision: "revision-b"), "project binding cannot redirect an existing task")
        check(bound.projectID == "project-a" && bound.revision == "revision-a", "refused binding preserves original context")

        var card = ChatFile.Card(id: "attempt-a", title: "Counter", stage: "installed", at: Date())
        card.tasks = [b, restored]
        let roundtrip = try decoder.decode(ChatFile.Card.self, from: encoder.encode(card))
        check(roundtrip.tasks == card.tasks, "real conversation card retains lifecycle payload")
        var legacy = try JSONSerialization.jsonObject(with: encoder.encode(card)) as! [String: Any]
        legacy.removeValue(forKey: "tasks")
        let oldCard = try decoder.decode(ChatFile.Card.self, from: JSONSerialization.data(withJSONObject: legacy))
        check(oldCard.tasks == nil, "older cards load without invented running tasks")
        check(build().model == "exact-model-a", "new picker choices cannot alter the captured runner model")
        var unknown = TaskLifecycle.Record(id: "unknown", attemptID: "old", kind: .build,
            owner: "owner-a", provider: "chatgpt", target: "preview-a")
        unknown.transition(to: .failed, nextStep: .retry)
        let unknownRetry = try decoder.decode(TaskLifecycle.Record.self, from: encoder.encode(unknown.retry(attemptID: "new")!))
        check(unknownRetry.model == nil, "unknown runner model stays unknown after retry and persistence")
        var failedInstall = install(); failedInstall.transition(to: .failed, nextStep: .retry)
        let newInstall = failedInstall.retry(attemptID: "attempt-b")!
        check(newInstall.dependencyAttemptID == "attempt-a" && newInstall.canStart(after: [b]), "explicit delivery retry retains its original checked build")
        let arbitrary = TaskLifecycle.Record(id: "install", attemptID: "attempt-b", kind: .install, owner: "owner-a", provider: "chatgpt", projectID: "project-a", revision: "revision-a", target: "preview-a", dependency: "build")
        check(!arbitrary.canStart(after: [b]), "unlinked attempt cannot reuse an old build")
        for (owner, project, revision) in [("wrong", "project-a", "revision-a"), ("owner-a", "wrong", "revision-a"), ("owner-a", "project-a", "wrong")] {
            var mismatch = TaskLifecycle.Record(id: "build", attemptID: "attempt-a", kind: .build, owner: owner, provider: "chatgpt", projectID: project, revision: revision, target: "mac")
            mismatch.transition(to: .completed, nextStep: .none)
            check(!newInstall.canStart(after: [mismatch]), "dependency must match owner/project/revision")
        }
        print("TaskLifecycleIndependentHost: \(checks) checks passed")
    }
}
