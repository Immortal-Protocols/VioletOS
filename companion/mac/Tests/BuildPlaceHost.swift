// Where a finished build goes (VioletAgent/BuildPlace.swift): the four rules, and the one sentence each card shows.
// Pure Foundation, no app, no phone. Run by `make test-unit`.
import Foundation
import CryptoKit

var failures = 0
func check(_ ok: @autoclosure () -> Bool, _ what: String, line: Int = #line) {
    if !ok() { failures += 1; print("FAIL (line \(line)): \(what)") }
}

@main
enum BuildPlaceHost {
    typealias F = BuildPlace.Facts
    typealias P = BuildPlace.Places

    static func main() {
        rules()
        proposalBinding()
        proposalDestination()
        pairedSettingsAndManualSend()
        unconfirmedInstallReconciliation()
        permissionOnlyConfirmation()
        words()
        previewBuildReceipts()
        approvalIsNotInstalled()
        if failures > 0 { print("\(failures) failed"); exit(1) }
        print("BuildPlaceHost: ok")
    }

    static func previewBuildReceipts() {
        typealias C = PreviewBuildConfirmation
        let request = "Build a new small game called Kiwi Tap in VioletOS Preview only. No physical phone deployment."
        check(BroBuildReceipt(installed: false, cancelled: false, app: nil, previewApp: "Kiwi Tap").text == "Installed Kiwi Tap in Preview.", "Bro also reports actual Preview destination")
        check(BroBuildReceipt(installed: false, cancelled: true, app: nil, previewApp: "Kiwi Tap").text.contains("stopped"), "Bro cancellation is preserved")
        check(BroBuildReceipt(installed: true, cancelled: false, app: "Kiwi Tap", previewApp: "Kiwi Tap").text == "Installed Kiwi Tap on your phone.", "Bro phone receipt remains a phone receipt")
        let args: [String: Any] = ["name": "kiwitap", "title": "Kiwi Tap"]
        func payload(_ json: String, success: Bool = true) -> [String: Any] {
            ["success": success, "contentItems": [["type": "inputText", "text": json]]]
        }
        let result = payload("{\"ok\":true,\"name\":\"kiwitap\",\"method\":\"vbdl1\",\"launched\":true}")
        let receipt = C.receipt(tool: "emulator_apps_install", arguments: args, result: result)
        check(receipt?.text == "Installed Kiwi Tap in Preview.", "real Preview install has explicit destination")
        check(C.confirmed(receipt, request: request, turnOK: true, phoneInstall: nil, cancelled: false) == receipt,
              "the observed Preview-only phone build completes from its installer receipt")
        for tool in ["emulator_apps_build", "emulator_apps_launch", "emulator_screenshot", "install_app"] {
            check(C.receipt(tool: tool, arguments: args, result: result) == nil, "only the Preview installer confirms installation: " + tool)
        }
        for bad in [payload("{\"ok\":false,\"name\":\"kiwitap\"}"), payload("{\"ok\":true,\"name\":\"other\"}"), payload("Installed Kiwi Tap in Preview."), payload("{\"ok\":true,\"name\":\"kiwitap\"}", success: false)] {
            check(C.receipt(tool: "emulator_apps_install", arguments: args, result: bad) == nil, "failed, wrong-app and prose replies do not confirm an install")
        }
        check(C.confirmed(nil, request: request, turnOK: true, phoneInstall: nil, cancelled: false) == nil, "builder prose alone cannot succeed")
        check(C.confirmed(receipt, request: request, turnOK: false, phoneInstall: nil, cancelled: false) == nil, "failed builder turn stays failed")
        check(C.confirmed(receipt, request: request, turnOK: true, phoneInstall: nil, cancelled: true) == nil, "cancelled build stays cancelled")
        check(C.confirmed(receipt, request: request, turnOK: true, phoneInstall: nil, cancelled: false, phoneInstallAttempted: true) == nil,
              "pending phone install cannot be declared done from a Preview receipt")
        for phoneReceipt in [true, false] {
            check(C.confirmed(receipt, request: request, turnOK: true, phoneInstall: phoneReceipt, cancelled: false) == nil,
                  "phone install outcome takes precedence over Preview")
        }
        for ordinary in ["Build Kiwi Tap.", "Build and install Kiwi Tap on my phone.", "Preview only, then install on the phone.", "Do not build in Preview only.", "Not only in Preview."] {
            check(C.confirmed(receipt, request: ordinary, turnOK: true, phoneInstall: nil, cancelled: false) == nil, "physical or ambiguous request needs phone confirmation: " + ordinary)
        }
    }

