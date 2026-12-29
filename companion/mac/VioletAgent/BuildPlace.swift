// Where a finished build goes. One function of who asked and two settings: the chat it was asked in plays no part.
//
// - Asked on the handset (typed in its Agent app, or spoken to it): it goes on that handset. The handset's own
//   setting says whether it installs by itself or shows a card with Install.
// - Asked on the Mac: Preview. The handset too only when the Mac's "Auto install on Violet" switch is on or "Once" was
//   pressed on the card (an app that is already on the handset is no exception: its card asks). With no Preview
//   on this Mac it has nowhere else to go, so it goes on the handset.
// - A mission asked on the Mac stays in Preview. A system change never installs on a handset from the Mac's side
//   without a card.
//
// Pure Foundation, so a host test calls it (Tests/BuildPlaceHost.swift).
import Foundation

enum BuildPlace {
    /// Who asked for the build. Preview's own Agent app and voice count as the Mac.
    enum Asker: Codable, Equatable {
        case mac, handset(String)

        /// as a card keeps it: "mac", or the handset's key
        var saved: String { if case .handset(let key) = self { return key } else { return "mac" } }
        init(saved: String) { self = saved == "mac" || saved.isEmpty ? .mac : .handset(saved) }
    }

    /// How it arrives on a handset: installed, or as a card with Install.
    enum Delivery: Equatable { case install, card }

    struct Facts: Equatable {
        var asker: Asker = .mac
        var mission = false, system = false
        var hasPreview = true
        /// the one paired handset's key (nil with none or two)
        var handset: String?
        /// the Mac's switch
        var alsoHandset = false
        /// "Once" was pressed on this card
        var once = false
        /// the receiving handset's setting, as last heard (nil when unknown: never silently approves)
        var autoApps: Bool? = nil
        /// The local emulator can send chat_say too. An unknown key is not Preview.
        var previewKey: String? = nil
    }

    struct Places: Equatable {
        var preview: Bool
        var handset: String?
        /// nil when it does not go on a handset
        var delivery: Delivery?
    }

    /// A saved local proposal must agree with the source line and today's
    /// unambiguous pairing. Delivery preferences are deliberately not captured.
    static func proposalAsker(saved: String?, via: String, from: String?, facts: Facts) -> Asker? {
        guard let saved, !saved.isEmpty else { return nil }
        if via == "mac", from == nil, saved == "mac" { return .mac }
        guard via == "phone", let key = from, !key.isEmpty else { return nil }
        if saved == "mac" { return facts.previewKey == key ? .mac : nil }
        guard saved == key, facts.handset == key, facts.previewKey != key else { return nil }
        return .handset(key)
    }

    /// Exactly the destinations shown for a local proposal. The receiving
    /// preference affects how the phone receives it, never which phone.
    struct ProposalDestination: Codable, Equatable {
        let asker: Asker
        private let previewOrigin: String?
        let preview: Bool
        let handset: String?

        init?(saved: String?, via: String, from: String?, facts: Facts) {
            guard let asker = BuildPlace.proposalAsker(saved: saved, via: via, from: from, facts: facts) else { return nil }
            self.asker = asker
            previewOrigin = asker == .mac ? from : nil
            var current = facts
            current.asker = asker
            let places = BuildPlace.decide(current)
            // Like place(), wait for Preview when neither endpoint is available.
            preview = places.preview || places.handset == nil
            handset = places.handset
        }

        var label: String {
            handset == nil ? "Preview" : (preview ? "Preview and your Violet" : "Your Violet")
        }

        func refreshed(_ facts: Facts) -> Self? {
            let from = asker == .mac ? previewOrigin : asker.saved
            return Self(saved: asker.saved, via: from == nil ? "mac" : "phone", from: from, facts: facts)
        }
    }

    /// First match wins.
    static func decide(_ f: Facts) -> Places {
        let appDelivery: Delivery = f.autoApps == true ? .install : .card
        if case .handset(let key) = f.asker {
            return Places(preview: false, handset: key, delivery: f.system ? .card : appDelivery)
        }
        if f.mission { return Places(preview: true, handset: nil, delivery: nil) }
        if f.system {
            let too = f.handset != nil && (f.alsoHandset || f.once)
            return Places(preview: true, handset: too ? f.handset : nil, delivery: too ? .card : nil)
        }
        let too = f.handset != nil && (f.alsoHandset || f.once || !f.hasPreview)
        return Places(preview: f.hasPreview, handset: too ? f.handset : nil,
                      delivery: too ? appDelivery : nil)
    }

