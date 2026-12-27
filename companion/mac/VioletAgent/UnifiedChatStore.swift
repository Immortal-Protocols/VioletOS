// The owner's one conversation is stored in chats/history.sqlite3. Project
// folders remain independent of the timeline. Legacy multi-chat fixtures still
// use the old JSON format. Clear and account changes rotate the conversation ID.
import Combine
import Foundation

struct SavedLine: Codable, Equatable {
    let user: Bool
    let text: String
    var at: Date? = nil
    var sourceKey: String? = nil
    var lineID: String? = nil
    /// When it was first said, kept when a chat taken up again is dated anew: whose ChatGPT account it belongs to.
    var saidAt: Date? = nil
    /// Nil when nobody knows: such a line is never taken for this account's once the account has changed.
    var said: Date? { saidAt ?? at }

    init(user: Bool, text: String, at: Date? = nil, sourceKey: String? = nil, lineID: String? = nil, saidAt: Date? = nil) {
        self.user = user
        self.text = text
        self.at = at
        self.sourceKey = sourceKey
        self.lineID = lineID
        self.saidAt = saidAt
    }
}

/// Which model answers a chat.
struct ChatModelPick: Codable, Equatable {
    /// "chatgpt", "claude", "antigravity", or "local" (Inkling on this Mac)
    var kind: String
    var model: String? = nil
    var effort: String? = nil

    static let local = ChatModelPick(kind: "local")
    var isLocal: Bool { kind == "local" }
    /// as a phone's list names it
    var label: String {
        switch kind {
        case "local": return "Inkling"
        case "claude": return "Claude Code"
        case "antigravity": return "Google Antigravity"
        default: return "ChatGPT"
        }
    }
}

/// The snapshot shared by the store, chat engine and phone protocol.
struct ChatFile: Codable, Equatable {
    struct Line: Codable, Equatable {
        var id: String
        var user: Bool
        var text: String
        var at: Date
        /// "mac", "phone" (typed in a phone's Agent app) or "voice" (spoken on a device)
        var via: String = "mac"
        /// the device's key, for a line that came from one
        var from: String? = nil
        /// the phone's own id for a line it typed
        var mid: String? = nil
        var proposal: String? = nil, brief: String? = nil
        var plan: [String]? = nil
        var saidAt: Date? = nil
        /// Exact proposal project selection; absent legacy proposals require clarification.
        var proposalContext: [String: String]? = nil
    }

    struct Card: Codable, Equatable {
        var id: String
        var title: String
        var name: String = ""
        /// queued, building, checking, waiting, installing, installed, failed, stopped
        var stage: String
        /// "mac", or the key of the phone that asked
        var asked: String = "mac"
        var mission = false, system = false
        var preview: BuildPlace.State = .none
        var handset: BuildPlace.State = .none
        /// the one sentence the card shows (BuildPlace.words)
        var words = ""
        var at: Date
        var folder: String? = nil
        var built: String? = nil
        var brief: String? = nil
        /// the card of the try that Try again put this one in the place of (it no longer stands on its own)
        var replaces: String? = nil
        /// Runner-owned task metadata travels in the same durable card payload.
        var tasks: [TaskLifecycle.Record]? = nil
        // Keep the reviewed targets, never the receiving phone's install preference.
        var reviewed: BuildPlace.ProposalDestination? = nil
        var needsReview: Bool? = nil
    }

    var version = 1
    var id: String
    var title = "New chat"
    /// the owner named it (or a mission did): the title no longer follows its first words
    var titled = false
    var started: Date
    var updated: Date
    /// nil: answered as this Mac was set up, until the owner picks
    var model: ChatModelPick? = nil
    var mission: String? = nil
    var lines: [Line] = []
    var cards: [Card] = []
    /// one more for every change to `cards`
    var cardsRev = 0
    /// The first timeline of this owner. Clearing messages retains files. An account boundary starts fresh.
    var generalOwnerID: String? = nil

    // Bounded derived data travels in the SQLite conversation header. Never
    // include it in phone payloads, exports of lines or the history index.
    struct Memory: Codable, Equatable {
        struct Fact: Codable, Equatable {
            let key, value, sourceID: String
            let position: Int
        }
        var cursor = 0
        var facts: [Fact] = []
    }
    var memory: Memory? = nil

