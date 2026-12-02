// A trial grant comes exclusively from the companion launch environment.
// One writable workspace and a new release channel per app-server process.
import CryptoKit
import Darwin
import Foundation

struct TrialError: LocalizedError {
    let message: String
    init(_ message: String) { self.message = message }
    var errorDescription: String? { message }
}

final class TrialRelease {
    let agent: String
    let repository: String
    let app: String
    let arch: String
    var url: String { "https://agent-" + agent.replacingOccurrences(of: "-", with: "") + ".apps.chariots.sh/" + agent + "/" + app }
    let workspace: URL
    private let directory: URL
    private var lock: Int32 = -1
    private var process: Process?
    static let permissionID = "violet_app_trial"

    init?(repo: URL, environment env: [String: String]) throws {
        let keys = ["VIOLET_TRIAL_AGENT", "VIOLET_TRIAL_REPOSITORY", "VIOLET_TRIAL_APP", "VIOLET_TRIAL_ARCH"]
        guard keys.contains(where: { env[$0] != nil }) else { return nil }
        guard let agent = env[keys[0]].flatMap(UUID.init(uuidString:)),
              let repository = env[keys[1]], repository.range(of: #"\A[A-Za-z0-9-]+/[A-Za-z0-9_.-]+\z"#, options: .regularExpression) != nil,
              let app = env[keys[2]], app.range(of: #"\A[a-z0-9][a-z0-9-]{0,11}\z"#, options: .regularExpression) != nil,
              let arch = env[keys[3]], ["aarch64", "x86_64"].contains(arch) else {
            throw TrialError("Set a test agent UUID, owner/repository, app ID and server architecture for the Chariot trial.")
        }
        self.agent = agent.uuidString.lowercased()
        self.repository = repository.lowercased()
        self.app = app
        self.arch = arch
        let key = [self.agent, self.repository, app].joined(separator: "/")
        let hash = SHA256.hash(data: Data(key.utf8)).map { String(format: "%02x", $0) }.joined()
        directory = repo.appendingPathComponent("build/chariot-trials/" + hash)
        workspace = directory.appendingPathComponent("workspace")
    }

    func prepare(repo: URL) throws {
        let fm = FileManager.default
        try fm.createDirectory(at: directory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let fd = open(directory.appendingPathComponent("lock").path, O_RDWR | O_CREAT | O_CLOEXEC | O_NOFOLLOW, 0o600)
        guard fd >= 0 else { throw TrialError("Could not open the trial workspace lock.") }
        guard flock(fd, LOCK_EX | LOCK_NB) == 0 else {
            close(fd)
            throw TrialError("Another companion is using this app’s trial workspace.")
        }
        lock = fd
        // Never run unsandboxed setup on sources or Cargo configuration previously edited by a builder.
        if fm.fileExists(atPath: workspace.path) { return }
        let staging = directory.appendingPathComponent(UUID().uuidString)
        defer { try? fm.removeItem(at: staging) }
        let setup = Process()
        setup.executableURL = URL(fileURLWithPath: "/usr/bin/python3")
        setup.arguments = [repo.appendingPathComponent("tools/agent_build.py").path, "setup", staging.path]
        setup.standardOutput = FileHandle.nullDevice
        setup.standardError = FileHandle.nullDevice
        try setup.run()
        setup.waitUntilExit()
        guard setup.terminationStatus == 0 else { throw TrialError("Could not prepare the Chariot trial workspace.") }
        try fm.moveItem(at: staging, to: workspace)
    }

    func bind(account: String) throws {
        let owner = directory.appendingPathComponent("owner")
        if FileManager.default.fileExists(atPath: owner.path) {
            guard try String(contentsOf: owner, encoding: .utf8) == account else {
                throw TrialError("This test target belongs to the previous Chariot account. Select the current account’s test agent and reopen the companion.")
            }
        } else {
            try account.write(to: owner, atomically: true, encoding: .utf8)
        }
    }

    func startBroker(cli: String, repo: URL, releaseResult: @escaping (Bool) -> Void, exited: @escaping () -> Void) throws -> String {
        stopBroker()
        let name = ".violet-release-" + UUID().uuidString
        let channel = workspace.appendingPathComponent(name)
        try FileManager.default.createDirectory(at: channel, withIntermediateDirectories: false,
                                                attributes: [.posixPermissions: 0o700])
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/usr/bin/python3")
        p.arguments = ["-B", "-E", "-s", "-u", repo.appendingPathComponent("tools/chariot-host/deploy.py").path,
                       "broker", agent, repository, app, channel.path, "--parent-pid", String(getpid())]
        var env = ProcessInfo.processInfo.environment
        env["VIOLET_CHARIOT"] = cli
        env.removeValue(forKey: "VIOLET_CHARIOT_SSH")
        p.environment = env
        let pipe = Pipe()
        p.standardOutput = pipe
        p.standardError = FileHandle.nullDevice
        p.standardInput = FileHandle.nullDevice
        // Single-line receipts from the trusted broker. A read can split or combine lines.
        var pending = Data()
        pipe.fileHandleForReading.readabilityHandler = { [weak self, weak p] handle in
            let data = handle.availableData
            if data.isEmpty { handle.readabilityHandler = nil; return }
            DispatchQueue.main.async {
                guard let p, self?.process === p else { return }
                pending.append(data)
                while let newline = pending.firstIndex(of: 10) {
                    let line = String(decoding: pending[..<newline], as: UTF8.self)
                    pending.removeSubrange(...newline)
                    if line == "released" || line == "failed" { releaseResult(line == "released") }
                }
            }
        }
        p.terminationHandler = { [weak self] proc in
            DispatchQueue.main.async {
                guard self?.process === proc else { return }
                self?.process = nil
                exited()
            }
        }
        try p.run()
        process = p
        return """
        This session is the shared Chariot trial for \(repository), app \(app). Work in this app's folders on every edit.
        When creating or changing its Rust backend, use ./build-server \(app) \(arch), then ./release BINARY --channel \(name).
        For a client-only edit to an app with a working backend, reuse its deployed route at \(url). Skip building and releasing its server.
        Use VIOLET_APP_BASE_URL=URL ./build \(app) and install the client. Keep the repository reusable using the URL placeholder.
        Prefer Python for new phone clients, respect an explicit request for Rust and retain the client language on edits.
        Use install_app and report the release and phone install results separately. Publish only on an explicit user request through Rose.
        """
    }

    func installFile(_ file: URL, app name: String) -> Data? {
        let prefix = workspace.appendingPathComponent("target").path + "/"
        guard name == app, file.path.hasPrefix(prefix) else { return nil }
        // Keep the privileged paired-link reader inside the builder's artifact directory.
        let base = open(workspace.path, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC)
        guard base >= 0 else { return nil }
        defer { close(base) }
        let relative = String(file.path.dropFirst(workspace.path.count + 1))
        let fd = openat(base, relative, O_RDONLY | O_NOFOLLOW_ANY | O_NONBLOCK | O_CLOEXEC)
        guard fd >= 0 else { return nil }
        let handle = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        var info = stat()
        guard fstat(fd, &info) == 0, info.st_mode & S_IFMT == S_IFREG,
              let data = try? handle.readToEnd(),
              data.starts(with: [0x7f, 0x45, 0x4c, 0x46]) || data.starts(with: Data("#!/bin/python3".utf8)) else { return nil }
        return data
    }

    func stopBroker() {
        let p = process
        process = nil
        if let p, p.isRunning { p.terminate(); p.waitUntilExit() }
    }

    deinit {
        stopBroker()
        if lock >= 0 { close(lock) }
    }
}

extension TrialRelease {
    /// Keep Chariot and other home-directory credentials outside every trial tool process.
    /// Builds read the checkout and installed compilers and write under their one workspace.
    static func permissionArguments(repo: URL) -> [String] {
        let home = FileManager.default.homeDirectoryForCurrentUser
        var paths = [repo.resolvingSymlinksInPath().path, "/opt/homebrew", "/usr/local",
                     "/Applications/Xcode.app", "/Library/Developer", home.appendingPathComponent(".rustup").path,
                     home.appendingPathComponent(".cargo/bin").path, home.appendingPathComponent("Library/Android/sdk/ndk").path]
        let env = ProcessInfo.processInfo.environment
        for key in ["ANDROID_NDK_HOME", "VIOLET_SERVER_SYSROOT"] {
            if let path = env[key], path.hasPrefix("/") { paths.append(URL(fileURLWithPath: path).resolvingSymlinksInPath().path) }
        }
        if let rustc = env["VIOLET_HOST_RUSTC"], rustc.hasPrefix("/") {
            paths.append(URL(fileURLWithPath: rustc).resolvingSymlinksInPath().deletingLastPathComponent().deletingLastPathComponent().path)
        }
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.withoutEscapingSlashes]
        let reads = Set(paths).sorted().map { path in
            let quoted = String(decoding: try! encoder.encode(path), as: UTF8.self)
            return quoted + " = \"read\""
        }.joined(separator: ", ")
        let filesystem = #"{ ":root" = "deny", ":minimal" = "read", ":workspace_roots" = { "." = "write" }, "# + reads + " }"
        return ["--strict-config", "-c", "default_permissions=\"\(permissionID)\"", "-c",
                "permissions.\(permissionID)={ extends = \":workspace\", filesystem = \(filesystem), network = { enabled = false } }"]
    }
}
