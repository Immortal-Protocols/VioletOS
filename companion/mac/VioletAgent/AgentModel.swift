// Violet Agent's state: the paired phone and its encrypted link, the agent
// (Rose, RoseAgent.swift: her voice, conversation, tasks, identity and life),
// the builder that makes the apps she is asked for, and their installs.
// Everything runs on the main queue.
import CryptoKit
import Security
import Foundation
import SwiftUI
import CoreImage
import AppKit

struct Line: Identifiable {
    let id = UUID()
    let user: Bool
    let text: String
}

final class AgentModel: ObservableObject {
    enum CodexSignIn { case checking, required, inTerminal, signedIn }

    struct ModelDownloadProgress: Decodable, Equatable {
        let title: String
        let step: Int
        let stages: Int
        var bytes: Int? = nil
        var totalBytes: Int? = nil
    }

    @Published private(set) var codexInstalled = Codex.binary() != nil
    @Published private(set) var voiceModelsDownloaded = false
    @Published private(set) var downloadingVoiceModels = false
    @Published private(set) var modelSetupMessage: String?
    @Published private(set) var modelDownloadProgress: ModelDownloadProgress?
    @Published private(set) var modelStartupDetail: String?
    private var modelProgressPath: URL?
    var canCompose: Bool { roseReady && (backendKind == .bro || voiceModelsDownloaded) }
    @Published private(set) var workspacePreparing = true
    @Published private(set) var workspaceReady = false
    @Published private(set) var roseReady = false
    var workspaceFailed: Bool { !workspaceReady && !workspacePreparing }
    var workspaceCanRetry: Bool { trial == nil && trialError == nil && workspaceFailed }
    var voiceCanStart: Bool { speechEnabled && backendKind == .rose && voiceModelsDownloaded && !roseReady && !voiceStarting }

    @Published var relayUp = false
    @Published var online = false
    @Published var phone: PairedPhone?
    @Published private var phonesWithFirstApp: Set<String> = []

    var hasMadeFirstApp: Bool {
        phone.map { phonesWithFirstApp.contains($0.key) } ?? false
    }
    @Published var lines: [Line] = []
    private var didRestoreConversation = false
    @Published var heard = ""
    @Published var codexState = "Starting the builder…"
    @Published private(set) var codexSignIn: CodexSignIn = .checking
    @Published var speechState = "Starting Rose…"
    /// Rose's tasks (builds among them), newest last, as her bus reports them.
    @Published var tasks: [Int: [String: Any]] = [:]
    @Published var workspaceState = "Preparing the app workspace…"
    @Published var activity = "idle"
    @Published var scanning = false
    /// The one-time code this Mac shows for the phone's camera, while pairing.
    @Published var showingCode: String?
    /// Where the direct path to the phone goes, when it is open.
    @Published var directPath: String?
    @Published var localReady = false
    @Published private(set) var pairingKeysAvailable: Bool
    @Published var pairingError: String?
    /// The relay this Mac names in its own code: --relay, VIOLET_AGENT_RELAY or the Chariot relay.
    nonisolated static let productionRelay = "https://relay.chariots.sh"
    let relayURL: String = {
        let args = CommandLine.arguments
        if let i = args.firstIndex(of: "--relay"), i + 1 < args.count { return args[i + 1] }
        return ProcessInfo.processInfo.environment["VIOLET_AGENT_RELAY"] ?? AgentModel.productionRelay
    }()
    @Published var lastTiming: String?
    @Published var agentName = "Violet"
    @Published var backendKind: AgentBackendKind = .rose

    @Published var locomoStatus = "Downloads Locomo Music and prepares its local models."
    @Published private(set) var locomoApp: URL?
    @Published private(set) var locomoInstalling = false
    private var locomoJob: (id: UUID, phone: String, status: String, song: LocomoPlugin.Song?)?
    @Published private(set) var locomoRunning = false
    private var locomoRegistration: URL { support.appendingPathComponent("locomo-plugin") }

    @Published var phoneApps: [PhoneApp] = []
    @Published var phoneAppsFreeBytes: Int64?
    @Published var phoneAppsPythonInstalled: Bool?
    @Published var phoneAppsSyncing = false
    @Published var activeMirrorFrame: NSImage?
    @Published var activeMirrorPackage: String?
    @Published var activeMirrorStatus = ""
    @Published var activeMirrorError: String?
    lazy var macRunner = MacAppRunner(support: support, repo: repo, workspace: workspace)

    private var saved: Saved
    private let identity: Curve25519.Signing.PrivateKey
    private var link: PhoneLink!
    private var local: LocalCompanion?
    private var localInvite: UUID?
    private var shieldSession: UUID?
    private var started = false
    /// Active voice backend: Rose (local MLX + RoseOS) or Bro (pixel-voice).
    private var agent: any VoiceBackend = RoseAgent()
    @Published var roseInstructions: RoseInstructionSnapshot?
    @Published var roseInstructionError: String?
    private func profileInstructions(_ operation: [String: Any]) {
        do {
            roseInstructions = try RoseInstructionSnapshot.profile(repo: repo, profile: roseProfile,
                                                                  name: agentName, operation: operation)
            roseInstructionError = nil
            if roseReady { (agent as? RoseAgent)?.instructionSettings() }
        } catch { roseInstructionError = error.localizedDescription }
    }
    func refreshRoseInstructions() { profileInstructions([:]) }
    func saveRoseInstructions(_ fields: RoseInstructionFields?) {
        if let fields {
            profileInstructions(["save": ["style": fields.style, "followUp": fields.followUp, "workflow": fields.workflow]])
        } else {
            profileInstructions(["save": NSNull()])
        }
    }

    let modelSetupEnabled = !CommandLine.arguments.contains("--no-speech")
    var speechEnabled: Bool { modelSetupEnabled && !CommandLine.arguments.contains("--no-inference") }
    var voiceStartupError: String? {
        let text = speechState
        return text.localizedCaseInsensitiveContains("failed") ||
            text.localizedCaseInsensitiveContains("could not") ||
            text.localizedCaseInsensitiveContains("stopped") ? text : nil
    }
    private let launchedWithCodex: Bool
    var useCodexNextLaunch: Bool {
        get { saved.useCodexStack == true }
        set {
            objectWillChange.send()
            saved.useCodexStack = newValue
            Store.save(saved)
        }
    }
    var localInkling: Bool {
        let env = ProcessInfo.processInfo.environment
        return !launchedWithCodex && trial == nil && trialError == nil && env["VIOLET_USE_QWEN"] != "1"
            && env["VIOLET_ROSE_LOCAL_BRAIN"] == nil
    }
    /// The local Inkling servers: the conversation's and the builder's. With one lane
    /// (less than 64 GB of memory, or VIOLET_INKLING_LANES=1) both are the same server.
    private var voiceLane: NanoServer?
    private var buildLane: NanoServer?
    private var localBuilder: LocalInklingBuilder?
    /// Builds Rose started while the local builder was busy, oldest first.
    private var queuedBuilds: [(task: Int, request: String)] = []
    /// Finished local build tasks and the builder job that holds each one's app, for later changes.
    private var localBuildJobs: [Int: Int] = [:]
    /// The voice lane has loaded its weights (or 30 s passed), so Rose may start on it.
    private var voiceLaneWarm = false
    private var lastLocalRestart: Date?
    /// What the startup self-test measured on each lane, for status.json.
    private var inklingStatus: [String: Any] = [:]
    /// A lane that failed its startup self-test (slow, or no reply): shown, never blocking.
    @Published private(set) var inklingWarning: String?
    private let codexHome: URL
    private var login: CodexLogin?
    private var activeLogin: CodexLogin?
    private var terminalLogin: (command: CodexLogin.TerminalCommand, deadline: Date, restart: Bool)?
    /// Apps: Codex writes, builds and installs them in the workspace, for a task Rose started.
    private var builder: Codex!
    /// The build Rose asked for: her task id, when it started, whether she stopped it.
    private struct Build {
        let task: Int
        let started = Date()
        var cancelled = false
        var backend: (ok: Bool, text: String)?
        var install: (ok: Bool, text: String)?
        /// The local builder's id for this build, and where it is.
        var local: Int?
        var progress: LocalInklingBuilder.Progress?
        /// The phone has not answered the install yet; the builder's "done" that arrived meanwhile.
        var installing = false
        var finished: Bool?
    }
    private var voiceActivity = "listening"
    private var building: Build? {
        didSet {
            if oldValue?.task != building?.task { publishActivity() }
        }
    }
    private var builderReply = ""
    /// Whether the phone has Python (its hello says); nil until it says.
    private var phonePython: Bool?
    private var phonePythonHTTPS: Bool?
    /// Python was installed but the phone unpacks it only at its next start
    /// (its heap still held the Python it replaced): don't send it again meanwhile.
    private var pythonRestartPeer: String?
    private var pythonAfterRestart: Bool { pythonRestartPeer != nil && pythonRestartPeer == phone?.key }
    private var phoneArch: String?
    /// The phone counts Python only when it runs there ("python_arch" in its hello):
    /// its answer is then enough, without this Mac's record of what it sent.
    private var phoneChecksPython = false
    let support: URL
    let repo: URL
    let workspace: URL
    private let trial: TrialRelease?
    var usesChariotTrial: Bool { trial != nil }
    private let trialError: String?
    private var trialAccount: String?
    private var trialRevoked = false
    // Installs and the request they answer, for timing.
    private var requestAt: Date?
    /// Each reply's full text as Rose streams it (rose_partial), by reply id. Her
    /// rose_turn carries only what the phone reported playing, which a late or
    /// lost play report over the relay cuts short or empties.
    private var replyText: [String: String] = [:]
    /// The phone takes Rose's speech as µ-law (record 0x24, half the bytes of
    /// 0x21's s16le), which matters through a relay: "speech_mulaw" in its hello.
    private var phoneMulaw = false
    private var request = ""
    private var installs: [String: (UUID, ([String: Any]) -> Void)] = [:]
    /// Answers the phone owes: its list of apps, and removals by name.
    private var appLists: [([String: Any]) -> Void] = []
    private var removals: [String: ([String: Any]) -> Void] = [:]
    private var opens: [String: (UUID, ([String: Any]) -> Void)] = [:]
    /// Rose's phone commands (screenshots, touches, opening apps) waiting for the phone's answer.
    private var phoneCalls: [Int: ([String: Any]) -> Void] = [:]
    private var nextPhoneCall = 1
    private var timing: [String: Any] = [:]
    /// --say TEXT (repeatable): typed requests once online, --say-gap seconds apart (default 10).
    private var pendingSays: [String] = []
    /// --say-after-install TEXT: a typed turn once an app (not Python) is installed (tests).
    private var afterInstall: [String] = []
    /// --install NAME[|TITLE]=PATH (repeatable): install locally built programs after connecting.
    private var pendingInstalls: [(name: String, title: String, path: String)] = []
    /// --record-mic: the phone's microphone stream, kept as mic.wav (measurements).
    private var recording: Data?
    private var micBytes = 0
    private var micSince = Date()
    private var lastPhoneVoiceNotice: (text: String, uptime: TimeInterval)?

    init() {
        let stored = Store.initial
        pairingKeysAvailable = stored != nil
        saved = stored ?? Saved(seed: "", phones: [])
        launchedWithCodex = saved.useCodexStack == true
        identity = Store.identity(saved)
        let fm = FileManager.default
        let profile = ProcessInfo.processInfo.environment["VIOLET_AGENT_PROFILE"] ?? ""
        let applicationSupport = fm.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        support = applicationSupport.appendingPathComponent(profile.isEmpty ? "Violet Agent" : "Violet Agent \(profile)")
        codexHome = applicationSupport.appendingPathComponent("Violet Agent/Codex")
        try? fm.createDirectory(at: support, withIntermediateDirectories: true)
        let path = Bundle.main.object(forInfoDictionaryKey: "VioletRepoPath") as? String ?? ""
        // The checkout it was built from, else ~/VioletOS (a worktree may be gone).
        let built = URL(fileURLWithPath: ProcessInfo.processInfo.environment["VIOLET_REPO"] ?? path).standardizedFileURL
        let fallback = URL(fileURLWithPath: NSHomeDirectory() + "/VioletOS")
        repo = fm.fileExists(atPath: built.appendingPathComponent("tools/agent_build.py").path) ? built : fallback
        do {
            trial = try TrialRelease(repo: repo, environment: ProcessInfo.processInfo.environment)
            trialError = nil
        } catch {
            trial = nil
            trialError = error.localizedDescription
        }
        workspace = trial?.workspace ?? repo.appendingPathComponent("build/agent-workspace")
        if trial == nil && trialError == nil { try? fm.createDirectory(at: workspace, withIntermediateDirectories: true) }
        link = PhoneLink(identity: identity) { [weak self] e in self?.on(e) }
        phone = saved.phones.first
        phonesWithFirstApp = saved.phonesWithFirstApp ?? []
        agentName = saved.name ?? "Violet"
        if let raw = saved.backend, let kind = AgentBackendKind(rawValue: raw) {
            backendKind = kind
        }
        if let environment = RoseAgent.environment(repo: repo) {
            let env = ProcessInfo.processInfo.environment
            let selected = localInkling ? (env["VIOLET_INKLING_SNAPSHOT"] ?? "thinkingmachines/Inkling-2-Mini")
                : (env["VIOLET_ROSE_LOCAL_BRAIN"] ?? "mlx-community/Qwen3.5-35B-A3B-4bit")
            let receipt = try? String(contentsOf: environment.appendingPathComponent(".violet-local-model-ready"), encoding: .utf8)
            // Inkling also needs its drafter: an environment set up before it was added downloads it now.
            voiceModelsDownloaded = receipt?.trimmingCharacters(in: .newlines) == selected &&
                fm.fileExists(atPath: environment.appendingPathComponent(".violet-voice-models-ready").path) &&
                (!localInkling || NanoServer.missingModel(environment: environment) == nil)
        }
        loadCachedPhoneApps()
        log("Violet Agent started; Mac key \(identity.publicKey.rawRepresentation.hex.prefix(16)); repo \(repo.path); backend \(backendKind.rawValue)")
    }