    /// Older cards have no destination receipt. Recover the original requester
    /// only to show a fresh review, never as permission to send.
    func deliveryReview(for card: Card) -> (destination: BuildPlace.ProposalDestination?, held: Bool) {
        if let destination = card.reviewed {
            guard destination.asker.saved == card.asked else { return (nil, true) }
            return (destination, card.needsReview ?? true)
        }
        if let held = card.needsReview { return (nil, held) }
        guard let context = lines.last(where: {
            !$0.user && $0.proposalContext?["acceptedBuild"] == card.id
        })?.proposalContext, context["localProposal"] == "true" else { return (nil, false) }
        guard context["owner"] == id, context["asker"] == card.asked,
              let request = lines.first(where: { $0.user && $0.id == context["turn"] }) else { return (nil, true) }
        let origin = BuildPlace.Facts(handset: card.asked == "mac" ? nil : card.asked,
                                      previewKey: card.asked == "mac" ? request.from : nil)
        return (BuildPlace.ProposalDestination(saved: card.asked, via: request.via, from: request.from, facts: origin), true)
    }

    /// A handset pulls only new lines. A completed card alone cannot replace
    /// the earlier approval prompt on a phone that already read it.
    func installedEditResult(_ buildID: String) -> (id: String, text: String)? {
        let resultID = "installed-" + buildID
        guard let card = cards.first(where: { $0.id == buildID }), card.handset == .installed,
              card.stage == "installed", !card.asked.isEmpty, card.asked != "mac",
              let tasks = card.tasks,
              let build = tasks.first(where: { $0.kind == .build && $0.attemptID == buildID }),
              build.owner == id, build.provider == "local", build.status == .completed,
              let project = build.projectID, let revision = build.revision, !revision.isEmpty,
              tasks.contains(where: {
                  $0.kind == .install && $0.status == .completed && $0.target == card.asked &&
                  $0.owner == id && $0.provider == build.provider && $0.attemptID == buildID &&
                  $0.dependency == build.id && ($0.dependencyAttemptID ?? $0.attemptID) == build.attemptID &&
                  $0.projectID == project && $0.revision == revision
              }),
              !lines.contains(where: { $0.id == resultID }),
              let context = lines.last(where: { !$0.user && $0.proposalContext?["acceptedBuild"] == buildID })?.proposalContext,
              context["localProposal"] == "true", context["mode"] == "edit",
              context["owner"] == id, context["asker"] == card.asked,
              context["project"] == project, context["package"] == card.name,
              lines.contains(where: {
                  $0.id == context["turn"] && $0.user && $0.via == "phone" && $0.from == card.asked
              }) else { return nil }
        return (resultID, "Installed the update to \(card.title) on your Violet.")
    }

    var uuid: UUID { UUID(uuidString: id) ?? UUID() }
    var empty: Bool { lines.isEmpty && cards.isEmpty && mission == nil && !titled }
}

/// A chat as the sidebar lists it and an earlier chat's page draws it.
struct ChatRecord: Codable, Identifiable, Equatable {
    let id: UUID
    var title: String
    let started: Date
    let ended: Date
    let lines: [SavedLine]
    /// The mission this chat took on, if any.
    var mission: String? = nil
}

final class ChatStore: ObservableObject {
    /// the chats that are not the current one, newest first
    @Published private(set) var chats: [ChatRecord] = []
    /// the current chat, once something was said in it
    @Published private(set) var live: ChatRecord? = nil
    /// when the current chat became the current one: the page's identity
    @Published private(set) var since: Date = .distantPast
    /// The mission the current chat has taken on.
    @Published private(set) var mission: String?
    /// the title the current chat was given by hand
    @Published private(set) var currentTitleOverride: String? = nil
    /// the current chat's id (nil: none yet; the first words make one)
    @Published private(set) var currentID: String?

