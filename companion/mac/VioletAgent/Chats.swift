// Chats and builders: what the sidebar lists. A chat is a stretch of the conversation with your agent: "New chat"
// puts the current one away under its first words and starts the window empty again. (The agent itself keeps one
// memory per phone, so a new chat is a clean page, not a forgotten past.) Builders are the builds and tasks the
// agent runs, running or done. Kept per phone in its folder as chats.json.
import Foundation
import SwiftUI

struct SavedLine: Codable, Equatable {
    let user: Bool
    let text: String
}

struct ChatRecord: Codable, Identifiable, Equatable {
    let id: UUID
    var title: String
    let started: Date
    let ended: Date
    let lines: [SavedLine]
    /// the mission this chat took on, if any
    var mission: String? = nil
}

/// What the main area shows.
enum AgentPlace: Hashable {
    case current
    case missions
    case apps
    case settings
    case buyViolet
    case chat(UUID)
    case savedChat(storeKey: String, id: UUID)
    case builder(String)
}

final class ChatStore: ObservableObject {
    @Published private(set) var chats: [ChatRecord] = []
    /// the current chat holds what was said since this moment
    @Published private(set) var since: Date = .distantPast
    private let file: URL?

    /// the mission the current chat has taken on
    @Published private(set) var mission: String?

    private struct Saved: Codable { var chats: [ChatRecord]; var since: Date; var mission: String? }

    init(folder: URL?) {
        file = folder?.appendingPathComponent("chats.json")
        if let file, let data = try? Data(contentsOf: file), let saved = try? JSONDecoder().decode(Saved.self, from: data) {
            chats = saved.chats
            since = saved.since
            mission = saved.mission
        }
    }

    private static var stores: [ObjectIdentifier: ChatStore] = [:]
    /// One per phone, kept in its folder.
    static func of(_ model: AgentModel) -> ChatStore {
        if let s = stores[ObjectIdentifier(model)] { return s }
        let s = ChatStore(folder: model.support)
        stores[ObjectIdentifier(model)] = s
        return s
    }

    /// For the preview: made-up chats, kept in memory.
    init(preview chats: [ChatRecord], since: Date = .distantPast) {
        file = nil
        self.chats = chats
        self.since = since
    }

    /// Puts what was said in the current chat away under its first words, and starts an empty one.
    func newChat(from items: [ConversationItem]) {
        let lines: [SavedLine] = items.compactMap {
            if case .message(let user, let text, _, _) = $0.kind { return SavedLine(user: user, text: text) }
            return nil
        }
        if let first = lines.first(where: \.user) ?? lines.first {
            let title = mission.flatMap(Mission.named)?.name ?? Self.title(first.text)
            let started = items.first.map { $0.at == .distantPast ? Date() : $0.at } ?? Date()
            chats.insert(ChatRecord(id: UUID(), title: title, started: started, ended: Date(), lines: lines, mission: mission), at: 0)
        }
        since = Date()
        mission = nil
        save()
    }

    /// An earlier chat becomes the current one again (it leaves the list; what it said goes back to the agent).
    func reopen(_ id: UUID) -> ChatRecord? {
        guard let i = chats.firstIndex(where: { $0.id == id }) else { return nil }
        let record = chats.remove(at: i)
        since = Date()
        mission = record.mission
        save()
        return record
    }

    /// The current chat takes on a mission.
    func takeOn(_ missionID: String) {
        mission = missionID
        save()
    }

    func rename(_ id: UUID, to title: String) {
        let t = title.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !t.isEmpty, let i = chats.firstIndex(where: { $0.id == id }) else { return }
        chats[i].title = t
        save()
    }

    /// What the current chat is called: its first words.
    static func title(of items: [ConversationItem]) -> String? {
        for item in items {
            if case .message(let user, let text, _, _) = item.kind, user { return title(text) }
        }
        return nil
    }

    func delete(_ id: UUID) {
        chats.removeAll { $0.id == id }
        save()
    }

    static func title(_ text: String) -> String {
        let words = text.split(separator: " ").prefix(7).joined(separator: " ")
        let trimmed = words.trimmingCharacters(in: .punctuationCharacters.union(.whitespaces))
        return trimmed.prefix(1).uppercased() + trimmed.dropFirst()
    }

