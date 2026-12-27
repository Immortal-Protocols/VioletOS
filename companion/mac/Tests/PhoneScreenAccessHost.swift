import Foundation

@main enum PhoneScreenAccessHost {
    struct Failed: Error { let message: String }

    static func check(_ ok: @autoclosure () -> Bool, _ why: String) throws {
        if !ok() { throw Failed(message: why) }
    }

    @MainActor static func main() throws {
        // A display reply arriving after 1.2 seconds must not inherit the
        // lightweight foreground query's deadline.
        try check(PhoneScreenAccess.voiceObservationTimeout(action: "screenshot_display") >= 10 &&
            PhoneScreenAccess.voiceObservationTimeout(action: "front") < 1.2,
            "display transfer has its normal observation budget; metadata remains short")
        let delayed = PhoneScreenAccess.VoiceObservation()
        try check(delayed.context == ["access": "pending"], "metadata reads do not wait for delayed pixels")
        delayed.finish(["access": "granted", "visible_text": "Count 3"])
        try check(delayed.context?["access"] == "granted", "a later display result remains available")
        let rejected = PhoneScreenAccess.VoiceObservation()
        rejected.finish(["access": "denied"])
        try check(rejected.context == ["access": "denied"], "permission rejection stays a rejection")
        let changed = PhoneScreenAccess.VoiceObservation()
        changed.finish(nil)
        try check(changed.context == nil, "changed foreground remains invalid")
        // 1. Opening Kiwi Tap uses lightweight "open", never legacy phone action "open_app".
        let openPkt = PhoneScreenAccess.openPacket(app: "kiwi-tap")
        try check(openPkt["t"] as? String == "open", "app open must use lightweight 'open' packet")
        try check(openPkt["name"] as? String == "kiwi-tap", "app open must preserve app name")
        try check(openPkt["explicit"] as? Bool == true, "user reopen must bypass refresh suppression")
        let automatic = PhoneScreenAccess.openPacket(app: "kiwi-tap", afterInstall: true)
        try check(automatic["explicit"] == nil && automatic["t"] as? String == "open" && automatic["name"] as? String == "kiwi-tap", "automatic open keeps legacy format")
        try check(openPkt["action"] == nil, "app open must not send legacy phone action")

        // Display names from the conversation must resolve to the same package
        // used by the phone task. Forwarding "Kiwi Tap" itself is silently ignored.
        let inventory = [(name: "kiwitap", title: "Kiwi Tap"), (name: "settings", title: "Settings")]
        let kiwi = PhoneScreenAccess.openPackage("Kiwi Tap", apps: inventory)
        try check(kiwi == "kiwitap", "conversation display title resolves to the phone-task package")
        try check(PhoneScreenAccess.openPacket(app: kiwi!)["name"] as? String == "kiwitap", "wire packet never contains the display title")
        try check(PhoneScreenAccess.openPackage("  KIWI TAP ", apps: inventory) == "kiwitap", "trim/case-normalize exact display title")
        try check(PhoneScreenAccess.openPackage("Settings", apps: inventory) == "settings", "system app title resolves")
        try check(PhoneScreenAccess.openPackage("kiwitap", apps: []) == "kiwitap", "known package survives a stale inventory")
        try check(PhoneScreenAccess.openPackage("Not An App", apps: inventory) == nil, "unknown display title fails immediately, without a timeout")
        try check(PhoneScreenAccess.openPackage("Kiwi", apps: inventory) == nil, "do not guess from a partial title")
        try check(PhoneScreenAccess.openPackage("Kiwi Tap", apps: inventory + [(name: "other", title: "Kiwi Tap")]) == nil, "duplicate titles require a package ID")
        try check(PhoneScreenAccess.openPackage("kiwitap", apps: inventory + [(name: "other", title: "kiwitap")]) == "kiwitap", "explicit package takes precedence over another app title")
        for invalid in ["", "../kiwitap", "/apps/kiwitap", "kiwi tap!", "agent", String(repeating: "a", count: 24)] {
            try check(PhoneScreenAccess.openPackage(invalid, apps: []) == nil, "invalid wire name is rejected locally")
        }

        // 2. Display observation packet always uses screenshot_display with empty args.
        let shotPkt = PhoneScreenAccess.displayScreenshotPacket(id: 42)
        try check(shotPkt["t"] as? String == "phone", "display shot uses phone envelope")
        try check(shotPkt["id"] as? Int == 42, "display shot preserves call id")
        try check(shotPkt["action"] as? String == "screenshot_display", "must use screenshot_display")
        let shotArgs = shotPkt["args"] as? [String: Any]
        try check(shotArgs?.isEmpty == true, "display shot sends empty args")

        // 3. Any legacy screenshot action is normalized to screenshot_display; non-screenshot actions are untouched.
        for legacyArgs: [String: Any] in [[:], ["mode": "app"], ["mode": "once"], ["mode": "display"]] {
            let norm = PhoneScreenAccess.normalizePhoneAction("screenshot", args: legacyArgs)
            try check(norm.action == "screenshot_display", "legacy screenshot must normalize to screenshot_display")
            try check(norm.args.isEmpty, "normalized screenshot_display drops legacy mode args")
        }
        let gesture = PhoneScreenAccess.normalizePhoneAction("gesture", args: ["points": [100, 200]])
        try check(gesture.action == "gesture", "gesture action must pass through unchanged")
        try check((gesture.args["points"] as? [Int]) == [100, 200], "gesture points must pass through unchanged")

        // 4. Whole-display frames across surfaces classify as .image without per-app restriction.
        for surface in ["home", "settings", "kiwi-tap", "notifications", "display"] {
            let outcome = PhoneScreenAccess.classifyObservation([
                "status": "ok",
                "imageBase64": "iVBORw0KGgo=",
                "displayWidth": 720,
                "displayHeight": 1600,
                "packageName": surface,
                "scope": "phone_display",
            ])
            guard case .image(let b64, let pkg, let dw, let dh, let scope) = outcome else {
                throw Failed(message: "expected image for surface \(surface)")
            }
            try check(b64 == "iVBORw0KGgo=", "preserve base64")
            try check(pkg == surface, "preserve surface packageName")
            try check(dw == 720 && dh == 1600, "preserve display dimensions")
            try check(scope == "phone_display", "preserve phone_display scope")
        }

        // 5. Switch OFF / denied / revoked / legacy consent_required stop auto-refresh and never prompt.
        for payload: [String: Any] in [
            ["status": "denied", "errorCode": "screen_access_off", "reason": "Screen access is off on the phone."],
            ["status": "revoked", "errorCode": "revoked", "reason": "Screen access was revoked."],
            ["status": "consent_required", "errorCode": "consent_timeout", "reason": "Approve the screen-sharing prompt on your phone and try again."],
        ] {
            let outcome = PhoneScreenAccess.classifyObservation(payload)
            guard case .failure(let err) = outcome else {
                throw Failed(message: "expected failure for \(payload)")
            }
            try check(err.title == "Screen Access Off", "expected Screen Access Off title, got \(err.title)")
            try check(err.shouldStopAutoRefresh, "denial/revocation must stop auto-refresh (no retry loop)")
            try check(!err.message.lowercased().contains("approve"), "must not tell user to approve a prompt: \(err.message)")
        }

        // 6. Locked, restricted (credential_active / sensitive_ui), unsupported, and offline protections are preserved.
        if case .failure(let locked) = PhoneScreenAccess.classifyObservation(["status": "locked", "errorCode": "locked", "reason": "Unlock the phone first."]) {
            try check(locked.title == "Phone Locked" && !locked.shouldStopAutoRefresh, "locked classification")
        } else {
            throw Failed(message: "expected locked failure")
        }

        if case .failure(let cred) = PhoneScreenAccess.classifyObservation(["status": "restricted", "errorCode": "credential_active", "reason": "Finish credential entry."]) {
            try check(cred.title == "Protected Screen" && cred.shouldStopAutoRefresh, "credential_active classification")
        } else {
            throw Failed(message: "expected restricted failure")
        }

        if case .failure(let unsup) = PhoneScreenAccess.classifyObservation(["status": "unsupported", "reason": "screenshot_display is not available on VioletOS"]) {
            try check(unsup.title == "Screen Access Unsupported" && unsup.shouldStopAutoRefresh, "unsupported classification")
        } else {
            throw Failed(message: "expected unsupported failure")
        }

        if case .failure(let offline) = PhoneScreenAccess.classifyObservation(["status": "offline", "reason": "The phone is not connected."]) {
            try check(offline.title == "Phone Offline" && offline.shouldStopAutoRefresh, "offline classification")
        } else {
            throw Failed(message: "expected offline failure")
        }

        print("PhoneScreenAccessHost: all tests passed")
    }
}
