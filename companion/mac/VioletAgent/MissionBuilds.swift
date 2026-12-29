import Foundation

/// A submission from the built-in Missions app. The typed form also supports
/// already-installed phones that submit a mission over the original handoff.
struct AppMission {
    let number: UInt64
    let title: String
    let brief: String

    init?(brief: String) {
        let lines = brief.split(separator: "\n", omittingEmptySubsequences: false)
        let prefix = "VioletOS Mission #"
        guard lines.count >= 3, lines[0].hasPrefix(prefix),
              lines[1].hasPrefix("Category: Apps | Tier: "),
              lines[2].hasPrefix("Issue: https://"),
              let divider = lines[0].range(of: ": "),
              let number = UInt64(lines[0].dropFirst(prefix.count).prefix(upTo: divider.lowerBound)),
              number > 0 else { return nil }
        let title = lines[0][divider.upperBound...].trimmingCharacters(in: .whitespaces)
        guard !title.isEmpty else { return nil }
        self.number = number
        self.title = title
        self.brief = brief
    }
}

struct MissionBuild: Codable, Identifiable {
    enum Stage: String, Codable {
        case queued, building, ready, installing, installed, failed

        var label: String {
            switch self {
            case .queued: return "Queued"
            case .building: return "Creating app…"
            case .ready: return "Ready · waiting for phone"
            case .installing: return "Installing app…"
            case .installed: return "Installed"
            case .failed: return "Needs attention"
            }
        }
    }

    struct Artifact: Codable {
        let name: String
        let title: String
    }

    let id: UInt64
    let title: String
    let brief: String
    let created: Date
    var stage: Stage = .queued
    var detail = ""
    var artifact: Artifact?
    // Optional, and no new stage words: an older Violet Agent reads the whole history or none of it.
    /// Which try this is: retrying or asking again starts the next one. Nothing reported for an earlier try counts.
    var attempt: Int?
    /// The person ended it. Its stage is `failed`, which older apps and phones also understand.
    var stopped: Bool?
    /// When it reached its stage.
    var since: Date?
    /// What the person added while it was built: part of what is asked for from then on.
    var more: [String]?
    /// What is to be done once this one is on the phone.
    var after: [String]?
    /// It is built and waits for its owner's yes before it goes on the phone.
    var held: Bool?
    /// Not an app but a change to the phone's own system: what it is called among the things made here (OSStoreHost).
    /// The phone's OS Store puts it on.
    var change: String?

    init(_ mission: AppMission) {
        id = mission.number
        title = mission.title
        brief = mission.brief
        created = Date()
    }

    var live: Bool { stage != .installed && stage != .failed }
    var tries: Int { attempt ?? 1 }
    /// What the builder is asked for.
    var request: String {
        guard let more, !more.isEmpty else { return brief }
        return brief + "\n\nThe owner added since, and it counts over what stands above:\n" + more.map { "- \($0)" }.joined(separator: "\n")
    }
    /// Once the phone has the app's bytes it installs them, so only an earlier stage can be stopped.
    var canStop: Bool { live && stage != .installing }

    // Stored dates need to survive a restart, including the order of pending deliveries.
    // Every stored field must be listed: one that is not is dropped without an error.
    private enum CodingKeys: String, CodingKey {
        case id, title, brief, created, stage, detail, artifact, attempt, stopped, since, more, after, held, change
    }
}

/// One thing that was done for a build, in plain words, and when it began.
struct BuildStep: Equatable {
    let text: String
    let at: Date
    /// A few lines it changed, as they stand in the diff.
    var lines: [String] = []

