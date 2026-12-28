// The OS Store's work on this Mac (docs/os-store.md). The phone asks for it over the link (apps/open/agent/src/store.rs):
// build the system for a list of changes, get something that was made here ready for the store, put it there. This runs
// tools/os_store.py of the VioletOS checkout, says how far it is, and puts a finished system where the phone starts it:
// under the emulator, or on a real phone by OwnerOSInstaller, which has its owner asked there. One job at a time, main queue only.
import Foundation

final class OSStoreHost {
    /// What it needs of the app around it. The tests bring their own.
    struct Around {
        /// The VioletOS checkout systems are built from.
        var checkout: () -> URL?
        /// The Python and the environment the tool runs in.
        var tools: () -> (python: String, environment: [String: String])
        var send: (_ phoneKey: String, _ message: [String: Any]) -> Void
        var picture: (_ phoneKey: String, _ name: String, _ data: Data) -> Void
        /// Put a system under the emulator and start it again; none: Violet as it came.
        var start: (_ system: System?) async throws -> Void
        /// A system for a real phone, signed and sent. `done` once the phone knows of it, or why not.
        var hand: (_ image: OwnerOSBuild.Image, _ id: String, _ title: String, _ phoneKey: String, _ done: @escaping (Bool, String) -> Void) -> Void
        /// The person's GitHub name, and the store's service.
        var owner: () async -> String?
        var service: () -> URL?
        /// The phones that are linked now.
        var phones: () -> [String]
        /// Whether this app came with another Violet than the one under the store's system in the emulator.
        var renewed: () -> Bool
        var log: (String) -> Void
        /// Where VioletOS's source is kept on a Mac without a checkout, and where it comes from. (No folder of it may
        /// have a space in its name: the kernel's build knows none.)
        var own = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Library/Caches/VioletOS/source", isDirectory: true)
        var origin = "https://github.com/Immortal-Protocols/VioletOS.git"
    }

    /// A system for the emulator, as the tool keeps it.
    struct System: Codable, Equatable {
        let id: String
        let title: String
        let files: [String: String]
    }

    struct Job: Codable, Equatable {
        let id: String
        let phoneKey: String
        let emulator: Bool
        let how: String
        let about: String
        var title: String
        var state = "working"
        var pct = 0
        var step = 0
        var message = ""
        /// What the phone will be without in this system, said before it restarts.
        var note: String?
        /// The name of its list: what the phone says it runs once it does.
        var list = ""
        var system: System?
    }

    /// What the emulator runs of the store's, and what it ran before that.
    private struct Kept: Codable {
        var job: Job?
        var runs: System?
        var before: System?
        /// Started and not yet heard from.
        var starting = false
    }

    static let steps = ["read", "build", "start", "record"]
    /// The store's service, once it is online (tools/os-store/worker.mjs); none yet.
    static let service = ""
    static let noSource = "Your Mac could not get VioletOS’s source. Is it online?"

    private let around: Around
    private let folder: URL
    private var kept = Kept()
    private var run: OwnerOSBuild.Run?
    /// The page of what is being put into the store, sent with each word about it.
    private var page: [String: Any]?
    /// Pictures the phone has: a name and when the file was written.
    private var sent: [String: Date] = [:]

    private var record: URL { folder.appendingPathComponent("store.json") }
    /// What was made on this Mac: a folder each, violet.json, change.patch and phone.png.
    var made: URL { folder.appendingPathComponent("made", isDirectory: true) }
    var job: Job? { kept.job }

    init(support: URL, around: Around) {
        self.around = around
        folder = support.appendingPathComponent("os-store", isDirectory: true)
        if let data = try? Data(contentsOf: record), let was = try? JSONDecoder().decode(Kept.self, from: data) { kept = was }
        // (a build ended with this app; what was finished is still there)
        if kept.job?.state == "working" { kept.job = nil }
    }

    // MARK: what the phone asks

