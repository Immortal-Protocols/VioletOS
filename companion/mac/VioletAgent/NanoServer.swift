// Supervises one local nanoattention Inkling 2 Mini server ("lane") on loopback.
// The Mac runs a voice lane and, with enough memory, a separate build lane: one server
// answers one request at a time, so a shared one would make the conversation wait on a build.
// companion/mac/violet_rose/inkling_launch.py holds the launch flags (3 loop passes, DFlash2 drafter).
import AppKit
import Foundation

final class NanoServer {
    let lane: String
    private(set) var port: Int
    var onLog: (String) -> Void = { _ in }
    /// Once per start: whether the server answers, and if not, why (the end of its log).
    var onReady: (Bool, String) -> Void = { _, _ in }
    /// The server exited after it was ready.
    var onStopped: (String) -> Void = { _ in }

    private let logFile: URL
    private var process: Process?
    private var observer: NSObjectProtocol?
    private var starting = false
    private var repo: URL?
    private var movedPort = false
    private var logStart: UInt64 = 0
    private(set) var ready = false

    /// The server's stdout and stderr go to nano-<lane>.log in `support`.
    init(lane: String, port: Int, support: URL) {
        self.lane = lane
        self.port = port
        logFile = support.appendingPathComponent("nano-\(lane).log")
    }

    static var model: String { ProcessInfo.processInfo.environment["VIOLET_NANO_MODEL"] ?? "flint" }

    /// The lanes' ports: VIOLET_NANO_PORT (voice, 8080) and VIOLET_NANO_BUILD_PORT (build, 8081).
    static func configuredPorts() -> (voice: Int, build: Int) {
        let env = ProcessInfo.processInfo.environment
        let voice = env["VIOLET_NANO_PORT"].flatMap { Int($0) } ?? 8080
        return (voice, env["VIOLET_NANO_BUILD_PORT"].flatMap { Int($0) } ?? (voice == 8081 ? 8082 : 8081))
    }

    /// One lane or two: VIOLET_INKLING_LANES, else two when the Mac has 64 GB or more
    /// (each server's worker has a 22 GB footprint, and the voice models and macOS need the rest).
    static func laneCount(memory: UInt64 = ProcessInfo.processInfo.physicalMemory) -> Int {
        switch ProcessInfo.processInfo.environment["VIOLET_INKLING_LANES"] {
        case "1": return 1
        case "2": return 2
        default: return memory >= 64 * 1_073_741_824 ? 2 : 1
        }
    }

