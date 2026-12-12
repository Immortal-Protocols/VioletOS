// Manages the bundled App-Sandboxed `violet-glass` helper daemon inside Violet Agent.app.
// Runs on 127.0.0.1 only (zero macOS firewall prompts), authenticates via a fresh per-launch
// 256-bit VIOLET_GLASS_TOKEN env var, discovers dynamically bound ports via stdout
// (`VIOLET_GLASS_PORT=<port>`), and watches stdin EOF so it never orphans on crash.
import Foundation
import Security

final class VioletGlassDaemon {
    static let shared = VioletGlassDaemon()

    private let queue = DispatchQueue(label: "com.immortal.violet.glass-daemon")
    private let stateLock = NSLock()
    private var process: Process?
    private var stdinPipe: Pipe?
    private var stdoutPipe: Pipe?
    private var stdoutBuffer = Data()
    private var _running = false
    private var restartDelay: TimeInterval = 1.0
    private var fallbackToEphemeral = false

    private var _port: UInt16 = 0
    private var _token: String = ""

    var port: UInt16 {
        stateLock.lock()
        defer { stateLock.unlock() }
        return _port
    }

    var token: String {
        stateLock.lock()
        defer { stateLock.unlock() }
        return _token
    }

    var baseURL: URL? {
        stateLock.lock()
        let running = _running
        let currentPort = _port
        let currentToken = _token
        stateLock.unlock()
        guard running, currentPort > 0, !currentToken.isEmpty else { return nil }
        return URL(string: "http://127.0.0.1:\(currentPort)")
    }

    var processID: pid_t? {
        stateLock.lock()
        let proc = process
        stateLock.unlock()
        guard let proc, proc.isRunning else { return nil }
        return proc.processIdentifier
    }

    var statusSnapshot: (running: Bool, ready: Bool, port: UInt16, baseURL: String?, pid: pid_t?) {
        stateLock.lock()
        let running = _running
        let currentPort = _port
        let currentToken = _token
        let proc = process
        stateLock.unlock()
        let livePid: pid_t? = (proc?.isRunning == true) ? proc?.processIdentifier : nil
        let ready = running && livePid != nil && currentPort > 0 && !currentToken.isEmpty
        let url = ready ? "http://127.0.0.1:\(currentPort)" : nil
        return (running, ready, currentPort, url, livePid)
    }

    func start() {
        queue.async {
            self.stateLock.lock()
            let alreadyRunning = self._running
            self.stateLock.unlock()
            guard !alreadyRunning else { return }
            guard let helper = self.locateHelper() else { return }

            let newToken = Self.generateToken()
            self.stateLock.lock()
            self._running = true
            self._port = 0
            self._token = newToken
            self.fallbackToEphemeral = AgentIsolation.isIsolated
            self.stateLock.unlock()

            self.restartDelay = 1.0
            self.launch(helper: helper)
        }
    }

    func stop() {
        queue.sync {
            self.stateLock.lock()
            self._running = false
            self._port = 0
            let inPipe = self.stdinPipe
            let outPipe = self.stdoutPipe
            let proc = self.process
            self.stdinPipe = nil
            self.stdoutPipe = nil
            self.stdoutBuffer.removeAll(keepingCapacity: false)
            self.process = nil
            self.stateLock.unlock()

            outPipe?.fileHandleForReading.readabilityHandler = nil
            inPipe?.fileHandleForWriting.closeFile()
            if let proc, proc.isRunning {
                proc.terminate()
            }
        }
    }

    private func locateHelper() -> URL? {
        let bundled = Bundle.main.bundleURL
            .appendingPathComponent("Contents/Helpers/violet-glass")
        if FileManager.default.isExecutableFile(atPath: bundled.path) {
            return bundled
        }
        return nil
    }

