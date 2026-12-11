// The VioletOS emulator inside the app: runs the bundled QEMU phone via `emulator-supervisor`
// (or a local checkout via `tools/run.py`), inspects/drives guest RAM directly via
// `EmulatorRAMInspector`, manages layered OS overrides & boot watchdog via `EmulatorOSStore`,
// and embeds `PhonePanel` + `EmulatorScreen` with Studio controls.
import AppKit
import Combine
import Foundation
import SwiftUI

enum EmulatorControlError: Error, LocalizedError {
    case invalidRequest(String)
    case notFound(String)
    case conflict(String)
    case unavailable(String)
    case internalError(String)

    var httpStatus: Int {
        switch self {
        case .invalidRequest: return 400
        case .notFound: return 404
        case .conflict: return 409
        case .unavailable: return 503
        case .internalError: return 500
        }
    }

    var errorDescription: String? {
        switch self {
        case .invalidRequest(let msg),
             .notFound(let msg),
             .conflict(let msg),
             .unavailable(let msg),
             .internalError(let msg):
            return msg
        }
    }
}

struct EmulatorBootMetrics: Codable, Equatable {
    var accel: String
    var firstFrameMs: Int?
    var homeStartedMs: Int?
    var bootHealthyMs: Int?
}

final class Emulator: ObservableObject {
    enum State: Equatable { case off, missing, starting, running, failed(String) }

    static let shared = Emulator()
    static let width = 720, height = 1600
    static let ramSize: off_t = EmulatorRAMInspector.ramSize

    @Published private(set) var state: State = .off
    @Published private(set) var frame: CGImage?
    @Published private(set) var osStatus: EmulatorOSStatus
    @Published private(set) var compositorTelemetry: EmulatorCompositorTelemetry?
    @Published private(set) var powerState: EmulatorPowerState?
    @Published private(set) var shmTelemetry: ShmTelemetry?
    @Published private(set) var lastActionError: String?
    @Published private(set) var activeAccelerator: EmulatorAccelerator = .tcg
    @Published private(set) var configuredAccelPolicy: EmulatorAccelPolicy = .auto
    @Published private(set) var accelFallbackReason: String?
    @Published private(set) var pollFPS: Double = 0
    @Published private(set) var bootMetrics: EmulatorBootMetrics?
    @Published private(set) var lastHotSwap: EmulatorHotSwapResult?
    @Published private(set) var hotswapRollbackNotice: String?
    @Published private(set) var vhspReady = false
    @Published var watchdogBannerDismissed = false

    let supportDirectory: URL
    let processGuard: EmulatorProcessGuard
    let osStore: EmulatorOSStore
    let hvfStore: EmulatorHVFStore
    let ramInspector = EmulatorRAMInspector()

    var logsDirectory: URL { supportDirectory.appendingPathComponent("emulator/logs", isDirectory: true) }
    var serialLogURL: URL { logsDirectory.appendingPathComponent("serial.log") }
    var runtimeLogURL: URL { logsDirectory.appendingPathComponent("runtime.log") }
    var qemuLogURL: URL { logsDirectory.appendingPathComponent("qemu.log") }
    var controlSocketURL: URL {
        AgentIsolation.shortSocketURL(
            preferred: supportDirectory.appendingPathComponent("emulator/control.sock"),
            prefix: "va"
        )
    }
    var controlManifestURL: URL {
        supportDirectory.appendingPathComponent("emulator/control.json")
    }

    private var process: Process?
    private var processExitWaiters: [() -> Void] = []
    private var leashWriteHandle: FileHandle?
    private var folder: URL?
    private var ramPath: String?
    private var touchFD: Int32 = -1
    private let touchLock = NSLock()
    private var primaryTouchDown = false
    private var lastTouchX = 0
    private var lastTouchY = 0
    private var activeQMPURL: URL?
    private var activeQMPNeedsCleanup = false
    private var activeSessionUUID: String?
    private var activePIDRecord: EmulatorProcessGuard.PIDRecord?
    private var activeUsesSupervisor = false
    private var activeLayer: EmulatorOSLayer = .stock
    private var netRelay: EmulatorNetRelay?
    private var timer: Timer?
    private var lastSeq: UInt32 = .max
    private var lastFull = Date.distantPast
    private var lastSlowPoll = Date.distantPast
    private var lastHotswapPoll = Date.distantPast
    private var stopping = false
    private var intentionalRestart = false
    private var awaitingProvisioning = false
    private var bootHealthyRecorded = false
    private var bootStartUptime: DispatchTime = .now()
    private var firstFrameAtUptime: DispatchTime?
    private var serialLogStartOffset: UInt64 = 0
    private var runtimeLogStartOffset: UInt64 = 0
    private var qemuLogStartOffset: UInt64 = 0
    private var launchBootPendingVerify = false
    private var launchHasHomeInInitfs = true
    private var launchHasAgentInInitfs = true
    private var launchHasProvisionedState = false
    private var homeStartedAtUptime: DispatchTime?
    private var bootHealthyAtUptime: DispatchTime?
    private var launchGeneration = 0
    private var stopEpoch: UInt64 = 0
    private var watchdogDispatchedForGen = -1
    private var activeResolved: ResolvedEmulatorSource?
    private var activeHVFFingerprint: EmulatorHVFStore.Fingerprint?
    private var effectiveLaunchPolicy: EmulatorAccelPolicy = .auto
    private var fallbackAttemptedForSession = false
    private var pollFrameTimestampsNs: [UInt64] = []
    private var lastWritten = Date.distantPast
    private var lifecycleBusy = false
    private var lifecycleWaiters: [CheckedContinuation<Void, Never>] = []

    private struct PendingHotSwapPatch {
        let generation: UInt64
        let appName: String
        let elfData: Data
        let title: String?
        let bundled: BundledEmulatorSource?
        let fallbackInitfs: URL?
    }

    private let initfsSyncQueue: OperationQueue = {
        let q = OperationQueue()
        q.name = "org.violet.emulator.initfs-sync"
        q.maxConcurrentOperationCount = 1
        q.qualityOfService = .utility
        return q
    }()
    private let hotswapStateLock = NSLock()
    private var hotswapGeneration: UInt64 = 0
    private var pendingHotSwapPatches: [String: PendingHotSwapPatch] = [:]
    private var rolledBackHotSwapGenerations: Set<UInt64> = []
    private var latestHotSwapGenerationByApp: [String: UInt64] = [:]
    private var lastObservedRollbackSeq: UInt32 = 0

    private static let bootTimeoutSeconds: TimeInterval = 45.0
    private static let maxLogFileBytes: Int = 2 * 1024 * 1024

    private init() {
        let support = AgentIsolation.effectiveSupportDirectory()
        self.supportDirectory = support
        self.processGuard = EmulatorProcessGuard(supportDirectory: support)
        self.osStore = EmulatorOSStore(supportDirectory: support)
        self.hvfStore = EmulatorHVFStore(supportDirectory: support)
        let policy = EmulatorAccelPolicy.resolvePolicy(defaults: AgentIsolation.defaults)
        self.configuredAccelPolicy = policy
        let b = BundledEmulatorSource.discover()
        let resolved = osStore.resolve(
            bundled: b,
            envRoot: Self.envRootURL(),
            chosenRoot: Self.chosenRootURL(),
            localCheckout: nil
        )
        self.osStatus = osStore.status(bundled: b, resolved: resolved)
        if policy == .tcg {
            self.activeAccelerator = .tcg
        } else if let r = resolved, r.usesBundledQemu {
            self.activeAccelerator = EmulatorHVFPreflight.check(qemuBinary: r.qemuBinary).supported ? .hvf : .tcg
        } else {
            self.activeAccelerator = EmulatorHVFPreflight.isHostHypervisorSupported ? .hvf : .tcg
        }

        if !Self.isNonDaemonInvocation {
            DispatchQueue.main.async { [weak self] in
                guard let self else { return }
                self.refreshOSStatus()
                EmulatorControlServer.shared.start(emulator: self)
                NotificationCenter.default.addObserver(
                    forName: NSApplication.willTerminateNotification,
                    object: nil,
                    queue: .main
                ) { _ in
                    EmulatorControlServer.shared.stop()
                }
            }
        }
    }

    private static var isNonDaemonInvocation: Bool {
        let args = CommandLine.arguments
        return args.contains("--ring-frames")
            || args.contains("--app-icon")
            || args.contains("--preview")
            || Snapshot.directory != nil
    }

    /// Bundled read-only emulator shipped inside the app (`Contents/Resources/Emulator` + `Contents/Helpers/emulator`).
    var bundled: BundledEmulatorSource? {
        BundledEmulatorSource.discover()
    }

    private static func envRootURL() -> URL? {
        guard let raw = ProcessInfo.processInfo.environment["VIOLET_EMULATOR_ROOT"]?.trimmingCharacters(in: .whitespacesAndNewlines),
              !raw.isEmpty else {
            return nil
        }
        return URL(fileURLWithPath: raw, isDirectory: true).standardizedFileURL
    }

    private static func chosenRootURL() -> URL? {
        guard let raw = AgentIsolation.defaults.string(forKey: "emulatorRoot")?.trimmingCharacters(in: .whitespacesAndNewlines),
              !raw.isEmpty else {
            return nil
        }
        return URL(fileURLWithPath: raw, isDirectory: true).standardizedFileURL
    }

    /// A VioletOS checkout with the emulator built (`build/sel4/qemu-aarch64`): `VIOLET_EMULATOR_ROOT`,
    /// the one chosen by the user, or the local checkout if this app is running from one.
    var root: URL? {
        let fm = FileManager.default
        let localCheckout = AppDelegate.shared.hasLocalCheckout ? AppDelegate.shared.repo : nil
        return [Self.envRootURL(), Self.chosenRootURL(), localCheckout].compactMap { $0 }.first {
            fm.fileExists(atPath: $0.appendingPathComponent("tools/run.py").path)
                && fm.fileExists(atPath: $0.appendingPathComponent("build/sel4/qemu-aarch64/qemu64.json").path)
        }
    }

    func resolveSource() -> ResolvedEmulatorSource? {
        let localCheckout = AppDelegate.shared.hasLocalCheckout ? AppDelegate.shared.repo : nil
        return osStore.resolve(
            bundled: bundled,
            envRoot: Self.envRootURL(),
            chosenRoot: Self.chosenRootURL(),
            localCheckout: localCheckout
        )
    }

    func refreshOSStatus() {
        let b = bundled
        let resolved = resolveSource()
        let updated = osStore.status(bundled: b, resolved: resolved)
        if Thread.isMainThread {
            osStatus = updated
        } else {
            DispatchQueue.main.async { [weak self] in
                self?.osStatus = updated
            }
        }
    }

    func currentOSStatus() -> EmulatorOSStatus {
        osStore.status(bundled: bundled, resolved: resolveSource())
    }

    var on: Bool { !stopping && (state == .starting || state == .running) }

    var stateName: String {
        switch state {
        case .off: return "off"
        case .missing: return "missing"
        case .starting: return "starting"
        case .running: return "running"
        case .failed: return "failed"
        }
    }

    var failureMessage: String? {
        if case .failed(let msg) = state { return msg }
        return nil
    }

    /// a Python new enough for the build tools: the checkout's own venv first, then uv's, Homebrew's, or system Python
    static func python(in root: URL?) -> String? {
        let home = NSHomeDirectory()
        let candidates = [root.map { $0.appendingPathComponent("build/sel4/venv/bin/python3").path },
                          home + "/.local/bin/python3.12", home + "/.local/bin/python3.13",
                          "/opt/homebrew/bin/python3.12", "/opt/homebrew/bin/python3",
                          "/usr/local/bin/python3", "/usr/bin/python3"]
        return candidates.compactMap { $0 }.first { FileManager.default.isExecutableFile(atPath: $0) }
    }

    // MARK: - Lifecycle Serialization

    @MainActor
    private func enterLifecycleGate() async {
        while lifecycleBusy {
            await withCheckedContinuation { cont in
                lifecycleWaiters.append(cont)
            }
        }
        lifecycleBusy = true
    }

    @MainActor
    private func leaveLifecycleGate() {
        lifecycleBusy = false
        if !lifecycleWaiters.isEmpty {
            let next = lifecycleWaiters.removeFirst()
            next.resume()
        }
    }

    func setAccelPolicy(_ policy: EmulatorAccelPolicy, clearFallbackCache: Bool = true) {
        let apply: () -> Void = { [weak self] in
            guard let self else { return }
            AgentIsolation.defaults.set(policy.rawValue, forKey: EmulatorAccelPolicy.defaultsKey)
            self.configuredAccelPolicy = EmulatorAccelPolicy.resolvePolicy(defaults: AgentIsolation.defaults)
            self.accelFallbackReason = nil
            if clearFallbackCache && policy != .tcg {
                self.hvfStore.clear()
            }
        }
        if Thread.isMainThread {
            apply()
        } else {
            DispatchQueue.main.async(execute: apply)
        }
    }

    @MainActor
    func retryWithHVF() async throws {
        setAccelPolicy(.auto, clearFallbackCache: true)
        if on || process != nil {
            try await reboot(accelOverride: .auto)
        } else {
            try await startAndReport(accelOverride: .auto)
        }
    }

    func start() {
        let run: () -> Void = { [weak self] in
            guard let self else { return }
            if !Self.isNonDaemonInvocation {
                EmulatorControlServer.shared.start(emulator: self)
            }
            if self.stopping || self.lifecycleBusy {
                Task { @MainActor [weak self] in
                    try? await self?.startAndReport()
                }
                return
            }
            guard !self.on else { return }
            self.startNow()
        }
        if Thread.isMainThread {
            run()
        } else {
            DispatchQueue.main.async(execute: run)
        }
    }

