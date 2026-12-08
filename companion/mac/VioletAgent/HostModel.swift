// The Mac identity, pairing room and shared services live for the lifetime of the app.
// Session callbacks always belong to the AgentModel created for that public key.
import AppKit
import CryptoKit
import Combine
import Foundation
import SwiftUI

final class HostModel: ObservableObject {
    @Published private(set) var tenants: [String: AgentModel] = [:]
    @Published private(set) var saved: Saved
    @Published var scanning = false
    @Published private(set) var showingCode: String?
    @Published private(set) var relayUp = false
    @Published private(set) var issue: String?
    @Published private(set) var localModels: [LocalModelEntry] = []
    @Published private(set) var modelActionMessage: String?
    @Published private(set) var importingInkling = false
    @Published private(set) var hostDownloadingVoiceModels = false
    @Published private(set) var hostLocomoInstalling = false
    var localModelsSummary: LocalModelsSummary { LocalModelsSummary(entries: localModels) }
    private var emulatorShieldCancellable: AnyCancellable?

    let support: URL
    let repo: URL
    let hasLocalCheckout: Bool
    let workspaceTemplate: URL
    let localCompanionDirectory: URL
    let voiceEnvironmentTarget: URL
    let codexHome: URL
    let identity: Curve25519.Signing.PrivateKey
    let pairingKeysAvailable: Bool
    let appModel = AppModelService()
    let buildServices = HostBuildServices()
    var legacyWorkspaceOwner: String? { saved.legacyWorkspaceOwner }

    private var local: LocalCompanion?
    private var localPort: UInt16?
    private var pairingLink: PhoneLink?
    private var invitationID: UUID?
    private var timer: Timer?
    private var modelDownload: AgentModel?
    private(set) var commandTarget: String?
    private var configuredCommands = false
    private var appLogin: CodexLogin?
    private var appBackends: [String: (AppModelService.Backend, String)] = [:]
    private let args = CommandLine.arguments
    private var commandInvitation: Invitation? {
        guard let i = args.firstIndex(of: "--pair"), i + 1 < args.count else { return nil }
        return Invitation(args[i + 1])
    }

