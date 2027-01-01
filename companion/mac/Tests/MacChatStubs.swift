// What MacChat.swift and VoiceChat.swift name from the rest of the app, as far as MacChatHost needs it. The host's
// choices and folders are real; what builds, draws, listens or opens a browser does nothing.
import Combine
import Foundation

/// Defaults kept in memory: a suite would leave a file in the person's Preferences.
final class MemoryDefaults: UserDefaults {
    private var kept: [String: Any] = [:]
    override func object(forKey key: String) -> Any? { kept[key] }
    override func data(forKey key: String) -> Data? { kept[key] as? Data }
    override func string(forKey key: String) -> String? { kept[key] as? String }
    override func set(_ value: Any?, forKey key: String) { kept[key] = value }
    override func removeObject(forKey key: String) { kept[key] = nil }
}

final class AppDelegate {
    struct Phone {
        let key: String
        var isEmulator: Bool = false
    }
    struct Tenant { let workspace: URL? }
    final class Onboarding { func connectedChatGPT() {}; var tooSmallForLocal: Bool { false } }
    struct Services {
        let builds = HostJobQueue()
        func warm(repo: URL, template: URL, log: URL) async -> Bool {
            let fm = FileManager.default
            let inputs = ["build": "fixture", "pylib/violet.py": "# fixture", "Cargo.toml": "[workspace]",
                          "apps/example/src/main.rs": "fn main() {}"]
            do {
                for (path, content) in inputs {
                    let file = template.appendingPathComponent(path)
                    try fm.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
                    if !fm.fileExists(atPath: file.path) { try Data(content.utf8).write(to: file) }
                }
                return true
            } catch { return false }
        }
    }
    /// a send to a phone that is still open, and the file it installs
    struct Promotion { let artifactPath: String? }
    final class Promotions {
        var activePromotions: [Promotion] = []
        func reconcilePairedInstall(_ first: PromotionService.InstallEvidence, _ second: PromotionService.InstallEvidence,
                                    phoneKey: String?) -> Bool { false }
    }
    let physicalPhone: Phone? = nil
    struct Twin { func retryPendingSyncIfClean() {} }
    let phoneTwinSync = Twin()
    let promotionService = Promotions()

    static let shared = AppDelegate()
    static var home = URL(fileURLWithPath: "/nonexistent")

    var isLocalOnlyMode = false
    var macLocalChatGate = MacLocalChatGate.composer(install: nil, inkling: .ready)
    let modelChoices = ModelChoices(defaults: MemoryDefaults())
    let onboarding = Onboarding()
    let buildServices = Services()
    let tenants: [String: Tenant] = [:]
    var codexHome: URL { Self.home }
    var support: URL { Self.home }
    var repo: URL { Self.home }
    /// (not there: a build's folder is made empty, not copied from the folder it lies in)
    var workspaceTemplate: URL { Self.home.appendingPathComponent("template") }
    var effectiveLocalRepo: URL? { nil }
    var shownPhone: Phone? { nil }
    var emulatorTenant: Tenant? = nil
    var emulatorPhone: Phone? { nil }
    func log(_ line: String) {}
    func chatGPTConnected(_ account: ChatGPTAccount, client: String?) { modelChoices.signedIn(account, client: client) }
    func chatGPTDidSignOut() {}
    func chatGPTDidSignIn(home: URL) {}
    func antigravityConnected(_ account: ChatGPTAccount, client: String?) { modelChoices.antigravitySignedIn(account, client: client) }
    func antigravityDidSignOut() {}
    func antigravityDidSignIn() {}
    func claudeConnected(_ account: ChatGPTAccount, client: String?) { modelChoices.claudeSignedIn(account, client: client) }
    func claudeDidSignOut() {}
    func claudeDidSignIn() {}
}

