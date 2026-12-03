// Account controls live in the companion. Builders only receive deployment results.
import Foundation
import SwiftUI

struct CompanionAccountResult: Decodable {
    var state: String?
    var path: String?
    var version: String?
    var identity: String?
    var status: String?
    var target: String?
    var credits: String?
    var timestamp: TimeInterval?
    var username: String?
    var message: String?
}

@MainActor
final class CompanionAccounts: ObservableObject {
    static let shared = CompanionAccounts()
    @Published var github = CompanionAccountResult()
    @Published var chariot = CompanionAccountResult()
    @Published var busy = false
    @Published var actionMessage: String?
    private var refreshPending = false

    nonisolated static func command(_ name: String, arguments: [String] = []) async -> CompanionAccountResult {
        guard let script = Bundle.main.url(forResource: "companion_accounts", withExtension: "py") else {
            return CompanionAccountResult(state: "error", message: "The companion account helper is missing.")
        }
        let gh = AgentSetupTool.githubCLI
        return await Task.detached(priority: .utility) {
            let process = Process()
            process.executableURL = URL(fileURLWithPath: "/usr/bin/python3")
            process.arguments = ["-E", "-s", "-B", script.path, name] + arguments
            var environment = ProcessInfo.processInfo.environment
            environment["VIOLET_GH_BIN"] = gh
            process.environment = environment
            let pipe = Pipe()
            process.standardOutput = pipe
            process.standardError = FileHandle.nullDevice
            do {
                try process.run()
                let data = pipe.fileHandleForReading.readDataToEndOfFile()
                process.waitUntilExit()
                guard process.terminationStatus == 0 else { throw CocoaError(.executableRuntimeMismatch) }
                return try JSONDecoder().decode(CompanionAccountResult.self, from: data)
            } catch {
                return CompanionAccountResult(state: "error", message: "Could not run the companion account helper.")
            }
        }.value
    }

    func refreshGitHub() async {
        github = await Self.command("github")
    }

    func refresh(_ command: String = "account") async {
        guard !busy else {
            refreshPending = true
            return
        }
        busy = true
        actionMessage = nil
        if command == "login" {
            chariot = CompanionAccountResult()
            AppDelegate.shared.chariotAccountChanged(to: nil)
        }
        async let git = Self.command("github")
        var result = await Self.command(command)
        if command != "account" {
            actionMessage = result.message
            if command == "update", let version = result.version {
                actionMessage = "Chariot CLI \(version) is up to date."
            }
            if command == "update" || result.state == "error" {
                result = await Self.command("account")
            }
        }
        if result.state == "error" && result.path == nil {
            let installed = await Self.command("binary")
            result.path = installed.path
            result.version = installed.version
        }
        github = await git
        chariot = result
        if result.state == "signed-out" || result.state == "ready" {
            AppDelegate.shared.chariotAccountChanged(to: result.identity)
        }
        busy = false
        if refreshPending {
            refreshPending = false
            await refresh()
        }
    }
}

struct CompanionSettingsView: View {
    @EnvironmentObject private var model: AgentModel
    @ObservedObject var accounts = CompanionAccounts.shared

    var body: some View {
        Form {
            if model.usesChariotTrial {
                Section("Chariot") {
                    if let version = accounts.chariot.version { LabeledContent("CLI version", value: version) }
                    if let identity = accounts.chariot.identity { LabeledContent("Account", value: identity) }
                    if let target = accounts.chariot.target { LabeledContent("Shared host", value: target) }
                    if let credits = accounts.chariot.credits { LabeledContent("Credits", value: credits) }
                    if let time = accounts.chariot.timestamp {
                        LabeledContent("Last checked", value: Date(timeIntervalSince1970: time).formatted())
                    }
                    switch accounts.chariot.state {
                    case "ready": Text(accounts.chariot.status == "active" ? "Ready" : (accounts.chariot.status ?? "Signed in"))
                    case "signed-out": Text("Sign in to view your account.")
                    case "unavailable": Text("Could not refresh the Chariot account.")
                    case "error": Text(accounts.chariot.message ?? "Chariot is unavailable.")
                    default: EmptyView()
                    }
                    HStack {
                        Button("Sign In…") { Task { await accounts.refresh("login") } }
                        Button("Update CLI") { Task { await accounts.refresh("update") } }
                    }
                    .disabled(accounts.busy)
                    if let message = accounts.actionMessage { Text(message) }
                }
            }
            Section("GitHub") {
                GitHubSetupButton()
            }
            RoseInstructionSection()
        }
        .formStyle(.grouped)
        .frame(minWidth: 520, minHeight: 520)
        .task {
            if model.usesChariotTrial {
                await accounts.refresh()
            } else {
                await accounts.refreshGitHub()
            }
        }
    }
}
