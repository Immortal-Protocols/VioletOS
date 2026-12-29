// Focused SQLite checks using synthetic profiles. No app, provider or network.
import Foundation
import SQLite3

@main
enum ChatDatabaseHost {
    static func main() throws {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? fm.removeItem(at: root) }
        restartDestinations(root.appendingPathComponent("delivery"))
        let store = ChatStore(folder: root)
        let id = store.ensureConversation()
        let url = root.appendingPathComponent("chats/history.sqlite3")
        precondition(store.persistenceError == nil && fm.fileExists(atPath: url.path))
        let mode = try fm.attributesOfItem(atPath: url.path)[.posixPermissions] as? NSNumber
        precondition(mode?.intValue == 0o600)
        var db: OpaquePointer?
        precondition(sqlite3_open_v2(url.path, &db, SQLITE_OPEN_READWRITE, nil) == SQLITE_OK)
        defer { sqlite3_close(db) }
        func sql(_ command: String) {
            precondition(sqlite3_exec(db, command, nil, nil, nil) == SQLITE_OK)
        }
        func count(_ table: String) -> Int {
            var stmt: OpaquePointer?
            defer { sqlite3_finalize(stmt) }
            precondition(sqlite3_prepare_v2(db, "SELECT count(*) FROM \(table)", -1, &stmt, nil) == SQLITE_OK)
            precondition(sqlite3_step(stmt) == SQLITE_ROW)
            return Int(sqlite3_column_int64(stmt, 0))
        }
        let at = Date(timeIntervalSince1970: 100)
        let one = ChatFile.Line(id: "step-1", user: false, text: "Café A\"B %_ 🪐", at: at)
        let two = ChatFile.Line(id: "step-1", user: false, text: "second provider session", at: at)
        let three = ChatFile.Line(id: "request", user: true, text: "third", at: at, via: "phone", mid: "123")
        store.setLines([one], chat: id)
        let stale = ChatStore(folder: root)
        // Fail halfway through a batch and reject rewriting the existing prefix.
        sql("""
            CREATE TRIGGER no_rewrite BEFORE DELETE ON messages WHEN old.position=0
            BEGIN SELECT RAISE(ABORT,'rewrote prefix'); END;
            CREATE TRIGGER refuse BEFORE INSERT ON messages WHEN new.position=2
            BEGIN SELECT RAISE(ABORT,'simulated disk failure'); END;
            """)
        store.setLines([one, two, three], chat: id)
        precondition(store.persistenceError != nil && store.current?.lines == [one])
        precondition(count("messages") == 1 && count("words") == 1)
        precondition(ChatStore(folder: root).current?.lines == [one])
        sql("DROP TRIGGER refuse")
        store.setLines([one, two, three], chat: id)
        precondition(store.persistenceError == nil && count("messages") == 3)
        precondition(store.search("", lineID: "step-1", mayShare: { _ in true }) == [one, two])
        for query in ["CAFE\u{301}", "a\"b", "%_", "🪐", "afé"] {
            precondition(store.search(query, mayShare: { _ in true }) == [one])
        }
        stale.setLines([one, three], chat: id)
        precondition(stale.persistenceError != nil && ChatStore(folder: root).current?.lines == [one, two, three])
        sql("""
            DROP TRIGGER no_rewrite;
            CREATE TRIGGER refuse_rotation BEFORE INSERT ON conversations
            BEGIN SELECT RAISE(ABORT,'simulated disk failure'); END;
            """)
        store.deleteCurrent()
        precondition(store.persistenceError != nil && store.currentID == id && count("messages") == 3)
        precondition(ChatStore(folder: root).search("provider", mayShare: { _ in true }) == [two])
        sql("DROP TRIGGER refuse_rotation")
        store.deleteCurrent()
        precondition(store.persistenceError == nil && store.currentID != id)
        precondition(count("messages") == 0 && count("words") == 0)
        stale.setLines([one, three], chat: id)
        precondition(stale.persistenceError != nil && count("messages") == 0)
        print("PASS incremental inserts, rollback, stale writers, literal search and clear")

