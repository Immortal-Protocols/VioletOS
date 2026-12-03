import SwiftUI

enum AgentSetupTool {
    private static let paths = ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"]

    private static var environment: [String: String] {
        var env = ProcessInfo.processInfo.environment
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
        .foregroundStyle(AgentGraphite.ink)
        .tint(AgentGraphite.accent)
        .environment(\.colorScheme, .dark)
        .presentationBackground(AgentGraphite.background)
    }
}

struct AdvancedAgentOptions: View {
    @EnvironmentObject private var model: AgentModel
    @State private var installing = false
    @State private var installError: String?

    private var signedIn: Bool { model.codexSignIn == .signedIn }

    var body: some View {
        Form {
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

            Divider()

            Section("Codex") {
                Toggle("Use the Codex setup on next launch", isOn: $model.useCodexNextLaunch)
                if model.localInkling {
                    Text(model.codexState).font(.callout).foregroundStyle(.secondary)
                    if let warning = model.inklingWarning {
                        Label(warning, systemImage: "exclamationmark.triangle").font(.callout).foregroundStyle(.orange)
                    }
                } else {
                    Text(signedIn ? model.codexState : "Rose uses the local model by default. Sign in to use a ChatGPT model.")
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
                }
            }
            Section("Connection diagnostics") {
                LabeledContent("Phone", value: model.phone?.name ?? "Unpaired")
                LabeledContent("Active route", value: connectionRoute)
                LabeledContent("Relay", value: model.relayUp ? "Connected" : "Disconnected")
                if model.online, let address = model.directPath {
                    LabeledContent("Direct endpoint") { Text(address).textSelection(.enabled) }
                }
            }
            RoseInstructionSection()
        }
        .formStyle(.grouped)
        .frame(height: 420)
        .onAppear { model.recheckCodexInstallation() }
    }

