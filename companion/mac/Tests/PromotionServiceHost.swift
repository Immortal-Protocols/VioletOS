// Standalone pure-Foundation host test for PromotionService:
// 1. Single-slot superseding by (kind, targetName) with monotonic revision++ and supersedesId chain
// 2. Persistence to <support>/staged-promotions.json and reload
// 3. Offline queueing and automatic flush on phone reconnect (staged_offer JSON)
// 4. PhoneLink responses (accept_offer, dismiss_offer, offer_status)
// 5. Physical-phone artifact safety gate (blocking emu-fast and VBDL1)
// 6. Revert / revertAllActive OS rollback callback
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

    // 4. PhoneLink responses: accept_offer -> release deploy -> promoted; dismiss_offer; offer_status
    var deployedArch: String?
    reloaded.releaseDeployHandler = { promo, phoneKey, arch, done in
        deployedArch = arch
        done(true, "Deployed \(promo.targetName) to \(phoneKey)")
    }
    let handledAccept = reloaded.handlePhoneMessage(
        ["t": "accept_offer", "offer_id": d3.id, "arch": "aarch64"],
        fromPhoneKey: "phone-abc"
    )
    try check(handledAccept, "accept_offer must be consumed")
    try check(deployedArch == "aarch64", "Expected release deploy arch aarch64")
    try check(reloaded.promotion(id: d3.id)?.state == .promoted, "Accepted offer must transition to .promoted")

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
