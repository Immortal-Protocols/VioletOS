// The VioletOS emulator inside the app: the same QEMU phone `make phone` opens (tools/run.py, the handset's look),
// with this app as its viewer. run.py starts the viewer with the path of the guest's RAM and reads touches from its
// output; a small script stands in for the SDL viewer, hands the path to the app and passes on the touches the app
// writes into a pipe. The app reads the 720 × 1600 frame straight from the guest's RAM (tools/emulator/viewer.c),
// so what the panel shows is the phone itself, not a picture of it.
import AppKit
import Combine
import QuartzCore
import SwiftUI

final class Emulator: ObservableObject {
    enum State: Equatable { case off, missing, starting, running, failed(String) }

    static let shared = Emulator()
    static let width = 720, height = 1600
    private static let pitch = width * 4
    /// where the frame sits in guest RAM (0x79450000 in the guest, RAM from 0x40000000)
    private static let frameOffset: off_t = 0x7945_0000 - 0x4000_0000
    private static let ramSize: off_t = 1024 * 1024 * 1024
    private static let srgbColorSpace = CGColorSpace(name: CGColorSpace.sRGB)!

    @Published private(set) var state: State = .off

    private let lifecycleQueue = DispatchQueue(label: "violet.emulator.lifecycle", qos: .userInitiated)
    private let frameQueue = DispatchQueue(label: "violet.emulator.frame", qos: .userInteractive)

    // Thread-safe launch generation & stopping flag to guard async lifecycle/frame callbacks without main.sync.
    private let stateLock = NSLock()
    private var _launchGeneration = 0
    private var _stopping = false

    // Main-thread owned runtime handles & direct CALayer sinks.
    private var process: Process?
    private var folder: URL?
    private var touches: FileHandle?
    private var netRelay: EmulatorNetRelay?
    private var latestFrame: CGImage?
    private final class WeakLayer {
        weak var layer: CALayer?
        init(_ layer: CALayer) { self.layer = layer }
    }
    private var surfaceLayers: [ObjectIdentifier: WeakLayer] = [:]

    // `frameQueue`-owned framebuffer pump state (never touched on main thread).
    private var frameTimer: DispatchSourceTimer?
    private var frameMap: UnsafeMutableRawPointer?
    private var frameMapLength = 0
    private var frameRamPath: String?
    private var frameFolder: URL?
    private var frameGeneration = 0
    private var frameLastSeq: UInt32 = .max
    private var frameLastFull = Date.distantPast
    private var frameLastWritten = Date.distantPast
    private var frameHasRendered = false
    private var frameAwaitingProvisioning = false

    /// Bundled read-only emulator shipped inside the app (`Contents/Resources/Emulator` + `Contents/Helpers/emulator`).
    var bundled: BundledEmulatorSource? {
        BundledEmulatorSource.discover()
    }

    /// A VioletOS checkout with the emulator built (build/sel4/qemu-aarch64): VIOLET_EMULATOR_ROOT, the one you chose,
    /// or the local checkout if this app is running from one.
    var root: URL? {
        Self.discoverCheckoutRoot(
            hasLocalCheckout: AppDelegate.shared.hasLocalCheckout,
            repo: AppDelegate.shared.repo
        )
    }

    private static func discoverCheckoutRoot(hasLocalCheckout: Bool, repo: URL) -> URL? {
        let fm = FileManager.default
        let chosen = UserDefaults.standard.string(forKey: "emulatorRoot").map { URL(fileURLWithPath: $0) }
        let env = ProcessInfo.processInfo.environment["VIOLET_EMULATOR_ROOT"].map { URL(fileURLWithPath: $0) }
        let localCheckout = hasLocalCheckout ? repo : nil
        return [env, chosen, localCheckout].compactMap { $0 }.first {
            fm.fileExists(atPath: $0.appendingPathComponent("tools/run.py").path)
                && fm.fileExists(atPath: $0.appendingPathComponent("build/sel4/qemu-aarch64/qemu64.json").path)
        }
    }

    var on: Bool { state == .starting || state == .running }

    /// a Python new enough for the build tools: the checkout's own venv first, then uv's, Homebrew's, or system Python
    static func python(in root: URL?) -> String? {
        let home = NSHomeDirectory()
        let candidates = [root.map { $0.appendingPathComponent("build/sel4/venv/bin/python3").path },
                          home + "/.local/bin/python3.12", home + "/.local/bin/python3.13",
                          "/opt/homebrew/bin/python3.12", "/opt/homebrew/bin/python3",
                          "/usr/local/bin/python3", "/usr/bin/python3"]
        return candidates.compactMap { $0 }.first { FileManager.default.isExecutableFile(atPath: $0) }
    }

    // MARK: Generation helpers