    /// every chat this Mac holds, by id
    private(set) var files: [String: ChatFile] = [:]
    private var database: ChatDatabase?
    private var pendingOwner: String?
    private(set) var accountSwitchPending = false
    private static let switchMarker = "account-switch-pending"
    private var lastModel: ChatModelPick?
    let singleConversation: Bool
    private var conversationID: String?
    private var persistenceErrors: [String: String] = [:]
    var persistenceError: String? { persistenceErrors.sorted { $0.key < $1.key }.first?.value }
    private let folder: URL?
    /// something a phone shows changed: a chat was made, renamed, deleted or made current, a line or a card changed
    var onChanged: (() -> Void)?

    private struct State: Codable {
        var version = 1
        var conversation: String?
        var current: String?
        var lastModel: ChatModelPick?
        /// the apps that waited in the version before this one were looked for (once)
        var earlier: Bool?
    }
    private var earlierTaken = false

    private static var supportStores: [String: ChatStore] = [:]

    /// One store per Application Support directory.
    static func forSupport(_ support: URL, switchingAccount: Bool = false) -> ChatStore {
        let key = support.standardizedFileURL.path
        if let existing = supportStores[key] { return existing }
        let store = ChatStore(folder: support, switchingAccount: switchingAccount)
        supportStores[key] = store
        return store
    }

    static var shared: ChatStore { forSupport(AgentIsolation.effectiveSupportDirectory()) }

    static func coder() -> (JSONEncoder, JSONDecoder) {
        let e = JSONEncoder(), d = JSONDecoder()
        e.dateEncodingStrategy = .secondsSince1970
        d.dateDecodingStrategy = .secondsSince1970
        e.outputFormatting = [.sortedKeys]
        return (e, d)
    }

    /// `folder`: the app's support folder (nil: kept in memory).
    init(folder support: URL?, singleConversation: Bool = true, switchingAccount: Bool = false) {
        self.singleConversation = singleConversation
        folder = support?.appendingPathComponent("chats", isDirectory: true)
        guard support != nil, let folder else {
            if singleConversation { _ = ensureConversation() }
            return
        }
        if singleConversation {
            let marker = folder.appendingPathComponent(Self.switchMarker)
            accountSwitchPending = switchingAccount || FileManager.default.fileExists(atPath: marker.path)
            do {
                let db = try ChatDatabase(folder: folder)
                if accountSwitchPending, let id = try db.pendingOwnerIfInitialized() {
                    database = db
                    pendingOwner = id
                    persistenceErrors["owner"] = Self.switchError
                    return
                }
                let (file, model) = try db.open { try Self.initialConversation(in: folder) }
                database = db
                if accountSwitchPending {
                    pendingOwner = file.id
                    persistenceErrors["owner"] = Self.switchError
                    try Self.finishMigration(in: folder, imported: file)
                    return
                }
                files[file.id] = file
                conversationID = file.id
                currentID = file.id
                lastModel = model
                since = Date()
                publish()
                // A crash between commit and cleanup retries only this timeline's
                // old files. Never scan, import or remove other chat records.
                try Self.finishMigration(in: folder, imported: file)
            } catch {
                persistenceErrors["open"] = "This Mac could not open the conversation. Check storage and restart Violet."
                if database == nil { _ = ensureConversation() }
            }
            return
        }
        let fm = FileManager.default
        let (_, decoder) = Self.coder()
        for name in (try? fm.contentsOfDirectory(atPath: folder.path)) ?? [] where name.hasSuffix(".json") && name != "state.json" {
            guard let data = try? Data(contentsOf: folder.appendingPathComponent(name)),
                  let file = try? decoder.decode(ChatFile.self, from: data),
                  file.id + ".json" == name, Self.validID(file.id) else { continue }
            files[file.id] = file
        }
        let stateFile = folder.appendingPathComponent("state.json")
        if let data = try? Data(contentsOf: stateFile), let state = try? decoder.decode(State.self, from: data) {
            lastModel = state.lastModel
            earlierTaken = state.earlier == true
            if let id = state.current, Self.validID(id) {
                // (a chat in which nothing was said yet has no file, but may have a folder: it is the same chat)
                if files[id] == nil {
                    files[id] = ChatFile(id: id, title: "New chat",
                                         started: Date(), updated: Date(), model: lastModel)
                }
                currentID = id
            }
        }
        // (nothing is written here: reading the chats leaves a Mac where nothing was said as it was, which is how
        // setup knows a first launch)
        since = Date()
        publish()
    }

