// Local Inkling 2 Mini app builder bridge (replaces Codex.swift in local-only mode).
// Speaks newline-delimited JSON over stdio to `companion/mac/violet_builder/server.py`.
import Foundation

final class LocalInklingBuilder {
    var onProgress: (String) -> Void = { _ in }
    var onInstall: (String, String, String) -> Void = { _, _, _ in }  // name, title, path
    var onDone: (Bool, String) -> Void = { _, _ in }                  // ok, summary
    var onLog: (String) -> Void = { _ in }

    private let repo: URL
    private let workspace: URL
    private let port: Int
    private var process: Process?
    private var stdin: FileHandle?
    private var buffer = Data()
    private var nextID = 1
    private(set) var ready = false

    init(repo: URL, workspace: URL, port: Int) {
        self.repo = repo
        self.workspace = workspace
        self.port = port
    }

    func start(_ onReady: @escaping (String?) -> Void) {
        let py = ProcessInfo.processInfo.environment["VIOLET_HOST_PYTHON"] ?? "/opt/homebrew/bin/python3.12"
        let server = repo.appendingPathComponent("companion/mac/violet_builder/server.py")
        guard FileManager.default.isExecutableFile(atPath: py),
              FileManager.default.fileExists(atPath: server.path) else {
            return onReady("LocalInklingBuilder: missing python3.12 or violet_builder/server.py")
        }
        let p = Process()
        p.executableURL = URL(fileURLWithPath: py)
        p.arguments = [server.path, "--workspace", workspace.path, "--port", String(port)]
        p.currentDirectoryURL = workspace
        var env = ProcessInfo.processInfo.environment
        env["PYTHONUNBUFFERED"] = "1"
        p.environment = env
        let inPipe = Pipe(), outPipe = Pipe()
        p.standardInput = inPipe
        p.standardOutput = outPipe
        p.standardError = FileHandle.nullDevice
        var signalled = false
        outPipe.fileHandleForReading.readabilityHandler = { [weak self] h in
            let d = h.availableData
            if d.isEmpty { h.readabilityHandler = nil; return }
            DispatchQueue.main.async {
                self?.received(d) { err in
                    if !signalled { signalled = true; onReady(err) }
                }
            }
        }
        p.terminationHandler = { [weak self] proc in
            DispatchQueue.main.async {
                self?.ready = false
                self?.onLog("LocalInklingBuilder stopped (status \(proc.terminationStatus))")
            }
        }
        do {
            try p.run()
            process = p
            stdin = inPipe.fileHandleForWriting
        } catch {
            onReady("Could not start LocalInklingBuilder: \(error.localizedDescription)")
        }
    }

    func build(_ request: String, lang: String? = nil) {
        let id = nextID
        nextID += 1
        var payload: [String: Any] = ["cmd": "build", "id": id, "request": request]
        if let lang { payload["lang"] = lang }
        send(payload)
    }

    func cancel() {
        send(["cmd": "cancel", "id": max(1, nextID - 1)])
    }

    func stop() {
        if process?.isRunning == true { process?.terminate() }
        process = nil
        stdin = nil
        ready = false
    }

    private func send(_ obj: [String: Any]) {
        guard let data = try? JSONSerialization.data(withJSONObject: obj),
              let stdin else { return }
        var line = data
        line.append(10)
        try? stdin.write(contentsOf: line)
    }

    private func received(_ data: Data, onReady: (String?) -> Void) {
        buffer.append(data)
        while let nl = buffer.firstIndex(of: 10) {
            let raw = buffer.prefix(upTo: nl)
            buffer.removeSubrange(...nl)
            guard let msg = try? JSONSerialization.jsonObject(with: raw) as? [String: Any],
                  let ev = msg["ev"] as? String else { continue }
            switch ev {
            case "ready":
                ready = true
                onLog("LocalInklingBuilder ready on 127.0.0.1:\(port)")
                onReady(nil)
            case "progress":
                if let detail = msg["detail"] as? String { onProgress(detail) }
            case "install":
                if let name = msg["name"] as? String,
                   let title = msg["title"] as? String,
                   let path = msg["path"] as? String {
                    onInstall(name, title, path)
                }
            case "done":
                let ok = msg["ok"] as? Bool ?? false
                let summary = msg["summary"] as? String ?? (ok ? "Build finished." : "Build failed.")
                onDone(ok, summary)
            default:
                break
            }
        }
    }
}