    /// At most eight lines out of a diff: where something changed first, with a line before it. Never one that looks
    /// like a key.
    static func excerpt(_ diff: String) -> [String] {
        let head = ["diff ", "index ", "--- ", "+++ ", "@@", "\\", "new file", "deleted file", "similarity", "rename "]
        let all = diff.components(separatedBy: "\n").filter { l in !head.contains { l.hasPrefix($0) } }
        let changed = { (l: String) in (l.hasPrefix("+") || l.hasPrefix("-")) && l.dropFirst().contains { !$0.isWhitespace } }
        // (a new file comes without marks: all of it is new)
        let marked = all.contains(where: changed) ? all : all.filter { !$0.isEmpty }.map { "+" + $0 }
        guard let first = marked.firstIndex(where: changed) else { return [] }
        let from = first > 0 && !marked[first - 1].trimmingCharacters(in: .whitespaces).isEmpty ? first - 1 : first
        let some = marked[from...].filter { !$0.dropFirst().allSatisfy(\.isWhitespace) && !secret($0) }.prefix(8)
        guard some.contains(where: changed) else { return [] }
        let body = some.map { (String($0.prefix(1)), String($0.dropFirst()).replacingOccurrences(of: "\t", with: "    ")) }
        let indent = body.map { $0.1.prefix { $0 == " " }.count }.min() ?? 0
        return body.map { mark, text in (["+", "-"].contains(mark) ? mark : " ") + " " + String(text.dropFirst(indent).prefix(60)) }
    }

    /// Long unbroken runs of letters and digits, and lines that name a secret, are left out whatever they are.
    static func secret(_ line: String) -> Bool {
        let low = line.lowercased()
        if ["token", "secret", "password", "passwd", "api_key", "apikey", "api-key", "private_key", "authorization", "bearer ", "begin rsa", "begin openssh", "credential"].contains(where: low.contains) { return true }
        return line.split { !($0.isLetter || $0.isNumber || "_-+/=".contains($0)) }.contains { run in
            run.count >= 24 && run.contains(where: \.isNumber) && run.contains(where: \.isLetter)
        }
    }

    /// Which step of its plan a builder says is finished (`HandsetPlan.mission`): the last it names.
    static func finished(_ report: String) -> Int? {
        guard report.hasPrefix("running "), let at = report.range(of: "step-done-", options: .backwards) else { return nil }
        return Int(report[at.upperBound...].prefix { $0.isASCII && $0.isNumber }).flatMap { (1...7).contains($0) ? $0 : nil }
    }

    /// How many steps the plan has that a build was asked for with (`HandsetPlan.mission`).
    static func planned(_ brief: String) -> Int {
        guard brief.contains("step-done-") else { return 0 }
        return brief.split(whereSeparator: \.isNewline).filter { $0.prefix(3).range(of: "^[1-7]\\. ", options: .regularExpression) != nil }.count
    }

    /// What a builder reports of its work, as a person would say it. Codex names a command, files or a tool; the
    /// others write a line of their own. Nil when it says nothing.
    static func plain(_ report: String) -> String? {
        let line = report.split(whereSeparator: \.isNewline).first.map(String.init)?.trimmingCharacters(in: .whitespaces) ?? ""
        if line.hasPrefix("running ") { return command(String(line.dropFirst(8))) }
        if line.hasPrefix("editing ") {
            let files = line.dropFirst(8).components(separatedBy: ", ").filter { !$0.isEmpty }
            switch files.count {
            case 0: return "Writing it"
            case 1: return "Writing \(files[0])"
            case 2: return "Writing \(files[0]) and \(files[1])"
            default: return "Writing \(files.count) files"
            }
        }
        if line.hasPrefix("calling ") {
            let tool = String(line.dropFirst(8))
            let known = ["install_app": "Handing it over", "deploy_backend": "Putting its server online", "get_github_app": "Fetching it from GitHub",
                         "get_os_change": "Opening the change", "save_os_change": "Saving the change"]
            return known[tool] ?? "Using \(tool.replacingOccurrences(of: "_", with: " "))"
        }
        let words = line.trimmingCharacters(in: CharacterSet(charactersIn: ". …"))
        guard let first = words.first else { return nil }
        return String((first.uppercased() + words.dropFirst()).prefix(80))
    }

    private static func command(_ text: String) -> String {
        // `/bin/zsh -lc "cd app && cargo build"`: what counts is what it does, a build before a look at a file
        let words = text.split { !($0.isLetter || $0.isNumber || $0 == "_" || $0 == "-") }.map(String.init)
        let has = { (names: Set<String>) in words.contains { names.contains($0) } }
        if has(["test", "tests", "pytest", "unittest"]) { return "Testing it" }
        if has(["cargo", "rustc", "make", "build", "py_compile", "agent_build", "xcodebuild", "swiftc"]) { return "Building it" }
        if has(["screenshot", "emulator"]) { return "Trying it on a test phone" }
        if has(["curl", "wget"]) { return "Looking something up" }
        if has(["cat", "ls", "rg", "grep", "sed", "head", "tail", "find", "git", "tree", "wc", "nl"]) { return "Reading the code" }
        return "Working on it"
    }
}

