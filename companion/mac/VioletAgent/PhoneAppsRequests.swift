import Foundation

/// Legacy app-list replies have no request ID. Expire only the requesting
/// callback, and never deliver another phone's reply to it.
struct PhoneAppsRequestQueue {
    private struct Entry { let id: UUID; let peer: String?; let reply: ([String: Any]) -> Void }
    private var entries: [Entry] = []
    mutating func append(peer: String?, reply: @escaping ([String: Any]) -> Void) -> UUID {
        let id = UUID(); entries.append(.init(id: id, peer: peer, reply: reply)); return id
    }
    mutating func remove(_ id: UUID) -> (([String: Any]) -> Void)? {
        guard let index = entries.firstIndex(where: { $0.id == id }) else { return nil }
        return entries.remove(at: index).reply
    }
    mutating func next(peer: String?) -> (([String: Any]) -> Void)? {
        guard let index = entries.firstIndex(where: { $0.peer == peer }) else { return nil }
        return entries.remove(at: index).reply
    }
}

enum VoiceInventoryRefresh {
    struct State {
        let peer: String?
        let selectedPeer: String?
        let online: Bool
        let live: Bool
        let revision: UInt64
        func belongs(to expected: String) -> Bool { online && peer == expected && selectedPeer == expected }
    }
    /// A cache is never enough. Wait for a new successful inventory round,
    /// bounded independently of a background refresh's ordinary timeout.
    @MainActor static func wait(peer: String, timeout: Duration = .seconds(2),
                               state: () -> State, refresh: () -> Void) async -> Bool {
        let initial = state()
        guard initial.belongs(to: peer), !Task.isCancelled else { return false }
        refresh()
        let deadline = ContinuousClock.now.advanced(by: timeout)
        repeat {
            let current = state()
            guard current.belongs(to: peer), !Task.isCancelled else { return false }
            if current.live && current.revision > initial.revision { return true }
            do { try await Task.sleep(for: .milliseconds(25)) } catch { return false }
        } while ContinuousClock.now < deadline
        return false
    }
}
