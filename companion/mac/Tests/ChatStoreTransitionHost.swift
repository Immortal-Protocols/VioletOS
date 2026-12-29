// Compile with AgentIsolation.swift, BuildPlace.swift, UnifiedChatStore.swift,
// PhoneChats.swift and the chat persistence implementation. Uses only temporary profiles.
import Foundation

@main enum ChatStoreTransitionHost {
    struct Failure: Error { let check: String }
    static let timeline = "aa000000-0000-4000-8000-000000000001"
    static let hidden = "bb000000-0000-4000-8000-000000000002"
    static let mid = "00112233445566778899aabbccddeeff"
    static let firstCard = "cc000000-0000-4000-8000-000000000003"
    static let retryCard = "dd000000-0000-4000-8000-000000000004"
    static let at = Date(timeIntervalSince1970: 1_800_000_000.25)

    static func check(_ condition: Bool, _ message: String) throws {
        if !condition { throw Failure(check: message) }
    }

    // Frozen v1 JSON, independent of the encoder in the store under test.
    static func seed(_ root: URL) throws {
        let folder = root.appendingPathComponent("chats")
        try FileManager.default.createDirectory(at: folder.appendingPathComponent(timeline), withIntermediateDirectories: true)
        func put(_ name: String, _ value: String) throws {
            try Data(value.utf8).write(to: folder.appendingPathComponent(name), options: .withoutOverwriting)
        }
        try put("state.json", """
        {"version":1,"conversation":"\(timeline)","current":"\(timeline)","lastModel":{"kind":"local"},"earlier":true}
        """)
        try put(hidden + ".json", """
        {"version":1,"id":"\(hidden)","title":"Older","titled":true,"started":10,"updated":11,
         "lines":[{"id":"archived","user":true,"text":"hidden-topic","at":11,"via":"mac"}],"cards":[],"cardsRev":0}
        """)
        try put(timeline + ".json", """
        {"version":1,"id":"\(timeline)","title":"Violet","titled":true,"started":100,"updated":1800000001,
         "model":{"kind":"chatgpt","model":"fixture","effort":"medium"},"mission":"mission-A",
         "lines":[{"id":"old","user":true,"text":"orbit private","at":1800000000.25,"via":"voice","saidAt":99},
                  {"id":"typed","user":true,"text":"Orbit 🪐 blue","at":1800000000.25,"via":"phone","from":"fixture-phone","mid":"\(mid)"},
                  {"id":"reply","user":false,"text":"Ready","at":1800000000.25,"via":"mac","proposal":"Counter","brief":"Three","plan":["one","two"]}],
         "cards":[{"id":"\(firstCard)","title":"Counter","name":"counter","stage":"failed","asked":"fixture-phone",
                   "mission":false,"system":false,"preview":"failed","handset":"none","words":"Try again","at":1800000000.25,
                   "folder":"fixture-folder","built":"fixture-output","brief":"Count"}],"cardsRev":7}
        """)
        try put(timeline + "/project.txt", "synthetic source")
    }

    static func open(_ root: URL) throws -> ChatStore {
        let store = ChatStore(folder: root)
        try check(store.persistenceError == nil, "opening profile failed")
        return store
    }

    static func verdict(_ store: ChatStore) throws -> PhoneChats.Verdict {
        guard let id = store.currentID,
              let say = PhoneChats.Say(["id": id, "mid": mid, "text": "Orbit 🪐 blue"]) else {
            throw Failure(check: "no current conversation")
        }
        return PhoneChats.check(say, chat: store.current, current: id, refusal: nil, busy: false)
    }