struct MissionBuildStore {
    let directory: URL

    /// A build that makes no sense does not cost the others: `damaged` says that there was one.
    func load() throws -> (jobs: [MissionBuild], damaged: Bool) {
        guard FileManager.default.fileExists(atPath: index.path) else { return ([], false) }
        let rows = try JSONDecoder().decode([Row].self, from: Data(contentsOf: index))
        let jobs = rows.compactMap(\.job)
        return (jobs, jobs.count < rows.count)
    }

    private struct Row: Decodable {
        let job: MissionBuild?
        init(from decoder: Decoder) throws { job = try? MissionBuild(from: decoder) }
    }

    /// Keeps a copy of a history that makes no sense, in part or as a whole. The next `save` takes its place; until
    /// one succeeds the original is still there to be read again.
    func setAside() throws {
        try FileManager.default.linkItem(at: index, to: directory.appendingPathComponent("jobs-unreadable-\(UUID().uuidString.prefix(8)).json"))
    }

    func save(_ jobs: [MissionBuild]) throws {
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        try JSONEncoder().encode(jobs).write(to: index, options: .atomic)
    }

    func saveArtifact(_ data: Data, for job: UInt64) throws {
        try data.write(to: artifact(for: job), options: .atomic)
    }

    /// What the test phone showed: `after`, the thing as it was finished, and `before`, as it was until then.
    func picture(_ which: String, of job: UInt64) -> URL { directory.appendingPathComponent("\(job)-\(which).png") }
    private func picture(ofApp name: String) -> URL { directory.appendingPathComponent("app-\(name).png") }

    /// Keeps the picture of a finished app, and the one of the same app from before, if there is one.
    func keep(picture: URL?, of job: UInt64, app: String) {
        let files = FileManager.default
        for which in ["after", "before"] { try? files.removeItem(at: self.picture(which, of: job)) }
        guard let picture, files.fileExists(atPath: picture.path) else { return }
        try? files.createDirectory(at: directory, withIntermediateDirectories: true)
        try? files.copyItem(at: picture, to: self.picture("after", of: job))
        if files.fileExists(atPath: self.picture(ofApp: app).path) { try? files.copyItem(at: self.picture(ofApp: app), to: self.picture("before", of: job)) }
    }

    /// It is on the phone: what it looks like now is what comes before the next change of it.
    func installed(app: String, job: UInt64) {
        guard FileManager.default.fileExists(atPath: picture("after", of: job).path) else { return }
        try? FileManager.default.removeItem(at: picture(ofApp: app))
        try? FileManager.default.copyItem(at: picture("after", of: job), to: picture(ofApp: app))
    }

    func artifact(for job: UInt64) -> URL {
        directory.appendingPathComponent("\(job).app-package")
    }

    private var index: URL { directory.appendingPathComponent("jobs.json") }
}

/// What happens to a phone's builds, without the workers that do it. Memory always holds what happened, also when
/// the disk could not take it: the screens and the phone are told from here, and AgentModel saves it again later.
struct MissionBook {
    var jobs: [MissionBuild] = []
    /// What was done for each build since Violet Agent started, for the phone's page of it. Not kept on disk.
    private(set) var steps: [UInt64: [BuildStep]] = [:]
    /// How many steps of its plan the builder says are finished. Not kept on disk either.
    private(set) var done: [UInt64: Int] = [:]
    /// The pictures of builds by the names the phone has them under: `after`, and `before` where there was something.
    var pictures: [UInt64: [String: String]] = [:]

    enum Submission { case new, again, running, finished }

    func job(_ id: UInt64) -> MissionBuild? { jobs.first { $0.id == id } }
    var nextQueued: MissionBuild? { jobs.first { $0.stage == .queued } }
    var nextReady: MissionBuild? { jobs.first { $0.stage == .ready && $0.held != true } }

