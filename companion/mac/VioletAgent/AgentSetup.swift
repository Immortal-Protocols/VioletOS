import SwiftUI

enum AgentSetupTool {
    private static let paths = ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"]

    static func withoutChariot(_ env: [String: String]) -> [String: String] {
        env.filter { key, _ in
            !key.hasPrefix("CHARIOT_") && !key.hasPrefix("VIOLET_CHARIOT") && !key.hasPrefix("VIOLET_TRIAL_")
        }
    }

    private static var environment: [String: String] {
        var env = withoutChariot(ProcessInfo.processInfo.environment)
        env["PATH"] = (paths + [env["PATH"] ?? ""]).joined(separator: ":")
        return env
    }

    static func executable(_ name: String) -> String? {
        environment["PATH"]?.split(separator: ":").map { "\($0)/\(name)" }.first {
            $0.hasPrefix("/") && FileManager.default.isExecutableFile(atPath: $0)
        }
    }

    static func run(_ executable: String, _ arguments: [String], log: URL, append: Bool = false,
                    environment overrides: [String: String] = [:]) async -> Bool {
        await Task.detached(priority: .utility) {
            do {
                if !append || !FileManager.default.fileExists(atPath: log.path) {
                    try Data().write(to: log)
                }
                let output = try FileHandle(forWritingTo: log)
                defer { try? output.close() }
                if append { try output.seekToEnd() }
                let process = Process()
                process.executableURL = URL(fileURLWithPath: executable)
                process.arguments = arguments
                process.environment = environment.merging(overrides) { _, value in value }
                process.standardInput = FileHandle.nullDevice
                process.standardOutput = output
                process.standardError = output
                try process.run()
                process.waitUntilExit()
                return process.terminationStatus == 0
            } catch {
                return false
            }
        }.value
    }

    static var githubCLI: String? {
        #if arch(arm64)
        let suffix = "arm64"
        #else
        let suffix = "amd64"
        #endif
        if let binary = Bundle.main.url(forResource: "gh-" + suffix, withExtension: nil),
           FileManager.default.isExecutableFile(atPath: binary.path) { return binary.path }
        return executable("gh")
    }

    /// Launch the CLI's interactive device flow in Terminal so the user can see its code.
    static func signInToGitHub() async throws {
        guard let gh = githubCLI else { throw CocoaError(.fileNoSuchFile) }
        let file = FileManager.default.temporaryDirectory
            .appendingPathComponent("violet-github-\(UUID().uuidString).command")
        func quote(_ value: String) -> String {
            "'" + value.replacingOccurrences(of: "'", with: "'\\''") + "'"
        }
        let config = ProcessInfo.processInfo.environment["GH_CONFIG_DIR"]
            .map { "export GH_CONFIG_DIR=\(quote($0))\n" } ?? ""
        let script = """
        #!/bin/sh
        trap '/bin/rm -f -- "$0"' EXIT
        \(config)\(quote(gh)) auth login --hostname github.com --web
        """ + "\n"
        do {
            try script.write(to: file, atomically: true, encoding: .utf8)
            try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: file.path)
            let terminal = URL(fileURLWithPath: "/System/Applications/Utilities/Terminal.app")
            _ = try await NSWorkspace.shared.open([file], withApplicationAt: terminal, configuration: .init())
        } catch {
            try? FileManager.default.removeItem(at: file)
            throw error
        }
    }
}

struct AgentModalPanel<Content: View>: View {
    @Environment(\.dismiss) private var dismiss
    let title: String
    var width: CGFloat = 380
    @ViewBuilder let content: () -> Content

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text(title)
                .font(.title2.weight(.semibold))
                .accessibilityAddTraits(.isHeader)
            content()
                .frame(maxWidth: .infinity, alignment: .leading)
            HStack {
                Spacer()
                Button("Done") { dismiss() }
                    .keyboardShortcut(.cancelAction)
            }
        }
        .padding(24)
        .frame(width: width)
        .foregroundStyle(TileWall.ink)
        .tint(TileWall.ink)
        .environment(\.colorScheme, .light)
        .presentationBackground(TileWall.tile)
    }
}

struct AdvancedAgentOptions: View {
    @EnvironmentObject private var model: AgentModel
    @State private var installing = false
    @State private var installError: String?

    private var signedIn: Bool { model.codexSignIn == .signedIn }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Picker("Voice Backend", selection: Binding(get: { model.backendKind }, set: model.setBackend)) {
                ForEach(AgentBackendKind.allCases) { backend in
                    Text(backend.label).tag(backend)
                }
            }
            .pickerStyle(.menu)

            Divider()

            HStack {
                Text("GitHub").fontWeight(.semibold)
                Spacer()
                GitHubSetupButton()
            }

