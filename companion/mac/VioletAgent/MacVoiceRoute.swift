// A waiting or live Mac voice worker belongs to one provider, model and account.
// Changing any part requires a new worker before another spoken turn can start.
import Foundation

struct MacVoiceRoute: Equatable {
    enum Provider: String, CaseIterable {
        case local, codex, claude, antigravity
    }
    let provider: Provider
    let model: String?
    let effort: String?
    let accountSince: Date?

    init?(local: Bool, cloudProvider: String, model: String?, effort: String?, accountSince: Date?, accountChanged: Bool = false) {
        if local {
            provider = .local
            self.model = nil
            self.effort = nil
            self.accountSince = nil
        } else {
            guard !accountChanged, let selected = Provider(rawValue: cloudProvider), selected != .local else { return nil }
            provider = selected
            self.model = model
            self.effort = effort
            self.accountSince = accountSince
        }
    }
}