enum AppAPISessionBinding: Equatable, Sendable {
    case preview(sessionID: UInt32)
    case physical(phoneKey: String, linkEpoch: UInt64)
    case unavailable(errorCode: String)
}
enum AppAPIWire {
    static let defaultTimeoutNs: UInt64 = 10_000_000_000
}
struct CapabilityExecutionContext {
    enum Caller { case macChat }
    var caller: Caller
    var supportDirectory: URL
    var activeWorkspace: URL?
    var localRepo: URL?
    var activePhoneKey: String?
    var isEmulatorTarget: Bool
    var screenshotDirectory: URL?
    var ownFolders: [URL] = []
    var verifyProjectInstall = false
    var appAPISession: AppAPISessionBinding? = nil
    var appAPIDeadlineUptimeNs: UInt64? = nil
}
final class Emulator {
    final class Coordinator {
        var installReply: [String: Any] = [:]
        func executeCodexTool(name: String, arguments: [String: Any], context: CapabilityExecutionContext) async -> [String: Any] {
            name == "emulator_apps_install" && context.verifyProjectInstall ? installReply : [:]
        }
    }
    static let shared = Emulator()
    let coordinator = Coordinator()
    var osWorkspaceURL: URL? { nil }
    var supportDirectory: URL { AppDelegate.home }
    static func captureAppAPISession(isEmulatorTarget: Bool, activePhoneKey: String?) -> AppAPISessionBinding {
        .unavailable(errorCode: isEmulatorTarget ? "unavailable" : "offline")
    }
}
final class HermeticToolchain {
    struct Workspace { func ensureSeeded() throws {} }
    static let shared = HermeticToolchain()
    let osWorkspace = Workspace()
    struct Location { let url: URL }
    func discover(support: URL) -> Location? { nil }
}
enum CapabilityCatalog { enum Audience { case macChat }; static func codexTools(for: Audience) -> [[String: Any]] { [] } }
enum CapabilityPathValidator { static func validateAppName(_ name: String) throws -> String { name } }
enum AgentSetupTool { static func withoutChariot(_ e: [String: String]) -> [String: String] { e } }
enum ChatGPTFixture { case signedOut, signedIn, succeeds, cancels, fails, missing
    static func from(_ e: [String: String]) -> ChatGPTFixture? { nil }
}
enum MacAppBuild {
    struct Built { var ok = false; var path: String?; var error = ""; var couldNotRun = false; var failure: BuildFailure? = nil }
    /// what the check on this Mac answers next
    static var next = Built()
    /// what the check on this Mac says of an app (what was set to come next, until a test says otherwise)
    static var result: (_ name: String, _ folder: URL) -> Built = { _, _ in next }
    static func run(_ name: String, in folder: URL, chatGPT: Bool = false) async -> Built {
        var built = result(name, folder)
        if built.ok, let path = built.path, let bytes = try? Data(contentsOf: URL(fileURLWithPath: path)) {
            let target = folder.appendingPathComponent("target/test-artifact/" + name)
            try? FileManager.default.createDirectory(at: target.deletingLastPathComponent(), withIntermediateDirectories: true)
            try? bytes.write(to: target)
            built.path = target.path
        }
        return built
    }
}
enum AppBuildDeployPipeline {
    struct Synced { let binaryURL: URL }
    static func syncBuiltAppToWorkspace(name: String, from: URL, to: URL, builtBinaryURL: URL?) async throws -> Synced { Synced(binaryURL: from) }
}
struct BuildCardState {
    var sourceWorkspace: URL? = nil
    enum Status { case queued, running, done, failed, stopped }
    var title: String, status: Status, position: Double, detail: String, steps: [String]
    var seconds: Double?, started: Date?, canStop = false, retryLabel: String?
    var code: String?, installed = true, appName: String?, file: URL?, deviceID: String?
    var macPlan = false, waitsToInstall = false, superseded = false, previewOnly = false
    var earlier: [String] = []
    var chat: String?, place = "", placeKeys: [String] = []
}
struct ConversationItem {
    enum Kind {
        case message(user: Bool, text: String, linkURL: String?, linkLabel: String?)
        case build(BuildCardState), proposal(title: String, brief: String), plan([String])
    }
    let id: String, at: Date, kind: Kind
    var destination: BuildPlace.ProposalDestination? = nil
    var saidAt: Date? = nil
}

/// Ears without a microphone.
final class Dictation: ObservableObject {
    @Published var listening = false
    @Published var text = ""
    @Published var level: Double = 0
    @Published var problem: String?
    func start() { text = ""; listening = true }
    func cancel() { text = ""; listening = false }
    func pretend(_ said: String) { text = said }
}

// The real installer and draft queue are exercised by PromotionServiceHost.
struct StagedPromotion: Sendable {
    let id: String
    let revision, localSeq: Int
    let artifactPath: String?
    let targetName: String
}
enum PromotionService {
    struct AppInstallConfirmation: Sendable {
        let id: String
        let revision: Int
        let localSeq: Int
        let name: String
        let phoneKey: String
        let artifactPath: String
        let bytes: Int
        let sha256: String
        var chatOffer: InstallEvidence.Identity?
    }
    struct InstallEvidence: Sendable {
        @TaskLocal static var current: InstallEvidence?
        struct Identity: Sendable { let card, attempt, owner, project, revision, package, phone: String }
        let identity: Identity
        init(_ identity: Identity) { self.identity = identity }
    }
    static func stripVMF1Envelope(_ data: Data) -> (program: Data, manifest: String?) {
        guard data.count >= 6, data.suffix(4) == Data("VMF1".utf8) else { return (data, nil) }
        let offset = data.count - 6
        let length = Int(data[offset]) | (Int(data[offset + 1]) << 8)
        guard length <= offset, let text = String(data: data[(offset - length)..<offset], encoding: .utf8) else { return (data, nil) }
        return (Data(data[..<(offset - length)]), text)
    }
}