    func receive(_ o: [String: Any], phoneKey: String, emulator: Bool, version: Int?) {
        let text = { (k: String) in o[k] as? String ?? "" }
        switch text("ask") {
        case "hello": hello(o, phoneKey: phoneKey)
        case "mine": tellMade(phoneKey)
        case "build":
            guard let list = o["list"] as? [[String: Any]], begin(Job(id: text("job"), phoneKey: phoneKey, emulator: emulator, how: text("how"), about: text("about"), title: text("title"))) else { return }
            build(list, version: version ?? 0)
        case "prepare":
            guard begin(Job(id: text("job"), phoneKey: phoneKey, emulator: emulator, how: "publish", about: text("id"), title: text("title"))) else { return }
            prepare(text("id"))
        case "words": words(o)
        case "picture": picture(o)
        case "publish": publish(o)
        case "restart": restart()
        case "undo": undo(phoneKey)
        case "star": star(text("repo"), on: o["on"] as? Bool ?? true, wish: text("as"), phoneKey: phoneKey)
        case "cancel":
            run?.cancel()
            run = nil
            update { $0 = nil }
        default: break
        }
    }

    /// The star was tapped on the phone: on GitHub it is given, or taken back, in the name of who is signed in there. The phone
    /// showed it at once; `wish` is what it calls this tap, and with it it hears how it stands.
    private func star(_ repo: String, on: Bool, wish: String, phoneKey: String) {
        Task { @MainActor [weak self] in
            guard let self else { return }
            var ok = false
            if await self.source() != nil {
                do {
                    _ = try await self.command(["star", repo] + (on ? [] : ["--off"])).lines { _ in }
                    ok = true
                } catch { self.around.log("os store: the star for \(repo) stays as it was: \(error.localizedDescription)") }
            }
            guard !wish.isEmpty else { return }
            self.tellMade(phoneKey, star: ["repo": repo, "on": ok == on, "ok": ok, "as": wish])
        }
    }

    /// This app starts. When it is a newer one, with a newer Violet, the emulator runs that: as on a phone after an update,
    /// Home says what it is without, and the store puts it back with one key.
    func appStarts() {
        guard let was = kept.runs, around.renewed() else { return }
        put(nil) { [weak self] in
            self?.kept.before = was
            self?.save()
        }
    }

    /// This app ends: the compilers must not outlive it.
    func appEnds() {
        run?.cancel()
        run = nil
    }

    private func begin(_ job: Job) -> Bool {
        guard !job.id.isEmpty else { return false }
        guard run == nil else {
            around.send(job.phoneKey, ["t": "store_job", "id": job.id, "state": "failed", "message": "Your Mac is building another system. Try again when it is done."])
            return false
        }
        page = nil
        update { $0 = job }
        return true
    }

    /// The phone is there. It says what it runs, which is the only way to know that a restart brought it.
    private func hello(_ o: [String: Any], phoneKey: String) {
        sent = [:]
        tellMade(phoneKey)
        let runs = o["system"] as? String ?? "", waits = o["job"] as? String ?? ""
        if kept.starting {
            kept.starting = false
            if runs == kept.runs?.id ?? "" || kept.runs == nil {
                around.log("os store: the emulator runs \(runs.isEmpty ? "Violet as it came" : runs)")
            } else {
                // (the emulator went back by itself: what it ran before is what it runs)
                around.log("os store: the emulator runs \(runs) and not \(kept.runs?.id ?? "")")
                (kept.runs, kept.before) = (kept.before, nil)
            }
            save()
        }
        if let job = kept.job, job.phoneKey == phoneKey {
            if job.state == "restart", !job.list.isEmpty, job.list == runs { return update { $0 = nil } }
            if job.id == waits { return tell() }
        }
        if !waits.isEmpty, ["asked", "working", "allow"].contains(o["state"] as? String ?? "") {
            around.send(phoneKey, ["t": "store_job", "id": waits, "state": "failed", "message": "Your Mac stopped before it was done. Try again."])
        }
    }

    // MARK: a system