    private var connectionRoute: String {
        guard model.phone != nil else { return "No paired phone" }
        guard model.online else { return "Phone offline" }
        if model.phone?.relay == LocalCompanion.relay { return "Local emulator" }
        return model.directPath == nil ? "Through the relay" : "Direct to phone"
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

enum AgentGraphite {
    static let background = Color(red: 0.096, green: 0.10, blue: 0.112)
    static let panel = Color(red: 0.14, green: 0.145, blue: 0.161)
    static let rule = Color.white.opacity(0.13)
    static let gold = Color(red: 0.83, green: 0.67, blue: 0.34)
    static let accent = Color(red: 0.58, green: 0.76, blue: 0.99)
    static let flower = Color(red: 0.67, green: 0.55, blue: 0.96)
    static let ink = Color(red: 0.92, green: 0.89, blue: 0.86)
}

struct VioletTitleMark: View {
    var body: some View {
        ZStack {
            ForEach(0..<5) { index in
                Ellipse().fill(AgentGraphite.flower)
                    .frame(width: 6.5, height: 8)
                    .offset(y: -5)
                    .rotationEffect(.degrees(Double(index) * 72))
            }
            Circle()
                .fill(AgentGraphite.background)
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
        VStack(spacing: 12) {
            HStack(spacing: 18) {
                VStack(alignment: .leading, spacing: 15) {
                    Text("Make your first phone app")
                        .font(.system(size: 33, weight: .bold))
                        .tracking(-0.8)
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityAddTraits(.isHeader)
                    if let phone = model.phone {
                        Label(model.online ? "\(phone.name) connected" : "Paired with \(phone.name)",
                              systemImage: model.online ? "checkmark.circle.fill" : "iphone")
                            .font(.callout)
                            .foregroundStyle(.secondary)
                    } else {
                        Button("Pair my phone", action: model.beginPhonePairing)
                            .buttonStyle(.borderedProminent)
                            .controlSize(.large)
                            .tint(AgentGraphite.accent)
                        if !model.pairingKeysAvailable {
                            Text("Violet couldn’t access its pairing keys.")
                                .font(.caption).foregroundStyle(.secondary)
                        }
                    }
                    VStack(alignment: .leading, spacing: 7) {
                        Text("Try saying").font(.caption.weight(.semibold)).foregroundStyle(.secondary)
                        Text("“\(sample.prompt)”")
                            .font(.title3)
                            .fixedSize(horizontal: false, vertical: true)
                            .accessibilityLabel("Example prompt: \(sample.prompt)")
                        if model.phone != nil && model.canCompose {
                            Button("Use this idea") { useIdea(sample.prompt) }.buttonStyle(.borderless)
                        }
                    }
                    .padding(.top, 8)
                }
                .frame(maxWidth: 445, alignment: .leading)

                Image(systemName: "arrow.right")
                    .font(.title3)
                    .foregroundStyle(.secondary)
                    .accessibilityHidden(true)
                Spacer(minLength: 0)
                examplePhone
            }
            .padding(.horizontal, 12)

            HStack(spacing: 13) {
                Button("Previous example", systemImage: "chevron.left") { move(-1) }
                    .labelStyle(.iconOnly)
                ForEach(FirstAppExample.allCases, id: \.self) { item in
                    Button {
                        sample = item
                    } label: {
                        Circle()
                            .fill(sample == item ? AgentGraphite.accent : AgentGraphite.rule)
                            .frame(width: 6, height: 6)
                            .frame(width: 15, height: 22)
                            .contentShape(Rectangle())
                    }
                    .accessibilityLabel(item.title)
                    .accessibilityAddTraits(sample == item ? .isSelected : [])
                }
                Button("Next example", systemImage: "chevron.right") { move(1) }
                    .labelStyle(.iconOnly)
            }
            .buttonStyle(.borderless)
            .foregroundStyle(AgentGraphite.ink)
        }
        .padding(.vertical, 10)
        .frame(maxWidth: 750)
        .frame(maxWidth: .infinity)
    }

    private var examplePhone: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("VioletOS").font(.system(size: 8, weight: .medium))
                Spacer()
                Image(systemName: "battery.100percent").font(.system(size: 8))
            }
            .foregroundStyle(.secondary)

            Text(sample.title)
                .font(.system(size: 16, weight: .bold))
                .foregroundStyle(AgentGraphite.ink)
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
            Capsule().fill(AgentGraphite.ink.opacity(0.6))
                .frame(width: 40, height: 3)
                .frame(maxWidth: .infinity)
        }
        .padding(11)
        .frame(width: 152, height: 251)
        .background(Color(red: 0.083, green: 0.091, blue: 0.11), in: RoundedRectangle(cornerRadius: 20))
        .overlay(RoundedRectangle(cornerRadius: 20).strokeBorder(.black, lineWidth: 3))
        .padding(3)
        .overlay(RoundedRectangle(cornerRadius: 23).strokeBorder(Color.white.opacity(0.4), lineWidth: 1))
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Example on a VioletOS phone: \(sample.title)")
    }

    private func phoneRow(_ title: String, icon: String) -> some View {
        HStack(spacing: 6) {
            Image(systemName: icon).foregroundStyle(AgentGraphite.accent)
            Text(title)
            Spacer(minLength: 0)
        }
        .font(.system(size: 10, weight: .medium))
        .padding(7)
        .background(AgentGraphite.panel, in: RoundedRectangle(cornerRadius: 6))
    }

    private func scoreTile(_ title: String, score: Int) -> some View {
        VStack(spacing: 5) {
            Text(title).font(.system(size: 8))
            Text(score.formatted()).font(.title3.bold()).monospacedDigit()
            Image(systemName: "plus").font(.system(size: 8))
        }
        .foregroundStyle(AgentGraphite.ink)
        .padding(5)
        .frame(maxWidth: .infinity)
        .background(AgentGraphite.accent.opacity(0.16), in: RoundedRectangle(cornerRadius: 6))
    }

    private func move(_ offset: Int) {
        let examples = FirstAppExample.allCases
        guard let index = examples.firstIndex(of: sample) else { return }
        sample = examples[(index + offset + examples.count) % examples.count]
    }
}