    private static func fresh(_ id: String, model: ChatModelPick?) -> ChatFile {
        let now = Date()
        return ChatFile(id: id, title: "Violet", titled: true, started: now, updated: now, model: model)
    }

    private static func initialConversation(in folder: URL) throws -> (ChatFile, ChatModelPick?) {
        let stateURL = folder.appendingPathComponent("state.json")
        let decoder = coder().1
        guard FileManager.default.fileExists(atPath: stateURL.path) else { return (fresh(newID(), model: nil), nil) }
        let state = try decoder.decode(State.self, from: Data(contentsOf: stateURL))
        guard state.version == 1 else { throw ChatDatabase.Failure.invalidHistory }
        // Multi-chat state had only "current". That is not a one-chat opt-in.
        guard let id = state.conversation else { return (fresh(newID(), model: nil), nil) }
        guard validID(id), state.current == nil || state.current == id else { throw ChatDatabase.Failure.invalidHistory }
        let source = folder.appendingPathComponent(id + ".json")
        guard FileManager.default.fileExists(atPath: source.path) else {
            return (fresh(id, model: state.lastModel), state.lastModel)
        }
        let file = try decoder.decode(ChatFile.self, from: Data(contentsOf: source))
        guard file.id == id, file.version == 1 else { throw ChatDatabase.Failure.invalidHistory }
        return (file, state.lastModel ?? file.model)
    }

    private static func finishMigration(in folder: URL, imported: ChatFile) throws {
        let id = imported.id
        let state = folder.appendingPathComponent("state.json")
        guard let data = try? Data(contentsOf: state),
              let old = try? coder().1.decode(State.self, from: data), old.conversation == id else { return }
        let source = folder.appendingPathComponent(id + ".json")
        let fm = FileManager.default
        if fm.fileExists(atPath: source.path) {
            // A previous version may have written a different file after a
            // downgrade. Only retire a record we have actually read back.
            let previous = try coder().1.decode(ChatFile.self, from: Data(contentsOf: source))
            guard previous == imported else { throw ChatDatabase.Failure.invalidHistory }
            try fm.removeItem(at: source)
        }
        try fm.removeItem(at: state)
    }

    /// For the preview: made-up chats, kept in memory.
    init(preview chats: [ChatRecord], since: Date = .distantPast) {
        folder = nil
        singleConversation = false
        for record in chats {
            let id = record.id.uuidString.lowercased()
            files[id] = ChatFile(id: id, title: record.title, titled: true, started: record.started, updated: record.ended,
                                 mission: record.mission,
                                 lines: record.lines.enumerated().map { i, l in
                                     ChatFile.Line(id: l.lineID ?? "\(id)-\(i)", user: l.user, text: l.text,
                                                   at: l.at ?? record.started.addingTimeInterval(Double(i)), saidAt: l.saidAt)
                                 })
        }
        self.since = since
        publish()
    }

    /// 36 characters, lowercase: a UUID as this store and a phone write it.
    static func validID(_ id: String) -> Bool {
        id.count == 36 && id == id.lowercased() && UUID(uuidString: id) != nil
    }

    static func newID() -> String { UUID().uuidString.lowercased() }

    /// The folder that holds this chat's own files (nil: kept in memory, or not a chat's id). It is the chat's for
    /// as long as the chat is, and goes when the chat is deleted.
    func folder(of id: String) -> URL? {
        guard let folder, Self.validID(id) else { return nil }
        return folder.appendingPathComponent(id, isDirectory: true)
    }

    /// Where every chat keeps its records and its files (nil: kept in memory).
    var chatsFolder: URL? { folder }

    /// One stable timeline per owner. Legacy records remain for project references.
    @discardableResult
    func ensureConversation() -> String {
        guard !accountSwitchPending else { return "" }
        if let id = conversationID, files[id] != nil {
            currentID = id
            return id
        }
        let id = Self.newID()
        files[id] = Self.fresh(id, model: lastModel)
        conversationID = id
        currentID = id
        since = Date()
        publish()
        return id
    }