    private func build(_ list: [[String: Any]], version: Int) {
        guard let job = kept.job else { return }
        let changes = list.compactMap { c -> [String: String]? in
            guard let repo = c["repo"] as? String, let commit = c["commit"] as? String else { return nil }
            return ["repo": repo, "commit": commit]
        }
        let asked = folder.appendingPathComponent("list.json")
        guard let data = try? JSONSerialization.data(withJSONObject: ["changes": changes]), (try? data.write(to: asked)) != nil else { return fail("The list could not be written.") }
        var arguments = ["build", "--list", asked.path, "--target", job.emulator ? "qemu" : "fogona"]
        if !job.emulator { arguments += ["--version", String(version)] }
        // (a Mac without a checkout builds from the source of the very VioletOS the phone has)
        if around.checkout() == nil { arguments += ["--release", String(version)] }
        tool(arguments) { [weak self] o in
            guard let self else { return }
            guard let files = o["files"] as? [String: String], let id = o["id"] as? String else { return self.fail("The build ended without a system.") }
            self.around.log("os store: \(job.how) \(job.title): list \(id), \(o["cached"] as? Bool == true ? "built before" : "built in \(o["seconds"] ?? "?") s")")
            if job.emulator {
                let system = System(id: id, title: job.title, files: files)
                return self.update { j in
                    j?.system = system
                    j?.list = id
                    j?.state = "restart"
                    j?.pct = 100
                    j?.message = ""
                }
            }
            let lacks = Self.lacks(o["warnings"] as? [String] ?? [])
            self.update { $0?.list = id; $0?.pct = 78; $0?.message = "Sending it to your phone"; $0?.note = lacks }
            guard let path = files["owner-os.img"], let image = try? Self.image(o, path: path) else { return self.fail("The build ended without an image.") }
            self.around.hand(image, job.id, job.title, job.phoneKey) { ok, why in if !ok { self.fail(why) } }
        }
    }

    private static func image(_ o: [String: Any], path: String) throws -> OwnerOSBuild.Image {
        let file = URL(fileURLWithPath: path), measured = try OwnerOSBundle.measure(file)
        return OwnerOSBuild.Image(file: file, size: measured.size, sha256: LocalMacOverlaySigner.encodeHex(measured.sha256), version: o["version"] as? Int ?? 0, warnings: o["warnings"] as? [String] ?? [])
    }

    /// "No cellular data: … is missing." (tools/owner_os.py `left_out`) as a sentence for who holds the phone.
    static func lacks(_ warnings: [String]) -> String? {
        let what = warnings.compactMap { w in w.hasPrefix("No ") ? w.split(separator: ":").first.map { "no " + $0.dropFirst(3) } : nil }
        return what.isEmpty ? nil : "This system has \(what.formatted(.list(type: .and).locale(Locale(identifier: "en_GB")))): your Mac does not have the files for it."
    }

    /// The person tapped Restart in the emulator: it starts with the system that was built.
    private func restart() {
        guard let job = kept.job, job.emulator, job.state == "restart", let system = job.system else { return }
        let was = kept.runs
        put(system) { [weak self] in
            guard let self else { return }
            // (going back is not something to undo to: the way before stays what it was)
            self.kept.before = was
            self.save()
        }
    }

    /// Undo on Home: the system from before, as it was.
    private func undo(_ phoneKey: String) {
        guard run == nil else { return }
        let was = kept.runs
        put(kept.before) { [weak self] in
            self?.kept.before = was
            self?.save()
        }
    }

    private func put(_ system: System?, _ done: @escaping () -> Void) {
        around.log("os store: the emulator starts \(system.map { "\($0.title) (\($0.id))" } ?? "Violet as it came")")
        Task { @MainActor [weak self] in
            guard let self else { return }
            do {
                self.kept.starting = true
                try await self.around.start(system)
                self.kept.runs = system
                done()
            } catch {
                self.kept.starting = false
                self.fail("The emulator could not start it: \(error.localizedDescription)")
            }
        }
    }

