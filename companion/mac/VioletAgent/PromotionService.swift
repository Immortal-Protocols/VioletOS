// PromotionService: Single-slot "Latest Draft Wins" staging queue & PhoneLink offer bridge.
// Every build (user app or OS edit) verifies in the Mac Preview simulator first, then stages here.
// Physical phones NEVER receive emu-fast or VBDL1 simulator artifacts: promotion always triggers
// a target-architecture --release rebuild before live delivery.
import Combine
import Foundation

enum PromotionKind: String, Codable, Sendable, Hashable {
    case app
    case osOverlay = "os_overlay"
    case osFull = "os_full"
}

enum PromotionState: String, Codable, Sendable, Hashable {
    case staged
    case queued
    case offered
    case promoting
    case promoted
    case dismissed
    case superseded
    case failed

    var isActive: Bool {
        switch self {
        case .staged, .queued, .offered, .promoting, .failed:
            return true
        case .promoted, .dismissed, .superseded:
            return false
        }
    }
}

enum PromotionSafetyError: Error, LocalizedError, Equatable, Sendable {
    case emuFastForbidden(String)
    case vbdl1Forbidden(String)
    case promotionNotFound(String)
    case supersededPromotion(String)
    case physicalPhoneUnavailable(String)
    case releaseBuildFailed(String)

    var errorDescription: String? {
        switch self {
        case .emuFastForbidden(let msg),
             .vbdl1Forbidden(let msg),
             .promotionNotFound(let msg),
             .supersededPromotion(let msg),
             .physicalPhoneUnavailable(let msg),
             .releaseBuildFailed(let msg):
            return msg
        }
    }
}

struct StagedPromotion: Codable, Identifiable, Equatable, Sendable {
    let id: String
    let kind: PromotionKind
    let targetName: String
    var title: String
    var summary: String
    var revision: Int
    var screenshotPath: String?
    var state: PromotionState
    let createdAt: Date
    var supersedesId: String?
    var artifactPath: String?
    var workspacePath: String?
    var diffSummary: String?
    var localSeq: Int
    var targetPhoneKey: String?
    var lastError: String?

    var slotKey: String { "\(kind.rawValue):\(targetName)" }
}

struct PromotionStoreSnapshot: Codable, Equatable, Sendable {
    var version: Int = 1
    var nextLocalSeq: Int = 1
    var items: [StagedPromotion] = []
}

final class PromotionService: ObservableObject {
    static let vbdl1Magic = Data("VBDL1".utf8)
    static let maxHistoryItems = 64

    @Published private(set) var items: [StagedPromotion] = []
    private(set) var nextLocalSeq: Int = 1

    let storeURL: URL
    private let fm: FileManager

    /// Sends a PhoneLink JSON payload to the given physical phone key. Returns true if sent online.
    var sendPhoneJSON: ((_ phoneKey: String, _ payload: [String: Any]) -> Bool)?

    /// Performs a target-architecture `--release` rebuild & live deploy for a physical phone.
    /// Signature: (promotion, phoneKey, targetArch, completion(ok, message))
    var releaseDeployHandler: ((_ promotion: StagedPromotion, _ phoneKey: String, _ targetArch: String, _ done: @escaping (Bool, String) -> Void) -> Void)?

    /// Optional callback invoked when a staged OS edit is reverted from the Mac UI.
    var onRevertOSEdit: ((_ promotion: StagedPromotion) -> Void)?

    init(supportDirectory: URL, fileManager: FileManager = .default) {
        self.fm = fileManager
        self.storeURL = supportDirectory.appendingPathComponent("staged-promotions.json")
        load()
    }

    // MARK: - Queries

    /// Active (non-superseded, non-promoted, non-dismissed) staged drafts, newest first.
    /// Guaranteed at most 1 active draft per `(kind, targetName)`.
    var activePromotions: [StagedPromotion] {
        items
            .filter { $0.state.isActive }
            .sorted { $0.createdAt > $1.createdAt }
    }

