import Foundation

/// Display-grant-aware screen observation protocol and error classification for VioletOS phones.
///
/// VioletOS uses a single paired Agent screen access switch (Settings → Agent) for whole-display
/// observation. The Mac never requests legacy per-app `"screenshot"` consent, never falls back to
/// app-level permission, and never auto-retries after denial or revocation.
enum PhoneScreenAccess {
    static let displayScreenshotAction = "screenshot_display"

    /// Display PNG generation/transfer has the same budget as normal observation;
    /// small foreground metadata queries remain short.
    static func voiceObservationTimeout(action: String) -> TimeInterval {
        action == displayScreenshotAction ? 10 : 0.65
    }

    /// Read only on the host main actor. Metadata callers can inspect progress
    /// immediately instead of waiting for pixels during an unrelated question.
    @MainActor final class VoiceObservation {
        private var finished = false
        private var value: [String: String]?
        var context: [String: String]? { finished ? value : ["access": "pending"] }
        func finish(_ value: [String: String]?) { self.value = value; finished = true }
    }

    struct ObservationError: Equatable {
        let status: String
        let errorCode: String
        let title: String
        let message: String
        let shouldStopAutoRefresh: Bool
    }

    enum ObservationOutcome: Equatable {
        case image(base64: String, packageName: String?, displayWidth: Int, displayHeight: Int, scope: String?)
        case failure(ObservationError)
    }

    /// Conversation tools may supply a display title while the phone's open
    /// packet accepts only its package ID. Resolve exact inventory matches and
    /// refuse ambiguous/invalid titles before the phone can silently discard them.
    static func openPackage(_ requested: String, apps: [(name: String, title: String)]) -> String? {
        let wanted = requested.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !wanted.isEmpty else { return nil }
        func valid(_ name: String) -> Bool {
            (1...23).contains(name.utf8.count) && name != "agent"
                && name.utf8.allSatisfy { (97...122).contains($0) || (48...57).contains($0) || $0 == 95 || $0 == 45 }
        }
        let packages = Set(apps.filter { $0.name.caseInsensitiveCompare(wanted) == .orderedSame }.map(\.name))
        if packages.count == 1, let package = packages.first { return valid(package) ? package : nil }
        let titles = Set(apps.filter { $0.title.caseInsensitiveCompare(wanted) == .orderedSame }.map(\.name))
        if !titles.isEmpty {
            guard titles.count == 1, let package = titles.first, valid(package) else { return nil }
            return package
        }
        // A caller already holding a valid package ID may have a newer app
        // than the cached inventory. The phone can explicitly accept/refuse it.
        return valid(wanted) ? wanted : nil
    }

    /// Lightweight app launch packet (`"t": "open"`), which never triggers legacy app-screenshot consent.
    static func openPacket(app: String, afterInstall: Bool = false) -> [String: Any] {
        // Leave automatic launches in the legacy format so the phone can suppress a delayed duplicate.
        var packet: [String: Any] = ["t": "open", "name": app]
        if !afterInstall { packet["explicit"] = true }
        return packet
    }

    /// Whole-display, grant-aware observation request.
    static func displayScreenshotPacket(id: Int) -> [String: Any] {
        ["t": "phone", "id": id, "action": displayScreenshotAction, "args": [String: Any]()]
    }

    /// Rewrites any legacy `"screenshot"` phone action to `"screenshot_display"` with empty args.
    /// Non-screenshot actions (such as `"gesture"`, `"home"`, `"list_apps"`) pass through unchanged.
    static func normalizePhoneAction(_ action: String, args: [String: Any]) -> (action: String, args: [String: Any]) {
        if action == "screenshot" || action == displayScreenshotAction {
            return (displayScreenshotAction, [:])
        }
        return (action, args)
    }

    static func classifyObservation(_ obs: [String: Any]) -> ObservationOutcome {
        let status = (obs["status"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        if status == "ok",
           let b64 = obs["imageBase64"] as? String,
           !b64.isEmpty {
            let pkg = obs["packageName"] as? String
            let dw = obs["displayWidth"] as? Int ?? 720
            let dh = obs["displayHeight"] as? Int ?? 1600
            let scope = obs["scope"] as? String
            return .image(base64: b64, packageName: pkg, displayWidth: dw, displayHeight: dh, scope: scope)
        }

        let effectiveStatus = status.isEmpty ? "unavailable" : status
        let errorCode = (obs["errorCode"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        let rawReason = (obs["reason"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        let lowerReason = rawReason.lowercased()
        let misleadingPrompt = lowerReason.contains("approve") || lowerReason.contains("prompt") || lowerReason.contains("authorized app")

        if effectiveStatus == "locked" || errorCode == "locked" {
            return .failure(ObservationError(
                status: "locked",
                errorCode: errorCode.isEmpty ? "locked" : errorCode,
                title: "Phone Locked",
                message: rawReason.isEmpty ? "Unlock your Violet phone to view the screen." : rawReason,
                shouldStopAutoRefresh: false
            ))
        }

        if effectiveStatus == "denied"
            || effectiveStatus == "revoked"
            || effectiveStatus == "consent_required"
            || errorCode == "screen_access_off"
            || errorCode == "consent_denied"
            || errorCode == "consent_timeout"
            || errorCode == "revoked" {
            let message = (rawReason.isEmpty || misleadingPrompt)
                ? "Screen access is off on your phone. Turn it on in Settings → Agent."
                : rawReason
            return .failure(ObservationError(
                status: effectiveStatus,
                errorCode: errorCode.isEmpty ? effectiveStatus : errorCode,
                title: "Screen Access Off",
                message: message,
                shouldStopAutoRefresh: true
            ))
        }

        if effectiveStatus == "restricted"
            || errorCode == "credential_active"
            || errorCode == "sensitive_ui"
            || errorCode == "wrong_app" {
            let message: String
            if errorCode == "wrong_app" || misleadingPrompt {
                message = "Screen access is controlled in Settings → Agent on your phone."
            } else {
                message = rawReason.isEmpty ? "This protected screen cannot be observed." : rawReason
            }
            return .failure(ObservationError(
                status: "restricted",
                errorCode: errorCode.isEmpty ? "restricted" : errorCode,
                title: "Protected Screen",
                message: message,
                shouldStopAutoRefresh: true
            ))
        }

        if effectiveStatus == "unsupported" || errorCode == "display_capture_unavailable" {
            return .failure(ObservationError(
                status: effectiveStatus,
                errorCode: errorCode.isEmpty ? "unsupported" : errorCode,
                title: "Screen Access Unsupported",
                message: rawReason.isEmpty ? "Full-display screen observation is not available on this phone." : rawReason,
                shouldStopAutoRefresh: true
            ))
        }

        if effectiveStatus == "offline" {
            return .failure(ObservationError(
                status: "offline",
                errorCode: errorCode.isEmpty ? "offline" : errorCode,
                title: "Phone Offline",
                message: rawReason.isEmpty ? "The phone is not connected." : rawReason,
                shouldStopAutoRefresh: true
            ))
        }

        let asleep = lowerReason.contains("not on screen") || errorCode == "app_not_visible"
        return .failure(ObservationError(
            status: effectiveStatus,
            errorCode: errorCode.isEmpty ? effectiveStatus : errorCode,
            title: asleep ? "Phone Screen Asleep or Locked" : "Screen Unavailable",
            message: rawReason.isEmpty ? (errorCode.isEmpty ? "Screen unavailable." : errorCode) : rawReason,
            shouldStopAutoRefresh: false
        ))
    }
}