    static func approvalIsNotInstalled() {
        // The live Kiwi Tap callback succeeded after sending an Install card.
        // Neither its spoken result nor its kept chat card may claim an install.
        let pending = BuildPlace.builderInstallState(ok: true, approvalCardSent: true)
        check(pending == .sent && pending != .installed, "successful approval-card delivery is sent, never installed")
        let words = BuildPlace.words(BuildPlace.Card(asked: .handset("violet"), handset: pending))
        check(words == "Ready. Tap Install on your Violet.", "handset build asks for the still-required approval")
        check(BroBuildReceipt(installed: pending == .installed, cancelled: false, app: "Kiwi Tap", awaitingApproval: pending == .sent).text == words,
              "voice/Bro receipt and chat card agree on pending approval")
        let installed = BuildPlace.builderInstallState(ok: true, approvalCardSent: false)
        check(installed == .installed, "actual phone acknowledgement remains installed")
        check(BroBuildReceipt(installed: installed == .installed, cancelled: false, app: "Kiwi Tap").text == "Installed Kiwi Tap on your phone.",
              "actual acknowledgement can report installed")
        check(BuildPlace.builderInstallState(ok: false, approvalCardSent: true) == .failed, "a failed offer is not awaiting approval")
        check(BuildPlace.builderInstallState(ok: false, approvalCardSent: false) == .failed, "a failed transfer remains failed")
        check(BuildPlace.builderInstallState(ok: nil, approvalCardSent: true) == .none, "no callback is no delivery confirmation")
        check(BroBuildReceipt(installed: false, cancelled: true, app: "Kiwi Tap", awaitingApproval: true).text.contains("stopped"),
              "cancellation does not announce a pending install as completed")
    }

    static func facts(_ change: (inout F) -> Void) -> F {
        var f = F()
        change(&f)
        return f
    }

    static func proposalDestination() {
        typealias Destination = BuildPlace.ProposalDestination
        for enabled in [false, true] {
            var facts = F(handset: "one", alsoHandset: enabled, autoApps: true)
            let shown = Destination(saved: "mac", via: "mac", from: nil, facts: facts)!
            check(shown.label == (enabled ? "Preview and your Violet" : "Preview"), "card follows the Mac switch")
            check(shown.refreshed(facts) == shown, "unchanged destinations require no second approval")
            facts.alsoHandset.toggle()
            let changed = shown.refreshed(facts)!
            check(changed != shown && changed.label != shown.label, "both switch directions invalidate a stale approval")
            check(changed.handset == BuildPlace.decide(facts).handset && changed.preview == BuildPlace.decide(facts).preview,
                  "reviewed destinations match dispatch")
            for preference: Bool? in [true, false, nil] {
                facts.autoApps = preference
                check(changed.refreshed(facts) == changed, "receiving preference alone does not invalidate review")
                if changed.handset != nil {
                    check(BuildPlace.decide(facts).delivery == (preference == true ? .install : .card), "live phone preference wins")
                }
            }
            facts.handset = "two"
            check((changed.refreshed(facts) == changed) == (changed.handset == nil), "compare the phone key even with identical wording")
        }
        var facts = F(handset: "one", previewKey: "preview")
        let phone = Destination(saved: "one", via: "phone", from: "one", facts: facts)!
        let preview = Destination(saved: "mac", via: "phone", from: "preview", facts: facts)!
        facts.alsoHandset = true
        check(phone.label == "Your Violet" && phone.refreshed(facts) == phone, "handset request ignores the Mac switch")
        facts.handset = "two"
        facts.previewKey = nil
        check(phone.refreshed(facts) == nil && preview.refreshed(facts) == nil, "never substitute another requester")
    }