            ChariotStatusRow(model: model)

            Divider()

            Text("Codex").fontWeight(.semibold)
            Text(signedIn ? model.codexState : "Violet uses Local Inkling by default. Sign in to add Codex CLI for complex turns and app builds.")
                .font(.callout)
                .foregroundStyle(.secondary)
            if !model.codexInstalled {
                Button(installing ? "Installing Codex…" : "Install Codex") { installCodex() }
                    .disabled(installing)
            } else if model.codexSignIn == .required || model.codexSignIn == .inTerminal {
                Button(model.codexSignIn == .inTerminal ? "Restart sign-in…" : "Sign in with ChatGPT…",
                       action: model.signInToCodex)
            } else if !signedIn {
                Text(model.codexState).font(.caption).foregroundStyle(.secondary)
            }
            if let installError {
                Text(installError).font(.callout).foregroundStyle(.secondary)
            }

            Divider()

            Toggle("Apps on this phone may ask this model", isOn: $model.appModelEnabled)
            Text("Apps with the llm permission send questions and photos here, such as a meal to fill in. " + model.appModelState + ".")
                .font(.caption)
                .foregroundStyle(.secondary)
        }
        .onAppear { model.recheckCodexInstallation() }
    }

    private func installCodex() {
        guard let brew = AgentSetupTool.executable("brew") else {
            installError = "Install Homebrew first, then retry Codex setup."
            NSWorkspace.shared.open(URL(string: "https://brew.sh/")!)
            return
        }
        installing = true
        installError = nil
        Task {
            let log = model.setupLog("cli-setup.log")
            let ok = await AgentSetupTool.run(brew, ["install", "--cask", "codex"], log: log)
            installing = false
            if !ok { installError = "Couldn’t install Codex. See cli-setup.log." }
            model.recheckCodexInstallation()
        }
    }
}

struct VioletTitleMark: View {
    var body: some View {
        ZStack {
            ForEach(0..<5) { index in
                Ellipse().fill(TileWall.ink)
                    .frame(width: 6.5, height: 8)
                    .offset(y: -5)
                    .rotationEffect(.degrees(Double(index) * 72))
            }
            Circle()
                .fill(TileWall.ground)
                .frame(width: 2.6, height: 2.6)
        }
        .frame(width: 21, height: 21)
        .accessibilityHidden(true)
    }
}

struct AgentSetupView: View {
    @EnvironmentObject private var model: AgentModel
    @State private var sample: FirstAppExample = .plants
    let useIdea: (String) -> Void

    var body: some View {
        TileWallRow(firstFraction: 0.61) {
            VStack(alignment: .leading, spacing: 12) {
                Text("Make your first phone app")
                    .font(.system(size: 37, weight: .medium))
                    .tracking(-1.2)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityAddTraits(.isHeader)
                if let phone = model.phone {
                    Label(model.online ? "\(phone.displayName) connected" : "Paired with \(phone.displayName)",
                          systemImage: model.online ? "checkmark.circle.fill" : "iphone")
                        .font(.callout)
                        .foregroundStyle(TileWall.muted)
                }
                VStack(alignment: .leading, spacing: 5) {
                    Text("Try saying").font(.caption).foregroundStyle(TileWall.muted)
                    Text("“\(sample.prompt)”")
                        .font(.title3)
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityLabel("Example prompt: \(sample.prompt)")
                    if model.phone != nil && model.canCompose {
                        Button("Use this idea") { useIdea(sample.prompt) }
                            .buttonStyle(TileWallButton())
                    }
                }
                Spacer(minLength: 0)
                HStack(alignment: .bottom) {
                    sample.glyph.frame(width: 55, height: 55)
                    Spacer(minLength: 0)
                    examplePicker
                }
            }
            .padding(21)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            .background(TileWall.tile, in: TileWall.shape)

            examplePhone
                .padding(18)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(TileWall.tile, in: TileWall.shape)
        }
    }

    private var examplePicker: some View {
        HStack(spacing: 5) {
            Button("Previous example", systemImage: "chevron.left") { move(-1) }
                .labelStyle(.iconOnly)
            ForEach(FirstAppExample.allCases, id: \.self) { item in
                Button {
                    sample = item
                } label: {
                    Circle()
                        .fill(sample == item ? TileWall.signal : TileWall.muted.opacity(0.56))
                        .frame(width: 7, height: 7)
                        .frame(width: 19, height: 24)
                        .contentShape(Rectangle())
                }
                .accessibilityLabel(item.title)
                .accessibilityAddTraits(sample == item ? .isSelected : [])
            }
            Button("Next example", systemImage: "chevron.right") { move(1) }
                .labelStyle(.iconOnly)
        }
        .buttonStyle(.borderless)
        .foregroundStyle(TileWall.ink)
    }

