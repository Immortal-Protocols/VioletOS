// The life of a build that a phone asked for: what is remembered, what is retried, and what the phone is told.
import Foundation

@main
enum MissionBuildsHost {
    static var failures = 0

    static func check(_ ok: Bool, _ what: String, line: Int = #line) {
        if !ok { failures += 1; print("FAIL line \(line): \(what)") }
    }

    static func mission(_ number: UInt64, _ title: String = "Focus Timer") -> AppMission {
        AppMission(brief: "VioletOS Mission #\(number): \(title)\nCategory: Apps | Tier: Starter\nIssue: https://example.com/\(number)")!
    }

    static func book(_ numbers: [UInt64]) -> MissionBook {
        var b = MissionBook()
        for n in numbers { _ = b.submit(mission(n), canRepeat: true) }
        return b
    }

    static func stages(_ rows: [[String: Any]], _ key: String = "id") -> [String] {
        rows.map { "\($0[key]!):\($0["stage"]!)" }
    }

    static let app = MissionBuild.Artifact(name: "focus", title: "Focus Timer")

    static func main() throws {
        try aHistoryIsReadByOldAndNew()
        interruptedWork()
        outcomes()
        stopping()
        askingAgain()
        lateReceipts()
        pairingAgain()
        whatThePhoneIsTold()
        oldPhones()
        resending()
        askingForTheHello()
        whatWasDone()
        adding()
        whatItChanged()
        askedFirst()
        print(failures == 0 ? "MissionBuildsHost: ok" : "MissionBuildsHost: \(failures) failed")
        exit(failures == 0 ? 0 : 1)
    }

