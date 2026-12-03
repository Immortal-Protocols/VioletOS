// The local Inkling 2 Mini app builder (in place of Codex.swift when everything runs on this Mac).
// Newline-delimited JSON over stdio with companion/mac/violet_builder/server.py:
//   to the server: build, update, cancel, installed (the phone's install acknowledgement)
//   from it: ready, progress, install (it then waits for "installed"), done
import Foundation

final class LocalInklingBuilder {
    struct Progress {
        let phase: String   // brief, design, code, check, repair, install
        let attempt: Int
        let detail: String  // one sentence for the owner
    }

    var onProgress: (Int, Progress) -> Void = { _, _ in }                // build id
    var onInstall: (Int, String, String, String) -> Void = { _, _, _, _ in }  // build id, name, title, path
    var onDone: (Int, Bool, String) -> Void = { _, _, _ in }             // build id, ok, summary
    var onStopped: (String) -> Void = { _ in }                           // the server exited
    var onLog: (String) -> Void = { _ in }

    private let repo: URL
    private let workspace: URL
    private let port: Int
    private let logFile: URL
    private var process: Process?
    private var stdin: FileHandle?
    private var buffer = Data()
    private var nextID = 1
    private(set) var ready = false
    /// It answered "ready" at some point: an exit after that is a crash, not a failed start.
    private(set) var wasReady = false

    /// `port` is the build lane's server; the builder's stderr goes to `log`.
    init(repo: URL, workspace: URL, port: Int, log: URL) {
        self.repo = repo
        self.workspace = workspace
        self.port = port
        logFile = log
    }

    func start(_ onReady: @escaping (String?) -> Void) {
        let py = ProcessInfo.processInfo.environment["VIOLET_HOST_PYTHON"] ?? "/opt/homebrew/bin/python3.12"
        let server = repo.appendingPathComponent("companion/mac/violet_builder/server.py")
        guard FileManager.default.isExecutableFile(atPath: py),
              FileManager.default.fileExists(atPath: server.path) else {
            return onReady("The local builder needs \(py) and violet_builder/server.py.")
        }
        let p = Process()
        p.executableURL = URL(fileURLWithPath: py)
        p.arguments = [server.path, "--workspace", workspace.path, "--port", String(port), "--host-python", py]
        p.currentDirectoryURL = workspace
        var env = ProcessInfo.processInfo.environment
        env["PYTHONUNBUFFERED"] = "1"
        p.environment = env
        let inPipe = Pipe(), outPipe = Pipe()
        p.standardInput = inPipe
        p.standardOutput = outPipe
        FileManager.default.createFile(atPath: logFile.path, contents: nil)
        p.standardError = (try? FileHandle(forWritingTo: logFile)) ?? FileHandle.nullDevice
        var signalled = false
        let signal: (String?) -> Void = { err in
            if !signalled { signalled = true; onReady(err) }
        }
        outPipe.fileHandleForReading.readabilityHandler = { [weak self] h in
            let d = h.availableData
            if d.isEmpty { h.readabilityHandler = nil; return }
            DispatchQueue.main.async { self?.received(d, onReady: signal) }
        }
        p.terminationHandler = { [weak self] proc in
            DispatchQueue.main.async {
                guard let self, self.process === proc else { return }
                self.process = nil
                self.stdin = nil
                self.ready = false
                let why = "The local builder stopped (status \(proc.terminationStatus)); see \(self.logFile.lastPathComponent)."
                self.onLog(why)
                signal(why)
                self.onStopped(why)
            }
        }
        do {
            try p.run()
            process = p
            stdin = inPipe.fileHandleForWriting
        } catch {
            signal("Could not start the local builder: \(error.localizedDescription)")
        }
    }

    /// Start a build; its id names it in the callbacks and in update, cancel and installed.
    func build(_ request: String, lang: String? = nil) -> Int {
        let id = nextID
        nextID += 1
        send(["cmd": "build", "id": id, "request": request, "lang": lang ?? NSNull()])
        return id
    }

    func update(_ id: Int, _ instruction: String) { send(["cmd": "update", "id": id, "instruction": instruction]) }
    func cancel(_ id: Int) { send(["cmd": "cancel", "id": id]) }
    /// The phone's answer to the build's install event; the server waits for it before "done".
    func installed(_ id: Int, ok: Bool, text: String) { send(["cmd": "installed", "id": id, "ok": ok, "text": text]) }

    func stop() {
        let p = process
        process = nil
        stdin = nil
        ready = false
        if p?.isRunning == true { p?.terminate() }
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
            let id = msg["id"] as? Int ?? 0
            switch ev {
            case "ready":
                ready = true
                wasReady = true
                onLog("LocalInklingBuilder ready, building on 127.0.0.1:\(port)")
                onReady(nil)
            case "progress":
                if let detail = msg["detail"] as? String {
                    onProgress(id, Progress(phase: msg["phase"] as? String ?? "", attempt: msg["attempt"] as? Int ?? 1,
                                            detail: detail))
                }
            case "install":
                if let name = msg["name"] as? String, let path = msg["path"] as? String {
                    onInstall(id, name, msg["title"] as? String ?? name, path)
                } else {
                    installed(id, ok: false, text: "The builder's install request had no app name or path.")
                }
            case "done":
                let ok = msg["ok"] as? Bool ?? false
                onDone(id, ok, msg["summary"] as? String ?? (ok ? "Build finished." : "Build failed."))
            default:
                break
            }
        }
    }
}