    private var examplePhone: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("VioletOS").font(.system(size: 8, weight: .medium))
                Spacer()
                Image(systemName: "battery.100percent").font(.system(size: 8))
            }
            .foregroundStyle(TileWall.muted)

            Text(sample.title)
                .font(.system(size: 17, weight: .medium))
                .padding(.top, 8)
            switch sample {
            case .plants:
                phoneRow("Fern", icon: "leaf")
                phoneRow("Pothos", icon: "leaf")
            case .score:
                HStack(spacing: 6) {
                    scoreTile("Player 1", score: 12)
                    scoreTile("Player 2", score: 8)
                }
            case .packing:
                phoneRow("Charger", icon: "checkmark.square.fill")
                phoneRow("Socks", icon: "square")
                phoneRow("Toothbrush", icon: "square")
            }
            Spacer(minLength: 0)
            Capsule().fill(TileWall.muted)
                .frame(width: 40, height: 3)
                .frame(maxWidth: .infinity)
        }
        .padding(11)
        .frame(width: 146, height: 236)
        .background(TileWall.ground, in: RoundedRectangle(cornerRadius: 19))
        .overlay(RoundedRectangle(cornerRadius: 19).strokeBorder(TileWall.ink, lineWidth: 2))
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Example on a VioletOS phone: \(sample.title)")
    }

    private func phoneRow(_ title: String, icon: String) -> some View {
        HStack(spacing: 6) {
            Image(systemName: icon).foregroundStyle(TileWall.muted)
            Text(title)
            Spacer(minLength: 0)
        }
        .font(.system(size: 10, weight: .medium))
        .padding(7)
        .background(TileWall.tile, in: RoundedRectangle(cornerRadius: 6))
    }

    private func scoreTile(_ title: String, score: Int) -> some View {
        VStack(spacing: 5) {
            Text(title).font(.system(size: 8))
            Text(score.formatted()).font(.title3.bold()).monospacedDigit()
            Image(systemName: "plus").font(.system(size: 8))
        }
        .padding(5)
        .frame(maxWidth: .infinity)
        .background(TileWall.tile, in: RoundedRectangle(cornerRadius: 6))
    }

    private func move(_ offset: Int) {
        let examples = FirstAppExample.allCases
        guard let index = examples.firstIndex(of: sample) else { return }
        sample = examples[(index + offset + examples.count) % examples.count]
    }
}

private enum FirstAppExample: CaseIterable {
    case plants, score, packing

    var glyph: TileWallGlyph {
        switch self {
        case .plants: .leaf
        case .score: .score
        case .packing: .checklist
        }
    }

    var title: String {
        switch self {
        case .plants: "Plant log"
        case .score: "Game night"
        case .packing: "Trip checklist"
        }
    }

    var prompt: String {
        switch self {
        case .plants: "Make an app that tracks when I water my plants."
        case .score: "Make me a scorekeeper for game night."
        case .packing: "Make me a checklist for a weekend trip."
        }
    }
}

struct GitHubSharingCard: View {
    var dismiss: (() -> Void)?

    var body: some View {
        AgentSetupCard(title: "Share your app",
                       detail: "Publish your app’s code so others can find it and build on it.",
                       glyph: .share,
                       dismissLabel: "Dismiss GitHub suggestion",
                       dismiss: dismiss) {
            GitHubSetupButton(tileWall: true)
        }
    }
}

struct AgentSetupCard<Actions: View>: View {
    let title: String
    let detail: String
    let glyph: TileWallGlyph
    let dismissLabel: LocalizedStringKey
    let dismiss: (() -> Void)?
    @ViewBuilder let actions: Actions

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .top, spacing: 8) {
                Text(title)
                    .font(.title3.weight(.medium))
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityAddTraits(.isHeader)
                Spacer(minLength: 0)
                if let dismiss {
                    Circle().fill(TileWall.signal)
                        .frame(width: 8, height: 8)
                        .padding(.top, 6)
                        .accessibilityHidden(true)
                    Button(dismissLabel, systemImage: "xmark", action: dismiss)
                        .labelStyle(.iconOnly)
                        .buttonStyle(.borderless)
                }
            }
            Text(detail)
                .font(.callout)
                .foregroundStyle(TileWall.muted)
                .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 4)
            HStack(alignment: .bottom, spacing: 8) {
                glyph.frame(width: 43, height: 43)
                Spacer(minLength: 0)
                actions
            }
        }
        .padding(14)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(TileWall.tile, in: TileWall.shape)
    }
}

struct GitHubSetupButton: View {
    @ObservedObject private var accounts = CompanionAccounts.shared
    @State private var showingSetup = false
    @State private var signInMessage: String?
    var tileWall = false