    init() {
        let fm = FileManager.default
        let base = fm.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        let env = ProcessInfo.processInfo.environment
        let profile = env["VIOLET_AGENT_PROFILE"] ?? ""
        support = base.appendingPathComponent(profile.isEmpty ? "Violet Agent" : "Violet Agent \(profile)")
        codexHome = env["VIOLET_AGENT_CODEX_HOME"].map { URL(fileURLWithPath: $0) }
            ?? base.appendingPathComponent("Violet Agent/Codex")
        let envRepo = (env["VIOLET_REPO"] ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        let infoRepo = (Bundle.main.object(forInfoDictionaryKey: "VioletRepoPath") as? String ?? "")
            .trimmingCharacters(in: .whitespacesAndNewlines)
        let bundledRuntime = Bundle.main.resourceURL?.appendingPathComponent("violet-runtime", isDirectory: true)
        let homeRepo = fm.homeDirectoryForCurrentUser.appendingPathComponent("VioletOS", isDirectory: true)
        func hasAgentBuild(_ candidate: URL) -> Bool {
            fm.fileExists(atPath: candidate.appendingPathComponent("tools/agent_build.py").path)
        }
        if !envRepo.isEmpty, hasAgentBuild(URL(fileURLWithPath: envRepo).standardizedFileURL) {
            repo = URL(fileURLWithPath: envRepo).standardizedFileURL
            hasLocalCheckout = true
        } else if !infoRepo.isEmpty, hasAgentBuild(URL(fileURLWithPath: infoRepo).standardizedFileURL) {
            repo = URL(fileURLWithPath: infoRepo).standardizedFileURL
            hasLocalCheckout = true
        } else if let bundledRuntime, hasAgentBuild(bundledRuntime) {
            repo = bundledRuntime
            hasLocalCheckout = false
        } else if hasAgentBuild(homeRepo) {
            repo = homeRepo
            hasLocalCheckout = true
        } else {
            repo = bundledRuntime ?? support.appendingPathComponent("violet-runtime", isDirectory: true)
            hasLocalCheckout = false
        }
        workspaceTemplate = hasLocalCheckout
            ? repo.appendingPathComponent("build/agent-workspace-template", isDirectory: true)
            : support.appendingPathComponent("agent-workspace-template", isDirectory: true)
        localCompanionDirectory = hasLocalCheckout
            ? repo.appendingPathComponent("build/local-companion", isDirectory: true)
            : support.appendingPathComponent("local-companion", isDirectory: true)
        voiceEnvironmentTarget = hasLocalCheckout
            ? repo.appendingPathComponent("build/voice-env", isDirectory: true)
            : support.appendingPathComponent("voice-env", isDirectory: true)
        let stored = Store.initial
        let initial = stored ?? Saved(seed: "", phones: [])
        pairingKeysAvailable = stored != nil
        identity = Store.identity(initial)
        saved = initial
        appModel.send = { [weak self] key, message in self?.tenants[key]?.sendModel(message) }
        appModel.phoneLog = { [weak self] key, message in self?.tenants[key]?.log(message) }
        appModel.log = { [weak self] in self?.log($0) }
        appModel.make = { [weak self] backend in
            switch backend {
            case .chat(let port):
                return ChatCompletionsAnswerer(port: port)
            case .codex:
                guard let self, let login = self.appLogin else { return nil }
                return CodexAnswerer(login: login, workspace: self.support.appendingPathComponent("app-model"),
                                     log: { [weak self] in self?.log($0) })
            }
        }
        appModel.onStateChange = { [weak self] in
            guard let self else { return }
            self.tenants.values.forEach { $0.refreshLocalModels() }
            self.refreshLocalModels()
        }
        emulatorShieldCancellable = Shield.shared.ui.$snap.dropFirst().sink { [weak self] _ in
            self?.refreshLocalModels()
        }
        refreshLocalModels()
    }

    func refreshLocalModels() {
        var inventories: [[LocalModelEntry]] = saved.phones.compactMap { tenants[$0.key]?.localModels }
        let emuShield = Shield.shared.ui.snap
        if inventories.isEmpty {
            let probe = InklingAssetProbe.inspect()
            let inklingSnap = NanoServer.liveSnapshot(probe: probe)
            let voiceEnv = VoiceAgent.environment(repo: repo, support: support)
            let downloaded = voiceEnv.map {
                FileManager.default.fileExists(atPath: $0.appendingPathComponent(".violet-voice-models-ready").path)
            } ?? false
            let appBackendSnap: AppModelBackendSnapshot
            switch appModel.backend {
            case .chat(let port): appBackendSnap = .localChat(port: port)
            case .codex: appBackendSnap = .codex
            case nil: appBackendSnap = .none
            }
            let locomoInstalled = FileManager.default.fileExists(atPath: support.appendingPathComponent("locomo-plugin").path)
            let (locomoQueued, locomoStation) = MainActor.assumeIsolated {
                (LocomoPlugin.generationQueue.queued, LocomoPlugin.activeStation)
            }
            let input = LocalModelsInput(
                voiceBackendIsBro: false,
                inkling: inklingSnap,
                speech: VoiceSpeechRuntimeSnapshot(
                    environmentInstalled: voiceEnv != nil,
                    modelsDownloaded: downloaded,
                    downloading: hostDownloadingVoiceModels,
                    downloadTitle: hostDownloadingVoiceModels ? "Downloading voice models…" : nil,
                    speechEnabled: !CommandLine.arguments.contains("--no-speech") && !CommandLine.arguments.contains("--no-inference"),
                    modelSetupEnabled: !CommandLine.arguments.contains("--no-speech"),
                    daemonRunning: VoiceAgent.speechDaemonRunning
                ),
                bro: BroRuntimeSnapshot(
                    selected: false,
                    hasPairToken: BroAgent.hasPairToken(),
                    endpoint: BroAgent.defaultEndpointString()
                ),
                builder: LocalBuilderRuntimeSnapshot(
                    port: inklingSnap.port,
                    modelID: inklingSnap.configuredModelID,
                    nanoReady: inklingSnap.ready,
                    nanoUnavailable: !inklingSnap.ready && (!inklingSnap.checkpointInstalled || !inklingSnap.runtimeInstalled)
                ),
                appModel: AppModelRuntimeSnapshot(
                    enabled: appModel.enabled,
                    backend: appBackendSnap,
                    activeApp: appModel.activeApp,
                    queuedCount: appModel.queuedCount,
                    modelLabel: appModel.activeModelLabel
                ),
                shield: ShieldTelemetrySnapshot(
                    modelState: emuShield.modelState,
                    computeUnits: emuShield.computeUnits,
                    linkUp: emuShield.linkUp,
                    windowsScored: emuShield.windowsScored,
                    lastLatencyMs: emuShield.lastLatencyMs,
                    shieldsSent: emuShield.shieldsSent
                ),
                locomo: LocomoRuntimeProbe.inspect(
                    appInstalled: locomoInstalled,
                    appRunning: LocomoPlugin.isAppRunning,
                    installing: hostLocomoInstalling,
                    generating: locomoStation != nil,
                    queuedJobs: locomoQueued,
                    activeStation: locomoStation
                )
            )
            inventories.append(LocalModelInventory.build(input))
        } else if emuShield.modelState != "off" {
            let emuInput = LocalModelsInput(
                shield: ShieldTelemetrySnapshot(
                    modelState: emuShield.modelState,
                    computeUnits: emuShield.computeUnits,
                    linkUp: emuShield.linkUp,
                    windowsScored: emuShield.windowsScored,
                    lastLatencyMs: emuShield.lastLatencyMs,
                    shieldsSent: emuShield.shieldsSent
                )
            )
            let shieldOnly = LocalModelInventory.build(emuInput).filter { $0.id == "violet-shield" }
            inventories.append(shieldOnly)
        }
        let merged = LocalModelInventory.mergeHost(inventories)
        if merged != localModels {
            localModels = merged
        }
    }

    func syncActionFeedback(from tenant: AgentModel) {
        importingInkling = tenant.importingInkling
        modelActionMessage = tenant.modelActionMessage
    }

    func performLocalModelAction(_ action: LocalModelAction) {
        if let tenant = saved.phones.first.flatMap({ tenants[$0.key] }) ?? tenants.values.first {
            tenant.performLocalModelAction(action)
            syncActionFeedback(from: tenant)
            return
        }
        switch action {
        case .installVoiceModels:
            guard !hostDownloadingVoiceModels else { return }
            hostDownloadingVoiceModels = true
            modelActionMessage = "Downloading voice models…"
            refreshLocalModels()
            let script = repo.appendingPathComponent("companion/mac/voice/setup.sh")
            let output = support.appendingPathComponent("model-setup.log")
            let targetEnv = voiceEnvironmentTarget.path
            Task { @MainActor in
                defer {
                    hostDownloadingVoiceModels = false
                    refreshLocalModels()
                }
                let ok = await AgentSetupTool.run("/bin/bash", [script.path], log: output,
                                                  environment: ["VOICE_ENV": targetEnv])
                modelActionMessage = ok ? "Voice models installed." : "Voice model setup failed. See model-setup.log."
            }
        case .startVoiceModels:
            modelActionMessage = "Pair a phone to start the local voice server."
            refreshLocalModels()
        case .installLocomo:
            guard !hostLocomoInstalling else { return }
            hostLocomoInstalling = true
            modelActionMessage = "Downloading and verifying Locomo Music…"
            refreshLocalModels()
            let reg = support.appendingPathComponent("locomo-plugin")
            Task { @MainActor in
                defer {
                    hostLocomoInstalling = false
                    refreshLocalModels()
                }
                do {
                    let app = try await LocomoSetup.installApp()
                    if LocomoPlugin.encoder == nil {
                        modelActionMessage = "Installing ffmpeg for phone playback…"
                        try await LocomoSetup.installEncoder()
                    }
                    modelActionMessage = "Preparing Locomo’s music models…"
                    try await LocomoSetup.prepareModels(app) { self.modelActionMessage = $0 }
                    try Data().write(to: reg, options: .atomic)
                    locomoChanged(app)
                    modelActionMessage = "Locomo Music models ready."
                } catch {
                    modelActionMessage = error.localizedDescription
                }
            }
        case .importInkling:
            guard !importingInkling else { return }
            let panel = NSOpenPanel()
            panel.title = "Import Inkling 2 Mini"
            panel.message = "Choose an Inkling folder (containing checkpoint/, nanoattention-0.3.4/, or draft/) or any individual component folder."
            panel.prompt = "Import"
            panel.canChooseFiles = false
            panel.canChooseDirectories = true
            panel.allowsMultipleSelection = false
            guard panel.runModal() == .OK, let source = panel.url else { return }
            importingInkling = true
            modelActionMessage = "Importing Inkling assets from \(source.lastPathComponent)…"
            Task { @MainActor in
                let result: Result<InklingAssetInstaller.ImportResult, Error> = await Task.detached(priority: .utility) {
                    do { return .success(try InklingAssetInstaller.install(from: source)) }
                    catch { return .failure(error) }
                }.value
                importingInkling = false
                switch result {
                case .success(let outcome): modelActionMessage = outcome.summary
                case .failure(let error): modelActionMessage = error.localizedDescription
                }
                refreshLocalModels()
            }
        case .openInklingFolder:
            let dir = InklingAssetProbe.assetsDirectory()
            do {
                try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true,
                                                        attributes: [.posixPermissions: 0o700])
                NSWorkspace.shared.open(dir)
                modelActionMessage = "Place checkpoint/ and nanoattention-0.3.4/ in \(dir.path)."
            } catch {
                modelActionMessage = "Could not open Inkling folder: \(error.localizedDescription)"
            }
        case .retryInkling:
            refreshLocalModels()
            modelActionMessage = "Pair a phone to start Inkling 2 Mini."
        }
    }