    static func main() throws {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent(UUID().uuidString)
        try fm.createDirectory(at: root, withIntermediateDirectories: false)
        defer { try? fm.removeItem(at: root) }
        // An untouched one-chat profile had state.json but no transcript file.
        let empty = root.appendingPathComponent("no-first-message")
        let folder = empty.appendingPathComponent("chats")
        try fm.createDirectory(at: folder, withIntermediateDirectories: true)
        let state = #"{"version":1,"conversation":"\#(timeline)","current":"\#(timeline)","lastModel":{"kind":"local"}}"#
        try Data(state.utf8).write(to: folder.appendingPathComponent("state.json"))
        for _ in 0..<2 {
            let store = try open(empty)
            try check(store.currentID == timeline && store.currentModel == .local && store.current?.lines.isEmpty == true,
                      "conversation without a first message lost its identity or model")
        }

        let profile = root.appendingPathComponent("owner-A")
        let other = root.appendingPathComponent("owner-B")
        try seed(profile)
        let lines = [
            ChatFile.Line(id: "old", user: true, text: "orbit private", at: at, via: "voice", saidAt: Date(timeIntervalSince1970: 99)),
            ChatFile.Line(id: "typed", user: true, text: "Orbit 🪐 blue", at: at, via: "phone", from: "fixture-phone", mid: mid),
            ChatFile.Line(id: "reply", user: false, text: "Ready", at: at, proposal: "Counter", brief: "Three", plan: ["one", "two"])
        ]
        let failed = ChatFile.Card(id: firstCard, title: "Counter", name: "counter", stage: "failed",
                                   asked: "fixture-phone", preview: .failed, words: "Try again", at: at,
                                   folder: "fixture-folder", built: "fixture-output", brief: "Count")
        let retry = ChatFile.Card(id: retryCard, title: "Counter", name: "counter", stage: "waiting",
                                  preview: .installed, handset: .waiting, words: "Waiting", at: at, replaces: firstCard)
        let allowed: (Date?) -> Bool = { ($0?.timeIntervalSince1970 ?? 0) >= 100 }
        let appended = ChatFile.Line(id: "next", user: true, text: "next turn", at: at)
        do {
            let store = try open(profile)
            try check(store.currentID == timeline && store.current?.lines == lines, "current JSON, equal-time order or metadata")
            try check(store.currentModel == ChatModelPick(kind: "chatgpt", model: "fixture", effort: "medium")
                      && store.mission == "mission-A", "model or mission dropped")
            try check(store.current?.cards == [failed] && store.current?.cardsRev == 7, "JSON card or revision lost")
            try check(store.newestFirst.map(\.id) == [timeline] && store.chats.isEmpty, "legacy timeline exposed")
            try check(store.makeCurrent(hidden)?.id == timeline && store.search("hidden-topic", mayShare: { _ in true }).isEmpty,
                      "hidden timeline entered active history")
            try check(store.search("BLUE orbit", mayShare: allowed) == [lines[1]] &&
                      store.search("", lineID: "old", mayShare: allowed).isEmpty, "original account timestamp lost")
            try check(try verdict(store) == .again, "imported retry ID no longer recognized")
            var replay = lines
            replay[1].text = "should not replace"
            replay[1].at = at.addingTimeInterval(20)
            store.setLines(replay + [appended], chat: timeline)
            store.setCards([failed, retry], chat: timeline)
            store.setCards([failed, retry], chat: timeline)
            store.setModel(.local)
            try check(store.persistenceError == nil, "could not persist imported timeline changes")
        }
        print("PASS existing JSON, ordered lines, account timestamp, retry ID and card metadata")
        do {
            let store = try open(profile)
            try check(store.current?.lines == lines + [appended] && store.currentModel == .local, "restart lost append or replay rewrote text")
            try check(try verdict(store) == .again, "retry after restart accepted twice")
            try check(store.current?.cards == [failed, retry] && store.current?.cardsRev == 8, "retry card linkage or idempotent revision")
            store.setLines(lines, chat: timeline)
            store.setCards([retry], chat: timeline)
            try check(store.persistenceError == nil, "tail removal or card replacement failed")
        }
        let clearedID: String
        do {
            let store = try open(profile)
            try check(store.current?.lines == lines && store.current?.cards == [retry] && store.current?.cardsRev == 9,
                      "removed tail or superseded card resurrected")
            store.deleteCurrent()
            try check(store.file(timeline)?.lines.isEmpty == true, "cleared lines still available in memory")
            clearedID = store.ensureConversation()
            try check(clearedID != timeline && store.persistenceError == nil, "clear did not persist a new ID")
        }
        print("PASS restart, phone retry, immutable text, tail removal and idempotent card updates")
        let nextOwner: String
        do {
            let store = try open(profile)
            try check(store.currentID == clearedID && store.current?.lines.isEmpty == true && store.live == nil,
                      "clear reverted on restart")
            // JSON retained an empty record. SQLite can remove it on disk.
            try check((store.file(timeline)?.lines ?? []).isEmpty && store.current?.cards == [retry] &&
                      store.current?.cardsRev == 9, "clear lost project card or retained old messages")
            try check(try verdict(store) == .accept(new: false), "old phone retry ID leaked past clear")
            try check(store.search("orbit", mayShare: { _ in true }).isEmpty, "cleared content searchable")
            store.setLines([lines[1]], chat: clearedID)
            nextOwner = store.beginAccountBoundary()
            try check(nextOwner != clearedID && store.persistenceError == nil, "account boundary failed")
        }
        do {
            let store = try open(profile)
            try check(store.currentID == nextOwner && store.newestFirst.map(\.id) == [nextOwner], "old account became current")
            try check(store.current?.lines.isEmpty == true && store.current?.cards.isEmpty == true &&
                      store.mission == nil && store.live == nil, "old account leaked into new timeline")
            try check(store.makeCurrent(clearedID)?.id == nextOwner &&
                      store.search("", lineID: "typed", mayShare: { _ in true }).isEmpty, "old account history accessible through selection or search")
            try check(try verdict(store) == .accept(new: false), "old account suppressed a new phone message")
            store.setLines([appended], chat: nextOwner)
            try check(store.persistenceError == nil, "new account write failed")
        }
        let secondID: String
        do {
            let store = try open(other)
            secondID = store.ensureConversation()
            try check(secondID != nextOwner && store.file(nextOwner) == nil && store.current?.lines.isEmpty == true, "separate profile leaked")
            store.setLines([lines[1]], chat: secondID)
            try check(store.persistenceError == nil, "second profile write failed")
        }
        let a = try open(profile), b = try open(other)
        try check(a.currentID == nextOwner && a.current?.lines == [appended] && a.file(secondID) == nil, "wrong first profile")
        try check(b.currentID == secondID && b.current?.lines == [lines[1]] && b.file(timeline) == nil, "wrong second profile")
        try check(fm.fileExists(atPath: profile.appendingPathComponent("chats/" + hidden + ".json").path),
                  "unrelated legacy record removed")
        let marker = profile.appendingPathComponent("chats/\(timeline)/project.txt")
        try check(try Data(contentsOf: marker) == Data("synthetic source".utf8), "project reference folder changed")
        print("PASS clear, card retention, account boundary, independent profiles and source folder")
    }
}
