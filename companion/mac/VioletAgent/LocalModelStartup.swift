import Foundation

/// A local conversation needs both its speech environment and Inkling before it can start.
enum LocalModelStartup {
    static func hasPendingInstall(_ snapshot: ModelInstallSnapshot) -> Bool {
        snapshot.activeUnit != nil || !snapshot.queuedUnits.isEmpty
    }

    static func canStart(snapshot: ModelInstallSnapshot, speechInstalled: Bool, inklingInstalled: Bool) -> Bool {
        speechInstalled && inklingInstalled && !hasPendingInstall(snapshot)
    }

    static func waitHint(_ snapshot: ModelInstallSnapshot) -> String? {
        guard hasPendingInstall(snapshot) else { return nil }
        switch snapshot.activeUnit {
        case .speechStack:
            return snapshot.localVoiceGroup.detail ?? "Downloading speech models…"
        case .inkling:
            return snapshot.state(for: "inkling-llm")?.detail ?? "Downloading Inkling 2 Mini…"
        case nil:
            return "Waiting for local model downloads…"
        }
    }

    static func speechDependencyWait(_ snapshot: ModelInstallSnapshot) -> String? {
        guard snapshot.activeUnit == .inkling || snapshot.queuedUnits.contains(.inkling),
              snapshot.state(for: "voice-vad")?.phase.isTerminalReady == true else { return nil }
        return "Waiting for Inkling 2 Mini to finish installing."
    }
}