    @discardableResult
    mutating func change(_ id: UInt64, _ edit: (inout MissionBuild) -> Void) -> Bool {
        guard let i = jobs.firstIndex(where: { $0.id == id }) else { return false }
        let before = jobs[i].stage
        edit(&jobs[i])
        if jobs[i].stage != before {
            let now = Date()
            jobs[i].since = now
            // (the builder only tells what it does itself)
            switch jobs[i].stage {
            case .queued: (steps[id], done[id]) = (nil, nil)
            case .building:
                // (its plan stands there from the beginning, also with a builder that tells of no step)
                (steps[id], done[id]) = ([BuildStep(text: "Starting", at: now)], BuildStep.planned(jobs[i].brief) > 1 ? 0 : nil)
            case .installing: add(id, "Putting it on your phone", now); finishedAll(jobs[i])
            case .ready, .installed: finishedAll(jobs[i])
            case .failed: break
            }
        }
        return true
    }

    /// What was built is all of its plan.
    private mutating func finishedAll(_ job: MissionBuild) {
        if let n = done[job.id] { done[job.id] = max(n, BuildStep.planned(job.brief)) }
    }

    private mutating func add(_ id: UInt64, _ text: String, _ now: Date) {
        guard steps[id]?.last?.text != text else { return }
        steps[id] = Array(((steps[id] ?? []) + [BuildStep(text: text, at: now)]).suffix(24))
    }

    /// The builder does something else now. False when that is what it did already.
    @discardableResult
    mutating func did(_ id: UInt64, _ report: String, at now: Date = Date()) -> Bool {
        guard job(id)?.stage == .building else { return false }
        if let n = BuildStep.finished(report) {
            guard n > done[id] ?? 0 else { return false }
            done[id] = n
            return true
        }
        guard let text = BuildStep.plain(report), steps[id]?.last?.text != text else { return false }
        add(id, text, now)
        return true
    }

    /// The lines the last step changed.
    mutating func showed(_ id: UInt64, _ diff: String) {
        let lines = BuildStep.excerpt(diff)
        guard !lines.isEmpty, let at = steps[id]?.indices.last else { return }
        steps[id]?[at].lines = lines
    }

    /// An app that was built while talking, and is saved: it waits for its owner's yes like every other.
    mutating func hold(_ mission: AppMission, _ artifact: MissionBuild.Artifact) {
        var job = MissionBuild(mission)
        job.artifact = artifact
        job.stage = .ready
        job.held = true
        job.since = Date()
        jobs.append(job)
    }

    /// Its owner said yes: it goes on the phone.
    @discardableResult
    mutating func allow(_ id: UInt64) -> Bool {
        guard let job = job(id), job.stage == .ready, job.held == true else { return false }
        return change(id) {
            $0.held = nil
            if $0.change != nil { $0.stage = .installed }
        }
    }

    /// Something to add to a build that goes on: to this one, or to be done once it is on the phone.
    @discardableResult
    mutating func add(_ id: UInt64, _ text: String, now: Bool) -> Bool {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let job = job(id), job.live, !text.isEmpty, text.utf8.count <= 4096,
              (job.more ?? []).count + (job.after ?? []).count < 20 else { return false }
        return change(id) {
            // An app that is built already is not the one that was asked for any more.
            if now && job.artifact == nil { $0.more = ($0.more ?? []) + [text] } else { $0.after = ($0.after ?? []) + [text] }
        }
    }

    /// It is on the phone, and something was to be done after it: that is built now.
    @discardableResult
    mutating func follow(_ id: UInt64) -> Bool {
        guard let job = job(id), job.stage == .installed, let after = job.after, !after.isEmpty else { return false }
        return change(id) {
            $0.more = ($0.more ?? []) + after
            $0.after = nil
            $0.artifact = nil
            $0.stage = .queued
            $0.attempt = $0.tries + 1
        }
    }

    /// Violet Agent was closed, or ended, in the middle: a checked app is delivered, an unfinished one can be retried.
    mutating func restore() {
        for job in jobs where job.stage == .building || job.stage == .installing { interrupt(job.id) }
    }

    /// The worker ended for a reason that is not the build's own. One still waiting for its turn goes on waiting.
    mutating func interrupt(_ id: UInt64) {
        guard let stage = job(id)?.stage, stage == .building || stage == .installing else { return }
        change(id) {
            $0.stage = $0.artifact == nil ? .failed : .ready
            $0.detail = $0.artifact == nil ? "Build interrupted. Try again when ready." : ""
        }
    }

    /// The history could be read after all: it comes before what was asked for (and refused) meanwhile.
    mutating func recover(_ saved: [MissionBuild]) {
        jobs = saved + jobs.filter { new in !saved.contains { $0.id == new.id } }
        restore()
    }