    @MainActor
    func startAndReport(accelOverride: EmulatorAccelPolicy? = nil) async throws {
        await enterLifecycleGate()
        defer { leaveLifecycleGate() }
        if !Self.isNonDaemonInvocation {
            EmulatorControlServer.shared.start(emulator: self)
        }
        if stopping {
            await stopAndWaitUnlocked(deactivateHost: true)
        }
        if on { return }
        startNow(accelOverride: accelOverride)
        if case .failed(let why) = state {
            throw EmulatorControlError.internalError(why)
        }
        if state == .missing {
            throw EmulatorControlError.unavailable("No VioletOS emulator image is available.")
        }
    }

    private func startNow(accelOverride: EmulatorAccelPolicy? = nil) {
        guard !on else { return }
        lastActionError = nil
        guard let resolved = resolveSource() else {
            state = .missing
            refreshOSStatus()
            return
        }
        if resolved.usesBundledQemu {
            startWithResolved(resolved, accelOverride: accelOverride)
        } else if let checkoutRoot = resolved.checkoutRoot {
            startFromCheckout(checkoutRoot, resolved: resolved, accelOverride: accelOverride)
        } else {
            state = .missing
            refreshOSStatus()
        }
    }

    func stop() {
        let run: () -> Void = { [weak self] in
            guard let self else { return }
            self.stopEpoch &+= 1
            if !self.lifecycleBusy, let p = self.process {
                self.stopping = true
                self.intentionalRestart = false
                self.closeTouchFD()
                self.closeLeashPipe()
                if self.activeQMPURL == nil && p.isRunning {
                    p.terminate()
                }
            }
            Task { @MainActor [weak self] in
                await self?.stopAndWait(deactivateHost: true)
            }
        }
        if Thread.isMainThread {
            run()
        } else {
            DispatchQueue.main.async(execute: run)
        }
    }

    @MainActor
    func stopAndWait(deactivateHost: Bool = true) async {
        await enterLifecycleGate()
        defer { leaveLifecycleGate() }
        await stopAndWaitUnlocked(deactivateHost: deactivateHost)
    }

    @MainActor
    private func stopAndWaitUnlocked(deactivateHost: Bool) async {
        if deactivateHost {
            stopEpoch &+= 1
        }
        pollVHSPStateAndHandleRollback()
        await drainInitfsSyncQueue(cancelPending: false)
        guard let p = process else {
            teardown(deactivateHost: deactivateHost)
            state = .off
            stopping = false
            return
        }
        stopping = true
        intentionalRestart = !deactivateHost
        let activePID = p.processIdentifier
        let pidRec = activePIDRecord ?? processGuard.readPIDRecord()
        let qmpURL = activeQMPURL
        let hadSupervisorLeash = activeUsesSupervisor

        closeTouchFD()
        closeLeashPipe()

        if p.isRunning {
            p.terminationHandler = nil
            await withCheckedContinuation { (cont: CheckedContinuation<Void, Never>) in
                var completed = false
                let finish: () -> Void = {
                    guard !completed else { return }
                    completed = true
                    cont.resume()
                }
                processExitWaiters.append(finish)
                DispatchQueue.global(qos: .userInitiated).async {
                    // Stage 1 (1.5s): QMP quit directly if unsupervised, or wait for supervisor's QMP quit via leash EOF.
                    if !hadSupervisorLeash, let qmpURL {
                        _ = EmulatorQMP.quit(socketURL: qmpURL, timeout: 1.5)
                    }
                    let qmpDeadline = DispatchTime.now() + 1.5
                    while p.isRunning && DispatchTime.now() < qmpDeadline {
                        Thread.sleep(forTimeInterval: 0.025)
                    }

                    // Stage 2 (1.5s): SIGTERM
                    if p.isRunning {
                        p.terminate()
                        let termDeadline = DispatchTime.now() + 1.5
                        while p.isRunning && DispatchTime.now() < termDeadline {
                            Thread.sleep(forTimeInterval: 0.025)
                        }
                    }

                    // Stage 3 (1.0s): SIGKILL + wait until dead
                    if p.isRunning {
                        if activePID > 1 {
                            _ = Darwin.kill(activePID, SIGKILL)
                        }
                        if let pidRec, pidRec.qemuPid > 1 {
                            _ = Darwin.kill(pidRec.qemuPid, SIGKILL)
                        }
                    }
                    if let pidRec, pidRec.qemuPid > 1 {
                        _ = EmulatorProcessGuard.waitUntilDead(
                            pid: pidRec.qemuPid,
                            expectedStartTimeUsec: pidRec.qemuStartTimeUsec,
                            timeout: 1.0
                        )
                    } else if activePID > 1 {
                        _ = EmulatorProcessGuard.waitUntilDead(pid: activePID, timeout: 1.0)
                    }
                    DispatchQueue.main.async {
                        finish()
                    }
                }
            }
        }
        finishProcessExitWaiters()
        teardown(deactivateHost: deactivateHost)
        state = .off
        stopping = false
        intentionalRestart = false
    }

    @MainActor
    func reboot(accelOverride: EmulatorAccelPolicy? = nil) async throws {
        await enterLifecycleGate()
        defer { leaveLifecycleGate() }
        pollVHSPStateAndHandleRollback()
        await drainInitfsSyncQueue(cancelPending: false)
        let wasRunning = on || process != nil
        if wasRunning {
            await stopAndWaitUnlocked(deactivateHost: false)
        }
        startNow(accelOverride: accelOverride)
        if case .failed(let why) = state {
            throw EmulatorControlError.internalError(why)
        }
        if state == .missing {
            throw EmulatorControlError.unavailable("No VioletOS emulator image is available.")
        }
    }

    @MainActor
    func hardReset() async throws {
        await enterLifecycleGate()
        defer { leaveLifecycleGate() }
        guard on, let qmpURL = activeQMPURL else {
            throw EmulatorControlError.conflict("Emulator is not running with an active QMP socket.")
        }
        let targetRamURL = ramPath.map { URL(fileURLWithPath: $0) }
        ramInspector.shmRing.rotateSessionBeforeReset(ramURL: targetRamURL)
        shmTelemetry = nil
        pollVHSPStateAndHandleRollback()
        await drainInitfsSyncQueue(cancelPending: false)
        ramInspector.clearVHSPForReset()
        lastObservedRollbackSeq = 0
        vhspReady = false
        lastHotSwap = nil
        let ok = await Task.detached(priority: .userInitiated) {
            EmulatorQMP.systemReset(socketURL: qmpURL, timeout: 3.0)
        }.value
        guard ok else {
            throw EmulatorControlError.internalError("QMP system_reset failed or timed out.")
        }
        launchGeneration += 1
        watchdogDispatchedForGen = -1
        lastSeq = .max
        bootHealthyRecorded = false
        bootStartUptime = .now()
        firstFrameAtUptime = nil
        homeStartedAtUptime = nil
        bootHealthyAtUptime = nil
        pollFrameTimestampsNs.removeAll()
        pollFPS = 0
        bootMetrics = EmulatorBootMetrics(accel: activeAccelerator.rawValue, firstFrameMs: nil, homeStartedMs: nil, bootHealthyMs: nil)
        serialLogStartOffset = Self.currentFileSize(serialLogURL)
        runtimeLogStartOffset = Self.currentFileSize(runtimeLogURL)
        qemuLogStartOffset = Self.currentFileSize(qemuLogURL)
        launchHasProvisionedState = EmulatorProvisioner.loadState(in: supportDirectory.appendingPathComponent("emulator", isDirectory: true)) != nil
        osStore.recordBootLaunch(layer: activeLayer)
        let refreshedStatus = osStore.status(bundled: bundled, resolved: resolveSource())
        launchBootPendingVerify = refreshedStatus.bootState.pendingVerify
        state = .starting
        osStatus = refreshedStatus
    }

    @MainActor
    func resetOS(rebootIfRunning: Bool = true) async throws -> (status: EmulatorOSStatus, rebooted: Bool) {
        await enterLifecycleGate()
        defer { leaveLifecycleGate() }
        await drainInitfsSyncQueue(cancelPending: true)
        hotswapRollbackNotice = nil
        lastHotSwap = nil
        let wasRunning = on || process != nil
        if wasRunning && rebootIfRunning {
            await stopAndWaitUnlocked(deactivateHost: false)
        }
        try osStore.resetOS(bundled: bundled)
        hvfStore.clearTransientFailure()
        watchdogBannerDismissed = false
        lastActionError = nil
        refreshOSStatus()
        var didReboot = false
        if wasRunning && rebootIfRunning {
            startNow()
            didReboot = true
            if case .failed(let why) = state {
                throw EmulatorControlError.internalError(why)
            }
        }
        return (osStore.status(bundled: bundled, resolved: resolveSource()), didReboot)
    }

    @MainActor
    func factoryResetDisk(restartIfWasRunning: Bool = false) async throws -> Bool {
        await enterLifecycleGate()
        defer { leaveLifecycleGate() }
        stopEpoch &+= 1
        await drainInitfsSyncQueue(cancelPending: true)
        hotswapRollbackNotice = nil
        lastHotSwap = nil
        let wasRunning = on || process != nil
        if wasRunning {
            await stopAndWaitUnlocked(deactivateHost: true)
        }
        let diskURL = supportDirectory.appendingPathComponent("emulator/emulator.disk")
        let reap = processGuard.reapOrphanIfNeeded(expectedDiskURL: diskURL)
        if reap == .skippedOwnedByLiveInstance {
            throw EmulatorControlError.conflict("Another Violet Agent instance owns this emulator disk.")
        }
        // Disconnect and forget ONLY the emulator pairing (never any paired physical handset).
        if let emuPhone = AppDelegate.shared.emulatorPhone, emuPhone.isEmulator {
            AppDelegate.shared.forget(emuPhone.key)
        }
        try EmulatorOSStore.factoryResetDisk(supportDirectory: supportDirectory)
        hvfStore.clear()
        lastActionError = nil
        refreshOSStatus()
        if restartIfWasRunning && wasRunning {
            startNow()
            return true
        }
        return false
    }

    @MainActor
    func applyOS(
        initfsSource: URL?,
        imageSource: URL?,
        planSource: URL?,
        rollbackFloorSource: URL?,
        description: String?,
        rebootIfRunning: Bool = true
    ) async throws -> (status: EmulatorOSStatus, rebooted: Bool) {
        await enterLifecycleGate()
        defer { leaveLifecycleGate() }
        await drainInitfsSyncQueue(cancelPending: true)
        hotswapRollbackNotice = nil
        lastHotSwap = nil

        let status = try osStore.applyOverride(
            initfsSource: initfsSource,
            imageSource: imageSource,
            planSource: planSource,
            rollbackFloorSource: rollbackFloorSource,
            description: description,
            bundled: bundled
        )
        watchdogBannerDismissed = false
        lastActionError = nil
        osStatus = status

        let wasRunning = on || process != nil
        var didReboot = false
        if wasRunning && rebootIfRunning {
            await stopAndWaitUnlocked(deactivateHost: false)
            startNow()
            didReboot = true
            if case .failed(let why) = state {
                throw EmulatorControlError.internalError(why)
            }
        }
        return (osStore.status(bundled: bundled, resolved: resolveSource()), didReboot)
    }

    @MainActor
    func patchInitfs(
        base: String = "active",
        operation: EmulatorCPIO.PatchOperation,
        rebootIfRunning: Bool = true
    ) async throws -> (status: EmulatorOSStatus, entryCount: Int, byteCount: Int, rebooted: Bool) {
        await enterLifecycleGate()
        defer { leaveLifecycleGate() }
        await drainInitfsSyncQueue(cancelPending: true)
        hotswapRollbackNotice = nil
        lastHotSwap = nil

        let bundledSource = bundled
        let patchResult = try await Task.detached(priority: .userInitiated) { [osStore] in
            try osStore.patchInitfs(base: base, operation: operation, bundled: bundledSource)
        }.value

        watchdogBannerDismissed = false
        lastActionError = nil
        osStatus = patchResult.status

        let wasRunning = on || process != nil
        var didReboot = false
        if wasRunning && rebootIfRunning {
            await stopAndWaitUnlocked(deactivateHost: false)
            startNow()
            didReboot = true
            if case .failed(let why) = state {
                throw EmulatorControlError.internalError(why)
            }
        }
        let freshStatus = osStore.status(bundled: bundled, resolved: resolveSource())
        osStatus = freshStatus
        return (freshStatus, patchResult.entryCount, patchResult.byteCount, didReboot)
    }

    // MARK: - Launch Paths

    private func chooseAccelerator(
        for resolved: ResolvedEmulatorSource,
        policy: EmulatorAccelPolicy,
        forcedAccelerator: EmulatorAccelerator?,
        existingFallbackReason: String?
    ) -> (accel: EmulatorAccelerator?, fingerprint: EmulatorHVFStore.Fingerprint?, fallbackReason: String?, failureReason: String?) {
        let cores = max(1, resolved.plan.cores ?? resolved.manifest.cores)
        if let forcedAccelerator {
            let fp = (forcedAccelerator == .hvf)
                ? EmulatorHVFStore.makeFingerprint(
                    qemuBinary: resolved.qemuBinary,
                    imageBinary: resolved.imageBinary,
                    initfs: resolved.initfs,
                    cores: cores,
                    manifestDigests: resolved.manifest.sha256,
                    usesStockImageDigests: resolved.layer == .stock
                )
                : nil
            return (forcedAccelerator, fp, existingFallbackReason, nil)
        }
        if policy == .tcg {
            return (.tcg, nil, nil, nil)
        }

        let preflight = EmulatorHVFPreflight.check(qemuBinary: resolved.qemuBinary)
        if !preflight.supported {
            let reason = preflight.reason ?? "Apple Hypervisor (HVF) is unavailable."
            if policy == .hvf {
                return (nil, nil, nil, reason)
            }
            return (.tcg, nil, reason, nil)
        }

        let fp = EmulatorHVFStore.makeFingerprint(
            qemuBinary: resolved.qemuBinary,
            imageBinary: resolved.imageBinary,
            initfs: resolved.initfs,
            cores: cores,
            manifestDigests: resolved.manifest.sha256,
            usesStockImageDigests: resolved.layer == .stock
        )
        if policy == .auto {
            let skip = hvfStore.shouldSkipHVF(for: fp)
            if skip.skip {
                return (.tcg, fp, skip.reason ?? "Previous HVF boot failed for this image.", nil)
            }
        }
        return (.hvf, fp, nil, nil)
    }