    static func proposalBinding() {
        var facts = F(handset: "one", previewKey: "preview")
        func asker(_ saved: String?, _ from: String? = "one", via: String = "phone") -> BuildPlace.Asker? {
            BuildPlace.proposalAsker(saved: saved, via: via, from: from, facts: facts)
        }
        check(asker(nil) == nil && asker("") == nil && asker("mac") == nil, "missing or downgraded handset binding")
        check(asker("two") == nil && asker("one", "two") == nil && asker("one", nil) == nil, "request identity must agree")
        check(asker("mac", nil, via: "mac") == .mac && asker("mac", "preview") == .mac, "desktop and Preview remain Mac requests")
        check(asker("one", nil, via: "mac") == nil, "desktop cannot be rebound to a phone")
        for setting in [true, false] {
            facts.alsoHandset = setting
            for preference: Bool? in [true, false, nil] {
                facts.autoApps = preference
                check(asker("one") == .handset("one"), "source is the paired phone even while offline")
                facts.asker = asker("one")!
                let expected = P(preview: false, handset: "one", delivery: preference == true ? .install : .card)
                check(BuildPlace.decide(facts) == expected, "receiving phone decides, independent of Mac switch")
            }
        }
        facts.handset = "two"
        check(asker("one") == nil, "replacement is never substituted")
        facts.handset = nil
        check(asker("one") == nil, "unpaired or multiple handsets require clarification")
    }

    static func rules() {
        let decide = BuildPlace.decide
        // 1. asked on a handset: it goes there alone, installed or as a card as that handset says
        check(decide(facts { $0.asker = .handset("h"); $0.handset = "h"; $0.autoApps = true }) == P(preview: false, handset: "h", delivery: .install),
              "asked on the handset with autoApps ON: installed there")
        check(decide(facts { $0.asker = .handset("h"); $0.autoApps = false }) == P(preview: false, handset: "h", delivery: .card),
              "with Install apps when ready off: a card")
        check(decide(facts { $0.asker = .handset("h"); $0.autoApps = nil }) == P(preview: false, handset: "h", delivery: .card),
              "unknown autoApps on handset must not silently approve")
        check(decide(facts { $0.asker = .handset("h"); $0.autoApps = true; $0.system = true }) == P(preview: false, handset: "h", delivery: .card),
              "a system change is always a card")
        // 2. a mission asked on the Mac: Preview only, whatever the switch
        check(decide(facts { $0.mission = true; $0.handset = "h"; $0.alsoHandset = true; $0.once = true; $0.autoApps = true })
              == P(preview: true, handset: nil, delivery: nil), "a mission ignores the switch")
        // 3. a system change asked on the Mac: Preview, and a card on the handset only by the switch or Once
        check(decide(facts { $0.system = true; $0.handset = "h"; $0.autoApps = true }) == P(preview: true, handset: nil, delivery: nil),
              "a system change stays in Preview with the switch off")
        check(decide(facts { $0.system = true; $0.handset = "h"; $0.alsoHandset = true; $0.autoApps = true }) == P(preview: true, handset: "h", delivery: .card),
              "with the switch on: a card on the handset")
        check(decide(facts { $0.system = true; $0.handset = "h"; $0.once = true; $0.autoApps = true }) == P(preview: true, handset: "h", delivery: .card),
              "with Once: a card on the handset")
        // 4. an app asked on the Mac: Preview; the handset only by the switch or Once (no exception for an app
        //    already on the handset: it stays in Preview and its card asks)
        check(decide(facts { $0.handset = "h"; $0.autoApps = true }) == P(preview: true, handset: nil, delivery: nil),
              "an app stays in Preview with the switch off, also one that is on the handset")
        check(decide(facts { $0.handset = "h"; $0.alsoHandset = true; $0.autoApps = true }) == P(preview: true, handset: "h", delivery: .install),
              "with the switch on and phone autoApps ON: Preview and direct handset install")
        check(decide(facts { $0.handset = "h"; $0.once = true; $0.autoApps = true }) == P(preview: true, handset: "h", delivery: .install),
              "with Once and phone autoApps ON: Preview and direct handset install")
        check(decide(facts { $0.handset = "h"; $0.alsoHandset = true; $0.autoApps = false }) == P(preview: true, handset: "h", delivery: .card),
              "a handset with Install apps when ready off gets a card")
        check(decide(facts { $0.handset = "h"; $0.alsoHandset = true; $0.autoApps = nil }) == P(preview: true, handset: "h", delivery: .card),
              "a handset with unknown autoApps gets a card")
        check(decide(facts { $0.handset = "h"; $0.hasPreview = false; $0.autoApps = true }) == P(preview: false, handset: "h", delivery: .install),
              "a Mac without Preview puts it on the handset, the only place there is")
        check(decide(facts { $0.handset = "h"; $0.hasPreview = false; $0.autoApps = false }) == P(preview: false, handset: "h", delivery: .card),
              "a Mac without Preview still honors phone autoApps OFF")
        check(decide(facts { $0.handset = "h"; $0.hasPreview = false; $0.autoApps = nil }) == P(preview: false, handset: "h", delivery: .card),
              "a Mac without Preview does not silently approve unknown autoApps")
        check(decide(facts { $0.hasPreview = false; $0.autoApps = true }) == P(preview: false, handset: nil, delivery: nil),
              "no Preview and no handset: nowhere yet")
        // none or two handsets (nil): never delivered from the Mac's side
        for change in [{ (f: inout F) in f.alsoHandset = true; f.autoApps = true },
                       { $0.once = true; $0.autoApps = true },
                       { $0.hasPreview = false; $0.autoApps = true },
                       { $0.system = true; $0.once = true; $0.autoApps = true }] {
            check(decide(facts(change)).handset == nil, "with no one handset nothing goes to a handset")
        }
    }

