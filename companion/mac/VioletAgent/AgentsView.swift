// Agents: who does the work. The model on this Mac, ChatGPT through Codex, Claude Code, and any agent that can read a
// repository. What each is for, whether it is ready, and one thing to do with it.
import AppKit
import SwiftUI

enum InstalledAgents {
    /// Claude Code's command, where its installers put it.
    static var claudeCode: URL? {
        let home = FileManager.default.homeDirectoryForCurrentUser.path
        return ["\(home)/.local/bin/claude", "\(home)/.claude/local/claude", "/opt/homebrew/bin/claude", "/usr/local/bin/claude"]
            .map(URL.init(fileURLWithPath:))
            .first { FileManager.default.isExecutableFile(atPath: $0.path) }
    }

    static let claudePrompt = """
    You are working on Violet OS, an open-source phone OS on seL4 (https://github.com/Immortal-Protocols/VioletOS). \
    Read AGENTS.md and README.md first. Pick an open mission from the Violet Agent app (Missions), or ask me which one, \
    then give me a plan before you write code. Keep CI under five minutes and test with a host integration test.
    """
}

struct AgentConnectionList: View {
    var model: AgentModel?
    var compact = false
    var openMissions: (() -> Void)? = nil

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if let model {
                LocalRow(model: model, compact: compact)
                CodexRow(model: model, compact: compact)
            } else {
                ConnectionRow(name: "On this Mac", what: "Inkling 2 Mini. Private; no account.", state: "starts with your first phone", ready: false) { EmptyView() }
                ConnectionRow(name: "ChatGPT · Codex", what: "Harder builds, with the plan you already pay for.", state: "after pairing", ready: false) { EmptyView() }
            }
            ClaudeRow(compact: compact)
            if !compact {
                ConnectionRow(name: "Any other agent", what: "Every mission comes with a prompt. Copy it and give it to the agent you use, with the repository.",
                              state: "", ready: true) {
                    if let openMissions { Button("missions", action: openMissions).buttonStyle(VioletKey(kind: .quiet, small: true)) }
                }
            }
        }
    }
}

private struct LocalRow: View {
    @ObservedObject var model: AgentModel
    let compact: Bool
    var body: some View {
        let summary = model.localModelsSummary
        ConnectionRow(name: "On this Mac", what: "Inkling 2 Mini hears, talks and builds here. Private; no account.",
                      state: summary.shortLabel.lowercased(), ready: summary.runningCount > 0) {
            if model.voiceCanStart {
                Button("start") { model.startVoiceModels() }.buttonStyle(VioletKey(kind: .quiet, small: true))
            }
        }
    }
}

private struct CodexRow: View {
    @ObservedObject var model: AgentModel
    let compact: Bool
    var body: some View {
        ConnectionRow(name: "ChatGPT · Codex", what: "Harder turns and faster builds, with your ChatGPT plan.",
                      state: state, ready: model.codexSignIn == .signedIn) {
            if model.codexSignIn != .signedIn {
                Button(model.codexSignIn == .inTerminal ? "start again" : "sign in", action: model.signInToCodex)
                    .buttonStyle(VioletKey(kind: .ink, small: true))
                    .disabled(model.codexSignIn == .checking && model.codexInstalled)
            }
        }
    }

    private var state: String {
        if !model.codexInstalled { return "needs codex cli 0.167.1 and node" }
        switch model.codexSignIn {
        case .checking: return "checking"
        case .required: return "not signed in"
        case .inTerminal: return "finish signing in, in terminal"
        case .signedIn: return (model.codexConnectionMessage ?? "signed in").lowercased()
        }
    }
}

private struct ClaudeRow: View {
    let compact: Bool
    @State private var copied = false
    var body: some View {
        let found = InstalledAgents.claudeCode != nil
        ConnectionRow(name: "Claude Code", what: "Works on the OS and its missions from this checkout. Give it the prompt; it reads the repository.",
                      state: found ? "on this mac" : "not found on this mac", ready: found) {
            Button(copied ? "copied" : "copy prompt") {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(InstalledAgents.claudePrompt, forType: .string)
                withAnimation(Violet.ease) { copied = true }
                DispatchQueue.main.asyncAfter(deadline: .now() + 1.5) { withAnimation(Violet.ease) { copied = false } }
            }
            .buttonStyle(VioletKey(kind: .quiet, small: true))
        }
    }
}

struct ConnectionRow<Action: View>: View {
    let name: String
    let what: String
    let state: String
    let ready: Bool
    @ViewBuilder var action: Action

    var body: some View {
        HStack(alignment: .center, spacing: 14) {
            Rectangle()
                .fill(ready ? Violet.ink : Color.clear)
                .overlay(Rectangle().strokeBorder(ready ? Violet.ink : Violet.inkFaint, lineWidth: 1))
                .frame(width: 7, height: 7)
            VStack(alignment: .leading, spacing: 3) {
                HStack(alignment: .firstTextBaseline, spacing: 10) {
                    Text(name).font(Violet.sans(15.5)).foregroundStyle(Violet.ink)
                    if !state.isEmpty { MonoLabel(state).lineLimit(1) }
                }
                Text(what).font(Violet.sans(13)).foregroundStyle(Violet.inkSoft).fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: 10)
            action
        }
        .lineBox(Violet.line, padding: EdgeInsets(top: 12, leading: 14, bottom: 12, trailing: 12))
    }
}

/// The hub's agents section.
struct AgentsView: View {
    let host: HostModel
    var model: AgentModel?
    let openMissions: () -> Void
    @State private var models = false

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 22) {
                VStack(alignment: .leading, spacing: 12) {
                    Text("Agents.").violetDisplay(48)
                    Text("Your agent thinks on this Mac. Connect the agents you already use, and it hands them the harder work; point them at a mission and they build Violet itself.")
                        .font(Violet.sans(17))
                        .foregroundStyle(Violet.inkSoft)
                        .lineSpacing(4)
                        .fixedSize(horizontal: false, vertical: true)
                        .frame(maxWidth: 560, alignment: .leading)
                }
                AgentConnectionList(model: model, openMissions: openMissions)
                HStack(spacing: 10) {
                    Button("local models") { models = true }.buttonStyle(VioletKey(kind: .quiet, small: true))
                    GitHubSetupButton(tileWall: true)
                }
                MonoLabel("github publishes what you share to the store · the models download once and stay on this mac")
            }
            .padding(.horizontal, 44)
            .padding(.vertical, 40)
            .frame(maxWidth: 820, alignment: .leading)
        }
        .scrollIndicators(.never)
        .background(Violet.ground)
        .sheet(isPresented: $models) {
            AgentModalPanel(title: "Local models", width: 560) { HostLocalModelsView(host: host) }
        }
    }
}
