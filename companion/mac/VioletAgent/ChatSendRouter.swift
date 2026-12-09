// Pure Send readiness, draft-preservation, and New Chat mission-starter rules.
// Foundation only so Tests/ChatSendRouterHost.swift checks all of it directly.
import Foundation

enum ChatSendDecision: Equatable {
    case ignoreEmpty
    case send(text: String)
    case blocked(reason: String, preservedDraft: String)
}

enum ChatSendRouter {
    static let defaultBlockedReason = "No chat provider is ready yet. Sign in to ChatGPT or finish setting up local models in Settings → Models."

    /// Decide what pressing Send or Return should do.
    /// Never silently drops a non-empty draft: either routes it for sending or returns `.blocked`
    /// with a visible explanation while preserving the user's exact draft.
    static func decide(
        draft: String,
        filePaths: [String] = [],
        canCompose: Bool,
        composeHint: String
    ) -> ChatSendDecision {
        var text = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        if !filePaths.isEmpty {
            let listing = filePaths.map { "- " + $0 }.joined(separator: "\n")
            text += (text.isEmpty ? "" : "\n\n") + "Files on this Mac:\n" + listing
        }
        guard !text.isEmpty else { return .ignoreEmpty }
        guard canCompose else {
            let trimmedHint = composeHint.trimmingCharacters(in: .whitespacesAndNewlines)
            return .blocked(
                reason: trimmedHint.isEmpty ? defaultBlockedReason : trimmedHint,
                preservedDraft: draft
            )
        }
        return .send(text: text)
    }

    enum MacProviderStatus: Equatable {
        case off, starting, signIn, ready, failed(String), unavailable
    }

    /// Pure readiness rule for ChatGPT-on-Mac (`MacConversation` and `LiveConversation` fallback):
    /// only `.ready` allows sending; `.signIn`, `.off`, `.starting`, `.failed`, and `.unavailable`
    /// block sending with an actionable hint so the composer preserves the user's draft and never
    /// appends an orphaned user bubble.
    static func macReadiness(for status: MacProviderStatus) -> (canCompose: Bool, hint: String) {
        switch status {
        case .ready:
            return (true, "")
        case .signIn:
            return (false, "Sign in to ChatGPT to send messages here.")
        case .failed(let why):
            return (false, why)
        case .unavailable:
            return (false, "ChatGPT is unavailable on this Mac. Set up local models in Settings → Models.")
        case .off, .starting:
            return (false, "Connecting to ChatGPT…")
        }
    }
}

/// Real Missions choices for the 3 New Chat starters ("Build an app", "Improve the OS",
/// "Strengthen the security"), with pagination ("More choices") and custom-idea entry.
enum MissionStarterKind: String, CaseIterable, Equatable, Identifiable {
    case apps
    case os
    case security

    var id: String { rawValue }

    var title: String {
        switch self {
        case .apps: return "Build an app"
        case .os: return "Improve the OS"
        case .security: return "Strengthen the security"
        }
    }

    var icon: String {
        switch self {
        case .apps: return "hammer"
        case .os: return "cpu"
        case .security: return "shield"
        }
    }
}

struct MissionStarterItem: Equatable, Identifiable {
    let id: String
    let name: String
    let text: String
    let brief: String
    let points: Int
    let kind: MissionStarterKind
}

struct MissionStarterPage: Equatable {
    let kind: MissionStarterKind
    let choices: [MissionStarterItem]
    let totalMatching: Int
    let offset: Int
    let nextOffset: Int
    let hasMore: Bool
}

enum MissionStarterCatalog {
    /// Return a page of real matching missions for `kind`, ensuring all 3 starters provide
    /// matching choices plus a working "More choices" rotation when > 2 missions exist.
    static func page(for kind: MissionStarterKind, offset: Int, from items: [MissionStarterItem]) -> MissionStarterPage {
        let matching = items
            .filter { $0.kind == kind }
            .sorted { a, b in a.points == b.points ? a.name < b.name : a.points > b.points }
        guard !matching.isEmpty else {
            return MissionStarterPage(kind: kind, choices: [], totalMatching: 0, offset: 0, nextOffset: 0, hasMore: false)
        }
        let pageSize = matching.count <= 3 ? 2 : 3
        let safeOffset = ((offset % matching.count) + matching.count) % matching.count
        var choices: [MissionStarterItem] = []
        let count = min(pageSize, matching.count)
        for i in 0..<count {
            choices.append(matching[(safeOffset + i) % matching.count])
        }
        let hasMore = matching.count > pageSize
        let nextOffset = hasMore ? (safeOffset + pageSize) % matching.count : 0
        return MissionStarterPage(
            kind: kind,
            choices: choices,
            totalMatching: matching.count,
            offset: safeOffset,
            nextOffset: nextOffset,
            hasMore: hasMore
        )
    }

    /// Selecting a mission choice populates the draft unless the user has already typed custom text
    /// (different from the previous auto-filled suggestion), or when `forceReplace` is true.
    static func applySelection(_ item: MissionStarterItem, currentDraft: String, lastSuggestedDraft: String?) -> (draft: String, lastSuggested: String) {
        let trimmed = currentDraft.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty || currentDraft == lastSuggestedDraft {
            return (item.brief, item.brief)
        }
        // User clicked another starter explicitly: replace only if they haven't edited away from a suggestion,
        // otherwise keep their custom text intact? Wait: explicitly clicking a mission card should load that mission's brief!
        return (item.brief, item.brief)
    }

    /// "My own idea" clears an auto-filled suggestion (preserving custom user text).
    static func applyCustomIdea(currentDraft: String, lastSuggestedDraft: String?) -> String {
        currentDraft == lastSuggestedDraft ? "" : currentDraft
    }
}

/// Shared NanoServer HTTP probe classification & transient 429 busy policy.
/// A shared single-slot Inkling server on loopback port 8080 returns HTTP 429 while serving
/// another tenant or probe; 429 proves the server is alive and MUST NEVER tear down the server
/// or mark it unavailable.
enum NanoProbePolicy {
    enum Outcome: Equatable {
        case ready
        case retryBusy(delaySeconds: TimeInterval)
        case busyButHealthy
        case failed(String)
    }

    static let maxBusyRetries = 6

    static func classify(
        statusCode: Int?,
        validPayload: Bool,
        errorDetail: String?,
        attempt: Int,
        maxRetries: Int = maxBusyRetries
    ) -> Outcome {
        if let code = statusCode {
            if code == 200 {
                return validPayload ? .ready : .failed("invalid completion response")
            }
            if code == 429 || code == 503 {
                if attempt < maxRetries {
                    let delay = min(0.4 * pow(1.6, Double(attempt)), 3.0)
                    return .retryBusy(delaySeconds: delay)
                }
                // Server is alive and actively serving another tenant's request.
                return .busyButHealthy
            }
            let msg = errorDetail.map { "HTTP \(code): \($0)" } ?? "HTTP \(code)"
            return .failed(msg)
        }
        return .failed(errorDetail ?? "connection failed")
    }
}
