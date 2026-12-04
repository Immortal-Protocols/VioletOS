// Local Inkling 2 Mini app builder bridge (replaces Codex.swift in local-only mode).
// Speaks newline-delimited JSON over stdio to `companion/mac/violet_builder/server.py`.
import Foundation
import Darwin

final class LocalInklingBuilder {
    var onProgress: (String) -> Void = { _ in }
    var onInstall: (String, String, String) -> Void = { _, _, _ in }  // name, title, path
    var onDone: (Bool, String) -> Void = { _, _ in }                  // ok, summary
    var onStop: () -> Void = {}
    var onLog: (String) -> Void = { _ in }

    private let repo: URL
    private let workspace: URL
    private let codexHome: URL
    private let port: Int
    private let architecture: String
    private var process: Process?
    private var stdin: FileHandle?
    private var buffer = Data()
    private var nextID = 1
    private(set) var ready = false

    init(repo: URL, workspace: URL, codexHome: URL, port: Int, architecture: String) {
        self.codexHome = codexHome
        self.architecture = architecture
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
        let workspace = self.workspace.resolvingSymlinksInPath()
        let tenants = workspace.deletingLastPathComponent().deletingLastPathComponent()
        // The harness runs generated Python in its smoke test and runs Cargo build
        // scripts. Both inherit this policy, including for phones paired later.
        let sandbox = """
        (version 1)
        (allow default)
        (deny file-read* (require-all (subpath (param "PHONES")) (require-not (subpath (param "WORKSPACE")))))
        (allow file-read-metadata (literal (param "PHONES")) (literal (param "TENANT")))
        (deny file-read* (subpath (param "LEGACY")) (subpath (param "CODEX")) (subpath (param "CHARIOT")))
        (deny file-write* (require-not (subpath (param "WORKSPACE"))))
        """
        p.executableURL = URL(fileURLWithPath: "/usr/bin/sandbox-exec")
        p.arguments = ["-D", "PHONES=" + tenants.path, "-D", "TENANT=" + workspace.deletingLastPathComponent().path,
                       "-D", "WORKSPACE=" + workspace.path,
                       "-D", "LEGACY=" + repo.appendingPathComponent("build/agent-workspace").resolvingSymlinksInPath().path,
                       "-D", "CODEX=" + codexHome.resolvingSymlinksInPath().path,
                       "-D", "CHARIOT=" + FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".chariot").path,
                       "-p", sandbox, py, server.path, "--workspace", workspace.path, "--port", String(port)]
        p.currentDirectoryURL = workspace
        var env = AgentSetupTool.withoutChariot(ProcessInfo.processInfo.environment)
        env["VIOLET_ARCH"] = architecture
        env["PYTHONUNBUFFERED"] = "1"
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        env["TMPDIR"] = workspace.appendingPathComponent("target/tmp").path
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
                guard let self, self.process === proc else { return }
                self.ready = false
                if !signalled { signalled = true; onReady("The local builder stopped before it was ready.") }
                self.onStop()
                self.onLog("LocalInklingBuilder stopped (status \(proc.terminationStatus))")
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
        if let process, process.isRunning {
            let pid = process.processIdentifier
            if getpgid(pid) == pid { killpg(pid, SIGTERM) }
            else { process.terminate() }
        }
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
