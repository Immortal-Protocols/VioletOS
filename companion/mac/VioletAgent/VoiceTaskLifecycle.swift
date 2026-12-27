import Foundation

/// A worker numbers its tasks from one. Keep that number for its commands and
/// scope the durable card to this worker and device. No scheduling lives here.
final class VoiceTaskLifecycle {
    typealias Record = TaskLifecycle.Record

    /// A Mac-owned builder can outlive the voice worker that requested it.
    /// Its callbacks retain this handle even after the worker reuses the number.
    final class Attempt {
        let worker: UUID
        let number: Int
        let cardID: String
        let device: String
        private(set) var task: Record
        private(set) var install: Record?
        var records: [Record] { [task] + [install].compactMap { $0 } }

        fileprivate init(worker: UUID, number: Int, device: String, kind: TaskLifecycle.Kind,
                         provider: String, owner: String, at: Date) {
            self.worker = worker
            self.number = number
            self.device = device
            cardID = "task-\(device)-\(worker.uuidString.lowercased())-\(number)"
            task = Record(id: cardID + "/" + kind.rawValue, attemptID: cardID, kind: kind,
                          owner: owner, provider: provider, target: kind == .build ? "mac" : device, updated: at)
        }

        /// A late heartbeat must not revive the live card after its durable outcome.
        func accepts(_ status: String) -> Bool {
            switch task.status {
            case .completed: return status == "done"
            case .failed: return status == "failed"
            case .cancelled: return status == "cancelled"
            case .interrupted: return false
            case .running: return status != "queued"
            default: return true
            }
        }

        fileprivate func observe(_ status: TaskLifecycle.Status, at: Date) {
            let next: TaskLifecycle.NextStep
            switch status {
            case .queued: return
            case .running, .waiting: next = .wait
            case .failed, .cancelled, .interrupted: next = .retry
            case .completed: next = .none
            }
            task.transition(to: status, nextStep: next, at: at)
        }

        /// Only the builder can report delivery. A worker's "done", progress
        /// text or package name alone never proves that anything installed.
        enum Delivery { case installed, awaitingApproval, failed }
        func finishBuild(status: String, delivery: Delivery?, target: String, at: Date = Date()) {
            guard task.kind == .build, let outcome = VoiceTaskLifecycle.outcome(status),
                  task.status == .running || task.status == .queued else { return }
            observe(outcome, at: at)
            guard let delivery, !target.isEmpty else { return }
            let state: TaskLifecycle.Status
            let next: TaskLifecycle.NextStep
            switch delivery {
            case .awaitingApproval: state = .waiting; next = .install
            case .installed: state = .completed; next = .none
            case .failed: state = .failed; next = .reconcile
            }
            install = Record(id: cardID + "/install", attemptID: cardID, kind: .install,
                owner: task.owner, provider: task.provider, target: target, dependency: task.id,
                status: state, nextStep: next, updated: at)
        }

        func interrupt(at: Date = Date()) {
            task = task.interrupted(at: at)
        }
    }

    private(set) var worker = UUID()
    private var accepting = true
    private(set) var attempts: [Int: Attempt] = [:]

    func beginWorker() {
        worker = UUID()
        accepting = true
    }

    /// Mirrors PhoneTasks.ended. The Mac builder owns the surviving build.
    @discardableResult
    func endWorker(surviving: Attempt?, at: Date = Date()) -> [Int] {
        guard accepting else { return [] }
        var interrupted: [Int] = []
        accepting = false
        for attempt in attempts.values where attempt.worker == worker && attempt !== surviving {
            if attempt.task.kind == .build {
                guard attempt.task.status == .running || attempt.task.status == .queued else { continue }
                attempt.interrupt(at: at)
                interrupted.append(attempt.number)
            } else { attempt.observe(.cancelled, at: at) }
        }
        return interrupted
    }

    private static func outcome(_ status: String) -> TaskLifecycle.Status? {
        switch status {
        case "done": return .completed
        case "failed": return .failed
        case "cancelled": return .cancelled
        default: return nil
        }
    }

    /// No raw goal, tool actions, workspace bindings or approval payloads are
    /// copied to the durable task metadata. Existing cards own progress text.
    @discardableResult
    func receive(_ snapshot: [String: Any], from generation: UUID, device: String,
                 provider: String, owner: String, at: Date = Date()) -> Attempt? {
        guard accepting, generation == worker, !device.isEmpty,
              let number = snapshot["id"] as? Int, number > 0,
              let raw = snapshot["status"] as? String else { return nil }
        let kind: TaskLifecycle.Kind
        switch snapshot["kind"] as? String {
        case "build": kind = .build
        case "phone": kind = .phone
        case "think", "life": kind = .voice
        default: return nil
        }
        let status: TaskLifecycle.Status
        switch raw {
        case "queued": status = .queued
        case "running": status = .running
        default:
            guard let terminal = Self.outcome(raw) else { return nil }
            status = terminal
        }
        let attempt: Attempt
        if let previous = attempts[number], previous.worker == generation {
            guard previous.task.kind == kind, previous.device == device else { return nil }
            attempt = previous
        } else {
            attempt = Attempt(worker: generation, number: number, device: device, kind: kind, provider: provider, owner: owner, at: at)
            attempts[number] = attempt
        }
        attempt.observe(status, at: at)
        return attempt
    }
}
