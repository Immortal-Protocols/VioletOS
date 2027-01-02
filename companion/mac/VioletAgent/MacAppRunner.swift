import AppKit
import Combine
import Darwin
import Foundation
import SwiftUI

/// Builds (cached) and runs native VioletOS Rust/Python apps inside a live 720×1600 canvas in Violet Agent.
final class MacAppRunner: ObservableObject {
    enum State: Equatable {
        case idle
        case building(app: String, detail: String)
        case running(app: String)
        case failed(app: String, message: String)
    }

    static let width = 720
    static let height = 1600
    static let fbByteCount = width * height * 4

    @Published private(set) var state: State = .idle
    @Published private(set) var logs: [String] = []

    /// Notified on the main queue whenever the framebuffer has new pixels.
    var onFrame: ((CGImage) -> Void)?
    /// Called on the main queue when the running app invokes `violet::sys(...)`.
    var onSysCommand: ((String) -> String)?

    private let support: URL
    private let codexHome: URL
    private let sessions = URL(fileURLWithPath: "/private/tmp/violet-preview-" + String(getuid()), isDirectory: true)
    private let repo: URL
    private let workspace: URL

    private let hostQueue = DispatchQueue(label: "com.immortal.violet.mac-app-host", qos: .userInteractive)
    private let buildQueue = DispatchQueue(label: "com.immortal.violet.mac-app-build", qos: .userInitiated)
    private let fbLock = NSLock()

    private var launchSeq: UInt64 = 0
    private var process: Process?
    private var sessionDir: URL?
    private var fbFD: Int32 = -1
    private var fbPtr: UnsafeMutableRawPointer?
    private var renderPending = false

    private static let ignoreSigpipe: Void = {
        Darwin.signal(SIGPIPE, SIG_IGN)
    }()

    private var presentListenFD: Int32 = -1
    private var presentClientFD: Int32 = -1
    private var presentListenSource: DispatchSourceRead?
    private var presentClientSource: DispatchSourceRead?

    private var eventsListenFD: Int32 = -1
    private var eventsClientFD: Int32 = -1
    private var eventsListenSource: DispatchSourceRead?

    private var sysListenFD: Int32 = -1
    private var sysListenSource: DispatchSourceRead?
    private var sysClientSources: [Int32: DispatchSourceRead] = [:]

    private var activeAppName: String?
    private var stdoutPipe: Pipe?
    private var termObserver: NSObjectProtocol?