    private static let switchError = "Couldn’t switch chat accounts. Check storage and restart Violet."

    /// Persist intent separately so a rolled-back SQLite transaction cannot
    /// expose the former owner on restart. No usable ID exists until commit.
    @discardableResult
    func beginAccountBoundary() -> String {
        let old = pendingOwner ?? currentID
        let fresh = Self.fresh(Self.newID(), model: lastModel)
        do {
            if let folder {
                let marker = folder.appendingPathComponent(Self.switchMarker)
                try Data().write(to: marker, options: .atomic)
                guard let database, let old else { throw ChatDatabase.Failure.storage }
                try database.rotate(from: old, to: fresh, model: lastModel, clearing: false)
                pendingOwner = fresh.id
                try FileManager.default.removeItem(at: marker)
            }
        } catch {
            pendingOwner = pendingOwner ?? old
            accountSwitchPending = true
            persistenceErrors["owner"] = Self.switchError
            files = [:]
            conversationID = nil
            currentID = nil
            lastModel = nil
            publish()
            return ""
        }
        pendingOwner = nil
        accountSwitchPending = false
        persistenceErrors["owner"] = nil
        persistenceErrors["write"] = nil
        files = [fresh.id: fresh]
        conversationID = fresh.id
        currentID = fresh.id
        since = fresh.started
        publish()
        return fresh.id
    }

    private func clearTimeline() {
        guard let old = current, !accountSwitchPending else { return }
        var fresh = Self.fresh(Self.newID(), model: lastModel)
        fresh.generalOwnerID = old.generalOwnerID ?? old.id
        fresh.cards = old.cards
        fresh.cardsRev = old.cardsRev
        do {
            if let database {
                try database.rotate(from: old.id, to: fresh, model: lastModel, clearing: true)
                persistenceErrors["write"] = nil
            } else if folder != nil { throw ChatDatabase.Failure.storage }
        } catch {
            persistenceErrors["write"] = Self.saveError
            return
        }
        var empty = old
        empty.lines = []
        empty.memory = nil
        files = [fresh.id: fresh, old.id: empty]
        conversationID = fresh.id
        currentID = fresh.id
        since = fresh.started
        publish()
        onChanged?()
    }

    // MARK: reading

    var current: ChatFile? { currentID.flatMap { files[$0] } }

    func file(_ id: String) -> ChatFile? { files[id] }

    /// Every chat, newest first: what a phone's list shows.
    var newestFirst: [ChatFile] {
        files.values.filter { !singleConversation || $0.id == conversationID }.sorted { a, b in a.updated != b.updated ? a.updated > b.updated : a.id < b.id }
    }

    /// The model that answers the current chat (nil: as this Mac was set up, nothing picked yet).
    var currentModel: ChatModelPick? { current?.model ?? (currentID == nil ? lastModel : nil) }

    /// the model a new chat starts on
    var modelForNewChat: ChatModelPick? { lastModel }

    /// A fixed prompt budget leaves room for the reply and tools as history grows.
    static func context(_ lines: [SavedLine], limit: Int = 24_000) -> String {
        var result: [String] = [], used = 0
        for line in lines.reversed() {
            let prefix = line.user ? "Me: " : "You: "
            let remaining = limit - used - prefix.count - 1
            guard remaining > 0 else { break }
            let text = String(line.text.suffix(remaining))
            result.append(prefix + text)
            used += prefix.count + text.count + 1
            if used >= limit { break }
        }
        return result.reversed().joined(separator: "\n")
    }

    /// Exact local history, restricted to the current owner and provider's account boundary.
    func search(_ query: String, lineID: String? = nil, mayShare: (Date?) -> Bool) -> [ChatFile.Line] {
        let terms = query.lowercased().split(whereSeparator: { $0.isWhitespace }).map(String.init)
        guard lineID != nil || !terms.isEmpty else { return [] }
        func accepts(_ line: ChatFile.Line) -> Bool {
            guard mayShare(line.saidAt ?? line.at) else { return false }
            if let lineID { return line.id == lineID }
            let text = line.text.lowercased()
            return terms.allSatisfy { text.contains($0) }
        }
        if let database, let file = current {
            do { return try database.search(in: file, lineID: lineID, terms: terms, accepts: accepts) }
            catch { return [] }
        }
        var matches = [ChatFile.Line]()
        for line in (current?.lines ?? []).reversed() where accepts(line) {
            matches.append(line)
            if matches.count == 12 { break }
        }
        return matches.reversed()
    }

