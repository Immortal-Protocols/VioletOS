// Violet Agent for macOS: pairs with the VioletOS phone by its QR code and
// runs its agent, Rose (RoseAgent.swift), who hears the phone, talks, and has
// the apps she is asked for built and installed. See companion/mac/README.md.
import SwiftUI

/// Starts the agent when the app launches, whether or not a window appears
/// (macOS may not show one, for example while another copy is running).
final class AppDelegate: NSObject, NSApplicationDelegate {
    /// One model for the app and its window (the window observes it for the Locomo tab).
    static let shared = AgentModel()
    func applicationWillTerminate(_ notification: Notification) { AppDelegate.shared.stopBuilder() }

    func applicationDidFinishLaunching(_ notification: Notification) {
        AppDelegate.shared.start()
    }
}

@main
struct VioletAgentApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    @ObservedObject private var model: AgentModel
    @State private var tab = Tab.agent
    private enum Tab { case agent, apps, shield, locomo, add }

    init() {
        model = AppDelegate.shared
    }

    var body: some Scene {
        WindowGroup("Violet Agent") {
            TabView(selection: $tab) {
                ContentView()
                    .tabItem { Label("Agent", systemImage: "waveform") }
                    .tag(Tab.agent)
                PhoneAppsView(runner: model.macRunner) {
                    tab = .agent
                }
                    .tabItem { Label("Apps", systemImage: "square.grid.2x2") }
                    .tag(Tab.apps)
                List { ShieldSection() }
                    .tabItem { Label("Violet Shield", systemImage: "shield") }
                    .tag(Tab.shield)
                if model.locomoApp != nil {
                    LocomoView {
                        tab = .add
                        model.removeLocomo()
                    }
                    .tabItem { Label("Locomo Music", systemImage: "music.note") }
                    .tag(Tab.locomo)
                }
                Form {
                    Section("Local Plugins") {
                        Label("Locomo Music", systemImage: "music.note")
                        Text("Generate songs on this Mac and play them on your paired device.")
                            .foregroundStyle(.secondary)
                        if model.locomoApp == nil {
                            Button("Set Up Locomo Music") { model.setupLocomo() }
                                .buttonStyle(.borderedProminent)
                                .disabled(model.locomoInstalling)
                            if model.locomoInstalling { ProgressView().controlSize(.small) }
                            Text(model.locomoStatus).foregroundStyle(.secondary)
                        } else {
                            Button("Open Locomo Music Tab") { tab = .locomo }
                        }
                    }
                }
                .formStyle(.grouped)
                .tabItem { Text("+").accessibilityLabel("Add Local Plugin") }
                .tag(Tab.add)
            }
                .environmentObject(model)
                .frame(minWidth: 560, minHeight: 640)
                .onChange(of: model.locomoApp) { _, app in
                    if app != nil && tab == .add { tab = .locomo }
                }
        }
        .defaultSize(width: 960, height: 820)
        .windowResizability(.contentMinSize)
        Settings { CompanionSettingsView().environmentObject(model) }
    }
}

struct LocomoView: View {
    @EnvironmentObject var model: AgentModel
    let remove: () -> Void

    var body: some View {
        Form {
            Section("Locomo Music") {
                Text(model.locomoStatus)
                Button("Enable One-Tap Generation…") { LocomoSetup.requestAccessibility() }
                Button("Remove Plugin", action: remove)
                    .disabled(model.locomoRunning)
            }
        }
        .formStyle(.grouped)
    }
}

struct Pill: View {
    let ok: Bool
    let text: String
    var body: some View {
        HStack(spacing: 8) {
            Circle().fill(ok ? Color.green : Color.orange).frame(width: 9, height: 9)
            Text(text).font(.callout).lineLimit(2)
            Spacer(minLength: 0)
        }
    }
}

/// The agent's name ("Violet" until changed), saved on the Mac and shown on the phone.
struct NameField: View {
    @EnvironmentObject var model: AgentModel
    @State private var editing = false
    @State private var name = ""
    var body: some View {
        if editing {
            TextField("Name", text: $name).frame(width: 140).textFieldStyle(.roundedBorder)
                .onSubmit { model.rename(name); editing = false }
        } else {
            Button("Rename…") { name = model.agentName; editing = true }
        }
    }
}