    func start() {
        guard timer == nil else { return }
        if args.contains("--unpair") {
            // Legacy automation resets its isolated single-phone test profile.
            if saved.phones.count == 1 { saved.forget(saved.phones[0].key); Store.save(saved) }
        }
        if let invitation = commandInvitation { commandTarget = invitation.phoneKey.hex }
        else if !args.contains("--show-code"), saved.phones.count == 1 { commandTarget = saved.phones[0].key }
        do {
            try FileManager.default.createDirectory(at: support, withIntermediateDirectories: true,
                                                    attributes: [.posixPermissions: 0o700])
        } catch { issue = error.localizedDescription }
        Task { @MainActor in
            _ = await buildServices.warm(repo: repo, template: workspaceTemplate, log: support.appendingPathComponent("workspace-setup.log"))
        }
        for p in saved.phones { attach(p) }
        let key: URL? = ProcessInfo.processInfo.environment["VIOLET_SHIELD_KEY"].map { URL(fileURLWithPath: $0) }
            ?? (hasLocalCheckout ? repo.appendingPathComponent("build/shield/companion-signing.pem") : nil)
        Shield.shared.start(emulatorKey: key, dataDirectory: support.appendingPathComponent("phones/emulator-socks/shield"))
        local = LocalCompanion(repo: repo, directory: localCompanionDirectory, invitation: { [weak self] in self?.inviteEmulator() }) { [weak self] port in
            guard let self else { return }
            self.localPort = port
            for tenant in self.tenants.values where tenant.phone?.relay == LocalCompanion.relay {
                tenant.connect(localPort: port)
            }
        }
        local?.start()
        if let invitation = commandInvitation { pair(invitation) }
        if args.contains("--show-code") { showCode() }
        timer = Timer.scheduledTimer(withTimeInterval: 2, repeats: true) { [weak self] _ in
            self?.tenants.values.forEach { $0.tick() }
            self?.refreshLocalModels()
        }
        refreshLocalModels()
    }