    // MARK: the current chat's words and every chat's cards

    /// The engine's lines of the chat it holds. Lines only grow, and one that was written keeps its words; the one
    /// exception is a message the model never got, which the engine takes back from the end.
    func setLines(_ lines: [ChatFile.Line], chat id: String) {
        guard var file = files[id] else { return }
        var kept = lines
        // what was written stays as written (a card under a line may still come and go)
        for i in kept.indices where i < file.lines.count && file.lines[i].id == kept[i].id {
            kept[i].text = file.lines[i].text
            kept[i].at = file.lines[i].at
        }
        guard kept != file.lines else { return }
        let grew = kept.count != file.lines.count || zip(kept, file.lines).contains { $0.id != $1.id }
        if singleConversation, !kept.starts(with: file.lines, by: {
            $0.id == $1.id && $0.user == $1.user && $0.text == $1.text && $0.saidAt == $1.saidAt
        }) {
            historyGeneration &+= 1
            file.memory = nil
        }
        file.lines = kept
        if grew { file.updated = max(Date(), file.updated) }
        if !file.titled { file.title = Self.title(for: file) }
        guard commit(file) else { return }
        publish()
        onChanged?()
    }

    private(set) var historyGeneration: UInt64 = 0

    @discardableResult
    func saveMemory(_ memory: ChatFile.Memory, chat id: String) -> Bool {
        guard singleConversation, var file = current, file.id == id else { return false }
        file.memory = memory
        return commit(file)
    }

    func setCards(_ cards: [ChatFile.Card], chat id: String) {
        guard var file = files[id], file.cards != cards else { return }
        file.cards = cards
        file.cardsRev += 1
        file.updated = max(Date(), file.updated)
        guard commit(file) else { return }
        publish()
        onChanged?()
    }

    // MARK: new, reopen, rename, delete

    /// A new chat becomes the current one, on the model last picked. The one that was current is kept (one in
    /// which nothing was said is not).
    @discardableResult
    func newChat(id: String? = nil) -> String {
        if singleConversation { return ensureConversation() }
        leaveCurrent()
        let now = Date()
        let made = ChatFile(id: id.flatMap { Self.validID($0) && files[$0] == nil ? $0 : nil } ?? Self.newID(),
                            started: now, updated: now, model: lastModel)
        files[made.id] = made
        currentID = made.id
        since = now
        // (written with its first words, a card or a mission: an empty chat leaves no file)
        saveState()
        publish()
        // a phone that follows the current chat shows the new one
        onChanged?()
        return made.id
    }

    @discardableResult
    func makeCurrent(_ id: String) -> ChatFile? {
        if singleConversation { return files[ensureConversation()] }
        guard let file = files[id] else { return nil }
        guard id != currentID else { return file }
        leaveCurrent()
        currentID = id
        since = Date()
        saveState()
        publish()
        onChanged?()
        return file
    }

    private func leaveCurrent() {
        guard let id = currentID, let file = files[id], file.empty else { return }
        files[id] = nil
        remove(id)
    }

    /// The current chat takes on a mission.
    func takeOn(_ missionID: String, missionTitle: String? = nil) {
        let id = currentID ?? newChat()
        guard var file = files[id] else { return }
        file.mission = missionID
        if !file.titled, let missionTitle, !missionTitle.isEmpty { file.title = missionTitle }
        guard commit(file) else { return }
        publish()
        onChanged?()
    }

    func rename(_ id: UUID, to title: String) { rename(id.uuidString.lowercased(), to: title) }

    /// Renames the current chat.
    func renameCurrent(to title: String) {
        let id = currentID ?? newChat()
        rename(id, to: title)
    }

