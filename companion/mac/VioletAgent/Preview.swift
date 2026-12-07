// `--preview SCREEN`: the window with made-up data, to look at and photograph without a phone. Nothing here reaches a
// phone or an agent. With `--snapshot DIR --snapshot-screens a,b,c` it visits each screen and writes it as a PNG.
import SwiftUI

enum PreviewScreen: String, CaseIterable {
    case unpaired, home, working, done, pair

    static var requested: PreviewScreen? {
        let args = CommandLine.arguments
        guard let i = args.firstIndex(of: "--preview") else { return nil }
        return i + 1 < args.count ? PreviewScreen(rawValue: args[i + 1]) ?? .working : .working
    }
}

struct PreviewRoot: View {
    let host: HostModel
    let first: PreviewScreen
    @State private var screen: PreviewScreen?
    @State private var draft = ""
    @State private var state = PreviewRoot.working
    @AppStorage("appearance") private var appearance: Appearance = .system

    private var shown: PreviewScreen { screen ?? first }

    var body: some View {
        ZStack(alignment: .top) {
            Violet.ground.ignoresSafeArea()
            switch shown {
            case .unpaired:
                AgentScreen(state: AgentWindow.unpaired, actions: ConversationActions(), draft: $draft)
                HStack(spacing: 8) {
                    Button("Pair your phone") { screen = .pair }.buttonStyle(Pill(kind: .dark))
                    AppearanceKey(appearance: $appearance)
                }
                .padding(.top, 9)
            case .home:
                AgentScreen(state: Self.ready, actions: actions, draft: $draft)
                pill(working: false)
            case .working, .done:
                AgentScreen(state: state, actions: actions, draft: $draft)
                pill(working: shown == .working)
            case .pair:
                AgentScreen(state: AgentWindow.unpaired, actions: ConversationActions(), draft: $draft)
                // a sheet, drawn in place so the snapshot can see it: centred, over a light dim
                Color.black.opacity(0.08).ignoresSafeArea()
                PairSheet(host: host, close: { screen = .unpaired }, preview: true)
                    .clipShape(RoundedRectangle(cornerRadius: Violet.card, style: .continuous))
                    .frame(maxHeight: .infinity)
            }
        }
        .frame(minWidth: 640, minHeight: 560)
        .ignoresSafeArea()
        .preferredColorScheme(appearance.scheme)
        .onAppear { state = first == .done ? Self.done : Self.working }
        .onReceive(NotificationCenter.default.publisher(for: Snapshot.show)) { note in
            guard let name = note.object as? String, let s = PreviewScreen(rawValue: name) else { return }
            screen = s
            state = s == .done ? Self.done : Self.working
        }
    }

    /// In the preview, sending adds your message and a made-up reply, so the motion can be tried.
    private var actions: ConversationActions {
        var a = ConversationActions()
        a.send = { text in
            if screen == .home || (screen == nil && first == .home) { state = Self.ready; screen = .working }
            state.items.append(ConversationItem(id: UUID().uuidString, at: Date(), kind: .message(user: true, text: text, linkURL: nil, linkLabel: nil)))
            state.live = LiveRun(detail: "Thinking", started: Date(), steps: [])
            Task { @MainActor in
                try? await Task.sleep(for: .seconds(1.2))
                state.live = nil
                let reply = "Here is how I’d make it: one screen, two big numbers, a tap adds a point and a long press takes one away. Shall I build it?"
                var shown = ""
                for word in reply.split(separator: " ") {
                    shown += (shown.isEmpty ? "" : " ") + word
                    state.streaming = shown
                    try? await Task.sleep(for: .milliseconds(70))
                }
                let id = UUID().uuidString
                state.settledID = id
                state.streaming = nil
                state.items.append(ConversationItem(id: id, at: Date(), kind: .message(user: false, text: reply, linkURL: nil, linkLabel: nil)))
            }
        }
        a.approve = { id, _ in state.items.removeAll { $0.id == id } }
        a.deny = { id in state.items.removeAll { $0.id == id } }
        return a
    }