    /// Look up the latest promotion for a given `(kind, targetName)`.
    func latestPromotion(kind: PromotionKind, targetName: String) -> StagedPromotion? {
        let key = "\(kind.rawValue):\(targetName)"
        return items
            .filter { $0.slotKey == key }
            .max { lhs, rhs in
                if lhs.revision != rhs.revision { return lhs.revision < rhs.revision }
                return lhs.createdAt < rhs.createdAt
            }
    }

    func promotion(id: String) -> StagedPromotion? {
        items.first { $0.id == id }
    }

    // MARK: - Single-Slot Staging ("Latest Draft Wins")

    @discardableResult
    func stage(
        kind: PromotionKind,
        targetName: String,
        title: String,
        summary: String,
        screenshotPath: String? = nil,
        artifactPath: String? = nil,
        workspacePath: String? = nil,
        diffSummary: String? = nil,
        id: String = UUID().uuidString,
        createdAt: Date = Date()
    ) -> StagedPromotion {
        let cleanTarget = targetName.trimmingCharacters(in: .whitespacesAndNewlines)
        let slotKey = "\(kind.rawValue):\(cleanTarget)"

        var maxRevision = 0
        var previousActiveId: String?

        for idx in items.indices where items[idx].slotKey == slotKey {
            if items[idx].revision > maxRevision {
                maxRevision = items[idx].revision
            }
            if items[idx].state.isActive {
                previousActiveId = items[idx].id
                items[idx].state = .superseded
            }
        }

        let seq = nextLocalSeq
        nextLocalSeq += 1

        let staged = StagedPromotion(
            id: id,
            kind: kind,
            targetName: cleanTarget,
            title: title.isEmpty ? cleanTarget : title,
            summary: summary,
            revision: maxRevision + 1,
            screenshotPath: screenshotPath,
            state: .staged,
            createdAt: createdAt,
            supersedesId: previousActiveId,
            artifactPath: artifactPath,
            workspacePath: workspacePath,
            diffSummary: diffSummary,
            localSeq: seq,
            targetPhoneKey: nil,
            lastError: nil
        )
        items.append(staged)
        pruneHistoryIfNeeded()
        save()
        return staged
    }

    // MARK: - PhoneLink Offer Bridge

    /// Builds the `staged_offer` PhoneLink JSON payload for a promotion.
    static func makeStagedOfferPayload(
        for promo: StagedPromotion,
        macName: String,
        baseVersion: Int = 0
    ) -> [String: Any] {
        var payload: [String: Any] = [
            "t": "staged_offer",
            "offer_id": promo.id,
            "kind": promo.kind.rawValue,
            "target_name": promo.targetName,
            "title": promo.title,
            "summary": promo.summary,
            "revision": promo.revision,
            "base_version": baseVersion,
            "local_seq": promo.localSeq,
            "mac_name": macName,
        ]
        if let supersedes = promo.supersedesId, !supersedes.isEmpty {
            payload["supersedes"] = supersedes
        }
        return payload
    }

    /// Sends a `staged_offer` to the physical phone when online, or queues it cleanly when offline.
    @discardableResult
    func offerToPhone(
        id: String,
        phoneKey: String,
        macName: String,
        baseVersion: Int = 0,
        isPhoneOnline: Bool
    ) throws -> StagedPromotion {
        guard let idx = items.firstIndex(where: { $0.id == id }) else {
            throw PromotionSafetyError.promotionNotFound("Staged promotion '\(id)' was not found.")
        }
        if items[idx].state == .superseded {
            throw PromotionSafetyError.supersededPromotion("Draft '\(items[idx].title)' was superseded by a newer revision.")
        }

        items[idx].targetPhoneKey = phoneKey
        items[idx].lastError = nil

        if !isPhoneOnline {
            items[idx].state = .queued
            save()
            return items[idx]
        }

        let payload = Self.makeStagedOfferPayload(for: items[idx], macName: macName, baseVersion: baseVersion)
        let sent = sendPhoneJSON?(phoneKey, payload) ?? false
        items[idx].state = sent ? .offered : .queued
        save()
        return items[idx]
    }

