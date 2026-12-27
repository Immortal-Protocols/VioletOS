// The keys a build card in a chat offers once it stopped short (failed or stopped). Pure Foundation: checked by
// Tests/BuildCardActionsHost.swift.
//
// A failed card offers Try again and Say what to change; the second puts the cursor in the chat's composer, so the
// owner says what to change in the same chat (App Studio, the developer's builder, is never opened from a chat).
// The same keys come back after the app restarts, from the card the chat saved. Only the newest try of an app in
// a chat offers them: an earlier failed card above a newer attempt is quiet.
import Foundation

enum BuildCardActions {
    /// Selected only by an app card's explicit change action; titles are display text, never identity.
    struct EditSelection {
        struct Target: Equatable {
            let buildID: String
            let title: String
            let chat: String?
        }
        private var target: Target?

        mutating func select(buildID: String, title: String, chat: String?) {
            target = Target(buildID: buildID, title: title, chat: chat)
        }
        func selected(in chat: String?) -> Target? { target?.chat == chat ? target : nil }
        func replacement(explicit: String?, in chat: String?) -> String? { explicit ?? selected(in: chat)?.buildID }
        /// The owner's edit is authoritative, not a model's summary of older chat.
        /// Persist this brief on the proposal/card so retries after restart keep the same request.
        func localProposal(request: String, in chat: String?) -> (title: String, brief: String)? {
            guard let target = selected(in: chat), !request.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return nil }
            return (target.title, "Modify the current project source. Preserve all behavior except the changes explicitly requested below. Do not reconstruct the app from earlier conversation or a previous build.\n\nOwner's exact edit request:\n" + request)
        }

        mutating func accepted(replacing buildID: String?, in chat: String?) {
            if selected(in: chat)?.buildID == buildID { target = nil }
        }
        mutating func cancel() { target = nil }
    }

    enum Key: String, Equatable, CaseIterable {
        case tryAgain = "Try again"
        case change = "Say what to change"
    }

    /// what a card that stopped short offers (none: it cannot be asked for again here)
    static func keys(retries: Bool) -> [Key] { retries ? [.tryAgain, .change] : [] }

    /// A card the chat saved (a build of an earlier run of the app) can be asked for again when it failed or was
    /// stopped and the chat kept what was asked for.
    static func retries(_ c: ChatFile.Card) -> Bool {
        (c.stage == "failed" || c.stage == "stopped") && !(c.brief ?? "").isEmpty && !c.title.isEmpty
    }

    struct Entry: Equatable {
        var id: String
        var title: String
        var chat: String?
        var at: Date
    }

    /// The cards an attempt made after them in the same chat took the place of: they show no keys of their own.
    static func stale(_ cards: [Entry]) -> Set<String> {
        var newest: [String: Entry] = [:]
        for c in cards {
            let key = (c.chat ?? "") + "\u{0}" + c.title.lowercased()
            if let n = newest[key], n.at >= c.at { continue }
            newest[key] = c
        }
        let keep = Set(newest.values.map(\.id))
        return Set(cards.map(\.id)).subtracting(keep)
    }
}

/// Proposal identity is a selection made in one owner turn, never a title or
/// the last app whose source happened to be inspected.
enum ChatProjectProposal {
    static let clarify = "Which existing project should I change? Choose its app card or use its exact project identity, then ask again."
    static func requestsNewProject(_ request: String) -> Bool {
        let lower = request.lowercased()
        return ["new app", "new game", "another app", "another game", "separate app", "separate game", "from scratch"].contains { lower.contains($0) }
    }
    struct Reference: Equatable {
        let id: UUID
        let package: String
        let language: String
        let checkpoint: String?
        let generation: UUID?
    }
    enum Target: Equatable { case newProject, edit(Reference), clarify }
    struct Turn {
        let id: String
        let chat: String?
        let request: String
        let selected: Reference?
        let selectedTitle: String?
        let hasSelectedCard: Bool
        private(set) var inspected = false
        private var references: [UUID: Reference] = [:]
        private var changed = Set<UUID>()
        init(id: String, chat: String?, request: String, selected: Reference?, selectedTitle: String? = nil, hasSelectedCard: Bool = false) {
            self.id = id
            self.chat = chat
            self.request = request
            self.selected = selected
            self.selectedTitle = selectedTitle
            self.hasSelectedCard = hasSelectedCard || selected != nil
        }

        mutating func lookup() { inspected = true }
        mutating func record(_ reference: Reference) {
            if let old = references[reference.id] ?? (selected?.id == reference.id ? selected : nil), old != reference { changed.insert(reference.id) }
            references[reference.id] = reference
        }
        /// Only for a card parsed directly from the owner's Inkling request.
        func localAskContext(hasEditSelection: Bool, emptyCatalog: @autoclosure () -> Bool) -> [String: String] {
            // An unmarked model response must never acquire this exception.
            let firstApp = selected == nil && !hasEditSelection && !inspected && emptyCatalog()
            let target = resolve(firstApp ? "PROJECT_NEW" : "")
            return ChatProjectProposal.metadata(target, chat: chat, turn: id)
        }

