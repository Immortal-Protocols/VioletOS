// Supervises the local nanoattention Inkling 2 Mini + DFlash2 loopback server
// so one resident model instance powers both Rose conversation and app builds.
import AppKit
import Foundation

final class NanoServer {
    let port: Int
    var onLog: (String) -> Void = { _ in }
    var onReady: (Bool) -> Void = { _ in }

    private var process: Process?
    private var observer: NSObjectProtocol?
    private(set) var ready = false

    init(port: Int = Int(ProcessInfo.processInfo.environment["VIOLET_NANO_PORT"] ?? "8080") ?? 8080) {
        self.port = port
    }

    /// Start nanoattention if not already reachable on `port`.
    func start(repo: URL) {
        checkHealth { [weak self] alive in
            guard let self else { return }
            if alive {
                self.ready = true
                self.onLog("NanoServer: attached to existing Inkling server on 127.0.0.1:\(self.port)")
                self.onReady(true)
                return
            }
            self.launch(repo: repo)
        }
    }

    private func launch(repo: URL) {
        let env = ProcessInfo.processInfo.environment
        guard let runtime = RoseAgent.environment(repo: repo) else { return onReady(false) }
        let nano = runtime.appendingPathComponent("nanoattention-0.3.4")
        let adapter = env["VIOLET_NANO_ADAPTER"] ?? repo.appendingPathComponent("companion/mac/violet_builder/nano_server.py").path
        let binary = env["VIOLET_NANO_BINARY"] ?? nano.appendingPathComponent("nano").path
        let receipt = runtime.appendingPathComponent(".violet-inkling-snapshot")
        guard let checkpoint = env["VIOLET_INKLING_SNAPSHOT"] ?? (try? String(contentsOf: receipt, encoding: .utf8)) else {
            onLog("NanoServer: Inkling checkpoint missing. Run model setup.")
            return onReady(false)
        }
        let python = env["VIOLET_NANO_PYTHON"] ?? runtime.appendingPathComponent("bin/python").path
        var args = [
            adapter, checkpoint,
            "--engine", "native",
            "--binary", binary,
            "--loop-passes", env["VIOLET_INKLING_LOOP_PASSES"] ?? "2",
            "--loopcd", "off",
            "--context", env["VIOLET_INKLING_CONTEXT"] ?? "32768",
            "--max-tokens", "4096",
            "--port", String(port),
        ]
        if let draft = env["VIOLET_DFLASH_SNAPSHOT"], !draft.isEmpty {
            args += ["--draft", draft]
        }
        if let knobs = env["VIOLET_NANO_KNOBS"], !knobs.isEmpty {
            args += ["--knobs", knobs]
        }

        let p = Process()
        p.executableURL = URL(fileURLWithPath: python)
        p.arguments = args
        var childEnv = env
        childEnv["VIOLET_NANO_TOOLS"] = env["VIOLET_NANO_TOOLS"] ?? nano.appendingPathComponent("tools").path
        childEnv["HF_HUB_OFFLINE"] = "1"
        childEnv["TRANSFORMERS_OFFLINE"] = "1"
        childEnv["PYTHONUNBUFFERED"] = "1"
        p.environment = childEnv
        p.standardOutput = FileHandle.nullDevice
        p.standardError = FileHandle.nullDevice
        p.terminationHandler = { [weak self] proc in
            DispatchQueue.main.async {
                self?.ready = false
                self?.onLog("NanoServer stopped (status \(proc.terminationStatus))")
            }
        }
        do {
            try p.run()
            process = p
            onLog("NanoServer: starting Inkling 2 Mini on 127.0.0.1:\(port)…")
            observer = NotificationCenter.default.addObserver(
                forName: NSApplication.willTerminateNotification, object: nil, queue: .main
            ) { [weak self] _ in self?.stop() }
            pollUntilReady(attempts: 90)
        } catch {
            onLog("NanoServer: failed to launch: \(error.localizedDescription)")
            onReady(false)
        }
    }

    private func pollUntilReady(attempts: Int) {
        guard attempts > 0 else {
            onLog("NanoServer: timed out waiting for 127.0.0.1:\(port)")
            onReady(false)
            return
        }
        checkHealth { [weak self] alive in
            guard let self else { return }
            if alive {
                self.ready = true
                self.onLog("NanoServer: Inkling 2 Mini ready on 127.0.0.1:\(self.port)")
                self.onReady(true)
            } else {
                DispatchQueue.main.asyncAfter(deadline: .now() + 1.0) {
                    self.pollUntilReady(attempts: attempts - 1)
                }
            }
        }
    }

    private func checkHealth(_ done: @escaping (Bool) -> Void) {
        guard let url = URL(string: "http://127.0.0.1:\(port)/health") else { return done(false) }
        var req = URLRequest(url: url)
        req.timeoutInterval = 1.5
        URLSession.shared.dataTask(with: req) { data, resp, _ in
            let health = data.flatMap { try? JSONSerialization.jsonObject(with: $0) as? [String: Any] }
            let expected = ProcessInfo.processInfo.environment["VIOLET_NANO_MODEL"] ?? "flint"
            let ok = (resp as? HTTPURLResponse)?.statusCode == 200 && health?["model"] as? String == expected
            DispatchQueue.main.async { done(ok) }
        }.resume()
    }

    func stop() {
        if let observer { NotificationCenter.default.removeObserver(observer); self.observer = nil }
        if process?.isRunning == true { process?.terminate() }
        process = nil
        ready = false
    }
}
