import Foundation
import Combine

/// All mutation runs on the companion's main queue. Removing a queued job never releases
/// another job's slot. This also lets an unpaired phone abandon a queued build immediately.
final class HostJobQueue: ObservableObject {
    typealias Job = (id: UUID, start: () -> Void)
    private let limit: Int
    private var running: Set<UUID> = []
    private var waiting: [Job] = []
    @Published private(set) var queued = 0

    init(limit: Int = 1) { self.limit = max(1, limit) }

    func submit(_ id: UUID, start: @escaping () -> Void) {
        waiting.append((id, start))
        pump()
    }

    func finish(_ id: UUID) {
        waiting.removeAll { $0.id == id }
        running.remove(id)
        pump()
    }

    private func pump() {
        while running.count < limit, !waiting.isEmpty {
            let job = waiting.removeFirst()
            running.insert(job.id)
            job.start()
        }
        queued = waiting.count
    }
}