    /// How a staged promotion (explicit Send to Phone, Add/Get, or handed-off app)
    /// is delivered to the selected physical phone.
    /// - OS actions (`.osOverlay`, `.osFull`) and mixed offers stay approval cards unchanged.
    /// - Ordinary apps honor the receiving phone's `autoApps`:
    ///   - ON (`true`) while online after `hello`: installs directly.
    ///   - OFF (`false`) or unknown (`nil`): shows an approval card (never silently approves).
    enum PromotionDelivery: Equatable {
        case directInstall
        case approvalCardPull
        case approvalCardPush
        case queueWhenOffline
        case refuseUnsupported
    }

    static func promotionDelivery(
        isApp: Bool,
        isMixedOffer: Bool = false,
        forceApprovalCard: Bool = false,
        isPhoneOnline: Bool,
        phoneHelloDone: Bool,
        autoApps: Bool?,
        offersPull: Bool,
        supportsStagedOffers: Bool
    ) -> PromotionDelivery {
        if !isApp || isMixedOffer || forceApprovalCard {
            if offersPull { return .approvalCardPull }
            if !isPhoneOnline { return .queueWhenOffline }
            if supportsStagedOffers || !isApp { return .approvalCardPush }
            return .refuseUnsupported
        }
        if isPhoneOnline && phoneHelloDone && autoApps == true {
            return .directInstall
        }
        if offersPull { return .approvalCardPull }
        if !isPhoneOnline || !phoneHelloDone { return .queueWhenOffline }
        if supportsStagedOffers { return .approvalCardPush }
        return .refuseUnsupported
    }

    /// Where a build is, in one place (Preview or the handset).
    enum State: String, Codable, Equatable { case none, waiting, installing, installed, sent, failed }

    /// A successful offer is delivery of an approval card. Only the install
    /// pipeline's completed transfer is confirmation that the app is installed.
    static func builderInstallState(ok: Bool?, approvalCardSent: Bool) -> State {
        guard let ok else { return .none }
        guard ok else { return .failed }
        return approvalCardSent ? .sent : .installed
    }
    static let approvalWords = "Ready. Tap Install on your Violet."

    /// What a card's sentence is made from.
    struct Card: Equatable {
        var asked: Asker = .mac
        var mission = false
        var preview: State = .none
        var handset: State = .none
        /// exactly one handset is paired with this Mac
        var handsetPaired = false
        /// why the handset install failed
        var reason = ""
        /// why it waits for Preview (BuildHandOff's sentence)
        var previewWait = ""
    }

    /// The keys a card shows on the Mac.
    enum Key: String, Equatable { case once = "Once", always = "Always", tryAgain = "Try again" }

    static let askHandset = "Ready in Preview. Install on your Violet?"

    /// The one sentence a card shows about where it is. Empty while it is still being built.
    static func words(_ c: Card) -> String {
        if c.handset == .failed { return "Couldn't install on your Violet: " + c.reason }
        let onlyHandset: Bool = { if case .handset = c.asked { return true } else { return c.preview == .none } }()
        if onlyHandset {
            switch c.handset {
            case .installing: return "Installing on your Violet…"
            case .installed: return "On your Violet."
            case .sent: return approvalWords
            case .waiting: return "Waits for your Violet."
            case .none, .failed: return ""
            }
        }
        switch c.preview {
        case .none: return ""
        case .waiting, .installing, .failed: return c.previewWait
        case .installed, .sent: break
        }
        switch c.handset {
        case .none: return c.handsetPaired && !c.mission ? askHandset : "Ready in Preview."
        case .installing: return "In Preview. Installing on your Violet…"
        case .installed: return "In Preview and on your Violet."
        case .sent: return "In Preview. Sent to your Violet: tap Install there."
        case .waiting: return "In Preview. Waits for your Violet."
        case .failed: return ""
        }
    }

    static func keys(_ c: Card) -> [Key] {
        if c.handset == .failed { return [.tryAgain] }
        return words(c) == askHandset ? [.once, .always] : []
    }

    /// The Mac's switch, kept for the whole Mac (never per chat, never sent to a handset).
    static let alsoHandsetKey = "violet.install.alsoHandset"
}

/// A handset chat can explicitly ask for a Preview-only prototype. Its receipt
/// comes from the installer tool, independently of the builder's prose.
enum PreviewBuildConfirmation {
    struct Receipt: Equatable {
        let name: String
        let title: String
        var text: String { "Installed \(title) in Preview." }
    }