    private func beginGeneration() -> Int {
        stateLock.lock()
        defer { stateLock.unlock() }
        _launchGeneration += 1
        _stopping = false
        return _launchGeneration
    }

    private func cancelGeneration() -> Int {
        stateLock.lock()
        defer { stateLock.unlock() }
        _launchGeneration += 1
        _stopping = true
        return _launchGeneration
    }

    private func isCancelled(gen: Int) -> Bool {
        stateLock.lock()
        defer { stateLock.unlock() }
        return _launchGeneration != gen || _stopping
    }

    private func isStoppingFlag() -> Bool {
        stateLock.lock()
        defer { stateLock.unlock() }
        return _stopping
    }

    // MARK: Direct CALayer presentation

    func attachSurface(_ layer: CALayer) {
        let id = ObjectIdentifier(layer)
        surfaceLayers[id] = WeakLayer(layer)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        layer.contents = latestFrame
        CATransaction.commit()
    }

    func detachSurface(_ layer: CALayer) {
        surfaceLayers.removeValue(forKey: ObjectIdentifier(layer))
    }

    private func pushFrameToSurfaces(_ image: CGImage?) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        var stale: [ObjectIdentifier] = []
        for (id, weakBox) in surfaceLayers {
            if let layer = weakBox.layer {
                layer.contents = image
            } else {
                stale.append(id)
            }
        }
        CATransaction.commit()
        for id in stale {
            surfaceLayers.removeValue(forKey: id)
        }
    }

    // MARK: Lifecycle

    private struct LaunchContext {
        let support: URL
        let localCompanionDirectory: URL
        let macPublicKeyHex: String
        let pairingKeysAvailable: Bool
        let hasLocalCheckout: Bool
        let repo: URL
    }

    func start() {
        guard !on else { return }
        let gen = beginGeneration()
        state = .starting
        let host = AppDelegate.shared
        let ctx = LaunchContext(
            support: host.support,
            localCompanionDirectory: host.localCompanionDirectory,
            macPublicKeyHex: host.identity.publicKey.rawRepresentation.hex,
            pairingKeysAvailable: host.pairingKeysAvailable,
            hasLocalCheckout: host.hasLocalCheckout,
            repo: host.repo
        )
        lifecycleQueue.async { [weak self] in
            guard let self, !self.isCancelled(gen: gen) else { return }
            if let source = BundledEmulatorSource.discover() {
                self.startBundledOnLifecycleQueue(source, ctx: ctx, gen: gen)
                return
            }
            if let root = Self.discoverCheckoutRoot(hasLocalCheckout: ctx.hasLocalCheckout, repo: ctx.repo) {
                self.startFromCheckoutOnLifecycleQueue(root, ctx: ctx, gen: gen)
                return
            }
            DispatchQueue.main.async {
                guard !self.isCancelled(gen: gen) else { return }
                self.state = .missing
            }
        }
    }

    /// Launch the self-contained bundled QEMU + VioletOS image directly on `lifecycleQueue`
    /// (zero Python, zero Homebrew, zero repo checkout, zero main-thread blocking).
    private func startBundledOnLifecycleQueue(_ source: BundledEmulatorSource, ctx: LaunchContext, gen: Int) {
        let fm = FileManager.default
        let dir = fm.temporaryDirectory.appendingPathComponent("violet-emulator-\(UUID().uuidString.prefix(8))")
        var relay: EmulatorNetRelay?
        var stdinHandle: FileHandle?
        do {
            guard !isCancelled(gen: gen) else { return }
            let storage = try EmulatorStorage(supportDirectory: ctx.support).prepare()
            try fm.createDirectory(at: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])

            let existingState = EmulatorProvisioner.loadState(in: storage.directory)
            let needsProvisioning = ctx.pairingKeysAvailable
                && (existingState == nil || existingState?.macPublicKeyHex != ctx.macPublicKeyHex)
            if !needsProvisioning, let existingState {
                DispatchQueue.main.async { [weak self] in
                    guard let self, !self.isCancelled(gen: gen) else { return }
                    AppDelegate.shared.registerProvisionedEmulator(publicKeyHex: existingState.emulatorPublicKeyHex)
                }
            }

            let ramURL = dir.appendingPathComponent("guest.ram")
            let ramFD = open(ramURL.path, O_RDWR | O_CREAT | O_EXCL, 0o600)
            guard ramFD >= 0 else { throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO) }
            let truncRes = ftruncate(ramFD, Self.ramSize)
            close(ramFD)
            guard truncRes == 0 else { throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO) }

            guard !isCancelled(gen: gen) else {
                try? fm.removeItem(at: dir)
                return
            }

            let startedRelay = EmulatorNetRelay(ramURL: ramURL, localCompanionDirectory: ctx.localCompanionDirectory)
            try startedRelay.start()
            relay = startedRelay

            let qmpURL = dir.appendingPathComponent("power.sock")
            let stdinPipe = Pipe()
            stdinHandle = stdinPipe.fileHandleForWriting

            let p = Process()
            p.executableURL = source.qemuBinary
            p.arguments = BundledEmulatorCommand.arguments(
                source: source,
                storage: storage,
                ramURL: ramURL,
                qmpSocketURL: qmpURL
            )
            p.currentDirectoryURL = storage.directory
            p.environment = [
                "HOME": NSHomeDirectory(),
                "TMPDIR": fm.temporaryDirectory.path,
                "PATH": "/usr/bin:/bin:/usr/sbin:/sbin",
            ]
            p.standardInput = stdinPipe
            let log = dir.appendingPathComponent("log")
            fm.createFile(atPath: log.path, contents: nil, attributes: [.posixPermissions: 0o600])
            p.standardError = try FileHandle(forWritingTo: log)
            p.standardOutput = FileHandle.nullDevice
            p.terminationHandler = { [weak self] terminated in
                guard let self else { return }
                self.lifecycleQueue.async {
                    let said = (try? String(contentsOf: log, encoding: .utf8)) ?? ""
                    let last = said.split(separator: "\n").suffix(2).joined(separator: " ")
                    DispatchQueue.main.async {
                        guard self.process === terminated else { return }
                        let wasStopping = self.isStoppingFlag()
                        self.teardownAsync(deactivateHost: true)
                        self.state = wasStopping ? .off : .failed(last.isEmpty ? "The emulator stopped." : String(last.prefix(200)))
                    }
                }
            }

            guard !isCancelled(gen: gen) else {
                try? stdinHandle?.close()
                startedRelay.stop()
                try? fm.removeItem(at: dir)
                return
            }

            try p.run()

            if isCancelled(gen: gen) {
                p.terminationHandler = nil
                try? stdinHandle?.close()
                if p.isRunning { p.terminate() }
                startedRelay.stop()
                try? fm.removeItem(at: dir)
                return
            }

            let attachedTouches = stdinHandle
            DispatchQueue.main.async { [weak self] in
                guard let self else { return }
                guard !self.isCancelled(gen: gen) else {
                    self.lifecycleQueue.async {
                        p.terminationHandler = nil
                        try? attachedTouches?.close()
                        if p.isRunning { p.terminate() }
                        startedRelay.stop()
                        try? FileManager.default.removeItem(at: dir)
                    }
                    return
                }
                self.process = p
                self.folder = dir
                self.touches = attachedTouches
                self.netRelay = startedRelay
                AppDelegate.shared.setEmulatorActive(true)
                self.startFramePump(gen: gen, ramPath: ramURL.path, folder: dir, awaitingProvisioning: needsProvisioning)
            }

            if needsProvisioning {
                let desired = EmulatorProvisioner.makeState(existing: existingState, macPublicKeyHex: ctx.macPublicKeyHex)
                let macName = Host.current().localizedName ?? "Mac"
                DispatchQueue.global(qos: .userInitiated).async { [weak self] in
                    guard let self else { return }
                    let cancelled: () -> Bool = { [weak self] in
                        guard let self else { return true }
                        return self.isCancelled(gen: gen)
                    }
                    NSLog("Violet emulator: provisioning virtual Wi-Fi (%@) and local Mac pairing", desired.wifiSSID)
                    let wifiOK = EmulatorProvisioner.pushData(
                        ramURL: ramURL,
                        name: "data/networks",
                        data: EmulatorProvisioner.networksPayload(ssid: desired.wifiSSID),
                        cancelled: cancelled
                    )
                    let agentOK = wifiOK && EmulatorProvisioner.pushData(
                        ramURL: ramURL,
                        name: "data/agent",
                        data: EmulatorProvisioner.agentPayload(state: desired, macName: macName),
                        cancelled: cancelled
                    )
                    if wifiOK && agentOK {
                        // Allow runtime/open/data.rs async flush to commit /data/networks and /data/agent to disk.
                        Thread.sleep(forTimeInterval: 1.5)
                        try? EmulatorProvisioner.saveState(desired, in: storage.directory)
                        guard !self.isCancelled(gen: gen) else { return }
                        NSLog("Violet emulator: provisioning saved; rebooting into paired session")
                        DispatchQueue.main.async {
                            guard !self.isCancelled(gen: gen) else { return }
                            AppDelegate.shared.registerProvisionedEmulator(publicKeyHex: desired.emulatorPublicKeyHex)
                            let oldProcess = self.process
                            let oldTouches = self.touches
                            let oldRelay = self.netRelay
                            let oldFolder = self.folder
                            self.process = nil
                            self.touches = nil
                            self.netRelay = nil
                            self.folder = nil
                            self.latestFrame = nil
                            self.pushFrameToSurfaces(nil)
                            self.stopFramePump()
                            self.lifecycleQueue.async {
                                oldProcess?.terminationHandler = nil
                                try? oldTouches?.close()
                                if oldProcess?.isRunning == true {
                                    oldProcess?.terminate()
                                    oldProcess?.waitUntilExit()
                                }
                                oldRelay?.stop()
                                if let oldFolder { try? FileManager.default.removeItem(at: oldFolder) }
                                guard !self.isCancelled(gen: gen) else { return }
                                self.startBundledOnLifecycleQueue(source, ctx: ctx, gen: gen)
                            }
                        }
                    } else {
                        NSLog("Violet emulator: first-boot provisioning skipped or timed out (wifi=%d agent=%d)", wifiOK ? 1 : 0, agentOK ? 1 : 0)
                        self.frameQueue.async {
                            guard self.frameGeneration == gen else { return }
                            self.frameAwaitingProvisioning = false
                        }
                    }
                }
            }
        } catch {
            try? stdinHandle?.close()
            relay?.stop()
            try? fm.removeItem(at: dir)
            DispatchQueue.main.async { [weak self] in
                guard let self, !self.isCancelled(gen: gen) else { return }
                self.teardownAsync(deactivateHost: true)
                self.state = .failed("The emulator couldn’t start: \(error.localizedDescription)")
            }
        }
    }

    private func startFromCheckoutOnLifecycleQueue(_ root: URL, ctx: LaunchContext, gen: Int) {
        let fm = FileManager.default
        // the emulator finds this app through build/local-companion in its own checkout (tools/net_relay.py): when
        // it runs from another checkout (or clean-Mac Application Support), point that folder at this app's.
        let mine = ctx.localCompanionDirectory
        let theirs = root.appendingPathComponent("build/local-companion")
        if theirs.standardizedFileURL != mine.standardizedFileURL,
           (try? fm.destinationOfSymbolicLink(atPath: theirs.path)) != mine.path {
            try? fm.createDirectory(at: mine, withIntermediateDirectories: true)
            if (try? theirs.checkResourceIsReachable()) == true, (try? fm.destinationOfSymbolicLink(atPath: theirs.path)) == nil {
                try? fm.moveItem(at: theirs, to: theirs.appendingPathExtension("own"))
            }
            try? fm.removeItem(at: theirs)
            try? fm.createSymbolicLink(at: theirs, withDestinationURL: mine)
        }
        let dir = fm.temporaryDirectory.appendingPathComponent("violet-emulator-\(UUID().uuidString.prefix(8))")
        var touchHandle: FileHandle?
        do {
            guard !isCancelled(gen: gen) else { return }
            try fm.createDirectory(at: dir, withIntermediateDirectories: true)
            let pipe = dir.appendingPathComponent("touch")
            guard mkfifo(pipe.path, 0o600) == 0 else { throw CocoaError(.fileWriteUnknown) }
            let viewer = dir.appendingPathComponent("viewer")
            try """
            #!/bin/sh
            # Violet Agent is the viewer: the RAM path to the app, the app's touches to run.py.
            printf '%s' "$1" > "$VIOLET_VIEWER_RAM"
            exec cat "$VIOLET_VIEWER_TOUCH"
            """.write(to: viewer, atomically: true, encoding: .utf8)
            try fm.setAttributes([.posixPermissions: 0o700], ofItemAtPath: viewer.path)
            // read and write, so opening it does not wait for the reader
            let fd = open(pipe.path, O_RDWR)
            guard fd >= 0 else { throw CocoaError(.fileWriteUnknown) }
            touchHandle = FileHandle(fileDescriptor: fd, closeOnDealloc: true)

            let p = Process()
            if let python = Self.python(in: root) {
                p.executableURL = URL(fileURLWithPath: python)
                p.arguments = ["tools/run.py", viewer.path]
            } else {
                p.executableURL = URL(fileURLWithPath: "/usr/bin/env")
                p.arguments = ["python3", "tools/run.py", viewer.path]
            }
            p.currentDirectoryURL = root
            var env = ProcessInfo.processInfo.environment
            env["PATH"] = "/opt/homebrew/bin:/usr/local/bin:" + (env["PATH"] ?? "/usr/bin:/bin")
            env["VIOLET_PHONE_BAND"] = "1"
            env["VIOLET_VIEWER_RAM"] = dir.appendingPathComponent("ram-path").path
            env["VIOLET_VIEWER_TOUCH"] = pipe.path
            p.environment = env
            let log = dir.appendingPathComponent("log")
            fm.createFile(atPath: log.path, contents: nil)
            p.standardError = try FileHandle(forWritingTo: log)
            p.standardOutput = FileHandle.nullDevice
            p.terminationHandler = { [weak self] terminated in
                guard let self else { return }
                self.lifecycleQueue.async {
                    let said = (try? String(contentsOf: log, encoding: .utf8)) ?? ""
                    let last = said.split(separator: "\n").suffix(2).joined(separator: " ")
                    DispatchQueue.main.async {
                        guard self.process === terminated else { return }
                        let wasStopping = self.isStoppingFlag()
                        self.teardownAsync(deactivateHost: true)
                        self.state = wasStopping ? .off : .failed(last.isEmpty ? "The emulator stopped." : String(last.prefix(200)))
                    }
                }
            }

            guard !isCancelled(gen: gen) else {
                try? touchHandle?.close()
                try? fm.removeItem(at: dir)
                return
            }

            try p.run()

            if isCancelled(gen: gen) {
                p.terminationHandler = nil
                try? touchHandle?.close()
                if p.isRunning { p.terminate() }
                try? fm.removeItem(at: dir)
                return
            }

            let attachedTouches = touchHandle
            DispatchQueue.main.async { [weak self] in
                guard let self else { return }
                guard !self.isCancelled(gen: gen) else {
                    self.lifecycleQueue.async {
                        p.terminationHandler = nil
                        try? attachedTouches?.close()
                        if p.isRunning { p.terminate() }
                        try? FileManager.default.removeItem(at: dir)
                    }
                    return
                }
                self.process = p
                self.folder = dir
                self.touches = attachedTouches
                self.netRelay = nil
                AppDelegate.shared.setEmulatorActive(true)
                self.startFramePump(gen: gen, ramPath: nil, folder: dir, awaitingProvisioning: false)
            }
        } catch {
            try? touchHandle?.close()
            try? fm.removeItem(at: dir)
            DispatchQueue.main.async { [weak self] in
                guard let self, !self.isCancelled(gen: gen) else { return }
                self.teardownAsync(deactivateHost: true)
                self.state = .failed("The emulator couldn’t start: \(error.localizedDescription)")
            }
        }
    }

    /// Non-blocking stop for UI actions: immediately marks the emulator off and tears down
    /// QEMU + `EmulatorNetRelay` asynchronously on `lifecycleQueue`.
    func stop() {
        _ = cancelGeneration()
        teardownAsync(deactivateHost: true)
        state = .off
    }

    /// Bounded synchronous teardown for `applicationWillTerminate`, ensuring QEMU and its
    /// net relay are cleanly reaped before the app exits.
    func stopForTermination() {
        _ = cancelGeneration()
        let oldProcess = process
        let oldTouches = touches
        let oldRelay = netRelay
        let oldFolder = folder
        process = nil
        touches = nil
        netRelay = nil
        folder = nil
        latestFrame = nil
        pushFrameToSurfaces(nil)
        state = .off
        AppDelegate.shared.setEmulatorActive(false)
        frameQueue.sync {
            self.stopFramePumpOnQueue()
        }
        lifecycleQueue.sync {
            oldProcess?.terminationHandler = nil
            try? oldTouches?.close()
            if let oldProcess, oldProcess.isRunning {
                oldProcess.terminate()
            }
            oldRelay?.stop()
            if let oldFolder { try? FileManager.default.removeItem(at: oldFolder) }
        }
    }

    /// A touch on the screen, x and y from 0 to 1; up when `down` is false.
    func touch(x: Double, y: Double, down: Bool) {
        guard state == .running, let touches else { return }
        var report = [UInt8](repeating: 0, count: 6)
        if down {
            let px = max(0, min(Self.width - 1, Int(x * Double(Self.width))))
            let py = max(0, min(Self.height - 1, Int(y * Double(Self.height))))
            report = [9, UInt8(px >> 4), UInt8(py >> 4), UInt8(((px & 15) << 4) | (py & 15)), 1, 1]
        }
        try? touches.write(contentsOf: Data(report))
    }

    /// Choose a VioletOS checkout that has the emulator built.
    func choose() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.prompt = "Use this folder"
        panel.message = "Choose a VioletOS checkout with the emulator built (build/sel4/qemu-aarch64)."
        guard panel.runModal() == .OK, let url = panel.url else { return }
        UserDefaults.standard.set(url.path, forKey: "emulatorRoot")
        state = .off
        start()
    }

    /// `make qemu-image` in Terminal, when running from a local VioletOS checkout.
    func build() {
        guard AppDelegate.shared.hasLocalCheckout else { choose(); return }
        let repo = AppDelegate.shared.repo
        let script = FileManager.default.temporaryDirectory.appendingPathComponent("Build the VioletOS emulator.command")
        let quoted = "'" + repo.path.replacingOccurrences(of: "'", with: "'\\''") + "'"
        let python = Self.python(in: nil).map { " PYTHON='\($0)'" } ?? ""
        try? "#!/bin/sh\ncd \(quoted) && export PATH=/opt/homebrew/bin:$PATH && make qemu-image\(python)\n".write(to: script, atomically: true, encoding: .utf8)
        try? FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: script.path)
        NSWorkspace.shared.open(script)
    }

    // MARK: Background frame pump

    private func startFramePump(gen: Int, ramPath: String?, folder: URL, awaitingProvisioning: Bool) {
        frameQueue.async { [weak self] in
            guard let self else { return }
            self.stopFramePumpOnQueue()
            guard !self.isCancelled(gen: gen) else { return }
            self.frameGeneration = gen
            self.frameRamPath = ramPath
            self.frameFolder = folder
            self.frameAwaitingProvisioning = awaitingProvisioning
            self.frameLastSeq = .max
            self.frameLastFull = Date.distantPast
            self.frameLastWritten = Date.distantPast
            self.frameHasRendered = false

            let timer = DispatchSource.makeTimerSource(queue: self.frameQueue)
            timer.schedule(deadline: .now(), repeating: .milliseconds(33), leeway: .milliseconds(4))
            timer.setEventHandler { [weak self] in
                self?.frameTickOnQueue(gen: gen)
            }
            self.frameTimer = timer
            timer.resume()
        }
    }

    private func stopFramePump() {
        frameQueue.async { [weak self] in
            self?.stopFramePumpOnQueue()
        }
    }

    private func stopFramePumpOnQueue() {
        frameTimer?.cancel()
        frameTimer = nil
        if let map = frameMap {
            munmap(map, frameMapLength)
            frameMap = nil
            frameMapLength = 0
        }
        frameRamPath = nil
        frameFolder = nil
        frameLastSeq = .max
        frameHasRendered = false
        frameAwaitingProvisioning = false
    }

    private func frameTickOnQueue(gen: Int) {
        guard gen == frameGeneration, !isCancelled(gen: gen) else {
            stopFramePumpOnQueue()
            return
        }
        if frameAwaitingProvisioning { return }
        if frameMap == nil { attachFrameMapOnQueue() }
        guard let map = frameMap else { return }
        let dirty = map.advanced(by: Self.pitch * Self.height).assumingMemoryBound(to: UInt32.self)
        let hasDirtyMagic = dirty[0] == 0x5452_4944
        if !frameHasRendered && !hasDirtyMagic && !hasVisiblePixels(in: map) {
            return
        }
        let seq = hasDirtyMagic ? dirty[3] : 0
        let now = Date()
        // a frame when the guest says rows changed, and every half second anyway
        guard seq != frameLastSeq || now.timeIntervalSince(frameLastFull) > 0.5 else { return }
        frameLastSeq = seq
        frameLastFull = now
        let data = Data(bytes: map, count: Self.pitch * Self.height)
        guard let provider = CGDataProvider(data: data as CFData),
              let image = CGImage(width: Self.width, height: Self.height, bitsPerComponent: 8, bitsPerPixel: 32,
                                  bytesPerRow: Self.pitch, space: Self.srgbColorSpace,
                                  bitmapInfo: CGBitmapInfo(rawValue: CGBitmapInfo.byteOrder32Little.rawValue | CGImageAlphaInfo.noneSkipFirst.rawValue),
                                  provider: provider, decode: nil, shouldInterpolate: true, intent: .defaultIntent) else { return }
        frameHasRendered = true
        // VIOLET_EMULATOR_FRAME=FILE.png: the frame as the app reads it, every few seconds (to check the viewer)
        if let out = ProcessInfo.processInfo.environment["VIOLET_EMULATOR_FRAME"],
           now.timeIntervalSince(frameLastWritten) > 3 {
            frameLastWritten = now
            let rep = NSBitmapImageRep(cgImage: image)
            try? rep.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: out))
        }
        DispatchQueue.main.async { [weak self] in
            guard let self, !self.isCancelled(gen: gen) else { return }
            self.latestFrame = image
            self.pushFrameToSurfaces(image)
            if self.state == .starting {
                self.state = .running
                NSLog("Violet emulator: first frame")
            }
        }
    }

    private func hasVisiblePixels(in map: UnsafeMutableRawPointer) -> Bool {
        let totalWords = (Self.pitch * Self.height) / MemoryLayout<UInt32>.size
        let words = map.assumingMemoryBound(to: UInt32.self)
        // Sample across the framebuffer in O(1) (~1100 words) to detect first drawn content.
        var i = 0
        while i < totalWords {
            if (words[i] & 0x00FF_FFFF) != 0 { return true }
            i += 1024
        }
        return false
    }

    /// Maps the frame on `frameQueue` once the RAM file path is known (immediately for bundled, or once the viewer script reports it).
    private func attachFrameMapOnQueue() {
        let path: String
        if let direct = frameRamPath {
            path = direct
        } else if let folder = frameFolder,
                  let reported = try? String(contentsOf: folder.appendingPathComponent("ram-path"), encoding: .utf8),
                  !reported.isEmpty {
            path = reported
        } else {
            return
        }
        let fd = open(path, O_RDWR)
        guard fd >= 0 else { return }
        defer { close(fd) }
        let length = Self.pitch * Self.height + 4096
        let p = mmap(nil, length, PROT_READ | PROT_WRITE, MAP_SHARED, fd, Self.frameOffset)
        guard let p, p != MAP_FAILED else { return }
        frameMap = p
        frameMapLength = length
    }

    private func teardownAsync(deactivateHost: Bool) {
        let oldProcess = process
        let oldTouches = touches
        let oldRelay = netRelay
        let oldFolder = folder
        process = nil
        touches = nil
        netRelay = nil
        folder = nil
        latestFrame = nil
        pushFrameToSurfaces(nil)
        stopFramePump()
        if deactivateHost {
            AppDelegate.shared.setEmulatorActive(false)
        }
        if oldProcess != nil || oldTouches != nil || oldRelay != nil || oldFolder != nil {
            lifecycleQueue.async {
                oldProcess?.terminationHandler = nil
                try? oldTouches?.close()
                if let oldProcess, oldProcess.isRunning {
                    oldProcess.terminate()
                }
                oldRelay?.stop()
                if let oldFolder { try? FileManager.default.removeItem(at: oldFolder) }
            }
        }
    }
}