    private let colorSpace = CGColorSpaceCreateDeviceRGB()
    private let bitmapInfo = CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue)

    init(support: URL, repo: URL, workspace: URL, codexHome: URL) {
        self.codexHome = codexHome
        _ = Self.ignoreSigpipe
        self.support = support
        self.repo = repo
        self.workspace = workspace
        termObserver = NotificationCenter.default.addObserver(
            forName: NSApplication.willTerminateNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            self?.stop()
        }
    }

    deinit {
        if let termObserver { NotificationCenter.default.removeObserver(termObserver) }
        stop()
    }

    func launch(_ app: PhoneApp, source: AppSourceKind, phoneApps: [PhoneApp], agentUI: String, agentLine: String, locomoURLs: [String], locomoToken: String) {
        stop()
        launchSeq &+= 1
        let seq = launchSeq
        activeAppName = app.name
        logs.removeAll()
        state = .building(app: app.name, detail: "Preparing \(PhoneAppCatalog.displayLabel(for: app)) for Mac…")

        buildQueue.async { [weak self] in
            guard let self else { return }
            do {
                let executable = try self.prepareExecutable(for: source, appTitle: PhoneAppCatalog.displayLabel(for: app)) { msg in
                    DispatchQueue.main.async {
                        guard self.launchSeq == seq else { return }
                        self.state = .building(app: app.name, detail: msg)
                    }
                }
                DispatchQueue.main.async {
                    guard self.launchSeq == seq else { return }
                    self.startSession(
                        seq: seq,
                        app: app,
                        executable: executable,
                        source: source,
                        phoneApps: phoneApps,
                        agentUI: agentUI,
                        agentLine: agentLine,
                        locomoURLs: locomoURLs,
                        locomoToken: locomoToken
                    )
                }
            } catch {
                DispatchQueue.main.async {
                    guard self.launchSeq == seq else { return }
                    self.state = .failed(app: app.name, message: error.localizedDescription)
                }
            }
        }
    }

    func stop() {
        launchSeq &+= 1
        activeAppName = nil

        if let p = process {
            p.terminationHandler = nil
            if p.isRunning {
                p.terminate()
                let deadline = Date().addingTimeInterval(0.25)
                while p.isRunning && Date() < deadline {
                    usleep(10_000)
                }
                if p.isRunning {
                    AgentJail.forceStop(p)
                }
            }
            process = nil
        }

        stdoutPipe?.fileHandleForReading.readabilityHandler = nil
        stdoutPipe = nil

        let dirToClean = sessionDir
        sessionDir = nil

        hostQueue.sync {
            // Each DispatchSource closes its own FD inside its cancel handler once deregistered from kqueue.
            presentListenSource?.cancel(); presentListenSource = nil
            presentClientSource?.cancel(); presentClientSource = nil
            eventsListenSource?.cancel(); eventsListenSource = nil
            sysListenSource?.cancel(); sysListenSource = nil
            for (_, src) in sysClientSources { src.cancel() }
            sysClientSources.removeAll()

            if eventsClientFD >= 0 {
                Darwin.close(eventsClientFD)
                eventsClientFD = -1
            }
            presentListenFD = -1
            presentClientFD = -1
            eventsListenFD = -1
            sysListenFD = -1

            fbLock.lock()
            if let ptr = fbPtr {
                munmap(ptr, Self.fbByteCount)
                fbPtr = nil
            }
            if fbFD >= 0 {
                Darwin.close(fbFD)
                fbFD = -1
            }
            renderPending = false
            fbLock.unlock()
        }

        if let dirToClean {
            try? FileManager.default.removeItem(at: dirToClean)
        }
        state = .idle
    }

    func updateAgentState(ui: String, line: String) {
        guard let dir = sessionDir else { return }
        try? ui.write(to: dir.appendingPathComponent("agent_ui.txt"), atomically: true, encoding: .utf8)
        try? line.write(to: dir.appendingPathComponent("agent_line.txt"), atomically: true, encoding: .utf8)
    }

    func currentSnapshotImage() -> CGImage? {
        fbLock.lock()
        guard let ptr = fbPtr else {
            fbLock.unlock()
            return nil
        }
        let snapshot = Data(bytes: ptr, count: Self.fbByteCount)
        fbLock.unlock()
        return makeCGImage(from: snapshot)
    }

    func sendInputEvent(kind: UInt16, code: UInt16 = 0, x: Int32 = 0, y: Int32 = 0, value: Int32 = 0) {
        var packet = Data(count: 24)
        let ts = UInt64(DispatchTime.now().uptimeNanoseconds / 1000)
        packet.withUnsafeMutableBytes { raw in
            raw.storeBytes(of: ts.littleEndian, toByteOffset: 0, as: UInt64.self)
            raw.storeBytes(of: kind.littleEndian, toByteOffset: 8, as: UInt16.self)
            raw.storeBytes(of: code.littleEndian, toByteOffset: 10, as: UInt16.self)
            raw.storeBytes(of: x.littleEndian, toByteOffset: 12, as: Int32.self)
            raw.storeBytes(of: y.littleEndian, toByteOffset: 16, as: Int32.self)
            raw.storeBytes(of: value.littleEndian, toByteOffset: 20, as: Int32.self)
        }
        hostQueue.async { [weak self] in
            guard let self, self.eventsClientFD >= 0 else { return }
            let ok = packet.withUnsafeBytes { buf -> Bool in
                guard let base = buf.baseAddress else { return false }
                return self.writeAll(self.eventsClientFD, bytes: base, count: packet.count)
            }
            if !ok {
                Darwin.close(self.eventsClientFD)
                self.eventsClientFD = -1
            }
        }
    }

    // MARK: - Build / Cache

    private enum RunnerError: LocalizedError {
        case missingToolchain(String)
        case buildFailed(String)
        case sessionFailed(String)

        var errorDescription: String? {
            switch self {
            case .missingToolchain(let s): return s
            case .buildFailed(let s): return s
            case .sessionFailed(let s): return s
            }
        }
    }

    private func findCargo() -> URL? {
        let env = ProcessInfo.processInfo.environment
        let candidates = [
            HermeticToolchain.shared.cargoExecutable,
            env["CARGO"],
            repo.appendingPathComponent("build/host-tools/cargo/bin/cargo").path,
            NSHomeDirectory() + "/.cargo/bin/cargo",
            "/opt/homebrew/bin/cargo",
            "/usr/local/bin/cargo",
        ].compactMap { $0 }
        return candidates
            .first { FileManager.default.isExecutableFile(atPath: $0) }
            .map { URL(fileURLWithPath: $0) }
    }

    private func findPython() -> URL? {
        let env = ProcessInfo.processInfo.environment
        let candidates = [
            HermeticToolchain.shared.pythonExecutable,
            env["VIOLET_HOST_PYTHON"],
            "/opt/homebrew/bin/python3.12",
            "/opt/homebrew/bin/python3",
            "/usr/local/bin/python3.12",
            "/usr/bin/python3",
        ].compactMap { $0 }
        return candidates
            .first { FileManager.default.isExecutableFile(atPath: $0) }
            .map { URL(fileURLWithPath: $0) }
    }

    private func newestMtime(in dir: URL) -> Date {
        let fm = FileManager.default
        var newest = Date.distantPast
        let keys: Set<URLResourceKey> = [.contentModificationDateKey, .isDirectoryKey]
        guard let en = fm.enumerator(at: dir, includingPropertiesForKeys: Array(keys)) else { return newest }
        for case let url as URL in en {
            if url.lastPathComponent == "target" || url.lastPathComponent.hasPrefix(".") {
                en.skipDescendants()
                continue
            }
            let vals = try? url.resourceValues(forKeys: keys)
            if vals?.isDirectory == true { continue }
            if let d = vals?.contentModificationDate, d > newest { newest = d }
        }
        return newest
    }

    /// Cargo build scripts and native/Python previews run on the Mac, inside `AgentJail`: not Violet Agent's TCC
    /// grants, nothing of the person's beyond the roots named here, no other phone's data. A build has no network;
    /// a preview may reach its backend.
    private func confine(_ process: Process, writable: [URL], readable: [URL], network: AgentJail.Network) {
        let toolchain = HermeticToolchain.shared.buildEnvironment(support: support)["VIOLET_TOOLCHAIN_DIR"]
        var policy = AgentJail.buildPolicy(
            workspace: writable[0], writable: Array(writable.dropFirst()), repo: repo,
            toolchain: toolchain.map { URL(fileURLWithPath: $0) },
            readable: readable + [workspace, Bundle.main.bundleURL]
                + [findPython(), findCargo()].compactMap { $0.map { AgentJail.installRoot($0.path) } },
            closed: [codexHome, FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".chariot")])
        policy.network = network
        AgentJail.confine(process, policy: policy)
    }

    private func resolvedBackendURL(for name: String, appDir: URL) -> String? {
        let localFile = appDir.appendingPathComponent("backend_url.txt")
        if let raw = try? String(contentsOf: localFile, encoding: .utf8) {
            let clean = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            if clean.hasPrefix("https://") { return clean.hasSuffix("/") ? String(clean.dropLast()) : clean }
        }
        return ChariotApps.backendURL(for: name, workspace: workspace)
    }

    private func prepareExecutable(for source: AppSourceKind, appTitle: String, progress: @escaping (String) -> Void) throws -> URL {
        switch source {
        case .python(let name, let script, _):
            guard FileManager.default.fileExists(atPath: script.path) else {
                throw RunnerError.sessionFailed("Python script missing at \(script.path)")
            }
            guard findPython() != nil else {
                throw RunnerError.missingToolchain("Python 3 is not installed on this Mac.")
            }
            if let text = try? String(contentsOf: script, encoding: .utf8),
               text.contains("@VIOLET_APP_BASE_URL@"),
               let backendURL = resolvedBackendURL(for: name, appDir: script.deletingLastPathComponent()) {
                let stagedDir = support.appendingPathComponent("host-apps/python", isDirectory: true)
                try FileManager.default.createDirectory(at: stagedDir, withIntermediateDirectories: true)
                let staged = stagedDir.appendingPathComponent("\(name).py")
                try text.replacingOccurrences(of: "@VIOLET_APP_BASE_URL@", with: backendURL)
                    .write(to: staged, atomically: true, encoding: .utf8)
                return staged
            }
            return script

        case .rustWorkspace(let name, let manifest, let pkgDir),
             .rustOpen(let name, let manifest, let pkgDir):
            let isOpen = if case .rustOpen = source { true } else { false }
            let targetDir = support.appendingPathComponent(isOpen ? "host-apps/open-target" : "host-apps/target")
            let releaseDir = targetDir.appendingPathComponent("release")
            let binary = releaseDir.appendingPathComponent(name)
            let dylib = releaseDir.appendingPathComponent("libviolet_host_shim.dylib")
            let urlStamp = releaseDir.appendingPathComponent("\(name).backend-url")
            let backendURL = isOpen ? nil : resolvedBackendURL(for: name, appDir: pkgDir)
            let previousURL = (try? String(contentsOf: urlStamp, encoding: .utf8))?.trimmingCharacters(in: .whitespacesAndNewlines)

            let fm = FileManager.default
            try fm.createDirectory(at: targetDir, withIntermediateDirectories: true)

            let violetLib = repo.appendingPathComponent("apps/lib/violet")
            let srcMtime = max(newestMtime(in: pkgDir), newestMtime(in: violetLib))
            if let binDate = (try? binary.resourceValues(forKeys: [.contentModificationDateKey]))?.contentModificationDate,
               fm.fileExists(atPath: dylib.path),
               binDate >= srcMtime,
               (backendURL ?? "") == (previousURL ?? "") {
                return binary
            }

            guard let cargo = findCargo() else {
                throw RunnerError.missingToolchain("Rust toolchain (cargo) not found on this Mac.")
            }
            let cargoBin = cargo.deletingLastPathComponent()
            let rustc = cargoBin.appendingPathComponent("rustc")

            progress("Building \(appTitle) natively for Mac…")
            let p = Process()
            p.executableURL = cargo
            p.currentDirectoryURL = pkgDir
            p.arguments = [
                "build",
                "--offline",
                "--release",
                "--manifest-path", manifest.path,
                "--target-dir", targetDir.path,
            ]
            var env = HermeticToolchain.shared.buildEnvironment(
                base: ProcessInfo.processInfo.environment,
                workspace: workspace,
                support: AppDelegate.shared.support
            )
            let existingParts = (env["PATH"] ?? "/usr/bin:/bin:/usr/sbin:/sbin").split(separator: ":").map(String.init)
            var pathParts = [cargoBin.path] + existingParts.filter { $0 != cargoBin.path }
            for extra in ["/opt/homebrew/bin", "/usr/local/bin"] where !pathParts.contains(extra) {
                pathParts.append(extra)
            }
            env["PATH"] = pathParts.joined(separator: ":")
            if fm.isExecutableFile(atPath: rustc.path) {
                env["RUSTC"] = rustc.path
            }
            let wsCargoHome = workspace.appendingPathComponent(".cargo-home")
            if fm.fileExists(atPath: wsCargoHome.path) {
                env["CARGO_HOME"] = wsCargoHome.path
            }
            // Mac previews compile mac_shim.c against AudioToolbox & CoreFoundation; use Apple's clang/ld when available.
            if HermeticToolchain.shared.hostSDKAvailable {
                if (env["CC"] ?? "").isEmpty, fm.isExecutableFile(atPath: "/usr/bin/clang") {
                    env["CC"] = "/usr/bin/clang"
                }
                env.removeValue(forKey: "CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER")
            }
            env["VIOLET_MAC_HOST"] = "1"
            if let backendURL {
                env["VIOLET_APP_BASE_URL"] = backendURL
            }
            let extraFlags = "-C link-arg=-Wl,-rpath,@executable_path"
            if let prev = env["RUSTFLAGS"], !prev.isEmpty {
                env["RUSTFLAGS"] = "\(prev) \(extraFlags)"
            } else {
                env["RUSTFLAGS"] = extraFlags
            }
            let scratch = targetDir.appendingPathComponent("tmp", isDirectory: true)
            try? fm.createDirectory(at: scratch, withIntermediateDirectories: true)
            env["TMPDIR"] = scratch.path
            p.environment = AgentSetupTool.withoutChariot(env)
            // Cargo writes its target folder, the package's Cargo.lock, and (with no workspace CARGO_HOME) only the
            // locks and unpacked sources of the person's ~/.cargo.
            let cargoHome = env["CARGO_HOME"].map { URL(fileURLWithPath: $0) }
                ?? FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".cargo")
            let cargoWrites = env["CARGO_HOME"] != nil ? [cargoHome]
                : [".package-cache", ".package-cache-mutate", ".global-cache", "registry/src", "registry/index", "git/checkouts"]
                    .map { cargoHome.appendingPathComponent($0) }
            confine(p, writable: [targetDir, pkgDir] + cargoWrites, readable: [manifest.deletingLastPathComponent()], network: .none)

            let errPipe = Pipe()
            p.standardOutput = FileHandle.nullDevice
            p.standardError = errPipe
            try p.run()
            let errData = errPipe.fileHandleForReading.readDataToEndOfFile()
            p.waitUntilExit()

            guard p.terminationStatus == 0, fm.isExecutableFile(atPath: binary.path) else {
                let text = String(decoding: errData, as: UTF8.self)
                let tail = text.split(separator: "\n").suffix(12).joined(separator: "\n")
                throw RunnerError.buildFailed(tail.isEmpty ? "cargo build failed (\(p.terminationStatus))" : tail)
            }
            try? (backendURL ?? "").write(to: urlStamp, atomically: true, encoding: .utf8)
            return binary
        }
    }

    // MARK: - Session Hosting

    private func startSession(
        seq: UInt64,
        app: PhoneApp,
        executable: URL,
        source: AppSourceKind,
        phoneApps: [PhoneApp],
        agentUI: String,
        agentLine: String,
        locomoURLs: [String],
        locomoToken: String
    ) {
        let shortId = String(UUID().uuidString.prefix(8)).lowercased()
        let dir = sessions.appendingPathComponent(shortId, isDirectory: true)
        let dataRoot = support.appendingPathComponent("host-data", isDirectory: true)
        let fm = FileManager.default

        do {
            try fm.createDirectory(at: sessions, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
            try fm.createDirectory(at: dir, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
            sessionDir = dir
            try fm.createDirectory(at: dir.appendingPathComponent("apps/.icons"), withIntermediateDirectories: true)
            try fm.createDirectory(at: dir.appendingPathComponent("tmp"), withIntermediateDirectories: true)
            try fm.createDirectory(at: dataRoot.appendingPathComponent("data"), withIntermediateDirectories: true)

            // Populate virtual `/apps/.home`, `/apps/.icons/*`, `installed.txt`, and Locomo LAN endpoint.
            let homeLines = phoneApps.map { "\($0.name)\t\($0.title)" }.joined(separator: "\n") + "\n"
            try homeLines.write(to: dir.appendingPathComponent("apps/.home"), atomically: true, encoding: .utf8)
            let installedLines = phoneApps.filter { !$0.builtIn }.map {
                "\($0.name)\t\($0.bytes ?? 0)\t\($0.title)"
            }.joined(separator: "\n") + "\n.free\t67108864\n"
            try installedLines.write(to: dir.appendingPathComponent("installed.txt"), atomically: true, encoding: .utf8)

            let localIconsDir = support.appendingPathComponent("app-icons", isDirectory: true)
            if let entries = try? fm.contentsOfDirectory(at: localIconsDir, includingPropertiesForKeys: nil) {
                for iconURL in entries where ["jpg", "jpeg", "png"].contains(iconURL.pathExtension.lowercased()) {
                    let dst = dir.appendingPathComponent("apps/.icons").appendingPathComponent(iconURL.lastPathComponent)
                    try? fm.removeItem(at: dst)
                    try? fm.copyItem(at: iconURL, to: dst)
                }
            }

            if !locomoToken.isEmpty {
                var urls = locomoURLs
                if !urls.contains("http://127.0.0.1:19470") {
                    urls.insert("http://127.0.0.1:19470", at: 0)
                }
                if let epData = try? JSONSerialization.data(withJSONObject: ["urls": urls, "token": locomoToken]) {
                    try? epData.write(to: dir.appendingPathComponent("tmp/.locomo.endpoint"))
                }
            }

            try agentUI.write(to: dir.appendingPathComponent("agent_ui.txt"), atomically: true, encoding: .utf8)
            try agentLine.write(to: dir.appendingPathComponent("agent_line.txt"), atomically: true, encoding: .utf8)

            let fbURL = dir.appendingPathComponent("screen.bgra")
            let fd = Darwin.open(fbURL.path, O_CREAT | O_RDWR | O_TRUNC, 0o600)
            guard fd >= 0 else { throw RunnerError.sessionFailed("Could not create shared screen buffer.") }
            guard ftruncate(fd, off_t(Self.fbByteCount)) == 0 else {
                Darwin.close(fd)
                throw RunnerError.sessionFailed("Could not size shared screen buffer.")
            }
            guard let ptr = mmap(nil, Self.fbByteCount, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0),
                  ptr != MAP_FAILED else {
                Darwin.close(fd)
                throw RunnerError.sessionFailed("Could not mmap shared screen buffer.")
            }
            memset(ptr, 0, Self.fbByteCount)

            fbLock.lock()
            fbFD = fd
            fbPtr = ptr
            fbLock.unlock()

            let pListen = try listenUnixSocket(at: dir.appendingPathComponent("present.sock"))
            let eListen = try listenUnixSocket(at: dir.appendingPathComponent("events.sock"))
            let sListen = try listenUnixSocket(at: dir.appendingPathComponent("sys.sock"))

            hostQueue.sync {
                presentListenFD = pListen
                eventsListenFD = eListen
                sysListenFD = sListen
                installListeners(seq: seq)
            }

            let child = Process()
            var env = ProcessInfo.processInfo.environment
            env["VIOLET_HOST_SESSION"] = dir.path
            env["VIOLET_HOST_DATA"] = dataRoot.path
            env["VIOLET_HOST_APP"] = app.name
            if case .python(_, let script, let ws) = source {
                guard let py = findPython() else {
                    throw RunnerError.missingToolchain("Python 3 not found.")
                }
                child.executableURL = py
                child.arguments = [script.path]
                child.currentDirectoryURL = script.deletingLastPathComponent()
                let pylib = ws.appendingPathComponent("pylib").path
                let libPy = repo.appendingPathComponent("apps/lib/python").path
                env["PYTHONPATH"] = "\(libPy):\(pylib)"
                env["PYTHONDONTWRITEBYTECODE"] = "1"
            } else {
                child.executableURL = executable
                child.currentDirectoryURL = dir
            }
            env["TMPDIR"] = dir.appendingPathComponent("tmp").path
            child.environment = AgentSetupTool.withoutChariot(env)
            confine(child, writable: [dir, dataRoot],
                    readable: [support.appendingPathComponent("host-apps"), executable.deletingLastPathComponent()],
                    network: .outbound)

            let out = Pipe()
            child.standardOutput = out
            child.standardError = out
            stdoutPipe = out
            out.fileHandleForReading.readabilityHandler = { [weak self] handle in
                let d = handle.availableData
                guard !d.isEmpty else {
                    handle.readabilityHandler = nil
                    return
                }
                let text = String(decoding: d, as: UTF8.self)
                DispatchQueue.main.async {
                    guard let self, self.launchSeq == seq else { return }
                    for line in text.split(separator: "\n") {
                        self.logs.append(String(line))
                    }
                    if self.logs.count > 80 { self.logs.removeFirst(self.logs.count - 80) }
                }
            }

            child.terminationHandler = { [weak self] proc in
                DispatchQueue.main.async {
                    guard let self, self.launchSeq == seq else { return }
                    if case .running = self.state {
                        if proc.terminationStatus != 0 {
                            let tail = self.logs.last ?? "Exited with status \(proc.terminationStatus)"
                            self.state = .failed(app: app.name, message: tail)
                        } else {
                            _ = self.onSysCommand?("home")
                        }
                    }
                }
            }

            try child.run()
            process = child
            state = .running(app: app.name)
        } catch {
            stop()
            state = .failed(app: app.name, message: error.localizedDescription)
        }
    }

    private func listenUnixSocket(at url: URL) throws -> Int32 {
        let fd = Darwin.socket(AF_UNIX, SOCK_STREAM, 0)
        guard fd >= 0 else { throw RunnerError.sessionFailed("socket() failed") }
        _ = fcntl(fd, F_SETFL, fcntl(fd, F_GETFL) | O_NONBLOCK)
        unlink(url.path)

        var addr = sockaddr_un()
        addr.sun_family = sa_family_t(AF_UNIX)
        let bytes = Array(url.path.utf8CString)
        guard bytes.count <= MemoryLayout.size(ofValue: addr.sun_path) else {
            Darwin.close(fd)
            throw RunnerError.sessionFailed("Unix socket path too long: \(url.path)")
        }
        withUnsafeMutableBytes(of: &addr.sun_path) { dst in
            dst.copyBytes(from: bytes.map { UInt8(bitPattern: $0) })
        }
        let len = socklen_t(MemoryLayout<sockaddr_un>.size)
        let rc = withUnsafePointer(to: &addr) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { Darwin.bind(fd, $0, len) }
        }
        guard rc == 0, Darwin.listen(fd, 8) == 0 else {
            Darwin.close(fd)
            throw RunnerError.sessionFailed("bind/listen failed for \(url.lastPathComponent)")
        }
        return fd
    }

    private func setNoSigPipe(_ fd: Int32) {
        var one: Int32 = 1
        _ = setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &one, socklen_t(MemoryLayout<Int32>.size))
    }

    private func writeAll(_ fd: Int32, bytes: UnsafeRawPointer, count: Int) -> Bool {
        var written = 0
        var retries = 0
        while written < count {
            let n = Darwin.write(fd, bytes.advanced(by: written), count - written)
            if n > 0 {
                written += n
                retries = 0
                continue
            }
            if n < 0 {
                if errno == EINTR { continue }
                if (errno == EAGAIN || errno == EWOULDBLOCK) && retries < 25 {
                    retries += 1
                    usleep(1000)
                    continue
                }
            }
            return false
        }
        return true
    }

    private func installListeners(seq: UInt64) {
        let pfd = presentListenFD
        let pSrc = DispatchSource.makeReadSource(fileDescriptor: pfd, queue: hostQueue)
        pSrc.setEventHandler { [weak self] in self?.acceptPresent(seq: seq) }
        pSrc.setCancelHandler { Darwin.close(pfd) }
        pSrc.resume()
        presentListenSource = pSrc

        let efd = eventsListenFD
        let eSrc = DispatchSource.makeReadSource(fileDescriptor: efd, queue: hostQueue)
        eSrc.setEventHandler { [weak self] in self?.acceptEvents(seq: seq) }
        eSrc.setCancelHandler { Darwin.close(efd) }
        eSrc.resume()
        eventsListenSource = eSrc

        let sfd = sysListenFD
        let sSrc = DispatchSource.makeReadSource(fileDescriptor: sfd, queue: hostQueue)
        sSrc.setEventHandler { [weak self] in self?.acceptSys(seq: seq) }
        sSrc.setCancelHandler { Darwin.close(sfd) }
        sSrc.resume()
        sysListenSource = sSrc
    }

    private func acceptPresent(seq: UInt64) {
        guard presentListenFD >= 0 else { return }
        while true {
            let client = Darwin.accept(presentListenFD, nil, nil)
            if client < 0 { break }
            _ = fcntl(client, F_SETFL, fcntl(client, F_GETFL) | O_NONBLOCK)
            setNoSigPipe(client)
            presentClientSource?.cancel()
            presentClientSource = nil
            presentClientFD = client

            let src = DispatchSource.makeReadSource(fileDescriptor: client, queue: hostQueue)
            src.setEventHandler { [weak self] in self?.readPresent(client, seq: seq) }
            src.setCancelHandler { Darwin.close(client) }
            src.resume()
            presentClientSource = src
        }
    }

    private func readPresent(_ fd: Int32, seq: UInt64) {
        var buf = [UInt8](repeating: 0, count: 1024)
        var gotRect = false
        while true {
            let n = Darwin.read(fd, &buf, buf.count)
            if n > 0 {
                gotRect = true
                continue
            }
            if n == 0 {
                if presentClientFD == fd {
                    presentClientSource?.cancel()
                    presentClientSource = nil
                    presentClientFD = -1
                }
                break
            }
            if errno != EAGAIN && errno != EWOULDBLOCK && errno != EINTR {
                if presentClientFD == fd {
                    presentClientSource?.cancel()
                    presentClientSource = nil
                    presentClientFD = -1
                }
            }
            break
        }
        guard gotRect else { return }
        scheduleFramePush(seq: seq)
    }

    private func scheduleFramePush(seq: UInt64) {
        fbLock.lock()
        guard fbPtr != nil else {
            fbLock.unlock()
            return
        }
        if renderPending {
            fbLock.unlock()
            return
        }
        renderPending = true
        fbLock.unlock()

        DispatchQueue.main.async { [weak self] in
            guard let self, self.launchSeq == seq else { return }
            self.fbLock.lock()
            self.renderPending = false
            guard let ptr = self.fbPtr else {
                self.fbLock.unlock()
                return
            }
            let snapshot = Data(bytes: ptr, count: Self.fbByteCount)
            self.fbLock.unlock()
            if let img = self.makeCGImage(from: snapshot) {
                self.onFrame?(img)
            }
        }
    }

    private func makeCGImage(from data: Data) -> CGImage? {
        guard let provider = CGDataProvider(data: data as CFData) else { return nil }
        return CGImage(
            width: Self.width,
            height: Self.height,
            bitsPerComponent: 8,
            bitsPerPixel: 32,
            bytesPerRow: Self.width * 4,
            space: colorSpace,
            bitmapInfo: bitmapInfo,
            provider: provider,
            decode: nil,
            shouldInterpolate: true,
            intent: .defaultIntent
        )
    }

    private func acceptEvents(seq: UInt64) {
        guard eventsListenFD >= 0 else { return }
        while true {
            let client = Darwin.accept(eventsListenFD, nil, nil)
            if client < 0 { break }
            setNoSigPipe(client)
            if eventsClientFD >= 0 { Darwin.close(eventsClientFD) }
            eventsClientFD = client
            // Deliver initial FOCUS_GAINED (kind=7, value=1) once the app subscribes.
            DispatchQueue.main.async { [weak self] in
                guard let self, self.launchSeq == seq else { return }
                self.sendInputEvent(kind: 7, value: 1)
            }
        }
    }

    private func acceptSys(seq: UInt64) {
        guard sysListenFD >= 0 else { return }
        while true {
            let client = Darwin.accept(sysListenFD, nil, nil)
            if client < 0 { break }
            _ = fcntl(client, F_SETFL, fcntl(client, F_GETFL) | O_NONBLOCK)
            setNoSigPipe(client)
            let src = DispatchSource.makeReadSource(fileDescriptor: client, queue: hostQueue)
            // Use `[UInt8]` rather than `Data` so `startIndex` is always 0 after `removeFirst`.
            var rxBuffer: [UInt8] = []
            src.setEventHandler { [weak self] in
                guard let self else { return }
                var chunk = [UInt8](repeating: 0, count: 4096)
                while true {
                    let n = Darwin.read(client, &chunk, chunk.count)
                    if n > 0 {
                        rxBuffer.append(contentsOf: chunk[0..<n])
                        while rxBuffer.count >= 4 {
                            let len = Int(UInt32(rxBuffer[0])
                                | (UInt32(rxBuffer[1]) << 8)
                                | (UInt32(rxBuffer[2]) << 16)
                                | (UInt32(rxBuffer[3]) << 24))
                            guard len >= 0, len <= 65536 else {
                                self.closeSysClient(client)
                                return
                            }
                            guard rxBuffer.count >= 4 + len else { break }
                            let cmd = String(decoding: rxBuffer[4..<(4 + len)], as: UTF8.self)
                            rxBuffer.removeFirst(4 + len)
                            let reply = self.resolveSysCommand(cmd, seq: seq)
                            let rBytes = Array(reply.utf8)
                            var out = [UInt8](repeating: 0, count: 4 + rBytes.count)
                            let rLen = UInt32(rBytes.count)
                            out[0] = UInt8(rLen & 0xff)
                            out[1] = UInt8((rLen >> 8) & 0xff)
                            out[2] = UInt8((rLen >> 16) & 0xff)
                            out[3] = UInt8((rLen >> 24) & 0xff)
                            if !rBytes.isEmpty {
                                out.replaceSubrange(4..<(4 + rBytes.count), with: rBytes)
                            }
                            let wrote = out.withUnsafeBytes { buf -> Bool in
                                guard let base = buf.baseAddress else { return false }
                                return self.writeAll(client, bytes: base, count: out.count)
                            }
                            if !wrote {
                                self.closeSysClient(client)
                                return
                            }
                        }
                    } else if n == 0 {
                        self.closeSysClient(client)
                        return
                    } else {
                        if errno != EAGAIN && errno != EWOULDBLOCK && errno != EINTR {
                            self.closeSysClient(client)
                        }
                        return
                    }
                }
            }
            src.setCancelHandler { Darwin.close(client) }
            src.resume()
            sysClientSources[client] = src
        }
    }

    private func closeSysClient(_ fd: Int32) {
        sysClientSources.removeValue(forKey: fd)?.cancel()
    }

    private func resolveSysCommand(_ raw: String, seq: UInt64) -> String {
        let cmd = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if cmd.hasPrefix("consent ") {
            return "allow\n"
        }
        if cmd == "time" {
            return "synced=1 age=0\n"
        }
        if cmd == "get time.city" {
            return "0\n"
        }
        if cmd == "wifi" {
            return "state=idle connected=1 ssid=56696f6c65744d6163 hosting=0 last=- keys=8 td=0\n"
        }
        if cmd == "status" {
            return "listening=1 battery=100 wifi=up volume=12 headphones=0\n"
        }
        if cmd == "power" {
            return "battery=100 charge=full\n"
        }
        if cmd == "power accel" {
            return "x=0 y=0 z=980\n"
        }
        if cmd == "brightness" {
            return "100\n"
        }
        if cmd == "running" {
            let name = activeAppName ?? ""
            return name.isEmpty ? "\n" : "/apps/\(name)\n"
        }
        if cmd == "installed", let dir = sessionDir,
           let text = try? String(contentsOf: dir.appendingPathComponent("installed.txt"), encoding: .utf8) {
            return text
        }
        if cmd == "get agent.ui", let dir = sessionDir,
           let text = try? String(contentsOf: dir.appendingPathComponent("agent_ui.txt"), encoding: .utf8) {
            return text + "\n"
        }
        if cmd == "get agent.line", let dir = sessionDir,
           let text = try? String(contentsOf: dir.appendingPathComponent("agent_line.txt"), encoding: .utf8) {
            return text + "\n"
        }

        if let _ = onSysCommand {
            DispatchQueue.main.async { [weak self] in
                guard let self, self.launchSeq == seq else { return }
                _ = self.onSysCommand?(cmd)
            }
        }
        return "ok\n"
    }
}

