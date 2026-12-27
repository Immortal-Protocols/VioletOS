import Foundation

@main enum MacVoiceRouteHost {
    static func check(_ ok: Bool, _ message: String) {
        guard ok else { fputs("FAIL: \(message)\n", stderr); exit(1) }
    }
    static func main() {
        let account = Date(timeIntervalSince1970: 100)
        func route(_ provider: String, model: String = "chosen-model", effort: String? = "high", since: Date? = account) -> MacVoiceRoute? {
            MacVoiceRoute(local: false, cloudProvider: provider, model: model, effort: effort, accountSince: since)
        }
        for provider in ["codex", "claude", "antigravity"] {
            let first = route(provider)!
            check(MacVoiceRoute(local: false, cloudProvider: provider, model: "chosen-model", effort: "high",
                                accountSince: account, accountChanged: true) == nil,
                  "an account boundary requiring a new chat cannot start a voice worker")
            check(first.provider.rawValue == provider, "the selected provider starts its own voice worker")
            check(first.model == "chosen-model" && first.effort == "high", "the voice route keeps the selected model and effort")
            check(first == route(provider), "an unchanged warm worker can be reused")
            check(first != route(provider, model: "another-model"), "a model switch cannot reuse the old worker")
            check(first != route(provider, effort: "low"), "an effort switch cannot reuse the old worker")
            check(first != route(provider, since: account.addingTimeInterval(1)), "an account switch cannot reuse the old worker")
            for other in ["codex", "claude", "antigravity"] where other != provider {
                check(first != route(other), "switching cloud providers requires a new voice worker even for matching model names")
            }
            let local = MacVoiceRoute(local: true, cloudProvider: provider, model: "ignored", effort: "high", accountSince: account)!
            check(local.provider == .local && local.model == nil && local.effort == nil && local.accountSince == nil,
                  "a local chat stays local regardless of connected cloud accounts")
            check(first != local, "moving between cloud and Inkling replaces the worker")
        }
        check(route("unknown") == nil, "unsupported providers cannot silently become ChatGPT")
        check(route("local") == nil, "a cloud route cannot silently become local")
        let a = MacVoiceRoute(local: true, cloudProvider: "claude", model: "ignored", effort: "low", accountSince: account)
        let b = MacVoiceRoute(local: true, cloudProvider: "antigravity", model: "also-ignored", effort: "high", accountSince: nil)
        check(a == b, "changes to unused cloud selections preserve a local worker")
        print("MacVoiceRouteHost: all 36 route and worker reuse checks passed")
    }
}