    static func pairedSettingsAndManualSend() {
        let decide = BuildPlace.decide
        // Exhaustive paired settings matrix for Mac-initiated builds / Add-Get:
        // (Mac alsoHandset OFF/ON) x (Phone autoApps ON/OFF/unknown)
        for autoApps: Bool? in [true, false, nil] {
            // Preview-only choice preserved whenever alsoHandset is OFF and Once is not pressed
            check(decide(facts { $0.handset = "phone-a"; $0.alsoHandset = false; $0.autoApps = autoApps })
                  == P(preview: true, handset: nil, delivery: nil),
                  "Mac alsoHandset OFF preserves Preview-only regardless of phone autoApps=\(String(describing: autoApps))")
            // Mac alsoHandset ON honors receiving phone autoApps
            let expected: BuildPlace.Delivery = autoApps == true ? .install : .card
            check(decide(facts { $0.handset = "phone-a"; $0.alsoHandset = true; $0.autoApps = autoApps })
                  == P(preview: true, handset: "phone-a", delivery: expected),
                  "Mac alsoHandset ON honors phone autoApps=\(String(describing: autoApps))")
            // Explicit manual "Once" send honors receiving phone autoApps
            check(decide(facts { $0.handset = "phone-a"; $0.alsoHandset = false; $0.once = true; $0.autoApps = autoApps })
                  == P(preview: true, handset: "phone-a", delivery: expected),
                  "Explicit Once send honors phone autoApps=\(String(describing: autoApps))")
            // Phone-initiated build/update honors receiving phone autoApps
            check(decide(facts { $0.asker = .handset("phone-a"); $0.handset = "phone-a"; $0.autoApps = autoApps })
                  == P(preview: false, handset: "phone-a", delivery: expected),
                  "Phone-initiated app honors phone autoApps=\(String(describing: autoApps))")
        }

        // Explicit manual Send to Phone / staged drafts / Add-Get promotion delivery:
        // Ordinary app + online + hello done + autoApps ON -> installs directly (even on pull or staged_offers phones)
        check(BuildPlace.promotionDelivery(isApp: true, isPhoneOnline: true, phoneHelloDone: true,
                                           autoApps: true, offersPull: true, supportsStagedOffers: true) == .directInstall,
              "manual Send to Phone installs directly when phone autoApps ON (pull phone)")
        check(BuildPlace.promotionDelivery(isApp: true, isPhoneOnline: true, phoneHelloDone: true,
                                           autoApps: true, offersPull: false, supportsStagedOffers: true) == .directInstall,
              "manual Send to Phone installs directly when phone autoApps ON (push phone)")
        check(BuildPlace.promotionDelivery(isApp: true, isPhoneOnline: true, phoneHelloDone: true,
                                           autoApps: true, offersPull: false, supportsStagedOffers: false) == .directInstall,
              "manual Send to Phone installs directly when phone autoApps ON (legacy phone)")

        // Ordinary app + autoApps OFF -> approval card (never direct install)
        check(BuildPlace.promotionDelivery(isApp: true, isPhoneOnline: true, phoneHelloDone: true,
                                           autoApps: false, offersPull: true, supportsStagedOffers: true) == .approvalCardPull,
              "manual Send to Phone shows approval card when phone autoApps OFF (pull phone)")
        check(BuildPlace.promotionDelivery(isApp: true, isPhoneOnline: true, phoneHelloDone: true,
                                           autoApps: false, offersPull: false, supportsStagedOffers: true) == .approvalCardPush,
              "manual Send to Phone shows approval card when phone autoApps OFF (push phone)")
        check(BuildPlace.promotionDelivery(isApp: true, isPhoneOnline: true, phoneHelloDone: true,
                                           autoApps: false, offersPull: false, supportsStagedOffers: false) == .refuseUnsupported,
              "manual Send to Phone refuses rather than silently installing when autoApps OFF and phone lacks card support")

        // Unknown preference (nil) or pre-hello or offline -> never silently approves
        check(BuildPlace.promotionDelivery(isApp: true, isPhoneOnline: true, phoneHelloDone: true,
                                           autoApps: nil, offersPull: true, supportsStagedOffers: true) == .approvalCardPull,
              "unknown autoApps shows approval card on pull phone")
        check(BuildPlace.promotionDelivery(isApp: true, isPhoneOnline: true, phoneHelloDone: true,
                                           autoApps: nil, offersPull: false, supportsStagedOffers: true) == .approvalCardPush,
              "unknown autoApps shows approval card on push phone")
        check(BuildPlace.promotionDelivery(isApp: true, isPhoneOnline: true, phoneHelloDone: true,
                                           autoApps: nil, offersPull: false, supportsStagedOffers: false) == .refuseUnsupported,
              "unknown autoApps refuses rather than silently installing when phone lacks card support")
        check(BuildPlace.promotionDelivery(isApp: true, isPhoneOnline: true, phoneHelloDone: false,
                                           autoApps: true, offersPull: false, supportsStagedOffers: false) == .queueWhenOffline,
              "pre-hello never silently approves direct install")
        check(BuildPlace.promotionDelivery(isApp: true, isPhoneOnline: false, phoneHelloDone: false,
                                           autoApps: nil, offersPull: false, supportsStagedOffers: true) == .queueWhenOffline,
              "offline phone queues offer")
        check(BuildPlace.promotionDelivery(isApp: true, isPhoneOnline: false, phoneHelloDone: false,
                                           autoApps: nil, offersPull: true, supportsStagedOffers: true) == .approvalCardPull,
              "offline pull phone publishes offer for next hello")

        // OS actions and mixed offers remain approval cards even when phone autoApps is ON
        check(BuildPlace.promotionDelivery(isApp: false, isPhoneOnline: true, phoneHelloDone: true,
                                           autoApps: true, offersPull: true, supportsStagedOffers: true) == .approvalCardPull,
              "OS action stays approval card on pull phone even with autoApps ON")
        check(BuildPlace.promotionDelivery(isApp: false, isPhoneOnline: true, phoneHelloDone: true,
                                           autoApps: true, offersPull: false, supportsStagedOffers: true) == .approvalCardPush,
              "OS action stays approval card on push phone even with autoApps ON")
        check(BuildPlace.promotionDelivery(isApp: true, isMixedOffer: true, isPhoneOnline: true, phoneHelloDone: true,
                                           autoApps: true, offersPull: true, supportsStagedOffers: true) == .approvalCardPull,
              "mixed offer stays approval card on pull phone even with autoApps ON")
        check(BuildPlace.promotionDelivery(isApp: true, isMixedOffer: true, isPhoneOnline: true, phoneHelloDone: true,
                                           autoApps: true, offersPull: false, supportsStagedOffers: true) == .approvalCardPush,
              "mixed offer stays approval card on push phone even with autoApps ON")
    }

