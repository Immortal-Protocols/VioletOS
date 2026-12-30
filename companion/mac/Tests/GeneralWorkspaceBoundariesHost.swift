// Compile with AgentIsolation, BuildPlace, TaskLifecycle, ChatDatabase, UnifiedChatStore, ChatLock and ProjectCatalog.
// No model, app process, or real account.
import Foundation

@main
enum GeneralWorkspaceBoundariesHost {
    private struct Failure: Error { let reason: String }

    private static func check(_ condition: @autoclosure () throws -> Bool, _ reason: String) throws {
        if try !condition() { throw Failure(reason: reason) }
    }

    static func main() {
        do { try run() }
        catch { fputs("GeneralWorkspaceBoundariesHost failed: \(error)\n", stderr); exit(1) }
    }

    private static func run() throws {
        let fm = FileManager.default
        let root = URL(fileURLWithPath: ChatLock.real(fm.temporaryDirectory)).appendingPathComponent(UUID().uuidString)
        try fm.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: root) }
        let support = root.appendingPathComponent("Violet")
        let store = ChatStore(folder: support)
        if let error = store.persistenceError { throw Failure(reason: error) }
        let id = store.ensureConversation()
        store.setModel(ChatModelPick(kind: "codex"))
        let question = ChatFile.Line(id: "question", user: true, text: "What is 7 + 4?", at: Date())
        store.setLines([question], chat: id)
        try check(store.current?.cards.isEmpty == true, "plain chat created a task")
        let records = try fm.subpathsOfDirectory(atPath: support.path)
        let metadata = ["chats", "chats/state.json", "chats/\(id).json", "chats/history.sqlite3",
                        "chats/history.sqlite3-wal", "chats/history.sqlite3-shm"]
        try check(Set(records).isSubset(of: metadata), "plain chat created loose files or projects: \(records)")

        let original = root.appendingPathComponent("holiday.jpg")
        let bytes = Data([0xff, 0xd8, 0x00, 0x7f, 0xff, 0xd9])
        try bytes.write(to: original)
        let folders = ChatFolders(chat: store.folder(of: id)!, work: nil)
        let files = ChatFiles(folder: folders.attachments)
        let copies = try folders.generalFiles.share([original], staging: files).get()
        try check(copies.count == 1, "expected one owner-selected file")
        let copy = copies[0]
        let shared = ChatFile.Line(id: "photo", user: true, text: "Christmas Radio\n- \(copy.path)", at: Date())
        store.setLines([question, shared], chat: id)
        try check(copy != original && Data(contentsOf: copy) == bytes, "sharing must copy the selected bytes")
        for kind in ["local", "antigravity", "claude", "codex"] {
            store.setModel(ChatModelPick(kind: kind))
            let reopened = ChatStore(folder: support)
            if let error = store.persistenceError ?? reopened.persistenceError { throw Failure(reason: error) }
            try check(reopened.currentModel?.kind == kind, "failed to restore \(kind)")
            try check(reopened.currentID == id, "model changed the conversation")
            try check(reopened.newestFirst.count == 1 && reopened.current?.cards.isEmpty == true,
                      "a model switch or file share created a chat or task")
            let current = ChatFolders(chat: reopened.folder(of: id)!, work: nil)
            try check(Data(contentsOf: current.general.appendingPathComponent(copy.lastPathComponent)) == bytes,
                      "lost the General original on \(kind)")
            let restored = ChatFiles(folder: current.attachments)
            let names = restored.named(in: reopened.current?.lines.last?.text ?? "")
            try check(names == [copy] && Data(contentsOf: names[0]) == bytes, "lost attachment on \(kind)")
        }

        let work = root.appendingPathComponent("projects")
        let project = work.appendingPathComponent("radio")
        try fm.createDirectory(at: project, withIntermediateDirectories: true)
        let catalog = try ProjectCatalog(file: root.appendingPathComponent("catalog.json"), workspaceRoot: work)
        let radio = try catalog.create(title: "Christmas Radio", sourceFolder: project)
        let build = TaskLifecycle.Record(id: "radio-build", attemptID: "attempt-1", kind: .build,
                                         owner: id, provider: "codex", projectID: radio.id.uuidString,
                                         revision: "fixture-revision", target: "preview-fixture",
                                         status: .running, nextStep: .wait, updated: Date(timeIntervalSince1970: 1_800_000_000))
        let card = ChatFile.Card(id: "radio-card", title: radio.title, stage: "building",
                                 at: Date(), tasks: [build])
        store.setCards([card], chat: id)
        store.setModel(ChatModelPick(kind: "claude"))
        let switched = ChatStore(folder: support)
        try check(switched.currentModel?.kind == "claude" && switched.current?.cards.count == 1 &&
                  switched.current?.cards.first?.tasks == [build], "model switch reassigned the running build")
        let owner = switched.current!.generalOwnerID ?? switched.current!.id
        let assets = ChatFolders(chat: switched.folder(of: owner)!, work: nil).generalFiles
        let request = ["action": "copy", "name": copy.lastPathComponent, "projectID": radio.id.uuidString]
        _ = try assets.perform(request) { name, selected in
            let destination = try catalog.edit(id: selected)
            return try assets.copyAsset(named: name, to: [destination.sourceFolder], within: work)
        }
        try check(Data(contentsOf: project.appendingPathComponent("assets/holiday.jpg")) == bytes,
                  "file shared on the first model was unavailable after the switch")

        let foreign = root.appendingPathComponent("unshared.txt")
        try Data("private".utf8).write(to: foreign)
        try check(files.named(in: "- \(foreign.path)").isEmpty, "a path in prose became a file grant")
        try check(store.search("", lineID: shared.id, mayShare: { _ in false }).isEmpty,
                  "an exact message ID bypassed the account filter")

        let general = folders.general.appendingPathComponent(copy.lastPathComponent)
        store.deleteCurrent()
        store.deleteCurrent()
        let cleared = ChatStore(folder: support)
        try check(cleared.current?.generalOwnerID == id && cleared.currentID != id,
                  "clearing chat twice lost General ownership")
        try check(cleared.current?.lines.isEmpty == true && Data(contentsOf: general) == bytes,
                  "clearing chat lost the General original")
        let marker = ChatFile.Line(id: "owner-only", user: true, text: "owner only", at: Date())
        cleared.setLines([marker], chat: cleared.ensureConversation())
        let next = cleared.beginAccountBoundary()
        let newOwner = ChatStore(folder: support)
        try check(newOwner.currentID == next && (newOwner.current?.generalOwnerID ?? next) == next,
                  "reopening the second account restored the first owner's General folder")
        let other = ChatFolders(chat: newOwner.folder(of: next)!, work: nil)
        let otherFiles = ChatFiles(folder: other.attachments)
        try check(!fm.fileExists(atPath: other.general.path), "new account inherited General files")
        try check(!fm.fileExists(atPath: folders.general.deletingLastPathComponent().appendingPathComponent("Shared").path),
                  "unexpected separate Shared folder")
        try check(newOwner.current?.cards.isEmpty == true, "previous account's build crossed the boundary")
        try check(next != id && newOwner.search("", lineID: marker.id, mayShare: { _ in true }).isEmpty,
                  "new account found the old message")
        try check(otherFiles.named(in: shared.text).isEmpty, "old attachment path was accepted by new account")
        let closed = [support, support.appendingPathComponent("chats")]
        let lock = ChatLock.chat(other, closed: closed, temp: root.path, developer: [])
        try check(lock.roots == [ChatLock.real(other.scratch)], "new account acquired additional workspace roots")
        try check(closed.allSatisfy { lock.rules[ChatLock.real($0)] == "deny" }, "support files must stay closed")
        try check(lock.rules[ChatLock.real(other.attachments)] == "read", "new account attachments must be read-only")
        let grants = lock.rules.filter { $0.key.hasPrefix(root.path + "/") && $0.value != "deny" }
        try check(grants == [ChatLock.real(other.scratch): "write", ChatLock.real(other.attachments): "read",
                             ChatLock.real(other.screenshots): "read"], "file sharing widened chat grants: \(grants)")
        let nextCopy = try otherFiles.add([foreign]).get()
        try check(nextCopy.count == 1 && nextCopy[0] != foreign, "new account cannot share its own file")
        try check(files.named(in: "- \(nextCopy[0].path)").isEmpty, "new account attachment leaked to first account")
        try check(Data(contentsOf: original) == bytes && Data(contentsOf: general) == bytes, "account switch changed files")
        print("GeneralWorkspaceBoundariesHost: ok")
    }
}