    func stop() {
        timer?.invalidate()
        timer = nil
        endPairing()
        for tenant in tenants.values { tenant.close() }
        tenants.removeAll()
        local?.stop()
    }

    private func attach(_ p: PairedPhone) {
        guard p.key.count == 64, Data(hex: p.key)?.count == 32 else {
            issue = "A saved phone has an invalid pairing key."
            return
        }
        if let existing = tenants[p.key] {
            existing.phone = p
            configureCommands(for: existing)
            existing.connect(localPort: localPort)
            return
        }
        do {
            let directory = try PhoneFiles.prepare(key: p.key, support: support, legacyOwner: legacyWorkspaceOwner)
            let tenant = AgentModel(host: self, phone: p, directory: directory)
            tenants[p.key] = tenant
            configureCommands(for: tenant)
            tenant.connect(localPort: localPort)
            refreshLocalModels()
        } catch {
            issue = "Couldn’t open the profile for \(p.displayName). \(error.localizedDescription)"
        }
    }

    private func configureCommands(for tenant: AgentModel) {
        guard !configuredCommands, let key = tenant.phone?.key, key == commandTarget else { return }
        configuredCommands = true
        tenant.configureCommandLine(args)
    }

    func update(_ phone: PairedPhone) {
        guard let i = saved.phones.firstIndex(where: { $0.key == phone.key }) else { return }
        saved.phones[i] = phone
        tenants[phone.key]?.phone = phone
        Store.save(saved)
    }

