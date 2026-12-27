// Real MacChat restoration/handOff only. No start/signIn/send/build or subprocess runner.
import Foundation

@main @MainActor enum MacTaskRestartHost {
    static var checks = 0
    static func check(_ value: @autoclosure () -> Bool, _ why: String) { checks += 1; precondition(value(), why) }
    static func settle() { RunLoop.main.run(until: Date().addingTimeInterval(0.05)) }
    @MainActor final class Installer {
        var calls = 0
        var callbacks: [(Bool, String) -> Void] = []
        var action: MacChat.Installer { { [self] _, _, _, _, proof, done in precondition(proof != nil); calls += 1; callbacks.append(done) } }
        func answer(_ ok: Bool) { let done = callbacks.removeFirst(); done(ok, ok ? "" : "uncertain failure"); settle() }
    }
    static func fixture(_ root: URL, midInstall: Bool, handset: Bool = false) throws -> (ChatStore, MacChat, String, String) {
        let fm = FileManager.default; try fm.createDirectory(at: root, withIntermediateDirectories: true)
        let store = ChatStore(folder: root.appendingPathComponent("chats"))
        let owner = store.newChat(), id = UUID().uuidString
        let folder = root.appendingPathComponent("mac-builds/fixture")
        try fm.createDirectory(at: folder, withIntermediateDirectories: true)
        let binary = folder.appendingPathComponent("artifact"); try Data("fixture".utf8).write(to: binary)
        let history = BuildCardHistory(support: root, workspace: root.appendingPathComponent("mac-builds"),
                                       gitExecutable: URL(fileURLWithPath: "/usr/bin/git"))
        let source = BuildCardSource(language: .python, package: "counter")
        let buildID = UUID(uuidString: id)!
        _ = try history.prepare(buildID: buildID, title: "Counter", proposedPackage: "counter", language: .python)
        try source.write("count = 1", title: "Counter", caps: [], in: folder)
        let receipt = try history.record(buildID: buildID, title: "Counter", snapshot: BuildCardHistory.capture(source, in: folder),
                                         artifact: binary, toolchain: "fixture")
        let build = TaskLifecycle.Record(id: id + ":build", attemptID: id, kind: .build, owner: owner, provider: "chatgpt", model: "captured-model", projectID: receipt.projectID.uuidString, revision: receipt.checkpoint, target: "mac", status: .completed, nextStep: .none)
        let install = TaskLifecycle.Record(id: id + ":install", attemptID: id, kind: .install, owner: owner, provider: "chatgpt", model: "captured-model", projectID: receipt.projectID.uuidString, revision: receipt.checkpoint, target: handset ? "phone-a" : "preview", dependency: build.id, status: midInstall ? .running : .waiting, nextStep: .wait)
        var card = ChatFile.Card(id: id, title: "Counter", name: "counter", stage: midInstall ? "installing" : "waiting", at: Date(), folder: folder.path, built: binary.path)
        card.preview = handset ? .installed : (midInstall ? .installing : .waiting)
        card.handset = handset ? .installing : .none; card.tasks = [build, install]
        store.setCards([card], chat: owner)
        let reopened = ChatStore(folder: root.appendingPathComponent("chats"))
        let chat = MacChat(codexHome: root.appendingPathComponent("no-auth"), workspace: root.appendingPathComponent("workspace"), builds: root.appendingPathComponent("mac-builds"), store: reopened)
        chat.buildHistoryOverride = history
        return (reopened, chat, owner, id)
    }
    static func main() throws {
        guard CommandLine.arguments.count == 2, CommandLine.arguments[1] == "--fixture-only" else { exit(64) }
        let root = FileManager.default.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent("MacTaskRestart-" + UUID().uuidString)
        AppDelegate.home = root
        defer { try? FileManager.default.removeItem(at: root) }
        let (a, interrupted, owner, id) = try fixture(root.appendingPathComponent("uncertain"), midInstall: true)
        let noReplay = Installer(); interrupted.handOff(noReplay.action)
        check(noReplay.calls == 0, "restart must not resend mid-transfer")
        let saved = a.file(owner)!.cards.first { $0.id == id }!
        check(saved.tasks!.last!.status == .interrupted && saved.tasks!.last!.nextStep == .reconcile, "persist uncertainty")
        let missingRoot = root.appendingPathComponent("missing")
        let (missingStore, missing, missingOwner, missingID) = try fixture(missingRoot, midInstall: false)
        try FileManager.default.removeItem(at: missingRoot.appendingPathComponent("project-history/builds/" + missingID.lowercased() + ".json"))
        missing.handOff(noReplay.action)
        settle()
        check(noReplay.calls == 0 && missingStore.file(missingOwner)?.cards.first?.tasks?.last?.status == .failed,
              "a missing build receipt stops delivery before any installer call")
        let (b, waiting, chatID, cardID) = try fixture(root.appendingPathComponent("waiting"), midInstall: false)
        let delivery = Installer(); waiting.handOff(delivery.action); waiting.handOff(delivery.action)
        check(delivery.calls == 1, "waiting install dispatches once across repeated handOff")
        check(b.file(chatID)!.cards[0].tasks!.last!.status == .running, "persist running before installer callback")
        delivery.answer(true); waiting.handOff(delivery.action)
        check(delivery.calls == 1, "successful callback cannot cause duplicate install")
        check(b.file(chatID)!.cards[0].tasks!.last!.status == .completed, "callback persists completion")
        check(b.file(chatID)!.cards[0].id == cardID, "delivery retains card identity")
        let (c, retry, retryOwner, retryID) = try fixture(root.appendingPathComponent("handset"), midInstall: true, handset: true)
        let phone = Installer()
        retry.places = .init(facts: { _ in .init(handset: "phone-a", alsoHandset: true, autoApps: true) }, isHandset: { _ in true }, preview: { nil }, handset: { _ in phone.action }, handsetCard: { _ in phone.action }, previewWait: { "" }, always: {}, handsetPaired: { true }, localWorkspace: { nil }, localBuild: { _, _ in nil })
        retry.alsoOnHandset(retryID, always: false)
        check(phone.calls == 0, "manual retry cannot bypass unknown outcome")
        check(retry.reconcileInstallNotInstalled(cardID: retryID, attemptID: retryID, target: "phone-a", revision: c.file(retryOwner)!.cards[0].tasks![0].revision!), "accept exact negative evidence")
        retry.alsoOnHandset(retryID, always: false); retry.alsoOnHandset(retryID, always: false)
        check(phone.calls == 1, "known negative permits one explicit delivery retry")
        let task = c.file(retryOwner)!.cards[0].tasks!.first { $0.kind == .install && $0.target == "phone-a" }!
        check(task.attemptID != retryID && task.dependencyAttemptID == retryID, "new delivery attempt depends on original build")
        phone.answer(true)
        check(c.file(retryOwner)!.cards[0].tasks!.first { $0.kind == .install && $0.target == "phone-a" }!.status == .completed, "retry callback completes delivery task")
        print("MacTaskRestartHost: \(checks) checks passed")
    }
}