    private func pill(working: Bool) -> some View {
        GlassGroup {
            HStack(spacing: 8) {
                Button {} label: {
                    HStack(spacing: 5) {
                        Text("Violet with ChatGPT")
                        Image(systemName: "chevron.down").font(.system(size: 9, weight: .semibold)).foregroundStyle(Violet.inkSoft)
                    }
                }
                .buttonStyle(GlassPill())
                Button {} label: {
                    HStack(spacing: 7) {
                        Circle().fill(working ? Violet.live : Violet.ink).frame(width: 6, height: 6)
                        Text("Violet phone")
                        Text(working ? "building" : "here").foregroundStyle(Violet.inkSoft)
                    }
                }
                .buttonStyle(GlassPill())
                AppearanceKey(appearance: $appearance)
            }
        }
        .padding(.top, 9)
    }

    static var ready: ConversationState {
        var s = ConversationState()
        s.phoneName = "Violet phone"
        s.online = true
        s.canCompose = true
        return s
    }

    static func at(_ seconds: Double) -> Date { Date().addingTimeInterval(-400 + seconds) }

    /// Mid-way: a build running, a yes it needs, a reply being written, a follow-up waiting.
    static var working: ConversationState {
        var s = ready
        s.items = [
            ConversationItem(id: "1", at: at(0), kind: .message(user: true, text: "Make me a scorekeeper for two teams", linkURL: nil, linkLabel: nil)),
            ConversationItem(id: "2", at: at(2), kind: .message(user: false, text: "Nothing in the store fits, so I’m making one: two big numbers, a tap adds a point, a long press takes one away.", linkURL: nil, linkLabel: nil)),
            ConversationItem(id: "3", at: at(3), kind: .run(seconds: 6, steps: ["Looked in the store", "Planned one screen with two scores"], stopped: false)),
            ConversationItem(id: "4", at: at(10), kind: .build(BuildCardState(
                title: "Scorekeeper", status: .running, position: 3, detail: "Building it for your phone",
                steps: ["Looked in the store", "Wrote it: 212 lines of Rust"],
                seconds: nil, started: Date().addingTimeInterval(-19), canStop: true))),
            ConversationItem(id: "5", at: at(20), kind: .approval(ApprovalState(
                title: "Share Scorekeeper to the store?",
                detail: "It becomes a public repository on your GitHub, tagged for the Violet store. Anyone can install it.",
                reason: ""))),
        ]
        s.streaming = "While it builds: the scores are kept on the phone, so a game survives"
        s.queued = [QueuedMessage(text: "Make the numbers bigger too")]
        return s
    }

    /// Done: built, on the phone, and a reply.
    static var done: ConversationState {
        var s = ready
        s.items = [
            ConversationItem(id: "1", at: at(0), kind: .message(user: true, text: "Make me a scorekeeper for two teams", linkURL: nil, linkLabel: nil)),
            ConversationItem(id: "2", at: at(2), kind: .message(user: false, text: "Nothing in the store fits, so I’m making one: two big numbers, a tap adds a point, a long press takes one away.", linkURL: nil, linkLabel: nil)),
            ConversationItem(id: "4", at: at(10), kind: .build(BuildCardState(
                title: "Scorekeeper", status: .done, position: 4, detail: "",
                steps: ["Looked in the store", "Wrote it: 212 lines of Rust", "Built it in 9s"],
                seconds: 48, started: nil))),
            ConversationItem(id: "6", at: at(60), kind: .message(user: false, text: "It’s on your phone. Tap a side to score; hold to take a point back. Want team names?", linkURL: nil, linkLabel: nil)),
            ConversationItem(id: "7", at: at(90), kind: .message(user: true, text: "Yes, and let me pick their colours", linkURL: nil, linkLabel: nil)),
        ]
        s.live = LiveRun(detail: "Looking at the app’s code", started: Date().addingTimeInterval(-4), steps: [])
        return s
    }
}
