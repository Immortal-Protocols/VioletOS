import Foundation
import Combine

final class HostBuildServices: ObservableObject {
    @Published private(set) var templateState = "Waiting for a phone"
    let builds = HostJobQueue(limit: ProcessInfo.processInfo.physicalMemory >= 64_000_000_000
        ? min(2, Int(ProcessInfo.processInfo.environment["VIOLET_MAX_BUILDS"] ?? "1") ?? 1) : 1)
    private var warming: Task<Bool, Never>?

    /// The old build/agent-workspace may contain the original phone's private projects.
    /// Only a fresh template populated by the shipped recipe is ever cloned into new phones.
    @MainActor func warm(repo: URL, template: URL, log: URL) async -> Bool {
        if let warming { return await warming.value }
        templateState = "Preparing…"
        let python = HermeticToolchain.shared.pythonExecutable
            ?? Emulator.python(in: repo)
            ?? "/usr/bin/python3"
        let env = HermeticToolchain.shared.buildEnvironment(
            base: AgentSetupTool.withoutChariot(ProcessInfo.processInfo.environment),
            workspace: template
        )
        let task = Task {
            await AgentSetupTool.run(python, [repo.appendingPathComponent("tools/agent_build.py").path,
                "warm", template.path], log: log, environment: env)
        }
        warming = task
        let ok = await task.value
        templateState = ok ? "Ready" : "Setup failed"
        if !ok { warming = nil }
        return ok
    }
}
