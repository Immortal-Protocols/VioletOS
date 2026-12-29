// Standalone host. Pass a private scratch directory for the synthetic chat database.
// Compile with Tests/FakeInklingServer.swift and VioletAgent/{AgentIsolation,BuildPlace,
// TaskLifecycle,ChatDatabase,UnifiedChatStore,PhoneChats,ModelSelection,MacLocalChat,LocalMemory}.swift.
import Foundation

private final class FakeDefaults: UserDefaults {
    private var values: [String: Any] = [:]
    override func data(forKey key: String) -> Data? { values[key] as? Data }
    override func string(forKey key: String) -> String? { values[key] as? String }
    override func set(_ value: Any?, forKey key: String) { values[key] = value }
}

@main
enum MemoryVerificationHost {
    static let boundary = Date(timeIntervalSince1970: 100_000)

    static func main() throws {
        precondition(CommandLine.arguments.count == 2)
        let root = URL(fileURLWithPath: CommandLine.arguments[1]).appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: root) }
        history(root)
        transport()
        scheduler(root.appendingPathComponent("scheduler"))
        invalidation()
        bounds()
        try sessions()
        correctionProbe()
    }

    static func history(_ root: URL) {
        let store = ChatStore(folder: root)
        let id = store.ensureConversation()
        let prior = ChatFile.Line(id: "old", user: true, text: "Orbit saffron", at: boundary,
                                  saidAt: boundary.addingTimeInterval(-1))
        let voice = ChatFile.Line(id: "new", user: true, text: "Orbit aqua", at: boundary, via: "voice")
        store.setLines([prior, voice], chat: id)
        for provider in [ModelProvider.codex, .claude, .antigravity] {
            let choices = ModelChoices(defaults: FakeDefaults(), now: { boundary })
            func signIn(_ name: String) {
                let account = ChatGPTAccount(email: name + "@example.invalid", workspace: nil)
                switch provider {
                case .codex: choices.signedIn(account, client: nil)
                case .claude: choices.claudeSignedIn(account, client: nil)
                case .antigravity: choices.antigravitySignedIn(account, client: nil)
                default: preconditionFailure()
                }
            }
            signIn("one")
            signIn("two")
            let allowed: (Date?) -> Bool = { choices.mayShare($0, provider: provider) }
            precondition(store.search("Orbit", mayShare: allowed).isEmpty)
            choices.newChat()
            precondition(store.search("Orbit", mayShare: allowed) == [voice])
            precondition(store.search("", lineID: prior.id, mayShare: allowed).isEmpty)
            let words = [(true, prior.text, prior.saidAt), (true, voice.text, Optional(voice.at)), (true, "unknown", nil)]
            let cloud = choices.voiceContext(words, onMac: false, provider: provider)
            precondition(cloud.compactMap { $0["text"] as? String } == [voice.text])
            let local = choices.voiceContext(words, onMac: true, provider: provider)
            precondition(local.map { $0["private"] as? Bool ?? false } == [true, false, true])
        }

        let memory = ChatFile.Memory(cursor: 2, facts: [
            .init(key: "Orbit tint", value: "aqua-derived", sourceID: voice.id, position: 1)
        ])
        precondition(store.saveMemory(memory, chat: id))
        precondition(store.search("derived", mayShare: { _ in true }).isEmpty)
        let stale = ChatStore(folder: root)
        precondition(stale.current?.memory == memory)
        store.setLines([prior], chat: id)
        precondition(ChatStore(folder: root).current?.memory == nil)
        precondition(ChatStore(folder: root).search("aqua", mayShare: { _ in true }).isEmpty)
        store.setLines([prior, voice], chat: id)
        precondition(store.saveMemory(memory, chat: id))
        store.deleteCurrent()
        precondition(store.file(id)?.memory == nil)
        precondition(!store.saveMemory(memory, chat: id) && !stale.saveMemory(memory, chat: id))
        let next = store.ensureConversation()
        precondition(next != id)
        stale.setLines([prior, voice, .init(id: "late", user: true, text: "late", at: boundary)], chat: id)
        store.setLines([prior, voice], chat: id)
        let reopened = ChatStore(folder: root)
        precondition(reopened.currentID == next && reopened.current?.lines == [])
        precondition(reopened.current?.memory == nil)
        reopened.setLines([prior, voice], chat: next)
        precondition(reopened.saveMemory(memory, chat: next))
        precondition(reopened.search("aqua", mayShare: { _ in true }) == [voice])
        let fresh = reopened.beginAccountBoundary()
        precondition(!reopened.saveMemory(memory, chat: next))
        reopened.setLines([prior], chat: next)
        let final = ChatStore(folder: root)
        precondition(final.current?.memory == nil)
        precondition(fresh != next && final.currentID == fresh && final.current?.lines == [])
        precondition(final.search("", lineID: voice.id, mayShare: { _ in true }).isEmpty)
        print("PASS history, provider permissions, voice privacy, deletion, clear, stale writes, account restart")
    }

    private static func scheduler(_ folder: URL) {
        let store = ChatStore(folder: folder)
        let id = store.ensureConversation()
        let old = ChatFile.Line(id: "first", user: true, text: "Orbit is red", at: boundary,
                                saidAt: boundary.addingTimeInterval(-1))
        let correction = ChatFile.Line(id: "second", user: true, text: "Orbit is green", at: boundary, via: "voice")
        let assistant = ChatFile.Line(id: "reply", user: false, text: "internal log", at: boundary)
        let lines = [old, assistant, correction]
        store.setLines(lines, chat: id)
        let engine = LocalMemory(store: store, now: 0)
        var pending: ((String?) -> Void)?
        var inputs = [String]()
        let model: LocalMemory.Extract = { input, done in
            precondition(pending == nil)
            inputs.append(input)
            pending = done
        }
        func finish(_ output: String?) {
            guard let callback = pending else { preconditionFailure("no extraction") }
            pending = nil
            callback(output)
        }
        let red = #"[{"key":"Orbit color","value":"Orbit is red"}]"#
        let green = #"[{"key":"orbit COLOR","value":"Orbit is green"}]"#
        let allowed: (Date?) -> Bool = { ($0 ?? .distantPast) >= boundary }
        engine.tick(now: 299.99, busy: false, extract: model)
        precondition(inputs.isEmpty)
        engine.tick(now: 300, busy: false, extract: model)
        precondition(inputs == [old.text])
        engine.activity(now: 301) // typing while Inkling owns the slot
        engine.tick(now: 302, busy: false, extract: model)
        finish(red)
        precondition(engine.recall("Orbit", mayShare: allowed).isEmpty)
        precondition(engine.recall("Orbit") { _ in true }.contains(old.text))
        engine.tick(now: 600.99, busy: false, extract: model)
        precondition(inputs.count == 1)

        let next = ChatStore(folder: folder)
        precondition(next.current?.memory?.cursor == 1)
        let restarted = LocalMemory(store: next, now: 601)
        restarted.tick(now: 901, busy: true, extract: model) // active voice
        restarted.tick(now: 1200.99, busy: false, extract: model)
        precondition(inputs.count == 1)
        restarted.tick(now: 1201, busy: false, extract: model)
        precondition(inputs == [old.text, correction.text])
        finish(nil)
        precondition(next.current?.lines == lines && next.current?.memory?.cursor == 1)
        restarted.tick(now: 1501, busy: false, extract: model)
        finish(red) // not a quote from this source
        precondition(next.current?.memory?.cursor == 1)
        restarted.tick(now: 1801, busy: false, extract: model)
        finish(green)
        let recall = restarted.recall("Orbit", mayShare: allowed)
        precondition(recall.contains(correction.text) && recall.contains(correction.id))
        precondition(!restarted.recall("Orbit") { _ in true }.contains(old.text))
        precondition(restarted.recall("unrelated") { _ in true }.isEmpty)
        precondition(restarted.recall("Orbit") { _ in false }.isEmpty)
        precondition(next.current?.memory?.facts.count == 1)
        let saved = ChatStore(folder: folder)
        precondition(saved.current?.memory == next.current?.memory && saved.current?.lines == lines)
        // Exercise storage-level removal without an editor. Keep the checkpoint.
        guard var index = saved.current?.memory else { preconditionFailure() }
        index.facts.removeAll()
        precondition(saved.saveMemory(index, chat: id))
        let deleted = ChatStore(folder: folder)
        let empty = LocalMemory(store: deleted, now: 0)
        empty.tick(now: 300, busy: false, extract: model)
        precondition(pending == nil && deleted.current?.lines == lines)
        precondition(empty.recall("Orbit") { _ in true }.isEmpty)
        print("PASS 299.99/300s, typing, voice busy gate, checkpoint restart, failure, correction and fact removal")
    }

    private static func invalidation() {
        for change in ["truncate", "clear", "account"] {
            let store = ChatStore(folder: nil)
            let id = store.ensureConversation()
            let line = ChatFile.Line(id: "x", user: true, text: "Orbit gold", at: boundary)
            store.setLines([line], chat: id)
            let engine = LocalMemory(store: store, now: 0)
            var pending: ((String?) -> Void)?
            engine.tick(now: 300, busy: false) { _, callback in pending = callback }
            guard let finish = pending else { preconditionFailure() }
            switch change {
            case "clear": store.deleteCurrent()
            case "account": store.beginAccountBoundary()
            default: store.setLines([], chat: id)
            }
            // Even identical text and a reused message ID must not validate old work.
            store.setLines([line], chat: store.ensureConversation())
            finish(#"[{"key":"Orbit","value":"Orbit gold"}]"#)
            precondition(store.current?.memory == nil, change)
            precondition(engine.recall("Orbit") { _ in true }.isEmpty)
        }
        print("PASS late completion after truncation, clear and account switch")
    }

    private static func bounds() {
        let store = ChatStore(folder: nil)
        let rows = (0..<10).map { i in
            ChatFile.Line(id: "item-\(i)", user: true, text: "Orbit \(i) " + String(repeating: "🪐", count: i < 5 ? 1 : 100), at: boundary)
        }
        store.setLines(rows, chat: store.ensureConversation())
        let engine = LocalMemory(store: store, now: 0)
        for i in rows.indices {
            engine.tick(now: 300 + Double(i), busy: false) { text, done in
                precondition(text == rows[i].text)
                done(#"[{"key":"Orbit \#(i)","value":"\#(text)"}]"#)
            }
            if i == 4 {
                let hits = engine.recall("Orbit") { _ in true }
                precondition(hits.components(separatedBy: "line_id").count == 5 && !hits.contains("item-0"))
            }
        }
        let hits = engine.recall("Orbit") { _ in true }
        let payload = hits.split(separator: "\n").dropFirst().joined(separator: "\n")
        precondition(payload.contains("item-9") && payload.utf8.count <= 1024)
        print("PASS four-result cap, newest matches and 1024-byte quote budget")
    }

    // MacChat.say passes recent history on the first accepted turn, then keeps
    // a Session until the cloud session changes. Test the prompt seam directly.
    private static func sessions() throws {
        var duplicates = [String]()
        for value in ["Orbit red", "Orbit \"red\"", "Orbit red/blue", "Orbit red\nblue"] {
            let store = ChatStore(folder: nil)
            let id = store.ensureConversation()
            let line = ChatFile.Line(id: "original", user: true, text: value, at: boundary)
            store.setLines([line], chat: id)
            let memory = LocalMemory(store: store, now: 0)
            let extract: LocalMemory.Extract = { input, done in
                let items = [["key": "Orbit color", "value": input]]
                done(String(decoding: try! JSONEncoder().encode(items), as: UTF8.self))
            }
            memory.tick(now: 300, busy: false, extract: extract)
            var claude = LocalMemory.Session()
            let recent = [SavedLine(user: true, text: value)]
            let first = claude.context("Orbit?", recent: recent, memory: memory) { _ in true }
            precondition(first.quotes.isEmpty && first.history.contains(value))
            precondition(claude.context("Orbit?", recent: [], memory: memory) { _ in true }.quotes.isEmpty)
            let turns = [LocalChatHistory.Turn(user: true, text: value), .init(user: true, text: "Orbit?")]
            precondition(memory.localTurns(turns) == turns)

            // Session replacement and a refused prompt both allow a fresh attempt.
            claude = .init()
            let beforeSend = claude
            precondition(!claude.context("Orbit?", recent: [], memory: memory) { _ in true }.quotes.isEmpty)
            claude = beforeSend
            precondition(!claude.context("Orbit?", recent: [], memory: memory) { _ in true }.quotes.isEmpty)
            if !claude.context("Orbit again?", recent: [], memory: memory, mayShare: { _ in true }).quotes.isEmpty {
                duplicates.append(value.debugDescription)
            }
            let correction = ChatFile.Line(id: "replacement", user: true, text: "Orbit green", at: boundary)
            store.setLines([line, correction], chat: id)
            memory.tick(now: 301, busy: false, extract: extract)
            memory.tick(now: 601, busy: false, extract: extract)
            let corrected = claude.context("Orbit?", recent: [], memory: memory) { _ in true }
            precondition(corrected.quotes.contains("replacement") && !corrected.quotes.contains("original"))
            var switched = LocalMemory.Session()
            precondition(switched.context("Orbit?", recent: [], memory: memory) { _ in false }.quotes.isEmpty)
            let newSession = switched.context("Orbit?", recent: [], memory: memory) { _ in true }
            precondition(newSession.quotes.contains("replacement") && !newSession.quotes.contains("original"))
        }
        if !duplicates.isEmpty {
            print("FAIL repeated quotes in one session: \(duplicates)")
            throw NSError(domain: "DuplicateMemory", code: 1)
        }
        print("PASS recent overlap, repeat, retry, correction, provider change and session reset")
    }

    // A model may name the same topic differently on successive extractions.
    // Record this separately from the deterministic normalized-key contract.
    private static func correctionProbe() {
        let store = ChatStore(folder: nil)
        let id = store.ensureConversation()
        store.setLines([
            .init(id: "old", user: true, text: "Orbit is red", at: boundary),
            .init(id: "new", user: true, text: "Correction: Orbit is green", at: boundary)
        ], chat: id)
        let memory = LocalMemory(store: store, now: 0)
        for key in ["Orbit color", "Orbit tint"] {
            memory.tick(now: 300, busy: false) { input, done in
                let items = [["key": key, "value": input]]
                done(String(decoding: try! JSONEncoder().encode(items), as: UTF8.self))
            }
        }
        var session = LocalMemory.Session()
        let quotes = session.context("Orbit?", recent: [], memory: memory) { _ in true }.quotes
        precondition(quotes.contains("Orbit is green"))
        if quotes.contains("Orbit is red") {
            print("GAP distinct topic keys recalled both corrected and stale facts")
        } else {
            print("PASS correction across distinct topic keys")
        }
    }

    static func transport() {
        let server = FakeInkling(), other = FakeInkling()
        defer { server.stop(); other.stop() }
        typealias Reply = Result<String, LocalChatRequest.Failure>
        func run(_ expected: Reply, respond: @escaping (Call) -> Void) {
            server.on(respond)
            var reply: Reply?
            let request = LocalChatRequest(port: server.port, model: "fake", system: "test",
                turns: [.init(user: true, text: "synthetic")], backgroundPass: true,
                onDelta: { _ in }, onEnd: { reply = $0 })
            request.start()
            let deadline = Date().addingTimeInterval(4)
            while reply == nil && Date() < deadline {
                RunLoop.main.run(until: Date().addingTimeInterval(0.005))
            }
            precondition(reply == expected && server.calls.count == 1, "wrong reply, timeout or retry")
            precondition(other.calls.isEmpty, "followed a redirect")
        }
        run(.success("complete")) { call in
            call.head()
            call.piece("complete")
            call.chunk("data: [DONE]\n\n")
            call.end()
        }
        run(.failure(.busy)) { $0.json(429, [:]) }
        run(.failure(.stopped)) { call in
            call.head()
            call.piece("partial")
            call.end()
        }
        run(.failure(.stopped)) { call in
            let target = "http://127.0.0.1:\(other.port)/v1/chat/completions"
            call.write("HTTP/1.1 307 Temporary Redirect\r\nLocation: \(target)\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            call.drop()
        }
        // A cloud selection must not influence extraction. With no local port,
        // leave the message pending. With a port, send only the source to Inkling.
        let store = ChatStore(folder: nil)
        let id = store.ensureConversation()
        store.setModel(ChatModelPick(kind: "claude"))
        precondition(store.currentModel?.kind == "claude")
        let source = ChatFile.Line(id: "local", user: true, text: "Orbit gold", at: boundary)
        store.setLines([source, .init(id: "log", user: false, text: "secret-log", at: boundary)], chat: id)
        let memory = LocalMemory(store: store, now: ProcessInfo.processInfo.systemUptime - 301)
        server.on { call in
            call.head()
            call.piece(#"[{"key":"Orbit","value":"Orbit gold"}]"#)
            call.chunk("data: [DONE]\n\n")
            call.end()
        }
        memory.poll(port: nil, busy: false)
        precondition(store.current?.memory == nil)
        memory.poll(port: server.port, busy: false)
        memory.poll(port: server.port, busy: false)
        let deadline = Date().addingTimeInterval(4)
        while store.current?.memory == nil && Date() < deadline {
            RunLoop.main.run(until: Date().addingTimeInterval(0.005))
        }
        precondition(server.calls.count == 1 && other.calls.isEmpty)
        let messages = server.calls[0].body["messages"] as? [[String: String]]
        precondition(messages?.count == 2 && messages?.last?["content"] == source.text)
        precondition(store.current?.memory?.facts.first?.sourceID == source.id)
        print("PASS local polling, one request, one source and no assistant log")
        print("PASS background loopback stream, busy without retry, incomplete output and blocked redirect")
    }
}