    static func permissionOnlyConfirmation() {
        let program = Data("#!/bin/python3\nprint(1)\n".utf8)
        func digest(_ data: Data) -> String { SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined() }
        func envelope(_ permissions: String) -> Data {
            let manifest = Data(permissions.utf8)
            var result = program + manifest
            var length = UInt16(manifest.count).littleEndian
            withUnsafeBytes(of: &length) { result.append(contentsOf: $0) }
            result.append(Data("VMF1".utf8))
            return result
        }
        let installed = envelope("caps: net\n"), pending = envelope("caps: mic\n")
        check(installed.count == pending.count && installed != pending && digest(installed) != digest(pending), "permission-only revision changes full artifact")
        check(UnconfirmedAppInstallTracker.twinProgramBytes(raw: installed) == program &&
              UnconfirmedAppInstallTracker.twinProgramBytes(raw: pending) == program,
              "both permission revisions expose the same Twin program")
        let request = UUID()
        let entry = UnconfirmedAppInstallTracker.Entry(request: request, phoneKey: "phone", name: "counter", title: "Counter",
            bytes: pending.count, storedSize: UInt64(program.count), storedSha256: digest(program), artifactSHA256: digest(pending))
        var tracker = UnconfirmedAppInstallTracker()
        tracker.recordUnconfirmed(entry)
        check(tracker.reconcileTwinManifest(phoneKey: "phone", appsByName: ["counter": (UInt64(program.count), digest(program))]).isEmpty,
              "old program hash cannot confirm different VMF1 permissions")
        check(tracker.entries[request] == entry, "unconfirmed permission revision remains pending for exact evidence")
        check(tracker.reconcileReceipt(phoneKey: "phone", name: "counter", request: UUID(), ok: true) == nil,
              "another request cannot confirm pending permissions")
        check(tracker.reconcileReceipt(phoneKey: "other", name: "counter", request: request, ok: true) == nil,
              "another handset cannot confirm pending permissions")
        check(tracker.reconcileReceipt(phoneKey: "phone", name: "counter", request: request, ok: true) == entry,
              "exact late successful receipt confirms full permission revision")
        let raw = UnconfirmedAppInstallTracker.Entry(request: UUID(), phoneKey: "phone", name: "counter", title: "Counter",
            bytes: program.count, storedSize: UInt64(program.count), storedSha256: digest(program), artifactSHA256: digest(program))
        tracker.recordUnconfirmed(raw)
        check(tracker.reconcileTwinManifest(phoneKey: "phone", appsByName: ["counter": (UInt64(program.count), digest(program))]) == [raw],
              "raw program identity still supports Twin confirmation, including compressed transport")
        var bundled = UnconfirmedAppInstallTracker.Entry(request: UUID(), phoneKey: "p", name: "counter", title: "Counter",
            bytes: pending.count, storedSize: 65536, storedSha256: digest(program), artifactSHA256: digest(pending),
            fullBundleSHA256: digest(program))
        precondition(bundled.twinCoversWholeArtifact)
        tracker.recordUnconfirmed(bundled)
        check(tracker.reconcileTwinManifest(phoneKey: "p", appsByName: ["counter": (65536, digest(program))]) == [bundled],
              "full bundle evidence confirms original build and its permissions after a lost ACK")
        bundled.fullBundleSHA256 = digest(pending)
        precondition(!bundled.twinCoversWholeArtifact)
        var inconsistent = raw
        inconsistent.artifactSHA256 = digest(pending)
        tracker.recordUnconfirmed(inconsistent)
        check(tracker.reconcileTwinManifest(phoneKey: "phone", appsByName: ["counter": (UInt64(program.count), digest(program))]).isEmpty,
              "matching size cannot bypass a different full artifact digest")

    }