private enum FirstAppExample: CaseIterable {
    case plants, score, packing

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
    var pinned = false

    var body: some View {
        HStack(spacing: 12) {
            VStack(alignment: .leading, spacing: 3) {
                Text("Share your app").font(.callout.weight(.semibold))
                Text("Publish your app’s code so others can find it and build on it.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            Spacer(minLength: 8)
            GitHubSetupButton()
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 9)
        .background(AgentGraphite.panel, in: RoundedRectangle(cornerRadius: 11))
        .overlay {
            RoundedRectangle(cornerRadius: 11)
                .strokeBorder(pinned ? AgentGraphite.gold : AgentGraphite.rule, lineWidth: pinned ? 1.5 : 1)
                .allowsHitTesting(false)
        }
    }
}

struct GitHubSetupButton: View {
    @ObservedObject private var accounts = CompanionAccounts.shared
    @State private var showingSetup = false
    @State private var signInMessage: String?

    var body: some View {
        Button {
            showingSetup = true
        } label: {
            if accounts.github.username != nil {
                Label("GitHub connected", systemImage: "checkmark.circle")
            } else {
                Text("Set up GitHub")
            }
        }
        .buttonStyle(.bordered)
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

    var body: some View {
        HStack(spacing: 8) {
            if model.downloadingVoiceModels || model.voiceStarting {
                ProgressView().controlSize(.mini)
            }
            Text(status)
            if model.backendKind == .rose || !model.roseReady {
                Button("Details") { details.toggle() }
                    .buttonStyle(.borderless)
                    .foregroundStyle(AgentGraphite.accent)
                    .sheet(isPresented: $details) {
                        AgentModalPanel(title: "Local models") {
                            AgentModelDetailsView(model: model)
                        }
                    }
            }
        }
        .font(.caption)
        .foregroundStyle(.secondary)
    }

    private var status: String {
        if model.roseReady {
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

private struct AgentModelDetailsView: View {
    @ObservedObject var model: AgentModel

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if let warning = model.inklingWarning {
                Label(warning, systemImage: "exclamationmark.triangle").foregroundStyle(.orange)
            }
            if let progress = model.modelDownloadProgress {
                Text(progress.title)
                if let bytes = progress.bytes, let total = progress.totalBytes, total > 0 {
                    ProgressView(value: Double(min(bytes, total)), total: Double(total))
                    Text("\(ByteCountFormatter.string(fromByteCount: Int64(bytes), countStyle: .file)) of \(ByteCountFormatter.string(fromByteCount: Int64(total), countStyle: .file))")
                        .font(.caption.monospacedDigit())
                        .foregroundStyle(.secondary)
                } else {
                    ProgressView().progressViewStyle(.linear)
                }
                Text("Step \(progress.step) of \(progress.stages)").font(.caption).foregroundStyle(.secondary)
            } else if let message = model.modelSetupMessage {
                Text(message).foregroundStyle(.secondary)
                Button("Retry download", action: model.downloadVoiceModels)
            } else if let error = model.voiceStartupError {
                Text(error).foregroundStyle(.secondary)
                if model.voiceCanStart { Button("Retry startup", action: model.startVoiceModels) }
            } else if model.voiceStarting {
                ProgressView().progressViewStyle(.linear)
                Text(model.modelStartupDetail ?? "Starting models…").foregroundStyle(.secondary)
            } else if model.voiceModelsDownloaded {
                Text("Models downloaded")
                ProgressView(value: 1.0)
                    .accessibilityLabel("Download complete")
                if !model.speechEnabled {
                    Text("Local inference is paused.").foregroundStyle(.secondary)
                } else if model.voiceCanStart {
                    Button("Start models", action: model.startVoiceModels)
                }
            } else {
                Text(model.modelSetupEnabled ? "Waiting for model setup." : "Model setup is paused.")
                    .foregroundStyle(.secondary)
            }
        }
    }
}