    var body: some View {
        Group {
            if tileWall {
                setupButton.buttonStyle(TileWallButton())
            } else {
                setupButton.buttonStyle(.bordered)
            }
        }
        .sheet(isPresented: $showingSetup) {
            AgentModalPanel(title: accounts.github.username == nil ? "Set up GitHub" : "Share with GitHub") {
                VStack(alignment: .leading, spacing: 10) {
                    if let username = accounts.github.username {
                        Label("Connected as \(username)", systemImage: "checkmark.circle")
                        Text("Ask Violet to share an app you’ve made.")
                            .foregroundStyle(.secondary)
                    } else {
                        Text("Connect your GitHub account to publish and share your app’s source code.")
                            .foregroundStyle(.secondary)
                        if AgentSetupTool.githubCLI != nil {
                            Button("Sign in to GitHub…", action: signInToGitHub)
                        } else {
                            Text("GitHub CLI is unavailable.").foregroundStyle(.secondary)
                        }
                        if let message = signInMessage ?? accounts.github.message {
                            Text(message).font(.caption).foregroundStyle(.secondary)
                        }
                    }
                    Button("Refresh status") { Task { await accounts.refreshGitHub() } }
                        .buttonStyle(.borderless)
                }
            }
            .task { await accounts.refreshGitHub() }
        }
    }

    private var setupButton: some View {
        Button {
            showingSetup = true
        } label: {
            if accounts.github.username != nil {
                Label("GitHub connected", systemImage: "checkmark.circle")
            } else {
                Text("Set up GitHub")
            }
        }
    }

    private func signInToGitHub() {
        Task {
            do {
                try await AgentSetupTool.signInToGitHub()
                signInMessage = "Finish signing in in Terminal, then refresh status."
            } catch {
                signInMessage = "Couldn’t open GitHub sign-in. \(error.localizedDescription)"
            }
        }
    }
}

struct AgentModelStatusView: View {
    @EnvironmentObject private var model: AgentModel
    @State private var details = false

    private var summary: LocalModelsSummary { model.localModelsSummary }

    private var isBusy: Bool {
        model.downloadingVoiceModels || model.voiceStarting || model.importingInkling || model.locomoInstalling
    }

    private var statusDotColor: Color {
        if model.inklingStartupError != nil && !model.downloadingVoiceModels {
            return .red
        }
        if model.modelSetupMessage != nil || model.voiceStartupError != nil {
            return TileWall.signal
        }
        if model.voiceReady || summary.runningCount > 0 {
            return .green
        }
        if summary.loadedCount > 0 {
            return LocalModelState.ready.dotColor
        }
        return TileWall.muted.opacity(0.55)
    }

    private var modelsTooltip: String {
        var lines = [summary.shortLabel]
        if let names = summary.runningNamesSummary {
            lines.append(names)
        }
        return lines.joined(separator: "\n")
    }

    var body: some View {
        HStack(spacing: 7) {
            if let error = model.inklingStartupError, !model.downloadingVoiceModels {
                Label(error, systemImage: "exclamationmark.circle.fill")
                    .foregroundStyle(.red)
                    .lineLimit(1)
                    .truncationMode(.tail)
                if model.voiceCanStart {
                    Button("Retry startup", action: model.startVoiceModels)
                        .buttonStyle(.borderless)
                        .foregroundStyle(TileWall.ink)
                        .fixedSize()
                }
                Text("·")
                    .foregroundStyle(TileWall.muted.opacity(0.55))
                Text(summary.shortLabel)
                    .monospacedDigit()
                    .lineLimit(1)
                    .fixedSize()
                detailsButton
            } else {
                modelStatus
            }
        }
        .font(.caption)
        .foregroundStyle(.secondary)
        .help(modelsTooltip)
        .sheet(isPresented: $details) {
            AgentModalPanel(title: "Local models", width: 560) {
                AgentModelDetailsView(model: model)
            }
        }
    }

    @ViewBuilder private var modelStatus: some View {
        if isBusy {
            ProgressView().controlSize(.mini)
        } else {
            Circle()
                .fill(statusDotColor)
                .frame(width: 7, height: 7)
                .accessibilityHidden(true)
        }
        Text(status)
            .fixedSize()
        Text("·")
            .foregroundStyle(TileWall.muted.opacity(0.55))
        HStack(spacing: 4) {
            Text(summary.shortLabel)
                .monospacedDigit()
                .fixedSize()
            if let names = summary.runningNamesSummary, summary.runningCount > 0 {
                Text("(\(names))")
                    .foregroundStyle(TileWall.muted.opacity(0.85))
                    .lineLimit(1)
                    .truncationMode(.tail)
            }
        }
        .layoutPriority(-1)
        detailsButton
    }