    private func startWithResolved(
        _ resolved: ResolvedEmulatorSource,
        forcedAccelerator: EmulatorAccelerator? = nil,
        fallbackReason: String? = nil,
        accelOverride: EmulatorAccelPolicy? = nil,
        isFallbackRetry: Bool = false
    ) {
        let policy = accelOverride ?? EmulatorAccelPolicy.resolvePolicy(defaults: AgentIsolation.defaults)
        configuredAccelPolicy = EmulatorAccelPolicy.resolvePolicy(defaults: AgentIsolation.defaults)
        if !isFallbackRetry {
            fallbackAttemptedForSession = false
        }

        let selection = chooseAccelerator(
            for: resolved,
            policy: policy,
            forcedAccelerator: forcedAccelerator,
            existingFallbackReason: fallbackReason
        )
        guard let chosenAccel = selection.accel else {
            activeAccelerator = .tcg
            accelFallbackReason = nil
            state = .failed(selection.failureReason ?? "HVF is unavailable.")
            return
        }

        let fm = FileManager.default
        let sessionUUID = UUID().uuidString
        let dir = fm.temporaryDirectory.appendingPathComponent("violet-emulator-\(sessionUUID.prefix(8))")
        do {
            let storage = try EmulatorStorage(supportDirectory: supportDirectory).prepare()

            let reap = processGuard.reapOrphanIfNeeded(expectedDiskURL: storage.diskURL)
            if reap == .skippedOwnedByLiveInstance {
                state = .failed("Another Violet Agent instance is using this emulator disk.")
                return
            }

            try fm.createDirectory(at: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
            try fm.createDirectory(at: logsDirectory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
            Self.rotateLogIfNeeded(serialLogURL, maxBytes: Self.maxLogFileBytes)
            Self.rotateLogIfNeeded(qemuLogURL, maxBytes: Self.maxLogFileBytes)
            Self.rotateLogIfNeeded(runtimeLogURL, maxBytes: Self.maxLogFileBytes)
            Self.ensureLogFile(serialLogURL)
            Self.ensureLogFile(qemuLogURL)
            serialLogStartOffset = Self.currentFileSize(serialLogURL)
            runtimeLogStartOffset = Self.currentFileSize(runtimeLogURL)
            qemuLogStartOffset = Self.currentFileSize(qemuLogURL)
            let initfsEntries = (try? EmulatorCPIO.summarize(at: resolved.initfs)) ?? []
            launchHasHomeInInitfs = initfsEntries.contains { $0.path == "apps/home" || $0.path.hasPrefix("apps/home/") }
            launchHasAgentInInitfs = initfsEntries.contains { $0.path == "apps/agent" || $0.path.hasPrefix("apps/agent/") }
            launchHasProvisionedState = (EmulatorProvisioner.loadState(in: storage.directory) != nil)
            firstFrameAtUptime = nil
            homeStartedAtUptime = nil
            bootHealthyAtUptime = nil
            pollFrameTimestampsNs.removeAll()
            pollFPS = 0
            watchdogDispatchedForGen = -1

            let macPubHex = AppDelegate.shared.identity.publicKey.rawRepresentation.hex
            let existingState = EmulatorProvisioner.loadState(in: storage.directory)
            let needsProvisioning = AppDelegate.shared.pairingKeysAvailable
                && (existingState == nil || existingState?.macPublicKeyHex != macPubHex)
            if !needsProvisioning, let existingState {
                AppDelegate.shared.registerProvisionedEmulator(publicKeyHex: existingState.emulatorPublicKeyHex)
            }

            let ramURL = dir.appendingPathComponent("guest.ram")
            let ramFD = Darwin.open(ramURL.path, O_RDWR | O_CREAT | O_EXCL | O_CLOEXEC, 0o600)
            guard ramFD >= 0 else { throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO) }
            let truncRes = ftruncate(ramFD, Self.ramSize)
            Darwin.close(ramFD)
            guard truncRes == 0 else { throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO) }

            _ = EmulatorShmRing.prepareGuestRAMBeforeLaunch(ramURL: ramURL)

            let relay = EmulatorNetRelay(ramURL: ramURL, localCompanionDirectory: AppDelegate.shared.localCompanionDirectory)
            try relay.start()
            netRelay = relay

            let preferredQMP = dir.appendingPathComponent("power.sock")
            let qmpURL = AgentIsolation.shortSocketURL(preferred: preferredQMP, prefix: "vq")
            let qmpRelocated = qmpURL.standardizedFileURL != preferredQMP.standardizedFileURL
            if qmpRelocated {
                try? fm.removeItem(at: qmpURL)
            }

            let qemuArgs = BundledEmulatorCommand.arguments(
                resolved: resolved,
                storage: storage,
                ramURL: ramURL,
                qmpSocketURL: qmpURL,
                accelerator: chosenAccel
            )

            let p = Process()
            var readEndToCloseInParent: FileHandle?
            let usingSupervisor: Bool

            if let supervisorBin = resolved.supervisorBinary {
                usingSupervisor = true
                let touchFIFO = dir.appendingPathComponent("touch.fifo")
                guard Darwin.mkfifo(touchFIFO.path, 0o600) == 0 else {
                    throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
                }
                let fd = Darwin.open(touchFIFO.path, O_RDWR | O_CLOEXEC | O_NOFOLLOW)
                guard fd >= 0 else {
                    throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
                }
                AgentIsolation.setCloseOnExec(fd)
                setTouchFD(fd)

                let leash = Pipe()
                AgentIsolation.setCloseOnExec(leash.fileHandleForReading.fileDescriptor)
                AgentIsolation.setCloseOnExec(leash.fileHandleForWriting.fileDescriptor)
                leashWriteHandle = leash.fileHandleForWriting
                readEndToCloseInParent = leash.fileHandleForReading

                p.executableURL = supervisorBin
                p.arguments = [
                    "--parent-pid", String(getpid()),
                    "--qmp-socket", qmpURL.path,
                    "--serial-log", serialLogURL.path,
                    "--qemu-log", qemuLogURL.path,
                    "--touch-fifo", touchFIFO.path,
                    "--pid-file", processGuard.pidFileURL.path,
                    "--disk-path", storage.diskURL.path,
                    "--session-dir", dir.path,
                    "--session-uuid", sessionUUID,
                    "--",
                    resolved.qemuBinary.path,
                ] + qemuArgs
                p.standardInput = leash
                p.standardOutput = FileHandle.nullDevice
                p.standardError = try Self.openLogHandleForAppend(qemuLogURL)
            } else {
                usingSupervisor = false
                let stdinPipe = Pipe()
                let writeFD = Darwin.dup(stdinPipe.fileHandleForWriting.fileDescriptor)
                guard writeFD >= 0 else {
                    throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
                }
                AgentIsolation.setCloseOnExec(writeFD)
                setTouchFD(writeFD)
                try? stdinPipe.fileHandleForWriting.close()

                p.executableURL = resolved.qemuBinary
                p.arguments = qemuArgs
                p.standardInput = stdinPipe
                p.standardOutput = try Self.openLogHandleForAppend(serialLogURL)
                p.standardError = try Self.openLogHandleForAppend(qemuLogURL)
            }

            p.currentDirectoryURL = storage.directory
            p.environment = [
                "HOME": NSHomeDirectory(),
                "TMPDIR": fm.temporaryDirectory.path,
                "PATH": "/usr/bin:/bin:/usr/sbin:/sbin",
            ]

            launchGeneration += 1
            let gen = launchGeneration
            let logURLForExit = qemuLogURL

            p.terminationHandler = { [weak self] exitedProc in
                DispatchQueue.main.async {
                    guard let self, self.process === exitedProc else { return }
                    self.handleProcessExited(
                        gen: gen,
                        exitCode: exitedProc.terminationStatus,
                        fallbackLogURL: logURLForExit
                    )
                }
            }

            try p.run()
            try? readEndToCloseInParent?.close()

            process = p
            folder = dir
            ramPath = ramURL.path
            activeQMPURL = qmpURL
            activeQMPNeedsCleanup = qmpRelocated
            activeSessionUUID = sessionUUID
            activeUsesSupervisor = usingSupervisor
            activeLayer = resolved.layer
            activeResolved = resolved
            activeHVFFingerprint = selection.fingerprint
            activeAccelerator = chosenAccel
            effectiveLaunchPolicy = policy
            accelFallbackReason = selection.fallbackReason
            bootMetrics = EmulatorBootMetrics(accel: chosenAccel.rawValue, firstFrameMs: nil, homeStartedMs: nil, bootHealthyMs: nil)
            awaitingProvisioning = needsProvisioning
            bootHealthyRecorded = false
            bootStartUptime = .now()
            stopping = false
            intentionalRestart = false
            state = .starting

            if !usingSupervisor {
                let qPid = p.processIdentifier
                let record = EmulatorProcessGuard.PIDRecord(
                    supervisorPid: 0,
                    qemuPid: qPid,
                    qemuPgid: Darwin.getpgid(qPid),
                    qemuStartTimeUsec: EmulatorProcessGuard.processStartTimeUsec(pid: qPid) ?? 0,
                    diskPath: storage.diskURL.path,
                    qmpSocketPath: qmpURL.path,
                    sessionDir: dir.path,
                    sessionUUID: sessionUUID
                )
                try? processGuard.writePIDRecord(record)
                activePIDRecord = record
            } else {
                activePIDRecord = nil
            }

            _ = ramInspector.attach(ramURL: ramURL)
            osStore.recordBootLaunch(layer: resolved.layer)
            let bootStatus = osStore.status(bundled: bundled, resolved: resolved)
            launchBootPendingVerify = bootStatus.bootState.pendingVerify
            osStatus = bootStatus
            AppDelegate.shared.setEmulatorActive(true)
            timer = Timer.scheduledTimer(withTimeInterval: 1.0 / 60, repeats: true) { [weak self] _ in self?.tick() }

            if needsProvisioning {
                let desired = EmulatorProvisioner.makeState(existing: existingState, macPublicKeyHex: macPubHex)
                let macName = Host.current().localizedName ?? "Mac"
                DispatchQueue.global(qos: .userInitiated).async { [weak self] in
                    let isCancelled: () -> Bool = {
                        guard let self else { return true }
                        return DispatchQueue.main.sync { self.launchGeneration != gen || self.stopping }
                    }
                    NSLog("Violet emulator: provisioning virtual Wi-Fi (%@) and local Mac pairing", desired.wifiSSID)
                    let wifiOK = EmulatorProvisioner.pushData(
                        ramURL: ramURL,
                        name: "data/networks",
                        data: EmulatorProvisioner.networksPayload(ssid: desired.wifiSSID),
                        cancelled: isCancelled
                    )
                    let agentOK = wifiOK && EmulatorProvisioner.pushData(
                        ramURL: ramURL,
                        name: "data/agent",
                        data: EmulatorProvisioner.agentPayload(state: desired, macName: macName),
                        cancelled: isCancelled
                    )
                    if wifiOK && agentOK {
                        // Allow runtime/open/data.rs async flush to commit /data/networks and /data/agent to disk.
                        Thread.sleep(forTimeInterval: 1.5)
                        try? EmulatorProvisioner.saveState(desired, in: storage.directory)
                        DispatchQueue.main.async {
                            guard let self, self.launchGeneration == gen, !self.stopping else { return }
                            NSLog("Violet emulator: provisioning saved; rebooting into paired session")
                            AppDelegate.shared.registerProvisionedEmulator(publicKeyHex: desired.emulatorPublicKeyHex)
                            Task { @MainActor [weak self] in
                                guard let self, self.launchGeneration == gen, !self.stopping else { return }
                                await self.performProvisioningReboot(gen: gen)
                            }
                        }
                    } else {
                        NSLog("Violet emulator: first-boot provisioning skipped or timed out (wifi=%d agent=%d)", wifiOK ? 1 : 0, agentOK ? 1 : 0)
                        DispatchQueue.main.async {
                            guard let self, self.launchGeneration == gen else { return }
                            self.awaitingProvisioning = false
                        }
                    }
                }
            }
        } catch {
            teardown()
            state = .failed("The emulator couldn’t start: \(error.localizedDescription)")
        }
    }

    @MainActor
    private func performProvisioningReboot(gen: Int) async {
        await enterLifecycleGate()
        defer { leaveLifecycleGate() }
        guard launchGeneration == gen, !stopping else { return }
        let priorPolicy = effectiveLaunchPolicy
        await stopAndWaitUnlocked(deactivateHost: false)
        startNow(accelOverride: priorPolicy)
    }