/// Direct `CALayer` surface for 30 Hz emulator frames — avoids SwiftUI diffing and `Image` churn.
private struct EmulatorSurfaceView: NSViewRepresentable {
    let emulator: Emulator

    final class SurfaceNSView: NSView {
        weak var emulator: Emulator?
        override init(frame frameRect: NSRect) {
            super.init(frame: frameRect)
            wantsLayer = true
            layerContentsRedrawPolicy = .never
        }
        required init?(coder: NSCoder) { fatalError() }
        override func makeBackingLayer() -> CALayer {
            let l = CALayer()
            l.contentsGravity = .resizeAspect
            l.magnificationFilter = .trilinear
            l.minificationFilter = .trilinear
            l.actions = ["contents": NSNull()]
            return l
        }
        deinit {
            if let l = layer {
                emulator?.detachSurface(l)
            }
        }
    }

    func makeNSView(context: Context) -> SurfaceNSView {
        let view = SurfaceNSView()
        view.emulator = emulator
        if let layer = view.layer {
            emulator.attachSurface(layer)
        }
        return view
    }

    func updateNSView(_ nsView: SurfaceNSView, context: Context) {
        if nsView.emulator !== emulator {
            if let layer = nsView.layer {
                nsView.emulator?.detachSurface(layer)
                nsView.emulator = emulator
                emulator.attachSurface(layer)
            } else {
                nsView.emulator = emulator
            }
        }
    }