    /// Why the server cannot start in this Python environment (a model is not downloaded), or nil.
    /// inkling_launch.py checks the same receipts.
    static func missingModel(environment: URL) -> String? {
        let env = ProcessInfo.processInfo.environment
        let fm = FileManager.default
        for (variable, receipt, files, what) in [
            ("VIOLET_INKLING_SNAPSHOT", ".violet-inkling-snapshot", ["config.json"], "Inkling 2 Mini"),
            ("VIOLET_DFLASH_SNAPSHOT", ".violet-dflash-snapshot", ["config.json", "model.safetensors"], "The Inkling drafter (DFlash2)"),
        ] {
            let saved = try? String(contentsOf: environment.appendingPathComponent(receipt), encoding: .utf8)
            let path = (env[variable] ?? saved ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            if path.isEmpty { return "\(what) is not downloaded. Run model setup." }
            if files.contains(where: { !fm.fileExists(atPath: path + "/" + $0) }) {
                return "\(what) at \(path) is incomplete. Run model setup."
            }
        }
        return nil
    }

    /// Attach to our model if it already answers on `port`; else start it, on a free port
    /// if something else holds this one.
    func start(repo: URL) {
        starting = true
        self.repo = repo
        movedPort = false
        checkHealth { [weak self] alive in
            guard let self, self.starting else { return }
            if alive {
                self.onLog("NanoServer \(self.lane): attached to the Inkling server already on 127.0.0.1:\(self.port)")
                return self.finish(true, "")
            }
            if !Self.portIsFree(self.port), !self.moveToFreePort() { return }
            self.launch(repo: repo)
        }
    }

    private func moveToFreePort() -> Bool {
        guard let free = Self.freePort() else {
            finish(false, "No free loopback port for the \(lane) lane.")
            return false
        }
        onLog("NanoServer \(lane): port \(port) is in use by something else; using \(free)")
        port = free
        movedPort = true
        return true
    }

    private func launch(repo: URL) {
        guard let runtime = RoseAgent.environment(repo: repo) else {
            return finish(false, "Rose's Python environment is missing. Run model setup.")
        }
        if let missing = Self.missingModel(environment: runtime) { return finish(false, missing) }
        let fm = FileManager.default
        if !fm.fileExists(atPath: logFile.path) { fm.createFile(atPath: logFile.path, contents: nil) }
        guard let log = try? FileHandle(forWritingTo: logFile) else {
            return finish(false, "Could not open \(logFile.lastPathComponent).")
        }
        // Keep the last run or two: the adapter writes a few lines per start.
        if ((try? log.seekToEnd()) ?? 0) > 1_000_000 { try? log.truncate(atOffset: 0) }
        log.write(Data("--- \(ISO8601DateFormatter().string(from: Date())) \(lane) lane on 127.0.0.1:\(port)\n".utf8))
        logStart = (try? log.offset()) ?? 0

        let p = Process()
        p.executableURL = runtime.appendingPathComponent("bin/python")
        p.arguments = [repo.appendingPathComponent("companion/mac/violet_rose/inkling_launch.py").path,
                       "--port", String(port), "--environment", runtime.path, "--exit-with-parent"]
        p.standardOutput = log
        p.standardError = log
        p.terminationHandler = { [weak self] proc in
            DispatchQueue.main.async { self?.exited(proc) }
        }
        do {
            try p.run()
            process = p
            onLog("NanoServer \(lane): starting Inkling 2 Mini on 127.0.0.1:\(port) (log: \(logFile.lastPathComponent))")
            if let observer { NotificationCenter.default.removeObserver(observer) }
            observer = NotificationCenter.default.addObserver(
                forName: NSApplication.willTerminateNotification, object: nil, queue: .main
            ) { [weak self] _ in self?.stop() }
            pollUntilReady(p, attempts: 90)
        } catch {
            finish(false, "Could not launch the Inkling server: \(error.localizedDescription)")
        }
    }

    private func exited(_ proc: Process) {
        guard process === proc else { return }
        process = nil
        let why = "The Inkling \(lane) server exited (status \(proc.terminationStatus)). " + logTail()
        if starting, !movedPort, why.contains("Address already in use"), let repo {
            // Something took the port after the check (or holds it in a way the check cannot see).
            if moveToFreePort() { launch(repo: repo) }
            return
        }
        if starting { return finish(false, why) }
        guard ready else { return }
        ready = false
        onLog("NanoServer \(lane): \(why)")
        onStopped(why)
    }

    /// What the server wrote since this start, at most its last few lines.
    private func logTail() -> String {
        guard let h = try? FileHandle(forReadingFrom: logFile) else { return "" }
        defer { try? h.close() }
        try? h.seek(toOffset: logStart)
        let text = String(decoding: (try? h.readToEnd()) ?? Data(), as: UTF8.self)
        let lines = text.split(separator: "\n").filter { !$0.hasPrefix("[transformers]") }
        return lines.suffix(6).joined(separator: " | ")
    }

    private func finish(_ ok: Bool, _ why: String) {
        guard starting else { return }
        starting = false
        ready = ok
        if ok {
            onLog("NanoServer \(lane): Inkling 2 Mini ready on 127.0.0.1:\(port)")
        } else {
            onLog("NanoServer \(lane): \(why)")
            stop()
        }
        onReady(ok, why)
    }

    private func pollUntilReady(_ proc: Process, attempts: Int) {
        guard starting, process === proc else { return }
        guard attempts > 0 else {
            return finish(false, "The Inkling \(lane) server did not answer on 127.0.0.1:\(port) in 90 s. " + logTail())
        }
        checkHealth { [weak self] alive in
            guard let self, self.starting, self.process === proc else { return }
            if alive { return self.finish(true, "") }
            DispatchQueue.main.asyncAfter(deadline: .now() + 1.0) {
                self.pollUntilReady(proc, attempts: attempts - 1)
            }
        }
    }

    private func checkHealth(_ done: @escaping (Bool) -> Void) {
        guard let url = URL(string: "http://127.0.0.1:\(port)/health") else { return done(false) }
        var req = URLRequest(url: url)
        req.timeoutInterval = 1.5
        URLSession.shared.dataTask(with: req) { data, resp, _ in
            let health = data.flatMap { try? JSONSerialization.jsonObject(with: $0) as? [String: Any] }
            let ok = (resp as? HTTPURLResponse)?.statusCode == 200 && health?["model"] as? String == Self.model
            DispatchQueue.main.async { done(ok) }
        }.resume()
    }

    struct Canary {
        var reply = ""
        var tokens = 0
        var tokensPerSecond = 0.0
        /// Share of the drafter's proposed tokens the model kept; nil when the drafter proposed none.
        var acceptance: Double?
        var seconds = 0.0
        var error: String?

        /// Tokens a second below which a lane counts as slow (about 17 without the drafter, 90-180 with it).
        static let slow = 40.0
        var isSlow: Bool { error == nil && tokensPerSecond < Self.slow }

        /// What this answer says is broken in the lane's setup, or nil: no answer, an empty
        /// reply, or a drafter that is not speeding the model up. A slow answer with a working
        /// drafter is a busy Mac (a healthy lane measures 20-50 tokens a second while the other
        /// lane or the voice models use the GPU), not a broken lane.
        var problem: String? {
            let speed = Int(tokensPerSecond.rounded())
            if let error { return "did not answer its test request (\(error))" }
            if reply.isEmpty { return "gave an empty reply to its test request" }
            guard let acceptance else {
                return "is running without its drafter (\(speed) tokens a second where 90 or more is normal)"
            }
            if isSlow, acceptance < 0.3 {
                return "is slow: \(speed) tokens a second, and only \(Int((acceptance * 100).rounded()))% of the drafter's tokens were kept"
            }
            return nil
        }
    }

    /// One short request, measured: the first one on a fresh server also loads the weights.
    /// Retries while the server is busy with someone else's request (HTTP 429).
    func canary(_ prompt: String, maxTokens: Int, timeout: TimeInterval = 60, retries: Int = 20,
                _ done: @escaping (Canary) -> Void) {
        guard let url = URL(string: "http://127.0.0.1:\(port)/v1/chat/completions") else { return }
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.timeoutInterval = timeout
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.setValue("Bearer " + (ProcessInfo.processInfo.environment["NANOATTENTION_API_KEY"] ?? "local"),
                     forHTTPHeaderField: "Authorization")
        req.httpBody = try? JSONSerialization.data(withJSONObject: [
            "model": Self.model, "max_tokens": maxTokens,
            "messages": [["role": "user", "content": prompt]],
        ] as [String: Any])
        let started = Date()
        URLSession.shared.dataTask(with: req) { [weak self] data, resp, error in
            let status = (resp as? HTTPURLResponse)?.statusCode ?? 0
            if status == 429, retries > 0 {
                DispatchQueue.main.asyncAfter(deadline: .now() + 1) {
                    self?.canary(prompt, maxTokens: maxTokens, timeout: timeout, retries: retries - 1, done)
                }
                return
            }
            var result = Canary()
            result.seconds = Date().timeIntervalSince(started)
            let body = data.flatMap { try? JSONSerialization.jsonObject(with: $0) as? [String: Any] }
            if status == 200, let body {
                result = Self.measure(body, seconds: result.seconds)
            } else {
                let message = (body?["error"] as? [String: Any])?["message"] as? String
                result.error = message ?? error?.localizedDescription ?? "HTTP \(status)"
            }
            DispatchQueue.main.async { done(result) }
        }.resume()
    }

    /// The reply and the decode speed in a chat completion with the adapter's "nanoattention" metrics.
    static func measure(_ body: [String: Any], seconds: Double) -> Canary {
        var result = Canary()
        result.seconds = seconds
        let message = ((body["choices"] as? [[String: Any]])?.first?["message"] as? [String: Any]) ?? [:]
        result.reply = (message["content"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        result.tokens = (body["usage"] as? [String: Any])?["completion_tokens"] as? Int ?? 0
        let metrics = body["nanoattention"] as? [String: Any] ?? [:]
        let decode = (metrics["decode_seconds"] as? NSNumber)?.doubleValue ?? 0
        if decode > 0 { result.tokensPerSecond = Double(result.tokens) / decode }
        let proposed = (metrics["speculative_proposed"] as? NSNumber)?.doubleValue ?? 0
        if proposed > 0 {
            result.acceptance = ((metrics["speculative_accepted"] as? NSNumber)?.doubleValue ?? 0) / proposed
        }
        return result
    }

    /// Bound as the adapter binds (no SO_REUSEADDR), so a port held on any address,
    /// such as a dev server on *:8080, counts as busy.
    private static func loopbackSocket(port: Int) -> Int32? {
        let fd = socket(AF_INET, SOCK_STREAM, 0)
        guard fd >= 0 else { return nil }
        var address = sockaddr_in()
        address.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
        address.sin_family = sa_family_t(AF_INET)
        address.sin_port = in_port_t(port).bigEndian
        address.sin_addr.s_addr = inet_addr("127.0.0.1")
        let bound = withUnsafePointer(to: &address) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { bind(fd, $0, socklen_t(MemoryLayout<sockaddr_in>.size)) }
        }
        if bound != 0 { close(fd); return nil }
        return fd
    }

    static func portIsFree(_ port: Int) -> Bool {
        guard (1...65535).contains(port), let fd = loopbackSocket(port: port) else { return false }
        close(fd)
        return true
    }

    static func freePort() -> Int? {
        guard let fd = loopbackSocket(port: 0) else { return nil }
        defer { close(fd) }
        var address = sockaddr_in()
        var length = socklen_t(MemoryLayout<sockaddr_in>.size)
        let named = withUnsafeMutablePointer(to: &address) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { getsockname(fd, $0, &length) }
        }
        return named == 0 ? Int(in_port_t(bigEndian: address.sin_port)) : nil
    }

    func stop() {
        if let observer { NotificationCenter.default.removeObserver(observer); self.observer = nil }
        starting = false
        ready = false
        let p = process
        process = nil
        if p?.isRunning == true { p?.terminate() }
    }
}