    private func save() {
        guard let file else { return }
        try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try? JSONEncoder().encode(Saved(chats: chats, since: since, mission: mission)).write(to: file, options: .atomic)
    }
}

extension ChatRecord {
    /// An old chat as the conversation view draws it.
    var state: ConversationState {
        var s = ConversationState()
        s.readOnly = true
        s.mission = mission.flatMap(Mission.named)
        s.canCompose = false
        s.online = true
        s.items = lines.enumerated().map { i, line in
            ConversationItem(id: "\(id)-\(i)", at: started.addingTimeInterval(Double(i)),
                             kind: .message(user: line.user, text: line.text, linkURL: nil, linkLabel: nil))
        }
        return s
    }
}

/// A builder in the sidebar: a build or task, its title and where it is.
struct BuilderSummary: Identifiable, Equatable {
    let id: String
    let build: BuildCardState
    /// True when this entry is backed by the paired phone's last cached inventory while the phone is offline.
    var isOfflineCached: Bool = false
    /// Which device this app/build belongs to (Emulator vs Physical Violet).
    var origin: DeviceOrigin = .emulator
    /// Whether this entry can currently be opened on its owning device.
    var canOpen: Bool = true
    /// Original un-scoped build/entry ID (for stop/retry on the owning device).
    var rawID: String? = nil

    var stage: String {
        switch build.status {
        case .queued: return "Waiting"
        case .running: return build.detail.isEmpty ? "Building" : build.detail
        case .done: return isOfflineCached ? "On your phone · offline" : "On your phone"
        case .failed: return "Needs you"
        case .stopped: return "Stopped"
        }
    }

    /// one plain line for the sidebar
    var line: String {
        switch build.status {
        case .queued: return "Waiting to start"
        case .running: return "Making it now"
        case .done: return isOfflineCached ? "Saved · phone offline" : "Done · on your phone"
        case .failed: return "Stopped on an error"
        case .stopped: return "Stopped"
        }
    }

    static func from(_ items: [ConversationItem]) -> [BuilderSummary] {
        items.compactMap { item in
            if case .build(let b) = item.kind { return BuilderSummary(id: item.id, build: b) }
            return nil
        }
        .sorted { ($0.build.status == .running ? 0 : 1) < ($1.build.status == .running ? 0 : 1) }
    }

    /// Reconcile chat/session build cards with the selected paired phone's installed app inventory.
    static func reconciled(
        from items: [ConversationItem],
        inventory: PhoneAppInventory,
        workspace: URL? = nil
    ) -> (builders: [BuilderSummary], snapshot: YourAppsCatalog.Snapshot) {
        var byID: [String: BuildCardState] = [:]
        var inputs: [YourAppsCatalog.BuildInput] = []
        for item in items {
            guard case .build(let card) = item.kind else { continue }
            byID[item.id] = card
            let status: YourAppsCatalog.BuildStatus
            switch card.status {
            case .queued: status = .queued
            case .running: status = .running
            case .done: status = .done
            case .failed: status = .failed
            case .stopped: status = .stopped
            }
            inputs.append(YourAppsCatalog.BuildInput(
                id: item.id,
                title: card.title,
                appName: card.appName,
                status: status,
                installed: card.installed,
                deviceID: card.deviceID
            ))
        }

        let snapshot = YourAppsCatalog.reconcile(builds: inputs, inventory: inventory, workspace: workspace)
        let builders: [BuilderSummary] = snapshot.entries.compactMap { entry in
            switch entry {
            case .build(let id, let matchedApp):
                guard var card = byID[id] else { return nil }
                if let matchedApp {
                    card.appName = matchedApp.name
                    if card.status == .done { card.installed = true }
                    if card.file == nil {
                        card.file = YourAppsCatalog.localShareFile(for: matchedApp.name, in: workspace)
                    }
                }
                return BuilderSummary(id: id, build: card, isOfflineCached: snapshot.isOfflineCached && matchedApp != nil)
            case .installed(let app, let file):
                let card = BuildCardState(
                    title: PhoneAppCatalog.displayLabel(for: app),
                    status: .done,
                    position: 4,
                    detail: "",
                    steps: [],
                    seconds: nil,
                    started: nil,
                    canStop: false,
                    retryLabel: nil,
                    code: nil,
                    installed: true,
                    appName: app.name,
                    file: file,
                    deviceID: inventory.deviceID
                )
                return BuilderSummary(id: entry.id, build: card, isOfflineCached: snapshot.isOfflineCached)
            }
        }
        return (builders, snapshot)
    }