    private var detailsButton: some View {
        Button("Details") { details = true }
            .buttonStyle(.borderless)
            .font(.caption.weight(.medium))
            .foregroundStyle(TileWall.ink)
            .fixedSize()
    }

    private var status: String {
        if model.importingInkling { return "Importing Inkling…" }
        if model.voiceReady {
            return model.activity == "idle" || model.activity == "listening" ? "Violet is ready" : model.activity.capitalized
        }
        if model.downloadingVoiceModels { return "Downloading models…" }
        if model.modelSetupMessage != nil || model.voiceStartupError != nil { return "Violet needs attention" }
        if !model.speechEnabled {
            return model.voiceModelsDownloaded ? "Models downloaded" : "Model setup paused"
        }
        return "Getting Violet ready…"
    }
}

private extension LocalModelState {
    var dotColor: Color {
        switch self {
        case .running: return .green
        case .ready: return Color(red: 0.25, green: 0.56, blue: 0.34)
        case .starting, .downloading: return TileWall.signal
        case .unavailable: return .red
        case .paused, .off: return TileWall.muted.opacity(0.45)
        }
    }

    var pillBackground: Color {
        switch self {
        case .running: return Color.green.opacity(0.14)
        case .ready: return Color(red: 0.25, green: 0.56, blue: 0.34).opacity(0.12)
        case .starting, .downloading: return TileWall.signal.opacity(0.13)
        case .unavailable: return Color.red.opacity(0.11)
        case .paused, .off: return TileWall.stone.opacity(0.55)
        }
    }

    var pillForeground: Color {
        switch self {
        case .running: return Color(red: 0.11, green: 0.46, blue: 0.20)
        case .ready: return Color(red: 0.20, green: 0.44, blue: 0.27)
        case .starting, .downloading: return Color(red: 0.76, green: 0.24, blue: 0.04)
        case .unavailable: return Color(red: 0.72, green: 0.14, blue: 0.14)
        case .paused, .off: return TileWall.muted
        }
    }

    var isBusy: Bool {
        self == .starting || self == .downloading
    }
}

private struct LocalModelStatusPill: View {
    let state: LocalModelState
    let isLoaded: Bool

    var body: some View {
        HStack(spacing: 5) {
            if state.isBusy {
                ProgressView()
                    .controlSize(.mini)
                    .scaleEffect(0.75)
                    .frame(width: 9, height: 9)
            } else {
                Circle()
                    .fill(state.dotColor)
                    .frame(width: 6.5, height: 6.5)
            }
            Text(state == .ready && isLoaded ? "Ready · Loaded" : state.label)
                .font(.caption2.weight(.medium))
        }
        .foregroundStyle(state.pillForeground)
        .padding(.horizontal, 8)
        .padding(.vertical, 3)
        .background(state.pillBackground, in: Capsule())
        .fixedSize()
    }
}

private struct LocalModelActionButtonStyle: ButtonStyle {
    @Environment(\.isEnabled) private var enabled
    var prominent: Bool = false

    func makeBody(configuration: Configuration) -> some View {
        let fill = prominent && enabled ? TileWall.ink : TileWall.stone
        configuration.label
            .font(.caption.weight(.medium))
            .padding(.horizontal, 9)
            .padding(.vertical, 4)
            .foregroundStyle(prominent && enabled ? TileWall.tile : TileWall.ink)
            .background(fill, in: RoundedRectangle(cornerRadius: 6, style: .continuous))
            .opacity(enabled ? (configuration.isPressed ? 0.76 : 1) : 0.45)
    }
}

private struct LocalModelRowView: View {
    let entry: LocalModelEntry
    let importingInkling: Bool
    let downloadingVoiceModels: Bool
    let locomoInstalling: Bool
    let onAction: (LocalModelAction) -> Void

    private var rowBusyLabel: String? {
        if entry.state == .downloading { return "Downloading…" }
        if importingInkling && (entry.id == "inkling-llm" || entry.id == "local-builder") {
            return "Importing…"
        }
        if locomoInstalling && entry.id == "locomo-music" {
            return "Installing…"
        }
        if downloadingVoiceModels && entry.action == .installVoiceModels {
            return "Downloading…"
        }
        return nil
    }

    private func isProminent(_ action: LocalModelAction) -> Bool {
        switch action {
        case .installVoiceModels, .installLocomo, .importInkling, .startVoiceModels:
            return true
        case .retryInkling, .openInklingFolder:
            return false
        }
    }