    /// Flushes all `.queued` promotions for a physical phone as soon as it comes online.
    @discardableResult
    func flushQueuedOffers(
        forPhoneKey phoneKey: String,
        macName: String,
        baseVersion: Int = 0
    ) -> [StagedPromotion] {
        var sentItems: [StagedPromotion] = []
        for idx in items.indices {
            guard items[idx].state == .queued else { continue }
            if let target = items[idx].targetPhoneKey, target != phoneKey { continue }
            items[idx].targetPhoneKey = phoneKey
            let payload = Self.makeStagedOfferPayload(for: items[idx], macName: macName, baseVersion: baseVersion)
            if sendPhoneJSON?(phoneKey, payload) == true {
                items[idx].state = .offered
                sentItems.append(items[idx])
            }
        }
        if !sentItems.isEmpty {
            save()
        }
        return sentItems
    }

    /// Handles incoming PhoneLink messages (`accept_offer`, `dismiss_offer`, `offer_status`).
    /// Returns true if the message was consumed by `PromotionService`.
    @discardableResult
    func handlePhoneMessage(
        _ payload: [String: Any],
        fromPhoneKey phoneKey: String?,
        targetArch: String = "aarch64"
    ) -> Bool {
        guard let type = payload["t"] as? String else { return false }
        switch type {
        case "accept_offer":
            guard let offerId = payload["offer_id"] as? String,
                  let idx = items.firstIndex(where: { $0.id == offerId }) else { return true }
            guard items[idx].state != .superseded else {
                if let phoneKey {
                    _ = sendPhoneJSON?(phoneKey, [
                        "t": "offer_status",
                        "offer_id": offerId,
                        "state": "superseded",
                        "error": "A newer revision is available."
                    ])
                }
                return true
            }
            let effectivePhoneKey = phoneKey ?? items[idx].targetPhoneKey
            guard let effectivePhoneKey else { return true }
            let resolvedArch = (payload["arch"] as? String).flatMap { ["aarch64", "aarch32"].contains($0) ? $0 : nil } ?? targetArch
            promoteNow(id: offerId, phoneKey: effectivePhoneKey, targetArch: resolvedArch) { _, _ in }
            return true

        case "dismiss_offer":
            guard let offerId = payload["offer_id"] as? String,
                  let idx = items.firstIndex(where: { $0.id == offerId }) else { return true }
            items[idx].state = .dismissed
            save()
            return true

        case "offer_status":
            guard let offerId = payload["offer_id"] as? String,
                  let idx = items.firstIndex(where: { $0.id == offerId }) else { return true }
            let rawState = (payload["state"] as? String ?? "").lowercased()
            switch rawState {
            case "promoted", "installed", "applied", "done":
                items[idx].state = .promoted
                items[idx].lastError = nil
            case "promoting", "downloading", "installing":
                items[idx].state = .promoting
            case "dismissed", "cancelled":
                items[idx].state = .dismissed
            case "failed", "rolled_back", "error":
                items[idx].state = .failed
                items[idx].lastError = (payload["error"] as? String) ?? "Promotion failed on phone."
            default:
                break
            }
            save()
            return true

        default:
            return false
        }
    }

    // MARK: - Release Rebuild & Promotion

    /// Hard safety gate: blocks `emu-fast` profile artifacts and `VBDL1` emulator bundles from ever
    /// reaching a physical Violet phone.
    static func validatePhysicalArtifact(
        url: URL?,
        profile: String? = nil,
        fileManager: FileManager = .default
    ) throws {
        if let profile, profile.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() == "emu-fast" {
            throw PromotionSafetyError.emuFastForbidden(
                "Refused to ship emu-fast simulator artifact to a physical Violet phone. Rebuild with --release."
            )
        }
        guard let url else { return }
        let normalizedPath = url.path.lowercased()
        if normalizedPath.contains("/emu-fast/") || normalizedPath.hasSuffix("-emu-fast") {
            throw PromotionSafetyError.emuFastForbidden(
                "Refused to ship emu-fast artifact (\(url.lastPathComponent)) to a physical Violet phone."
            )
        }
        if normalizedPath.hasSuffix(".vbdl") || normalizedPath.hasSuffix(".vbdl1") {
            throw PromotionSafetyError.vbdl1Forbidden(
                "Refused to ship VBDL1 simulator bundle (\(url.lastPathComponent)) to a physical Violet phone."
            )
        }
        if fileManager.fileExists(atPath: url.path),
           let handle = try? FileHandle(forReadingFrom: url) {
            defer { try? handle.close() }
            if let head = try? handle.read(upToCount: vbdl1Magic.count), head == vbdl1Magic {
                throw PromotionSafetyError.vbdl1Forbidden(
                    "Refused to ship VBDL1 simulator bundle (\(url.lastPathComponent)) to a physical Violet phone."
                )
            }
        }
    }