    private func rename(_ id: String, to title: String) {
        let t = title.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !t.isEmpty, var file = files[id] else { return }
        file.title = t
        file.titled = true
        guard commit(file) else { return }
        publish()
        onChanged?()
    }

    func delete(_ id: UUID) { delete(id.uuidString.lowercased()) }

    /// Deletes the current chat. The next words start a new one.
    func deleteCurrent() {
        guard let id = currentID else { return }
        delete(id)
    }

    private func delete(_ id: String) {
        if singleConversation {
            guard id == conversationID else { return }
            clearTimeline()
            return
        }
        guard files[id] != nil else { return }
        files[id] = nil
        remove(id)
        if currentID == id {
            currentID = nil
            since = Date()
            saveState()
        }
        publish()
        onChanged?()
    }

    /// A chat nobody picked a model for keeps the one that answers its first line: a later sign-in or sign-out never
    /// moves its words to the other model; only the owner's pick changes it. The first such model is also the one a
    /// new chat starts on, until the owner picks.
    func fix(_ model: ChatModelPick, chat id: String) {
        guard var file = files[id], file.model == nil else { return }
        file.model = model
        if singleConversation {
            _ = commit(file, model: lastModel ?? model)
            return
        }
        files[id] = file
        // (an empty chat is written with its first line)
        if !file.empty { write(file) }
        if lastModel == nil { lastModel = model; saveState() }
    }

    /// The owner picked who answers the current chat: it is this chat's from now on, and a new chat starts on it.
    func setModel(_ pick: ChatModelPick) {
        if singleConversation, var file = current {
            file.model = pick
            guard commit(file, model: pick) else { return }
            publish()
            onChanged?()
            return
        }
        lastModel = pick
        if let id = currentID, var file = files[id], file.model != pick {
            file.model = pick
            files[id] = file
            if !file.empty { write(file) }
        }
        saveState()
        publish()
        onChanged?()
    }

    // MARK: helpers

    static func title(_ text: String) -> String {
        let words = text.split(separator: " ").prefix(7).joined(separator: " ")
        let trimmed = words.trimmingCharacters(in: .punctuationCharacters.union(.whitespaces))
        return trimmed.prefix(1).uppercased() + trimmed.dropFirst()
    }

    private static func title(for file: ChatFile) -> String {
        if file.mission != nil, file.title != "New chat" { return file.title }
        guard let first = file.lines.first(where: \.user) ?? file.lines.first else { return file.title }
        let made = title(first.text)
        return made.isEmpty ? "New chat" : made
    }

    static func record(_ file: ChatFile) -> ChatRecord {
        ChatRecord(id: file.uuid, title: file.title, started: file.started, ended: file.updated,
                   lines: file.lines.map { SavedLine(user: $0.user, text: $0.text, at: $0.at, lineID: $0.id, saidAt: $0.saidAt) },
                   mission: file.mission)
    }

    private func publish() {
        let now = current
        let others = newestFirst.filter { $0.id != currentID && !$0.empty }.map(Self.record)
        if others != chats { chats = others }
        let shown = now.flatMap { $0.lines.isEmpty ? nil : Self.record($0) }
        if shown != live { live = shown }
        if mission != now?.mission { mission = now?.mission }
        let override = now.flatMap { $0.titled ? $0.title : nil }
        if override != currentTitleOverride { currentTitleOverride = override }
    }

    private static let saveError = "This Mac could not save the conversation. Check available storage and try again."

    /// Publish only a committed snapshot. A failed append cannot become a
    /// successful phone receipt or be mistaken for a stored duplicate.
    private func commit(_ file: ChatFile, model: ChatModelPick? = nil) -> Bool {
        if singleConversation {
            guard file.id == conversationID, let prior = files[file.id] else { return false }
            if let database {
                do {
                    try database.save(file, previous: prior, model: model ?? lastModel)
                    persistenceErrors["write"] = nil
                } catch {
                    persistenceErrors["write"] = Self.saveError
                    return false
                }
            } else if folder != nil { return false }
            if let model { lastModel = model }
        } else {
            write(file)
        }
        files[file.id] = file
        return true
    }