    /// The same phone was paired again. What an earlier pairing left unfinished is not started or installed by
    /// itself: its owner can.
    mutating func retire() {
        for job in jobs where job.live {
            change(job.id) {
                $0.stage = .failed
                $0.detail = "This phone was paired again before the app was installed."
            }
        }
    }

    /// Asked for on the phone. A mission it already has in hand goes on; one that ended is built again, unless the
    /// phone cannot tell a new request from a repeated message (`canRepeat`).
    mutating func submit(_ mission: AppMission, canRepeat: Bool) -> Submission {
        guard let old = job(mission.number) else {
            jobs.append(MissionBuild(mission))
            return .new
        }
        if old.live { return .running }
        guard canRepeat else { return .finished }
        var next = MissionBuild(mission)
        next.attempt = old.tries + 1
        // It takes its place behind what is already waiting, and stands in the conversation where it was asked for.
        jobs.removeAll { $0.id == old.id }
        jobs.append(next)
        return .again
    }

    /// It could not start. It still stands where it was asked for, with the reason and a retry.
    mutating func refuse(_ id: UInt64, _ why: String) {
        change(id) {
            $0.stage = .failed
            $0.detail = why
        }
    }

    /// Try again on the Mac: an app that was built is only sent again.
    @discardableResult
    mutating func retry(_ id: UInt64) -> Bool {
        guard job(id)?.stage == .failed else { return false }
        return change(id) {
            $0.stage = $0.artifact == nil ? .queued : .ready
            $0.detail = ""
            $0.stopped = nil
            $0.held = nil
            $0.attempt = $0.tries + 1
            $0.since = Date()
        }
    }

    /// Stop this one build and no other. What was already built is kept, for "install again".
    @discardableResult
    mutating func stop(_ id: UInt64) -> Bool {
        guard job(id)?.canStop == true else { return false }
        return change(id) {
            $0.stage = .failed
            $0.stopped = true
            $0.detail = "You stopped this build."
        }
    }

    /// The builder is done: what it saved for delivery decides, not what it said. A job stopped meanwhile stays stopped.
    /// `asking`: it waits for its owner's yes before it goes on the phone.
    mutating func finish(_ id: UInt64, reply: String, asking: Bool = false) {
        guard let job = job(id), job.live else { return }
        change(id) {
            if $0.change != nil {
                // (the phone's OS Store puts it on, and asks there; a phone without this page finds it there)
                $0.stage = asking ? .ready : .installed
                $0.held = asking ? true : nil
                $0.detail = ""
            } else if $0.artifact != nil {
                $0.stage = .ready
                $0.held = asking ? true : nil
                $0.detail = ""
            } else {
                $0.stage = .failed
                $0.detail = "The builder didn’t save an app for delivery." + (reply.isEmpty ? "" : " " + reply.prefix(360))
            }
        }
    }

    /// The phone's own answer about a delivery of this try. It can come late, after Violet Agent had given up on it:
    /// installed is then still installed. One for an earlier try says nothing about this one.
    @discardableResult
    mutating func installed(_ id: UInt64, attempt: Int) -> Bool {
        guard let job = job(id), job.tries == attempt, job.stopped != true, job.stage != .installed,
              job.artifact != nil else { return false }
        return change(id) {
            $0.stage = .installed
            $0.detail = ""
        }
    }

    // MARK: what the phone is told

    /// The whole state: every build still going on, in their order, and the latest outcomes.
    func snapshot(outcomes: Int = 12) -> [[String: Any]] {
        let ended = jobs.filter { !$0.live }.sorted { ($0.since ?? $0.created) < ($1.since ?? $1.created) }
        // The steps of what goes on, and of the one that ended last: it is what a person looks at.
        return ended.suffix(outcomes).map { wire($0, steps: $0.id == ended.last?.id) } + jobs.filter(\.live).map { wire($0, steps: true) }
    }

    /// The one live build furthest along: what a phone with room for one build should show.
    var foremost: MissionBuild? {
        let order: [MissionBuild.Stage] = [.installing, .building, .ready, .queued]
        return order.lazy.compactMap { stage in jobs.first { $0.stage == stage } }.first
    }