    /// Triggers a target-architecture `--release` rebuild + live deploy for a staged promotion.
    func promoteNow(
        id: String,
        phoneKey: String,
        targetArch: String,
        done: @escaping (Bool, String) -> Void
    ) {
        guard let idx = items.firstIndex(where: { $0.id == id }) else {
            done(false, PromotionSafetyError.promotionNotFound("Staged promotion '\(id)' not found.").localizedDescription)
            return
        }
        if items[idx].state == .superseded {
            done(false, PromotionSafetyError.supersededPromotion("This draft was superseded by a newer revision.").localizedDescription)
            return
        }
        items[idx].state = .promoting
        items[idx].targetPhoneKey = phoneKey
        items[idx].lastError = nil
        let snapshot = items[idx]
        save()

        guard let handler = releaseDeployHandler else {
            markFailed(id: id, error: "Release promotion handler is not configured.")
            done(false, "Release promotion handler is not configured.")
            return
        }

        handler(snapshot, phoneKey, targetArch) { [weak self] ok, message in
            guard let self else {
                done(ok, message)
                return
            }
            if ok {
                self.markPromoted(id: id)
            } else {
                self.markFailed(id: id, error: message)
            }
            done(ok, message)
        }
    }

    func markPromoted(id: String) {
        guard let idx = items.firstIndex(where: { $0.id == id }) else { return }
        items[idx].state = .promoted
        items[idx].lastError = nil
        save()
    }

    func markFailed(id: String, error: String) {
        guard let idx = items.firstIndex(where: { $0.id == id }) else { return }
        items[idx].state = .failed
        items[idx].lastError = error
        save()
    }

    func revert(id: String) {
        guard let idx = items.firstIndex(where: { $0.id == id }) else { return }
        let promo = items[idx]
        items[idx].state = .dismissed
        save()
        if promo.kind == .osOverlay || promo.kind == .osFull {
            onRevertOSEdit?(promo)
        }
    }

    func revertAllActive() {
        let activeOS = items.filter { $0.state.isActive && ($0.kind == .osOverlay || $0.kind == .osFull) }
        var changed = false
        for idx in items.indices where items[idx].state.isActive {
            items[idx].state = .dismissed
            changed = true
        }
        if changed {
            save()
        }
        for promo in activeOS {
            onRevertOSEdit?(promo)
        }
    }

    // MARK: - Persistence

    private func pruneHistoryIfNeeded() {
        guard items.count > Self.maxHistoryItems else { return }
        let active = items.filter { $0.state.isActive }
        let inactive = items.filter { !$0.state.isActive }.suffix(max(0, Self.maxHistoryItems - active.count))
        items = Array(inactive) + active
    }

    private func load() {
        guard fm.fileExists(atPath: storeURL.path),
              let data = try? Data(contentsOf: storeURL) else { return }
        let decoder = JSONDecoder()
        decoder.dateDecodingStrategy = .iso8601
        if let snapshot = try? decoder.decode(PromotionStoreSnapshot.self, from: data) {
            items = snapshot.items
            nextLocalSeq = max(1, snapshot.nextLocalSeq)
        }
    }

    private func save() {
        let dir = storeURL.deletingLastPathComponent()
        try? fm.createDirectory(at: dir, withIntermediateDirectories: true)
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        encoder.dateEncodingStrategy = .iso8601
        let snapshot = PromotionStoreSnapshot(version: 1, nextLocalSeq: nextLocalSeq, items: items)
        if let data = try? encoder.encode(snapshot) {
            try? data.write(to: storeURL, options: .atomic)
        }
    }
}