    static func dismantleNSView(_ nsView: SurfaceNSView, coordinator: ()) {
        if let layer = nsView.layer {
            nsView.emulator?.detachSurface(layer)
        }
    }
}

/// The panel on the right: the phone, live. It opens when your agent starts building and shows the emulator, so you
/// watch the app arrive and can tap through it.
struct PhonePanel: View {
    @ObservedObject var emulator: Emulator
    /// what is being built now, if anything
    let building: BuilderSummary?
    let close: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 8) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Violet").font(Violet.text(14).weight(.medium)).foregroundStyle(Violet.ink)
                    Text(line).font(Violet.text(12)).foregroundStyle(Violet.inkSoft).lineLimit(1)
                }
                Spacer()
                if emulator.on {
                    Button { emulator.stop() } label: { Image(systemName: "power") }
                        .buttonStyle(RoundKey(dark: false, size: 28)).help("Turn the emulator off")
                }
                Button(action: close) { Image(systemName: "sidebar.right") }
                    .buttonStyle(RoundKey(dark: false, size: 28)).help("Hide the phone  ⌘3")
            }
            .frame(height: 52)
            Spacer(minLength: 8)
            screen.frame(maxWidth: .infinity)
            Spacer(minLength: 8)
            if let b = building {
                VStack(alignment: .leading, spacing: 6) {
                    HStack {
                        Text("Building \(b.build.title)").font(Violet.text(13)).foregroundStyle(Violet.ink)
                        Spacer()
                        Text(b.stage).font(Violet.text(12)).foregroundStyle(Violet.inkSoft).lineLimit(1)
                    }
                    BuildProgress(position: b.build.position)
                }
                .padding(.bottom, 16)
                .transition(.opacity)
            }
        }
        .padding(.horizontal, 16)
        .frame(width: 340)
        .frame(maxHeight: .infinity)
        .background(Violet.side)
        .overlay(alignment: .leading) { Rectangle().fill(Violet.line).frame(width: 1) }
        .animation(Violet.spring, value: building?.id)
    }

    private var line: String {
        switch emulator.state {
        case .off: return "The emulator is off"
        case .missing: return "No emulator built yet"
        case .starting: return "VioletOS is starting…"
        case .running: return "VioletOS emulator · live"
        case .failed: return "The emulator stopped"
        }
    }

    private var screen: some View { EmulatorScreen(emulator: emulator).frame(maxHeight: 640) }
}