        /// Inkling has no project lookup tool. Only a previously selected card
        /// can supply identity. Its title is a consistency check, never a lookup.
        func localTarget(_ response: String, title: String) -> Target {
            let lines = response.components(separatedBy: .newlines).map { $0.trimmingCharacters(in: .whitespaces) }
            let builds = lines.filter { $0.uppercased().hasPrefix("BUILD:") }
            guard builds.count == 1 else { return .clarify }
            let fields = builds[0].dropFirst(6).split(separator: "|", omittingEmptySubsequences: false)
                .map { $0.trimmingCharacters(in: .whitespaces) }
            guard fields.count == 2, !fields[0].isEmpty, fields[0] == title, !fields[1].isEmpty else { return .clarify }
            switch resolve(response) {
            case .edit(let ref):
                guard ref == selected, ref.checkpoint != nil,
                      selectedTitle?.caseInsensitiveCompare(title) == .orderedSame else { return .clarify }
                return .edit(ref)
            case .newProject: return ChatProjectProposal.requestsNewProject(request) ? .newProject : .clarify
            case .clarify: return .clarify
            }
        }

        func resolve(_ response: String, chatGPT: Bool = false) -> Target {
            let markers = response.components(separatedBy: .newlines).map { $0.trimmingCharacters(in: .whitespaces) }
                .filter { $0.uppercased().hasPrefix("PROJECT_EDIT") || $0.uppercased().hasPrefix("PROJECT_NEW") }
            // A captured card already supplies the identity. Do not re-interpret
            // the owner's words (including "do not create a new app") as a choice.
            if chatGPT, hasSelectedCard, selected == nil { return .clarify }
            let fresh = !(chatGPT && selected != nil) && ChatProjectProposal.requestsNewProject(request)
            guard markers.count <= 1 else { return .clarify }
            if let marker = markers.first {
                if marker.uppercased() == "PROJECT_NEW" {
                    if fresh { return .newProject }
                    guard selected == nil else { return .clarify }
                    let lower = request.lowercased()
                    let first = lower.split(whereSeparator: { !$0.isLetter }).first.map(String.init) ?? ""
                    let editing = ["change", "modify", "update", "fix", "rename", "recolor", "adjust", "tweak", "edit"].contains(first)
                        || ["make it ", "make that ", "make this "].contains { lower.contains($0) }
                    return editing ? .clarify : .newProject
                }
                guard !fresh, marker.uppercased().hasPrefix("PROJECT_EDIT:"),
                      let id = UUID(uuidString: String(marker.dropFirst("PROJECT_EDIT:".count)).trimmingCharacters(in: .whitespaces)),
                      !changed.contains(id), selected == nil || selected?.id == id,
                      let exact = references[id] ?? (selected?.id == id ? selected : nil) else { return .clarify }
                return .edit(exact)
            }
            if fresh { return .newProject }
            if let selected { return changed.contains(selected.id) ? .clarify : .edit(selected) }
            // An unmarked proposal cannot prove that an existing app should be forked.
            // New/separate owner requests above, or an explicit PROJECT_NEW, carry that intent.
            return .clarify
        }
    }
    static func metadata(_ target: Target, chat: String?, turn: String) -> [String: String] {
        var value = ["owner": chat ?? "", "turn": turn]
        switch target {
        case .newProject: value["mode"] = "new"
        case .clarify: value["mode"] = "clarify"
        case .edit(let reference):
            value["mode"] = "edit"; value["project"] = reference.id.uuidString
            value["package"] = reference.package; value["language"] = reference.language
            value["checkpoint"] = reference.checkpoint
            value["generation"] = reference.generation?.uuidString
        }
        return value
    }
    static func target(_ metadata: [String: String]?, chat: String?) -> Target {
        guard let metadata, metadata["owner"] == (chat ?? ""), metadata["turn"]?.isEmpty == false else { return .clarify }
        switch metadata["mode"] {
        case "new": return .newProject
        case "edit":
            guard let id = metadata["project"].flatMap(UUID.init(uuidString:)),
                  let package = metadata["package"], !package.isEmpty,
                  let language = metadata["language"], ["rust", "python", "c"].contains(language),
                  metadata["generation"] == nil || metadata["generation"].flatMap(UUID.init(uuidString:)) != nil else { return .clarify }
            return .edit(Reference(id: id, package: package, language: language, checkpoint: metadata["checkpoint"],
                                   generation: metadata["generation"].flatMap(UUID.init(uuidString:))))
        default: return .clarify
        }
    }
}