    func makePrimary(_ key: String) {
        guard tenants[key] != nil else { return }
        saved.makePrimary(key)
        for p in saved.phones { tenants[p.key]?.phone = p }
        Store.save(saved)
    }

    func forget(_ key: String) {
        guard let tenant = tenants.removeValue(forKey: key) else { return }
        saved.forget(key)
        Store.save(saved)
        // Give a locally requested encrypted unpair a chance to leave via HTTP polling.
        tenant.detach()
        configureAppModel(nil, for: key, label: "", login: nil)
        refreshLocalModels()
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { tenant.close() }
    }

    func locomoChanged(_ url: URL?) { tenants.values.forEach { $0.setLocomo(url) } }

    func recordFirstApp(_ key: String) {
        if saved.phonesWithFirstApp == nil { saved.phonesWithFirstApp = [] }
        saved.phonesWithFirstApp?.insert(key)
        Store.save(saved)
    }

    func configureAppModel(_ backend: AppModelService.Backend?, for key: String, label: String, login: CodexLogin?) {
        if let login { appLogin = login }
        if let backend, tenants[key] != nil { appBackends[key] = (backend, label) }
        else { appBackends.removeValue(forKey: key) }
        // A second phone's readiness probe can finish while the first has an app request in flight.
        // Prefer the shared signed-in account, falling back to a ready local server.
        let ready = saved.phones.compactMap { appBackends[$0.key] }
        let signedIn = ready.first { entry in
            if case .codex = entry.0 { return true }
            return false
        }
        let selected = signedIn ?? ready.first
        appModel.setBackend(selected?.0)
        for tenant in tenants.values { tenant.appModelChanged(label: selected?.1 ?? "") }
    }