    private func startFromCheckout(_ root: URL, resolved: ResolvedEmulatorSource, accelOverride: EmulatorAccelPolicy? = nil) {
        let fm = FileManager.default
        if !AgentIsolation.isIsolated {
            // Only symlink repo/build/local-companion when running non-isolated against a local checkout.
            let mine = AppDelegate.shared.localCompanionDirectory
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
        }
        let sessionUUID = UUID().uuidString
        let dir = fm.temporaryDirectory.appendingPathComponent("violet-emulator-\(sessionUUID.prefix(8))")
        do {
            try fm.createDirectory(at: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
            try fm.createDirectory(at: logsDirectory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
            Self.rotateLogIfNeeded(qemuLogURL, maxBytes: Self.maxLogFileBytes)
            Self.ensureLogFile(qemuLogURL)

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
            let fd = Darwin.open(pipe.path, O_RDWR | O_CLOEXEC)
            guard fd >= 0 else { throw CocoaError(.fileWriteUnknown) }
            AgentIsolation.setCloseOnExec(fd)
            setTouchFD(fd)

            let p = Process()
            if let python = Self.python(in: root) {
                p.executableURL = URL(fileURLWithPath: python)
                p.arguments = ["tools/run.py", viewer.path]
            } else {
                p.executableURL = URL(fileURLWithPath: "/usr/bin/env")
                p.arguments = ["python3", "tools/run.py", viewer.path]
            }
            p.currentDirectoryURL = root
            let policy = accelOverride ?? EmulatorAccelPolicy.resolvePolicy(defaults: AgentIsolation.defaults)
            configuredAccelPolicy = EmulatorAccelPolicy.resolvePolicy(defaults: AgentIsolation.defaults)
            var env = ProcessInfo.processInfo.environment
            env["PATH"] = "/opt/homebrew/bin:/usr/local/bin:" + (env["PATH"] ?? "/usr/bin:/bin")
            env["VIOLET_PHONE_BAND"] = "1"
            env["VIOLET_VIEWER_RAM"] = dir.appendingPathComponent("ram-path").path
            env["VIOLET_VIEWER_TOUCH"] = pipe.path
            env["VIOLET_EMULATOR_ACCEL"] = policy.rawValue
            p.environment = env
            p.standardError = try Self.openLogHandleForAppend(qemuLogURL)
            p.standardOutput = FileHandle.nullDevice

            launchGeneration += 1
            let gen = launchGeneration
            let logURLForExit = qemuLogURL
            p.terminationHandler = { [weak self] exitedProc in
                DispatchQueue.main.async {
                    guard let self, self.process === exitedProc else { return }
                    self.handleProcessExited(
                        gen: gen,
                        exitCode: exitedProc.terminationStatus,
                        fallbackLogURL: logURLForExit
                    )
                }
            }
            try p.run()
            process = p
            folder = dir
            ramPath = nil
            activeQMPURL = nil
            activeQMPNeedsCleanup = false
            activeSessionUUID = sessionUUID
            activeUsesSupervisor = false
            activeLayer = resolved.layer
            activeResolved = resolved
            activeHVFFingerprint = nil
            effectiveLaunchPolicy = policy
            fallbackAttemptedForSession = false
            let checkoutAccel: EmulatorAccelerator = (policy == .tcg) ? .tcg : (EmulatorHVFPreflight.isHostHypervisorSupported ? .hvf : .tcg)
            activeAccelerator = checkoutAccel
            accelFallbackReason = nil
            bootMetrics = EmulatorBootMetrics(accel: checkoutAccel.rawValue, firstFrameMs: nil, homeStartedMs: nil, bootHealthyMs: nil)
            awaitingProvisioning = false
            bootHealthyRecorded = false
            bootStartUptime = .now()
            firstFrameAtUptime = nil
            bootHealthyAtUptime = nil
            pollFrameTimestampsNs.removeAll()
            pollFPS = 0
            watchdogDispatchedForGen = -1
            serialLogStartOffset = Self.currentFileSize(serialLogURL)
            runtimeLogStartOffset = Self.currentFileSize(runtimeLogURL)
            qemuLogStartOffset = Self.currentFileSize(qemuLogURL)
            let initfsEntries = (try? EmulatorCPIO.summarize(at: resolved.initfs)) ?? []
            launchHasHomeInInitfs = initfsEntries.contains { $0.path == "apps/home" || $0.path.hasPrefix("apps/home/") }
            launchHasAgentInInitfs = initfsEntries.contains { $0.path == "apps/agent" || $0.path.hasPrefix("apps/agent/") }
            launchHasProvisionedState = EmulatorProvisioner.loadState(in: supportDirectory.appendingPathComponent("emulator", isDirectory: true)) != nil
            homeStartedAtUptime = nil
            stopping = false
            intentionalRestart = false
            state = .starting
            osStore.recordBootLaunch(layer: resolved.layer)
            let bootStatus = osStore.status(bundled: bundled, resolved: resolved)
            launchBootPendingVerify = bootStatus.bootState.pendingVerify
            osStatus = bootStatus
            AppDelegate.shared.setEmulatorActive(true)
            timer = Timer.scheduledTimer(withTimeInterval: 1.0 / 60, repeats: true) { [weak self] _ in self?.tick() }
        } catch {
            teardown()
            state = .failed("The emulator couldn’t start: \(error.localizedDescription)")
        }
    }

    // MARK: - Touch & Gestures

    /// A touch on the screen, normalized x and y from 0 to 1; up when `down` is false.
    func touch(x: Double, y: Double, down: Bool) {
        let px = max(0, min(Self.width - 1, Int(x * Double(Self.width))))
        let py = max(0, min(Self.height - 1, Int(y * Double(Self.height))))
        _ = touchPixel(x: px, y: py, down: down)
    }

    @discardableResult
    func touchPixel(x: Int, y: Int, down: Bool) -> Bool {
        guard on else { return false }
        let px = max(0, min(Self.width - 1, x))
        let py = max(0, min(Self.height - 1, y))
        if ramInspector.shmRing.isDisplayReady {
            touchLock.lock()
            let state: UInt8
            let tx: Int
            let ty: Int
            if down {
                state = primaryTouchDown ? 2 : 1
                tx = px
                ty = py
                lastTouchX = px
                lastTouchY = py
                primaryTouchDown = true
            } else {
                state = 3
                tx = (x == 0 && y == 0) ? lastTouchX : px
                ty = (x == 0 && y == 0) ? lastTouchY : py
                primaryTouchDown = false
            }
            touchLock.unlock()
            let contact = ShmTouchContact(x: tx, y: ty, slotId: 0, state: state)
            return ramInspector.shmRing.sendTouchFrame(contacts: [contact], resetAll: !down).ok
        }
        var report = [UInt8](repeating: 0, count: 6)
        if down {
            report = [9, UInt8(px >> 4), UInt8(py >> 4), UInt8(((px & 15) << 4) | (py & 15)), 1, 1]
        }
        touchLock.lock()
        defer { touchLock.unlock() }
        guard touchFD >= 0 else { return false }
        return report.withUnsafeBytes { raw in
            guard let base = raw.baseAddress else { return false }
            var off = 0
            while off < raw.count {
                let n = Darwin.write(touchFD, base.advanced(by: off), raw.count - off)
                if n > 0 { off += n }
                else if n < 0 && errno == EINTR { continue }
                else { return false }
            }
            return true
        }
    }

    @discardableResult
    func sendMultiTouch(contacts: [ShmTouchContact], resetAll: Bool = false) -> (ok: Bool, seq: UInt32) {
        guard on, ramInspector.shmRing.isDisplayReady else { return (false, 0) }
        return ramInspector.shmRing.sendTouchFrame(contacts: contacts, resetAll: resetAll)
    }

    func sendText(_ text: String) async throws -> ShmCmdResult {
        guard on, ramInspector.shmRing.isGuestReady else {
            throw EmulatorControlError.unavailable("Emulator VSHM command ring is not ready.")
        }
        return await Task.detached(priority: .userInteractive) { [ramInspector] in
            ramInspector.shmRing.pushText(text)
        }.value
    }

    func sendKey(code: UInt16, action: UInt32 = 2) async throws -> ShmCmdResult {
        guard on, ramInspector.shmRing.isGuestReady else {
            throw EmulatorControlError.unavailable("Emulator VSHM command ring is not ready.")
        }
        return await Task.detached(priority: .userInteractive) { [ramInspector] in
            ramInspector.shmRing.sendKey(code: code, action: action)
        }.value
    }

    func sendTextAsync(_ text: String) {
        guard on, ramInspector.shmRing.isGuestReady else { return }
        Task.detached(priority: .userInteractive) { [ramInspector] in
            _ = ramInspector.shmRing.pushText(text)
        }
    }

    func sendKeyAsync(_ code: UInt16, action: UInt32 = 2) {
        guard on, ramInspector.shmRing.isGuestReady else { return }
        Task.detached(priority: .userInteractive) { [ramInspector] in
            _ = ramInspector.shmRing.sendKey(code: code, action: action)
        }
    }

    func tap(x: Int, y: Int, holdMs: Int = 60) async throws {
        guard on else { throw EmulatorControlError.conflict("Emulator is not running.") }
        guard touchPixel(x: x, y: y, down: true) else {
            throw EmulatorControlError.unavailable("Touch channel is not ready.")
        }
        let ms = max(10, min(2000, holdMs))
        try? await Task.sleep(for: .milliseconds(ms))
        _ = touchPixel(x: 0, y: 0, down: false)
    }

    func swipe(x1: Int, y1: Int, x2: Int, y2: Int, durationMs: Int = 350) async throws {
        guard on else { throw EmulatorControlError.conflict("Emulator is not running.") }
        let clampedMs = max(60, min(3000, durationMs))
        let steps = max(4, min(24, clampedMs / 25))
        guard touchPixel(x: x1, y: y1, down: true) else {
            throw EmulatorControlError.unavailable("Touch channel is not ready.")
        }
        let stepNs = clampedMs / steps
        for i in 1...steps {
            try? await Task.sleep(for: .milliseconds(stepNs))
            let t = Double(i) / Double(steps)
            let cx = Int((Double(x1) + Double(x2 - x1) * t).rounded())
            let cy = Int((Double(y1) + Double(y2 - y1) * t).rounded())
            _ = touchPixel(x: cx, y: cy, down: true)
        }
        try? await Task.sleep(for: .milliseconds(25))
        _ = touchPixel(x: 0, y: 0, down: false)
    }

    func homeGesture() async throws {
        guard on else { throw EmulatorControlError.conflict("Emulator is not running.") }
        if ramInspector.shmRing.isGuestReady {
            let res = await Task.detached(priority: .userInteractive) { [ramInspector] in
                ramInspector.shmRing.goHome()
            }.value
            if !res.ok {
                throw EmulatorControlError.internalError(res.errorMessage ?? "Failed to go Home via VSHM.")
            }
            shmTelemetry = ramInspector.shmRing.readTelemetry()
            return
        }
        // Matches `targets/qemu/faceplate_viewer.py::swipe_home`.
        guard touchPixel(x: 359, y: 1586, down: true) else {
            throw EmulatorControlError.unavailable("Touch channel is not ready.")
        }
        try? await Task.sleep(for: .milliseconds(100))
        for y in [1520, 1450, 1350, 1200, 1000, 840] {
            _ = touchPixel(x: 359, y: y, down: true)
            try? await Task.sleep(for: .milliseconds(35))
        }
        _ = touchPixel(x: 0, y: 0, down: false)
    }

    // MARK: - Power, Screenshots, Logs, Apps & Data

    func pressPowerKey(holdMs: Int = 120) -> Bool {
        if holdMs < 400, ramInspector.shmRing.isGuestReady {
            let ok = ramInspector.shmRing.power(op: 2).ok
            shmTelemetry = ramInspector.shmRing.readTelemetry()
            publishPowerState(ramInspector.readPowerState())
            return ok
        }
        let ok = ramInspector.pressPowerKey(holdMs: holdMs)
        publishPowerState(ramInspector.readPowerState())
        return ok
    }

    func wake() -> Bool {
        var ok = false
        if ramInspector.shmRing.isGuestReady {
            ok = ramInspector.shmRing.power(op: 0).ok
            shmTelemetry = ramInspector.shmRing.readTelemetry()
        }
        ok = ramInspector.wake() || ok
        publishPowerState(ramInspector.readPowerState())
        return ok
    }

    func setBattery(percent: Int) -> Bool {
        let ok = ramInspector.setBattery(percent: percent)
        publishPowerState(ramInspector.readPowerState())
        return ok
    }

    private func publishPowerState(_ next: EmulatorPowerState?) {
        if Thread.isMainThread {
            powerState = next
        } else {
            DispatchQueue.main.async { [weak self] in
                self?.powerState = next
            }
        }
    }

    func captureScreenshotPNG() -> Data? {
        ramInspector.framebufferPNG()
    }

    @MainActor
    func capturePhoneLinkScreenshotPNG() async throws -> Data {
        guard let tenant = AppDelegate.shared.emulatorTenant, tenant.online else {
            throw EmulatorControlError.unavailable("Emulator PhoneLink is not online.")
        }
        return try await withCheckedThrowingContinuation { cont in
            tenant.capturePhoneScreen { ok, err in
                if ok,
                   let img = tenant.activeMirrorFrame,
                   let tiff = img.tiffRepresentation,
                   let rep = NSBitmapImageRep(data: tiff),
                   let png = rep.representation(using: .png, properties: [:]) {
                    cont.resume(returning: png)
                } else {
                    cont.resume(throwing: EmulatorControlError.unavailable(err ?? "PhoneLink screen unavailable."))
                }
            }
        }
    }

    func readLogs(source: String, tail: Int = 200) throws -> (path: String, lines: [String], text: String) {
        let clampedTail = max(1, min(5000, tail))
        let url: URL
        switch source {
        case "serial":
            url = serialLogURL
        case "runtime":
            if ramInspector.isAttached {
                ramInspector.drainRuntimeLog(to: runtimeLogURL, maxLogBytes: Self.maxLogFileBytes)
            }
            url = runtimeLogURL
        case "qemu":
            url = qemuLogURL
        case "host":
            url = supportDirectory.appendingPathComponent("host.log")
        case "agent":
            let tenantSupport: URL? = Thread.isMainThread
                ? AppDelegate.shared.emulatorTenant?.support
                : DispatchQueue.main.sync { AppDelegate.shared.emulatorTenant?.support }
            if let tenantSupport {
                url = tenantSupport.appendingPathComponent("agent.log")
            } else {
                url = supportDirectory.appendingPathComponent("agent.log")
            }
        default:
            throw EmulatorControlError.invalidRequest("Unknown log source '\(source)'. Expected serial|runtime|qemu|host|agent.")
        }

        let lines = Self.readTrailingLines(from: url, count: clampedTail)
        let text = lines.isEmpty ? "" : lines.joined(separator: "\n") + "\n"
        return (url.path, lines, text)
    }

    func listInitfs(base: String = "active") throws -> (path: String, entries: [CPIOEntrySummary]) {
        let initfsURL: URL
        if base == "stock" {
            guard let bundled else { throw EmulatorControlError.unavailable("Stock bundled initfs.cpio is not available.") }
            initfsURL = bundled.initfs
        } else {
            guard let resolved = resolveSource() else {
                throw EmulatorControlError.unavailable("No active emulator OS source found.")
            }
            initfsURL = resolved.initfs
        }
        let entries = try EmulatorCPIO.summarize(at: initfsURL)
        return (initfsURL.path, entries)
    }

    @MainActor
    func listApps() -> (online: Bool, freeBytes: Int64?, pythonInstalled: Bool?, apps: [PhoneApp], initfsApps: [(name: String, title: String)]) {
        let initfsApps = Self.readInitfsHomeApps(initfsURL: resolveSource()?.initfs)
        let tenant = AppDelegate.shared.emulatorTenant
        if ramInspector.shmRing.isGuestReady {
            let res = ramInspector.shmRing.listApps()
            if res.ok, let json = res.json, let rawApps = json["apps"] as? [[String: Any]] {
                let initNames = Set(initfsApps.map(\.name))
                let parsed: [PhoneApp] = rawApps.compactMap { row in
                    guard let name = row["name"] as? String else { return nil }
                    let title = (row["title"] as? String) ?? name
                    let running = (row["running"] as? Bool) ?? false
                    let builtIn = name == "home" || name == "settings" || name == "agent" || initNames.contains(name)
                    return PhoneApp(name: name, title: title, bytes: nil, builtIn: builtIn, runningOnPhone: running)
                }
                return (
                    online: true,
                    freeBytes: tenant?.phoneAppsFreeBytes,
                    pythonInstalled: parsed.contains(where: { $0.name == "python" }),
                    apps: parsed,
                    initfsApps: initfsApps
                )
            }
        }
        if let tenant, tenant.online, tenant.phoneApps.isEmpty && !tenant.phoneAppsSyncing {
            tenant.refreshPhoneApps()
        }
        return (
            online: tenant?.online ?? false,
            freeBytes: tenant?.phoneAppsFreeBytes,
            pythonInstalled: tenant?.phoneAppsPythonInstalled,
            apps: tenant?.phoneApps ?? [],
            initfsApps: initfsApps
        )
    }

    @MainActor
    func installApp(
        name: String,
        title: String?,
        bundleData: Data?,
        binaryData: Data?,
        manifestText: String?,
        launch: Bool,
        allowHotSwap: Bool = true
    ) async throws -> (method: String, rebooted: Bool, launched: Bool) {
        let cleanName = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cleanName.isEmpty,
              !cleanName.contains("/"),
              !cleanName.contains(".."),
              !cleanName.contains("\t") else {
            throw EmulatorControlError.invalidRequest("Invalid app name '\(name)'.")
        }

        if let resolved = resolveSource(),
           Self.isBuiltInInitfsApp(name: cleanName, initfsURL: resolved.initfs) {
            guard let binaryData, bundleData == nil else {
                throw EmulatorControlError.invalidRequest(
                    "'\(cleanName)' is a built-in ROM app in initfs.cpio; provide a binaryPath or use /v1/os/initfs/patch."
                )
            }
            if allowHotSwap && on && ramInspector.isVHSPAvailable() {
                let res = try await hotSwapApp(
                    name: cleanName,
                    binaryData: binaryData,
                    title: title,
                    launch: launch,
                    persist: true
                )
                guard res.ok && !res.rolledBack else {
                    let msg = res.detail.isEmpty
                        ? "Live hot-swap for '\(cleanName)' failed (\(res.statusLabel))."
                        : res.detail
                    throw EmulatorControlError.internalError(msg)
                }
                return (method: "hotswap", rebooted: false, launched: launch)
            }
            var setFiles: [(path: String, data: Data, mode: UInt32)] = [
                (path: "apps/\(cleanName)", data: binaryData, mode: 0o100755),
            ]
            if let manifestText {
                setFiles.append((path: "apps/.manifests/\(cleanName)", data: Data(manifestText.utf8), mode: 0o100644))
            }
            var titles: [String: String] = [:]
            if let title, !title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                titles[cleanName] = title
            }
            let op = EmulatorCPIO.PatchOperation(setFiles: setFiles, removePaths: [], homeTitles: titles)
            let patched = try await patchInitfs(base: "active", operation: op, rebootIfRunning: true)
            return (method: "initfs", rebooted: patched.rebooted, launched: false)
        }

        guard ramInspector.isAttached else {
            throw EmulatorControlError.conflict("Emulator must be running with RAM attached to install user apps.")
        }

        let payload: Data
        if let bundleData {
            guard bundleData.starts(with: Data("VBDL1\0\0\0".utf8)) else {
                throw EmulatorControlError.invalidRequest("Bundle file is not a valid VBDL1 archive.")
            }
            payload = bundleData
        } else if let binaryData {
            payload = try EmulatorVBDL1.packSingleApp(name: cleanName, binaryData: binaryData, manifestText: manifestText)
        } else {
            throw EmulatorControlError.invalidRequest("Provide either bundlePath or binaryPath/dataBase64.")
        }

        let ok: Bool
        if ramInspector.shmRing.isGuestReady {
            ok = await Task.detached(priority: .userInitiated) { [ramInspector] in
                ramInspector.shmRing.installArtifact(name: cleanName, title: title, data: payload, rawELF: false).ok
            }.value
        } else {
            ok = await Task.detached(priority: .userInitiated) { [ramInspector] in
                ramInspector.pushBundle(name: cleanName, title: title, vbdlData: payload)
            }.value
        }
        guard ok else {
            throw EmulatorControlError.internalError("Shared-RAM VBDL1 bundle push for '\(cleanName)' failed or timed out.")
        }

        AppDelegate.shared.emulatorTenant?.refreshPhoneApps()

        var launched = false
        if launch {
            _ = try await launchApp(name: cleanName)
            launched = true
        }
        return (method: "vbdl1", rebooted: false, launched: launched)
    }

    @MainActor
    func launchApp(name: String) async throws -> String? {
        if ramInspector.shmRing.isGuestReady {
            let res = await Task.detached(priority: .userInteractive) { [ramInspector] in
                ramInspector.shmRing.launchApp(name: name)
            }.value
            shmTelemetry = ramInspector.shmRing.readTelemetry()
            if res.ok {
                return (res.json?["path"] as? String) ?? "/apps/\(name)"
            }
            if res.status == -2 || res.status == -22 || res.status == -5 {
                throw EmulatorControlError.notFound(res.errorMessage ?? "Could not launch \(name).")
            }
        }
        guard let tenant = AppDelegate.shared.emulatorTenant, tenant.online else {
            throw EmulatorControlError.unavailable("Emulator PhoneLink is not online yet.")
        }
        return try await withCheckedThrowingContinuation { cont in
            tenant.openAppOnPhone(name) { ok, _, pkg, reason in
                if ok {
                    cont.resume(returning: pkg)
                } else {
                    cont.resume(throwing: EmulatorControlError.internalError(reason ?? "Could not launch \(name)."))
                }
            }
        }
    }

    @MainActor
    func uninstallApp(name: String) async throws -> String {
        if ramInspector.shmRing.isGuestReady {
            let res = await Task.detached(priority: .userInitiated) { [ramInspector] in
                ramInspector.shmRing.uninstallApp(name: name)
            }.value
            if res.ok {
                AppDelegate.shared.emulatorTenant?.refreshPhoneApps()
                return "Uninstalled \(name)"
            }
            if res.status == -1 || res.status == -22 {
                throw EmulatorControlError.invalidRequest(res.errorMessage ?? "Could not uninstall \(name).")
            }
        }
        guard let tenant = AppDelegate.shared.emulatorTenant, tenant.online else {
            throw EmulatorControlError.unavailable("Emulator PhoneLink is not online yet.")
        }
        return try await withCheckedThrowingContinuation { cont in
            tenant.uninstallPhoneApp(name) { ok, msg in
                if ok {
                    cont.resume(returning: msg)
                } else {
                    cont.resume(throwing: EmulatorControlError.internalError(msg))
                }
            }
        }
    }

    func pushData(relativePath: String, data: Data) throws -> String {
        let trimmed = relativePath.trimmingCharacters(in: .whitespacesAndNewlines)
        let stripped = trimmed.hasPrefix("/") ? String(trimmed.dropFirst()) : trimmed
        let cleanRel = stripped.hasPrefix("data/") ? String(stripped.dropFirst("data/".count)) : stripped
        let segments = cleanRel.split(separator: "/", omittingEmptySubsequences: false)
        guard !cleanRel.isEmpty,
              !cleanRel.hasPrefix("."),
              !cleanRel.contains("\0"),
              segments.allSatisfy({ !$0.isEmpty && $0 != "." && $0 != ".." }) else {
            throw EmulatorControlError.invalidRequest("Unsafe /data relative path '\(relativePath)'.")
        }
        let pushName = "data/\(cleanRel)"
        guard pushName.utf8.count < 192 else {
            throw EmulatorControlError.invalidRequest("Destination path '\(pushName)' exceeds 191 bytes.")
        }
        guard ramInspector.isAttached else {
            throw EmulatorControlError.conflict("Emulator must be running with RAM attached to push /data files.")
        }
        if ramInspector.shmRing.isGuestReady {
            let res = ramInspector.shmRing.pushData(relativePath: cleanRel, data: data)
            guard res.ok else {
                throw EmulatorControlError.internalError(res.errorMessage ?? "Failed to push '\(pushName)' over VSHM.")
            }
            return pushName
        }
        guard ramInspector.pushData(name: pushName, data: data) else {
            throw EmulatorControlError.internalError("Failed to push '\(pushName)' over shared RAM.")
        }
        return pushName
    }

    // MARK: - Checkout Choose / Build

    /// Choose a VioletOS checkout that has the emulator built.
    func choose() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.prompt = "Use this folder"
        panel.message = "Choose a VioletOS checkout with the emulator built (build/sel4/qemu-aarch64)."
        guard panel.runModal() == .OK, let url = panel.url else { return }
        AgentIsolation.defaults.set(url.path, forKey: "emulatorRoot")
        state = .off
        refreshOSStatus()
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

    // MARK: - Frame & Watchdog Tick

    private static func elapsedMs(from start: DispatchTime, to end: DispatchTime) -> Int {
        guard end >= start else { return 0 }
        let ns = end.uptimeNanoseconds &- start.uptimeNanoseconds
        return Int(ns / 1_000_000)
    }

    private func recordPresentedFrameTimestamp() {
        let nowNs = DispatchTime.now().uptimeNanoseconds
        pollFrameTimestampsNs.append(nowNs)
        let windowNs: UInt64 = 2_000_000_000
        let cutoff = nowNs > windowNs ? nowNs - windowNs : 0
        pollFrameTimestampsNs.removeAll { $0 < cutoff }
        if pollFrameTimestampsNs.count >= 2,
           let first = pollFrameTimestampsNs.first,
           nowNs > first {
            let spanSec = Double(nowNs - first) / 1_000_000_000.0
            if spanSec > 0.05 {
                pollFPS = Double(pollFrameTimestampsNs.count - 1) / spanSec
            }
        } else {
            pollFPS = Double(pollFrameTimestampsNs.count)
        }
    }

    private func decayIdlePollFPS() {
        let nowNs = DispatchTime.now().uptimeNanoseconds
        let windowNs: UInt64 = 2_000_000_000
        let cutoff = nowNs > windowNs ? nowNs - windowNs : 0
        pollFrameTimestampsNs.removeAll { $0 < cutoff }
        if pollFrameTimestampsNs.isEmpty {
            if pollFPS != 0 { pollFPS = 0 }
        }
    }

    private func dispatchWatchdogFailure(reason: String, serialTail: String, gen: Int) {
        guard watchdogDispatchedForGen != gen else { return }
        watchdogDispatchedForGen = gen
        let expectedStop = stopEpoch
        Task { @MainActor [weak self] in
            await self?.handleWatchdogFailure(
                reason: reason,
                serialTail: serialTail,
                gen: gen,
                expectedStopEpoch: expectedStop
            )
        }
    }

    private func tick() {
        if awaitingProvisioning {
            if Date().timeIntervalSince(lastSlowPoll) >= 0.5 {
                lastSlowPoll = Date()
                if ramInspector.isAttached {
                    ramInspector.drainRuntimeLog(to: runtimeLogURL, maxLogBytes: Self.maxLogFileBytes)
                }
                let gen = launchGeneration
                if let refusal = scanSerialForBootRefusal() {
                    let tail = Self.readTrailingLines(from: serialLogURL, count: 40).joined(separator: "\n")
                    dispatchWatchdogFailure(reason: refusal, serialTail: tail, gen: gen)
                    return
                }
                let elapsedNs = DispatchTime.now().uptimeNanoseconds &- bootStartUptime.uptimeNanoseconds
                let limitNs = UInt64(Self.bootTimeoutSeconds * 1_000_000_000)
                if DispatchTime.now() >= bootStartUptime && elapsedNs >= limitNs {
                    let tail = Self.readTrailingLines(from: serialLogURL, count: 40).joined(separator: "\n")
                    dispatchWatchdogFailure(
                        reason: "Emulator boot timed out after \(Int(Self.bootTimeoutSeconds))s.",
                        serialTail: tail,
                        gen: gen
                    )
                }
            }
            return
        }

        if !ramInspector.isAttached {
            attachRAMIfReady()
        }

        let now = Date()
        let force = now.timeIntervalSince(lastFull) > 0.5
        if let polled = ramInspector.pollFramebufferIfChanged(
            lastSeq: lastSeq,
            force: force,
            requireVisibleContent: state == .starting
        ) {
            lastSeq = polled.seq
            lastFull = now
            frame = polled.image
            if polled.seqChanged {
                recordPresentedFrameTimestamp()
            }
            if state == .starting {
                state = .running
                let firstAt = firstFrameAtUptime ?? .now()
                firstFrameAtUptime = firstAt
                bootMetrics?.firstFrameMs = Self.elapsedMs(from: bootStartUptime, to: firstAt)
                NSLog("Violet emulator: first frame (%@, %d ms)", activeAccelerator.rawValue, bootMetrics?.firstFrameMs ?? -1)
            }
            if let out = ProcessInfo.processInfo.environment["VIOLET_EMULATOR_FRAME"],
               now.timeIntervalSince(lastWritten) > 3 {
                lastWritten = now
                let rep = NSBitmapImageRep(cgImage: polled.image)
                try? rep.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: out))
            }
        }