/// High-FPS interactive 720×1600 canvas view forwarding mouse, trackpad scroll, and keyboard events to `MacAppRunner`.
struct MacHostCanvasView: NSViewRepresentable {
    @ObservedObject var runner: MacAppRunner

    func makeNSView(context: Context) -> MacCanvasNSView {
        let view = MacCanvasNSView(runner: runner)
        runner.onFrame = { [weak view] img in
            view?.displayFrame(img)
        }
        if let initial = runner.currentSnapshotImage() {
            view.displayFrame(initial)
        }
        return view
    }

    func updateNSView(_ nsView: MacCanvasNSView, context: Context) {
        nsView.runner = runner
        runner.onFrame = { [weak nsView] img in
            nsView?.displayFrame(img)
        }
    }
}

final class MacCanvasNSView: NSView {
    var runner: MacAppRunner
    private var dragging = false
    private var scrollActive = false
    private var scrollPos = CGPoint(x: 360, y: 800)
    private var scrollEndTimer: Timer?

    init(runner: MacAppRunner) {
        self.runner = runner
        super.init(frame: .zero)
        wantsLayer = true
        layer?.contentsGravity = .resizeAspect
        layer?.backgroundColor = NSColor(srgbRed: 0.08, green: 0.08, blue: 0.09, alpha: 1).cgColor
        layer?.magnificationFilter = .trilinear
        layer?.minificationFilter = .trilinear
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    deinit {
        scrollEndTimer?.invalidate()
    }

    override func viewWillMove(toWindow newWindow: NSWindow?) {
        super.viewWillMove(toWindow: newWindow)
        if newWindow == nil {
            finishScroll()
        }
    }

    override var acceptsFirstResponder: Bool { true }

    func displayFrame(_ image: CGImage) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        layer?.contents = image
        CATransaction.commit()
    }