    // MARK: start

    func start() {
        guard !started else { return }
        started = true
        let args = CommandLine.arguments
        if let i = args.firstIndex(of: "--unpair"), i >= 0 { saved.phones = []; Store.save(saved); phone = nil }
        for (i, a) in args.enumerated() where a == "--say" && i + 1 < args.count { pendingSays.append(args[i + 1]) }
        for (i, a) in args.enumerated() where a == "--say-after-install" && i + 1 < args.count { afterInstall.append(args[i + 1]) }
        if args.contains("--record-mic") { recording = Data() }
        if let i = args.firstIndex(of: "--name"), i + 1 < args.count { agentName = args[i + 1]; saved.name = agentName; Store.save(saved) }
        if let i = args.firstIndex(of: "--backend"), i + 1 < args.count, let kind = AgentBackendKind(rawValue: args[i + 1]) {
            backendKind = kind
            saved.backend = kind.rawValue
            Store.save(saved)
        }
        for (i, a) in args.enumerated() where a == "--install" && i + 1 < args.count {
            if let eq = args[i + 1].firstIndex(of: "=") {
                let spec = args[i + 1]
                let label = spec[..<eq].split(separator: "|", maxSplits: 1)
                guard let first = label.first else { continue }
                let name = String(first)
                let title = label.count == 2 ? String(label[1]) : name.capitalized
                pendingInstalls.append((name, title, String(spec[spec.index(after: eq)...])))
            }
        }
        if let p = phone, p.relay != LocalCompanion.relay { link.connect(p) }
        let key = ProcessInfo.processInfo.environment["VIOLET_SHIELD_KEY"].map { URL(fileURLWithPath: $0) }
            ?? repo.appendingPathComponent("build/shield/companion-signing.pem")
        Shield.shared.start(emulatorKey: key, dataDirectory: support)
        let companion = LocalCompanion(repo: repo, invitation: { [weak self] in self?.inviteEmulator() }) { [weak self] port in
            guard let self else { return }
            self.localReady = port != nil
            self.link.localRelayPort = port
            if let p = self.phone, p.relay == LocalCompanion.relay {
                if port != nil { self.link.connect(p) } else { self.link.stop(); self.relayUp = false }
            }
        }
        local = companion
        companion.start()
        if let i = args.firstIndex(of: "--pair"), i + 1 < args.count, let inv = Invitation(args[i + 1]) { pair(inv) }
        if args.contains("--show-code") { showCode() }
        if let i = args.firstIndex(of: "--locomo-app"), i + 1 < args.count {
            enableLocomo(URL(fileURLWithPath: args[i + 1]))
        } else if FileManager.default.fileExists(atPath: locomoRegistration.path),
                  let app = [LocomoSetup.installedApp, URL(fileURLWithPath: "/Applications/Locomo Music.app")]
                      .first(where: { FileManager.default.fileExists(atPath: $0.path) }) {
            enableLocomo(app)
        }
        speechState = speechEnabled ? (backendKind == .bro ? "Connecting to Bro (pixel-voice)…" : (localInkling ? "Preparing Inkling 2 Mini…" : "Rose is checking ChatGPT sign-in…")) : "No agent (--no-speech)"
        if speechEnabled && backendKind == .bro {
            startBro()
        }
        prepareWorkspace()
        if backendKind == .rose && !voiceModelsDownloaded { downloadVoiceModels() }
        if trial == nil && trialError == nil { startBuilder() }
        else { startVoiceModels() }
        Timer.scheduledTimer(withTimeInterval: 2, repeats: true) { [weak self] _ in
            self?.checkTerminalLogin()
            self?.refreshModelProgress()
            self?.writeStatus()
        }
    }

    func setupLog(_ name: String) -> URL { support.appendingPathComponent(name) }

    func retryWorkspace() {
        guard workspaceCanRetry else { return }
        prepareWorkspace()
    }

    private func prepareWorkspace() {
        if let trialError {
            workspacePreparing = false
            workspaceState = trialError
            codexState = "Trial builder unavailable"
            return
        }
        workspacePreparing = true
        workspaceState = "Preparing the app workspace…"
        if let trial {
            let repo = self.repo
            DispatchQueue.global().async {
                let result = Result { try trial.prepare(repo: repo) }
                DispatchQueue.main.async {
                    self.workspacePreparing = false
                    switch result {
                    case .success:
                        self.workspaceReady = true
                        self.workspaceState = "App workspace ready for " + trial.repository
                        self.startBuilder()
                    case .failure(let error):
                        self.workspaceState = error.localizedDescription
                    }
                }
            }
            return
        }
        let script = repo.appendingPathComponent("tools/agent_build.py")
        let started = Date()
        Task { @MainActor in
            let ok = await AgentSetupTool.run("/usr/bin/python3", [script.path, "setup", workspace.path],
                                              log: support.appendingPathComponent("workspace-setup.log"))
            workspacePreparing = false
            workspaceReady = ok
            workspaceState = ok ? String(format: "App workspace ready (warmed in %.0f s)", Date().timeIntervalSince(started))
                : "Workspace setup failed. See workspace-setup.log."
            log(workspaceState)
        }
    }

    func recheckCodexInstallation() {
        let found = Codex.binary() != nil
        guard found != codexInstalled else { return }
        codexInstalled = found
        if !found {
            activeLogin = nil
            builder?.stop()
            if speechEnabled && backendKind == .rose && !localInkling { startRose(login: nil) }
        }
        if trialError == nil && (trial == nil || workspaceReady) { startBuilder() }
    }

    func downloadVoiceModels() {
        guard modelSetupEnabled, backendKind == .rose, !downloadingVoiceModels else { return }
        downloadingVoiceModels = true
        modelSetupMessage = nil
        modelDownloadProgress = ModelDownloadProgress(title: "Preparing model setup", step: 1, stages: 4)
        let progress = support.appendingPathComponent("model-progress-" + UUID().uuidString + ".json")
        modelProgressPath = progress
        let script = repo.appendingPathComponent("companion/mac/violet_rose/setup.sh")
        Task { @MainActor in
            let output = support.appendingPathComponent("model-setup.log")
            let env = ProcessInfo.processInfo.environment
            var packages: [String] = []
            if env["ROSE_PYTHON"] == nil && AgentSetupTool.executable("python3.12") == nil {
                packages.append("python@3.12")
            }
            defer {
                downloadingVoiceModels = false
                modelDownloadProgress = nil
                modelProgressPath = nil
                try? FileManager.default.removeItem(at: progress)
                try? FileManager.default.removeItem(at: progress.deletingPathExtension().appendingPathExtension("tmp"))
            }
            if !packages.isEmpty {
                guard let brew = AgentSetupTool.executable("brew") else {
                    modelSetupMessage = "Install " + packages.joined(separator: " and ") + " with Homebrew, then retry."
                    return
                }
                guard await AgentSetupTool.run(brew, ["install"] + packages, log: output) else {
                    modelSetupMessage = "Couldn’t install model prerequisites. See model-setup.log."
                    return
                }
            }
            guard await AgentSetupTool.run("/bin/bash", [script.path], log: output,
                                           append: !packages.isEmpty,
                                           environment: ["VIOLET_MODEL_PROGRESS_PATH": progress.path, "VIOLET_USE_QWEN": localInkling ? "0" : "1"]) else {
                modelSetupMessage = "Model setup failed. See model-setup.log."
                return
            }
            voiceModelsDownloaded = true
            downloadingVoiceModels = false
            startVoiceModels()
        }
    }

    private func refreshModelProgress() {
        guard let modelProgressPath, let data = try? Data(contentsOf: modelProgressPath),
              let update = try? JSONDecoder().decode(ModelDownloadProgress.self, from: data),
              update != modelDownloadProgress else { return }
        modelDownloadProgress = update
    }

    func startVoiceModels() {
        guard voiceCanStart, !downloadingVoiceModels else { return }
        if localInkling { startLocalStack() }
        else { startRose(login: activeLogin) }
    }

    // MARK: the agent (Rose or Bro)

    /// Rose keeps her state with this profile: her name and voice, her life and journal, transcripts.
    var roseProfile: URL { support.appendingPathComponent("rose") }

    func setBackend(_ kind: AgentBackendKind) {
        guard kind != backendKind else { return }
        log("Switching voice backend from \(backendKind.rawValue) to \(kind.rawValue)")
        agent.terminate()
        roseReady = false
        voiceStarting = false
        refreshRoseInstructions()
        backendKind = kind
        saved.backend = kind.rawValue
        Store.save(saved)
        switch kind {
        case .bro:
            if speechEnabled { startBro() }
        case .rose:
            if voiceModelsDownloaded { startVoiceModels() }
            else { downloadVoiceModels() }
        }
    }

    @Published private(set) var voiceStarting = false

    private func wireBackend(_ target: any VoiceBackend, label: String) {
        target.onBus = { [weak self, weak target] m in
            guard let self, let target, self.agent === target else { return }
            self.bus(m)
        }
        target.onControl = { [weak self] m in self?.link.send(["t": "audio", "ctl": m]) }
        target.onPCM = { [weak self] seg, pcm in self?.sendSpeech(seg, pcm) }
        target.onCall = { [weak self] id, name, args in self?.call(id, name, args) }
        target.onBuild = { [weak self] task, request in self?.startBuild(task, request) }
        target.onBuildUpdate = { [weak self] task, instruction in
            guard let self else { return }
            if let i = self.queuedBuilds.firstIndex(where: { $0.task == task }) {
                self.queuedBuilds[i].request += "\n" + instruction
                return
            }
            guard self.building?.task == task else { return }
            self.log("build \(task): more from the owner: \(instruction)")
            if let local = self.building?.local {
                self.localBuilder?.update(local, instruction)
            } else {
                self.builder?.say(instruction)
            }
        }
        target.onBuildCancel = { [weak self] task in
            guard let self else { return }
            if let i = self.queuedBuilds.firstIndex(where: { $0.task == task }) {
                self.queuedBuilds.remove(at: i)
                return self.agent.buildDone(task, status: "cancelled", result: "Stopped the build before it started.")
            }
            guard self.building?.task == task else { return }
            self.building?.cancelled = true
            guard let local = self.building?.local else { return self.builder.interrupt() }
            self.log("build \(task): cancelled by the owner")
            self.localBuilder?.cancel(local)
            // The builder answers a cancel with "done"; if its model call is stuck, don't wait for it.
            DispatchQueue.main.asyncAfter(deadline: .now() + 20) { [weak self] in
                guard let self, self.building?.local == local else { return }
                self.log("build \(task): the builder did not confirm the cancel")
                self.buildEnded(false)
            }
        }
        target.onDashboard = { [weak self] url in self?.log("\(label)'s dashboard: \(url)") }
        target.onFailed = { [weak self, weak target] why in
            guard let self, let target, self.agent === target else { return }
            let wasReady = self.roseReady
            self.roseReady = false
            if wasReady {
                self.sendPhoneVoiceNotice("Voice stopped. Check Violet on your Mac.")
            }
            self.voiceStarting = false
            self.refreshRoseInstructions()
            self.speechState = why
            self.log("\(label): \(why)")
        }
    }

    private func startBro() {
        let bro = BroAgent()
        agent = bro
        wireBackend(bro, label: "Bro")
        speechState = "Connecting to Bro (pixel-voice)…"
        voiceStarting = true
        if bro.start() {
            bro.phone(online: online)
        }
    }

    private func startRose(login: CodexLogin?) {
        guard speechEnabled, backendKind == .rose, voiceModelsDownloaded, !downloadingVoiceModels else { return }
        agent.terminate()
        modelStartupDetail = "Loading models on this Mac…"
        roseReady = false
        let rose = RoseAgent()
        agent = rose
        wireBackend(rose, label: "Rose")
        rose.onLocalProvider = { [weak self, weak rose] provider in
            guard let self, let rose, self.agent === rose, self.activeLogin == nil,
                  self.trial == nil && self.trialError == nil else { return }
            self.launchBuilder(instructions: Self.builderInstructions, provider: provider)
        }
        speechState = login == nil ? "Starting Rose on this Mac…" : "Starting Rose with Codex…"
        voiceStarting = true
        if rose.start(repo: repo, workspace: workspace, profile: roseProfile, name: agentName, voice: saved.voice,
                      log: support.appendingPathComponent("rose.log"), login: login) {
            rose.phone(online: online)
        }
    }

    /// A typed turn from the Mac window, heard by the active agent as if spoken.
    func userTurn(_ t: String) {
        guard canCompose else { return }
        agent.text(t)
    }

    /// Give the agent a new name from the Mac window.
    func rename(_ name: String) {
        let n = String(name.trimmingCharacters(in: .whitespacesAndNewlines).prefix(24))
        guard !n.isEmpty else { return }
        agent.rename(n)
    }

