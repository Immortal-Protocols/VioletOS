// Standalone pure-Foundation host test for PromotionService:
// 1. Single-slot superseding by (kind, targetName) with monotonic revision++ and supersedesId chain
// 2. Persistence to <support>/staged-promotions.json and reload
// 3. Offline queueing and automatic flush on phone reconnect (staged_offer JSON)
// 4. PhoneLink responses (accept_offer -> onExecuteAcceptedOffer without looping staged_offer; dismiss_offer; offer_status)
// 5. Physical-phone artifact safety gate (blocking emu-fast and VBDL1)
// 6. Revert / revertAllActive OS rollback callback
// 7. LocalMacOverlaySigner: P-256 key persistence (0600), 65-byte uncompressed pubkey hex, exact VOVL1\0 canonical bytes & signature verification
import CryptoKit
import Foundation

private struct TestFailure: Error, CustomStringConvertible {
    let description: String
    init(_ msg: String) { self.description = msg }
}

private func check(_ cond: Bool, _ msg: String) throws {
    if !cond { throw TestFailure(msg) }
}

private func runAll() throws {
    let fm = FileManager.default
    let tmp = fm.temporaryDirectory.appendingPathComponent("violet-promo-test-\(UUID().uuidString)", isDirectory: true)
    try fm.createDirectory(at: tmp, withIntermediateDirectories: true)
    defer { try? fm.removeItem(at: tmp) }

    // 1. Single-slot superseding ("yellow" -> "blue" -> "sky blue")
    let svc = PromotionService(supportDirectory: tmp)
    let d1 = svc.stage(kind: .osOverlay, targetName: "home", title: "Home", summary: "Make music card yellow")
    try check(d1.revision == 1, "Expected revision 1, got \(d1.revision)")
    try check(d1.supersedesId == nil, "First draft must have nil supersedesId")
    try check(d1.state == .staged, "Expected .staged")

    let d2 = svc.stage(kind: .osOverlay, targetName: "home", title: "Home", summary: "Make music card blue")
    try check(d2.revision == 2, "Expected revision 2, got \(d2.revision)")
    try check(d2.supersedesId == d1.id, "d2 must supersede d1")
    try check(svc.promotion(id: d1.id)?.state == .superseded, "d1 must be marked .superseded")

    let d3 = svc.stage(kind: .osOverlay, targetName: "home", title: "Home", summary: "Make music card sky blue")
    try check(d3.revision == 3, "Expected revision 3, got \(d3.revision)")
    try check(d3.supersedesId == d2.id, "d3 must supersede d2")
    try check(svc.promotion(id: d2.id)?.state == .superseded, "d2 must be marked .superseded")

    // Distinct slot (user app) coexists independently
    let appDraft = svc.stage(kind: .app, targetName: "pomodoro", title: "Pomodoro", summary: "Timer app")
    try check(appDraft.revision == 1, "Distinct slot must start at revision 1")
    try check(svc.activePromotions.count == 2, "Expected 2 active promotions (home + pomodoro), got \(svc.activePromotions.count)")

    // 2. Persistence & reload
    try check(fm.fileExists(atPath: tmp.appendingPathComponent("staged-promotions.json").path), "staged-promotions.json must exist")
    let reloaded = PromotionService(supportDirectory: tmp)
    try check(reloaded.activePromotions.count == 2, "Reloaded activePromotions count mismatch")
    try check(reloaded.latestPromotion(kind: .osOverlay, targetName: "home")?.id == d3.id, "Reloaded latest home draft mismatch")
    try check(reloaded.promotion(id: d1.id)?.state == .superseded, "Reloaded d1 superseded state mismatch")
    try check(reloaded.nextLocalSeq == svc.nextLocalSeq, "Reloaded nextLocalSeq mismatch")

    // 3. Offline queueing & reconnect flush
    var sentPayloads: [(String, [String: Any])] = []
    reloaded.sendPhoneJSON = { phoneKey, payload in
        sentPayloads.append((phoneKey, payload))
        return true
    }

    let queued = try reloaded.offerToPhone(
        id: d3.id,
        phoneKey: "phone-abc",
        macName: "TestMac",
        baseVersion: 15,
        isPhoneOnline: false
    )
    try check(queued.state == .queued, "Offline offer must transition to .queued")
    try check(sentPayloads.isEmpty, "Offline offer must not send immediately")

    let flushed = reloaded.flushQueuedOffers(forPhoneKey: "phone-abc", macName: "TestMac", baseVersion: 15)
    try check(flushed.count == 1 && flushed[0].id == d3.id, "Reconnect flush must send queued offer")
    try check(reloaded.promotion(id: d3.id)?.state == .offered, "Flushed offer must be .offered")
    try check(sentPayloads.count == 1, "Expected 1 sent staged_offer payload")
    try check(sentPayloads[0].1["t"] as? String == "staged_offer", "Expected t == staged_offer")
    try check(sentPayloads[0].1["offer_id"] as? String == d3.id, "Expected offer_id == d3.id")
    try check(sentPayloads[0].1["supersedes"] as? String == d2.id, "Expected supersedes == d2.id")

    // 4. PhoneLink responses: accept_offer -> onExecuteAcceptedOffer (MUST NOT loop staged_offer!);
    //    offer_status (installing -> installed / failed); dismiss_offer
    var executedOffers: [(String, String, String)] = []
    let stagedCountBeforeAccept = sentPayloads.filter { ($0.1["t"] as? String) == "staged_offer" }.count
    reloaded.onExecuteAcceptedOffer = { promo, phoneKey, arch, done in
        executedOffers.append((promo.id, phoneKey, arch))
        done(true, "Streamed signed overlay for \(promo.targetName) to \(phoneKey)")
    }
    let handledAccept = reloaded.handlePhoneMessage(
        ["t": "accept_offer", "offer_id": d3.id, "arch": "aarch64"],
        fromPhoneKey: "phone-abc"
    )
    try check(handledAccept, "accept_offer must be consumed")
    try check(executedOffers.count == 1, "Expected 1 executed offer, got \(executedOffers.count)")
    try check(executedOffers[0].0 == d3.id && executedOffers[0].2 == "aarch64", "Expected executeAcceptedOffer for d3 / aarch64")
    let stagedCountAfterAccept = sentPayloads.filter { ($0.1["t"] as? String) == "staged_offer" }.count
    try check(stagedCountAfterAccept == stagedCountBeforeAccept, "accept_offer MUST NOT re-send staged_offer in a loop")
    try check(reloaded.promotion(id: d3.id)?.state == .promoting, "Accepted .osOverlay must stay .promoting until phone offer_status arrives")

    // Duplicate accept_offer while .promoting must be ignored (no duplicate execution or staged_offer)
    _ = reloaded.handlePhoneMessage(
        ["t": "accept_offer", "offer_id": d3.id, "arch": "aarch64"],
        fromPhoneKey: "phone-abc"
    )
    try check(executedOffers.count == 1, "Duplicate accept_offer while .promoting must be ignored")

    // Phone reports offer_status installing -> stays .promoting; then installed -> .promoted
    _ = reloaded.handlePhoneMessage(
        ["t": "offer_status", "offer_id": d3.id, "state": "installing", "pct": 50],
        fromPhoneKey: "phone-abc"
    )
    try check(reloaded.promotion(id: d3.id)?.state == .promoting, "offer_status installing must keep .promoting")
    _ = reloaded.handlePhoneMessage(
        ["t": "offer_status", "offer_id": d3.id, "state": "installed", "pct": 100],
        fromPhoneKey: "phone-abc"
    )
    try check(reloaded.promotion(id: d3.id)?.state == .promoted, "offer_status installed must transition to .promoted")

    // App offer accepted -> immediately marks .promoted on handler completion without looping staged_offer
    let appOffer = reloaded.stage(kind: .app, targetName: "weather", title: "Weather", summary: "Weather app")
    _ = try reloaded.offerToPhone(id: appOffer.id, phoneKey: "phone-abc", macName: "TestMac", isPhoneOnline: true)
    let stagedBeforeAppAccept = sentPayloads.filter { ($0.1["t"] as? String) == "staged_offer" }.count
    _ = reloaded.handlePhoneMessage(
        ["t": "accept_offer", "offer_id": appOffer.id, "arch": "armv7"],
        fromPhoneKey: "phone-abc"
    )
    try check(executedOffers.count == 2 && executedOffers[1].2 == "aarch32", "armv7 accept_offer must normalize build arch to aarch32")
    let stagedAfterAppAccept = sentPayloads.filter { ($0.1["t"] as? String) == "staged_offer" }.count
    try check(stagedAfterAppAccept == stagedBeforeAppAccept, "app accept_offer MUST NOT re-send staged_offer")
    try check(reloaded.promotion(id: appOffer.id)?.state == .promoted, "Accepted .app must transition to .promoted on completion")

    let handledDismiss = reloaded.handlePhoneMessage(
        ["t": "dismiss_offer", "offer_id": appDraft.id],
        fromPhoneKey: "phone-abc"
    )
    try check(handledDismiss, "dismiss_offer must be consumed")
    try check(reloaded.promotion(id: appDraft.id)?.state == .dismissed, "Dismissed offer must be .dismissed")

    let d4 = reloaded.stage(kind: .app, targetName: "notes", title: "Notes", summary: "Notes app")
    reloaded.handlePhoneMessage(
        ["t": "offer_status", "offer_id": d4.id, "state": "rolled_back", "error": "First-frame timeout"],
        fromPhoneKey: "phone-abc"
    )
    try check(reloaded.promotion(id: d4.id)?.state == .failed, "rolled_back offer_status must set .failed")
    try check(reloaded.promotion(id: d4.id)?.lastError == "First-frame timeout", "lastError mismatch")

    // 5. Physical-phone artifact safety gate (blocks emu-fast & VBDL1)
    var emuFastBlocked = false
    do {
        try PromotionService.validatePhysicalArtifact(url: nil, profile: "emu-fast")
    } catch PromotionSafetyError.emuFastForbidden {
        emuFastBlocked = true
    }
    try check(emuFastBlocked, "emu-fast profile must be blocked for physical phones")

    let emuFastPath = tmp.appendingPathComponent("target/aarch64-unknown-linux-musl/emu-fast/home")
    var emuFastPathBlocked = false
    do {
        try PromotionService.validatePhysicalArtifact(url: emuFastPath, profile: nil)
    } catch PromotionSafetyError.emuFastForbidden {
        emuFastPathBlocked = true
    }
    try check(emuFastPathBlocked, "/emu-fast/ path must be blocked for physical phones")

    let vbdlFile = tmp.appendingPathComponent("bundle.bin")
    try Data("VBDL1\u{00}\u{00}\u{00}".utf8).write(to: vbdlFile)
    var vbdlBlocked = false
    do {
        try PromotionService.validatePhysicalArtifact(url: vbdlFile, profile: "release")
    } catch PromotionSafetyError.vbdl1Forbidden {
        vbdlBlocked = true
    }
    try check(vbdlBlocked, "VBDL1 magic bytes must be blocked for physical phones")

    let cleanELF = tmp.appendingPathComponent("home-release")
    try Data([0x7F, 0x45, 0x4C, 0x46, 0x02, 0x01, 0x01, 0x00]).write(to: cleanELF)
    try PromotionService.validatePhysicalArtifact(url: cleanELF, profile: "release")

    // 6. Revert OS edit invokes rollback callback
    var revertedTargets: [String] = []
    reloaded.onRevertOSEdit = { promo in
        revertedTargets.append(promo.targetName)
    }
    let osEdit = reloaded.stage(kind: .osOverlay, targetName: "music", title: "Music", summary: "Yellow theme")
    reloaded.revert(id: osEdit.id)
    try check(revertedTargets == ["music"], "revert() must invoke onRevertOSEdit for OS overlays")
    try check(reloaded.promotion(id: osEdit.id)?.state == .dismissed, "Reverted draft must be .dismissed")

    // 7. LocalMacOverlaySigner: P-256 key persistence (0600), 65-byte uncompressed pubkey hex, exact VOVL1\0 signing
    let signer1 = try LocalMacOverlaySigner(supportDirectory: tmp)
    let keyPath = tmp.appendingPathComponent("local-mac-overlay.key").path
    try check(fm.fileExists(atPath: keyPath), "local-mac-overlay.key must be persisted")
    let attrs = try fm.attributesOfItem(atPath: keyPath)
    let perms = (attrs[.posixPermissions] as? NSNumber)?.intValue ?? 0
    try check((perms & 0o777) == 0o600, "local-mac-overlay.key must have 0600 permissions, got \(String(perms, radix: 8))")
    try check(signer1.uncompressedPublicKey.count == 65, "Uncompressed P-256 pubkey must be 65 bytes")
    try check(signer1.uncompressedPublicKey.first == 0x04, "Uncompressed P-256 pubkey must start with 0x04")
    try check(signer1.publicKeyHex.count == 130 && signer1.publicKeyHex.hasPrefix("04"), "pubkeyHex must be 130 hex chars starting with 04")

    // Reloading from the same support directory must load the exact same keypair
    let signer2 = try LocalMacOverlaySigner(supportDirectory: tmp)
    try check(signer2.publicKeyHex == signer1.publicKeyHex, "Reloaded LocalMacOverlaySigner must preserve pubkey")

    // Verify exact canonical VOVL1\0 byte layout matches runtime/open/overlay.rs:signing_payload
    let baseBytes = Data((0..<32).map { UInt8($0) })
    let baseHex = LocalMacOverlaySigner.encodeHex(baseBytes)
    let elfBytes = Data("synthetic-release-pie-elf".utf8)
    let shaBytes = LocalMacOverlaySigner.sha256Data(of: elfBytes)
    let seq: UInt64 = 0x0102030405060708
    let payload = try LocalMacOverlaySigner.signingPayload(
        appName: "home",
        arch: "aarch32",
        baseOSDigest: baseBytes,
        localSeq: seq,
        sha256: shaBytes
    )
    var expectedPayload = Data([0x56, 0x4F, 0x56, 0x4C, 0x31, 0x00]) // b"VOVL1\0"
    expectedPayload.append(Data("home".utf8))
    expectedPayload.append(0x00)
    expectedPayload.append(Data("armv7".utf8)) // aarch32 normalized to runtime Arch::as_str() == "armv7"
    expectedPayload.append(0x00)
    expectedPayload.append(baseBytes)
    expectedPayload.append(Data([0x08, 0x07, 0x06, 0x05, 0x04, 0x03, 0x02, 0x01])) // u64 LE
    expectedPayload.append(shaBytes)
    try check(payload == expectedPayload, "Canonical VOVL1\\0 signing payload byte mismatch")

    let sigHex = try signer1.signOverlay(
        appName: "home",
        arch: "aarch64",
        baseOSHex: baseHex,
        localSeq: 42,
        sha256: shaBytes
    )
    try check(sigHex.count == 128, "Expected 64-byte raw r||s hex (128 chars), got \(sigHex.count)")
    try check(
        LocalMacOverlaySigner.verifyOverlaySignature(
            pubkeyHex: signer2.publicKeyHex,
            appName: "home",
            arch: "aarch64",
            baseOSHex: baseHex,
            localSeq: 42,
            sha256: shaBytes,
            signatureHex: sigHex
        ),
        "Valid VOVL1\\0 P-256 signature must verify"
    )
    try check(
        !LocalMacOverlaySigner.verifyOverlaySignature(
            pubkeyHex: signer2.publicKeyHex,
            appName: "home",
            arch: "aarch64",
            baseOSHex: baseHex,
            localSeq: 43,
            sha256: shaBytes,
            signatureHex: sigHex
        ),
        "Tampered localSeq must fail VOVL1\\0 signature verification"
    )
    try check(
        !LocalMacOverlaySigner.verifyOverlaySignature(
            pubkeyHex: signer2.publicKeyHex,
            appName: "settings",
            arch: "aarch64",
            baseOSHex: baseHex,
            localSeq: 42,
            sha256: shaBytes,
            signatureHex: sigHex
        ),
        "Tampered appName must fail VOVL1\\0 signature verification"
    )

    // 9. activePromotionsInSendOrder delivers oldest-first so newest wins the phone's single-slot offer card.
    let orderDir = FileManager.default.temporaryDirectory.appendingPathComponent("promo-order-\(UUID().uuidString)")
    defer { try? FileManager.default.removeItem(at: orderDir) }
    let orderSvc = PromotionService(supportDirectory: orderDir)
    let first = orderSvc.stage(kind: .osOverlay, targetName: "music", title: "Music", summary: "v1")
    let second = orderSvc.stage(kind: .osOverlay, targetName: "home", title: "Home", summary: "v2")
    let sendOrder = orderSvc.activePromotionsInSendOrder
    try check(sendOrder.map(\.id) == [first.id, second.id], "Expected oldest-first send order so newest wins single-slot offer")

    print("PromotionServiceHost: ALL PASSED")
}

@main
struct PromotionServiceHost {
    static func main() {
        do {
            try runAll()
        } catch {
            fputs("PromotionServiceHost FAILED: \(error)\n", stderr)
            exit(1)
        }
    }
}
