import Foundation

@main enum PreviewAppLaunchHost {
    struct Failed: Error { let message: String }
    static func check(_ ok: @autoclosure () -> Bool, _ why: String) throws {
        if !ok() { throw Failed(message: why) }
    }
    static func result(pid: Int = 401, running: Bool = true, foreground: Bool = true, name: String = "radio", ok: Bool = true) -> ShmCmdResult {
        let json: [String: Any] = ["ok": ok, "apps": [["name": name, "pid": pid, "running": running, "fg": foreground]]]
        return ShmCmdResult(ok: ok, status: ok ? 0 : -5, arg0: 0, arg1: 0, guestTimestampNs: 0,
                            data: try! JSONSerialization.data(withJSONObject: json), roundTripUs: 0)
    }
    static func monitor(pid: UInt32 = 401) -> PreviewAppLaunchConfirmation {
        PreviewAppLaunchConfirmation(name: "radio", pid: pid, bootEpoch: 1)
    }
    static func isFailure(_ d: PreviewAppLaunchConfirmation.Decision) -> Bool {
        if case .failed = d { return true }; return false
    }
    static func main() throws {
        // Reproduce the accepted install/launch followed by audioop import failure.
        var importCrash = monitor()
        try check(importCrash.observe(result(), bootEpoch: 1, elapsed: 0) == .waiting, "process creation is insufficient")
        try check(importCrash.observe(result(), bootEpoch: 1, elapsed: 0.6) == .waiting, "early running sample is insufficient")
        let failed = importCrash.observe(result(pid: 0, running: false, foreground: false), bootEpoch: 1, elapsed: 1.2)
        try check(isFailure(failed), "startup import exit must fail launch confirmation")
        if case .failed(let text) = failed { try check(text.contains("exited during startup"), "report the failed startup") }

        var healthy = monitor()
        try check(healthy.observe(result(), bootEpoch: 1, elapsed: 0) == .waiting, "begin healthy startup")
        try check(healthy.observe(result(), bootEpoch: 1, elapsed: 1.9) == .waiting, "wait for the full observation period")
        try check(healthy.observe(result(), bootEpoch: 1, elapsed: 2.0) == .confirmed, "healthy static app succeeds without requiring animation")

        var replaced = monitor()
        _ = replaced.observe(result(), bootEpoch: 1, elapsed: 0)
        try check(isFailure(replaced.observe(result(pid: 402), bootEpoch: 1, elapsed: 2)), "new PID cannot satisfy the old launch")
        var rebooted = monitor()
        _ = rebooted.observe(result(), bootEpoch: 1, elapsed: 0)
        try check(isFailure(rebooted.observe(result(), bootEpoch: 2, elapsed: 2)), "new boot cannot satisfy the old launch")
        var left = monitor()
        _ = left.observe(result(), bootEpoch: 1, elapsed: 0)
        try check(isFailure(left.observe(result(foreground: false), bootEpoch: 1, elapsed: 1)), "returning Home is not a confirmed launch")
        var missing = monitor()
        try check(isFailure(missing.observe(result(name: "other"), bootEpoch: 1, elapsed: 0)), "another app is not the requested app")
        var failedRead = monitor()
        try check(failedRead.observe(result(ok: false), bootEpoch: 1, elapsed: 0) == .waiting, "transient query failure can recover")
        try check(isFailure(failedRead.observe(result(ok: false), bootEpoch: 1, elapsed: 5)), "unverifiable launch times out")
        var uncertain = monitor()
        _ = uncertain.observe(result(), bootEpoch: 1, elapsed: 0)
        _ = uncertain.observe(result(ok: false), bootEpoch: 1, elapsed: 1)
        try check(uncertain.observe(result(), bootEpoch: 1, elapsed: 2) == .waiting, "missing observations restart the stability window")
        try check(uncertain.observe(result(), bootEpoch: 1, elapsed: 4) == .confirmed, "recovered observation succeeds")
        var bridge = monitor(pid: 0)
        _ = bridge.observe(result(), bootEpoch: 1, elapsed: 0)
        try check(isFailure(bridge.observe(result(pid: 402), bootEpoch: 1, elapsed: 2)), "fallback also pins the first observed PID")
        var absolutePath = PreviewAppLaunchConfirmation(name: "/apps/radio", pid: 401, bootEpoch: 1)
        _ = absolutePath.observe(result(), bootEpoch: 1, elapsed: 0)
        try check(absolutePath.observe(result(), bootEpoch: 1, elapsed: 2) == .confirmed, "existing full app paths retain their launch behavior")
        print("PreviewAppLaunchHost: all tests passed")
    }
}
