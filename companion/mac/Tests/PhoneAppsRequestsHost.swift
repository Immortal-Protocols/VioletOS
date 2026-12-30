import Foundation

@main enum PhoneAppsRequestsHost {
    static var checks = 0
    static func check(_ ok: @autoclosure () -> Bool, _ why: String) throws {
        checks += 1; if !ok() { throw NSError(domain: why, code: 1) }
    }
    @MainActor final class Phone {
        var peer = "phone-a"
        var selected = "phone-a"
        var online = true
        var live = false
        var revision: UInt64 = 0
        var apps: [String] = []
        var requests = PhoneAppsRequestQueue()
        func state() -> VoiceInventoryRefresh.State {
            .init(peer: peer, selectedPeer: selected, online: online, live: live, revision: revision)
        }
        func refresh() {
            let key = peer
            _ = requests.append(peer: key) { [self] _ in
                revision += 1; live = true; apps = ["greencount"]
            }
            Task { @MainActor in
                try? await Task.sleep(for: .milliseconds(5))
                requests.next(peer: key)?(["apps": []])
            }
        }
    }
    @MainActor static func main() async throws {
        let phone = Phone()
        // Successful refreshes use the real deadline so scheduler load cannot
        // turn a delayed polling tick into a spurious 100 ms timeout.
        let first = await VoiceInventoryRefresh.wait(peer: "phone-a",
            state: phone.state, refresh: phone.refresh)
        try check(first && phone.revision == 1 && phone.apps == ["greencount"], "first edit uses a fresh live inventory")
        // Successful install followed by a failed background refresh, as in the
        // live regression. Its expired callback must not absorb the next reply.
        phone.live = false
        var expiredCalled = false
        let expired = phone.requests.append(peer: "phone-a") { _ in expiredCalled = true }
        _ = phone.requests.remove(expired)
        let second = await VoiceInventoryRefresh.wait(peer: "phone-a",
            state: phone.state, refresh: phone.refresh)
        try check(second && phone.revision == 2 && phone.apps == ["greencount"] && !expiredCalled,
            "second edit refreshes after timeout without reusing a failed snapshot")
        let cached = await VoiceInventoryRefresh.wait(peer: "phone-a", timeout: .milliseconds(35),
            state: phone.state, refresh: {})
        try check(!cached, "a live or cached prior inventory is not a fresh invocation")
        phone.selected = "other"
        var dispatched = false
        let wrong = await VoiceInventoryRefresh.wait(peer: "phone-a", timeout: .milliseconds(35),
            state: phone.state, refresh: { dispatched = true })
        try check(!wrong && !dispatched, "wrong selected device never starts inventory capture")
        phone.selected = "phone-a"
        let changed = await VoiceInventoryRefresh.wait(peer: "phone-a", timeout: .milliseconds(100),
            state: phone.state, refresh: { phone.peer = "other" })
        try check(!changed, "changing the device invalidates a pending capture")
        var queue = PhoneAppsRequestQueue(), a = 0, b = 0
        let requestA = queue.append(peer: "a") { _ in a += 1 }
        let requestB = queue.append(peer: "a") { _ in b += 1 }
        _ = queue.remove(requestB)
        queue.next(peer: "b")?([:])
        try check(a == 0 && b == 0, "another phone cannot consume a pending reply")
        queue.next(peer: "a")?([:])
        try check(a == 1 && b == 0, "expiring one request never removes the first unrelated callback")
        try check(queue.remove(requestA) == nil && queue.remove(requestB) == nil, "reply and timeout finish each request once")
        print("PhoneAppsRequestsHost: \(checks) checks passed")
    }
}