    func requestModels(for tenant: AgentModel) {
        guard tenant.modelSetupEnabled, tenant.backendKind == .local, !tenant.downloadingVoiceModels,
              modelDownload == nil else { return }
        modelDownload = tenant
        tenant.runModelDownload()
    }

    func modelsFinished(_ source: AgentModel) {
        guard modelDownload === source else { return }
        modelDownload = nil
        for tenant in tenants.values where tenant !== source {
            tenant.modelSetupFinished(ready: source.voiceModelsDownloaded, error: source.modelSetupMessage)
        }
        if source.voiceModelsDownloaded { source.modelsInstalled() }
    }

    private func newPairingLink(targetForCommands: Bool = false) -> PhoneLink {
        endPairing()
        let id = UUID()
        invitationID = id
        let link = PhoneLink(identity: identity) { [weak self] event in
            guard let self, self.invitationID == id else { return }
            switch event {
            case .relay(let up): self.relayUp = up
            case .paired(let incoming):
                // Both peers change rooms after the final handshake has left the relay outbox.
                let retiring = self.pairingLink
                self.invitationID = nil
                self.pairingLink = nil
                self.relayUp = false
                self.scanning = false
                self.clearCode()
                let phone = self.saved.paired(incoming)
                Store.save(self.saved)
                if targetForCommands { self.commandTarget = phone.key }
                self.attach(phone)
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { retiring?.stop() }
            default: break
            }
        }
        link.localRelayPort = localPort
        pairingLink = link
        return link
    }

    func pair(_ invitation: Invitation) {
        guard pairingKeysAvailable, !invitation.fromMac else { return }
        scanning = false
        let link = newPairingLink()
        link.pair(invitation)
        expire(link, after: 90)
    }

    private func inviteEmulator() -> String? {
        guard localPort != nil, pairingKeysAvailable, !scanning, pairingLink == nil else { return nil }
        let link = newPairingLink()
        let code = link.invite(relay: LocalCompanion.relay, name: Host.current().localizedName ?? "Mac")
        expire(link, after: 45)
        return code
    }

    func showCode() {
        guard pairingKeysAvailable else { return }
        let relay: String
        if let i = args.firstIndex(of: "--relay"), i + 1 < args.count { relay = args[i + 1] }
        else { relay = ProcessInfo.processInfo.environment["VIOLET_AGENT_RELAY"] ?? Store.productionRelay }
        let link = newPairingLink(targetForCommands: args.contains("--show-code") && !configuredCommands)
        let code = link.invite(relay: relay, name: Host.current().localizedName ?? "Mac")
        showingCode = code
        if args.contains("--show-code") {
            try? code.write(to: support.appendingPathComponent("pairing-code.txt"), atomically: true, encoding: .utf8)
            if let png = qrPNG(code) { try? png.write(to: support.appendingPathComponent("pairing-code.png")) }
        }
    }

    func cancelCode() {
        if showingCode != nil { endPairing() }
    }

    private func expire(_ link: PhoneLink, after seconds: TimeInterval) {
        DispatchQueue.main.asyncAfter(deadline: .now() + seconds) { [weak self, weak link] in
            guard let self, let link, self.pairingLink === link else { return }
            self.endPairing()
        }
    }

    private func clearCode() {
        showingCode = nil
        for file in ["pairing-code.txt", "pairing-code.png"] {
            try? FileManager.default.removeItem(at: support.appendingPathComponent(file))
        }
    }

    private func endPairing() {
        invitationID = nil
        pairingLink?.stop()
        pairingLink = nil
        relayUp = false
        clearCode()
    }

    private func log(_ message: String) {
        let line = Data(("\(ISO8601DateFormatter().string(from: Date())) \(message)\n").utf8)
        let file = support.appendingPathComponent("host.log")
        if let h = try? FileHandle(forWritingTo: file) {
            defer { try? h.close() }
            _ = try? h.seekToEnd()
            try? h.write(contentsOf: line)
        } else {
            try? line.write(to: file)
        }
    }
}