    /// Coexisting Your Apps catalog: combines emulator and physical Violet inventories with clear origin,
    /// distinct IDs (never conflating same-name apps), and preserved offline caches for each device.
    static func reconciledCoexisting(
        emulatorItems: [ConversationItem],
        emulatorInventory: PhoneAppInventory,
        emulatorWorkspace: URL?,
        physicalPhone: PairedPhone?,
        physicalItems: [ConversationItem],
        physicalInventory: PhoneAppInventory,
        physicalWorkspace: URL?
    ) -> (builders: [BuilderSummary], snapshot: CoexistingAppsCatalog.Snapshot) {
        func buildInputs(from items: [ConversationItem]) -> (inputs: [YourAppsCatalog.BuildInput], cardsByID: [String: BuildCardState]) {
            var cardsByID: [String: BuildCardState] = [:]
            var inputs: [YourAppsCatalog.BuildInput] = []
            for item in items {
                guard case .build(let card) = item.kind else { continue }
                cardsByID[item.id] = card
                let status: YourAppsCatalog.BuildStatus
                switch card.status {
                case .queued: status = .queued
                case .running: status = .running
                case .done: status = .done
                case .failed: status = .failed
                case .stopped: status = .stopped
                }
                inputs.append(YourAppsCatalog.BuildInput(
                    id: item.id,
                    title: card.title,
                    appName: card.appName,
                    status: status,
                    installed: card.installed
                ))
            }
            return (inputs, cardsByID)
        }

        let emuParsed = buildInputs(from: emulatorItems)
        let physParsed = buildInputs(from: physicalItems)

        let emuSource: CoexistingAppsCatalog.DeviceSource? = (emulatorInventory != .unpaired || !emuParsed.inputs.isEmpty)
            ? CoexistingAppsCatalog.DeviceSource(
                origin: .emulator,
                builds: emuParsed.inputs,
                inventory: emulatorInventory,
                workspace: emulatorWorkspace
            )
            : nil

        let physOrigin: DeviceOrigin? = physicalPhone.map { .physical(deviceID: $0.key, name: $0.displayName) }
        let physSource: CoexistingAppsCatalog.DeviceSource? = physOrigin.map { origin in
            CoexistingAppsCatalog.DeviceSource(
                origin: origin,
                builds: physParsed.inputs,
                inventory: physicalInventory,
                workspace: physicalWorkspace
            )
        }

        let snapshot = CoexistingAppsCatalog.reconcile(emulator: emuSource, physical: physSource)
        var builders: [BuilderSummary] = []
        for item in snapshot.items {
            let cardsByID = item.origin.isEmulator ? emuParsed.cardsByID : physParsed.cardsByID
            let workspace = item.origin.isEmulator ? emulatorWorkspace : physicalWorkspace
            switch item.entry {
            case .build(let rawID, let matchedApp):
                guard var card = cardsByID[rawID] else { continue }
                if let matchedApp {
                    card.appName = matchedApp.name
                    card.installed = true
                    if card.file == nil {
                        card.file = YourAppsCatalog.localShareFile(for: matchedApp.name, in: workspace)
                    }
                }
                builders.append(BuilderSummary(
                    id: item.id,
                    build: card,
                    isOfflineCached: item.isOfflineCached,
                    origin: item.origin,
                    canOpen: item.canOpen,
                    rawID: rawID
                ))
            case .installed(let app, let file):
                let card = BuildCardState(
                    title: PhoneAppCatalog.displayLabel(for: app),
                    status: .done,
                    position: 1,
                    detail: "",
                    steps: [],
                    installed: true,
                    appName: app.name,
                    file: file
                )
                builders.append(BuilderSummary(
                    id: item.id,
                    build: card,
                    isOfflineCached: item.isOfflineCached,
                    origin: item.origin,
                    canOpen: item.canOpen,
                    rawID: item.rawEntryID
                ))
            }
        }
        return (builders, snapshot)
    }
}