        if ramInspector.isAttached && now.timeIntervalSince(lastHotswapPoll) >= 0.1 {
            lastHotswapPoll = now
            pollVHSPStateAndHandleRollback()
        }

        if now.timeIntervalSince(lastSlowPoll) >= 0.5 {
            lastSlowPoll = now
            decayIdlePollFPS()
            if ramInspector.isAttached {
                ramInspector.drainRuntimeLog(to: runtimeLogURL, maxLogBytes: Self.maxLogFileBytes)
                compositorTelemetry = ramInspector.readCompositorTelemetry()
                powerState = ramInspector.readPowerState()
                shmTelemetry = ramInspector.shmRing.readTelemetry()
            }
            checkBootWatchdog()
        }
    }

    private func attachRAMIfReady() {
        let path: String?
        if let direct = ramPath {
            path = direct
        } else if let folder,
                  let reported = try? String(contentsOf: folder.appendingPathComponent("ram-path"), encoding: .utf8)
                      .trimmingCharacters(in: .whitespacesAndNewlines),
                  !reported.isEmpty {
            path = reported
        } else {
            path = nil
        }
        guard let path else { return }
        _ = ramInspector.attach(ramURL: URL(fileURLWithPath: path))
    }

    private func checkBootWatchdog() {
        let gen = launchGeneration
        if let refusal = scanSerialForBootRefusal() {
            let tail = Self.readTrailingLines(from: serialLogURL, count: 40).joined(separator: "\n")
            dispatchWatchdogFailure(reason: refusal, serialTail: tail, gen: gen)
            return
        }

        let runtimeText = readLogText(at: runtimeLogURL, fromOffset: runtimeLogStartOffset)
        let homeStarted = runtimeText.contains("started /apps/home as pid ")
        if homeStarted && homeStartedAtUptime == nil {
            let nowUp = DispatchTime.now()
            homeStartedAtUptime = nowUp
            bootMetrics?.homeStartedMs = Self.elapsedMs(from: bootStartUptime, to: nowUp)
        }

        if !bootHealthyRecorded {
            let displayAlive = (state == .running)
                || (ramInspector.readDirtyState()?.hasMagic == true)
                || ramInspector.hasVisiblePixels()
            let emulatorOnline = AppDelegate.shared.emulatorTenant?.online ?? false

            if launchBootPendingVerify {
                if !launchHasHomeInInitfs {
                    let tail = Self.readTrailingLines(from: serialLogURL, count: 40).joined(separator: "\n")
                    dispatchWatchdogFailure(reason: "initfs.cpio missing apps/home", serialTail: tail, gen: gen)
                    return
                }

                let serialText = readLogText(at: serialLogURL, fromOffset: serialLogStartOffset)
                if let failureReason = detectUserspaceBootFailure(runtimeText: runtimeText, serialText: serialText) {
                    let tail = Self.readTrailingLines(from: serialLogURL, count: 40).joined(separator: "\n")
                    dispatchWatchdogFailure(reason: failureReason, serialTail: tail, gen: gen)
                    return
                }

                let requiresOnlineAgent = launchHasAgentInInitfs && launchHasProvisionedState
                let livenessSatisfied: Bool
                if requiresOnlineAgent {
                    livenessSatisfied = emulatorOnline && homeStarted && displayAlive
                } else if state == .running,
                          !awaitingProvisioning,
                          ramInspector.hasOLOGActivity(),
                          homeStarted,
                          (compositorTelemetry?.frames ?? 0) > 5,
                          let frameAt = firstFrameAtUptime {
                    let dwellNs = DispatchTime.now().uptimeNanoseconds &- frameAt.uptimeNanoseconds
                    livenessSatisfied = DispatchTime.now() >= frameAt && dwellNs >= 4_000_000_000
                } else {
                    livenessSatisfied = false
                }

                if livenessSatisfied {
                    let nowUp = DispatchTime.now()
                    bootHealthyRecorded = true
                    bootHealthyAtUptime = nowUp
                    bootMetrics?.bootHealthyMs = Self.elapsedMs(from: bootStartUptime, to: nowUp)
                    launchBootPendingVerify = false
                    if activeAccelerator == .hvf, let fp = activeHVFFingerprint {
                        hvfStore.recordHealthy(fingerprint: fp)
                    }
                    osStore.recordBootHealthy()
                    refreshOSStatus()
                    return
                }
            } else {
                let guestAlive = ramInspector.hasOLOGActivity() || emulatorOnline
                if displayAlive && guestAlive {
                    let nowUp = DispatchTime.now()
                    bootHealthyRecorded = true
                    bootHealthyAtUptime = nowUp
                    bootMetrics?.bootHealthyMs = Self.elapsedMs(from: bootStartUptime, to: nowUp)
                    if activeAccelerator == .hvf, let fp = activeHVFFingerprint {
                        hvfStore.recordHealthy(fingerprint: fp)
                    }
                    osStore.recordBootHealthy()
                    refreshOSStatus()
                    return
                }
            }

            let elapsedNs = DispatchTime.now().uptimeNanoseconds &- bootStartUptime.uptimeNanoseconds
            let limitNs = UInt64(Self.bootTimeoutSeconds * 1_000_000_000)
            if DispatchTime.now() >= bootStartUptime && elapsedNs >= limitNs {
                let tail = Self.readTrailingLines(from: serialLogURL, count: 40).joined(separator: "\n")
                dispatchWatchdogFailure(
                    reason: "Emulator boot timed out after \(Int(Self.bootTimeoutSeconds))s.",
                    serialTail: tail,
                    gen: gen
                )
            }
        }
    }

    private func detectUserspaceBootFailure(runtimeText: String, serialText: String) -> String? {
        if !launchHasHomeInInitfs {
            return "initfs.cpio missing apps/home"
        }
        if serialText.contains("VioletOS loader: boot refused") {
            return "VioletOS loader: boot refused"
        }
        if runtimeText.contains("could not start Home:") || runtimeText.contains("could not start /apps/home") {
            return "Custom initfs.cpio failed to launch /apps/home."
        }
        if launchHasAgentInInitfs && launchHasProvisionedState && runtimeText.contains("could not start the agent:") {
            return "Custom initfs.cpio failed to launch /apps/agent."
        }
        for line in runtimeText.split(separator: "\n") {
            if line.contains("/apps/home (pid ")
                && (line.contains("exited with status") || line.contains("fault ") || line.contains("bad memory access") || line.contains(": closed")) {
                return "Custom /apps/home terminated unexpectedly during boot."
            }
        }
        return nil
    }

    private func readLogText(at url: URL, fromOffset offset: UInt64) -> String {
        guard let fh = try? FileHandle(forReadingFrom: url) else { return "" }
        defer { try? fh.close() }
        let fileSize = (try? fh.seekToEnd()) ?? 0
        guard fileSize > offset else { return "" }
        try? fh.seek(toOffset: offset)
        let chunk = (try? fh.read(upToCount: 256 * 1024)) ?? Data()
        return String(decoding: chunk, as: UTF8.self)
    }

    @MainActor
    private func performHVFFallbackToTCG(
        expectedGen: Int,
        expectedStopEpoch: UInt64,
        resolved: ResolvedEmulatorSource,
        policy: EmulatorAccelPolicy,
        reason: String
    ) async {
        guard launchGeneration == expectedGen,
              stopEpoch == expectedStopEpoch,
              !stopping,
              !intentionalRestart else {
            return
        }
        await enterLifecycleGate()
        defer { leaveLifecycleGate() }
        guard launchGeneration == expectedGen,
              stopEpoch == expectedStopEpoch,
              !stopping,
              !intentionalRestart else {
            return
        }
        fallbackAttemptedForSession = true
        let fbReason = "HVF unavailable (\(reason)); running on TCG."
        NSLog("Violet emulator: %@", fbReason)
        startWithResolved(
            resolved,
            forcedAccelerator: .tcg,
            fallbackReason: fbReason,
            accelOverride: policy,
            isFallbackRetry: true
        )
    }

    @MainActor
    private func handleWatchdogFailure(
        reason: String,
        serialTail: String,
        gen: Int,
        expectedStopEpoch: UInt64
    ) async {
        guard launchGeneration == gen,
              stopEpoch == expectedStopEpoch,
              !stopping,
              !intentionalRestart,
              !bootHealthyRecorded else {
            return
        }
        await enterLifecycleGate()
        defer { leaveLifecycleGate() }
        guard launchGeneration == gen,
              stopEpoch == expectedStopEpoch,
              !stopping,
              !intentionalRestart,
              !bootHealthyRecorded else {
            return
        }

        if activeAccelerator == .hvf,
           effectiveLaunchPolicy == .auto,
           !fallbackAttemptedForSession,
           let resolvedForRetry = activeResolved {
            let fp = activeHVFFingerprint
            let pendingVerify = launchBootPendingVerify
            let policy = effectiveLaunchPolicy
            await stopAndWaitUnlocked(deactivateHost: false)
            guard launchGeneration == gen,
                  stopEpoch == expectedStopEpoch,
                  !stopping,
                  !intentionalRestart else {
                return
            }
            if let fp {
                let kind: EmulatorHVFStore.FailureKind = reason.contains("timed out")
                    ? .watchdogTimeout
                    : (reason.contains("boot refused") ? .bootRefusal : .bootFailure)
                hvfStore.recordFailure(
                    fingerprint: fp,
                    kind: kind,
                    reason: reason,
                    isOverridePendingVerify: pendingVerify
                )
            }
            fallbackAttemptedForSession = true
            let fbReason = "HVF boot failed (\(reason)); fell back to TCG."
            NSLog("Violet emulator: %@", fbReason)
            startWithResolved(
                resolvedForRetry,
                forcedAccelerator: .tcg,
                fallbackReason: fbReason,
                accelOverride: policy,
                isFallbackRetry: true
            )
            return
        }

        await stopAndWaitUnlocked(deactivateHost: true)
        let reverted = osStore.recordBootFailure(reason: reason, serialTail: serialTail, maxAttempts: 2)
        if reverted {
            hvfStore.clearTransientFailure()
            watchdogBannerDismissed = false
        }
        refreshOSStatus()
        state = .failed(reverted ? "\(reason) (auto-reverted to previous/stock OS)" : reason)
    }

    @MainActor
    private func handleProcessExited(gen: Int, exitCode: Int32, fallbackLogURL: URL) {
        finishProcessExitWaiters()
        guard launchGeneration == gen else { return }

        if ramInspector.isAttached {
            ramInspector.drainRuntimeLog(to: runtimeLogURL, maxLogBytes: Self.maxLogFileBytes)
        }

        let wasStopping = stopping
        let wasIntentional = intentionalRestart
        let wasHealthy = bootHealthyRecorded
        let refusal = scanSerialForBootRefusal()
        let serialTail = Self.readTrailingLines(from: serialLogURL, count: 40).joined(separator: "\n")
        let qemuText = readLogText(at: fallbackLogURL, fromOffset: qemuLogStartOffset)
        var qemuLines = qemuText.components(separatedBy: "\n").filter { !$0.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
        if qemuLines.count > 4 { qemuLines = Array(qemuLines.suffix(4)) }
        let qemuTail = qemuLines.joined(separator: " ")

        let canFallbackToTCG = (activeAccelerator == .hvf)
            && !wasHealthy
            && !wasStopping
            && !wasIntentional
            && effectiveLaunchPolicy == .auto
            && !fallbackAttemptedForSession
            && activeResolved != nil

        if canFallbackToTCG, let resolvedForRetry = activeResolved {
            let expectedStop = stopEpoch
            let fp = activeHVFFingerprint
            let pendingVerify = launchBootPendingVerify
            let policy = effectiveLaunchPolicy
            let reason: String
            if let refusal {
                reason = refusal
            } else if !qemuTail.isEmpty {
                reason = String(qemuTail.prefix(220))
            } else {
                reason = "HVF exited (status \(exitCode))."
            }
            if let fp {
                hvfStore.recordFailure(
                    fingerprint: fp,
                    kind: refusal != nil ? .bootRefusal : .hypervisorExit,
                    reason: reason,
                    isOverridePendingVerify: pendingVerify
                )
            }
            teardown(deactivateHost: false)
            stopping = false
            intentionalRestart = false
            state = .starting
            Task { @MainActor [weak self] in
                await self?.performHVFFallbackToTCG(
                    expectedGen: gen,
                    expectedStopEpoch: expectedStop,
                    resolved: resolvedForRetry,
                    policy: policy,
                    reason: reason
                )
            }
            return
        }

        teardown(deactivateHost: !wasIntentional)

        if wasStopping || wasIntentional {
            state = .off
            stopping = false
            intentionalRestart = false
            return
        }

        let reason: String
        if let refusal {
            reason = refusal
        } else if !qemuTail.isEmpty {
            reason = String(qemuTail.prefix(220))
        } else {
            reason = "The emulator stopped unexpectedly (status \(exitCode))."
        }

        var reverted = false
        if !wasHealthy {
            reverted = osStore.recordBootFailure(reason: reason, serialTail: serialTail, maxAttempts: 2)
            if reverted {
                hvfStore.clearTransientFailure()
                watchdogBannerDismissed = false
            }
        }
        refreshOSStatus()
        state = .failed(reverted ? "\(reason) (auto-reverted to previous/stock OS)" : reason)
        stopping = false
        intentionalRestart = false
    }

    private func scanSerialForBootRefusal() -> String? {
        guard let fh = try? FileHandle(forReadingFrom: serialLogURL) else { return nil }
        defer { try? fh.close() }
        let fileSize = (try? fh.seekToEnd()) ?? 0
        guard fileSize > serialLogStartOffset else { return nil }
        try? fh.seek(toOffset: serialLogStartOffset)
        let chunk = (try? fh.read(upToCount: 256 * 1024)) ?? Data()
        let text = String(decoding: chunk, as: UTF8.self)
        for line in text.split(separator: "\n") where line.contains("VioletOS loader: boot refused") {
            return String(line).trimmingCharacters(in: .whitespacesAndNewlines)
        }
        return nil
    }

    // MARK: - Helpers & Teardown

    private func setTouchFD(_ fd: Int32) {
        ramInspector.shmRing.setDoorbellFD(fd)
        touchLock.lock()
        let old = touchFD
        touchFD = fd
        primaryTouchDown = false
        touchLock.unlock()
        if old >= 0 {
            Darwin.close(old)
        }
    }

    private func closeTouchFD() {
        setTouchFD(-1)
    }

    private func closeLeashPipe() {
        try? leashWriteHandle?.close()
        leashWriteHandle = nil
    }

    private func finishProcessExitWaiters() {
        let waiters = processExitWaiters
        processExitWaiters.removeAll()
        for waiter in waiters {
            waiter()
        }
    }

    private func teardown(deactivateHost: Bool = true) {
        timer?.invalidate()
        timer = nil
        if ramInspector.isAttached {
            ramInspector.drainRuntimeLog(to: runtimeLogURL, maxLogBytes: Self.maxLogFileBytes)
        }
        ramInspector.detach()
        lastObservedRollbackSeq = 0
        vhspReady = false
        netRelay?.stop()
        netRelay = nil
        frame = nil
        compositorTelemetry = nil
        powerState = nil
        pollFPS = 0
        pollFrameTimestampsNs.removeAll()
        shmTelemetry = nil
        closeTouchFD()
        closeLeashPipe()
        process = nil
        ramPath = nil
        awaitingProvisioning = false
        if activeQMPNeedsCleanup, let qmp = activeQMPURL {
            try? FileManager.default.removeItem(at: qmp)
            let parent = qmp.deletingLastPathComponent()
            if (try? FileManager.default.contentsOfDirectory(atPath: parent.path))?.isEmpty == true {
                try? FileManager.default.removeItem(at: parent)
            }
        }
        activeQMPURL = nil
        activeQMPNeedsCleanup = false
        activeUsesSupervisor = false
        if let sid = activeSessionUUID {
            processGuard.removePIDRecord(matchingSessionUUID: sid)
        }
        activeSessionUUID = nil
        activePIDRecord = nil
        if let folder {
            try? FileManager.default.removeItem(at: folder)
        }
        folder = nil
        lastSeq = .max
        if deactivateHost {
            activeResolved = nil
            activeHVFFingerprint = nil
            fallbackAttemptedForSession = false
            AppDelegate.shared.setEmulatorActive(false)
        }
    }

    private static func ensureLogFile(_ url: URL) {
        let fm = FileManager.default
        if !fm.fileExists(atPath: url.path) {
            fm.createFile(atPath: url.path, contents: nil, attributes: [.posixPermissions: 0o600])
        }
    }

    private static func rotateLogIfNeeded(_ url: URL, maxBytes: Int) {
        let fm = FileManager.default
        guard let attrs = try? fm.attributesOfItem(atPath: url.path),
              let size = (attrs[.size] as? NSNumber)?.intValue,
              size > maxBytes else {
            return
        }
        let rotated = url.appendingPathExtension("1")
        try? fm.removeItem(at: rotated)
        if (try? fm.moveItem(at: url, to: rotated)) == nil {
            try? fm.removeItem(at: url)
        }
    }

    private static func currentFileSize(_ url: URL) -> UInt64 {
        let attrs = try? FileManager.default.attributesOfItem(atPath: url.path)
        return (attrs?[.size] as? NSNumber)?.uint64Value ?? 0
    }

    private static func openLogHandleForAppend(_ url: URL) throws -> FileHandle {
        let fd = Darwin.open(url.path, O_WRONLY | O_CREAT | O_APPEND | O_CLOEXEC, 0o600)
        guard fd >= 0 else {
            throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
        }
        AgentIsolation.setCloseOnExec(fd)
        return FileHandle(fileDescriptor: fd, closeOnDealloc: true)
    }

    private static func readTrailingLines(from url: URL, count: Int) -> [String] {
        guard let fh = try? FileHandle(forReadingFrom: url) else { return [] }
        defer { try? fh.close() }
        let fileSize = (try? fh.seekToEnd()) ?? 0
        guard fileSize > 0 else { return [] }
        let maxRead: UInt64 = 512 * 1024
        let start = fileSize > maxRead ? (fileSize - maxRead) : 0
        try? fh.seek(toOffset: start)
        let data = (try? fh.readToEnd()) ?? Data()
        var text = String(decoding: data, as: UTF8.self)
        if start > 0, let firstNL = text.firstIndex(of: "\n") {
            text = String(text[text.index(after: firstNL)...])
        }
        var lines = text.components(separatedBy: "\n")
        if lines.last == "" { lines.removeLast() }
        if lines.count <= count { return lines }
        return Array(lines.suffix(count))
    }

    private static func readInitfsHomeApps(initfsURL: URL?) -> [(name: String, title: String)] {
        guard let initfsURL, let entries = try? EmulatorCPIO.readEntries(from: initfsURL) else {
            return []
        }
        guard let home = entries.first(where: { $0.path == "apps/.home" }),
              let text = String(data: home.data, encoding: .utf8) else {
            return []
        }
        var out: [(name: String, title: String)] = []
        for line in text.split(separator: "\n", omittingEmptySubsequences: true) {
            let parts = line.split(separator: "\t", maxSplits: 1, omittingEmptySubsequences: false)
            guard parts.count == 2 else { continue }
            out.append((String(parts[0]), String(parts[1])))
        }
        return out
    }

    private static func isBuiltInInitfsApp(name: String, initfsURL: URL) -> Bool {
        guard let entries = try? EmulatorCPIO.summarize(at: initfsURL) else { return false }
        return entries.contains { $0.path == "apps/\(name)" || $0.path.hasPrefix("apps/\(name)/") }
    }

    func listInitfsAppNames() -> [String] {
        guard let initfsURL = resolveSource()?.initfs,
              let entries = try? EmulatorCPIO.summarize(at: initfsURL) else {
            return []
        }
        var names: [String] = []
        for entry in entries where !entry.isDirectory && entry.isExecutable && entry.path.hasPrefix("apps/") {
            let tail = String(entry.path.dropFirst("apps/".count))
            guard !tail.isEmpty, !tail.contains("/"), !tail.hasPrefix(".") else { continue }
            names.append(tail)
        }
        return names.sorted()
    }

    @MainActor
    func clearHotSwapNotice() {
        hotswapRollbackNotice = nil
    }

    @MainActor
    func hotSwapApp(
        name: String,
        binaryData: Data,
        title: String? = nil,
        launch: Bool = true,
        persist: Bool = true
    ) async throws -> EmulatorHotSwapResult {
        let cleanName = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cleanName.isEmpty,
              !cleanName.contains("/"),
              !cleanName.contains(".."),
              !cleanName.contains("\t"),
              !cleanName.contains("\n"),
              !cleanName.hasPrefix(".") else {
            throw EmulatorControlError.invalidRequest("Invalid hot-swap app name '\(name)'.")
        }
        guard on, ramInspector.isAttached else {
            throw EmulatorControlError.conflict("Emulator must be running with RAM attached for live hot-swap.")
        }

        let gen = allocateHotSwapGeneration(for: cleanName)
        let inspector = ramInspector
        let result: EmulatorHotSwapResult
        do {
            result = try await Task.detached(priority: .userInitiated) {
                try inspector.hotSwap(name: cleanName, elfData: binaryData, launch: launch)
            }.value
        } catch let err as EmulatorHotSwapError {
            switch err {
            case .notAttached, .guestNotReady:
                throw EmulatorControlError.conflict(err.localizedDescription)
            case .invalidAppName, .payloadTooLarge, .invalidBinary:
                throw EmulatorControlError.invalidRequest(err.localizedDescription)
            case .timedOut:
                throw EmulatorControlError.internalError(err.localizedDescription)
            }
        }

        if result.rollbackSeq > lastObservedRollbackSeq {
            lastObservedRollbackSeq = result.rollbackSeq
        }
        vhspReady = ramInspector.isVHSPAvailable()
        lastHotSwap = result

        if result.rolledBack {
            markHotSwapGenerationRolledBack(appName: cleanName, generation: gen)
            let msg = result.detail.isEmpty
                ? "Live hot-swap for '\(cleanName)' crashed and rolled back to last good version."
                : result.detail
            hotswapRollbackNotice = msg
            return result
        }

        guard result.ok else {
            return result
        }

        hotswapRollbackNotice = nil
        lastActionError = nil
        if persist {
            enqueueInitfsPersistence(
                generation: gen,
                appName: cleanName,
                elfData: binaryData,
                title: title,
                resultTimestamp: result.timestamp
            )
        }
        return result
    }

    @MainActor
    func rollbackHotSwap(name: String? = nil, toStock: Bool = true) async throws -> EmulatorHotSwapResult {
        let rawName = name?.trimmingCharacters(in: .whitespacesAndNewlines)
        let targetName: String
        if let rawName, !rawName.isEmpty {
            targetName = rawName
        } else if let prev = lastHotSwap?.appName, !prev.isEmpty {
            targetName = prev
        } else {
            throw EmulatorControlError.invalidRequest("Specify an app name to roll back.")
        }
        guard !targetName.contains("/"),
              !targetName.contains(".."),
              !targetName.contains("\t"),
              !targetName.contains("\n"),
              !targetName.hasPrefix(".") else {
            throw EmulatorControlError.invalidRequest("Invalid hot-swap app name '\(targetName)'.")
        }

        let liveVHSP = on && ramInspector.isAttached && ramInspector.isVHSPAvailable()
        if !liveVHSP {
            guard osStatus.layer == .override else {
                throw EmulatorControlError.conflict("Emulator is not running with VHSP ready and no OS override exists.")
            }
            markLatestHotSwapRolledBack(appName: targetName)
            await drainInitfsSyncQueue(cancelPending: false)
            let bundledSource = bundled
            let status = try await Task.detached(priority: .userInitiated) { [osStore] in
                try osStore.revertHotSwappedApp(name: targetName, toStock: toStock, bundled: bundledSource)
            }.value
            osStatus = status
            let offlineResult = EmulatorHotSwapResult(
                appName: targetName,
                ok: true,
                rolledBack: true,
                status: 1,
                statusLabel: "rolled_back",
                newPID: 0,
                rollbackSeq: lastObservedRollbackSeq,
                hostMs: 0,
                guestSwapMs: 0,
                guestFirstFrameMs: 0,
                frameAdvanced: false,
                persisted: true,
                detail: "Reverted '\(targetName)' in initfs override while emulator was stopped.",
                timestamp: Date()
            )
            lastHotSwap = offlineResult
            hotswapRollbackNotice = offlineResult.detail
            return offlineResult
        }

        markLatestHotSwapRolledBack(appName: targetName)
        let inspector = ramInspector
        var result: EmulatorHotSwapResult
        do {
            result = try await Task.detached(priority: .userInitiated) {
                try inspector.rollbackHotSwap(appName: targetName, toStock: toStock)
            }.value
        } catch let err as EmulatorHotSwapError {
            switch err {
            case .notAttached, .guestNotReady:
                throw EmulatorControlError.conflict(err.localizedDescription)
            case .invalidAppName, .payloadTooLarge, .invalidBinary:
                throw EmulatorControlError.invalidRequest(err.localizedDescription)
            case .timedOut:
                throw EmulatorControlError.internalError(err.localizedDescription)
            }
        }

        if result.rollbackSeq > lastObservedRollbackSeq {
            lastObservedRollbackSeq = result.rollbackSeq
        }
        vhspReady = ramInspector.isVHSPAvailable()

        let bundledSource = bundled
        enqueueInitfsRevert(appName: targetName, toStock: toStock, bundled: bundledSource)
        await drainInitfsSyncQueue(cancelPending: false)
        result.persisted = true
        lastHotSwap = result
        hotswapRollbackNotice = result.detail.isEmpty
            ? "Reverted '\(targetName)' to \(toStock ? "stock" : "last-known-good")."
            : result.detail
        return result
    }

    private func allocateHotSwapGeneration(for appName: String) -> UInt64 {
        hotswapStateLock.lock()
        defer { hotswapStateLock.unlock() }
        hotswapGeneration &+= 1
        let gen = hotswapGeneration
        latestHotSwapGenerationByApp[appName] = gen
        return gen
    }

    private func markHotSwapGenerationRolledBack(appName: String, generation: UInt64) {
        hotswapStateLock.lock()
        rolledBackHotSwapGenerations.insert(generation)
        if let pending = pendingHotSwapPatches[appName], pending.generation <= generation {
            pendingHotSwapPatches.removeValue(forKey: appName)
        }
        hotswapStateLock.unlock()
    }

    private func markLatestHotSwapRolledBack(appName: String) {
        hotswapStateLock.lock()
        if let gen = latestHotSwapGenerationByApp[appName] {
            rolledBackHotSwapGenerations.insert(gen)
        }
        pendingHotSwapPatches.removeValue(forKey: appName)
        hotswapStateLock.unlock()
    }

    private func enqueueInitfsPersistence(
        generation: UInt64,
        appName: String,
        elfData: Data,
        title: String?,
        resultTimestamp: Date
    ) {
        let fallback = resolveSource()?.initfs
        let bundledSource = bundled
        hotswapStateLock.lock()
        pendingHotSwapPatches[appName] = PendingHotSwapPatch(
            generation: generation,
            appName: appName,
            elfData: elfData,
            title: title,
            bundled: bundledSource,
            fallbackInitfs: fallback
        )
        hotswapStateLock.unlock()

        initfsSyncQueue.addOperation { [weak self] in
            guard let self else { return }
            self.hotswapStateLock.lock()
            guard let patch = self.pendingHotSwapPatches[appName], patch.generation == generation else {
                self.hotswapStateLock.unlock()
                return
            }
            if self.rolledBackHotSwapGenerations.contains(generation) {
                self.pendingHotSwapPatches.removeValue(forKey: appName)
                self.hotswapStateLock.unlock()
                return
            }
            self.pendingHotSwapPatches.removeValue(forKey: appName)
            self.hotswapStateLock.unlock()

            do {
                let status = try self.osStore.persistHotSwappedApp(
                    name: patch.appName,
                    elfData: patch.elfData,
                    title: patch.title,
                    bundled: patch.bundled,
                    fallbackBaseInitfs: patch.fallbackInitfs
                )
                DispatchQueue.main.async { [weak self] in
                    guard let self else { return }
                    self.osStatus = status
                    if var cur = self.lastHotSwap,
                       cur.appName == patch.appName,
                       cur.timestamp == resultTimestamp,
                       !cur.rolledBack {
                        cur.persisted = true
                        self.lastHotSwap = cur
                    }
                }
            } catch {
                DispatchQueue.main.async { [weak self] in
                    self?.lastActionError = error.localizedDescription
                }
            }
        }
    }

    private func enqueueInitfsRevert(appName: String, toStock: Bool, bundled: BundledEmulatorSource?) {
        let store = self.osStore
        initfsSyncQueue.addOperation { [weak self] in
            do {
                let status = try store.revertHotSwappedApp(
                    name: appName,
                    toStock: toStock,
                    bundled: bundled
                )
                DispatchQueue.main.async { [weak self] in
                    self?.osStatus = status
                }
            } catch {
                DispatchQueue.main.async { [weak self] in
                    self?.lastActionError = error.localizedDescription
                }
            }
        }
    }

    private func pollVHSPStateAndHandleRollback() {
        guard ramInspector.isAttached else {
            vhspReady = false
            return
        }
        guard let st = ramInspector.readHotSwapState() else {
            vhspReady = false
            return
        }
        vhspReady = st.magicValid && st.ready
        guard st.magicValid, st.rollbackSeq > lastObservedRollbackSeq else {
            return
        }
        lastObservedRollbackSeq = st.rollbackSeq
        let rawRolled = st.rollbackApp.isEmpty ? st.appName : st.rollbackApp
        let rolledApp = rawRolled.trimmingCharacters(in: .whitespacesAndNewlines)
        let detail = st.detail.isEmpty
            ? "Hot-swap for '\(rolledApp.isEmpty ? "app" : rolledApp)' crashed during probation and rolled back on guest."
            : st.detail
        hotswapRollbackNotice = detail
        if var cur = lastHotSwap, rolledApp.isEmpty || cur.appName == rolledApp {
            cur = EmulatorHotSwapResult(
                appName: cur.appName,
                ok: false,
                rolledBack: true,
                status: st.status,
                statusLabel: cur.statusLabel,
                newPID: st.newPID,
                rollbackSeq: st.rollbackSeq,
                hostMs: cur.hostMs,
                guestSwapMs: cur.guestSwapMs,
                guestFirstFrameMs: cur.guestFirstFrameMs,
                frameAdvanced: cur.frameAdvanced,
                persisted: false,
                detail: detail,
                timestamp: cur.timestamp
            )
            lastHotSwap = cur
        }
        guard !rolledApp.isEmpty else { return }
        markLatestHotSwapRolledBack(appName: rolledApp)
        enqueueInitfsRevert(appName: rolledApp, toStock: false, bundled: bundled)
    }

    private func resetPendingHotSwapPatches() {
        hotswapStateLock.lock()
        hotswapGeneration &+= 1
        pendingHotSwapPatches.removeAll()
        hotswapStateLock.unlock()
    }

    @MainActor
    private func drainInitfsSyncQueue(cancelPending: Bool) async {
        if cancelPending {
            resetPendingHotSwapPatches()
        }
        let queue = initfsSyncQueue
        await withCheckedContinuation { (cont: CheckedContinuation<Void, Never>) in
            DispatchQueue.global(qos: .userInitiated).async {
                queue.waitUntilAllOperationsAreFinished()
                cont.resume()
            }
        }
    }
}