    private func isDisabled(_ action: LocalModelAction) -> Bool {
        switch action {
        case .installVoiceModels, .startVoiceModels:
            return downloadingVoiceModels
        case .installLocomo:
            return locomoInstalling
        case .importInkling, .retryInkling:
            return importingInkling
        case .openInklingFolder:
            return false
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            HStack(alignment: .center, spacing: 7) {
                Text(entry.name)
                    .font(.callout.weight(.semibold))
                    .foregroundStyle(TileWall.ink)
                    .lineLimit(1)
                Text(entry.role.label)
                    .font(.caption2.weight(.medium))
                    .foregroundStyle(TileWall.muted)
                    .padding(.horizontal, 6)
                    .padding(.vertical, 2)
                    .background(TileWall.stone.opacity(0.6), in: RoundedRectangle(cornerRadius: 5, style: .continuous))
                    .fixedSize()
                Spacer(minLength: 4)
                LocalModelStatusPill(state: entry.state, isLoaded: entry.isLoaded)
            }

            HStack(spacing: 6) {
                Text(entry.identifier)
                    .font(.caption.monospaced())
                    .foregroundStyle(TileWall.muted)
                    .lineLimit(1)
                    .truncationMode(.middle)
                    .textSelection(.enabled)
                Text("·")
                    .font(.caption)
                    .foregroundStyle(TileWall.muted.opacity(0.55))
                Text(entry.backend)
                    .font(.caption.monospaced())
                    .foregroundStyle(TileWall.muted)
                    .lineLimit(1)
                    .fixedSize(horizontal: true, vertical: false)
                Spacer(minLength: 0)
            }

            if entry.activeTask != nil || entry.detail != nil {
                HStack(alignment: .firstTextBaseline, spacing: 5) {
                    if let task = entry.activeTask {
                        Text(task)
                            .font(.caption.weight(.medium))
                            .foregroundStyle(entry.state == .running ? LocalModelState.running.pillForeground : TileWall.ink)
                    }
                    if entry.activeTask != nil && entry.detail != nil {
                        Text("·")
                            .font(.caption)
                            .foregroundStyle(TileWall.muted.opacity(0.55))
                    }
                    if let detail = entry.detail {
                        Text(detail)
                            .font(.caption.monospacedDigit())
                            .foregroundStyle(entry.state == .unavailable ? Color(red: 0.72, green: 0.14, blue: 0.14) : TileWall.muted)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
            }

            if !entry.submodels.isEmpty {
                VStack(alignment: .leading, spacing: 2) {
                    ForEach(entry.submodels, id: \.self) { sub in
                        Text("└ \(sub)")
                            .font(.caption2.monospaced())
                            .foregroundStyle(TileWall.muted.opacity(0.85))
                            .lineLimit(1)
                            .truncationMode(.middle)
                    }
                }
                .padding(.top, 1)
            }

            if rowBusyLabel != nil || entry.action != nil || entry.secondaryAction != nil {
                HStack(spacing: 8) {
                    if let busy = rowBusyLabel {
                        HStack(spacing: 5) {
                            ProgressView()
                                .controlSize(.mini)
                                .scaleEffect(0.8)
                            Text(busy)
                                .font(.caption)
                                .foregroundStyle(TileWall.muted)
                        }
                    }
                    Spacer(minLength: 0)
                    if let secondary = entry.secondaryAction {
                        Button(secondary.label) { onAction(secondary) }
                            .buttonStyle(LocalModelActionButtonStyle(prominent: false))
                            .disabled(isDisabled(secondary))
                    }
                    if let primary = entry.action, rowBusyLabel == nil {
                        Button(primary.label) { onAction(primary) }
                            .buttonStyle(LocalModelActionButtonStyle(prominent: isProminent(primary)))
                            .disabled(isDisabled(primary))
                    }
                }
                .padding(.top, 2)
            }
        }
        .padding(11)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(TileWall.ground.opacity(0.48), in: RoundedRectangle(cornerRadius: 9, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 9, style: .continuous)
                .strokeBorder(TileWall.stone.opacity(0.75), lineWidth: 0.5)
        )
    }
}

struct LocalModelsListView: View {
    let entries: [LocalModelEntry]
    let summary: LocalModelsSummary
    let actionMessage: String?
    let importingInkling: Bool
    let downloadingVoiceModels: Bool
    let locomoInstalling: Bool
    let onAction: (LocalModelAction) -> Void
    let onRefresh: () -> Void

    private var activeEntries: [LocalModelEntry] {
        entries.filter { $0.state == .running || $0.state == .starting || $0.state == .downloading || $0.isLoaded }
    }

    private var standbyEntries: [LocalModelEntry] {
        entries.filter { !($0.state == .running || $0.state == .starting || $0.state == .downloading || $0.isLoaded) }
    }

    private var hasMissingVoiceStack: Bool {
        entries.contains { $0.action == .installVoiceModels }
    }

    private var hasStartableVoiceStack: Bool {
        entries.contains { $0.action == .startVoiceModels }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                if downloadingVoiceModels || importingInkling || locomoInstalling || summary.startingCount > 0 || summary.downloadingCount > 0 {
                    ProgressView().controlSize(.mini)
                } else {
                    Circle()
                        .fill(summary.runningCount > 0 ? Color.green : (summary.loadedCount > 0 ? LocalModelState.ready.dotColor : TileWall.muted.opacity(0.5)))
                        .frame(width: 8, height: 8)
                }
                Text(summary.shortLabel)
                    .font(.callout.weight(.medium))
                    .monospacedDigit()
                Spacer()
                if hasMissingVoiceStack && !downloadingVoiceModels {
                    Button("Install Voice Stack") { onAction(.installVoiceModels) }
                        .buttonStyle(LocalModelActionButtonStyle(prominent: true))
                } else if hasStartableVoiceStack && !downloadingVoiceModels {
                    Button("Start Voice Stack") { onAction(.startVoiceModels) }
                        .buttonStyle(LocalModelActionButtonStyle(prominent: true))
                }
                Button {
                    onRefresh()
                } label: {
                    Label("Refresh", systemImage: "arrow.clockwise")
                        .labelStyle(.iconOnly)
                }
                .buttonStyle(.borderless)
                .foregroundStyle(TileWall.muted)
                .help("Refresh local model status")
            }

            if importingInkling || actionMessage != nil {
                HStack(spacing: 8) {
                    if importingInkling {
                        ProgressView().controlSize(.mini)
                    }
                    Text(actionMessage ?? "Importing Inkling model files…")
                        .font(.caption)
                        .foregroundStyle(TileWall.ink)
                        .fixedSize(horizontal: false, vertical: true)
                    Spacer(minLength: 0)
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 7)
                .background(TileWall.stone.opacity(0.45), in: RoundedRectangle(cornerRadius: 8, style: .continuous))
            }

            if entries.isEmpty {
                Text("No local models detected yet.")
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .padding(.vertical, 8)
            } else {
                ScrollView {
                    VStack(alignment: .leading, spacing: 12) {
                        if !activeEntries.isEmpty {
                            modelSection(title: "Active & Loaded", count: activeEntries.count, items: activeEntries)
                        }
                        if !standbyEntries.isEmpty {
                            modelSection(title: activeEntries.isEmpty ? "Local Models" : "Standby & Installable",
                                         count: standbyEntries.count,
                                         items: standbyEntries)
                        }
                    }
                    .padding(.trailing, 2)
                }
                .frame(maxHeight: 430)
            }
        }
    }

