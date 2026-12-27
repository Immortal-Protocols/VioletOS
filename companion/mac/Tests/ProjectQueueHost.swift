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
        print("Project queue passed")
    }
}