/// The panel on the right: the phone, live, with Studio status badges, quick controls, and inspector sheet.
struct PhonePanel: View {
    @ObservedObject var emulator: Emulator
    /// what is being built now, if anything
    let building: BuilderSummary?
    let close: () -> Void
    @State private var showingControls = false
    @State private var quickText = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 8) {
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 6) {
                        Text("Violet").font(Violet.text(14).weight(.medium)).foregroundStyle(Violet.ink)
                        EmulatorLayerBadge(status: emulator.osStatus)
                        if emulator.on || emulator.state == .running {
                            EmulatorAccelBadge(
                                accel: emulator.activeAccelerator,
                                degraded: emulator.accelFallbackReason != nil,
                                reason: emulator.accelFallbackReason
                            )
                        }
                    }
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

            if let fallback = emulator.osStatus.bootState.lastFallbackReason, !emulator.watchdogBannerDismissed {
                EmulatorFallbackBanner(reason: fallback) {
                    emulator.watchdogBannerDismissed = true
                }
                .padding(.bottom, 6)
            }
            if let rollbackNotice = emulator.hotswapRollbackNotice {
                EmulatorFallbackBanner(reason: rollbackNotice) {
                    emulator.clearHotSwapNotice()
                }
                .padding(.bottom, 6)
            }

            Spacer(minLength: 8)
            screen.frame(maxWidth: .infinity)
            Spacer(minLength: 8)

            if emulator.state == .running {
                HStack(spacing: 6) {
                    TextField("Type into phone…", text: $quickText)
                        .textFieldStyle(.plain)
                        .font(Violet.text(12))
                        .padding(.horizontal, 9)
                        .frame(height: 26)
                        .background(Violet.pill.fill(Violet.fill))
                        .onSubmit {
                            let payload = quickText
                            quickText = ""
                            if !payload.isEmpty {
                                emulator.sendTextAsync(payload + "\n")
                            } else {
                                emulator.sendKeyAsync(EmulatorShmRing.keyHidBase | 0x28)
                            }
                        }
                    Button {
                        let payload = quickText
                        quickText = ""
                        if !payload.isEmpty {
                            emulator.sendTextAsync(payload)
                        }
                    } label: {
                        Image(systemName: "arrow.up.circle.fill")
                            .font(.system(size: 16))
                            .foregroundStyle(quickText.isEmpty ? Violet.inkFaint : Violet.ink)
                    }
                    .buttonStyle(.plain)
                    .disabled(quickText.isEmpty)
                    .help("Inject text directly via VSHM")
                }
                .padding(.bottom, 8)
            }

            EmulatorQuickControlsRow(emulator: emulator, openControls: { showingControls = true })
                .padding(.bottom, 10)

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
        .sheet(isPresented: $showingControls) {
            EmulatorControlsView(emulator: emulator, close: { showingControls = false })
        }
    }

    private var line: String {
        switch emulator.state {
        case .off: return "The emulator is off"
        case .missing: return "No emulator built yet"
        case .starting: return "VioletOS is starting…"
        case .running:
            if let t = emulator.shmTelemetry {
                var parts = ["VioletOS · VSHM"]
                if t.locked { parts.append("locked") }
                else if t.asleep { parts.append("asleep") }
                else if !t.fgApp.isEmpty { parts.append(t.fgApp) }
                return parts.joined(separator: " · ")
            }
            return emulator.ramInspector.shmRing.isDisplayReady ? "VioletOS · VSHM" : "VioletOS emulator · live"
        case .failed: return "The emulator stopped"
        }
    }

    private var screen: some View { EmulatorScreen(emulator: emulator).frame(maxHeight: 610) }
}