    /// For a phone that keeps only the last message it was sent: outcomes first, and the live build it should show
    /// last. With none, an installed one is last: such a phone keeps showing a failure it hears about last.
    func messages(after changed: UInt64? = nil) -> [[String: Any]] {
        let told: [MissionBuild]
        if let changed { told = jobs.filter { $0.id == changed } }
        else {
            let ended = jobs.filter { !$0.live }.suffix(12)
            told = ended.filter { $0.stage == .failed } + ended.filter { $0.stage == .installed } + jobs.filter(\.live)
        }
        let last = foremost
        return (told.filter { $0.id != last?.id } + [last].compactMap { $0 }).map { job in
            var message = wire(job, steps: false)
            message["t"] = "mission_build"
            message["number"] = message.removeValue(forKey: "id")
            return message
        }
    }

    private func wire(_ job: MissionBuild, steps told: Bool, at now: Date = Date()) -> [String: Any] {
        var row: [String: Any] = ["id": job.id, "title": String(job.title.prefix(80)), "stage": job.stage.rawValue]
        if job.stopped == true { row["stopped"] = true }
        if job.stage == .failed, !job.detail.isEmpty { row["detail"] = String(job.detail.prefix(360)) }
        if job.stage == .installed, let app = job.artifact { row["app"] = app.name }
        if job.stage == .ready, job.held == true { row["waits"] = true }
        if let change = job.change { row["change"] = change }
        if told, let n = done[job.id] { (row["done"], row["of"]) = (n, max(n, BuildStep.planned(job.brief))) }
        if told, !job.live || job.held == true, let shown = pictures[job.id], !shown.isEmpty { row["pictures"] = shown }
        if told, let all = steps[job.id], !all.isEmpty {
            // Seconds, not times of day: the two clocks need not agree.
            // (one that waits for a yes is done with its work)
            let end = job.live && job.held != true ? now : job.since ?? now
            let took = zip(all, all.dropFirst().map(\.at) + [end]).map { step, next in max(0, next.timeIntervalSince(step.at)) }
            row["steps"] = zip(all, took).suffix(12).map { step, s in
                var o: [String: Any] = ["text": step.text, "s": (s * 10).rounded() / 10]
                if !step.lines.isEmpty { o["diff"] = step.lines }
                return o
            }
        }
        return row
    }
}

/// Keeps one phone's picture of the builds the same as the Mac's. A record can be lost while the connection stays up,
/// so the phone answers with the number it has, and the whole state is sent again until it does.
struct MissionSync {
    /// Grows for as long as Violet Agent runs, so a message from before a reconnection never counts as newer.
    private(set) var sequence = 0
    private(set) var confirmed = 0
    private var sent = Date.distantPast
    private var resent = false

    mutating func next(at now: Date) -> Int {
        sequence += 1
        sent = now
        resent = false
        return sequence
    }

    mutating func confirm(_ number: Int) {
        if number <= sequence { confirmed = max(confirmed, number) }
    }

    /// Whether the latest state should go again now: after 5 s, then every 30 s while the phone stays connected.
    mutating func again(at now: Date) -> Bool {
        guard confirmed < sequence, now.timeIntervalSince(sent) >= (resent ? 30 : 5) else { return false }
        sent = now
        resent = true
        return true
    }
}

/// A phone says what it is once, when it connects. Nothing is told to it or installed before that, so when it was lost
/// on the way it is asked for again.
struct HelloWatch {
    private var due = Date.distantFuture
    private var first = true

    mutating func connected(at now: Date) {
        due = now + 5
        first = true
    }
    /// Whether it is this connection's first: one that was only slow comes again, as the answer to the question.
    @discardableResult mutating func heard() -> Bool {
        defer { first = false }
        due = .distantFuture
        return first
    }

    /// Whether to ask now: after 5 s, then every 10. A phone that does not know the question ignores it.
    mutating func ask(at now: Date) -> Bool {
        guard now >= due else { return false }
        due = now + 10
        return true
    }
}

/// The names of the build cards. Every phone's builds share one conversation, so a card's name carries its phone, and
/// a button finds its build by asking for this name again, never by taking it apart or by a title.
enum BuildCardID {
    static func mission(_ phone: String, _ number: UInt64) -> String { "mission-\(phone)-\(number)" }
    static func task(_ phone: String, _ number: Int) -> String { "task-\(phone)-\(number)" }
}
