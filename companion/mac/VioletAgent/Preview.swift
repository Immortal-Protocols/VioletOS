// `--preview SCREEN`: the window with made-up data, to look at and photograph each screen without a phone. Nothing
// here reaches a phone, an agent or the network (except the leaderboard's public GitHub question). With
// `--snapshot DIR --snapshot-screens a,b,c` it visits each screen and writes it as a PNG (Snapshot.swift).
import SwiftUI

enum PreviewScreen: String, CaseIterable {
    case welcome, phone, code, relayDown = "relay-down", keysMissing = "keys-missing", camera, paired, onboardingAgents = "onboarding-agents"
    case agentEmpty = "agent-empty", agent, missions, leaderboard, agents

    static var requested: PreviewScreen? {
        let args = CommandLine.arguments
        guard let i = args.firstIndex(of: "--preview") else { return nil }
        return i + 1 < args.count ? PreviewScreen(rawValue: args[i + 1]) ?? .agent : .agent
    }
}

struct PreviewRoot: View {
    let host: HostModel
    let first: PreviewScreen
    @State private var screen: PreviewScreen?
    @State private var draft = ""

    private var shown: PreviewScreen { screen ?? first }

    var body: some View {
        Group {
            switch shown {
            case .welcome: OnboardingView(host: host, done: {}, preview: (.welcome, nil))
            case .phone: OnboardingView(host: host, done: {}, preview: (.phone, nil))
            case .code: OnboardingView(host: host, done: {}, preview: (.code, .waiting))
            case .relayDown: OnboardingView(host: host, done: {}, preview: (.code, .relayDown))
            case .keysMissing: OnboardingView(host: host, done: {}, preview: (.welcome, .keysMissing))
            case .camera: OnboardingView(host: host, done: {}, preview: (.code, .cameraProblem("Allow the camera for Violet Agent in System Settings › Privacy & Security › Camera.")))
            case .paired: OnboardingView(host: host, done: {}, preview: (.paired, nil))
            case .onboardingAgents: OnboardingView(host: host, done: {}, preview: (.agents, nil))
            case .agentEmpty, .agent, .missions, .leaderboard, .agents: hub
            }
        }
        .id(shown)
        .frame(minWidth: 980, minHeight: 680)
        .background(Violet.ground)
        .ignoresSafeArea()
        .onReceive(NotificationCenter.default.publisher(for: Snapshot.show)) { note in
            if let name = note.object as? String, let s = PreviewScreen(rawValue: name) { screen = s }
        }
    }

    private var section: HubSection {
        switch shown {
        case .missions, .leaderboard: return .missions
        case .agents: return .agents
        default: return .agent
        }
    }

    private var hub: some View {
        HStack(spacing: 0) {
            HubRail(phones: [RailPhone(key: "p", name: "Violet phone", online: true, direct: true, busy: shown == .agent ? "building an app" : nil),
                             RailPhone(key: "e", name: "Emulator", online: false, direct: false, busy: nil)],
                    selectedPhone: "p",
                    sections: [.agent, .apps, .missions, .shield, .settings],
                    section: section,
                    agents: [RailAgent(name: "on this mac", state: "running", ready: true),
                             RailAgent(name: "codex", state: "signed in", ready: true),
                             RailAgent(name: "claude code", state: "found", ready: true)],
                    selectPhone: { _ in }, select: { s in
                        switch s {
                        case .missions: screen = .missions
                        case .agents: screen = .agents
                        default: screen = .agent
                        }
                    }, pairAnother: {})
            Hairline(vertical: true)
            Group {
                switch shown {
                case .missions: MissionsView(build: { m in draft = "Make me \(m.name.lowercased())"; screen = .agent })
                case .leaderboard: LeaderboardPreview()
                case .agents: AgentsView(host: host, model: nil, openMissions: { screen = .missions })
                case .agentEmpty: AgentConversationView(state: Self.empty, actions: ConversationActions(), draft: $draft)
                default: AgentConversationView(state: Self.working, actions: ConversationActions(), draft: $draft)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }

    static var empty: ConversationState {
        var s = ConversationState()
        s.phoneName = "Violet phone"
        s.online = true
        s.canCompose = true
        return s
    }

    /// A conversation in the middle of things: a build done, one running, a yes it needs, a reply being written.
    static var working: ConversationState {
        var s = empty
        let t0 = Date().addingTimeInterval(-420)
        func at(_ s: Double) -> Date { t0.addingTimeInterval(s) }
        s.items = [
            ConversationItem(id: "1", at: at(0), kind: .message(user: true, text: "Make me a simple scorekeeper for two teams", linkURL: nil, linkLabel: nil)),
            ConversationItem(id: "2", at: at(2), kind: .message(user: false, text: "Nothing in the store fits, so I’m starting one: two big numbers, a tap adds a point, a long press takes one away.", linkURL: nil, linkLabel: nil)),
            ConversationItem(id: "3", at: at(3), kind: .build(BuildCardState(
                title: "Scorekeeper", status: .done, position: 4,
                detail: "Installed with its own tile on Home.",
                steps: ["Looked in the store: no scorekeeper with two teams", "Wrote apps/scorekeeper/main.rs (212 lines)", "Built for AArch64 in 9 s", "Installed and opened once on the phone"],
                seconds: 48, started: nil))),
            ConversationItem(id: "4", at: at(60), kind: .message(user: false, text: "It’s on your phone. Want the team names to be editable?", linkURL: nil, linkLabel: nil)),
            ConversationItem(id: "5", at: at(200), kind: .message(user: true, text: "Yes, and share it to the store when it’s done", linkURL: nil, linkLabel: nil)),
            ConversationItem(id: "6", at: at(203), kind: .run(seconds: 6, steps: ["Read apps/scorekeeper/main.rs", "Planned an edit: a name field over each score"], stopped: false)),
            ConversationItem(id: "7", at: at(210), kind: .build(BuildCardState(
                title: "Scorekeeper, with team names", status: .running, position: 3,
                detail: "cargo build --release · compiling scorekeeper",
                steps: ["Edited apps/scorekeeper/main.rs", "Building for AArch64"],
                seconds: nil, started: Date().addingTimeInterval(-19), canStop: true))),
            ConversationItem(id: "8", at: at(215), kind: .approval(ApprovalState(
                title: "Publish Scorekeeper to the store",
                detail: "A public GitHub repository, violet-scorekeeper, tagged violetos, from your account. Anyone can install it.",
                reason: "you asked: “share it to the store when it’s done”"))),
        ]
        s.streaming = "While it builds: the names are kept on the phone, so they’re still there tomorrow"
        s.queued = [QueuedMessage(text: "Make the numbers bigger too")]
        s.heard = ""
        return s
    }
}

/// The leaderboard alone, as the Missions section shows it.
private struct LeaderboardPreview: View {
    var body: some View {
        MissionsView(build: { _ in }, leaderboardFirst: true)
    }
}