/// The phone's screen, live: the emulator's frame in a phone's body, taps passed through; before it runs, what to do
/// (or, with `still`, Violet's Home as the emulator showed it, for a page that shows the phone before it is paired).
struct EmulatorScreen: View {
    @ObservedObject var emulator: Emulator
    var still = false

    /// Violet's Home, as the app read it from the emulator (PhoneHome.png)
    static let home: NSImage? = Bundle.main.image(forResource: "PhoneHome")

    var body: some View {
        GeometryReader { g in
            let h = min(g.size.height, g.size.width / 0.45 + 12)
            let w = (h - 12) * 0.45 + 12
            ZStack {
                RoundedRectangle(cornerRadius: w * 0.13, style: .continuous).fill(Color(white: 0.06))
                    .overlay(RoundedRectangle(cornerRadius: w * 0.13, style: .continuous).strokeBorder(Violet.line, lineWidth: 1))
                ZStack {
                    Color(white: 0.09)
                    if emulator.state == .running {
                        EmulatorSurfaceView(emulator: emulator)
                            .gesture(DragGesture(minimumDistance: 0, coordinateSpace: .local)
                                .onChanged { v in emulator.touch(x: v.location.x / (w - 12), y: v.location.y / (h - 12), down: true) }
                                .onEnded { _ in emulator.touch(x: 0, y: 0, down: false) })
                    } else if still, let home = Self.home {
                        Image(nsImage: home).resizable().interpolation(.high)
                    } else {
                        ZStack {
                            if let home = Self.home { Image(nsImage: home).resizable().interpolation(.high).opacity(0.16) }
                            idle.padding(18)
                        }
                    }
                }
                .frame(width: w - 12, height: h - 12)
                .clipShape(RoundedRectangle(cornerRadius: w * 0.11, style: .continuous))
            }
            .frame(width: w, height: h)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }
    /// the dark screen before the emulator shows its own
    @ViewBuilder private var idle: some View {
        VStack(spacing: 14) {
            switch emulator.state {
            case .starting:
                AgentRing(mode: .load, colour: .white).frame(width: 64, height: 64)
                Text("Starting VioletOS").font(Violet.text(13)).foregroundStyle(.white.opacity(0.7))
            case .missing:
                if AppDelegate.shared.hasLocalCheckout {
                    Text("This checkout has no emulator built. Build it once (a few minutes), or choose a VioletOS folder that has one.")
                        .font(Violet.text(12.5)).foregroundStyle(.white.opacity(0.7)).multilineTextAlignment(.center)
                    Button("Build the emulator") { emulator.build() }.buttonStyle(Pill(kind: .raised, height: 32))
                    Button("Choose a folder…") { emulator.choose() }.buttonStyle(Pill(height: 32)).environment(\.colorScheme, .dark)
                } else {
                    Text("The optional local emulator needs a VioletOS source folder with the emulator built. Choose that folder, or pair a VioletOS phone.")
                        .font(Violet.text(12.5)).foregroundStyle(.white.opacity(0.7)).multilineTextAlignment(.center)
                    Button("Choose a folder…") { emulator.choose() }.buttonStyle(Pill(kind: .raised, height: 32))
                }
            case .failed(let why):
                Text(why).font(Violet.text(12)).foregroundStyle(.white.opacity(0.6)).multilineTextAlignment(.center).lineLimit(5)
                Button("Start it again") { emulator.start() }.buttonStyle(Pill(kind: .raised, height: 32))
            default:
                Text("The phone, as an emulator on this Mac. Apps your agent builds come up here.")
                    .font(Violet.text(12.5)).foregroundStyle(.white.opacity(0.7)).multilineTextAlignment(.center)
                Button("Start the emulator") { emulator.start() }.buttonStyle(Pill(kind: .raised, height: 32))
            }
        }
        .environment(\.colorScheme, .dark)
    }
}


private struct ShowPhoneKey: EnvironmentKey { static let defaultValue: () -> Void = {} }
extension EnvironmentValues {
    /// opens the phone panel on the right
    var showPhone: () -> Void {
        get { self[ShowPhoneKey.self] }
        set { self[ShowPhoneKey.self] = newValue }
    }
}