    // MARK: what was made here

    private func tellMade(_ phoneKey: String, star: [String: Any]? = nil) {
        Task { @MainActor [weak self] in
            guard let self, let list = try? await self.command(["made", "--made", self.made.path]).lines({ _ in })["made"] as? [[String: Any]] else { return }
            let shown = list.map { m -> [String: Any] in
                var m = m
                let id = m["id"] as? String ?? ""
                // (of each its first picture: all of them go with its page)
                m["pictures"] = nil
                if let path = m["picture"] as? String, !path.isEmpty { m["picture"] = self.sendPicture(id, path, phoneKey) }
                return m
            }
            var word: [String: Any] = ["t": "store_mine", "made": shown]
            if let star { word["star"] = star }
            self.around.send(phoneKey, word)
        }
    }

    /// A picture goes to the phone once, and again when it was taken anew. Where the phone keeps it.
    private func sendPicture(_ id: String, _ path: String, _ phoneKey: String) -> String {
        let written = (try? FileManager.default.attributesOfItem(atPath: path)[.modificationDate] as? Date) ?? .distantPast
        // (a new name for a new picture: the phone reads each once. The first is the change's own, the others say which they are)
        let file = URL(fileURLWithPath: path).deletingPathExtension().lastPathComponent
        let which = file == "phone" ? "" : "-" + file.filter { $0.isASCII && ($0.isLetter || $0.isNumber) }
        let name = "\(id)\(which)-\(Int(written.timeIntervalSince1970) % 100_000)"
        if sent[name] != written, let data = FileManager.default.contents(atPath: path) {
            sent[name] = written
            around.picture(phoneKey, name, data)
        }
        return "/tmp/.osstore.p.\(name)"
    }