    /// An event on the active backend's bus.
    private func bus(_ m: [String: Any]) {
        switch m["kind"] as? String {
        case "conversation_history":
            guard !didRestoreConversation, let rows = m["lines"] as? [[String: Any]] else { return }
            didRestoreConversation = true
            let history = rows.compactMap { row -> Line? in
                guard let user = row["user"] as? Bool, let text = row["text"] as? String else { return nil }
                return Line(user: user, text: text)
            }
            lines.insert(contentsOf: history, at: 0)
        case "instruction_settings":
            guard let data = try? JSONSerialization.data(withJSONObject: m),
                  let snapshot = try? JSONDecoder().decode(RoseInstructionSnapshot.self, from: data) else { return }
            roseInstructions = snapshot
            roseInstructionError = nil
        case "instruction_error":
            roseInstructionError = m["message"] as? String
        case "ready":
            modelStartupDetail = nil
            voiceStarting = false
            roseReady = true
            lastPhoneVoiceNotice = nil
            if backendKind == .rose { voiceModelsDownloaded = true }
            (agent as? RoseAgent)?.instructionSettings()
            if backendKind == .bro {
                let modelLabel = m["model"] as? String ?? "Bro"
                if let stateLabel = m["stateLabel"] as? String {
                    speechState = stateLabel
                } else {
                    speechState = "Bro is listening (\(modelLabel), ready in \(m["seconds"] ?? "?") s)"
                }
                log("Bro ready (\(modelLabel))")
            } else {
                speechState = "Rose is listening (ready in \(m["seconds"] ?? "?") s)"
                log("Rose ready")
            }
            sayPending()
        case "status":
            if m["state"] as? String == "loading", let detail = m["detail"] as? String {
                modelStartupDetail = detail
            }
            setActivity(m["state"] as? String ?? "listening")
        case "rose_audio_start":
            setActivity("speaking")
        case "partial":
            heard = m["text"] as? String ?? ""
        case "user_turn":
            let t = m["text"] as? String ?? ""
            heard = ""
            lines.append(Line(user: true, text: t))
            link.send(["t": "transcript", "who": "user", "text": t, "final": true])
            log("user: \(t)")
            if requestAt == nil || activity == "listening" {
                requestAt = Date()
                request = t
                timing = ["request": t, "at": ISO8601DateFormatter().string(from: Date())]
            }
        case "rose_partial":
            let t = m["text"] as? String ?? ""
            replyText["\(m["id"] ?? "")"] = t
            link.send(["t": "transcript", "who": "agent", "text": t, "final": false])
        case "rose_turn":
            let heardText = (m["text"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            let full = (replyText.removeValue(forKey: "\(m["id"] ?? "")") ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            let interrupted = m["interrupted"] as? Bool ?? false
            let t = Self.shownReply(heard: heardText, full: full)
            if !t.isEmpty { lines.append(Line(user: false, text: t)) }
            link.send(["t": "transcript", "who": "agent", "text": t, "final": true])
            log("agent: \(t)\(interrupted ? " (interrupted; heard: \"\(heardText)\")" : "")")
        case "task":
            if let t = m["task"] as? [String: Any], let id = t["id"] as? Int {
                let status = t["status"] as? String ?? ""
                if tasks[id]?["status"] as? String != status {
                    log("task \(id) (\(t["kind"] ?? "")): \(status) \((t["result"] as? String ?? "").prefix(160))")
                }
                tasks[id] = t
            }
        case "assistant_name":
            let n = m["name"] as? String ?? agentName
            agentName = n
            saved.name = n
            Store.save(saved)
            link.send(["t": "hello", "name": Host.current().localizedName ?? "Mac", "agent_name": n, "shield": true])
            log("the agent is now called \(n)")
        case "voice":
            saved.voice = m["voice"] as? String
            Store.save(saved)
        case "barge", "speech_start", "turn_end", "warning":
            log("Rose \(m["kind"] ?? ""): \(m["stage"] ?? m["text"] ?? m["message"] ?? "") \(m["reason"] ?? "")")
        case "error":
            log("Rose: \(m["message"] ?? "")")
            if !roseReady {
                voiceStarting = false
                speechState = "Rose could not start: \(m["message"] ?? "")"
            } else {
                sendPhoneVoiceNotice("Voice hit an error. Try again or check your Mac.")
            }
        default:
            break
        }
    }

    // MARK: building the apps Rose is asked for

    private static let builderInstructions = """
    You build apps for the user's VioletOS phone, following AGENTS.md in this workspace. Requests come from the \
    voice agent the user is talking with. To install an app from GitHub (a repository with the violetos topic), fetch it \
    with get_github_app and follow "Apps from GitHub" in AGENTS.md; otherwise write it. Build the app, install it with \
    install_app, then report the result. Follow the owner's language choice and keep an existing app's language and \
    name on edits. For shared data, follow "Full-stack apps" in AGENTS.md. Pass the deployed HTTPS route to the client \
    build with VIOLET_APP_BASE_URL. Report backend deployment and client installation separately, including what \
    succeeded if one failed. Keep sources in the workspace. Rose handles publication when the owner asks to share an app.
    """

    private static let builderTools: [[String: Any]] = [
        ["type": "function", "name": "install_app",
         "description": "Install a program built with ./build on the user's phone. Returns once it is installed and listed on the phone.",
         "inputSchema": ["type": "object", "properties": [
            "name": ["type": "string", "description": "The app's folder name"],
            "title": ["type": "string", "description": "The title shown on the phone"],
            "path": ["type": "string", "description": "The path ./build printed"]],
                         "required": ["name", "title", "path"]]],
        ["type": "function", "name": "deploy_backend",
         "description": "Deploy servers/NAME (server.py, standard-library Python) to its own Chariot agent and return its public HTTPS URL once /health answers. Redeploying keeps the server's DATA_DIR. Takes up to a few minutes.",
         "inputSchema": ["type": "object", "properties": [
            "name": ["type": "string", "description": "The folder in servers/ (lowercase letters, digits, hyphens)"]],
                         "required": ["name"]]],
        ["type": "function", "name": "get_github_app",
         "description": "Download a public GitHub repository tagged with the violetos topic into this workspace's github/ folder. Returns the folder and its files.",
         "inputSchema": ["type": "object", "properties": [
            "repo": ["type": "string", "description": "OWNER/REPO"]],
                         "required": ["repo"]]],
    ]

    func signInToCodex() {
        if let terminalLogin {
            do {
                try terminalLogin.command.cancel()
                self.terminalLogin?.restart = true
                codexState = "Restarting ChatGPT sign-in…"
            } catch {
                codexState = "Could not restart sign-in: \(error.localizedDescription)"
            }
            return
        }
        guard codexSignIn == .required, let login else { return }
        do {
            let command = try login.terminalCommand()
            terminalLogin = (command, Date().addingTimeInterval(15 * 60), false)
            codexSignIn = .inTerminal
            codexState = "Complete ChatGPT sign-in in Terminal."
            let terminal = URL(fileURLWithPath: "/System/Applications/Utilities/Terminal.app")
            NSWorkspace.shared.open([command.script], withApplicationAt: terminal, configuration: .init()) { [weak self] _, error in
                guard let error else { return }
                DispatchQueue.main.async {
                    guard self?.terminalLogin?.command.directory == command.directory else { return }
                    self?.finishTerminalLogin(error: "Could not open Terminal: \(error.localizedDescription)")
                }
            }
        } catch {
            codexState = "Could not start sign-in: \(error.localizedDescription)"
        }
    }

    private func checkTerminalLogin() {
        guard let terminalLogin else { return }
        if let status = terminalLogin.command.exitStatus {
            finishTerminalLogin(error: status == 0 ? nil : "Sign-in did not finish. Try again.")
            if status != 0 && terminalLogin.restart { signInToCodex() }
        } else if Date() >= terminalLogin.deadline {
            try? terminalLogin.command.cancel()
            self.terminalLogin?.deadline = .distantFuture
            codexState = "Closing the expired Terminal sign-in…"
        }
    }

    private func finishTerminalLogin(error: String?) {
        terminalLogin?.command.cleanUp()
        terminalLogin = nil
        if let error {
            codexSignIn = .required
            codexState = error
        } else {
            startBuilder()
        }
    }

    func stopBuilder() {
        builder?.stop()
        localBuilder?.stop()
        trial?.stopBroker()
    }

    func chariotAccountChanged(to identity: String?) {
        guard trial != nil, let trialAccount, identity != trialAccount else { return }
        trialRevoked = true
        stopBuilder()
        codexState = "The Chariot account changed. Select its test target and reopen the companion."
    }

    private func startBuilder() {
        if localInkling {
            startLocalStack()
            return
        }
        guard let trial else { return launchBuilder(instructions: Self.builderInstructions) }
        Task { @MainActor in
            let account = await CompanionAccounts.command("trial-target", arguments: [trial.agent])
            guard !trialRevoked else { return }
            guard account.state == "ready", let cli = account.path, let identity = account.identity else {
                codexState = account.message ?? "Open Settings, check Chariot sign-in and reopen the companion to start the trial."
                return
            }
            do {
                try trial.bind(account: identity)
                trialAccount = identity
                let instructions = try trial.startBroker(cli: cli, repo: repo, releaseResult: { [weak self] success in
                    self?.building?.backend = success
                        ? (true, "Released \(trial.app) at \(trial.url).")
                        : (false, "The backend release for \(trial.app) failed.")
                    Task { @MainActor in await CompanionAccounts.shared.refresh() }
                }, exited: { [weak self] in
                    self?.builder?.stop()
                    self?.codexState = "The scoped release channel stopped. Reopen the companion to restart the trial."
                })
                launchBuilder(instructions: "Build VioletOS phone apps following this workspace's AGENTS.md. " + instructions)
            } catch { codexState = error.localizedDescription }
        }
    }

    private func launchBuilder(instructions: String, provider: LocalCodexProvider? = nil) {
        if provider == nil {
            codexSignIn = .checking
            codexState = "Checking ChatGPT sign-in…"
            codexInstalled = Codex.binary() != nil
        }
        let executable = provider == nil ? Codex.binary() : Codex.harnessBinary()
        guard let binary = executable else {
            codexState = "Install Codex CLI 0.167.1 or later."
            startVoiceModels()
            trial?.stopBroker()
            return
        }
        let home = provider == nil ? codexHome : roseProfile.appendingPathComponent("local-builder")
        let login = CodexLogin(home: home, binary: binary)
        do { try login.prepare() } catch {
            codexState = "Could not prepare Codex sign-in: \(error.localizedDescription)"
            startVoiceModels()
            trial?.stopBroker()
            return
        }
        if provider == nil { self.login = login }
        let tools = Self.builderTools.filter { trial == nil || $0["name"] as? String != "deploy_backend" }
        let builder = Codex("builder", workspace: workspace, instructions: instructions, tools: tools)
        if trial != nil { builder.trialRepo = repo }
        builder.onStop = { [weak self, weak builder] in
            guard let self, self.builder === builder else { return }
            self.trial?.stopBroker()
        }
        self.builder?.stop()
        self.builder = builder
        builder.onLog = { [weak self] s in self?.log(s) }
        builder.onMessage = { [weak self] _, t in self?.builderReply = t }
        builder.onProgress = { [weak self] p in
            guard let self, let b = self.building else { return }
            self.log("builder: \(p)")
            self.agent.buildProgress(b.task, p)
        }
        builder.onTool = { [weak self] tool, args, done in
            guard let self else { return }
            if tool == "get_github_app" {
                let repo = args["repo"] as? String ?? ""
                if let b = self.building { self.agent.buildProgress(b.task, "Fetching \(repo) from GitHub.") }
                let workspace = self.workspace
                Task { @MainActor in
                    let (ok, text) = await GitHubApps.fetch(repo, workspace: workspace, sourceHelper:
                        self.repo.appendingPathComponent("companion/mac/violet_rose/github_source.py"))
                    self.log("github \(repo): \(ok ? "fetched" : text)")
                    done(["success": ok, "contentItems": [["type": "inputText", "text": text]]])
                }
                return
            }
            if tool == "deploy_backend", self.trial == nil {
                let name = args["name"] as? String ?? ""
                let task = self.building?.task
                if let b = self.building { self.agent.buildProgress(b.task, "Deploying the \(name) backend on Chariot.") }
                let (repo, workspace) = (self.repo, self.workspace)
                Task { @MainActor in
                    let (ok, text) = await ChariotApps.deploy(name, repo: repo, workspace: workspace) { [weak self] s in
                        DispatchQueue.main.async { self?.log(s) }
                    }
                    if let task, self.building?.task == task {
                        self.building?.backend = (ok, text)
                        self.agent.buildProgress(task, text)
                    }
                    self.log("deploy_backend \(name): \(text)")
                    done(["success": ok, "contentItems": [["type": "inputText", "text": text]]])
                }
                return
            }
            guard tool == "install_app" else {
                return done(["success": false, "contentItems": [["type": "inputText", "text": "Unknown tool \(tool)"]]])
            }
            if let b = self.building { self.agent.buildProgress(b.task, "Installing \(args["title"] ?? "the app") on the phone.") }
            let task = self.building?.task
            self.install(args, fromBuilder: true) { ok, text in
                if let task, self.building?.task == task { self.building?.install = (ok, text) }
                done(["success": ok, "contentItems": [["type": "inputText", "text": text]]])
            }
        }
        builder.onTurnEnd = { [weak self] ok in self?.buildEnded(ok) }
        builder.start(login: login, provider: provider, account: { [weak self] signedIn in
            guard let self else { return }
            self.codexSignIn = signedIn ? .signedIn : .required
            if signedIn { self.activeLogin = login }
            guard self.speechEnabled, self.backendKind == .rose else { return }
            if signedIn {
                self.startRose(login: login)
            } else {
                self.activeLogin = nil
                self.startVoiceModels()
            }
        }, ready: { [weak self, weak builder] error in
            guard let self, let builder, self.builder === builder else { return }
            if let error {
                if provider == nil { self.codexState = error }
                self.log("builder: \(error)")
                if self.speechEnabled, self.codexSignIn == .checking {
                    self.startVoiceModels()
                }
                builder.stop()
                self.trial?.stopBroker()
            } else {
                if provider == nil { self.codexState = "Builder ready (\(builder.model))" }
            }
        })
    }

    /// Start the local Inkling servers, then the builder on the build lane, check both lanes
    /// with a short request each, and start Rose on the voice lane.
    private func startLocalStack() {
        guard voiceCanStart, !downloadingVoiceModels else { return }
        if let voice = voiceLane, voice.ready, voiceLaneWarm {
            startInklingVoice(port: voice.port)
            return
        }
        voiceStarting = true
        guard voiceLane == nil else { return }  // still starting: Rose follows when the voice lane is warm
        voiceLaneWarm = false
        let ports = NanoServer.configuredPorts()
        let two = NanoServer.laneCount() == 2 && ports.voice != ports.build
        speechState = "Starting Inkling 2 Mini (\(two ? "voice and build lanes" : "one shared lane"))…"
        modelStartupDetail = speechState
        codexState = speechState
        inklingWarning = nil
        inklingStatus = [:]
        let voice = NanoServer(lane: "voice", port: ports.voice, support: support)
        let build = two ? NanoServer(lane: "build", port: ports.build, support: support) : voice
        voiceLane = voice
        buildLane = build
        var waiting = two ? 2 : 1
        var buildFailure: String?
        for server in two ? [voice, build] : [voice] {
            server.onLog = { [weak self] line in self?.log(line) }
            server.onStopped = { [weak self, weak server] why in
                guard let self, let server, self.voiceLane === server || self.buildLane === server else { return }
                self.localPartStopped(why, voice: self.voiceLane === server)
            }
            server.onReady = { [weak self, weak server, weak voice] ok, why in
                guard let self, let server, let voice, self.voiceLane === voice else { return }
                if !ok {
                    if server === voice { return self.stopLocalStack("Inkling could not start. " + why) }
                    buildFailure = why
                }
                waiting -= 1
                guard waiting == 0 else { return }
                if let buildFailure {
                    // The conversation still works: builds share its server and it waits while one runs.
                    self.buildLane = voice
                    self.inklingWarning = "The build lane could not start, so builds share the voice lane and the conversation waits on them. " + buildFailure
                    self.log("inkling: \(self.inklingWarning ?? "")")
                }
                self.startLocalBuilder(first: true)
            }
            server.start(repo: repo)
        }
    }

    /// Stop the lanes and the builder; `state` says why, and "Retry startup" starts them again.
    private func stopLocalStack(_ state: String) {
        let lanes = [voiceLane, buildLane]
        voiceLane = nil
        buildLane = nil
        lanes.forEach { $0?.stop() }
        localBuilder?.stop()
        localBuilder = nil
        localBuildJobs = [:]
        voiceStarting = false
        modelStartupDetail = nil
        codexState = state
        if backendKind == .rose { speechState = state }
        log("inkling: \(state)")
    }

    /// End the running local build and the queued ones with `why`.
    private func failLocalBuilds(_ why: String) {
        let waiting = queuedBuilds
        queuedBuilds = []
        if building?.local != nil {
            builderReply = why
            buildEnded(false)
        }
        waiting.forEach { agent.buildDone($0.task, status: "failed", result: why) }
    }

    /// A lane or the builder exited after startup. The builds end with the reason. The build
    /// side restarts on its own while the conversation goes on; without the voice lane the
    /// whole stack restarts. A second exit within two minutes is not restarted: the build
    /// side stays down (the conversation goes on), the voice lane waits for "Retry startup".
    private func localPartStopped(_ why: String, voice: Bool) {
        log("inkling: \(why)")
        failLocalBuilds(why)
        let restart = lastLocalRestart.map { Date().timeIntervalSince($0) > 120 } ?? true
        lastLocalRestart = Date()
        if !voice {
            localBuilder?.stop()
            localBuilder = nil
            localBuildJobs = [:]
            if restart { return restartBuildSide(why) }
            codexState = "The app builder stopped again. Quit and reopen Violet Agent to build apps. " + why
            inklingWarning = codexState
            return
        }
        let onInkling = backendKind == .rose && agent is RoseAgent
        if onInkling {
            agent.terminate()
            if roseReady && !restart { sendPhoneVoiceNotice("Voice stopped. Check Violet on your Mac.") }
            roseReady = false
            refreshRoseInstructions()
        }
        stopLocalStack("Inkling stopped. " + why)
        if restart { startVoiceModels() }
        inklingWarning = (restart ? "Inkling was restarted. " : "") + why
    }

    private func restartBuildSide(_ why: String) {
        guard let build = buildLane else { return }
        inklingWarning = "The app builder was restarted. " + why
        codexState = "Restarting the app builder…"
        if build.ready { return startLocalBuilder(first: false) }  // only the builder process exited
        build.onReady = { [weak self, weak build] ok, failure in
            guard let self, let build, self.buildLane === build, let voice = self.voiceLane else { return }
            if !ok {
                self.buildLane = voice
                self.inklingWarning = "The build lane could not restart, so builds share the voice lane and the conversation waits on them. " + failure
                self.log("inkling: \(self.inklingWarning ?? "")")
            }
            self.startLocalBuilder(first: false)
        }
        build.start(repo: repo)
    }

    private var inklingMode: String {
        guard let voice = voiceLane, let build = buildLane else { return "" }
        return voice === build ? "one shared lane (port \(voice.port))"
            : "two lanes (voice port \(voice.port), build port \(build.port))"
    }

    /// Start the builder on the build lane; the `first` time, also check the lanes and start Rose.
    private func startLocalBuilder(first: Bool) {
        guard let voice = voiceLane, let build = buildLane else { return }
        let lb = LocalInklingBuilder(repo: repo, workspace: workspace, port: build.port,
                                     log: support.appendingPathComponent("builder.log"))
        lb.onLog = { [weak self] line in self?.log(line) }
        lb.onProgress = { [weak self] id, progress in
            guard let self, let b = self.building, b.local == id else { return }
            self.log("local build \(b.task) [\(progress.phase) \(progress.attempt)]: \(progress.detail)")
            self.building?.progress = progress
            self.publishActivity()
            if let rose = self.agent as? RoseAgent {
                rose.buildProgress(b.task, progress.detail, phase: progress.phase, attempt: progress.attempt)
            } else {
                self.agent.buildProgress(b.task, progress.detail)
            }
        }
        lb.onInstall = { [weak self, weak lb] id, name, title, path in
            guard let self, let b = self.building, b.local == id else {
                lb?.installed(id, ok: false, text: "That build is no longer running.")
                return
            }
            self.building?.installing = true  // the builder has already said it is sending the app
            self.install(["name": name, "title": title, "path": path], fromBuilder: true) { ok, text in
                lb?.installed(id, ok: ok, text: text)
                guard self.building?.local == id else { return }
                self.building?.install = (ok, text)
                self.building?.installing = false
                if let finished = self.building?.finished { self.buildEnded(finished) }
            }
        }
        lb.onDone = { [weak self] id, ok, summary in
            guard let self, self.building?.local == id else { return }
            self.builderReply = summary
            // The builder waits for the phone's answer before "done"; if it did not, wait here.
            if self.building?.installing == true { self.building?.finished = ok } else { self.buildEnded(ok) }
        }
        lb.onStopped = { [weak self, weak lb] why in
            guard let self, let lb, self.localBuilder === lb, lb.wasReady else { return }
            self.localPartStopped(why, voice: false)
        }
        localBuilder = lb
        lb.start { [weak self, weak lb] err in
            guard let self, let lb, self.localBuilder === lb else { return }
            if let err, first { return self.stopLocalStack("Inkling could not start. The local builder could not start. " + err) }
            if let err {
                self.localBuilder = nil
                self.localBuildJobs = [:]
                self.codexState = "The app builder could not restart. " + err
                self.inklingWarning = self.codexState
                return self.log("inkling: \(self.codexState)")
            }
            self.codexState = "Inkling 2 Mini is running: \(self.inklingMode)"
            self.inklingStatus["mode"] = self.inklingMode
            self.log("inkling: \(self.inklingMode); 3 loop passes with the DFlash2 drafter")
            guard first else { return self.writeStatus() }
            self.speechState = "Warming Inkling 2 Mini…"
            self.modelStartupDetail = "Loading Inkling 2 Mini (\(voice === build ? "one shared lane" : "two lanes"))…"
            self.checkLanes(voice: voice, build: build) { [weak self] in
                guard let self, self.voiceLane === voice else { return }
                self.voiceLaneWarm = true
                // voiceStarting is false if the owner switched to Bro meanwhile or Rose is already up.
                guard self.speechEnabled, self.backendKind == .rose, self.voiceStarting, !self.roseReady else { return }
                self.startInklingVoice(port: voice.port)
            }
        }
    }

    /// The startup self-test. One throwaway request loads each lane's weights, then a short
    /// chat request on the voice lane and a short code request on the build lane are measured.
    /// It never holds Rose back for long: `voiceWarm` runs once the voice lane has answered
    /// its first request, or after 30 s, and the measurements go on beside her (the lane
    /// answers 429 while busy and both sides retry).
    private func checkLanes(voice: NanoServer, build: NanoServer, voiceWarm: @escaping () -> Void) {
        func measure(_ server: NanoServer, _ lane: String, _ prompt: String, _ tokens: Int, again: Bool = true,
                     _ done: @escaping () -> Void) {
            server.canary(prompt, maxTokens: tokens) { [weak self] result in
                if result.isSlow, again {
                    // The other lane or the voice models may be loading: one more try.
                    DispatchQueue.main.asyncAfter(deadline: .now() + 5) { measure(server, lane, prompt, tokens, again: false, done) }
                    return
                }
                self?.laneChecked(lane, port: server.port, result)
                done()
            }
        }
        func warm(_ server: NanoServer, _ done: @escaping () -> Void) {
            server.canary("Say hi.", maxTokens: 16, timeout: 300) { _ in done() }
        }
        let voicePrompt = "Say hello and tell me one thing you can help with, in one sentence."
        let buildPrompt = "Write a Python function is_prime(n) with a one-line docstring. Code only."
        var opened = false
        let open = {
            guard !opened else { return }
            opened = true
            voiceWarm()
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 30, execute: open)
        warm(voice) {
            open()
            measure(voice, "voice", voicePrompt, 40) {
                let checkBuild = { measure(build, "build", buildPrompt, 48) {} }
                if voice === build { checkBuild() } else { warm(build, checkBuild) }
            }
        }
    }

    /// Record a lane's test request in agent.log and status.json, and warn when it shows a
    /// broken setup (NanoServer.Canary.problem); a slow answer alone is recorded, not warned.
    private func laneChecked(_ lane: String, port: Int, _ result: NanoServer.Canary) {
        let speed = Int(result.tokensPerSecond.rounded())
        let acceptance = result.acceptance.map { Int(($0 * 100).rounded()) }
        let slow = result.isSlow
        let problem = result.problem
        var entry: [String: Any] = [
            "port": port, "ok": problem == nil, "slow": slow, "tok_s": (result.tokensPerSecond * 10).rounded() / 10,
            "tokens": result.tokens, "seconds": (result.seconds * 100).rounded() / 100, "reply": String(result.reply.prefix(120)),
        ]
        if let acceptance { entry["speculative_acceptance"] = Double(acceptance) / 100 }
        if let problem { entry["problem"] = problem }
        inklingStatus[lane] = entry
        inklingStatus["mode"] = inklingMode
        log("inkling canary \(lane) lane (port \(port)): \(speed) tok/s, \(result.tokens) tokens, drafter acceptance " +
            "\(acceptance.map { "\($0)%" } ?? "none") in \(String(format: "%.2f", result.seconds)) s" +
            (problem.map { "; WARNING: the \(lane) lane \($0)" } ?? (slow ? "; slow for now (the Mac is busy), the drafter works" : "")) +
            "; reply: \(result.reply.prefix(80))")
        if let problem {
            let warning = "Inkling's \(lane) lane \(problem). See nano-\(lane).log."
            inklingWarning = inklingWarning.map { $0 + " " + warning } ?? warning
        }
        writeStatus()
    }

    private func startInklingVoice(port: Int) {
        agent.terminate()
        roseReady = false
        voiceStarting = true
        let rose = RoseAgent()
        agent = rose
        wireBackend(rose, label: "Rose (Local)")
        speechState = "Starting Rose with Inkling 2 Mini…"
        modelStartupDetail = "Loading the voice models…"
        localBuildJobs = [:]  // Rose numbers her tasks from 1 again
        if rose.startLocal(repo: repo, workspace: workspace, profile: roseProfile,
                           name: agentName, voice: saved.voice, log: support.appendingPathComponent("rose.log"),
                           nanoPort: port) {
            rose.phone(online: online)
        }
    }

    private func startBuild(_ task: Int, _ request: String) {
        if localInkling {
            guard let lb = localBuilder, lb.ready else {
                let stranded = [(task, request)] + queuedBuilds
                queuedBuilds = []
                return stranded.forEach {
                    agent.buildDone($0.0, status: "failed", result: "The local Inkling builder isn't running. Check Violet on your Mac.")
                }
            }
            if building != nil {
                // One build at a time on the build lane: this one starts when the current one ends.
                log("local build \(task) queued: \(request)")
                queuedBuilds.append((task, request))
                return agent.buildProgress(task, "Waiting for the current build to finish.")
            }
            var build = Build(task: task)
            // A change to an app an earlier task built goes to that builder job, which edits the app.
            if let old = (agent as? RoseAgent)?.buildChangeOf[task], let job = localBuildJobs[old] {
                lb.update(job, request)
                build.local = job
            } else {
                build.local = lb.build(request)
            }
            building = build
            builderReply = ""
            log("local build \(task) (builder id \(build.local ?? 0)): \(request)")
            return
        }
        guard builder?.thread != nil else {
            return agent.buildDone(task, status: "failed", result: "The builder on the Mac isn't ready yet.")
        }
        if building != nil {
            builder.say(request)
            return
        }
        building = Build(task: task)
        builderReply = ""
        log("build \(task): \(request)")
        builder.say(request)
    }

    private func buildEnded(_ ok: Bool) {
        guard let b = building else { return }
        building = nil
        if let job = b.local, ok, !b.cancelled { localBuildJobs[b.task] = job }
        let reply = builderReply.trimmingCharacters(in: .whitespacesAndNewlines)
        let installed = b.install?.ok == true
        let status = b.cancelled ? "cancelled" : (installed && b.backend?.ok != false ? "done" : "failed")
        var outcomes: [String] = []
        if b.cancelled { outcomes.append("Stopped the build.") }
        if let backend = b.backend { outcomes.append(backend.text) }
        if let install = b.install {
            outcomes.append(install.text)
        } else if ok && !b.cancelled {
            outcomes.append("The phone installation was not confirmed.")
        }
        // Direct deployments happen inside the builder. Keep its release result
        // and add the independent install acknowledgement from the paired phone.
        // The phone's answer stands for a local build's install. The builder's summary is added
        // only when both went well: otherwise it repeats the phone's error, or was written without
        // the answer (the builder stopped waiting for a slow install).
        let stale = b.local != nil && b.install.map { !($0.ok && ok) } == true
        if (b.backend == nil || b.backend?.ok == false) && !b.cancelled && !reply.isEmpty && !stale {
            outcomes.append(reply)
        }
        if !ok && reply.isEmpty && !b.cancelled { outcomes.append("The builder stopped before finishing.") }
        // A local build's result is spoken as it is: when the app is installed, the builder's own
        // sentence ("X is ready: ...") says it all. The install sentence is written for a model to read.
        if b.local != nil, ok, !b.cancelled, b.install?.ok == true, !reply.isEmpty { outcomes = [reply] }
        let result = outcomes.joined(separator: " ")
        log("build \(b.task) \(status) in \(Int(Date().timeIntervalSince(b.started))) s: \(result)")
        agent.buildDone(b.task, status: status, result: result)
        if !queuedBuilds.isEmpty {
            let next = queuedBuilds.removeFirst()
            startBuild(next.task, next.request)
        }
    }

    /// Process queued installs once online; with --wait-direct, once the direct
    /// path is open (or 20 s have passed), so a test sees a program cross it.
    private func installPending(waited: Double) {
        guard let (name, title, path) = pendingInstalls.first, online else { return }
        if CommandLine.arguments.contains("--wait-direct") && directPath == nil && waited < 20 {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { [weak self] in self?.installPending(waited: waited + 0.5) }
            return
        }
        pendingInstalls.removeFirst()
        let via = directPath.map { "direct path \($0)" } ?? "relay"
        install(["name": name, "title": title, "path": path]) { [weak self] ok, text in
            self?.log("test install \(name): \(ok ? "ok" : "failed") \(text) (via \(via))")
            self?.installPending(waited: 20)
        }
    }

    private func sayPending() {
        guard let s = pendingSays.first, online, roseReady else { return }
        pendingSays.removeFirst()
        log("typed request: \(s)")
        agent.text(s)
        guard !pendingSays.isEmpty else { return }
        let args = CommandLine.arguments
        let gap = args.firstIndex(of: "--say-gap").flatMap { $0 + 1 < args.count ? Double(args[$0 + 1]) : nil } ?? 10
        DispatchQueue.main.asyncAfter(deadline: .now() + gap) { [weak self] in self?.sayPending() }
    }

    // MARK: pairing

    func beginPhonePairing() {
        if !pairingKeysAvailable {
            var replacement = saved
            replacement.seed = identity.rawRepresentation.hex
            let status = Store.createReplacement(replacement)
            guard status == errSecSuccess else {
                pairingError = "Couldn’t save the new pairing key. " +
                    (SecCopyErrorMessageString(status, nil) as String? ?? "Keychain error (\(status)).")
                return
            }
            saved = replacement
            pairingKeysAvailable = true
        }
        scanning = true
    }

    func pair(_ inv: Invitation) {
        guard pairingKeysAvailable else { return }
        localInvite = nil
        scanning = false
        log("pairing with \(inv.name) through \(inv.relay)")
        link.pair(inv)
    }

    private func inviteEmulator() -> String? {
        guard pairingKeysAvailable, localReady, phone == nil, !scanning, showingCode == nil else { return nil }
        let id = UUID()
        localInvite = id
        let code = link.invite(relay: LocalCompanion.relay, name: Host.current().localizedName ?? "Mac")
        DispatchQueue.main.asyncAfter(deadline: .now() + 45) { [weak self] in
            guard let self, self.localInvite == id else { return }
            self.localInvite = nil
            self.link.cancelInvite()
            self.relayUp = false
        }
        return code
    }

    /// Show a one-time code for the phone to read with its camera.
    func showCode() {
        guard pairingKeysAvailable else { return }
        localInvite = nil
        let code = link.invite(relay: relayURL, name: Host.current().localizedName ?? "Mac")
        showingCode = code
        log("showing a pairing code for the phone's camera through \(relayURL)")
        // For tests and setups without a person at the Mac: the code, as text and a picture.
        try? code.write(to: support.appendingPathComponent("pairing-code.txt"), atomically: true, encoding: .utf8)
        if let png = qrPNG(code) { try? png.write(to: support.appendingPathComponent("pairing-code.png")) }
    }

    func cancelCode() {
        guard showingCode != nil else { return }
        showingCode = nil
        link.cancelInvite()
        try? FileManager.default.removeItem(at: support.appendingPathComponent("pairing-code.txt"))
        if let p = phone { link.connect(p) }
    }

    func unpair() {
        link.send(["t": "unpair"])
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { [self] in
            link.stop()
            saved.phones = []
            Store.save(saved)
            phone = nil
            online = false
            phoneApps = []
            phoneAppsFreeBytes = nil
            activeMirrorFrame = nil
            activeMirrorPackage = nil
            activeMirrorError = nil
            macRunner.stop()
            log("unpaired")
        }
    }

    private func on(_ e: PhoneLink.Event) {
        switch e {
        case .relay(let up):
            relayUp = up
        case .paired(let p):
            localInvite = nil
            saved.phones = [p]
            Store.save(saved)
            phone = p
            if showingCode != nil {
                showingCode = nil
                scanning = false
                try? FileManager.default.removeItem(at: support.appendingPathComponent("pairing-code.txt"))
            }
            lines.append(Line(user: false, text: "Paired with \(p.name)."))
            log("paired with \(p.name)")
        case .online(let up):
            if up != online {
                log(up ? "phone online" : "phone offline")
                lastPhoneVoiceNotice = nil
            }
            online = up
            if let session = shieldSession { Shield.shared.disconnectAgent(session) }
            shieldSession = up ? UUID() : nil
            if !up {
                // A transfer in flight is lost with the link: fail it now rather than at its timeout.
                let interrupted = installs
                installs.removeAll()
                for (name, (_, done)) in interrupted { log("install of \(name) cut off"); done(["ok": false, "error": "the phone went offline during the transfer"]) }
                phoneAppsSyncing = false
                phonePython = nil
                phonePythonHTTPS = nil
                phoneArch = nil
                phoneChecksPython = false
                phoneMulaw = false
            }
            agent.phone(online: up)
            if up {
                var hello: [String: Any] = ["t": "hello", "name": Host.current().localizedName ?? "Mac",
                                            "agent_name": agentName, "shield": true, "locomo": locomoApp != nil]
                if locomoApp != nil {
                    hello["locomo_lan"] = LocomoServer.shared.urls
                    hello["locomo_token"] = LocomoServer.shared.token
                }
                link.send(hello)
                publishActivity()
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.35) { [weak self] in
                    self?.refreshPhoneApps()
                }
                sayPending()
                if CommandLine.arguments.contains("--unpair-remote") {
                    log("unpairing (--unpair-remote)")
                    unpair()
                }
                if let ui = CommandLine.arguments.firstIndex(of: "--uninstall"), ui + 1 < CommandLine.arguments.count {
                    let target = CommandLine.arguments[ui + 1]
                    log("uninstalling \(target) (--uninstall)")
                    link.send(["t": "uninstall", "name": target])
                    DispatchQueue.main.asyncAfter(deadline: .now() + 2.5) { [weak self] in
                        self?.installPending(waited: 0)
                    }
                } else {
                    installPending(waited: 0)
                }
            }
        case .note(let s):
            log(s)
        case .direct(let addr):
            directPath = addr
        case .mic(let pcm):
            if let notice = phoneVoiceUnavailable {
                sendPhoneVoiceNotice(notice, speech: pcm)
            }
            agent.feed(pcm)
            micBytes += pcm.count
            if Date().timeIntervalSince(micSince) >= 10 {
                log(String(format: "microphone: %.1f KB/s from the phone", Double(micBytes) / Date().timeIntervalSince(micSince) / 1000))
                micBytes = 0
                micSince = Date()
            }
            if recording != nil {
                recording!.append(pcm)
                if recording!.count % (32000 * 5) < pcm.count { saveRecording() }
            }
        case .shield(let data):
            guard let session = shieldSession else { return }
            Shield.shared.receiveAgent(data, session: session) { [weak self] warning in
                DispatchQueue.main.async {
                    guard let self, self.shieldSession == session else { return }
                    self.link.send(kind: 0x32, warning)
                }
            }
        case .json(let o):
            phoneMessage(o)
        }
    }

    func setupLocomo() {
        guard !locomoInstalling, locomoApp == nil else { return }
        locomoInstalling = true
        locomoStatus = "Downloading and verifying Locomo Music…"
        Task { @MainActor in
            defer { locomoInstalling = false }
            do {
                let app = try await LocomoSetup.installApp()
                if LocomoPlugin.encoder == nil {
                    locomoStatus = "Installing ffmpeg for phone playback…"
                    try await LocomoSetup.installEncoder()
                }
                locomoStatus = "Preparing Locomo’s music models…"
                try await LocomoSetup.prepareModels(app) { self.locomoStatus = $0 }
                try Data().write(to: locomoRegistration, options: .atomic)
                enableLocomo(app)
            } catch {
                locomoStatus = error.localizedDescription
            }
        }
    }

    func removeLocomo() {
        guard !locomoRunning else { return }
        do {
            if FileManager.default.fileExists(atPath: locomoRegistration.path) {
                try FileManager.default.removeItem(at: locomoRegistration)
            }
            locomoApp = nil
            locomoJob = nil
            locomoStatus = "Downloads Locomo Music and prepares its local models."
            link.send(["t": "locomo_available", "enabled": false])
        } catch {
            locomoStatus = error.localizedDescription
        }
    }

    private func enableLocomo(_ url: URL) {
        do {
            try LocomoPlugin.verify(url)
            locomoApp = url
            locomoStatus = "Cool Jazz is ready to request from Locomo Music on the paired device."
            LocomoServer.shared.start { [weak self] msg in
                DispatchQueue.main.async { self?.log(msg) }
            }
            log("locomo: enabled \(url.path) (encoder: \(LocomoPlugin.encoder ?? "missing"))")
            link.send(["t": "locomo_available", "enabled": true,
                       "locomo_lan": LocomoServer.shared.urls,
                       "locomo_token": LocomoServer.shared.token])
        } catch {
            locomoStatus = error.localizedDescription
            log("locomo: failed to enable \(url.path): \(error.localizedDescription)")
        }
    }

    private func receiveLocomo(_ o: [String: Any]) {
        guard let raw = o["id"] as? String, let id = UUID(uuidString: raw), let phone else { return }
        func reply(_ message: String, failed: Bool = true) {
            link.send(["t": "locomo_status", "id": raw, "message": message, "done": failed])
        }
        if let job = locomoJob, job.id == id, job.phone == phone.key {
            if let song = job.song { sendLocomo(song, id: raw) }
            else { reply(job.status, failed: !locomoRunning) }
            return
        }
        guard o["resume"] as? Bool != true else { return reply("The Mac no longer has that song request.") }
        guard !locomoRunning else { return reply("Locomo is already making a song.") }
        guard let app = locomoApp else { return reply("Enable Locomo in Violet Agent on the Mac.") }
        let track = (o["track"] as? String).flatMap(UUID.init(uuidString:))
        let options = LocomoPlugin.Options(o)
        guard track != nil || (options != nil && o["track"] == nil) else { return reply("Locomo request options are invalid.") }
        locomoRunning = true
        locomoJob = (id, phone.key, "Contacting Locomo Music…", nil)
        reply("Contacting Locomo Music…", failed: false)
        if track == nil, let options { log("locomo: requested \(options.station) song") }
        Task { @MainActor in
            var status = "Locomo request finished."
            func progress(_ message: String) {
                status = message
                self.locomoJob?.status = message
                self.locomoStatus = message
                self.log("locomo: \(message)")
                if self.phone?.key == phone.key { reply(message, failed: false) }
            }
            defer { locomoRunning = false }
            do {
                let song: LocomoPlugin.Song?
                if let track {
                    song = try await Task.detached(priority: .utility) { try LocomoPlugin.read(track) }.value
                } else if let options {
                    song = try await LocomoPlugin.run(app: app, options: options, status: progress)
                } else {
                    return
                }
                locomoJob?.song = song
                if let song {
                    locomoStatus = "Ready to play \(song.title)"
                    log("locomo: delivering \(song.title) (\(song.audio.count) MP3 bytes)")
                    if self.phone?.key == phone.key { sendLocomo(song, id: raw) }
                } else if self.phone?.key == phone.key {
                    reply(status)
                }
            } catch {
                locomoJob?.status = error.localizedDescription
                locomoStatus = error.localizedDescription
                log("locomo: \(error.localizedDescription)")
                if self.phone?.key == phone.key { reply(error.localizedDescription) }
            }
        }
    }

    private func receiveLocomoBrowse(_ message: [String: Any]) {
        guard let reqNum = message["request"] as? NSNumber, let phone else {
            log("locomo: browse dropped (request=\(String(describing: message["request"])), phone=\(phone != nil))")
            return
        }
        let request = reqNum.uint32Value
        guard let app = locomoApp else {
            log("locomo: browse #\(request) rejected (locomoApp is nil)")
            link.send(["t": "locomo_library", "request": request, "tracks": [], "more": false,
                       "error": "Enable Locomo Music on the Mac."])
            return
        }
        let query = message["query"] as? String ?? ""
        let page = message["page"] as? Int ?? 0
        let favorites = message["favorites"] as? Bool == true
        log("locomo: browse #\(request) query='\(query)' page=\(page) favorites=\(favorites)")
        Task { @MainActor in
            do {
                let (entries, more) = try await Task.detached(priority: .utility) {
                    try LocomoPlugin.verify(app)
                    return try LocomoPlugin.browse(query: query, page: page, favorites: favorites)
                }.value
                let bytes = try JSONEncoder().encode(entries)
                let tracks = try JSONSerialization.jsonObject(with: bytes)
                guard self.phone?.key == phone.key, self.locomoApp == app else { return }
                log("locomo: browse #\(request) replying with \(entries.count) tracks (more=\(more))")
                link.send(["t": "locomo_library", "request": request, "tracks": tracks, "more": more])
            } catch {
                log("locomo: browse #\(request) error: \(error.localizedDescription)")
                guard self.phone?.key == phone.key else { return }
                link.send(["t": "locomo_library", "request": request, "tracks": [], "more": false,
                           "error": error.localizedDescription])
            }
        }
    }

    private func sendLocomo(_ song: LocomoPlugin.Song, id: String) {
        // Bulk, in pieces of a dozen fragments: speech goes between them.
        link.send(["t": "locomo_track", "id": id, "title": song.title, "durationMs": song.durationMs,
                   "station": song.station, "size": song.audio.count, "sha256": sha256(song.audio).hex], bulk: true)
        for offset in stride(from: 0, to: song.audio.count, by: Self.bulkPiece) {
            var body = Data()
            withUnsafeBytes(of: UInt32(offset).littleEndian) { body.append(contentsOf: $0) }
            body.append(song.audio[offset..<min(offset + Self.bulkPiece, song.audio.count)])
            link.send(kind: 0x33, body, bulk: true)
        }
        link.send(["t": "locomo_end", "id": id], bulk: true)
    }

    private var phoneVoiceUnavailable: String? {
        guard !roseReady else { return nil }
        if backendKind == .rose && !voiceModelsDownloaded {
            if downloadingVoiceModels { return "Downloading voice models on your Mac…" }
            if modelSetupMessage != nil { return "Model download failed. Check Violet on your Mac." }
            return "Voice models need setup. Open Violet on your Mac."
        }
        if !speechEnabled { return "Voice replies are paused on your Mac." }
        if voiceStarting { return "Violet is starting on your Mac. Try again shortly." }
        return "Voice couldn’t start. Check Violet on your Mac."
    }

    private func sendPhoneVoiceNotice(_ text: String, speech: Data? = nil) {
        guard online else { return }
        let uptime = ProcessInfo.processInfo.systemUptime
        if let last = lastPhoneVoiceNotice, last.text == text, uptime - last.uptime < 15 { return }
        // The transport also delivers zero-filled silence. Wait for speech when
        // there was no explicit request to start talking.
        if let speech, !speech.contains(where: { $0 != 0 }) { return }
        lastPhoneVoiceNotice = (text, uptime)
        link.send(["t": "transcript", "who": "agent", "text": text, "final": true])
    }

    private func phoneMessage(_ o: [String: Any]) {
        switch o["t"] as? String {
        case "hello":
            if let arch = o["arch"] as? String, ["aarch32", "aarch64"].contains(arch) { phoneArch = arch }
            if let https = o["python_https"] as? Bool { phonePythonHTTPS = https }
            if let checks = o["python_arch"] as? Bool { phoneChecksPython = checks }
            if let m = o["speech_mulaw"] as? Bool { phoneMulaw = m }
            if let listening = o["listening"] as? Bool {
                let explicitToggle = (o["version"] == nil)
                log("phone listening=\(listening) (toggle=\(explicitToggle))")
                if listening, explicitToggle, let notice = phoneVoiceUnavailable { sendPhoneVoiceNotice(notice) }
                agent.setListening(listening, explicitToggle: explicitToggle, endSession: !listening)
            }
            // Violet Shield runs only while the phone's Settings has it on
            // (an older phone that does not say is treated as off).
            Shield.shared.setEnabled(o["shield"] as? Bool == true)
            if let py = o["python"] as? Bool {
                phonePython = py
                if py { pythonRestartPeer = nil }
            }
            // A phone paired by reading our code is named once it says hello.
            if let name = o["name"] as? String, !name.isEmpty, var p = phone, p.name != name {
                p.name = name
                phone = p
                saved.phones = [p]
                Store.save(saved)
            }
        case "ensure_python":
            let peer = phone?.key
            let reply: (Bool, String) -> Void = { [weak self] ok, result in
                guard let self, let peer, self.phone?.key == peer else { return }
                self.link.send(["t": "store_python_result", "ok": ok, "restart": result == "after-restart"])
            }
            if pythonAfterRestart { reply(true, "after-restart") }
            else { installPython(reply) }
        case "shield":
            let on = o["on"] as? Bool == true
            log("Violet Shield \(on ? "on" : "off") on the phone")
            Shield.shared.setEnabled(on)
        case "locomo_control":
            guard let app = locomoApp, let peer = phone?.key,
                  let action = o["control"] as? String, ["stop", "disarm"].contains(action) else { return }
            Task { @MainActor in
                let message: String
                do {
                    message = try await LocomoPlugin.control(app: app, action: action)
                } catch {
                    message = error.localizedDescription
                }
                if self.phone?.key == peer {
                    self.link.send(["t": "locomo_control_status", "message": message])
                }
            }
        case "locomo_browse":
            receiveLocomoBrowse(o)
        case "locomo_make":
            receiveLocomo(o)
        case "locomo_favorite":
            if let raw = o["id"] as? String, let uuid = UUID(uuidString: raw) {
                Task.detached(priority: .utility) { _ = try? LocomoPlugin.toggleFavorite(uuid) }
            }
        case "mic":
            if let listening = o["listening"] as? Bool {
                let endSession = o["end"] as? Bool ?? !listening
                log("home mic listening=\(listening) end=\(endSession)")
                if listening, let notice = phoneVoiceUnavailable { sendPhoneVoiceNotice(notice) }
                agent.setListening(listening, explicitToggle: true, endSession: endSession)
            }
        case "stop":
            log("tapped to interrupt")
            agent.interrupt()
        case "audio_report":
            if let m = o["msg"] as? [String: Any] {
                if m["type"] as? String == "stopped" { log("the phone's player stopped: \(m)") }
                agent.client(m)
            }
        case "installed":
            let name = o["name"] as? String ?? ""
            if let request = o["request"] as? String, installs[name]?.0.uuidString != request { return }
            if let (_, done) = installs.removeValue(forKey: name) {
                done(o)
            }
            if o["ok"] as? Bool == true, name != "python" {
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { [weak self] in self?.refreshPhoneApps() }
            }
        case "apps":
            if !appLists.isEmpty { appLists.removeFirst()(o) }
        case "uninstalled":
            let name = o["name"] as? String ?? ""
            log("the phone removed \(name): \(o["ok"] ?? false)")
            removals.removeValue(forKey: name)?(o)
            if o["ok"] as? Bool == true {
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { [weak self] in self?.refreshPhoneApps() }
            }
        case "phone_result":
            if let id = o["id"] as? Int { phoneCalls.removeValue(forKey: id)?(o) }
        case "opened":
            let name = o["name"] as? String ?? ""
            opens.removeValue(forKey: name)?.1(o)
            if o["ok"] as? Bool == true, timing["name"] as? String == name, timing["opened_s"] == nil, let at = requestAt {
                timing["opened_s"] = round(Date().timeIntervalSince(at) * 10) / 10
                finishTiming()
            }
        case "unpair":
            log("the phone unpaired")
            link.stop()
            saved.phones = []
            Store.save(saved)
            phone = nil
            online = false
        default:
            break
        }
    }

    // MARK: Rose's calls for the phone

    /// open_app, list_apps, remove_app from Rose's conversation, answered from the phone.
    private func call(_ id: Int, _ name: String, _ args: [String: Any]) {
        let answer: ([String: Any]) -> Void = { [weak self] result in self?.agent.answer(id, result) }
        guard online else { return answer(["ok": false, "reason": "The phone is offline."]) }
        switch name {
        case "list_apps":
            appLists.append { o in
                let apps = (o["apps"] as? [[String: Any]] ?? []).filter { ($0["name"] as? String) != "python" }
                answer(["ok": true, "apps": apps.map { ["name": $0["name"] ?? "", "title": $0["title"] ?? "",
                                                         "kilobytes": ($0["bytes"] as? Int ?? 0) / 1024] },
                        "free_kilobytes": (o["free"] as? Int ?? 0) / 1024, "python_installed": o["python"] as? Bool ?? false])
            }
            link.send(["t": "apps"])
            DispatchQueue.main.asyncAfter(deadline: .now() + 15) { [weak self] in
                guard let self, !self.appLists.isEmpty else { return }
                self.appLists.removeFirst()(["apps": [], "free": 0])
            }
        case "remove_app":
            let app = args["name"] as? String ?? ""
            removals[app] = { o in
                let ok = o["ok"] as? Bool ?? false
                answer(ok ? ["ok": true, "removed": app] : ["ok": false, "reason": o["error"] as? String ?? "no answer"])
            }
            link.send(["t": "uninstall", "name": app])
            log("removing \(app) from the phone")
            DispatchQueue.main.asyncAfter(deadline: .now() + 15) { [weak self] in
                if let d = self?.removals.removeValue(forKey: app) { d(["ok": false, "error": "the phone did not answer"]) }
            }
        case "open_app":
            let app = args["name"] as? String ?? ""
            guard opens[app] == nil else { return answer(["ok": false, "reason": "An open request for \(app) is already pending."]) }
            let request = UUID()
            opens[app] = (request, { o in
                let ok = o["ok"] as? Bool == true
                answer(ok ? ["ok": true, "opened": app] : ["ok": false, "reason": o["error"] as? String ?? "the phone refused the launch"])
            })
            link.send(["t": "open", "name": app])
            DispatchQueue.main.asyncAfter(deadline: .now() + 15) { [weak self] in
                guard let self, self.opens[app]?.0 == request else { return }
                self.opens.removeValue(forKey: app)?.1(["ok": false, "error": "the phone did not answer"])
            }
        case "phone":
            let id = nextPhoneCall
            nextPhoneCall += 1
            phoneCalls[id] = { o in answer(o["result"] as? [String: Any] ?? ["status": "failed"]) }
            link.send(["t": "phone", "id": id, "action": args["action"] as? String ?? "", "args": args["args"] ?? [String: Any]()])
            DispatchQueue.main.asyncAfter(deadline: .now() + 20) { [weak self] in
                self?.phoneCalls.removeValue(forKey: id)?(["result": ["status": "timeout", "reason": "the phone did not answer"]])
            }
        default:
            answer(["ok": false, "reason": "Unknown call \(name)"])
        }
    }

    /// What the window and the phone show for a finished reply: the whole reply
    /// Rose wrote, unless what she reports heard is longer (a spoken message
    /// that never streamed, such as a failure).
    static func shownReply(heard: String, full: String) -> String {
        full.count > heard.count ? full : heard
    }

    /// G.711 µ-law of s16le samples (as the phone's voice.rs `mulaw`).
    static func mulaw(_ pcm: Data) -> Data {
        var out = Data(count: pcm.count / 2)
        pcm.withUnsafeBytes { (src: UnsafeRawBufferPointer) in
            out.withUnsafeMutableBytes { (dst: UnsafeMutableRawBufferPointer) in
                for i in 0..<(pcm.count / 2) {
                    let v = Int32(Int16(littleEndian: src.loadUnaligned(fromByteOffset: i * 2, as: Int16.self)))
                    let sign: Int32 = v < 0 ? 0x80 : 0
                    let mag = UInt32(min(abs(v), 32635) + 0x84)
                    let exp = UInt32(max(0, min(7, 31 - mag.leadingZeroBitCount - 7)))
                    let mant = (mag >> (exp + 3)) & 0x0f
                    dst[i] = ~UInt8(truncatingIfNeeded: sign | Int32(exp << 4) | Int32(mant))
                }
            }
        }
        return out
    }

    private func sendSpeech(_ id: UInt32, _ pcm: Data) {
        var body = Data()
        withUnsafeBytes(of: id.littleEndian) { body.append(contentsOf: $0) }
        if phoneMulaw {
            body.append(Self.mulaw(pcm))
            link.send(kind: 0x24, body)
        } else {
            body.append(pcm)
            link.send(kind: 0x21, body)
        }
    }

    /// Rose's state, shown on the phone: listening, thinking, speaking, or building while she listens.
    private func setActivity(_ a: String) {
        voiceActivity = a == "idle" ? "listening" : a
        publishActivity()
    }

    private func publishActivity() {
        let isBuilding = building != nil
        activity = isBuilding ? "building" : voiceActivity
        var state: [String: Any] = ["t": "state", "state": activity, "voice": voiceActivity, "building": isBuilding]
        if let progress = building?.progress {
            state["build_phase"] = progress.phase
            state["build_attempt"] = progress.attempt
            state["build_detail"] = progress.detail
        }
        link.send(state)
        macRunner.updateAgentState(ui: hostAgentUIString(), line: hostAgentLineString())
    }

    private func install(_ args: [String: Any], fromBuilder: Bool = false, _ done: @escaping (Bool, String) -> Void) {
        let name = args["name"] as? String ?? ""
        let title = args["title"] as? String ?? name
        let reported = args["path"] as? String ?? ""
        let path = URL(fileURLWithPath: reported).standardizedFileURL
        let artifact: Data?
        if fromBuilder, let trial {
            artifact = trial.installFile(path, app: name)
        } else if let built = BuildOutput.file(reported, workspace: workspace) {
            // In the workspace's target directory, links resolved: the builder reports resolved paths.
            artifact = try? Data(contentsOf: built)
            if let problem = BuildOutput.problem(artifact, at: built.path) { return done(false, problem) }
        } else if pendingInstallAllowed(path) {
            artifact = try? Data(contentsOf: path)
        } else {
            return done(false, "That program is not in the workspace's build output.")
        }
        guard let data = artifact, !data.isEmpty else {
            return done(false, "That program is not in the workspace's build output.")
        }
        if fromBuilder {
            guard name.range(of: #"^[a-z0-9_-]{1,12}$"#, options: .regularExpression) != nil else {
                return done(false, "Use the app folder name printed by ./build.")
            }
            let language = data.starts(with: Data("#!".utf8)) ? "python" : "apps"
            let source = workspace.appendingPathComponent(language).appendingPathComponent(name)
            do {
                try AppManifest.check(program: data, source: source)
            } catch {
                return done(false, "The install file does not match the app's manifest.txt. Rebuild with a manifest-aware builder and install the path printed by ./build.")
            }
        }
        guard online else {
            // The link can drop for a moment (a network change, a relay hiccup): wait for it before giving up.
            let deadline = (args["_wait_until"] as? Date) ?? Date().addingTimeInterval(20)
            guard Date() < deadline else { return done(false, "The phone is offline, so the app could not be installed.") }
            log("install of \(name) waits for the phone to come back")
            var retry = args
            retry["_wait_until"] = deadline
            DispatchQueue.main.asyncAfter(deadline: .now() + 1) { [weak self] in self?.install(retry, fromBuilder: fromBuilder, done) }
            return
        }
        let installPeer = phone?.key
        let started = Date()
        if let at = requestAt { timing["install_called_s"] = round(started.timeIntervalSince(at) * 10) / 10 }
        timing["name"] = name
        timing["bytes"] = data.count
        let python = data.starts(with: Data("#!/bin/python3".utf8))
        timing["language"] = python ? "python" : "rust"
        let finish: (Bool, String) -> Void = { [weak self] ok, error in
            guard let self else { return }
            let secs = Date().timeIntervalSince(started)
            self.timing["transfer_install_s"] = round(secs * 10) / 10
            if let at = self.requestAt { self.timing["installed_s"] = round(Date().timeIntervalSince(at) * 10) / 10 }
            self.log("installed \(name): \(ok) \(error) in \(String(format: "%.1f", secs)) s")
            if ok, fromBuilder, let installPeer, installPeer == self.phone?.key {
                self.recordFirstApp(on: installPeer)
            }
            if ok, !self.afterInstall.isEmpty {
                let next = self.afterInstall.removeFirst()
                DispatchQueue.main.asyncAfter(deadline: .now() + 8) { self.log("typed request: \(next)"); self.agent.text(next) }
            }
            done(ok, ok ? "Installed \(title) on the phone. It has an icon on the phone's Home screen and survives a restart; the user can tap Open \(title) in the agent."
                     : "The phone could not install it: \(error)")
        }
        let app = { [weak self] in
            self?.send(name: name, title: title, data: data, timeout: 90) { ok, error in finish(ok, error) }
        }
        if python && phonePython == nil {
            // Not known yet (the phone's hello may still be on its way): ask it.
            // Go on once, with the answer or after 15 s: the answer can be lost with the
            // link, and the phone's hello on reconnecting may say it first.
            var answered = false
            let proceed = { [weak self] (python: Bool?) in
                guard let self, !answered else { return }
                answered = true
                if let python { self.phonePython = python }
                if self.phonePython == nil { self.phonePython = false }
                self.install(args, fromBuilder: fromBuilder, done)
            }
            appLists.append { o in
                if let https = o["python_https"] as? Bool { self.phonePythonHTTPS = https }
                proceed(o["python"] as? Bool)
            }
            link.send(["t": "apps"])
            DispatchQueue.main.asyncAfter(deadline: .now() + 15) { proceed(nil) }
            return
        }
        // Installed, but in use only after a restart: the app still goes, and the answer says so.
        let afterRestart = { (ok: Bool, error: String) in
            finish(ok, ok ? "Installed \(title) on the phone, but Python on the phone is new: ask the user to restart the phone (hold the power button) before opening \(title)." : error)
        }
        if python && pythonAfterRestart {
            send(name: name, title: title, data: data, timeout: 90) { ok, error in afterRestart(ok, error) }
        } else if python && (phonePython != true || (!phoneChecksPython && !pythonCurrent()) ||
                             (AppManifest.needsNetwork(data) && !(phonePythonHTTPS ?? pythonCurrent()))) {
            installPython { [weak self] ok, error in
                guard ok else {
                    return finish(false, "Python could not be installed on the phone: \(error)" +
                                  (error.contains("no room") ? ". The phone's app space is full: say so; the voice agent can offer to remove apps." : ""))
                }
                if error == "after-restart" {
                    self?.send(name: name, title: title, data: data, timeout: 90) { ok, error in afterRestart(ok, error) }
                } else {
                    app()
                }
            }
        } else {
            app()
        }
    }

    /// The Python package for the phone's architecture (tools/build_python_package.py default_out):
    /// Older phones omit their architecture, so use the configured build target for them.
    private var pythonArch: String { phoneArch ?? ProcessInfo.processInfo.environment["VIOLET_ARCH"] ?? "aarch64" }
    private var pythonPackage: URL {
        let arch = pythonArch
        return repo.appendingPathComponent("build/python-package-https-v1-\(arch).vgz")
    }

    /// Which Python package (its SHA-256) this Mac last installed on each phone, by the phone's key.
    private var pythonSentFile: URL { support.appendingPathComponent("python-sent.json") }

    private func pythonSent() -> [String: String] {
        (try? Data(contentsOf: pythonSentFile)).flatMap { try? JSONSerialization.jsonObject(with: $0) as? [String: String] } ?? [:]
    }

    /// Whether the phone's Python is the package this Mac has now, for a phone that
    /// counts any /bin/python3 as Python: one that had another architecture's gets this one.
    private func pythonCurrent() -> Bool {
        guard let key = phone?.key, let sent = pythonSent()[key],
              let data = try? Data(contentsOf: pythonPackage) else { return false }
        return sent == sha256(data).hex
    }

    private var pythonWaiters: [String: [(Bool, String) -> Void]] = [:]

    /// Both a store download and an Agent build may need the same Python package.
    private func installPython(_ completion: @escaping (Bool, String) -> Void) {
        guard let peer = phone?.key, online else { return completion(false, "phone offline") }
        pythonWaiters[peer, default: []].append(completion)
        guard pythonWaiters[peer]?.count == 1 else { return }
        let done: (Bool, String) -> Void = { [weak self] ok, result in
            guard let self else { return }
            let waiters = self.pythonWaiters.removeValue(forKey: peer) ?? []
            for waiter in waiters {
                if self.phone?.key == peer { waiter(ok, result) } else { waiter(false, "phone changed") }
            }
        }
        let package = pythonPackage
        let arch = pythonArch
        log(phonePython == true ? "the phone's Python is not this Mac's package (another architecture or build): installing it again"
                                : "the phone has no Python yet: installing it first")
        DispatchQueue.global().async {
            if !FileManager.default.fileExists(atPath: package.path) {
                let p = Process()
                p.executableURL = URL(fileURLWithPath: "/usr/bin/python3")
                p.environment = ProcessInfo.processInfo.environment.merging(["VIOLET_ARCH": arch]) { _, new in new }
                p.arguments = [self.repo.appendingPathComponent("tools/build_python_package.py").path, package.path]
                p.standardOutput = FileHandle.nullDevice
                do {
                    try p.run()
                    p.waitUntilExit()
                } catch {
                    DispatchQueue.main.async { done(false, "could not start the Python package builder") }
                    return
                }
            }
            let data = try? Data(contentsOf: package)
            DispatchQueue.main.async {
                guard self.phone?.key == peer, self.online else { return done(false, "phone disconnected") }
                guard let data, !data.isEmpty else { return done(false, "the Python package is missing on the Mac (tools/build_python_package.py)") }
                let started = Date()
                self.send(name: "python", title: "Python", data: data, timeout: 600) { ok, error in
                    self.log("python package: \(ok ? (error == "after-restart" ? "installed; the phone unpacks it at its next start" : "installed") : "failed \(error)") in \(Int(Date().timeIntervalSince(started))) s")
                    guard self.phone?.key == peer else { return done(false, "phone changed") }
                    if ok {
                        if error == "after-restart" {
                            self.pythonRestartPeer = peer
                        } else {
                            self.phonePython = true
                            self.phonePythonHTTPS = true
                        }
                        var sent = self.pythonSent()
                        sent[peer] = sha256(data).hex
                        if let json = try? JSONSerialization.data(withJSONObject: sent) { try? json.write(to: self.pythonSentFile) }
                    }
                    done(ok, error)
                }
            }
        }
    }

    /// Send a program (or a package) to the phone; `done` gets the phone's answer.
    /// A bulk record's payload: twelve direct-path fragments less its header.
    static let bulkPiece = 12 * 1200 - 64

    private func send(name: String, title: String, data: Data, timeout: Double, _ done: @escaping (Bool, String) -> Void) {
        guard installs[name] == nil else { return done(false, "an install for this app is already in progress") }
        let request = UUID()
        // Raw DEFLATE halves a Rust program; the phone's link is the slow part.
        let packed = (try? (data as NSData).compressed(using: .zlib) as Data) ?? data
        let deflated = packed.count < data.count * 9 / 10
        let wire = deflated ? packed : data
        // Bulk, in pieces of a dozen fragments: Rose's speech, stops and
        // replies go between them instead of waiting for the whole app.
        link.send(["t": "install", "name": name, "request": request.uuidString, "title": title, "size": wire.count, "bytes": data.count,
                   "encoding": deflated ? "deflate" : "none", "sha256": sha256(data).hex], bulk: true)
        var offset = 0
        while offset < wire.count {
            var body = Data()
            withUnsafeBytes(of: UInt32(offset).littleEndian) { body.append(contentsOf: $0) }
            body.append(wire[offset..<min(offset + Self.bulkPiece, wire.count)])
            link.send(kind: 0x30, body, bulk: true)
            offset += Self.bulkPiece
        }
        link.send(["t": "install_end"], bulk: true)
        log("sent \(name) (\(data.count) bytes, \(wire.count) on the wire)")
        installs[name] = (request, { o in
            let ok = o["ok"] as? Bool ?? false
            done(ok, ok && o["restart"] as? Bool == true ? "after-restart" : o["error"] as? String ?? "unknown error")
        })
        DispatchQueue.main.asyncAfter(deadline: .now() + timeout) { [weak self] in
            guard self?.installs[name]?.0 == request else { return }
            if let (_, d) = self?.installs.removeValue(forKey: name) { d(["ok": false, "error": "the phone did not answer"]) }
        }
    }

    private func saveRecording() {
        guard let pcm = recording else { return }
        var wav = Data("RIFF".utf8)
        func u32(_ v: UInt32) { withUnsafeBytes(of: v.littleEndian) { wav.append(contentsOf: $0) } }
        func u16(_ v: UInt16) { withUnsafeBytes(of: v.littleEndian) { wav.append(contentsOf: $0) } }
        u32(UInt32(36 + pcm.count)); wav.append(Data("WAVEfmt ".utf8)); u32(16); u16(1); u16(1); u32(16000); u32(32000); u16(2); u16(16)
        wav.append(Data("data".utf8)); u32(UInt32(pcm.count)); wav.append(pcm)
        try? wav.write(to: support.appendingPathComponent("mic.wav"))
    }

    /// Tests may install a program from anywhere under the checkout's build/.
    private func pendingInstallAllowed(_ path: URL) -> Bool {
        CommandLine.arguments.contains("--install") && path.path.hasPrefix(repo.appendingPathComponent("build").path)
    }

    private func finishTiming() {
        let line = (try? JSONSerialization.data(withJSONObject: timing)).flatMap { String(data: $0, encoding: .utf8) } ?? ""
        lastTiming = "\(timing["name"] ?? "app"): first open \(timing["opened_s"] ?? "?") s after the request (installed at \(timing["installed_s"] ?? "?") s)"
        log("timing \(line)")
        let file = support.appendingPathComponent("timings.jsonl")
        if let h = try? FileHandle(forWritingTo: file) {
            h.seekToEndOfFile()
            h.write(Data((line + "\n").utf8))
            try? h.close()
        } else {
            try? Data((line + "\n").utf8).write(to: file)
        }
        requestAt = nil
    }

    // MARK: status for tools and tests

    func log(_ s: String) {
        let line = "\(ISO8601DateFormatter().string(from: Date())) \(s)\n"
        NSLog("Violet Agent: %@", s)
        let file = support.appendingPathComponent("agent.log")
        if let h = try? FileHandle(forWritingTo: file) {
            h.seekToEndOfFile()
            h.write(Data(line.utf8))
            try? h.close()
        } else {
            try? Data(line.utf8).write(to: file)
        }
    }

    private func writeStatus() {
        let s: [String: Any] = [
            "relay": relayUp, "online": online, "phone": phone?.name ?? "", "codex": codexState,
            "direct": directPath ?? "", "showing_code": showingCode != nil,
            "speech": speechState, "workspace": workspaceState, "activity": activity,
            "last_timing": lastTiming ?? "", "lines": lines.suffix(8).map { ($0.user ? "user: " : "agent: ") + $0.text },
            "inkling": inklingStatus, "inkling_warning": inklingWarning ?? "",
        ]
        if let d = try? JSONSerialization.data(withJSONObject: s, options: .prettyPrinted) {
            try? d.write(to: support.appendingPathComponent("status.json"))
        }
    }

    // MARK: - Phone Apps & Live Control

    private struct CachedAppsPayload: Codable {
        var apps: [PhoneApp]
        var freeBytes: Int64?
        var pythonInstalled: Bool?
    }

    private func appsCacheURL(for phoneKey: String) -> URL {
        support.appendingPathComponent("apps-cache-\(phoneKey.prefix(12)).json")
    }

    private func recordFirstApp(on phoneKey: String) {
        guard phonesWithFirstApp.insert(phoneKey).inserted else { return }
        saved.phonesWithFirstApp = phonesWithFirstApp
        Store.save(saved)
    }

    private func recognizePreviouslyBuiltApp(_ apps: [PhoneApp], on phoneKey: String) {
        guard !phonesWithFirstApp.contains(phoneKey) else { return }
        let resources = FileManager.default
        let found = apps.contains { app in
            guard !app.builtIn, let bytes = app.bytes, bytes > 0,
                  app.name != "example", app.name != "tally",
                  app.name.range(of: #"^[a-z0-9_-]{1,12}$"#, options: .regularExpression) != nil else { return false }
            return resources.fileExists(atPath: workspace.appendingPathComponent("python/\(app.name)/main.py").path)
                || resources.fileExists(atPath: workspace.appendingPathComponent("apps/\(app.name)/Cargo.toml").path)
        }
        if found { recordFirstApp(on: phoneKey) }
    }

    private func loadCachedPhoneApps() {
        guard let key = phone?.key,
              let data = try? Data(contentsOf: appsCacheURL(for: key)),
              let cached = try? JSONDecoder().decode(CachedAppsPayload.self, from: data) else { return }
        phoneApps = cached.apps
        phoneAppsFreeBytes = cached.freeBytes
        phoneAppsPythonInstalled = cached.pythonInstalled
        recognizePreviouslyBuiltApp(cached.apps, on: key)
    }

    private func saveCachedPhoneApps() {
        guard let key = phone?.key else { return }
        let payload = CachedAppsPayload(apps: phoneApps, freeBytes: phoneAppsFreeBytes, pythonInstalled: phoneAppsPythonInstalled)
        if let data = try? JSONEncoder().encode(payload) {
            try? data.write(to: appsCacheURL(for: key), options: .atomic)
        }
    }

    func refreshPhoneApps() {
        guard online, !phoneAppsSyncing else { return }
        phoneAppsSyncing = true
        let activeKey = phone?.key

        var installedRaw: [(name: String, title: String, bytes: Int)] = []
        var freeBytes: Int64?
        var pyInstalled: Bool?
        var homeRaw: [(package: String, label: String)] = []
        var gotApps = false
        var gotHome = false

        func finishIfReady() {
            guard gotApps && gotHome else { return }
            phoneAppsSyncing = false
            guard phone?.key == activeKey else { return }
            let merged = PhoneAppCatalog.merge(homeApps: homeRaw, installed: installedRaw, running: [])
            if !merged.isEmpty {
                phoneApps = merged
                phoneAppsFreeBytes = freeBytes
                phoneAppsPythonInstalled = pyInstalled
                saveCachedPhoneApps()
                if let activeKey { recognizePreviouslyBuiltApp(merged, on: activeKey) }
                log("apps: synced \(merged.count) phone apps")
            }
        }

        // 1. Installed package metadata (`{"t":"apps"}`)
        var handledApps = false
        appLists.append { o in
            guard !handledApps else { return }
            handledApps = true
            let list = o["apps"] as? [[String: Any]] ?? []
            installedRaw = list.compactMap { item in
                guard let name = item["name"] as? String else { return nil }
                return (name, item["title"] as? String ?? name, item["bytes"] as? Int ?? 0)
            }
            if let f = o["free"] as? Int64 { freeBytes = f }
            else if let f = o["free"] as? Int { freeBytes = Int64(f) }
            if let py = o["python"] as? Bool { pyInstalled = py }
            gotApps = true
            finishIfReady()
        }
        link.send(["t": "apps"])
        DispatchQueue.main.asyncAfter(deadline: .now() + 8) {
            guard !handledApps else { return }
            handledApps = true
            gotApps = true
            finishIfReady()
        }

        // 2. Full `/apps/.home` listing (`list_apps`) including built-in apps (`ladybird`, `settings`, etc.)
        let listId = nextPhoneCall
        nextPhoneCall += 1
        phoneCalls[listId] = { o in
            let res = o["result"] as? [String: Any] ?? [:]
            let list = res["apps"] as? [[String: Any]] ?? []
            homeRaw = list.compactMap { item in
                guard let pkg = item["package"] as? String else { return nil }
                return (pkg, item["label"] as? String ?? pkg)
            }
            gotHome = true
            finishIfReady()
        }
        link.send(["t": "phone", "id": listId, "action": "list_apps", "args": [String: Any]()])
        DispatchQueue.main.asyncAfter(deadline: .now() + 8) { [weak self] in
            self?.phoneCalls.removeValue(forKey: listId)?(["result": ["status": "timeout"]])
        }
    }

    func openAppOnPhone(_ name: String, completion: ((Bool, NSImage?, String?, String?) -> Void)? = nil) {
        guard online else {
            completion?(false, nil, nil, "Phone is offline.")
            return
        }
        activeMirrorError = nil
        activeMirrorStatus = "Opening \(name) on phone…"
        let callId = nextPhoneCall
        nextPhoneCall += 1
        phoneCalls[callId] = { [weak self] o in
            guard let self else { return }
            let res = o["result"] as? [String: Any] ?? [:]
            let status = res["status"] as? String ?? "failed"
            if status == "opened" {
                let obs = res["observation"] as? [String: Any] ?? [:]
                let parsed = self.applyScreenshotObservation(obs)
                completion?(true, parsed.image, parsed.package, parsed.error)
            } else {
                let reason = res["reason"] as? String ?? res["errorCode"] as? String ?? "Could not open \(name)."
                self.activeMirrorError = reason
                self.activeMirrorStatus = ""
                completion?(false, nil, nil, reason)
            }
        }
        link.send(["t": "phone", "id": callId, "action": "open_app", "args": ["app": name]])
        DispatchQueue.main.asyncAfter(deadline: .now() + 12) { [weak self] in
            self?.phoneCalls.removeValue(forKey: callId)?(["result": ["status": "timeout", "reason": "Timed out opening \(name)"]])
        }
    }

    func capturePhoneScreen(_ completion: @escaping (Bool, String?) -> Void) {
        guard online else {
            completion(false, "Phone is offline.")
            return
        }
        let callId = nextPhoneCall
        nextPhoneCall += 1
        phoneCalls[callId] = { [weak self] o in
            guard let self else { return }
            let res = o["result"] as? [String: Any] ?? [:]
            let parsed = self.applyScreenshotObservation(res)
            if parsed.image != nil {
                completion(true, nil)
            } else {
                completion(false, parsed.error ?? "Screen unavailable.")
            }
        }
        link.send(["t": "phone", "id": callId, "action": "screenshot", "args": [String: Any]()])
        DispatchQueue.main.asyncAfter(deadline: .now() + 10) { [weak self] in
            self?.phoneCalls.removeValue(forKey: callId)?(["result": ["status": "timeout", "errorCode": "Phone screenshot timed out"]])
        }
    }

    private func applyScreenshotObservation(_ obs: [String: Any]) -> (image: NSImage?, package: String?, dw: Int, dh: Int, error: String?) {
        let status = obs["status"] as? String ?? ""
        if status == "ok",
           let b64 = obs["imageBase64"] as? String,
           let data = Data(base64Encoded: b64),
           let img = NSImage(data: data) {
            let pkg = obs["packageName"] as? String
            let dw = obs["displayWidth"] as? Int ?? 720
            let dh = obs["displayHeight"] as? Int ?? 1600
            activeMirrorFrame = img
            if let pkg { activeMirrorPackage = pkg }
            activeMirrorError = nil
            activeMirrorStatus = ""
            return (img, pkg, dw, dh, nil)
        }
        let err = obs["errorCode"] as? String ?? obs["reason"] as? String ?? "Screen unavailable"
        activeMirrorError = err
        activeMirrorStatus = ""
        return (nil, nil, 720, 1600, err)
    }

    func sendPhoneGesture(points: [Int], completion: @escaping (Bool, String?) -> Void) {
        guard online else {
            completion(false, "Phone is offline.")
            return
        }
        let callId = nextPhoneCall
        nextPhoneCall += 1
        phoneCalls[callId] = { o in
            let res = o["result"] as? [String: Any] ?? [:]
            let ok = res["status"] as? String == "gesture_dispatched"
            let reason = res["reason"] as? String ?? res["errorCode"] as? String
            completion(ok, ok ? nil : (reason ?? "Gesture failed"))
        }
        link.send(["t": "phone", "id": callId, "action": "gesture", "args": ["points": points]])
        DispatchQueue.main.asyncAfter(deadline: .now() + 8) { [weak self] in
            self?.phoneCalls.removeValue(forKey: callId)?(["result": ["status": "timeout", "reason": "Gesture timed out"]])
        }
    }

    func sendPhoneHome(_ completion: ((Bool) -> Void)? = nil) {
        guard online else {
            completion?(false)
            return
        }
        let callId = nextPhoneCall
        nextPhoneCall += 1
        phoneCalls[callId] = { o in
            let res = o["result"] as? [String: Any] ?? [:]
            completion?(res["status"] as? String == "action_accepted")
        }
        link.send(["t": "phone", "id": callId, "action": "home", "args": [String: Any]()])
        DispatchQueue.main.asyncAfter(deadline: .now() + 8) { [weak self] in
            self?.phoneCalls.removeValue(forKey: callId)?(["result": ["status": "timeout"]])
        }
    }

    func uninstallPhoneApp(_ name: String, completion: @escaping (Bool, String) -> Void) {
        guard online else {
            completion(false, "Phone is offline.")
            return
        }
        removals[name] = { o in
            let ok = o["ok"] as? Bool ?? false
            completion(ok, ok ? "Removed \(name)" : (o["error"] as? String ?? "Could not uninstall \(name)"))
        }
        link.send(["t": "uninstall", "name": name])
        DispatchQueue.main.asyncAfter(deadline: .now() + 15) { [weak self] in
            if let done = self?.removals.removeValue(forKey: name) {
                done(["ok": false, "error": "The phone did not answer."])
            }
        }
    }

    func hostAgentUIString() -> String {
        let phase: String
        switch voiceActivity {
        case "speaking": phase = "speaking"
        case "thinking", "building": phase = "connecting"
        default: phase = speechState.lowercased().contains("muted") ? "muted" : (speechState.lowercased().contains("standby") ? "idle" : "listening")
        }
        return "1|\(phase)|0|\(building == nil ? 0 : 1)"
    }

    func hostAgentLineString() -> String {
        let raw = lines.last?.text ?? speechState
        return raw.replacingOccurrences(of: "\n", with: " ").trimmingCharacters(in: .whitespaces).replacingOccurrences(of: " ", with: "~")
    }

    func triggerHostAgentCommand(_ verb: String) {
        switch verb {
        case "talk":
            agent.setListening(true, explicitToggle: true, endSession: false)
        case "mute":
            agent.setListening(false, explicitToggle: true, endSession: false)
        case "barge":
            agent.interrupt()
            agent.setListening(true, explicitToggle: true, endSession: false)
        case "end":
            agent.interrupt()
            agent.setListening(false, explicitToggle: true, endSession: true)
        default:
            break
        }
        macRunner.updateAgentState(ui: hostAgentUIString(), line: hostAgentLineString())
    }
}

/// A QR code as a PNG, a few pixels per module, with its quiet zone.
func qrPNG(_ text: String, scale: CGFloat = 12) -> Data? {
    guard let f = CIFilter(name: "CIQRCodeGenerator") else { return nil }
    f.setValue(Data(text.utf8), forKey: "inputMessage")
    f.setValue("M", forKey: "inputCorrectionLevel")
    guard let img = f.outputImage?.transformed(by: CGAffineTransform(scaleX: scale, y: scale)) else { return nil }
    let rep = NSBitmapImageRep(ciImage: img)
    return rep.representation(using: .png, properties: [:])
}