struct ContentView: View {
    @EnvironmentObject var model: AgentModel
    @ObservedObject private var accounts = CompanionAccounts.shared
    @State private var scrolledDown = false
    @State private var typed = ""
    @State private var advancedOptions = false
    @State private var workspaceError = false
    @FocusState private var composerFocused: Bool

    private var githubConnected: Bool { accounts.github.username != nil }
    private var showGitHubSuggestion: Bool { !githubConnected && !model.githubSharingDismissed }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                VioletTitleMark()
                Text(model.agentName).font(.title3.weight(.semibold))
                Spacer()
                NameField()
                Button("Advanced Options…", systemImage: "slider.horizontal.3") {
                    advancedOptions.toggle()
                }
                .sheet(isPresented: $advancedOptions) {
                    AgentModalPanel(title: "Advanced Options") {
                        AdvancedAgentOptions().environmentObject(model)
                    }
                }
                if model.phone != nil {
                    Button("Unpair", action: model.unpair)
                }
            }
            Divider()

            ScrollViewReader { proxy in
                ScrollView {
                    VStack(alignment: .leading, spacing: 15) {
                        if model.hasMadeFirstApp {
                            if githubConnected {
                                VStack(alignment: .leading, spacing: 8) {
                                    Text("Do more with your apps")
                                        .font(.headline)
                                        .accessibilityAddTraits(.isHeader)
                                    GitHubSharingCard()
                                }
                            }
                        } else {
                            AgentSetupView { idea in
                                typed = idea
                                composerFocused = true
                            }
                        }
                        ForEach(model.lines) { l in
                            Text(l.text)
                                .padding(10)
                                .background(l.user ? Color.purple.opacity(0.18) : Color.gray.opacity(0.14), in: RoundedRectangle(cornerRadius: 10))
                                .frame(maxWidth: .infinity, alignment: l.user ? .trailing : .leading)
                                .id(l.id)
                        }
                        if !model.heard.isEmpty {
                            Text(model.heard).italic().foregroundStyle(.secondary).frame(maxWidth: .infinity, alignment: .trailing)
                        }
                    }
                }
                .onScrollGeometryChange(for: Bool.self) { geometry in
                    geometry.contentOffset.y + geometry.contentInsets.top > 1
                } action: { _, isScrolledDown in
                    scrolledDown = isScrolledDown
                }
                .overlay(alignment: .top) {
                    if scrolledDown && (model.showingCodexBuildOffer || showGitHubSuggestion) {
                        setupCards
                            .background(AgentGraphite.background)
                    }
                }
                .onChange(of: model.lines.count) { _, _ in
                    if let last = model.lines.last { proxy.scrollTo(last.id, anchor: .bottom) }
                }
            }
            HStack(spacing: 9) {
                Image(systemName: "waveform")
                    .foregroundStyle(Color.purple)
                    .padding(7)
                    .background(Color.purple.opacity(0.09), in: RoundedRectangle(cornerRadius: 8))
                    .accessibilityHidden(true)
                TextField(model.canCompose ? "Type to \(model.agentName)" : "Available when the models are running", text: $typed)
                    .textFieldStyle(.plain)
                    .disabled(!model.canCompose)
                    .focused($composerFocused)
                    .onSubmit(send)
                Button(action: send) {
                    Label("Send", systemImage: "paperplane.fill").labelStyle(.iconOnly)
                }
                .buttonStyle(.borderedProminent)
                .tint(AgentGraphite.accent)
                .disabled(typed.isEmpty || !model.canCompose)
            }
            .padding(7)
            .background(AgentGraphite.panel, in: RoundedRectangle(cornerRadius: 11))
            .overlay(RoundedRectangle(cornerRadius: 11).strokeBorder(AgentGraphite.rule))
            HStack {
                AgentModelStatusView()
                Spacer()
                if model.codexSignIn == .signedIn, let message = model.codexConnectionMessage {
                    Label(message, systemImage: "checkmark.circle")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                if model.workspaceFailed {
                    Button {
                        workspaceError.toggle()
                    } label: {
                        Label("Workspace error", systemImage: "exclamationmark.circle.fill")
                            .foregroundStyle(.red)
                    }
                    .buttonStyle(.borderless)
                    .sheet(isPresented: $workspaceError) {
                        AgentModalPanel(title: "App workspace") {
                            VStack(alignment: .leading, spacing: 10) {
                                Text(model.workspaceState).foregroundStyle(.secondary)
                                if model.workspaceCanRetry {
                                    HStack {
                                        Button("View log") { NSWorkspace.shared.open(model.setupLog("workspace-setup.log")) }
                                        Button("Retry setup") { workspaceError = false; model.retryWorkspace() }
                                            .buttonStyle(.borderedProminent)
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        .padding(20)
        .background(AgentGraphite.background)
        .foregroundStyle(AgentGraphite.ink)
        .tint(AgentGraphite.accent)
        .environment(\.colorScheme, .dark)
        .task { await accounts.refreshGitHub() }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
            Task { await accounts.refreshGitHub() }
        }
        .sheet(isPresented: $model.scanning) {
            PairSheet().environmentObject(model)
        }
    }

    private var setupCards: some View {
        VStack(spacing: 8) {
            if model.showingCodexBuildOffer {
                AgentSetupCard(title: "Build faster with ChatGPT",
                               detail: model.codexConnectionMessage ?? "Violet will use ChatGPT for the apps you build next.",
                               pinned: true) {
                    Button(model.codexSignIn == .inTerminal ? "Restart sign-in…" : "Sign in with ChatGPT…",
                           action: model.signInToCodex)
                        .buttonStyle(.bordered)
                        .disabled(model.codexSignIn == .checking && model.codexInstalled)
                    Button(action: model.dismissCodexBuildOffer) {
                        Label("Dismiss ChatGPT suggestion", systemImage: "xmark").labelStyle(.iconOnly)
                    }
                    .buttonStyle(.borderless)
                }
            }
            if showGitHubSuggestion {
                GitHubSharingCard(pinned: true, dismiss: model.dismissGitHubSharing)
            }
        }
    }

    private func send() {
        let t = typed.trimmingCharacters(in: .whitespaces)
        guard !t.isEmpty, model.canCompose else { return }
        typed = ""
        model.userTurn(t)
    }
}

/// Pairing: this Mac shows a code for the phone's camera, or reads the phone's.
struct PairSheet: View {
    @EnvironmentObject var model: AgentModel
    @State private var scan = false

    var body: some View {
        VStack(spacing: 12) {
            Picker("", selection: $scan) {
                Text("Show this Mac's code").tag(false)
                Text("Scan the phone's code").tag(true)
            }
            .pickerStyle(.segmented)
            .frame(width: 420)
            .padding(.top, 18)
            if scan {
                ScannerView(onCode: { s in
                    if let inv = Invitation(s), !inv.fromMac { model.pair(inv) } else { model.scanning = false }
                }, onCancel: { model.scanning = false })
            } else {
                CodeView().environmentObject(model)
            }
        }
        .onChange(of: scan) { _, now in if now { model.cancelCode() } }
        .onDisappear { model.cancelCode() }
    }
}

struct CodeView: View {
    @EnvironmentObject var model: AgentModel

    var body: some View {
        VStack(spacing: 14) {
            Text("Scan this code with the phone").font(.title2.bold())
            Text("Open Agent on the phone and tap Scan the Mac's code. The code works once.").foregroundStyle(.secondary)
            if let code = model.showingCode, let png = qrPNG(code), let image = NSImage(data: png) {
                Image(nsImage: image).interpolation(.none).resizable().frame(width: 420, height: 420)
                    .padding(16).background(.white, in: RoundedRectangle(cornerRadius: 16))
            } else {
                ProgressView().frame(width: 420, height: 420)
            }
            Pill(ok: model.relayUp, text: model.relayUp ? "Waiting for the phone" : "Connecting to the relay…").frame(width: 300)
            Button("Cancel") { model.scanning = false }.keyboardShortcut(.cancelAction)
        }
        .padding(24)
        .onAppear { if model.showingCode == nil { model.showCode() } }
    }
}
