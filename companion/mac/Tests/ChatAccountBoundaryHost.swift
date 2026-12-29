// Synthetic owner changes. No provider, device, or user preference files.
import Foundation
import SQLite3

private final class AccountDefaults: UserDefaults {
    private var values: [String: Any] = [:]
    override func data(forKey key: String) -> Data? { values[key] as? Data }
    override func string(forKey key: String) -> String? { values[key] as? String }
    override func set(_ value: Any?, forKey key: String) { values[key] = value }
}

@main enum ChatAccountBoundaryHost {
    static func main() throws {
        for provider in [ModelProvider.codex, .antigravity, .claude] {
            try check(provider, clearFirst: false)
            try check(provider, clearFirst: true)
        }
    }

    static func check(_ provider: ModelProvider, clearFirst: Bool) throws {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? fm.removeItem(at: root) }
        let defaults = AccountDefaults()
        let choices = ModelChoices(defaults: defaults)
        func signIn(_ person: String) {
            let user = ChatGPTAccount(email: person + "@example.invalid", workspace: nil)
            switch provider {
            case .codex: choices.signedIn(user, client: nil)
            case .claude: choices.claudeSignedIn(user, client: nil)
            default: choices.antigravitySignedIn(user, client: nil)
            }
        }
        signIn("first")
        let store = ChatStore(folder: root)
        let first = store.ensureConversation()
        let at = Date(timeIntervalSince1970: 100)
        let card = ChatFile.Card(id: "owner", title: "private", stage: "waiting", at: at)
        store.setLines([ChatFile.Line(id: "first", user: true, text: "private", at: at)], chat: first)
        store.setCards([card], chat: first)
        let general = store.folder(of: first)!.appendingPathComponent("General")
        try fm.createDirectory(at: general, withIntermediateDirectories: true)
        try Data("private".utf8).write(to: general.appendingPathComponent("test"))
        if clearFirst {
            store.deleteCurrent()
            precondition(store.current?.lines == [] && store.current?.cards == [card])
            precondition(store.current?.generalOwnerID == first)
        }
        let old = store.ensureConversation()
        signIn("second")
        precondition(choices.decision(provider).needsNewChat)
        let beforeRotation = ChatStore(folder: root, switchingAccount: choices.anyCloudAccountChanged)
        precondition(beforeRotation.current == nil && beforeRotation.newestFirst.isEmpty)

        var db: OpaquePointer?
        precondition(sqlite3_open(root.appendingPathComponent("chats/history.sqlite3").path, &db) == SQLITE_OK)
        defer { sqlite3_close(db) }
        func exec(_ sql: String) { precondition(sqlite3_exec(db, sql, nil, nil, nil) == SQLITE_OK) }
        exec("CREATE TRIGGER fail BEFORE INSERT ON conversations BEGIN SELECT RAISE(ABORT,'full'); END;")
        func recover(_ store: ChatStore, _ choices: ModelChoices) -> Bool {
            choices.switchAccount {
                let id = store.beginAccountBoundary()
                return ChatStore.validID(id) && !store.accountSwitchPending && store.persistenceError == nil
            }
        }
        precondition(!recover(store, choices))
        precondition(store.current == nil && store.file(old) == nil && store.newestFirst.isEmpty)
        precondition(choices.anyCloudAccountChanged && !choices.decision(provider).canSend)
        store.deleteCurrent()
        precondition(!ChatStore.validID(store.ensureConversation()))
        let reopened = ChatStore(folder: root)
        let again = ModelChoices(defaults: defaults)
        precondition(reopened.current == nil && reopened.accountSwitchPending && reopened.persistenceError != nil)
        precondition(reopened.search("private", mayShare: { _ in true }).isEmpty)
        precondition(!recover(reopened, again) && !again.decision(provider).canSend)
        exec("DROP TRIGGER fail")
        precondition(recover(reopened, again))
        let current = reopened.current!
        precondition(current.id != old && current.id != first && current.generalOwnerID == nil)
        precondition(current.lines.isEmpty && current.cards.isEmpty && current.memory == nil)
        precondition(fm.fileExists(atPath: general.path) && reopened.folder(of: current.id) != store.folder(of: first))
        precondition(again.decision(provider).canSend && !again.mayShare(at, provider: provider))
        let final = ChatStore(folder: root)
        precondition(final.currentID == current.id && final.persistenceError == nil && final.file(old) == nil)
        precondition(!ModelChoices(defaults: defaults).anyCloudAccountChanged)
        print("PASS", provider, clearFirst ? "cleared" : "nonempty", "rollback, reopen, retry, owner isolation")
    }
}
