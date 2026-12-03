// Account controls live in the companion. Builders only receive deployment results.
import Foundation
import SwiftUI

struct CompanionAccountResult: Decodable {
    var state: String?
    var username: String?
    var message: String?
}

@MainActor
final class CompanionAccounts: ObservableObject {
    static let shared = CompanionAccounts()
    @Published var github = CompanionAccountResult()
    private nonisolated static func githubAccount() async -> CompanionAccountResult {
        guard let script = Bundle.main.url(forResource: "publishing_account", withExtension: "py") else {
            return CompanionAccountResult(state: "error", message: "The companion account helper is missing.")
        }
        let gh = AgentSetupTool.githubCLI
        return await Task.detached(priority: .utility) {
            let process = Process()
            process.executableURL = URL(fileURLWithPath: "/usr/bin/python3")
            process.arguments = ["-E", "-s", "-B", script.path]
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
        github = await Self.githubAccount()
    }

}

struct CompanionSettingsView: View {
    @EnvironmentObject private var model: AgentModel
    @ObservedObject var accounts = CompanionAccounts.shared

    var body: some View {
        Form {
            PublisherSettings()
            Section("GitHub") {
                GitHubSetupButton()
            }
            VoiceInstructionSection()
        }
        .formStyle(.grouped)
        .frame(minWidth: 520, minHeight: 520)
        .task {
            await accounts.refreshGitHub()
        }
    }
}