    static func unconfirmedInstallReconciliation() {
        // 1. Twin reads the mounted bytes: compression and VMF1 are storage/metadata, not program identity.
        let raw = Data("#!/bin/python3\nprint(1)\n".utf8)
        check(UnconfirmedAppInstallTracker.twinProgramBytes(raw: raw) == raw,
              "raw program identity is unchanged by transfer compression")
        let manifest = Data("data: count\n".utf8)
        var enveloped = raw + manifest
        var length = UInt16(manifest.count).littleEndian
        withUnsafeBytes(of: &length) { enveloped.append(contentsOf: $0) }
        enveloped.append(Data("VMF1".utf8))
        check(UnconfirmedAppInstallTracker.twinProgramBytes(raw: enveloped) == raw,
              "VMF1 trailer is stripped exactly as mounted by AppStore")
        let pkg = Data("VGZ1payloadVMF1".utf8)
        check(UnconfirmedAppInstallTracker.twinProgramBytes(raw: pkg) == pkg,
              "package identity is not confused with a VMF1 trailer")
        let bundle = Data([86, 66, 68, 76, 49, 0, 0, 0]) + Data("payloadVMF1".utf8)
        check(UnconfirmedAppInstallTracker.twinProgramBytes(raw: bundle) == bundle,
              "bundle archive identity is not stripped like a single-file program")

        for broken in [Data("VMF1".utf8), Data([255, 255]) + Data("VMF1".utf8),
                       raw + Data([255, 1, 0]) + Data("VMF1".utf8)] {
            check(UnconfirmedAppInstallTracker.twinProgramBytes(raw: broken) == nil,
                  "malformed manifest cannot produce reconciliation identity")
        }

        // 2. Late installed receipt after Wi-Fi blip / cutOffInstalls reconciles ONLY on exact (phoneKey, name, request, ok=true)
        var tracker = UnconfirmedAppInstallTracker()
        let req1 = UUID()
        let sha1 = String(repeating: "a", count: 64)
        let entry1 = UnconfirmedAppInstallTracker.Entry(
            request: req1, phoneKey: "da1-phone", name: "kiwitap", title: "Kiwi Tap",
            bytes: 1296, storedSize: 1296, storedSha256: sha1
        )
        tracker.recordUnconfirmed(entry1)

        // Package name alone (nil request) or wrong request or wrong phone or wrong name MUST NOT reconcile
        check(tracker.reconcileReceipt(phoneKey: "da1-phone", name: "kiwitap", request: nil, ok: true) == nil,
              "missing request UUID must never reconcile by package name alone")
        check(tracker.reconcileReceipt(phoneKey: "da1-phone", name: "kiwitap", request: UUID(), ok: true) == nil,
              "mismatched request UUID must not reconcile")
        check(tracker.reconcileReceipt(phoneKey: "other-phone", name: "kiwitap", request: req1, ok: true) == nil,
              "wrong phoneKey must not reconcile")
        check(tracker.reconcileReceipt(phoneKey: "da1-phone", name: "otherapp", request: req1, ok: true) == nil,
              "wrong app name must not reconcile")
        check(tracker.entries.count == 1, "rejected receipts leave unconfirmed entry intact")

        // Exact matching ok=true receipt reconciles once and clears the entry
        check(tracker.reconcileReceipt(phoneKey: "da1-phone", name: "kiwitap", request: req1, ok: true) == entry1,
              "exact late installed ok=true receipt reconciles kiwitap")
        check(tracker.entries.isEmpty, "reconciled entry is removed after confirmation")
        check(tracker.reconcileReceipt(phoneKey: "da1-phone", name: "kiwitap", request: req1, ok: true) == nil,
              "duplicate late receipt is a no-op")

        // 3. Explicit ok=false receipt for exact request clears the entry without falsely confirming
        let reqFail = UUID()
        tracker.recordUnconfirmed(UnconfirmedAppInstallTracker.Entry(
            request: reqFail, phoneKey: "da1-phone", name: "kiwitap", title: "Kiwi Tap",
            bytes: 1296, storedSize: 1296, storedSha256: sha1
        ))
        check(tracker.reconcileReceipt(phoneKey: "da1-phone", name: "kiwitap", request: reqFail, ok: false) == nil,
              "explicit ok=false receipt must not confirm")
        check(tracker.entries.isEmpty, "explicit ok=false receipt clears pending entry")

        // Only the two installed replies emitted before the phone invokes
        // its installer are authoritative for a direct delivery.
        let origin = HandsetInstallOrigin(phoneKey: "da1-phone", name: "kiwitap",
            owner: .chat(card: "card", attempt: "retry", taskOwner: "owner", project: "project", revision: "revision"))
        let sent = UnconfirmedAppInstallTracker.Entry(request: origin.request, phoneKey: origin.phoneKey,
            name: origin.name, title: "Kiwi Tap", bytes: 1296, storedSize: 1296, storedSha256: sha1,
            origin: origin, artifactSHA256: sha1)
        var reply: [String: Any] = ["t": "installed", "name": sent.name, "request": sent.request.uuidString,
                                    "ok": false, "error": "bad name or size"]
        func refused(_ changes: [String: Any] = [:], phone: String = "da1-phone") -> Bool {
            UnconfirmedAppInstallTracker.Rejection(reply.merging(changes) { _, new in new },
                                                    phoneKey: phone, entry: sent) != nil
        }
        check(refused(), "handset declined install header")
        check(!refused(phone: "other") && !refused(["request": UUID().uuidString]) && !refused(["name": "other"]),
              "refusal must match phone, request and package")
        check(!refused(["ok": NSNull()]) && !refused(["ok": 0]) && !refused(["ok": true]) &&
              !refused(["error": "the phone did not answer"]), "missing, malformed and local results stay unresolved")
        reply["ms"] = 2
        reply["restart"] = false
        check(!refused() && !refused(["error": "disk full"]), "a runtime error is not a header refusal")
        reply["error"] = "the program arrived damaged (0 of 1296 bytes)"
        check(refused() && refused(["error": "the program arrived damaged (1296 of 1296 bytes)"]),
              "length and checksum refusals precede installation")
        check(!refused(["error": "the program arrived damaged (0 of 1 bytes)"]) &&
              !refused(["restart": true]) && !refused(["ms": false]), "malformed integrity result cannot unlock retry")

        // 4. Twin manifest reconciliation requires EXACT storedSize AND storedSha256 (never package name alone)
        let req2 = UUID()
        let sha2 = String(repeating: "b", count: 64)
        let entry2 = UnconfirmedAppInstallTracker.Entry(
            request: req2, phoneKey: "da1-phone", name: "kiwitap", title: "Kiwi Tap",
            bytes: 1296, storedSize: 1296, storedSha256: sha2
        )
        tracker.recordUnconfirmed(entry2)
        // Same package name with older/different sha256 or different size MUST NOT reconcile
        check(tracker.reconcileTwinManifest(phoneKey: "da1-phone", appsByName: ["kiwitap": (1296, sha1)]).isEmpty,
              "same package name with different sha256 must not reconcile")
        check(tracker.reconcileTwinManifest(phoneKey: "da1-phone", appsByName: ["kiwitap": (1295, sha2)]).isEmpty,
              "same package name with different size must not reconcile")
        check(tracker.reconcileTwinManifest(phoneKey: "other-phone", appsByName: ["kiwitap": (1296, sha2)]).isEmpty,
              "manifest from another phone must not reconcile")
        // Exact size + sha256 on the right phone reconciles
        check(tracker.reconcileTwinManifest(phoneKey: "da1-phone", appsByName: ["kiwitap": (1296, sha2.uppercased())]) == [entry2],
              "exact TwinManifest size and sha256 reconciles cut-off install")
        check(tracker.entries.isEmpty, "TwinManifest reconciliation removes confirmed entry")

        // 5. Starting a newer install invalidates earlier unconfirmed record so stale receipt cannot confirm newer build
        let reqOld = UUID()
        tracker.recordUnconfirmed(UnconfirmedAppInstallTracker.Entry(
            request: reqOld, phoneKey: "da1-phone", name: "kiwitap", title: "Kiwi Tap",
            bytes: 1296, storedSize: 1296, storedSha256: sha1
        ))
        tracker.invalidate(phoneKey: "da1-phone", name: "kiwitap")
        check(tracker.reconcileReceipt(phoneKey: "da1-phone", name: "kiwitap", request: reqOld, ok: true) == nil,
              "stale receipt from superseded revision cannot confirm after newer install starts")
    }