    private func modelSection(title: String, count: Int, items: [LocalModelEntry]) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 5) {
                Text(title)
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(TileWall.muted)
                Text("\(count)")
                    .font(.caption2.monospacedDigit())
                    .foregroundStyle(TileWall.muted.opacity(0.8))
            }
            .padding(.horizontal, 2)
            ForEach(items) { entry in
                LocalModelRowView(
                    entry: entry,
                    importingInkling: importingInkling,
                    downloadingVoiceModels: downloadingVoiceModels,
                    locomoInstalling: locomoInstalling,
                    onAction: onAction
                )
            }
        }
    }
}

struct AgentModelDetailsView: View {
    @ObservedObject var model: AgentModel

    private var hasSetupBanner: Bool {
        model.modelDownloadProgress != nil
            || model.modelSetupMessage != nil
            || model.inklingStartupError != nil
            || model.voiceStartupError != nil
            || model.voiceStarting
            || (model.voiceModelsDownloaded && (!model.speechEnabled || model.voiceCanStart))
            || (!model.voiceModelsDownloaded && !model.downloadingVoiceModels && !model.modelSetupEnabled)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            if hasSetupBanner {
                setupBanner
                    .padding(11)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(TileWall.ground.opacity(0.6), in: RoundedRectangle(cornerRadius: 9, style: .continuous))
            }

            LocalModelsListView(
                entries: model.localModels,
                summary: model.localModelsSummary,
                actionMessage: model.modelActionMessage,
                importingInkling: model.importingInkling,
                downloadingVoiceModels: model.downloadingVoiceModels,
                locomoInstalling: model.locomoInstalling,
                onAction: model.performLocalModelAction,
                onRefresh: { model.refreshLocalModels(forceProbe: true) }
            )
        }
        .onAppear { model.refreshLocalModels(forceProbe: true) }
    }

    @ViewBuilder private var setupBanner: some View {
        VStack(alignment: .leading, spacing: 7) {
            if let progress = model.modelDownloadProgress {
                Text(progress.title)
                    .font(.callout.weight(.medium))
                if let bytes = progress.bytes, let total = progress.totalBytes, total > 0 {
                    ProgressView(value: Double(min(bytes, total)), total: Double(total))
                    Text("\(ByteCountFormatter.string(fromByteCount: Int64(bytes), countStyle: .file)) of \(ByteCountFormatter.string(fromByteCount: Int64(total), countStyle: .file))")
                        .font(.caption.monospacedDigit())
                        .foregroundStyle(.secondary)
                } else {
                    ProgressView().progressViewStyle(.linear)
                }
                Text("Step \(progress.step) of \(progress.stages)")
                    .font(.caption.monospacedDigit())
                    .foregroundStyle(.secondary)
            } else if let message = model.modelSetupMessage {
                Text(message)
                    .font(.callout)
                    .foregroundStyle(.secondary)
                Button("Retry download", action: model.downloadVoiceModels)
                    .buttonStyle(LocalModelActionButtonStyle(prominent: true))
            } else if let error = model.inklingStartupError ?? model.voiceStartupError {
                Label(error, systemImage: "exclamationmark.circle.fill")
                    .font(.callout)
                    .foregroundStyle(.red)
                if model.voiceCanStart {
                    Button("Retry startup", action: model.startVoiceModels)
                        .buttonStyle(LocalModelActionButtonStyle(prominent: true))
                }
            } else if model.voiceStarting {
                ProgressView().progressViewStyle(.linear)
                Text(model.modelStartupDetail ?? "Starting models…")
                    .font(.callout)
                    .foregroundStyle(.secondary)
            } else if model.voiceModelsDownloaded {
                HStack {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Voice models downloaded")
                            .font(.callout.weight(.medium))
                        if !model.speechEnabled {
                            Text("Local inference is paused.")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                    }
                    Spacer()
                    if model.voiceCanStart {
                        Button("Start models", action: model.startVoiceModels)
                            .buttonStyle(LocalModelActionButtonStyle(prominent: true))
                    }
                }
            } else {
                Text(model.modelSetupEnabled ? "Waiting for model setup." : "Model setup is paused.")
                    .font(.callout)
                    .foregroundStyle(.secondary)
            }
        }
    }
}