    static func explicitlyRequested(_ request: String) -> Bool {
        var text = request.lowercased().replacingOccurrences(of: "-", with: " ")
        let explicit = ["preview only", "only in preview", "only in violetos preview"].contains { text.contains($0) }
        guard explicit else { return false }
        // Opt-outs may mention the phone. Any remaining handset reference makes
        // the intent ambiguous, so the physical install still needs its receipt.
        for phrase in ["no physical phone deployment", "no phone deployment", "do not install on the phone", "don't install on the phone", "do not deploy to the phone", "don't deploy to the phone"] {
            text = text.replacingOccurrences(of: phrase, with: "")
        }
        let negated = text.range(of: #"\b(?:not|never|don't)\s+(?:\w+\s+){0,4}(?:preview only|only in (?:violetos )?preview)"#, options: .regularExpression) != nil
        return !text.contains("phone") && !text.contains("handset") && !negated
    }

    static func receipt(tool: String, arguments: [String: Any], result: [String: Any]) -> Receipt? {
        guard tool == "emulator_apps_install", result["success"] as? Bool == true,
              let name = arguments["name"] as? String, !name.isEmpty,
              let items = result["contentItems"] as? [[String: Any]] else { return nil }
        for item in items {
            guard item["type"] as? String == "inputText", let text = item["text"] as? String,
                  let data = text.data(using: .utf8),
                  let installed = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                  installed["ok"] as? Bool == true, installed["name"] as? String == name else { continue }
            let title = (arguments["title"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            return Receipt(name: name, title: title.isEmpty ? name : title)
        }
        return nil
    }

    static func confirmed(_ receipt: Receipt?, request: String, turnOK: Bool,
                          phoneInstall: Bool?, cancelled: Bool, phoneInstallAttempted: Bool = false) -> Receipt? {
        guard turnOK, !cancelled, !phoneInstallAttempted, phoneInstall == nil, explicitlyRequested(request) else { return nil }
        return receipt
    }
}

/// Bind an originating card to one direct handset transfer. Swift child tasks
/// inherit the binding through the asynchronous deployment pipeline. A lost
/// context cannot be reconstructed by looking up the package name.
struct HandsetInstallOrigin: Equatable, Sendable {
    enum Owner: Equatable, Sendable {
        case chat(card: String, attempt: String, taskOwner: String, project: String, revision: String)
        case secondary(task: Int, card: String)
    }
    @TaskLocal static var current: Self?
    let request = UUID()
    let phoneKey: String
    let name: String
    let owner: Owner

    // The owner already pins the card, attempt, project and revision.
    struct Draft: Equatable, Sendable {
        let id: String
        let revision, localSeq: Int
        let path, built, digest: String
    }
    var draft: Draft? = nil

    func matches(request: UUID, phoneKey: String, name: String) -> Bool {
        self.request == request && self.phoneKey == phoneKey && self.name == name
    }
}

/// Tracks ordinary app installs whose confirmation was cut off (link drop or timeout) so a stale
/// false failure can be reconciled to installed ONLY when exact app revision evidence arrives:
/// 1. A late `{"t":"installed","name":...,"request":<exact-UUID>,"ok":true}` matching `(phoneKey, name, request)`, or
/// 2. A Phone Twin manifest `/apps/<name>` entry whose `size` and `sha256` cover the entire artifact.
///    VMF1 metadata is not in that entry, so an enveloped artifact needs the exact late receipt.
///
/// Never assumes success by package name alone, never reconciles a different revision or phone,
/// and never triggers an automatic re-send.
struct UnconfirmedAppInstallTracker: Equatable {
    struct Entry: Equatable {
        let request: UUID
        let phoneKey: String
        let name: String
        let title: String
        let bytes: Int
        let storedSize: UInt64
        let storedSha256: String
        var origin: HandsetInstallOrigin? = nil
        // The stored program can be compressed. Project receipts hash the raw artifact.
        var artifactSHA256: String? = nil
        /// Only set by the host that wrapped the original artifact and VMF1
        /// permissions together. Twin can then confirm the complete archive.
        var fullBundleSHA256: String? = nil

        /// Twin's app hash omits VMF1 metadata. Without separately matched manifest
        /// evidence, it can confirm only artifacts identical to the mounted program.
        /// Transfer compression does not change either raw size or raw digest.
        var twinCoversWholeArtifact: Bool {
            if let fullBundleSHA256 {
                return bytes > 0 && storedSize >= UInt64(bytes) && artifactSHA256?.count == 64 &&
                    fullBundleSHA256.count == 64 && fullBundleSHA256.lowercased() == storedSha256.lowercased()
            }
            return bytes >= 0 && UInt64(bytes) == storedSize &&
                (artifactSHA256 == nil || artifactSHA256?.lowercased() == storedSha256.lowercased())
        }

        func matchesSecondary(_ current: HandsetInstallOrigin?, cardID: String?) -> Bool {
            guard case let .secondary(_, card)? = confirmedOwner else { return false }
            return origin == current && cardID == card
        }

        var confirmedOwner: HandsetInstallOrigin.Owner? {
            guard let origin, origin.matches(request: request, phoneKey: phoneKey, name: name),
                  artifactSHA256?.count == 64 else { return nil }
            return origin.owner
        }
    }

    /// Only begin_install's refusal and finish_install's integrity check
    /// precede the handset install call unconditionally. A runtime error,
    /// missing result or generic ok=false cannot authorize another transfer.
    struct Rejection {
        let entry: Entry

        init?(_ reply: [String: Any], phoneKey: String, entry: Entry) {
            guard case .chat? = entry.confirmedOwner, phoneKey == entry.phoneKey,
                  reply["t"] as? String == "installed", reply["name"] as? String == entry.name,
                  let request = reply["request"] as? String, UUID(uuidString: request) == entry.request,
                  let ok = reply["ok"] as? NSNumber, CFGetTypeID(ok) == CFBooleanGetTypeID(), !ok.boolValue,
                  let error = reply["error"] as? String else { return nil }
            if error == "bad name or size" {
                guard reply["ms"] == nil, reply["restart"] == nil else { return nil }
            } else {
                let prefix = "the program arrived damaged ("
                guard let restart = reply["restart"] as? NSNumber,
                      CFGetTypeID(restart) == CFBooleanGetTypeID(), !restart.boolValue,
                      let ms = reply["ms"] as? NSNumber, CFGetTypeID(ms) != CFBooleanGetTypeID(), ms as? UInt64 != nil,
                      let count = Int(error.dropFirst(prefix.count).prefix(while: { $0.isNumber })),
                      (0...(8 << 20)).contains(count),
                      error == "\(prefix)\(count) of \(entry.bytes) bytes)" else { return nil }
            }
            self.entry = entry
        }
    }

    private(set) var entries: [UUID: Entry] = [:]

    /// Twin hashes the mounted program, not the compressed bytes on disk.
    /// Transport compression is immaterial; VMF1 metadata is separated by the runtime.
    static func twinProgramBytes(raw: Data) -> Data? {
        BuildCardSource.twinProgramBytes(raw: raw)
    }

    /// Invalidates any prior unconfirmed record for `(phoneKey, name)` when a newer install starts.
    mutating func invalidate(phoneKey: String, name: String) {
        entries = entries.filter { !($0.value.phoneKey == phoneKey && $0.value.name == name) }
    }

    /// Records an interrupted or unconfirmed ordinary app install.
    mutating func recordUnconfirmed(_ entry: Entry) {
        invalidate(phoneKey: entry.phoneKey, name: entry.name)
        entries[entry.request] = entry
    }

    /// Reconciles a late `installed` receipt. Requires exact `(phoneKey, name, request)` match.
    /// Returns the matched entry only when `ok == true`; clears the entry without returning it when `ok == false`.
    mutating func reconcileReceipt(phoneKey: String, name: String, request: UUID?, ok: Bool) -> Entry? {
        guard let request, let entry = entries[request],
              entry.phoneKey == phoneKey, entry.name == name else {
            return nil
        }
        entries.removeValue(forKey: request)
        return ok ? entry : nil
    }

    /// Reconciles against a Phone Twin manifest snapshot (`/apps/<name>` -> `(size, sha256)`).
    /// Requires exact `phoneKey`, `name`, `storedSize`, and `storedSha256` match,
    /// and that this mounted-program evidence covers the entire transferred artifact.
    /// The historical stored* field names hold mounted-program identity, not disk encoding.
    mutating func reconcileTwinManifest(phoneKey: String, appsByName: [String: (size: UInt64, sha256: String)]) -> [Entry] {
        var matched: [Entry] = []
        for (_, entry) in entries where entry.phoneKey == phoneKey {
            guard entry.twinCoversWholeArtifact, let actual = appsByName[entry.name],
                  actual.size == entry.storedSize,
                  actual.sha256.lowercased() == entry.storedSha256.lowercased() else {
                continue
            }
            matched.append(entry)
        }
        for entry in matched {
            entries.removeValue(forKey: entry.request)
        }
        return matched
    }
}