    private func launch(helper: URL) {
        stateLock.lock()
        let shouldRun = _running
        let currentToken = _token
        let useEphemeral = fallbackToEphemeral || AgentIsolation.isIsolated
        _port = 0
        stateLock.unlock()
        guard shouldRun else { return }

        let env = ProcessInfo.processInfo.environment
        let explicitPort = env["VIOLET_GLASS_PORT"].flatMap { UInt16($0.trimmingCharacters(in: .whitespacesAndNewlines)) }
        let requestedPort: UInt16 = explicitPort ?? (useEphemeral ? 0 : 7842)

        let proc = Process()
        proc.executableURL = helper
        proc.arguments = [
            "--bind", "127.0.0.1",
            "--port", String(requestedPort),
            "--watch-stdin",
        ]
        var childEnv = env
        childEnv["VIOLET_GLASS_TOKEN"] = currentToken
        proc.environment = childEnv

        let inPipe = Pipe()
        let outPipe = Pipe()
        AgentIsolation.setCloseOnExec(inPipe.fileHandleForWriting.fileDescriptor)
        AgentIsolation.setCloseOnExec(outPipe.fileHandleForReading.fileDescriptor)
        proc.standardInput = inPipe
        proc.standardOutput = outPipe
        proc.standardError = FileHandle.nullDevice

        outPipe.fileHandleForReading.readabilityHandler = { [weak self, weak proc] handle in
            let chunk = handle.availableData
            guard let self, let proc else {
                handle.readabilityHandler = nil
                return
            }
            if chunk.isEmpty {
                handle.readabilityHandler = nil
                return
            }
            self.consumeStdout(chunk, from: proc)
        }

        proc.terminationHandler = { [weak self, weak proc] _ in
            guard let self, let proc else { return }
            self.queue.async {
                outPipe.fileHandleForReading.readabilityHandler = nil
                self.stateLock.lock()
                let isCurrent = self.process === proc
                let stillRunning = self._running
                let hadPort = self._port > 0
                if isCurrent {
                    self.process = nil
                    self.stdinPipe = nil
                    self.stdoutPipe = nil
                    self.stdoutBuffer.removeAll(keepingCapacity: false)
                    self._port = 0
                }
                if isCurrent && stillRunning && !hadPort && requestedPort == 7842 && explicitPort == nil {
                    self.fallbackToEphemeral = true
                }
                self.stateLock.unlock()

                guard isCurrent, stillRunning else { return }
                let delay: TimeInterval
                if !hadPort && requestedPort == 7842 && explicitPort == nil {
                    delay = 0.15
                } else {
                    delay = self.restartDelay
                    self.restartDelay = min(self.restartDelay * 2.0, 30.0)
                }
                self.queue.asyncAfter(deadline: .now() + delay) {
                    self.stateLock.lock()
                    let canRestart = self._running
                    self.stateLock.unlock()
                    if canRestart, let h = self.locateHelper() {
                        self.launch(helper: h)
                    }
                }
            }
        }

        do {
            try proc.run()
            stateLock.lock()
            self.process = proc
            self.stdinPipe = inPipe
            self.stdoutPipe = outPipe
            self.stdoutBuffer.removeAll(keepingCapacity: false)
            stateLock.unlock()
            self.restartDelay = 1.0
        } catch {
            outPipe.fileHandleForReading.readabilityHandler = nil
            stateLock.lock()
            self.process = nil
            self.stdinPipe = nil
            self.stdoutPipe = nil
            self._port = 0
            stateLock.unlock()
        }
    }

    private func consumeStdout(_ chunk: Data, from proc: Process) {
        stateLock.lock()
        defer { stateLock.unlock() }
        guard process === proc else { return }
        stdoutBuffer.append(chunk)
        while let newline = stdoutBuffer.firstIndex(of: 0x0A) {
            let lineData = stdoutBuffer.subdata(in: stdoutBuffer.startIndex..<newline)
            stdoutBuffer.removeSubrange(stdoutBuffer.startIndex...newline)
            let line = String(decoding: lineData, as: UTF8.self)
                .trimmingCharacters(in: .whitespacesAndNewlines)
            if line.hasPrefix("VIOLET_GLASS_PORT=") {
                let raw = String(line.dropFirst("VIOLET_GLASS_PORT=".count))
                    .trimmingCharacters(in: .whitespacesAndNewlines)
                if let parsed = UInt16(raw), parsed > 0 {
                    _port = parsed
                }
            }
        }
    }

    private static func generateToken() -> String {
        var bytes = [UInt8](repeating: 0, count: 32)
        _ = SecRandomCopyBytes(kSecRandomDefault, bytes.count, &bytes)
        return bytes.map { String(format: "%02x", $0) }.joined()
    }
}
