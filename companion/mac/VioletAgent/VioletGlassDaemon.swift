// Manages the bundled App-Sandboxed `violet-glass` helper daemon inside Violet Agent.app.
// Runs on 127.0.0.1 only (zero macOS firewall prompts), authenticates via a fresh per-launch
// 256-bit VIOLET_GLASS_TOKEN env var, and watches stdin EOF so it never orphans on crash.
import Foundation
import Security

final class VioletGlassDaemon {
    static let shared = VioletGlassDaemon()

    private let queue = DispatchQueue(label: "com.immortal.violet.glass-daemon")
    private var process: Process?
    private var stdinPipe: Pipe?
    private var running = false
    private var restartDelay: TimeInterval = 1.0

    private(set) var port: UInt16 = 7842
    private(set) var token: String = ""

    var baseURL: URL? {
        guard running, !token.isEmpty else { return nil }
        return URL(string: "http://127.0.0.1:\(port)")
    }

    func start() {
        queue.async {
            guard !self.running else { return }
            guard let helper = self.locateHelper() else { return }
            self.running = true
            self.token = Self.generateToken()
            self.restartDelay = 1.0
            self.launch(helper: helper)
        }
    }

    func stop() {
        queue.sync {
            self.running = false
            self.stdinPipe?.fileHandleForWriting.closeFile()
            self.stdinPipe = nil
            if let proc = self.process, proc.isRunning {
                proc.terminate()
            }
            self.process = nil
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
        guard running else { return }
        let proc = Process()
        proc.executableURL = helper
        proc.arguments = [
            "--bind", "127.0.0.1",
            "--port", String(port),
            "--watch-stdin",
        ]
        var env = ProcessInfo.processInfo.environment
        env["VIOLET_GLASS_TOKEN"] = token
        proc.environment = env

        let pipe = Pipe()
        proc.standardInput = pipe
        proc.standardOutput = FileHandle.nullDevice
        proc.standardError = FileHandle.nullDevice

        proc.terminationHandler = { [weak self] _ in
            guard let self else { return }
            self.queue.async {
                self.process = nil
                self.stdinPipe = nil
                guard self.running else { return }
                let delay = self.restartDelay
                self.restartDelay = min(self.restartDelay * 2.0, 30.0)
                self.queue.asyncAfter(deadline: .now() + delay) {
                    if self.running, let h = self.locateHelper() {
                        self.launch(helper: h)
                    }
                }
            }
        }

        do {
            try proc.run()
            self.process = proc
            self.stdinPipe = pipe
            self.restartDelay = 1.0
        } catch {
            self.process = nil
            self.stdinPipe = nil
        }
    }

    private static func generateToken() -> String {
        var bytes = [UInt8](repeating: 0, count: 32)
        _ = SecRandomCopyBytes(kSecRandomDefault, bytes.count, &bytes)
        return bytes.map { String(format: "%02x", $0) }.joined()
    }
}