/// The phone's screen, live: the emulator's frame in a phone's body, taps passed through; before it runs, what to do
/// (or, with `still`, Violet's Home as the emulator showed it, for a page that shows the phone before it is paired).
struct EmulatorScreen: View {
    @ObservedObject var emulator: Emulator
    var still = false
    @FocusState private var screenFocused: Bool
    @State private var optionMultiTouchActive = false
    @State private var pinchActive = false

    /// Violet's Home, as the app read it from the emulator (PhoneHome.png)
    static let home: NSImage? = Bundle.main.image(forResource: "PhoneHome")

    var body: some View {
        GeometryReader { g in
            let h = min(g.size.height, g.size.width / 0.45 + 12)
            let w = (h - 12) * 0.45 + 12
            ZStack {
                RoundedRectangle(cornerRadius: w * 0.13, style: .continuous).fill(Color(white: 0.06))
                    .overlay(
                        RoundedRectangle(cornerRadius: w * 0.13, style: .continuous)
                            .strokeBorder(screenFocused ? Violet.live : Violet.line, lineWidth: screenFocused ? 1.5 : 1)
                    )
                ZStack {
                    Color(white: 0.09)
                    if let frame = emulator.frame {
                        Image(decorative: frame, scale: 1).resizable().interpolation(.high)
                            .gesture(DragGesture(minimumDistance: 0, coordinateSpace: .local)
                                .onChanged { v in
                                    screenFocused = true
                                    let nx = max(0.0, min(1.0, Double(v.location.x / (w - 12))))
                                    let ny = max(0.0, min(1.0, Double(v.location.y / (h - 12))))
                                    let px = Int((nx * Double(Emulator.width)).rounded())
                                    let py = Int((ny * Double(Emulator.height)).rounded())
                                    if NSEvent.modifierFlags.contains(.option), emulator.ramInspector.shmRing.isDisplayReady {
                                        let st: UInt8 = optionMultiTouchActive ? 2 : 1
                                        optionMultiTouchActive = true
                                        _ = emulator.sendMultiTouch(contacts: [
                                            ShmTouchContact(x: px, y: py, slotId: 0, state: st),
                                            ShmTouchContact(x: 719 - px, y: 1599 - py, slotId: 1, state: st),
                                        ])
                                    } else {
                                        optionMultiTouchActive = false
                                        emulator.touch(x: nx, y: ny, down: true)
                                    }
                                }
                                .onEnded { v in
                                    let nx = max(0.0, min(1.0, Double(v.location.x / (w - 12))))
                                    let ny = max(0.0, min(1.0, Double(v.location.y / (h - 12))))
                                    let px = Int((nx * Double(Emulator.width)).rounded())
                                    let py = Int((ny * Double(Emulator.height)).rounded())
                                    if optionMultiTouchActive {
                                        optionMultiTouchActive = false
                                        _ = emulator.sendMultiTouch(contacts: [
                                            ShmTouchContact(x: px, y: py, slotId: 0, state: 3),
                                            ShmTouchContact(x: 719 - px, y: 1599 - py, slotId: 1, state: 3),
                                        ], resetAll: true)
                                    } else {
                                        emulator.touch(x: 0, y: 0, down: false)
                                    }
                                })
                            .simultaneousGesture(MagnifyGesture()
                                .onChanged { v in
                                    guard emulator.ramInspector.shmRing.isDisplayReady else { return }
                                    let st: UInt8 = pinchActive ? 2 : 1
                                    pinchActive = true
                                    let dy = max(60, min(680, Int(220.0 * v.magnification)))
                                    _ = emulator.sendMultiTouch(contacts: [
                                        ShmTouchContact(x: 360, y: 800 - dy, slotId: 0, state: st),
                                        ShmTouchContact(x: 360, y: 800 + dy, slotId: 1, state: st),
                                    ])
                                }
                                .onEnded { _ in
                                    pinchActive = false
                                    _ = emulator.sendMultiTouch(contacts: [], resetAll: true)
                                })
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
            .focusable(true)
            .focusEffectDisabled()
            .focused($screenFocused)
            .onKeyPress { press in
                guard emulator.state == .running, emulator.ramInspector.shmRing.isGuestReady else { return .ignored }
                switch press.key {
                case .return:
                    emulator.sendKeyAsync(EmulatorShmRing.keyHidBase | 0x28)
                    return .handled
                case .delete:
                    emulator.sendKeyAsync(EmulatorShmRing.keyHidBase | 0x2a)
                    return .handled
                case .tab:
                    emulator.sendKeyAsync(EmulatorShmRing.keyHidBase | 0x2b)
                    return .handled
                case .escape:
                    emulator.sendKeyAsync(EmulatorShmRing.keyHidBase | 0x29)
                    return .handled
                case .rightArrow:
                    emulator.sendKeyAsync(EmulatorShmRing.keyHidBase | 0x4f)
                    return .handled
                case .leftArrow:
                    emulator.sendKeyAsync(EmulatorShmRing.keyHidBase | 0x50)
                    return .handled
                case .downArrow:
                    emulator.sendKeyAsync(EmulatorShmRing.keyHidBase | 0x51)
                    return .handled
                case .upArrow:
                    emulator.sendKeyAsync(EmulatorShmRing.keyHidBase | 0x52)
                    return .handled
                default:
                    if !press.characters.isEmpty,
                       !press.modifiers.contains(.command),
                       !press.modifiers.contains(.control) {
                        emulator.sendTextAsync(press.characters)
                        return .handled
                    }
                    return .ignored
                }
            }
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