        let bad = root.appendingPathComponent("bad")
        let folder = bad.appendingPathComponent("chats")
        try fm.createDirectory(at: folder, withIntermediateDirectories: true)
        let state = folder.appendingPathComponent("state.json")
        let source = folder.appendingPathComponent(id + ".json")
        try Data(#"{"version":1,"conversation":"\#(id)","current":"\#(id)"}"#.utf8).write(to: state)
        let broken = Data("{bad".utf8)
        try broken.write(to: source)
        precondition(ChatStore(folder: bad).persistenceError != nil)
        let retained = try Data(contentsOf: source)
        precondition(retained == broken && fm.fileExists(atPath: state.path))
        let file = ChatFile(id: id, started: at, updated: at, lines: [one, two])
        try ChatStore.coder().0.encode(file).write(to: source)
        let migrated = ChatStore(folder: bad)
        precondition(migrated.current == file && migrated.persistenceError == nil)
        precondition(!fm.fileExists(atPath: source.path) && !fm.fileExists(atPath: state.path))
        let linkRoot = root.appendingPathComponent("links")
        let links = linkRoot.appendingPathComponent("chats")
        try fm.createDirectory(at: links, withIntermediateDirectories: true)
        try fm.createSymbolicLink(at: links.appendingPathComponent("history.sqlite3"), withDestinationURL: url)
        precondition(ChatStore(folder: linkRoot).persistenceError != nil)
        print("PASS malformed migration preserved, retry succeeded, database symlink refused")
    }

    static func restartDestinations(_ folder: URL) {
        typealias D = BuildPlace.ProposalDestination
        let initial = BuildPlace.Facts(handset: "one", alsoHandset: true, autoApps: true, previewKey: "sim")
        let mac = D(saved: "mac", via: "mac", from: nil, facts: initial)!
        let phone = D(saved: "one", via: "phone", from: "one", facts: initial)!
        let preview = D(saved: "mac", via: "phone", from: "sim", facts: initial)!
        let at = Date()
        do {
            let db = ChatStore(folder: folder)
            let id = db.ensureConversation()
            db.setLines([.init(id: "q", user: true, text: "edit", at: at),
                         .init(id: "a", user: false, text: "review", at: at, proposalContext: [
                            "acceptedBuild": "legacy", "turn": "q", "localProposal": "true", "owner": id, "asker": "mac"
                         ])], chat: id)
            db.setCards([
                .init(id: "waiting", title: "App", stage: "installed", preview: .installed, handset: .waiting,
                      at: at, reviewed: mac, needsReview: false),
                .init(id: "held", title: "App", stage: "installed", preview: .installed,
                      at: at, reviewed: mac, needsReview: true),
                .init(id: "phone", title: "App", stage: "waiting", asked: "one", at: at, reviewed: phone, needsReview: false),
                .init(id: "preview", title: "App", stage: "waiting", at: at, reviewed: preview, needsReview: false),
                .init(id: "legacy", title: "App", stage: "waiting", handset: .waiting, at: at),
                .init(id: "ordinary", title: "App", stage: "waiting", at: at)
            ], chat: id)
            precondition(db.persistenceError == nil)
        }
        let file = ChatStore(folder: folder).current!
        let reviews = file.cards.map { file.deliveryReview(for: $0) }
        var facts = initial
        facts.autoApps = false
        precondition(!reviews[0].held && reviews[0].destination?.refreshed(facts) == mac)
        facts.alsoHandset = false
        precondition(reviews[0].destination?.refreshed(facts)?.label == "Preview" && reviews[0].destination == mac)
        precondition(reviews[1].held && reviews[1].destination == mac)
        facts.handset = "two"
        facts.previewKey = "changed"
        precondition(reviews[2].destination == phone && phone.refreshed(facts) == nil)
        precondition(reviews[3].destination == preview && preview.refreshed(facts) == nil)
        precondition(reviews[4].held && reviews[4].destination?.refreshed(initial) == mac)
        precondition(!reviews[5].held && reviews[5].destination == nil)
        print("PASS destination review after SQLite reopen, including held and legacy proposals")
    }
}
