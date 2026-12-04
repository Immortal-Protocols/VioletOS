// The Mac identity, pairing room and shared services live for the lifetime of the app.
// Session callbacks always belong to the AgentModel created for that public key.
import CryptoKit
import Foundation
import SwiftUI

final class HostModel: ObservableObject {
    @Published private(set) var tenants: [String: AgentModel] = [:]
    @Published private(set) var saved: Saved
    @Published var scanning = false
    @Published private(set) var showingCode: String?
    @Published private(set) var relayUp = false
    @Published private(set) var issue: String?

    let support: URL
    let repo: URL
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
        let path = Bundle.main.object(forInfoDictionaryKey: "VioletRepoPath") as? String ?? ""
        let built = URL(fileURLWithPath: env["VIOLET_REPO"] ?? path).standardizedFileURL
        repo = fm.fileExists(atPath: built.appendingPathComponent("tools/agent_build.py").path)
            ? built : fm.homeDirectoryForCurrentUser.appendingPathComponent("VioletOS")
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
            _ = await buildServices.warm(repo: repo, log: support.appendingPathComponent("workspace-setup.log"))
        }
        for p in saved.phones { attach(p) }
        let key = ProcessInfo.processInfo.environment["VIOLET_SHIELD_KEY"].map { URL(fileURLWithPath: $0) }
            ?? repo.appendingPathComponent("build/shield/companion-signing.pem")
        Shield.shared.start(emulatorKey: key, dataDirectory: support.appendingPathComponent("phones/emulator-socks/shield"))
        local = LocalCompanion(repo: repo, invitation: { [weak self] in self?.inviteEmulator() }) { [weak self] port in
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
        }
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
