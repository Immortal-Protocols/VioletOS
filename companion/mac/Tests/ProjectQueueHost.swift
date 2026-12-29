import Foundation

@main enum ProjectQueueHost {
    static func main() {
        let queue = HostJobQueue(limit: 2)
        let ids = (0..<6).map { _ in UUID() }
        var ran: [Int] = []
        func enqueue(_ i: Int, _ project: String?) {
            queue.submit(ids[i], project: project) { ran.append(i) }
        }
        enqueue(0, "a")
        enqueue(1, "a")
        enqueue(2, "a")
        enqueue(3, "b")
        precondition(ran == [0, 3] && queue.queued == 2)
        queue.finish(ids[1])
        queue.finish(ids[3])
        precondition(ran == [0, 3] && queue.queued == 1)
        enqueue(4, nil)
        queue.finish(ids[0])
        precondition(ran == [0, 3, 4, 2] && queue.queued == 0)
        enqueue(5, "a")
        queue.finish(ids[0])
        precondition(queue.queued == 1)
        queue.finish(ids[2])
        precondition(ran.last == 5 && queue.queued == 0)
        // App delivery uses this same single-slot queue. Two ready apps
        // must never replace the receiver's active staging transfer.
        let installs = HostJobQueue()
        let first = UUID(), second = UUID(), third = UUID()
        var staged: String?, committed: [String] = []
        var connected = true
        var finishes: [() -> Void] = []
        func install(_ id: UUID, _ name: String) {
            installs.submit(id) {
                guard connected else { installs.finish(id); return }
                precondition(staged == nil, "concurrent transfer replaced an active app")
                staged = name
                finishes.append {
                    committed.append(name); staged = nil; installs.finish(id)
                }
            }
        }
        install(first, "first"); install(second, "second"); install(third, "third")
        precondition(staged == "first" && finishes.count == 1 && installs.queued == 2)
        finishes[0]()
        precondition(staged == "second" && finishes.count == 2 && installs.queued == 1)
        // Losing the phone drains pending work without sending it elsewhere.
        connected = false
        finishes[1]()
        precondition(staged == nil && finishes.count == 2 && installs.queued == 0)
        precondition(committed == ["first", "second"])
        print("Project queue passed, including serialized installs and disconnect")
    }
}