    static func aHistoryIsReadByOldAndNew() throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("mission-builds-\(UUID())")
        defer { try? FileManager.default.removeItem(at: dir) }
        let store = MissionBuildStore(directory: dir)
        var b = book([178])
        b.stop(178)
        b.retry(178)
        b.stop(178)
        try store.save(b.jobs)
        let back = try store.load().jobs
        try store.setAside()
        check(try store.load().jobs.count == 1, "until the next one is saved, the original can be read again")
        try store.save([])
        check(try store.load().jobs.isEmpty && FileManager.default.contentsOfDirectory(atPath: dir.path).count == 2, "a damaged history is kept, and the next one starts")
        try store.save(b.jobs)
        check(back.first?.attempt == 2 && back.first?.stopped == true && back.first?.since != nil, "the new fields survive a restart")
        check(back.first?.stage == .failed, "a stopped build is one an older app can read")
        // jobs.json as 1.3.7 wrote it
        let old = #"[{"id":178,"title":"Focus Timer","brief":"b","created":786000000,"stage":"failed","detail":"why"}]"#
        try Data(old.utf8).write(to: dir.appendingPathComponent("jobs.json"))
        let read = try store.load().jobs
        check(read.first?.tries == 1 && read.first?.stopped == nil && read.first?.detail == "why", "an old history still opens")
        // one row of three is damaged, or from a later app
        let mixed = #"[{"id":1,"title":"A","brief":"b","created":786000000,"stage":"queued","detail":""},{"id":2,"title":"B","brief":"b","created":786000000,"stage":"shipped","detail":""},{"id":3,"title":"C","brief":"b","created":786000000,"stage":"installed","detail":""}]"#
        try Data(mixed.utf8).write(to: dir.appendingPathComponent("jobs.json"))
        let rest = try store.load()
        check(rest.damaged && rest.jobs.map(\.id) == [1, 3], "a damaged build does not cost the others")
        try store.save(rest.jobs)
        check(try !store.load().damaged, "and is not missed again")
        try Data("[{\"id\":".utf8).write(to: dir.appendingPathComponent("jobs.json"))
        do { _ = try store.load(); check(false, "half a file is no history") } catch { check(error is DecodingError, "it is damaged, not locked: \(error)") }
    }

    static func interruptedWork() {
        var b = book([1, 2, 3, 4])
        b.change(1) { $0.stage = .building }
        b.change(2) { $0.stage = .installing; $0.artifact = app }
        b.change(3) { $0.stage = .building; $0.artifact = app }
        b.restore()
        check(b.jobs.map(\.stage) == [.failed, .ready, .ready, .queued], "nothing says it is going on without a worker")
        check(b.job(1)!.detail.contains("interrupted"), "and it says why")
        b.interrupt(4)
        check(b.job(4)!.stage == .queued, "one that had not begun still waits for its turn")
        var late = book([4, 9])
        late.refuse(9, "not read")
        late.recover(b.jobs)
        check(late.jobs.map(\.id) == [1, 2, 3, 4, 9] && late.job(4)!.stage == .queued, "a history read late comes first and loses nothing")
    }

    static func outcomes() {
        var b = book([1, 2])
        b.change(1) { $0.stage = .building }
        b.finish(1, reply: "SyntaxError at line 2")
        check(b.job(1)!.stage == .failed && b.job(1)!.detail.contains("SyntaxError at line 2"), "no app means failed, with the reason")
        b.change(2) { $0.stage = .building; $0.artifact = app }
        b.finish(2, reply: "I could not do it")
        check(b.job(2)!.stage == .ready, "a saved app is delivered whatever the builder says")
        check(b.retry(1) && b.job(1)!.stage == .queued && b.job(1)!.tries == 2 && b.job(1)!.detail.isEmpty, "retry builds again")
        check(!b.retry(1) && b.job(1)!.tries == 2, "a second click does nothing")
        b.change(2) { $0.stage = .failed }
        check(b.retry(2) && b.job(2)!.stage == .ready, "an app that was built is only sent again")
    }

    static func stopping() {
        var b = book([1, 2, 3, 4])
        b.change(1) { $0.stage = .building; $0.artifact = app }
        b.change(3) { $0.stage = .ready; $0.artifact = app }
        b.change(4) { $0.stage = .installing; $0.artifact = app }
        check(b.stop(1), "a build that just saved its app can be stopped")
        b.finish(1, reply: "")
        check(b.job(1)!.stage == .failed && b.job(1)!.stopped == true, "and stays stopped when its worker ends")
        check(b.nextReady?.id == 3, "so it is not installed")
        check(b.job(2)!.stage == .queued, "the next one, with the same title, is untouched")
        check(b.stop(2) && b.stop(3) && b.nextQueued == nil && b.nextReady == nil, "waiting ones can be stopped too")
        check(!b.stop(4) && b.job(4)!.stage == .installing, "an app on its way to the phone cannot be called back")
        check(!b.stop(99), "an unknown one is nobody else's")
        check(b.retry(1) && b.job(1)!.stopped == nil && b.job(1)!.stage == .ready, "the kept app can be installed after all")
    }

    /// The steps the phone shows: in plain words, with the seconds each took.
    static func whatWasDone() {
        for (report, words) in [
            ("running /bin/zsh -lc \"cargo build --release\"", "Building it"), ("running cargo test -p tides", "Testing it"),
            ("running sed -n 1,80p main.rs", "Reading the code"), ("running bash -lc 'rg canvas'", "Reading the code"),
            ("running chmod +x x", "Working on it"), ("editing main.rs", "Writing main.rs"), ("editing a.rs, b.rs, c.rs", "Writing 3 files"),
            ("calling install_app", "Handing it over"), ("calling view_image", "Using view image"),
            ("fetching tides from GitHub.", "Fetching tides from GitHub"), ("Queued behind another build on this Mac…", "Queued behind another build on this Mac"),
        ] { check(BuildStep.plain(report) == words, "\(report): \(BuildStep.plain(report) ?? "nothing")") }
        check(BuildStep.plain(" \n") == nil && BuildStep.plain("…") == nil, "nothing is no step")
        var b = book([1, 2])
        check(!b.did(1, "running ls"), "a build that waits does nothing")
        b.change(1) { $0.stage = .building }
        let t = b.steps[1]![0].at
        check(b.did(1, "running ls", at: t.addingTimeInterval(4)) && !b.did(1, "running cat main.rs", at: t.addingTimeInterval(6)), "the same thing twice is one step")
        b.did(1, "editing main.rs", at: t.addingTimeInterval(13))
        let row = b.snapshot().first { $0["id"] as? UInt64 == 1 }!, steps = row["steps"] as! [[String: Any]]
        check(steps.map { $0["text"] as! String } == ["Starting", "Reading the code", "Writing main.rs"], "\(steps)")
        check(steps[0]["s"] as! Double == 4 && steps[1]["s"] as! Double == 9, "each with what it took")
        check(b.snapshot().first { $0["id"] as? UInt64 == 2 }!["steps"] == nil, "none where nothing was done")
        b.change(1) { $0.artifact = app; $0.stage = .installing }
        b.installed(1, attempt: 1)
        let done = b.snapshot().first { $0["id"] as? UInt64 == 1 }!
        check(done["app"] as? String == "focus" && (done["steps"] as? [Any])?.count == 4, "an installed one says how it is opened, and how it was made")
        b.change(2) { $0.stage = .building }
        b.finish(2, reply: "It does not compile.")
        let rows = b.snapshot()
        check(rows.last?["detail"] as? String == "The builder didn’t save an app for delivery. It does not compile.", "why it failed")
        check(rows.first?["steps"] == nil && rows.last?["steps"] != nil, "of those that ended only the last keeps its steps")
        check(b.messages().allSatisfy { $0["steps"] == nil }, "a phone that keeps one message is told none")
        check(BuildStep.finished("running /bin/zsh -lc 'echo step-done-2'") == 2 && BuildStep.finished("running echo step-done-1 && echo step-done-3") == 3, "a finished step")
        check(["step-done-2", "running echo step-done-", "running echo step-done-9", "running ls"].allSatisfy { BuildStep.finished($0) == nil }, "and what is none")
        check(BuildStep.planned("Birds\n1. Listen\n2. Show\nrun: echo step-done-1") == 2 && BuildStep.planned("1. Listen\n2. Show") == 0, "how many a plan has")
        var p = book([7])
        p.change(7) { $0.stage = .building }
        check(p.snapshot()[0]["done"] == nil && p.did(7, "running echo step-done-1") && p.did(7, "running echo step-done-2") && !p.did(7, "running echo step-done-1"), "they only go on")
        check(p.snapshot()[0]["done"] as? Int == 2 && p.snapshot()[0]["of"] as? Int == 2 && p.steps[7]!.count == 1, "the phone is told, and it is no work of its own")
        p.change(7) { $0.stage = .failed }
        check(p.snapshot()[0]["done"] as? Int == 2 && p.retry(7) && p.snapshot()[0]["done"] == nil, "it stays when it fails, and begins again with it")
        // (28 December: a builder wrote four steps in one go and told of none, and the phone never saw the plan)
        var q = MissionBook()
        _ = q.submit(AppMission(brief: "VioletOS Mission #9: Birds\nCategory: Apps | Tier: Mac\nIssue: https://example.com/9\n1. Listen\n2. Show\nrun: echo step-done-1")!, canRepeat: true)
        q.change(9) { $0.stage = .building }
        check(q.snapshot()[0]["done"] as? Int == 0 && q.snapshot()[0]["of"] as? Int == 2, "the plan is there from the beginning")
        q.change(9) { $0.stage = .ready }
        check(q.snapshot()[0]["done"] as? Int == 2, "what is built is all of it, whether its builder told or not")
        for n in 0..<60 { b.change(2) { $0.stage = .building }; b.did(2, "step \(n)") }
        check(b.steps[2]!.count == 24 && ((b.snapshot().last?["steps"] as? [Any])?.count ?? 0) == 12, "never too many")
        check(b.retry(2) == false, "it goes on")
        b.change(2) { $0.stage = .failed }
        check(b.retry(2) && b.steps[2] == nil, "tried again, it begins again")
    }

    /// A few lines out of a diff, and never a secret.
    static func whatItChanged() {
        let diff = """
        diff --git a/main.rs b/main.rs
        --- a/main.rs
        +++ b/main.rs
        @@ -10,6 +10,6 @@
             let a = 1;
        -    const DROP: f32 = 5.0;
        +    const DROP: f32 = 10.0;
             // they run in from here
        -    let edge = W - drop.x;
        +    let edge = drop.x;
             one();
             two();
             three();
        +    four();
        """
        check(BuildStep.excerpt(diff) == ["  let a = 1;", "- const DROP: f32 = 5.0;", "+ const DROP: f32 = 10.0;", "  // they run in from here", "- let edge = W - drop.x;", "+ let edge = drop.x;", "  one();", "  two();"], "\(BuildStep.excerpt(diff))")
        check(BuildStep.excerpt("fn main() {\n}\n") == ["+ fn main() {", "+ }"], "a new file is all new")
        let secret = "+let API_KEY = \"abc\";\n+let t = \"ghp_a1B2c3D4e5F6g7H8i9J0k1L2\";\n+let x = 1;"
        check(BuildStep.excerpt(secret) == ["+ let x = 1;"], "\(BuildStep.excerpt(secret))")
        check(BuildStep.excerpt("+password: hunter2").isEmpty && BuildStep.excerpt("").isEmpty && BuildStep.excerpt(" same\n same").count <= 8, "nothing rather than that")
        var b = book([1])
        b.change(1) { $0.stage = .building }
        b.did(1, "editing main.rs")
        b.showed(1, diff)
        b.did(1, "running cargo build")
        let steps = b.snapshot()[0]["steps"] as! [[String: Any]]
        check((steps[1]["diff"] as? [String])?.count == 8 && steps[2]["diff"] == nil, "it stands with the step that changed them")
    }

    /// Its owner is asked before it goes on the phone.
    static func askedFirst() {
        var b = book([1, 2, 3])
        for n: UInt64 in [1, 2] {
            b.change(n) { $0.stage = .building; $0.artifact = app }
            b.finish(n, reply: "", asking: n == 1)
        }
        check(b.nextReady?.id == 2 && b.job(1)!.live, "the one that waits is not delivered, and is in no one's way")
        let row = b.snapshot().first { $0["id"] as? UInt64 == 1 }!
        check(row["waits"] as? Bool == true && row["stage"] as? String == "ready", "the phone is told that it waits")
        check(!b.allow(2) && b.allow(1) && b.nextReady?.id == 1, "with a yes it goes")
        check(b.snapshot().first { $0["id"] as? UInt64 == 1 }!["waits"] == nil, "and waits no more")
        b.hold(mission(9, "Tides"), app)
        check(b.job(9)!.held == true && b.job(9)!.stage == .ready && b.stop(9), "one built while talking waits as well, and can be left")
        check(b.retry(9) && b.nextReady?.id == 1 && b.job(9)!.held == nil, "tried again, it was asked for")
        // a change to the phone's own system has no app: the phone's store puts it on
        b.change(3) { $0.stage = .building; $0.change = "bigger-drops" }
        b.finish(3, reply: "", asking: true)
        check(b.job(3)!.stage == .ready && b.job(3)!.held == true && b.nextReady?.id != 3, "nothing is delivered for it")
        check(b.allow(3) && b.job(3)!.stage == .installed && b.snapshot().last { $0["id"] as? UInt64 == 3 }!["change"] as? String == "bigger-drops", "it is the store's from then on")
    }

    /// Words added to a build that goes on.
    static func adding() {
        var b = book([1])
        check(b.job(1)!.request == b.job(1)!.brief, "nothing was added")
        check(b.add(1, " slower, please\n", now: true) && b.job(1)!.request.hasSuffix("- slower, please"), "to this one: the builder is asked for it")
        check(b.add(1, "and a sound", now: false) && !b.job(1)!.request.contains("sound"), "after this one: not yet")
        check(!b.follow(1), "it is not on the phone")
        b.change(1) { $0.stage = .building; $0.artifact = app }
        check(b.add(1, "in blue", now: true) && !b.job(1)!.request.contains("blue"), "an app that is built already is delivered first")
        b.change(1) { $0.stage = .installing }
        b.installed(1, attempt: 1)
        check(b.follow(1) && b.job(1)!.stage == .queued && b.job(1)!.tries == 2 && b.job(1)!.artifact == nil, "then it is built again")
        check(b.job(1)!.request.hasSuffix("- slower, please\n- and a sound\n- in blue") && !b.follow(1), "with all of it, once: \(b.job(1)!.request)")
        b.change(1) { $0.stage = .failed }
        check(!b.add(1, "too late", now: true) && !b.add(9, "nobody", now: true) && !b.add(1, " ", now: false), "only to one that goes on")
    }

    static func askingAgain() {
        var b = book([1, 2])
        check(b.submit(mission(1), canRepeat: true) == .running && b.jobs.count == 2, "a live mission is not started twice")
        b.change(1) { $0.stage = .failed; $0.artifact = app }
        check(b.submit(mission(1), canRepeat: false) == .finished && b.job(1)!.stage == .failed, "a repeated message starts nothing")
        check(b.submit(mission(1), canRepeat: true) == .again, "asking again builds again")
        check(b.job(1)!.tries == 2 && b.job(1)!.artifact == nil && b.jobs.map(\.id) == [2, 1], "from the start, behind what waits")
        b.change(1) { $0.stage = .installed }
        check(b.submit(mission(1), canRepeat: true) == .again && b.job(1)!.tries == 3, "also after it was installed, then removed")
        b.refuse(1, "full")
        check(b.job(1)!.stage == .failed && b.job(1)!.detail == "full", "one that could not be saved is shown as failed")
    }

    static func lateReceipts() {
        var b = book([1])
        b.change(1) { $0.stage = .failed; $0.artifact = app; $0.detail = "The phone did not confirm it." }
        check(b.installed(1, attempt: 1) && b.job(1)!.stage == .installed && b.job(1)!.detail.isEmpty, "installed late is installed")
        check(!b.installed(1, attempt: 1), "twice is once")
        b = book([1])
        b.change(1) { $0.stage = .failed; $0.artifact = app }
        b.retry(1)
        check(!b.installed(1, attempt: 1) && b.job(1)!.stage == .ready, "an earlier try says nothing about this one")
        b = book([1])
        b.change(1) { $0.stage = .building }
        check(!b.installed(1, attempt: 1), "nothing is installed that was never built")
        check(!b.installed(7, attempt: 1), "or never asked for")
    }

    static func pairingAgain() {
        var b = book([1, 2, 3, 4])
        b.change(2) { $0.stage = .ready; $0.artifact = app }
        b.change(3) { $0.stage = .installed }
        b.change(4) { $0.stage = .building }
        b.retire()
        check(b.jobs.map(\.stage) == [.failed, .failed, .installed, .failed], "a new pairing starts with nothing going on")
        check(b.nextQueued == nil && b.nextReady == nil, "and starts and installs nothing")
        check(b.job(2)!.stopped == nil, "nobody stopped them")
        check(b.retry(2) && b.job(2)!.stage == .ready, "until its owner asks")
    }

    static func whatThePhoneIsTold() {
        check(MissionBook().snapshot().isEmpty, "no builds is an answer too")
        var b = book(Array(1...30))
        for n in 2...28 { b.change(UInt64(n)) { $0.stage = n % 2 == 0 ? .failed : .installed } }
        b.change(1) { $0.stage = .building }
        let rows = stages(b.snapshot())
        check(rows.count == 15 && rows.suffix(3) == ["1:building", "29:queued", "30:queued"], "every live build, however old: \(rows)")
        b.change(3) { $0.stage = .queued }
        b.change(3) { $0.stage = .failed }
        check(stages(b.snapshot()).contains("3:failed"), "an old mission that just ended is among the latest outcomes")
        b.stop(29)
        check(b.snapshot().first { $0["id"] as? UInt64 == 29 }?["stopped"] as? Bool == true, "stopped is not called failed")
        check(JSONSerialization.isValidJSONObject(b.snapshot()), "it goes on the wire")
        b = book([])
        _ = b.submit(mission(1, String(repeating: "Long ", count: 200)), canRepeat: true)
        check((b.snapshot()[0]["title"] as! String).count == 80, "a title is cut")
    }

    static func oldPhones() {
        var b = book([1, 2, 3])
        b.change(1) { $0.stage = .building }
        b.change(2) { $0.stage = .failed }
        b.change(3) { $0.stage = .installed }
        check(stages(b.messages(), "number").last == "1:building", "the last word is the live build")
        check(stages(b.messages(after: 2), "number") == ["2:failed", "1:building"], "also after another one failed")
        check(stages(b.messages(after: 1), "number") == ["1:building"], "once is enough")
        b.change(1) { $0.stage = .failed }
        check(stages(b.messages(after: 1), "number") == ["1:failed"], "with nothing live, the outcome")
        check(stages(b.messages(), "number").last == "3:installed", "and after reconnecting, the one that clears its tile")
        check(b.messages().allSatisfy { $0["t"] as? String == "mission_build" && $0["id"] == nil }, "in the old form")
    }

    static func askingForTheHello() {
        var w = HelloWatch()
        let t = Date()
        check(!w.ask(at: t), "nobody is connected")
        w.connected(at: t)
        check(!w.ask(at: t + 4) && w.ask(at: t + 5) && !w.ask(at: t + 14) && w.ask(at: t + 15), "it is asked for again until it comes")
        check(w.heard(), "the first of this connection")
        check(!w.heard(), "not a slow one's second")
        check(!w.ask(at: t + 999), "then no more")
        w.connected(at: t + 1000)
        check(w.heard(), "a new connection has a first of its own")
        w.connected(at: t + 1000)
        check(w.ask(at: t + 1005), "every connection needs its own")
    }

    static func resending() {
        var s = MissionSync()
        let t = Date()
        check(!s.again(at: t), "nothing to send")
        check(s.next(at: t) == 1 && !s.again(at: t + 4), "the phone has time to answer")
        check(s.again(at: t + 5) && !s.again(at: t + 20) && s.again(at: t + 35) && s.again(at: t + 3600), "then it goes again, and does not give up")
        check(s.next(at: t + 3600) == 2, "a change gets its own number")
        s.confirm(1)
        check(s.again(at: t + 3606), "an answer to the older one is not enough")
        s.confirm(9)
        check(s.again(at: t + 3700), "nor a number that was never sent")
        s.confirm(2)
        s.confirm(1)
        check(!s.again(at: t + 9999), "answered")
        check(BuildCardID.mission("ab", 1) != BuildCardID.mission("cd", 1), "two phones' cards differ")
    }
}
