import Foundation

@main
enum LocalMemoryHost {
    static func main() throws {
        cloudContinuity()
        overlappingRefusals()
        let root = URL(fileURLWithPath: CommandLine.arguments[1]).appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let store = ChatStore(folder: root)
        let id = store.ensureConversation()
        let date = Date(timeIntervalSince1970: 500)
        let old = ChatFile.Line(id: "m1", user: true, text: "I prefer tea", at: date, saidAt: .distantPast)
        let answer = ChatFile.Line(id: "m2", user: false, text: "I prefer juice", at: date)
        let new = ChatFile.Line(id: "m3", user: true, text: "Actually I prefer water", at: date, via: "voice")
        let tea = #"[{"key":"Drink","value":"I prefer tea"}]"#
        let water = #"[{"key":"drink","value":"Actually I prefer water"}]"#
        store.setLines([old, answer], chat: id)
        let memory = LocalMemory(store: store, now: 0)
        let unexpected: LocalMemory.Extract = { _, _ in preconditionFailure("unexpected pass") }
        var finish: ((String?) -> Void)?
        memory.tick(now: 299, busy: false, extract: unexpected)
        memory.tick(now: 300, busy: true, extract: unexpected)
        memory.tick(now: 599, busy: false, extract: unexpected)
        memory.tick(now: 600, busy: false) { text, done in
            precondition(text == old.text)
            finish = done
        }
        memory.tick(now: 601, busy: false, extract: unexpected)
        store.setLines([old, answer, new], chat: id)
        memory.tick(now: 602, busy: false, extract: unexpected)
        finish!(tea)
        precondition(ChatStore(folder: root).current?.memory?.cursor == 1)
        let allow: (Date?) -> Bool = { _ in true }
        let question = "What drink?"
        precondition(memory.recall(question) { $0 == date }.isEmpty)
        precondition(memory.recall("unrelated", mayShare: allow).isEmpty)
        precondition(memory.recall(question, mayShare: allow).contains("m1"))
        var overlapping = CloudTranscript()
        let forgotten = overlapping.prepare(question, memory: memory, mayShare: allow)
        let other = overlapping.prepare("Unrelated", memory: memory, mayShare: allow)
        precondition(forgotten.prompt.contains("m1"))
        overlapping.refuse(forgotten)
        overlapping.refuse(other)
        precondition(overlapping.prepare(question, memory: memory, mayShare: allow).prompt.contains("m1"))
        print("PASS idle gate, no overlap, return during pass, durable progress, source sharing")

        var session = LocalMemory.Session()
        let recent = [SavedLine(user: true, text: old.text)]
        func ask(_ history: [SavedLine] = []) -> String {
            session.context(question, recent: history, memory: memory, mayShare: allow).quotes
        }
        precondition(ask(recent).isEmpty && ask().isEmpty)
        session = .init()
        let long = [SavedLine(user: false, text: String(repeating: "a", count: 30_000))]
        let first = session.context(question, recent: long, memory: memory, mayShare: allow)
        precondition(first.quotes.contains("m1") && first.history.count + first.quotes.count <= 24_000)
        precondition(ask().isEmpty)
        let turns = [LocalChatHistory.Turn(user: true, text: old.text), .init(user: true, text: question)]
        precondition(memory.localTurns(turns) == turns)
        let far = [turns[0], .init(user: false, text: String(repeating: "x", count: 49_000)), turns[1]]
        precondition(memory.localTurns(far).last!.text.contains("m1"))
        memory.tick(now: 901, busy: false, extract: unexpected)
        memory.tick(now: 902, busy: false) { text, done in
            precondition(text == new.text)
            done(tea) // hallucinated quote
        }
        precondition(store.current?.memory?.cursor == 1)
        memory.tick(now: 903, busy: false, extract: unexpected)
        memory.tick(now: 1202, busy: false) { _, done in done(water) }
        let correction = ask()
        precondition(correction.contains("m3") && !correction.contains("tea") && ask().isEmpty)
        session = .init()
        precondition(ask().contains("m3") && !memory.recall("tea", mayShare: allow).contains("m1"))
        precondition(store.current?.memory?.facts.count == 1)
        print("PASS cloud history overlap, continuous session, reset, Inkling budget, correction and malformed reply")

        store.setLines([old], chat: id)
        precondition(memory.recall(question, mayShare: allow).isEmpty)
        memory.tick(now: 1300, busy: false, extract: unexpected)
        memory.tick(now: 1600, busy: false) { _, done in finish = done }
        store.setLines([], chat: id)
        store.setLines([old], chat: id)
        finish!(tea)
        precondition(store.current?.memory == nil)
        for clear in [true, false] {
            let current = store.ensureConversation()
            store.setLines([old], chat: current)
            let worker = LocalMemory(store: store, now: 0)
            var late: ((String?) -> Void)?
            worker.tick(now: 300, busy: false) { _, done in late = done }
            if clear { store.deleteCurrent() } else { _ = store.beginAccountBoundary() }
            late!(tea)
            precondition(store.current?.id != current && ChatStore(folder: root).current?.memory == nil)
        }
        print("PASS deletion, same-ID replay, clear and account rotation reject late results")

        let examples = [("theme", "Orbit theme is blue"), ("platform", "Orbit platform is Mac"),
                        ("palette", "Correction: Orbit theme is gold")]
        let rows = examples.map { ChatFile.Line(id: $0.0, user: true, text: $0.1, at: date) }
        store.setLines(rows, chat: store.ensureConversation())
        let renamed = LocalMemory(store: store, now: 0)
        for (topic, value) in examples {
            renamed.tick(now: 300, busy: false) { _, done in
                done(#"[{"key":"Orbit \#(topic)","value":"\#(value)"}]"#)
            }
        }
        let quotes = renamed.recall("Orbit", mayShare: allow)
        precondition(!quotes.contains("blue") && quotes.contains("gold") && quotes.contains("Mac"))
        print("PASS renamed correction retains separate project facts")
    }

    static func cloudContinuity() {
        let now = Date(timeIntervalSince1970: 100)
        let allowed: (Date?) -> Bool = { ($0 ?? .distantPast) >= now }
        func line(_ text: String, user: Bool = true) -> SavedLine {
            SavedLine(user: user, text: text, at: now)
        }
        let hidden = SavedLine(user: true, text: "private", at: now, saidAt: .distantPast)
        var chat = CloudTranscript([line(String(repeating: "h", count: 40_000)), hidden])
        func send(_ text: String) -> CloudTranscript.Send {
            chat.prepare(text, memory: nil, mayShare: allowed)
        }
        let first = send("First?")
        precondition(first.prompt.contains("hhhh") && !first.prompt.contains("private"))
        precondition(!chat.needsRollover && chat.characters < 16_100)
        chat.append(line("Cloud reply", user: false), fromSession: true)
        chat.characters += "Cloud reply".count
        precondition(send("Second?").prompt == "Second?" && !chat.needsRollover)
        chat.append(line("Voice in"))
        chat.append(line("Second reply", user: false), fromSession: true)
        chat.append(line("Voice out", user: false))
        chat.append(hidden)
        chat.append(line("Inkling in"))
        chat.append(line("Inkling out", user: false))
        let resumed = send("Continue")
        precondition(resumed.prompt == """
        Earlier in this chat:
        Me: Voice in
        You: Voice out
        Me: Inkling in
        You: Inkling out

        Now: Continue
        """)
        precondition(send("Again").prompt == "Again")
        chat.append(line("Try once"))
        let count = chat.characters
        let rejected = send("Follow up")
        chat.append(line("While waiting"))
        chat.refuse(rejected)
        precondition(chat.characters == count)
        let retry = send("Follow up")
        precondition(retry.prompt == "Earlier in this chat:\nMe: Try once\nMe: While waiting\n\nNow: Follow up")
        chat.characters = 24_000
        precondition(chat.needsRollover)
        chat.resetSession()
        let restarted = send("Restart")
        precondition(!chat.needsRollover && restarted.prompt.contains("Cloud reply") && !restarted.prompt.contains("private"))
        precondition(restarted.prompt.components(separatedBy: "Follow up").count == 2)
        precondition(send("Next").prompt == "Next")
        print("PASS long seed \(first.prompt.count) chars, cloud/local/voice interleaving, privacy, no replay, refusal and rollover")
    }

    static func overlappingRefusals() {
        for reverse in [false, true] {
            var chat = CloudTranscript()
            func send(_ text: String) -> CloudTranscript.Send {
                chat.prepare(text, memory: nil) { _ in true }
            }
            let a = send("rejected A")
            let b = send("rejected B")
            chat.append(SavedLine(user: true, text: "voice", at: Date()))
            precondition(chat.refuse(reverse ? b : a))
            precondition(chat.refuse(reverse ? a : b))
            precondition(!chat.refuse(a) && chat.characters == 0)
            let retry = send("retry")
            precondition(retry.prompt == "Earlier in this chat:\nMe: voice\n\nNow: retry")
            precondition(send("follow").prompt == "follow")
            chat.resetSession()
            precondition(!chat.refuse(retry))
            let reset = send("reset")
            precondition(reset.prompt == "Earlier in this chat:\nMe: voice\nMe: retry\nMe: follow\n\nNow: reset")
        }
        var chat = CloudTranscript()
        let a = chat.prepare("same", memory: nil, lineID: "first") { _ in true }
        chat.append(SavedLine(user: true, text: "between"))
        let b = chat.prepare("same", memory: nil, lineID: "second") { _ in true }
        chat.append(SavedLine(user: true, text: "same", lineID: "voice"))
        precondition(chat.refuse(a) && chat.refuse(b))
        let retry = chat.prepare("retry", memory: nil) { _ in true }
        precondition(retry.prompt == "Earlier in this chat:\nMe: between\nMe: same\n\nNow: retry")
        print("PASS overlapping refusals, both orders, duplicate callback, identical messages, voice survives retry and reset")
    }
}