    private func phonePoint(from event: NSEvent) -> (Int32, Int32) {
        let local = convert(event.locationInWindow, from: nil)
        let w = max(bounds.width, 1)
        let h = max(bounds.height, 1)
        let nx = (local.x / w).clamped(to: 0...1)
        // NSView origin is bottom-left; VioletOS canvas origin is top-left.
        let ny = (1.0 - local.y / h).clamped(to: 0...1)
        let px = Int32((nx * CGFloat(MacAppRunner.width - 1)).rounded())
        let py = Int32((ny * CGFloat(MacAppRunner.height - 1)).rounded())
        return (px, py)
    }

    override func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        dragging = true
        let (x, y) = phonePoint(from: event)
        runner.sendInputEvent(kind: 1, x: x, y: y) // TOUCH_DOWN
    }

    override func mouseDragged(with event: NSEvent) {
        guard dragging else { return }
        let (x, y) = phonePoint(from: event)
        runner.sendInputEvent(kind: 2, x: x, y: y) // TOUCH_MOVE
    }

    override func mouseUp(with event: NSEvent) {
        guard dragging else { return }
        dragging = false
        let (x, y) = phonePoint(from: event)
        runner.sendInputEvent(kind: 3, x: x, y: y) // TOUCH_UP
    }

    override func scrollWheel(with event: NSEvent) {
        // Let VioletOS's Compositor handle fling inertia natively when trackpad lifts.
        if event.hasPreciseScrollingDeltas && event.momentumPhase != [] {
            return
        }
        let scale: CGFloat = event.hasPreciseScrollingDeltas ? 2.2 : 18.0
        let dx = event.scrollingDeltaX * scale
        let dy = event.scrollingDeltaY * scale

        if !scrollActive || event.phase == .began {
            let (px, py) = phonePoint(from: event)
            scrollPos = CGPoint(x: CGFloat(px), y: CGFloat(py))
            scrollActive = true
            runner.sendInputEvent(kind: 1, x: Int32(scrollPos.x), y: Int32(scrollPos.y))
        }

        scrollPos.x = (scrollPos.x + dx).clamped(to: 8...CGFloat(MacAppRunner.width - 8))
        scrollPos.y = (scrollPos.y + dy).clamped(to: 80...CGFloat(MacAppRunner.height - 8))
        runner.sendInputEvent(kind: 2, x: Int32(scrollPos.x), y: Int32(scrollPos.y))

        scrollEndTimer?.invalidate()
        if event.phase == .ended || event.phase == .cancelled {
            finishScroll()
        } else {
            scrollEndTimer = Timer.scheduledTimer(withTimeInterval: 0.11, repeats: false) { [weak self] _ in
                self?.finishScroll()
            }
        }
    }

    private func finishScroll() {
        scrollEndTimer?.invalidate()
        scrollEndTimer = nil
        guard scrollActive else { return }
        scrollActive = false
        runner.sendInputEvent(kind: 3, x: Int32(scrollPos.x), y: Int32(scrollPos.y))
    }

    override func keyDown(with event: NSEvent) {
        if event.modifierFlags.contains(.command) {
            super.keyDown(with: event)
            return
        }
        switch event.keyCode {
        case 51: // Backspace / Delete
            runner.sendInputEvent(kind: 4, code: 0x12a) // KEY_BACKSPACE
            return
        case 36, 76: // Return / Enter
            runner.sendInputEvent(kind: 4, code: 0x128) // KEY_ENTER
            return
        default:
            break
        }
        guard let chars = event.characters else { return }
        for scalar in chars.unicodeScalars where scalar.value >= 32 && scalar.value != 127 {
            runner.sendInputEvent(kind: 8, value: Int32(scalar.value)) // EVENT_TEXT
        }
    }
}

private extension Comparable {
    func clamped(to range: ClosedRange<Self>) -> Self {
        min(max(self, range.lowerBound), range.upperBound)
    }
}
