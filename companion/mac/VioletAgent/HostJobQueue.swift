import Foundation
import Combine

/// All mutation runs on the companion's main queue. Removing a queued job never releases
/// another job's slot. This also lets an unpaired phone abandon a queued build immediately.
final class HostJobQueue: ObservableObject {
    typealias Job = (id: UUID, project: String?, start: () -> Void)
    private let limit: Int
    private var running: Set<UUID> = []
    private var projects: [UUID: String] = [:]
    private var waiting: [Job] = []
    @Published private(set) var queued = 0

    init(limit: Int = 1) { self.limit = max(1, limit) }

    func submit(_ id: UUID, project: String? = nil, start: @escaping () -> Void) {
        guard !running.contains(id), !waiting.contains(where: { $0.id == id }) else { return }
        waiting.append((id, project, start))
        pump()
    }

    func finish(_ id: UUID) {
        waiting.removeAll { $0.id == id }
        running.remove(id)
        projects[id] = nil
        pump()
    }

    private func pump() {
        while running.count < limit, !waiting.isEmpty {
            // Preserve FIFO within each project while allowing unrelated work to pass.
            guard let next = waiting.firstIndex(where: { job in
                guard let key = job.project else { return true }
                return !projects.values.contains(key)
            }) else { break }
            let job = waiting.remove(at: next)
            projects[job.id] = job.project
            running.insert(job.id)
            job.start()
        }
        queued = waiting.count
    }
}