    private func write(_ file: ChatFile) {
        guard let folder else { return }
        do {
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            try Self.coder().0.encode(file).write(to: folder.appendingPathComponent(file.id + ".json"), options: .atomic)
            persistenceErrors[file.id] = nil
        } catch {
            persistenceErrors[file.id] = Self.saveError
        }
    }

    /// The chat's record and its own files go.
    private func remove(_ id: String) {
        guard let folder, Self.validID(id) else { return }
        try? FileManager.default.removeItem(at: folder.appendingPathComponent(id + ".json"))
        if let files = self.folder(of: id) { try? FileManager.default.removeItem(at: files) }
    }

    private func saveState() {
        guard let folder else { return }
        do {
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            try Self.coder().0.encode(State(conversation: conversationID, current: currentID, lastModel: lastModel, earlier: earlierTaken ? true : nil))
                .write(to: folder.appendingPathComponent("state.json"), options: .atomic)
            persistenceErrors["state"] = nil
        } catch {
            persistenceErrors["state"] = "This Mac could not save the conversation. Check available storage and try again."
        }
    }

    /// A checked app that waited to be installed, as the version before this one kept it.
    private struct EarlierWaiting: Decodable {
        var id: String, title: String, brief: String, name: String
        var started: Date
        var folder: String, built: String
        var previewOnly: Bool?
        /// the device it was for (nil: none was paired)
        var phoneKey: String?
    }

    /// Looked for once, when this build first runs with Preview's key known: each app that waited for Preview in
    /// the version before this one (in the Mac's own chat, or in Preview's, which the window showed whenever
    /// Preview was paired) and whose checked file is still there waits again, as a card in a chat of its own. One
    /// that was for a handset is not put into Preview. The old files are left where they are. True when such a
    /// chat was made.
    /// `previewKey`: Preview's key (nil: not known now; then only the Mac's own chat is read, and it is looked for
    /// again at the next launch if Preview's chat may hold some).
    @discardableResult
    func takeEarlierBuilds(previewKey: String?) -> Bool {
        guard !singleConversation, let folder, !earlierTaken else { return false }
        let support = folder.deletingLastPathComponent()
        let fm = FileManager.default
        var sources = [support.appendingPathComponent("mac-chat/waiting-builds.json")]
        let previewFile = previewKey.flatMap { key -> URL? in
            guard !key.isEmpty, !key.contains("/"), !key.hasPrefix(".") else { return nil }
            return support.appendingPathComponent("phones/\(key)/typed-chat/waiting-builds.json")
        }
        if let previewFile { sources.append(previewFile) }
        let phones = (try? fm.contentsOfDirectory(atPath: support.appendingPathComponent("phones").path)) ?? []
        let unread = previewKey == nil && phones.contains {
            fm.fileExists(atPath: support.appendingPathComponent("phones/\($0)/typed-chat/waiting-builds.json").path)
        }
        let known = Set(files.values.flatMap { $0.cards.map(\.id) })
        var seen = Set<String>()
        var cards: [ChatFile.Card] = []
        for source in sources {
            guard let data = try? Data(contentsOf: source),
                  let waiting = try? JSONDecoder().decode([EarlierWaiting].self, from: data) else { continue }
            for w in waiting where (w.phoneKey == nil || w.phoneKey == previewKey) && fm.fileExists(atPath: w.built)
                && !known.contains(w.id) && seen.insert(w.id).inserted {
                cards.append(ChatFile.Card(id: w.id, title: w.title, name: w.name, stage: "waiting", mission: w.previewOnly == true,
                                           preview: .waiting, at: w.started, folder: w.folder, built: w.built, brief: w.brief))
            }
        }
        if !unread { earlierTaken = true }
        guard !cards.isEmpty else {
            // (a Mac with no such file has nothing to remember: it is looked for again, and nothing is written)
            if earlierTaken, sources.contains(where: { fm.fileExists(atPath: $0.path) }) { saveState() }
            return false
        }
        let now = Date()
        var file = ChatFile(id: Self.newID(), title: "Earlier builds", titled: true, started: now, updated: now)
        file.cards = cards
        file.cardsRev = 1
        files[file.id] = file
        write(file)
        saveState()
        publish()
        onChanged?()
        return true
    }
}