    static func words() {
        typealias C = BuildPlace.Card
        func card(_ change: (inout C) -> Void) -> C {
            var c = C()
            change(&c)
            return c
        }
        let rows: [(C, String, [BuildPlace.Key])] = [
            (card { $0.preview = .installed; $0.handsetPaired = true }, "Ready in Preview. Install on your Violet?", [.once, .always]),
            (card { $0.preview = .installed }, "Ready in Preview.", []),
            (card { $0.preview = .installed; $0.handsetPaired = true; $0.mission = true }, "Ready in Preview.", []),
            (card { $0.preview = .installed; $0.handset = .installing; $0.handsetPaired = true }, "In Preview. Installing on your Violet…", []),
            (card { $0.preview = .installed; $0.handset = .installed; $0.handsetPaired = true }, "In Preview and on your Violet.", []),
            (card { $0.preview = .installed; $0.handset = .sent; $0.handsetPaired = true }, "In Preview. Sent to your Violet: tap Install there.", []),
            (card { $0.preview = .installed; $0.handset = .waiting; $0.handsetPaired = true }, "In Preview. Waits for your Violet.", []),
            (card { $0.asked = .handset("h"); $0.handset = .installing }, "Installing on your Violet…", []),
            (card { $0.asked = .handset("h"); $0.handset = .installed }, "On your Violet.", []),
            (card { $0.asked = .handset("h"); $0.handset = .sent }, "Ready. Tap Install on your Violet.", []),
            (card { $0.preview = .installed; $0.handset = .failed; $0.reason = "It is away." }, "Couldn't install on your Violet: It is away.", [.tryAgain]),
            (card { $0.preview = .waiting; $0.previewWait = "Preview isn't set up on this Mac yet." }, "Preview isn't set up on this Mac yet.", []),
            (card { _ in }, "", []),
        ]
        for (c, words, keys) in rows {
            check(BuildPlace.words(c) == words, "words: \(words) (got \(BuildPlace.words(c)))")
            check(BuildPlace.keys(c) == keys, "keys of: \(words)")
        }
        check(BuildPlace.Asker(saved: BuildPlace.Asker.handset("k").saved) == .handset("k") && BuildPlace.Asker(saved: "mac") == .mac,
              "who asked is kept on a card and read back")
    }
}