    /// One of the folders of `made`, by its plain name.
    private func one(_ id: String) -> URL? {
        guard !id.isEmpty, id.allSatisfy({ $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-") }) else { return nil }
        let at = made.appendingPathComponent(id, isDirectory: true)
        return FileManager.default.fileExists(atPath: at.path) ? at : nil
    }

    private func prepare(_ id: String) {
        guard let at = one(id) else { return fail("It is not on this Mac any more.") }
        tool(["prepare", at.path]) { [weak self] o in self?.showPage(o, state: "page") }
    }

    private func showPage(_ o: [String: Any], state: String) {
        guard let job = kept.job else { return }
        var shown = o.filter { ["id", "kind", "name", "line", "text", "category", "sign", "size", "when", "repo", "here"].contains($0.key) }
        if let path = o["picture"] as? String, !path.isEmpty { shown["picture"] = sendPicture(job.about, path, job.phoneKey) }
        // its pictures in order, and the one that was taken just now: what each is called here, and where the phone has it
        let one = { (p: [String: Any]) -> [String: String]? in
            guard let name = p["name"] as? String, let path = p["path"] as? String else { return nil }
            return ["name": name, "at": self.sendPicture(job.about, path, job.phoneKey)]
        }
        shown["pictures"] = (o["pictures"] as? [[String: Any]] ?? []).compactMap(one)
        if let shot = (o["shot"] as? [String: Any]).flatMap(one) { shown["shot"] = shot }
        page = shown
        let was = kept.job
        update { $0?.state = state; $0?.pct = 100; $0?.message = "" }
        // (the page is another one, though the job stands as it did)
        if kept.job == was { tell() }
        tellMade(job.phoneKey)
    }

    /// What is a person's own on their page: its words, its category, its pictures by their names here, in order.
    private func wordArguments(_ o: [String: Any], _ at: URL) -> [String] {
        let words = ["name", "line", "text", "category"].reduce(["words", at.path]) { a, k in (o[k] as? String).map { a + ["--" + k, $0] } ?? a }
        return (o["pictures"] as? [String] ?? []).reduce(words) { $0 + ["--picture", $1] }
    }

    private func words(_ o: [String: Any]) {
        guard let job = kept.job, job.how == "publish", let at = one(job.about), run == nil else { return }
        tool(wordArguments(o, at)) { [weak self] o in self?.showPage(o, state: "page") }
    }

    /// One more picture for that page, of the application the person chose (none: Home). It is theirs once they keep the page.
    private func picture(_ o: [String: Any]) {
        guard let job = kept.job, job.how == "publish", let at = one(job.about), run == nil else { return }
        let open = o["open"] as? String ?? ""
        update { $0?.state = "working"; $0?.pct = 5; $0?.message = "Opening it on a test phone" }
        tool(["shoot", at.path] + (open.isEmpty ? [] : ["--open", open])) { [weak self] o in self?.showPage(o, state: "page") }
    }

    /// The words as they stand on the page, then GitHub, then the store's list.
    private func publish(_ o: [String: Any]) {
        guard let job = kept.job, job.how == "publish", let at = one(job.about), run == nil else { return }
        update { $0?.state = "working"; $0?.pct = 5; $0?.message = "Putting it on GitHub" }
        tool(wordArguments(o, at)) { [weak self] page in
            Task { @MainActor in
                guard let self, self.kept.job?.id == job.id else { return }
                guard let owner = await self.around.owner() else {
                    return self.fail("Connect GitHub in Violet Agent on your Mac first: Settings, Accounts.")
                }
                var arguments = ["publish", at.path, "--owner", owner]
                if let place = self.around.tools().environment["VIOLET_OS_STORE_GITHUB"] { arguments += ["--remote", "file://\(place)/{repo}"] }
                self.tool(arguments) { there in
                    Task { @MainActor in
                        if let why = await self.add(there["repo"] as? String ?? "") { return self.fail(why) }
                        self.around.log("os store: \(there["repo"] ?? "") is in the store")
                        self.showPage(page, state: "published")
                    }
                }
            }
        }
    }

    /// Tell the store's service. It finds new repositories by itself too, a little later: no answer is no failure.
    private func add(_ repo: String) async -> String? {
        guard let service = around.service() else { return nil }
        var ask = URLRequest(url: service.appendingPathComponent("add"), timeoutInterval: 20)
        ask.httpMethod = "POST"
        ask.httpBody = try? JSONSerialization.data(withJSONObject: ["repo": repo])
        guard let (data, answer) = try? await URLSession.shared.data(for: ask), (answer as? HTTPURLResponse)?.statusCode == 400 else { return nil }
        let why = (try? JSONSerialization.jsonObject(with: data) as? [String: Any])?["error"] as? String
        return why.map { "The store did not take it: \($0)" }
    }

    // MARK: for the agent that makes changes (AgentModel `get_os_change`, `save_os_change`)

    /// VioletOS's own source in `folder`, with the change of `repo` in it when one is named; what it is, in words for the agent.
    func open(_ repo: String, into folder: URL) async -> (Bool, String) {
        guard await source() != nil else { return (false, Self.noSource) }
        let clean = repo.replacingOccurrences(of: "https://", with: "").replacingOccurrences(of: "github.com/", with: "").trimmingCharacters(in: CharacterSet(charactersIn: "/ "))
        do {
            let o = try await command(["mod"] + (clean.isEmpty ? [] : [clean]) + ["--into", folder.path]).lines { _ in }
            guard clean.isEmpty == false else { return (true, "VioletOS's source is in os-changes/\(folder.lastPathComponent). Nothing is changed in it yet.") }
            let files = (o["files"] as? [String] ?? []).joined(separator: ", ")
            return (true, """
            VioletOS's source with \(o["name"] ?? clean) in it is in os-changes/\(folder.lastPathComponent). \
            It is by \(clean): \(o["line"] ?? "") \(o["text"] ?? "") Category \(o["category"] ?? "Other"), part \(o["part"] ?? "other"), sign \(o["sign"] ?? "system"), \
            picture steps \(o["show"] ?? []). It changes: \(files). Your edits go on top; pass mod "\(clean)" to save_os_change.
            """)
        } catch { return (false, error.localizedDescription) }
    }

    /// The edits in `folder` as a change of the person's: saved, built, started on a test phone, photographed. The phone's store then shows it.
    func save(_ a: [String: Any], from folder: URL, progress: @escaping (String) -> Void) async -> (Bool, String) {
        try? FileManager.default.createDirectory(at: made, withIntermediateDirectories: true)
        var arguments = ["save", "--from", folder.path, "--made", made.path]
        for k in ["name", "line", "text", "category", "part", "sign", "mod"] { if let v = a[k] as? String, !v.isEmpty { arguments += ["--" + k, v] } }
        for step in a["show"] as? [String] ?? [] { arguments += ["--show", step] }
        do {
            let saved = try await command(arguments).lines { _ in }
            guard let at = saved["folder"] as? String, let id = saved["id"] as? String else { return (false, "It could not be saved.") }
            for turn in 0... {
                let run = command(["prepare", at])
                do {
                    _ = try await run.lines { o in if let m = o["message"] as? String { DispatchQueue.main.async { progress(m) } } }
                    break
                } catch {
                    // (one build at a time on a Mac: the phone may be installing something)
                    guard error.localizedDescription.hasPrefix("Another system is being built"), turn < 60 else {
                        return (false, [error.localizedDescription, run.last["said"] as? String, (run.last["log"] as? String).map { "The whole log: \($0)" }].compactMap { $0 }.joined(separator: " "))
                    }
                    try? await Task.sleep(nanoseconds: 5_000_000_000)
                }
            }
            around.log("os store: \(saved["name"] ?? id) was made here")
            around.phones().forEach { tellMade($0) }
            return (true, "\(saved["name"] ?? id) builds and starts. Its picture is \(at)/phone.png. It is in the phone's OS Store under the plus: the person installs it or puts it in the store there.")
        } catch { return (false, error.localizedDescription) }
    }

    // MARK: the tool, and what the phone hears

    /// The checkout systems are built from: the person's own, else the one this app fetched.
    private var checkout: URL? {
        [around.checkout(), around.own].compactMap { $0 }.first { FileManager.default.fileExists(atPath: $0.appendingPathComponent("tools/os_store.py").path) }
    }

    /// The same, fetched now when there is none (about 130 MB, once).
    private func source() async -> URL? {
        if let checkout { return checkout }
        let own = around.own, part = own.deletingLastPathComponent().appendingPathComponent("source.part", isDirectory: true)
        let git = Process()
        git.executableURL = URL(fileURLWithPath: "/usr/bin/git")
        git.arguments = ["-c", "core.hooksPath=/dev/null", "clone", "-q", "--depth", "1", "--no-tags", around.origin, part.path]
        git.environment = around.tools().environment
        (git.standardOutput, git.standardError) = (FileHandle.nullDevice, FileHandle.nullDevice)
        around.log("os store: getting VioletOS's source")
        let ok = await Task.detached { () -> Bool in
            let files = FileManager.default
            try? files.removeItem(at: part)
            try? files.createDirectory(at: part.deletingLastPathComponent(), withIntermediateDirectories: true)
            guard (try? git.run()) != nil else { return false }
            git.waitUntilExit()
            try? files.removeItem(at: own)
            return git.terminationStatus == 0 && (try? files.moveItem(at: part, to: own)) != nil
        }.value
        around.log("os store: VioletOS's source \(ok ? "is there" : "could not be fetched")")
        return checkout
    }

    private func command(_ arguments: [String]) -> OwnerOSBuild.Run {
        let checkout = self.checkout ?? URL(fileURLWithPath: "/nowhere")
        let (python, environment) = around.tools()
        var all = arguments
        if arguments.first == "star", let place = environment["VIOLET_OS_STORE_GITHUB"] { all += ["--remote", "file://\(place)/{repo}"] }
        if ["build", "prepare", "shoot", "mod"].contains(arguments.first) {
            // (in the checkout: the kernel's build knows no folder with a space in its name)
            all += ["--source", checkout.path, "--work", checkout.appendingPathComponent("build/os-store").path]
            if let place = environment["VIOLET_OS_STORE_GITHUB"] { all += ["--remote", "file://\(place)/{repo}"] }
            if let skip = environment["VIOLET_OS_STORE_SKIP"] { all += ["--skip", skip] }
            if let base = environment["VIOLET_OS_STORE_BASE"] { all += ["--base", base] }
        }
        return OwnerOSBuild.Run(checkout: checkout, tool: "os_store.py", python: python, environment: environment, arguments: all)
    }

    private func tool(_ arguments: [String], _ done: @escaping ([String: Any]) -> Void) {
        guard let job = kept.job else { return }
        guard checkout != nil else {
            update { $0?.pct = 1; $0?.message = "Getting Violet’s source, this once" }
            Task { @MainActor [weak self] in
                let there = await self?.source()
                guard let self, self.kept.job?.id == job.id else { return }
                if there == nil { self.fail(Self.noSource) } else { self.tool(arguments, done) }
            }
            return
        }
        try? FileManager.default.createDirectory(at: made, withIntermediateDirectories: true)
        let mine = command(arguments)
        run = mine
        Task { @MainActor [weak self] in
            // False once it was called off; whoever did that knows.
            let current = { self?.run === mine && self?.kept.job?.id == job.id }
            do {
                let last = try await mine.lines { o in
                    guard let pct = o["pct"] as? Int, o["files"] == nil else { return }
                    DispatchQueue.main.async {
                        guard current() else { return }
                        // (to 78: a real phone still has to get it; and it only goes forward)
                        let now = max(self?.kept.job?.pct ?? 0, job.emulator || job.how == "publish" ? min(pct, 99) : pct * 78 / 100)
                        self?.update { j in
                            j?.pct = now
                            j?.message = o["message"] as? String ?? ""
                            if let at = Self.steps.firstIndex(of: o["step"] as? String ?? "") { j?.step = at }
                        }
                    }
                }
                guard let self, current() else { return }
                self.run = nil
                done(last)
            } catch {
                guard let self, current() else { return }
                self.run = nil
                if let said = mine.last["said"] as? String { self.around.log("os store: \(said) (\(mine.last["log"] ?? "no log"))") }
                self.fail(error.localizedDescription, conflict: mine.last["conflict"] as? [String])
            }
        }
    }

    func fail(_ why: String, conflict: [String]? = nil) {
        guard let job = kept.job else { return }
        around.log("os store: \(job.how) \(job.title) failed: \(why)")
        var word: [String: Any] = ["t": "store_job", "id": job.id, "state": "failed", "how": job.how, "about": job.about, "title": job.title, "pct": 0, "message": why]
        if let conflict { word["conflict"] = conflict }
        if let page { word["page"] = page }
        around.send(job.phoneKey, word)
        // (what was made and photographed keeps its page: it can be tried again from there)
        if job.how == "publish", page != nil {
            kept.job?.state = "failed"
            kept.job?.message = why
        } else {
            kept.job = nil
        }
        save()
    }

    private func update(_ change: (inout Job?) -> Void) {
        let was = kept.job
        change(&kept.job)
        guard kept.job != was else { return }
        if kept.job?.state != was?.state || kept.job == nil { save() }
        tell()
    }

    private func tell() {
        guard let job = kept.job else { return }
        var word: [String: Any] = ["t": "store_job", "id": job.id, "state": job.state, "how": job.how, "about": job.about, "title": job.title,
                                   "pct": job.pct, "step": job.step, "message": job.message, "system": job.list]
        if let page { word["page"] = page }
        if let note = job.note { word["note"] = note }
        around.send(job.phoneKey, word)
    }

    private func save() {
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        if let data = try? JSONEncoder().encode(kept) { try? data.write(to: record, options: .atomic) }
    }
}