struct HostLocalModelsView: View {
    @ObservedObject var host: HostModel

    private var activeDownloadProgress: AgentModel.ModelDownloadProgress? {
        host.tenants.values.compactMap(\.modelDownloadProgress).first
    }

    private var isDownloadingVoice: Bool {
        host.hostDownloadingVoiceModels || host.tenants.values.contains(where: \.downloadingVoiceModels)
    }

    private var isInstallingLocomo: Bool {
        host.hostLocomoInstalling || host.tenants.values.contains(where: \.locomoInstalling)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            if let progress = activeDownloadProgress {
                VStack(alignment: .leading, spacing: 7) {
                    Text(progress.title)
                        .font(.callout.weight(.medium))
                    if let bytes = progress.bytes, let total = progress.totalBytes, total > 0 {
                        ProgressView(value: Double(min(bytes, total)), total: Double(total))
                        Text("\(ByteCountFormatter.string(fromByteCount: Int64(bytes), countStyle: .file)) of \(ByteCountFormatter.string(fromByteCount: Int64(total), countStyle: .file))")
                            .font(.caption.monospacedDigit())
                            .foregroundStyle(.secondary)
                    } else {
                        ProgressView().progressViewStyle(.linear)
                    }
                    Text("Step \(progress.step) of \(progress.stages)")
                        .font(.caption.monospacedDigit())
                        .foregroundStyle(.secondary)
                }
                .padding(11)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(TileWall.ground.opacity(0.6), in: RoundedRectangle(cornerRadius: 9, style: .continuous))
            } else if host.hostDownloadingVoiceModels || host.hostLocomoInstalling {
                HStack(spacing: 8) {
                    ProgressView().controlSize(.mini)
                    Text(host.hostDownloadingVoiceModels ? "Downloading local voice models…" : "Installing Locomo Music…")
                        .font(.callout)
                        .foregroundStyle(.secondary)
                }
                .padding(11)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(TileWall.ground.opacity(0.6), in: RoundedRectangle(cornerRadius: 9, style: .continuous))
            }

            LocalModelsListView(
                entries: host.localModels,
                summary: host.localModelsSummary,
                actionMessage: host.modelActionMessage,
                importingInkling: host.importingInkling,
                downloadingVoiceModels: isDownloadingVoice,
                locomoInstalling: isInstallingLocomo,
                onAction: host.performLocalModelAction,
                onRefresh: host.refreshLocalModels
            )
        }
        .onAppear { host.refreshLocalModels() }
    }
}
