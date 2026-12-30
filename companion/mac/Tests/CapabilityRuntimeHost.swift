// Pure-Foundation host verification suite for the VioletOS Capability Runtime:
// 1. CapabilityCatalog schema parity & .macChat vs .emulatorBuilder tool gating
// 2. CapabilityPathValidator canonicalization, macOS /tmp->/private/tmp, symlink/traversal/sensitive-dir blocks
// 3. Live EmulatorControlServer over Unix domain socket: /v1/capabilities, authToken (403/200/no-auth),
//    two-phase os.build_app (non-overlapping buildLane -> lifecycleLane), and 32-client concurrent lane stress
// 4. EmulatorRAMInspector concurrent drainRuntimeLog, EmulatorOSStore stat cache + RENAME_SWAP rollback,
//    and BuyVioletVisibility physical phone "emulator" name isolation
import CryptoKit
import Darwin
import Foundation

@main
enum CapabilityRuntimeHost {
    private struct Failure: Error, CustomStringConvertible {
        let message: String
        var description: String { message }
    }

    static func main() async throws {
        try testCatalogAndAudiences()
        try await testTargetAgnosticAppAPIExecutor()
        try testPathValidator()
        try testPreviewBundleInstall()
        try await testLiveControlServerAndConcurrencyStress()
        try testRAMInspectorOSStoreAndBuyVioletIsolation()
        print("CapabilityRuntimeHost: all tests passed")
    }

    private static func check(
        _ condition: @autoclosure () throws -> Bool,
        _ message: @autoclosure () -> String,
        file: StaticString = #file,
        line: UInt = #line
    ) throws {
        if !(try condition()) {
            throw Failure(message: "\(file):\(line): assertion failed: \(message())")
        }
    }

    private static func makeTempDir(tag: String) throws -> URL {
        let url = FileManager.default.temporaryDirectory
            .appendingPathComponent("violet-cap-host-\(tag)-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        return url
    }

    // MARK: - 1. Catalog & Audience Gating

    private static func testCatalogAndAudiences() throws {
        let allIDs = Set(CapabilityID.allCases)
        let specIDs = Set(CapabilityCatalog.specs.map(\.id))
        try check(allIDs == specIDs, "CapabilityCatalog.specs must cover every CapabilityID")
        try check(CapabilityCatalog.specs.count == CapabilityID.allCases.count, "Duplicate CapabilitySpec IDs found")

        let manifest = CapabilityCatalog.capabilitiesManifest(authRequired: true)
        try check(manifest.ok, "Manifest ok must be true")
        try check(manifest.protocolVersion == CapabilityCatalog.protocolVersion, "Protocol version mismatch")
        try check(manifest.authRequired == true, "authRequired mismatch")
        try check(manifest.capabilities.count == CapabilityCatalog.specs.count, "Manifest capability count mismatch")

        let macTools = CapabilityCatalog.codexTools(for: .macChat)
        let macToolNames = Set(macTools.compactMap { $0["name"] as? String })
        try check(macToolNames.contains("emulator_status"), "macChat missing emulator_status")
        try check(macToolNames.contains("emulator_os_build_app"), "macChat missing emulator_os_build_app")
        try check(macToolNames.contains("emulator_apps_build"), "macChat missing emulator_apps_build")
        try check(macToolNames.contains("emulator_os_initfs_patch"), "macChat missing emulator_os_initfs_patch")
        try check(!macToolNames.contains("emulator_disk_reset"), "macChat must not expose emulator_disk_reset")
        try check(!macToolNames.contains("emulator_input_touch"), "macChat must not expose low-level emulator_input_touch")

        let builderTools = CapabilityCatalog.codexTools(for: .emulatorBuilder)
        let builderToolNames = Set(builderTools.compactMap { $0["name"] as? String })
        let expectedBuilder: Set<String> = [
            "emulator_status",
            "emulator_screenshot",
            "emulator_input_tap",
            "emulator_input_swipe",
            "emulator_input_home",
            "emulator_input_text",
            "emulator_input_key",
            "emulator_input_multitouch",
            "emulator_shm_stats",
            "emulator_ui_tree",
            "emulator_ui_tap",
            "emulator_ui_region_color",
            "app_api",
            "emulator_logs",
            "emulator_apps_list",
            "emulator_apps_launch",
        ]
        try check(builderToolNames == expectedBuilder, "Unexpected emulatorBuilder tools: \(builderToolNames)")
        for name in builderToolNames {
            try check(!name.hasPrefix("emulator_os_"), "emulatorBuilder must exclude os.* tool \(name)")
            try check(name != "emulator_disk_reset", "emulatorBuilder must exclude disk.reset")
        }

        // Verify .unifiedBuilder has BOTH user-app/preview tools AND OS-edit tools, but still excludes disk.reset.
        let unifiedTools = CapabilityCatalog.codexTools(for: .unifiedBuilder)
        let unifiedToolNames = Set(unifiedTools.compactMap { $0["name"] as? String })
        let requiredUnified: Set<String> = [
            "emulator_os_build_app",
            "emulator_apps_hotswap",
            "emulator_apps_rollback",
            "emulator_os_reset",
            "emulator_apps_build",
            "emulator_apps_install",
            "emulator_screenshot",
            "emulator_ui_tree",
            "emulator_ui_region_color",
        ]
        for req in requiredUnified {
            try check(unifiedToolNames.contains(req), "unifiedBuilder missing required tool \(req)")
        }
        try check(!unifiedToolNames.contains("emulator_disk_reset"), "unifiedBuilder must exclude emulator_disk_reset")
        try check(CapabilityCatalog.builderAudience(canModifyOS: true) == .unifiedBuilder, "builderAudience(canModifyOS: true) must be .unifiedBuilder")
        try check(CapabilityCatalog.builderAudience(canModifyOS: false) == .emulatorBuilder, "builderAudience(canModifyOS: false) must be .emulatorBuilder")

        // Verify schema JSON round-trips cleanly.
        for tool in macTools {
            let schema = tool["inputSchema"] as? [String: Any]
            try check(schema?["type"] as? String == "object", "Tool schema must be JSON object")
        }

        // Verify single target-agnostic `app_api` tool schema (no separate result/cancel tools or Preview naming).
        let appAPITools = macTools.filter { ($0["name"] as? String)?.contains("app_api") == true }
        try check(appAPITools.count == 1 && appAPITools[0]["name"] as? String == "app_api",
                  "Expected exactly one target-agnostic 'app_api' tool, got \(appAPITools.compactMap { $0["name"] as? String })")
        let appAPISchema = appAPITools[0]["inputSchema"] as? [String: Any]
        let appAPIProps = appAPISchema?["properties"] as? [String: Any]
        let actionProp = appAPIProps?["action"] as? [String: Any]
        try check((actionProp?["enum"] as? [String]) == ["discover", "call"], "app_api action enum must be [discover, call]")
        try check(appAPIProps?["id"] == nil && appAPIProps?["waitMs"] == nil, "app_api must not expose pending request IDs or polling knobs")
        try check(CapabilityCatalog.spec(for: .appApi).allowsPhysicalTarget, "app.api must allow physical phone targets")
        try check(!CapabilityCatalog.spec(for: .status).allowsPhysicalTarget, "emulator status must remain emulator-only")

        // Verify error rendering parity.
        let err = CapabilityError.forbidden("denied")
        try check(err.httpStatus == 403, "forbidden must map to 403")
        try check(err.httpJSON["errorCode"] as? String == "forbidden", "errorCode mismatch")
        let broken = CapabilityError.buildFailed("mismatched types")
        try check(broken.httpStatus == 422 && broken.code == "build_failed", "an app that does not build is not an internal error")
        let ai = err.aiToolPayload()
        try check(ai["success"] as? Bool == false, "aiToolPayload success must be false")
    }

    private final class FakePreviewAppAPITransport: AppAPITransport, @unchecked Sendable {
        let maxRequestBytes = AppAPIWire.maxPreviewPayloadBytes
        private let lock = NSLock()
        var ownerValid = true
        var discoverRaw = "ok 7 calculator value clear\n"
        var startRaw = "ok 11\n"
        var pollReplies: [String] = ["pending\n", "pending\n", "ok 3432\n"]
        var cancelledIDs: [UInt64] = []
        var startedCalls: [(UInt32, String, String)] = []
        var startDelayNs: UInt64 = 0
        var pollDelayNs: UInt64 = 0
        var onPoll: ((Int) -> Void)?
        private var pollIndex = 0

        func isOwnerValid() async -> Bool {
            lock.withLock { ownerValid }
        }

        func discover() async throws -> AppAPIDiscoverReply {
            let raw = lock.withLock { discoverRaw }
            return AppAPIWire.parseShmDiscover(raw)
        }

        func startCall(pid: UInt32, method: String, payloadWire: String) async throws -> AppAPICallStartReply {
            let (raw, delay) = lock.withLock { () -> (String, UInt64) in
                startedCalls.append((pid, method, payloadWire))
                return (startRaw, startDelayNs)
            }
            if delay > 0 {
                try? await Task.sleep(nanoseconds: delay)
            }
            return AppAPIWire.parseShmCall(raw)
        }

        func pollResult(id: UInt64) async throws -> AppAPIResultReply {
            let (idx, raw, hook, delay) = lock.withLock { () -> (Int, String, ((Int) -> Void)?, UInt64) in
                let i = pollIndex
                pollIndex += 1
                let r = i < pollReplies.count ? pollReplies[i] : (pollReplies.last ?? "pending\n")
                return (i, r, onPoll, pollDelayNs)
            }
            if delay > 0 {
                try? await Task.sleep(nanoseconds: delay)
            }
            hook?(idx)
            return AppAPIWire.parseShmResult(raw)
        }

        func cancel(id: UInt64) async {
            lock.withLock { cancelledIDs.append(id) }
        }

        func snapshotCancelled() -> [UInt64] {
            lock.withLock { cancelledIDs }
        }

        func snapshotStartedCount() -> Int {
            lock.withLock { startedCalls.count }
        }
    }

    private final class FakePhysicalPhoneAppAPITransport: AppAPITransport, @unchecked Sendable {
        let maxRequestBytes = AppAPIWire.maxPhonePayloadBytes
        private let lock = NSLock()
        var ownerValid = true
        var discoverJSON: [String: Any] = ["status": "ok", "pid": 9, "app": "chess", "methods": ["state", "move"]]
        var startJSON: [String: Any] = ["status": "ok", "id": 5]
        var pollJSONs: [[String: Any]] = [["status": "pending"], ["status": "ok", "payload": "6f6b"]]
        var cancelledIDs: [UInt64] = []
        var startedPayloads: [String] = []
        var startDelayNs: UInt64 = 0
        private var pollIndex = 0

        func isOwnerValid() async -> Bool {
            lock.withLock { ownerValid }
        }

        func discover() async throws -> AppAPIDiscoverReply {
            let obj = lock.withLock { discoverJSON }
            return AppAPIWire.parsePhoneDiscover(obj)
        }

        func startCall(pid: UInt32, method: String, payloadWire: String) async throws -> AppAPICallStartReply {
            let (obj, delay) = lock.withLock { () -> ([String: Any], UInt64) in
                startedPayloads.append(payloadWire)
                return (startJSON, startDelayNs)
            }
            if delay > 0 {
                try? await Task.sleep(nanoseconds: delay)
            }
            return AppAPIWire.parsePhoneCall(obj)
        }

        func pollResult(id: UInt64) async throws -> AppAPIResultReply {
            let obj = lock.withLock { () -> [String: Any] in
                let idx = pollIndex
                pollIndex += 1
                return idx < pollJSONs.count ? pollJSONs[idx] : (pollJSONs.last ?? ["status": "pending"])
            }
            return AppAPIWire.parsePhoneResult(obj)
        }

        func cancel(id: UInt64) async {
            lock.withLock { cancelledIDs.append(id) }
        }

        func snapshotCancelled() -> [UInt64] {
            lock.withLock { cancelledIDs }
        }
    }

    private static func testTargetAgnosticAppAPIExecutor() async throws {
        // 1. Preview VSHM path: discover + async call polling hides request IDs and pending states.
        let preview = FakePreviewAppAPITransport()
        let disc = try await AppAPIExecutor.execute(input: AppAPIInput(action: "discover"), transport: preview)
        try check(disc["ok"] as? Bool == true && disc["pid"] as? Int == 7 && disc["app"] as? String == "calculator"
                  && (disc["methods"] as? [String]) == ["value", "clear"], "Preview discover mismatch")
        try check(disc["transport"] == nil, "Preview transport details must stay invisible to the agent")

        let callRes = try await AppAPIExecutor.execute(
            input: AppAPIInput(action: "call", pid: 7, method: "value"),
            transport: preview,
            timeoutNs: 1_000_000_000,
            pollIntervalNs: 5_000_000
        )
        try check(callRes["ok"] as? Bool == true && callRes["status"] as? String == "ok"
                  && callRes["payloadHex"] as? String == "3432" && callRes["payloadText"] as? String == "42",
                  "Preview async call should resolve final decoded payload directly")
        try check(callRes["id"] == nil && callRes["transport"] == nil, "Agent must not see internal request IDs or transport")

        // Preview enforces 208-byte request bound (208 succeeds, 209 fails with 413).
        let previewMax = FakePreviewAppAPITransport()
        previewMax.pollReplies = ["ok -\n"]
        let ok208 = try await AppAPIExecutor.execute(
            input: AppAPIInput(action: "call", pid: 7, method: "echo", payloadText: String(repeating: "a", count: 208)),
            transport: previewMax
        )
        try check(ok208["ok"] as? Bool == true && ok208["bytes"] as? Int == 0, "208-byte Preview payload must succeed")
        var previewTooBig = false
        do {
            _ = try await AppAPIExecutor.execute(
                input: AppAPIInput(action: "call", pid: 7, method: "echo", payloadText: String(repeating: "a", count: 209)),
                transport: previewMax
            )
        } catch let err as CapabilityError {
            previewTooBig = (err.httpStatus == 413)
        }
        try check(previewTooBig, "209-byte Preview payload must fail with 413")

        // 2. Physical phone paired-Agent path: same schema, 1024-byte bound, binary + UTF-8 replies.
        let phone = FakePhysicalPhoneAppAPITransport()
        let phoneDisc = try await AppAPIExecutor.execute(input: AppAPIInput(action: "discover"), transport: phone)
        try check(phoneDisc["ok"] as? Bool == true && phoneDisc["pid"] as? Int == 9 && phoneDisc["app"] as? String == "chess"
                  && (phoneDisc["methods"] as? [String]) == ["state", "move"], "Physical phone discover mismatch")
        let phoneCall = try await AppAPIExecutor.execute(
            input: AppAPIInput(action: "call", pid: 9, method: "move", payloadText: String(repeating: "e", count: 1024)),
            transport: phone,
            timeoutNs: 1_000_000_000,
            pollIntervalNs: 5_000_000
        )
        try check(phoneCall["ok"] as? Bool == true && phoneCall["payloadText"] as? String == "ok" && phoneCall["id"] == nil,
                  "Physical phone 1024-byte call must resolve directly without exposing request ID")

        var phoneTooBig = false
        do {
            _ = try await AppAPIExecutor.execute(
                input: AppAPIInput(action: "call", pid: 9, method: "move", payloadText: String(repeating: "e", count: 1025)),
                transport: phone
            )
        } catch let err as CapabilityError {
            phoneTooBig = (err.httpStatus == 413)
        }
        try check(phoneTooBig, "1025-byte physical phone payload must fail with 413")

        // Non-UTF-8 binary reply omits payloadText while preserving payloadHex and byte length.
        let phoneBin = FakePhysicalPhoneAppAPITransport()
        phoneBin.pollJSONs = [["status": "ok", "payload": "fffe"]]
        let binRes = try await AppAPIExecutor.execute(
            input: AppAPIInput(action: "call", pid: 9, method: "state", payloadHex: "0A1B"),
            transport: phoneBin
        )
        try check(binRes["ok"] as? Bool == true && binRes["payloadHex"] as? String == "fffe"
                  && binRes["payloadText"] == nil && binRes["bytes"] as? Int == 2, "Binary reply decoding mismatch")

        // 3. Internal timeout automatically cancels the in-flight request ID.
        let slow = FakePreviewAppAPITransport()
        slow.startRaw = "ok 77\n"
        slow.pollReplies = ["pending\n"]
        let timedOut = try await AppAPIExecutor.execute(
            input: AppAPIInput(action: "call", pid: 7, method: "value"),
            transport: slow,
            timeoutNs: 40_000_000,
            pollIntervalNs: 10_000_000
        )
        try check(timedOut["ok"] as? Bool == false && timedOut["errorCode"] as? String == "timeout", "Timeout should return failed/timeout")
        try check(slow.cancelledIDs == [77], "Timed-out call must internally cancel request 77, got \(slow.cancelledIDs)")

        // 4. Request ownership loss (session rotation / disconnect) cancels and stops polling.
        let rotated = FakePreviewAppAPITransport()
        rotated.startRaw = "ok 88\n"
        rotated.pollReplies = ["pending\n"]
        rotated.onPoll = { idx in if idx == 0 { rotated.ownerValid = false } }
        let lostOwner = try await AppAPIExecutor.execute(
            input: AppAPIInput(action: "call", pid: 7, method: "value"),
            transport: rotated,
            timeoutNs: 1_000_000_000,
            pollIntervalNs: 5_000_000
        )
        try check(lostOwner["ok"] as? Bool == false && lostOwner["errorCode"] as? String == "disconnected", "Lost owner must return disconnected")
        try check(rotated.cancelledIDs == [88], "Lost owner must attempt internal cancel of request 88")

        // 5. Swift Task cancellation cancels the in-flight request internally.
        let cancelTransport = FakePhysicalPhoneAppAPITransport()
        cancelTransport.startJSON = ["status": "ok", "id": 99]
        cancelTransport.pollJSONs = [["status": "pending"]]
        let inFlight = Task { () -> [String: Any] in
            (try? await AppAPIExecutor.execute(
                input: AppAPIInput(action: "call", pid: 9, method: "state"),
                transport: cancelTransport,
                timeoutNs: 5_000_000_000,
                pollIntervalNs: 20_000_000
            )) ?? [:]
        }
        try? await Task.sleep(nanoseconds: 45_000_000)
        inFlight.cancel()
        let cancelledOut = await inFlight.value
        try check(cancelledOut["ok"] as? Bool == false && cancelledOut["errorCode"] as? String == "cancelled", "Cancelled task must return cancelled")
        try check(cancelTransport.cancelledIDs == [99], "Cancelled task must internally cancel request 99")

        // 6. Late startCall completion after expiry or cancellation must auto-cancel the late request ID.
        let lateExpiry = FakePreviewAppAPITransport()
        lateExpiry.startRaw = "ok 555\n"
        lateExpiry.startDelayNs = 110_000_000
        let tStartExp = DispatchTime.now().uptimeNanoseconds
        let lateExpRes = try await AppAPIExecutor.execute(
            input: AppAPIInput(action: "call", pid: 7, method: "value"),
            transport: lateExpiry,
            timeoutNs: 30_000_000,
            pollIntervalNs: 10_000_000
        )
        let expElapsedMs = Double(DispatchTime.now().uptimeNanoseconds &- tStartExp) / 1_000_000.0
        try check(lateExpRes["ok"] as? Bool == false && lateExpRes["errorCode"] as? String == "timeout",
                  "Slow startCall past deadline must return timeout")
        try check(expElapsedMs < 95.0, "Expired startCall must not block until slow reply returns, elapsed=\(expElapsedMs)ms")
        try? await Task.sleep(nanoseconds: 140_000_000)
        try check(lateExpiry.snapshotCancelled() == [555],
                  "Late startCall reply after expiry must automatically cancel request 555, got \(lateExpiry.snapshotCancelled())")

        let lateCancel = FakePhysicalPhoneAppAPITransport()
        lateCancel.startJSON = ["status": "ok", "id": 556]
        lateCancel.startDelayNs = 110_000_000
        let cancelStartTask = Task { () -> [String: Any] in
            (try? await AppAPIExecutor.execute(
                input: AppAPIInput(action: "call", pid: 9, method: "state"),
                transport: lateCancel,
                timeoutNs: 5_000_000_000,
                pollIntervalNs: 10_000_000
            )) ?? [:]
        }
        try? await Task.sleep(nanoseconds: 25_000_000)
        cancelStartTask.cancel()
        let lateCancelRes = await cancelStartTask.value
        try check(lateCancelRes["ok"] as? Bool == false && lateCancelRes["errorCode"] as? String == "cancelled",
                  "Cancelled startCall must return cancelled immediately")
        try? await Task.sleep(nanoseconds: 140_000_000)
        try check(lateCancel.snapshotCancelled() == [556],
                  "Late startCall reply after cancellation must automatically cancel request 556, got \(lateCancel.snapshotCancelled())")

        // 7. Slow pollResult past deadline must exit promptly and cancel the pending request ID.
        let slowPoll = FakePreviewAppAPITransport()
        slowPoll.startRaw = "ok 557\n"
        slowPoll.pollReplies = ["pending\n"]
        slowPoll.pollDelayNs = 400_000_000
        let tPoll0 = DispatchTime.now().uptimeNanoseconds
        let slowPollRes = try await AppAPIExecutor.execute(
            input: AppAPIInput(action: "call", pid: 7, method: "value"),
            transport: slowPoll,
            timeoutNs: 35_000_000,
            pollIntervalNs: 10_000_000
        )
        let slowPollMs = Double(DispatchTime.now().uptimeNanoseconds &- tPoll0) / 1_000_000.0
        try check(slowPollRes["ok"] as? Bool == false && slowPollRes["errorCode"] as? String == "timeout",
                  "Slow pollResult past deadline must return timeout")
        try check(slowPollMs < 200.0, "Slow pollResult must not overshoot deadline, elapsed=\(slowPollMs)ms")
        try check(slowPoll.snapshotCancelled() == [557], "Timed-out slow pollResult must cancel request 557")

        // 8. Already-expired deadline before startCall must never start a request.
        let preExpired = FakePreviewAppAPITransport()
        let pastDeadline = DispatchTime.now().uptimeNanoseconds &- 1_000_000
        let preExpRes = try await AppAPIExecutor.execute(
            input: AppAPIInput(action: "call", pid: 7, method: "value"),
            transport: preExpired,
            deadlineUptimeNs: pastDeadline
        )
        try check(preExpRes["ok"] as? Bool == false && preExpRes["errorCode"] as? String == "timeout",
                  "Pre-expired call must return timeout")
        try check(preExpired.snapshotStartedCount() == 0, "Pre-expired call must never start a device request")

        // 9. Invalid action, invalid method, mutually exclusive payloads, and extra discover args fail closed.
        for bad in [
            AppAPIInput(action: "result"),
            AppAPIInput(action: "cancel"),
            AppAPIInput(action: "discover", pid: 7),
            AppAPIInput(action: "call", pid: 0, method: "value"),
            AppAPIInput(action: "call", pid: 7, method: "bad method"),
            AppAPIInput(action: "call", pid: 7, method: "value", payloadText: "a", payloadHex: "61"),
            AppAPIInput(action: "call", pid: 7, method: "value", payloadHex: "abc"),
            AppAPIInput(action: "call", pid: 7, method: "value", payloadHex: "zz"),
        ] {
            var threw = false
            do {
                _ = try await AppAPIExecutor.execute(input: bad, transport: phone)
            } catch { threw = true }
            try check(threw, "Invalid app_api input must throw: \(bad)")
        }
    }

    // MARK: - 2. Path Validator

    private static func testPathValidator() throws {
        let root = try makeTempDir(tag: "pathval")
        defer { try? FileManager.default.removeItem(at: root) }

        let support = root.appendingPathComponent("support", isDirectory: true)
        let activeWS = support.appendingPathComponent("phones/emu_key/workspace", isDirectory: true)
        let otherPhoneWS = support.appendingPathComponent("phones/phys_key/workspace", isDirectory: true)
        let macBuildsWS = support.appendingPathComponent("mac-builds/demo", isDirectory: true)
        try FileManager.default.createDirectory(at: activeWS, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: otherPhoneWS, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: macBuildsWS, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: support.appendingPathComponent("emulator", isDirectory: true), withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: support.appendingPathComponent("Codex", isDirectory: true), withIntermediateDirectories: true)

        let pairingKeys = support.appendingPathComponent("pairing-keys.json")
        try Data("{}".utf8).write(to: pairingKeys)
        let emuSecret = support.appendingPathComponent("emulator/secret.json")
        try Data("{}".utf8).write(to: emuSecret)
        let codexSecret = support.appendingPathComponent("Codex/auth.json")
        try Data("{}".utf8).write(to: codexSecret)
        let siblingFile = otherPhoneWS.appendingPathComponent("secret.txt")
        try Data("secret".utf8).write(to: siblingFile)

        let ctx = CapabilityPathValidator.Context(
            supportDirectory: support,
            activeWorkspace: activeWS,
            activePhoneKey: "emu_key"
        )

        // The check of an app written on this Mac (MacAppBuild.run) names no phone and no workspace. The folder a
        // chat builds in passes it, whichever chat: the app's own mac-builds (AgentIsolation.macBuildsDirectory),
        // which is also where a device's own chat builds (MacChat.forDevice). A folder inside the device's own
        // folder, where such a chat once built, is refused.
        let macCheck = CapabilityPathValidator.Context(supportDirectory: support, activeWorkspace: nil, activePhoneKey: nil)
        let chatBuild = AgentIsolation.macBuildsDirectory(support: support).appendingPathComponent("pixelstudio-440c75", isDirectory: true)
        let inPhone = support.appendingPathComponent("phones/emu_key/mac-builds/pixelstudio-440c75", isDirectory: true)
        try FileManager.default.createDirectory(at: chatBuild, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: inPhone, withIntermediateDirectories: true)
        let passed = try CapabilityPathValidator.validateWorkspacePath(chatBuild.path, context: macCheck)
        try check(passed.lastPathComponent == "pixelstudio-440c75", "a build folder in the app's mac-builds passes the Mac's check")
        var refusedInPhone = ""
        do { _ = try CapabilityPathValidator.validateWorkspacePath(inPhone.path, context: macCheck) } catch { refusedInPhone = error.localizedDescription }
        try check(refusedInPhone.contains("paired phone directories"), "a build folder inside a phone's folder is refused, got '\(refusedInPhone)'")

        // Valid app names vs invalid.
        try check(CapabilityPathValidator.validateAppName("hello_1-a") == "hello_1-a", "Valid app name rejected")
        for bad in ["", "too_long_app_name", "BadCase", "../evil", "a/b", ".", ".."] {
            var threw = false
            do { _ = try CapabilityPathValidator.validateAppName(bad) } catch { threw = true }
            try check(threw, "Expected validateAppName to reject '\(bad)'")
        }

        // macOS /tmp -> /private/tmp & /var/folders -> /private/var/folders must work.
        let tmpName = "vcap-\(UUID().uuidString).bin"
        let slashTmpFile = URL(fileURLWithPath: "/tmp/\(tmpName)")
        try Data([1, 2, 3, 4]).write(to: slashTmpFile)
        defer { try? FileManager.default.removeItem(at: slashTmpFile) }
        let validatedTmp = try CapabilityPathValidator.validateReadableFile(at: slashTmpFile.path, maxBytes: 1024, context: ctx)
        try check(validatedTmp.path == "/private/tmp/\(tmpName)", "Expected canonical /private/tmp path, got \(validatedTmp.path)")

        let varFile = FileManager.default.temporaryDirectory.appendingPathComponent("vcap-\(UUID().uuidString).bin")
        try Data([5, 6]).write(to: varFile)
        defer { try? FileManager.default.removeItem(at: varFile) }
        let validatedVar = try CapabilityPathValidator.validateReadableFile(at: varFile.path, maxBytes: 1024, context: ctx)
        try check(FileManager.default.fileExists(atPath: validatedVar.path), "Validated /var/folders file must exist")

        // Reject leaf symlinks.
        let symlinkFile = root.appendingPathComponent("link.bin")
        try FileManager.default.createSymbolicLink(at: symlinkFile, withDestinationURL: varFile)
        var threwLink = false
        do { _ = try CapabilityPathValidator.validateReadableFile(at: symlinkFile.path, maxBytes: 1024, context: ctx) } catch { threwLink = true }
        try check(threwLink, "Leaf symlink must be rejected")

        // Reject .., NUL, and relative paths.
        for badPath in ["/tmp/../etc/passwd", "/tmp/bad\0name", "relative/path.bin"] {
            var threw = false
            do { _ = try CapabilityPathValidator.validateReadableFile(at: badPath, maxBytes: 1024, context: ctx) } catch { threw = true }
            try check(threw, "Expected validateReadableFile to reject '\(badPath)'")
        }

        // Reject sensitive paths (including case-variant ~/.SSH).
        let home = NSHomeDirectory()
        for sensitive in [
            "/System/Library/CoreServices/SystemVersion.plist",
            home + "/.ssh/id_rsa",
            home + "/.SSH/id_rsa",
            home + "/Library/Keychains/login.keychain-db",
            pairingKeys.path,
            emuSecret.path,
            codexSecret.path,
            siblingFile.path,
        ] {
            var threw = false
            do { _ = try CapabilityPathValidator.validateReadableFile(at: sensitive, maxBytes: 1024 * 1024, context: ctx) } catch { threw = true }
            try check(threw, "Sensitive path must be rejected: \(sensitive)")
        }

        // Screenshot output restrictions & O_EXCL conflict.
        let allowedShot = FileManager.default.temporaryDirectory.appendingPathComponent("vcap-shot-\(UUID().uuidString).png")
        defer { try? FileManager.default.removeItem(at: allowedShot) }
        let writtenShot = try CapabilityPathValidator.writeScreenshotPNG(Data([0x89, 0x50, 0x4E, 0x47]), to: allowedShot, context: ctx)
        try check(writtenShot.path.hasPrefix("/private/"), "Screenshot path must canonicalize under /private/, got \(writtenShot.path)")
        var threwOverwrite = false
        do { _ = try CapabilityPathValidator.writeScreenshotPNG(Data([1]), to: allowedShot, context: ctx) } catch { threwOverwrite = true }
        try check(threwOverwrite, "Screenshot overwrite must be rejected")

        let wsShot = activeWS.appendingPathComponent("screenshots/ws-shot-\(UUID().uuidString).png")
        defer { try? FileManager.default.removeItem(at: wsShot) }
        let writtenWSShot = try CapabilityPathValidator.writeScreenshotPNG(Data([0x89, 0x50, 0x4E, 0x47]), to: wsShot, context: ctx)
        try check(FileManager.default.fileExists(atPath: writtenWSShot.path), "Workspace screenshot must be created")

        for outsideShot in [
            URL(fileURLWithPath: "/tmp/violet-cap-outside-\(UUID().uuidString).png"),
            URL(fileURLWithPath: NSHomeDirectory()).appendingPathComponent("violet-cap-outside-\(UUID().uuidString).png"),
        ] {
            var threwOutside = false
            do { _ = try CapabilityPathValidator.writeScreenshotPNG(Data([1]), to: outsideShot, context: ctx) } catch { threwOutside = true }
            try check(threwOutside, "Screenshot outside allowed directories must be rejected: \(outsideShot.path)")
        }

        // A caller that reads only its own folder (the typed chat): its screenshots are saved there, whatever path
        // it asked for, and nobody else's context allows that folder.
        let ownShots = root.appendingPathComponent("mac-chat/screenshots", isDirectory: true)
        try FileManager.default.createDirectory(at: ownShots, withIntermediateDirectories: true)
        for asked: [String: Any] in [[:], ["outputPath": "/tmp/elsewhere.png", "format": "png"], ["outputPath": NSHomeDirectory() + "/Desktop/x.png"]] {
            let args = CapabilityCoordinator.screenshotArguments(asked, saveIn: ownShots)
            let path = args["outputPath"] as? String ?? ""
            try check(URL(fileURLWithPath: path).deletingLastPathComponent().path == ownShots.path && path.hasSuffix(".png")
                      && args["format"] as? String == "json", "A chat's screenshot goes to its own folder, got \(path)")
        }
        let kept = CapabilityCoordinator.screenshotArguments(["outputPath": "/tmp/asked.png", "format": "png"], saveIn: nil)
        try check(kept["outputPath"] as? String == "/tmp/asked.png" && kept["format"] as? String == "png", "Other callers keep the path they asked for")
        let byDefault = CapabilityCoordinator.screenshotArguments([:], saveIn: nil)
        try check((byDefault["outputPath"] as? String ?? "").contains("violet-emu-shot-") && byDefault["format"] as? String == "json",
                  "Other callers keep the temporary folder by default")
        let ownCtx = CapabilityPathValidator.Context(supportDirectory: ctx.supportDirectory, activeWorkspace: ctx.activeWorkspace,
                                                     activePhoneKey: ctx.activePhoneKey, screenshotDirectory: ownShots)
        let ownShot = URL(fileURLWithPath: CapabilityCoordinator.screenshotArguments([:], saveIn: ownShots)["outputPath"] as! String)
        let writtenOwn = try CapabilityPathValidator.writeScreenshotPNG(Data([0x89, 0x50, 0x4E, 0x47]), to: ownShot, context: ownCtx)
        try check(FileManager.default.fileExists(atPath: writtenOwn.path), "The chat's own screenshot must be created")

        // A paired phone's own typed chat: its screenshots folder lies in that phone's folder, while the tools act
        // for Preview's phone (or, with Preview off, for none). The folder is the chat's own either way.
        let pairedChat = support.appendingPathComponent("phones/phys_key/typed-chat", isDirectory: true)
        let pairedShots = pairedChat.appendingPathComponent("screenshots", isDirectory: true)
        try FileManager.default.createDirectory(at: pairedShots, withIntermediateDirectories: true)
        for activeKey in ["emu_key", nil] {
            let paired = CapabilityExecutionContext(caller: .macChat, supportDirectory: support, activeWorkspace: activeKey == nil ? nil : activeWS,
                                                    activePhoneKey: activeKey, screenshotDirectory: pairedShots,
                                                    ownFolders: [pairedChat.appendingPathComponent("attachments"), pairedChat.appendingPathComponent("scratch")])
            let shot = URL(fileURLWithPath: CapabilityCoordinator.screenshotArguments([:], saveIn: pairedShots)["outputPath"] as! String)
            let saved = try CapabilityPathValidator.writeScreenshotPNG(Data([0x89, 0x50, 0x4E, 0x47]), to: shot, context: paired.pathValidatorContext)
            try check(FileManager.default.fileExists(atPath: saved.path), "A paired phone's chat saves its screenshot (Preview's phone: \(activeKey ?? "none"))")
            // (and the other phone's folder stays closed to a path it names itself)
            var refused = false
            do { _ = try CapabilityPathValidator.writeScreenshotPNG(Data([1]), to: otherPhoneWS.appendingPathComponent("screenshots/x.png"), context: paired.pathValidatorContext) } catch { refused = true }
            try check(refused, "Another folder of the paired phone is still refused for a screenshot")
        }

        // The chat names files to the tools by path, and the app reads them with its own rights: only a file in
        // the chat's own folders, in the source it works on or in a workspace where the app builds is read.
        let chatFolder = support.appendingPathComponent("mac-chat", isDirectory: true)
        let checkout = root.appendingPathComponent("VioletOS", isDirectory: true)
        let outsideDocs = root.appendingPathComponent("home/Documents", isDirectory: true)
        for folder in [chatFolder.appendingPathComponent("attachments"), chatFolder.appendingPathComponent("scratch"),
                       checkout.appendingPathComponent("build"), outsideDocs, pairedChat.appendingPathComponent("scratch")] {
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        }
        func file(_ url: URL) throws -> URL { try Data("x".utf8).write(to: url); return url }
        let savedChat = try file(chatFolder.appendingPathComponent("current-chat.json"))
        let taxes = try file(outsideDocs.appendingPathComponent("taxes.pdf"))
        let added = try file(chatFolder.appendingPathComponent("attachments/Report.pdf"))
        let scratched = try file(chatFolder.appendingPathComponent("scratch/note.txt"))
        let built = try file(checkout.appendingPathComponent("build/home"))
        let builtApp = try file(activeWS.appendingPathComponent("app.bin"))
        let builtMac = try file(macBuildsWS.appendingPathComponent("main.py"))
        let chat = CapabilityExecutionContext(caller: .macChat, supportDirectory: support, activeWorkspace: activeWS, localRepo: checkout,
                                              activePhoneKey: "emu_key", screenshotDirectory: ownShots,
                                              ownFolders: [checkout, chatFolder.appendingPathComponent("attachments"), chatFolder.appendingPathComponent("scratch")])
        func reads(_ path: String, _ context: CapabilityExecutionContext) -> String {
            do { _ = try CapabilityPathValidator.readValidatedFile(at: path, maxBytes: 1024 * 1024, context: context.pathValidatorContext, label: "sourcePath"); return "read" }
            catch { return error.localizedDescription }
        }
        for own in [added, scratched, built, builtApp, builtMac, writtenOwn] {
            try check(reads(own.path, chat) == "read", "The chat's own file is read: \(own.path) (\(reads(own.path, chat)))")
        }
        let linkToTaxes = chatFolder.appendingPathComponent("scratch/link.pdf"), folderLink = chatFolder.appendingPathComponent("scratch/docs")
        try FileManager.default.createSymbolicLink(at: linkToTaxes, withDestinationURL: taxes)
        try FileManager.default.createSymbolicLink(at: folderLink, withDestinationURL: outsideDocs)
        let outside = [taxes.path, NSHomeDirectory() + "/.zshrc", NSHomeDirectory() + "/Documents", savedChat.path,
                       support.appendingPathComponent("phones/phys_key/typed-chat/current-chat.json").path,
                       linkToTaxes.path, folderLink.appendingPathComponent("taxes.pdf").path, slashTmpFile.path, varFile.path,
                       pairingKeys.path, codexSecret.path, siblingFile.path, "/etc/hosts"]
        _ = try file(support.appendingPathComponent("phones/phys_key/typed-chat/current-chat.json"))
        for path in outside {
            try check(reads(path, chat) != "read", "A file outside the chat's folders is not read for it: \(path)")
        }
        // (nothing is learned of what lies outside: a file that is there and one that is not are refused alike)
        try check(reads(taxes.path, chat) == reads(outsideDocs.appendingPathComponent("not-there.pdf").path, chat), "A refusal does not say whether the file exists")
        // a chat with no folders named (the spoken one) still reads what the app built for it, and nothing else
        let spoken = CapabilityExecutionContext(caller: .macChat, supportDirectory: support, activeWorkspace: activeWS, localRepo: checkout, activePhoneKey: "emu_key")
        try check(reads(built.path, spoken) == "read" && reads(builtApp.path, spoken) == "read" && reads(taxes.path, spoken) != "read"
                  && reads(added.path, spoken) != "read", "A chat with no folders of its own reads only what was built")
        // a paired phone's chat: a temporary file in its own scratch folder, while the tools act for Preview's phone
        let pairedNote = try file(pairedChat.appendingPathComponent("scratch/app.bin"))
        let pairedContext = CapabilityExecutionContext(caller: .macChat, supportDirectory: support, activeWorkspace: activeWS, activePhoneKey: "emu_key",
                                                       screenshotDirectory: pairedShots, ownFolders: [pairedChat.appendingPathComponent("scratch")])
        try check(reads(pairedNote.path, pairedContext) == "read", "A paired phone's chat reads its own scratch file: \(reads(pairedNote.path, pairedContext))")
        try check(reads(support.appendingPathComponent("phones/phys_key/typed-chat/current-chat.json").path, pairedContext) != "read", "and not its saved words")
        // a developer's checkout with the app's own folder inside it: the checkout does not open that folder
        let nestedSupport = checkout.appendingPathComponent("build/support", isDirectory: true)
        try FileManager.default.createDirectory(at: nestedSupport.appendingPathComponent("mac-chat/attachments"), withIntermediateDirectories: true)
        let nestedSaved = try file(nestedSupport.appendingPathComponent("mac-chat/current-chat.json"))
        let nestedAdded = try file(nestedSupport.appendingPathComponent("mac-chat/attachments/a.txt"))
        let nested = CapabilityExecutionContext(caller: .macChat, supportDirectory: nestedSupport, localRepo: checkout,
                                                ownFolders: [checkout, nestedSupport.appendingPathComponent("mac-chat/attachments")])
        try check(reads(built.path, nested) == "read" && reads(nestedAdded.path, nested) == "read" && reads(nestedSaved.path, nested) != "read",
                  "The app's folder inside the source stays closed to the tools too")
        // the app itself and the builder are as they were
        let app = CapabilityExecutionContext(caller: .ui, supportDirectory: support, activeWorkspace: activeWS, activePhoneKey: "emu_key")
        try check(reads(slashTmpFile.path, app) == "read" && app.readRoots == nil
                  && CapabilityExecutionContext(caller: .unifiedBuilder, supportDirectory: support).readRoots == nil, "Other callers read as before")

        // Workspace validation.
        _ = try CapabilityPathValidator.validateWorkspacePath(activeWS.path, context: ctx)
        _ = try CapabilityPathValidator.validateWorkspacePath(macBuildsWS.path, context: ctx)
        for badWS in [otherPhoneWS.path, root.path, "/tmp"] {
            var threw = false
            do { _ = try CapabilityPathValidator.validateWorkspacePath(badWS, context: ctx) } catch { threw = true }
            try check(threw, "Arbitrary workspacePath must be rejected: \(badWS)")
        }
    }

    // MARK: - 3. Live EmulatorControlServer & Concurrent 32-Client Stress

    private final class MockBackend: CapabilityControlBackend, @unchecked Sendable {
        let supportDirectory: URL
        var socketPath: String? { EmulatorControlServer.shared.socketPath }
        let imageWidth = 720
        let imageHeight = 1600

        private let lock = NSLock()
        var builtArtifactPath: String
        var inBuildCount = 0
        var inLifecycleCount = 0
        var inInputCount = 0
        var maxConcurrentBuild = 0
        var maxConcurrentLifecycle = 0
        var maxConcurrentInput = 0
        var overlapBuildAndLifecycle = false
        var patchedAppsFromBuild: [String] = []
        var lastAppAPITargetIsEmulator: Bool?
        var lastAppAPIPhoneKey: String?
        var lastAppAPISession: AppAPISessionBinding?
        var appAPIExecuteCount = 0
        var livePreviewSessionID: UInt32 = 101
        var livePhysicalSession: (phoneKey: String, epoch: UInt64)? = ("phys-key-1", 1)
        var slowInputDelayNs: UInt64 = 5_000_000
        var slowBuildDelayNs: UInt64 = 40_000_000
        var slowLifecycleDelayNs: UInt64 = 40_000_000

        init(supportDirectory: URL, builtArtifactPath: String) {
            self.supportDirectory = supportDirectory
            self.builtArtifactPath = builtArtifactPath
        }

        func acquireInstanceLock() throws -> Bool { true }

        func statusSnapshot() async throws -> CapabilityStatusSnapshot {
            let osData = Data("{\"layer\":\"stock\",\"overrideActive\":false}".utf8)
            return CapabilityStatusSnapshot(
                pid: getpid(),
                supportDir: supportDirectory.path,
                socketPath: socketPath ?? "",
                state: "running",
                on: true,
                running: true,
                ramAttached: true,
                emulatorPaired: true,
                emulatorOnline: true,
                physicalPhonePaired: false,
                repoPath: nil,
                osJSON: osData,
                glass: CapabilityGlassSnapshot(running: false, ready: false, port: 0, baseURL: nil, pid: nil)
            )
        }

        func osStatusJSON() async throws -> Data {
            Data("{\"layer\":\"stock\",\"overrideActive\":false}".utf8)
        }

        func captureScreenshotPNG(source: String) async throws -> Data {
            Data([0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A])
        }

        func readLogs(source: String, tail: Int) async throws -> CapabilityLogsSnapshot {
            CapabilityLogsSnapshot(source: source, path: "/tmp/mock.log", tail: tail, lines: ["ok"], text: "ok\n")
        }

        func listInitfs(base: String) async throws -> CapabilityInitfsSnapshot {
            CapabilityInitfsSnapshot(path: "/tmp/initfs.cpio", entries: [
                CapabilityInitfsEntry(path: "apps/home", size: 100, mode: 0o100755, isDirectory: false, isExecutable: true)
            ])
        }

        func listApps() async throws -> CapabilityAppsSnapshot {
            CapabilityAppsSnapshot(online: true, freeBytes: 1024 * 1024, pythonInstalled: true, apps: [], initfsApps: [])
        }

        func glassStatus() async throws -> CapabilityGlassSnapshot {
            CapabilityGlassSnapshot(running: false, ready: false, port: 0, baseURL: nil, pid: nil)
        }

        func execute(
            capability: CapabilityID,
            argumentsData: Data,
            context: CapabilityExecutionContext
        ) async throws -> CapabilityResponsePayload {
            switch capability {
            case .osBuildApp:
                let input = try JSONDecoder().decode(OSBuildAppInput.self, from: argumentsData)
                let delay: UInt64
                lock.lock()
                inBuildCount += 1
                maxConcurrentBuild = max(maxConcurrentBuild, inBuildCount)
                if inLifecycleCount > 0 { overlapBuildAndLifecycle = true }
                delay = slowBuildDelayNs
                let artifact = builtArtifactPath
                lock.unlock()

                try? await Task.sleep(nanoseconds: delay)

                lock.lock()
                inBuildCount -= 1
                lock.unlock()

                let out: [String: Any] = [
                    "ok": true,
                    "name": input.name,
                    "arch": input.arch,
                    "path": artifact,
                    "bytes": 4,
                    "seconds": 0.05,
                ]
                return .json(try JSONSerialization.data(withJSONObject: out, options: [.sortedKeys]))

            case .osInitfsPatch:
                let input = try JSONDecoder().decode(PatchInitfsInput.self, from: argumentsData)
                let delay: UInt64
                lock.lock()
                inLifecycleCount += 1
                maxConcurrentLifecycle = max(maxConcurrentLifecycle, inLifecycleCount)
                if inBuildCount > 0 { overlapBuildAndLifecycle = true }
                for item in input.set {
                    patchedAppsFromBuild.append(item.path)
                }
                delay = slowLifecycleDelayNs
                lock.unlock()

                try? await Task.sleep(nanoseconds: delay)

                lock.lock()
                inLifecycleCount -= 1
                lock.unlock()
                return .json(Data("{\"ok\":true,\"entryCount\":1,\"byteCount\":1024,\"rebooted\":true}".utf8))

            case .osReset, .start, .stop, .reboot, .hardReset:
                let delay: UInt64
                lock.lock()
                inLifecycleCount += 1
                maxConcurrentLifecycle = max(maxConcurrentLifecycle, inLifecycleCount)
                delay = slowLifecycleDelayNs
                lock.unlock()

                try? await Task.sleep(nanoseconds: delay)

                lock.lock()
                inLifecycleCount -= 1
                lock.unlock()
                return .json(Data("{\"ok\":true,\"rebooted\":false}".utf8))

            case .inputTap, .powerKey, .powerWake, .inputHome:
                let delay: UInt64 = lock.withLock {
                    inInputCount += 1
                    maxConcurrentInput = max(maxConcurrentInput, inInputCount)
                    return slowInputDelayNs
                }

                try? await Task.sleep(nanoseconds: delay)

                lock.withLock {
                    inInputCount -= 1
                }
                return .json(Data("{\"ok\":true}".utf8))

            case .appApi:
                let input = try JSONDecoder().decode(AppAPIInput.self, from: argumentsData)
                let (livePrev, livePhys) = lock.withLock { () -> (UInt32, (String, UInt64)?) in
                    appAPIExecuteCount += 1
                    lastAppAPITargetIsEmulator = context.isEmulatorTarget
                    lastAppAPIPhoneKey = context.activePhoneKey
                    lastAppAPISession = context.appAPISession
                    return (livePreviewSessionID, livePhysicalSession)
                }
                if let binding = context.appAPISession {
                    switch binding {
                    case let .unavailable(code):
                        return .json(try JSONSerialization.data(
                            withJSONObject: ["ok": false, "status": "failed", "errorCode": code],
                            options: [.sortedKeys]
                        ))
                    case let .preview(sessionID):
                        if sessionID != livePrev {
                            return .json(Data("{\"errorCode\":\"disconnected\",\"ok\":false,\"status\":\"failed\"}".utf8))
                        }
                    case let .physical(phoneKey, epoch):
                        if livePhys?.0 != phoneKey || livePhys?.1 != epoch {
                            return .json(Data("{\"errorCode\":\"disconnected\",\"ok\":false,\"status\":\"failed\"}".utf8))
                        }
                    }
                }
                let transport: any AppAPITransport = context.isEmulatorTarget
                    ? FakePreviewAppAPITransport()
                    : FakePhysicalPhoneAppAPITransport()
                let out = try await AppAPIExecutor.execute(
                    input: input,
                    transport: transport,
                    timeoutNs: 1_000_000_000,
                    pollIntervalNs: 2_000_000,
                    deadlineUptimeNs: context.appAPIDeadlineUptimeNs
                )
                return .json(try JSONSerialization.data(withJSONObject: out, options: [.sortedKeys]))

            default:
                return .json(Data("{\"ok\":true}".utf8))
            }
        }
    }

    // Drive the production file reader and transaction with a command sink, no running guest.
    private static func testPreviewBundleInstall() throws {
        let root = try makeTempDir(tag: "bundle")
        defer { try? FileManager.default.removeItem(at: root) }
        let context = CapabilityPathValidator.Context(supportDirectory: root.appendingPathComponent("support"))
        let url = root.appendingPathComponent("test.vbdl")
        let input = AppInstallInput(name: "test", bundlePath: url.path)
        let bytes = try EmulatorVBDL1.packSingleApp(name: "test", binaryData: Data("#!/bin/python3\n".utf8))
        try bytes.write(to: url)

        func open(_ request: AppInstallInput, streaming: Bool = true) throws -> PreviewInstallPayload {
            guard let opened = try request.openPreviewBundle(context: context, streaming: streaming) else {
                throw Failure(message: "Missing bundle")
            }
            return opened.payload
        }
        func rejected(_ request: AppInstallInput, streaming: Bool = true) -> Bool {
            do { _ = try open(request, streaming: streaming); return false } catch { return true }
        }
        func result(_ status: Int32 = 0) -> ShmCmdResult {
            ShmCmdResult(ok: status == 0, status: status, arg0: 0, arg1: 0, guestTimestampNs: 0,
                         data: Data(), roundTripUs: 0)
        }
        typealias Ring = EmulatorShmRing
        let legacy = try open(input, streaming: false)
        guard case .bytes(let original) = legacy else { throw Failure(message: "Missing legacy fallback") }
        try check(original == bytes, "Legacy fallback must preserve bytes")
        var wrong = input
        wrong.bundleSHA256 = Data(count: 32)
        try check(rejected(wrong), "Reject a changed UI build")
        wrong = input
        wrong.binaryPath = url.path
        try check(rejected(wrong), "Reject a separate binary identity for a bundle")
        let link = root.appendingPathComponent("link")
        try FileManager.default.createSymbolicLink(at: link, withDestinationURL: url)
        try check(rejected(AppInstallInput(name: "test", bundlePath: link.path)), "Preserve path validation")

        // Replace the directory entry after validation. Only the original descriptor may be read.
        let pinned = try open(input)
        try Data(repeating: 0, count: bytes.count).write(to: url, options: .atomic)
        try check(rejected(input), "Reject invalid VBDL magic")
        var received = Data()
        var receipt = Data()
        let success = pinned.install(name: "test", title: nil, rawELF: false, replace: true) { op, _, _, data, chunk in
            if let chunk { received.append(chunk) }
            if op == Ring.cmdInstallCommit { receipt = data }
            return result()
        }
        try check(success.ok && received == bytes && receipt == Data(SHA256.hash(data: bytes)), "Pinned file and commit SHA")

        for status: Int32 in [-28, -16] {
            let problem = status == -28 ? "insufficient contiguous storage" : "install already in progress"
            let reply = ShmCmdResult(ok: false, status: status, arg0: 0, arg1: 0, guestTimestampNs: 0,
                                     data: try JSONSerialization.data(withJSONObject: ["error": problem]), roundTripUs: 0)
            let diagnostic = PreviewAppStoreInventory.diagnoseInstallFailure(
                name: "test", payloadBytes: bytes.count, result: reply, installedInventory: nil)
            try check(diagnostic.isConflict && diagnostic.message.contains(problem),
                      "Preserve guest preflight errors without an inventory query")
        }

        for mode in ["busy", "cancel", "cancelLast", "reject", "truncate", "rewrite", "grow"] {
            try bytes.write(to: url)
            let source = try open(input)
            let writer = try FileHandle(forWritingTo: url)
            defer { try? writer.close() }
            if mode == "truncate" { try writer.truncate(atOffset: 100) }
            if mode == "rewrite" { try writer.seek(toOffset: 65536); try writer.write(contentsOf: Data([0])) }
            if mode == "grow" { try writer.truncate(atOffset: UInt64(bytes.count + 1)) }
            var sent: [UInt16] = []
            var cancelled = false
            let res = source.install(name: "test", title: nil, rawELF: false, replace: true,
                                     cancelled: { cancelled }, progress: { count in
                cancelled = mode == "cancel" || (mode == "cancelLast" && count == bytes.count)
            }) {
                op, _, _, _, _ in
                sent.append(op)
                if mode == "busy" && op == Ring.cmdInstallBegin { return result(-16) }
                if mode == "reject" && op == Ring.cmdInstallChunk { return result(-5) }
                return result()
            }
            try check(!res.ok && !sent.contains(Ring.cmdInstallCommit), "No commit after \(mode)")
            let abortedOnce = sent.last == Ring.cmdInstallAbort && !sent.dropLast().contains(Ring.cmdInstallAbort)
            try check(mode == "busy" ? sent == [Ring.cmdInstallBegin] : abortedOnce,
                      "Abort only after accepted BEGIN for \(mode)")
        }

        var finalCommands: [UInt16] = []
        let uncertain = PreviewInstallPayload.bytes(bytes).install(
            name: "test", title: nil, rawELF: false, replace: true
        ) { op, _, _, _, _ in
            if op == Ring.cmdInstallCommit || op == Ring.cmdInstallAbort { finalCommands.append(op) }
            return result(op == Ring.cmdInstallCommit ? -110 : 0)
        }
        try check(uncertain.status == -110 && finalCommands == [Ring.cmdInstallCommit],
                  "A timed-out COMMIT must not be retried or aborted")

        // After all bytes arrive only a retained COMMIT may be polled.
        let pending = ShmCmdResult(ok: false, status: -115, arg0: 0, arg1: 0, guestTimestampNs: 0,
                                   data: Data(#"{"error":"install approval pending"}"#.utf8), roundTripUs: 0)
        for status: Int32 in [0, -13, -110, -125, -22] {
            var commands: [UInt16] = []
            var sent = 0
            var deadlines: [DispatchTime] = []
            let outcome = legacy.install(name: "test", title: nil, rawELF: false, replace: true,
                                         cancelled: { deadlines.count == 2 && status == -125 },
                                         waitForPoll: { deadline in
                deadlines.append(deadline)
                return deadlines.count < 2 || status != -110
            }) { op, flags, size, digest, chunk in
                if let chunk { sent += chunk.count; return result() }
                commands.append(op)
                guard op == Ring.cmdInstallCommit else { return result() }
                guard flags & Ring.cmdFlagWaitApproval != 0, size == bytes.count, digest == receipt else {
                    return result(-22)
                }
                if deadlines.count < 2 { return pending }
                if status == -22 {
                    return ShmCmdResult(ok: false, status: status, arg0: 0, arg1: 0, guestTimestampNs: 0,
                                        data: Data(#"{"error":"no active install"}"#.utf8), roundTripUs: 0)
                }
                return result(status)
            }
            let last = status == -125 || status == -110 ? Ring.cmdInstallAbort : Ring.cmdInstallCommit
            try check(deadlines.count == 2 && deadlines.first == deadlines.last, "Polling must not extend the approval deadline")
            try check(outcome.status == (status == -22 ? -110 : status) && sent == bytes.count &&
                      commands == [Ring.cmdInstallBegin, Ring.cmdInstallCommit, Ring.cmdInstallCommit, last],
                      "Only poll the identical COMMIT or release on cancellation or expiry")
        }

        // Sparse transport fixture, just over the former 128 MiB ceiling. The guest owns metadata validation.
        let size = (128 << 20) + 65536
        var header = Data(bytes.prefix(64))
        for i in 0..<4 { header[44 + i] = UInt8(truncatingIfNeeded: size >> (8 * i)) }
        try header.write(to: url)
        try check(rejected(input), "Reject a declared size larger than the file")
        let file = try FileHandle(forWritingTo: url)
        defer { try? file.close() }
        try file.truncate(atOffset: UInt64(size))
        try check(rejected(input, streaming: false), "No large legacy fallback")
        let source = try open(input)
        guard case .bundle = source else { throw Failure(message: "Expected a file-backed upload") }
        var offset = 0
        var committed = false
        var progress = 0
        let res = source.install(name: "test", title: nil, rawELF: false, replace: true,
                                 progress: { progress = $0 }) { op, _, arg, data, chunk in
            if op == Ring.cmdInstallBegin && arg != size { return result(-22) }
            if let chunk {
                guard arg == offset, chunk.count == 65536, progress == offset else { return result(-22) }
                offset += chunk.count
            }
            if op == Ring.cmdInstallCommit { committed = arg == size && data == source.digest && progress == size }
            return result()
        }
        try check(res.ok && offset == size && committed, "Large file must stream in order and commit the full digest")
        try file.truncate(atOffset: (512 << 20) + 1)
        try check(rejected(input), "Reject oversized VBDL")
    }

    private static func testLiveControlServerAndConcurrencyStress() async throws {
        let root = try makeTempDir(tag: "srv")
        defer { try? FileManager.default.removeItem(at: root) }

        let support = root.appendingPathComponent("support", isDirectory: true)
        try FileManager.default.createDirectory(at: support, withIntermediateDirectories: true)
        let builtArtifact = root.appendingPathComponent("home.bin")
        try Data([0x7F, 0x45, 0x4C, 0x46]).write(to: builtArtifact)

        let backend = MockBackend(supportDirectory: support, builtArtifactPath: builtArtifact.path)
        let coordinator = CapabilityCoordinator(backend: backend)

        // 1. Authenticated mode (default).
        EmulatorControlServer.shared.start(
            coordinator: coordinator,
            backend: backend,
            authRequired: true,
            contextProvider: {
                CapabilityExecutionContext(caller: .http, supportDirectory: support, isEmulatorTarget: true)
            }
        )
        defer { EmulatorControlServer.shared.stop() }

        guard let sockPath = EmulatorControlServer.shared.socketPath,
              let token = EmulatorControlServer.shared.currentAuthToken,
              let manifestPath = EmulatorControlServer.shared.manifestPath else {
            throw Failure(message: "Control server failed to start")
        }
        try check(FileManager.default.fileExists(atPath: manifestPath), "control.json must exist")
        let manifestData = try Data(contentsOf: URL(fileURLWithPath: manifestPath))
        let manifestObj = try JSONSerialization.jsonObject(with: manifestData) as? [String: Any]
        try check(manifestObj?["authRequired"] as? Bool == true, "control.json authRequired mismatch")
        try check(manifestObj?["authToken"] as? String == token, "control.json authToken mismatch")

        // Missing & wrong tokens must return 403.
        let unauthCaps = try unixHTTP(socketPath: sockPath, method: "GET", path: "/v1/capabilities")
        try check(unauthCaps.status == 403, "Expected 403 without token, got \(unauthCaps.status)")
        let wrongCaps = try unixHTTP(socketPath: sockPath, method: "GET", path: "/v1/capabilities", headers: ["Authorization": "Bearer wrong"])
        try check(wrongCaps.status == 403, "Expected 403 with wrong token, got \(wrongCaps.status)")

        // Valid token returns 200 and full capabilities list.
        let okCaps = try unixHTTP(socketPath: sockPath, method: "GET", path: "/v1/capabilities", headers: ["Authorization": "Bearer \(token)"])
        try check(okCaps.status == 200, "Expected 200 on /v1/capabilities, got \(okCaps.status)")
        let capsJSON = try JSONSerialization.jsonObject(with: okCaps.body) as? [String: Any]
        let capsArr = capsJSON?["capabilities"] as? [[String: Any]]
        try check(capsArr?.count == CapabilityID.allCases.count, "HTTP /v1/capabilities count mismatch")

        // The HTTP controller forwards a path, never the bytes. The mock backend
        // accepts any path that passes this first gate.
        let largeFile = root.appendingPathComponent("local.vbdl")
        try Data().write(to: largeFile)
        let largeHandle = try FileHandle(forWritingTo: largeFile)
        defer { try? largeHandle.close() }
        func installStatus(_ key: String) throws -> Int {
            try unixHTTP(socketPath: sockPath, method: "POST", path: "/v1/apps/install",
                         headers: ["Authorization": "Bearer \(token)"],
                         body: JSONSerialization.data(withJSONObject: ["name": "demo", key: largeFile.path])).status
        }
        try largeHandle.truncate(atOffset: 512 << 20)
        try check(try installStatus("bundlePath") == 200, "Controller must accept a 512 MiB bundle path")
        try check(try installStatus("binaryPath") == 413, "Binary path limit must remain unchanged")
        try largeHandle.truncate(atOffset: (512 << 20) + 1)
        try check(try installStatus("bundlePath") == 413, "Controller must reject an oversized bundle path")

        // Audience check via coordinator: .emulatorBuilder must NOT execute os.build_app or disk.reset.
        var builderBlocked = false
        do {
            _ = try await coordinator.execute(
                capability: .osBuildApp,
                argumentsData: Data("{\"name\":\"home\"}".utf8),
                context: CapabilityExecutionContext(caller: .emulatorBuilder, supportDirectory: support, isEmulatorTarget: true)
            )
        } catch let err as CapabilityError {
            builderBlocked = (err.httpStatus == 403)
        }
        try check(builderBlocked, "emulatorBuilder must be forbidden from os.build_app")

        // Unified builder MUST be permitted to execute os.build_app, while still forbidden from disk.reset.
        let unifiedBuildRes = try await coordinator.execute(
            capability: .osBuildApp,
            argumentsData: Data("{\"name\":\"home\",\"arch\":\"aarch64\",\"patchInitfs\":false,\"reboot\":false}".utf8),
            context: CapabilityExecutionContext(caller: .unifiedBuilder, supportDirectory: support, isEmulatorTarget: true)
        )
        if case .json = unifiedBuildRes {
            // Expected JSON result
        } else {
            throw Failure(message: "unifiedBuilder os.build_app must return JSON")
        }
        var unifiedDiskResetBlocked = false
        do {
            _ = try await coordinator.execute(
                capability: .diskReset,
                argumentsData: Data("{\"confirm\":true}".utf8),
                context: CapabilityExecutionContext(caller: .unifiedBuilder, supportDirectory: support, isEmulatorTarget: true)
            )
        } catch let err as CapabilityError {
            unifiedDiskResetBlocked = (err.httpStatus == 403)
        }
        try check(unifiedDiskResetBlocked, "unifiedBuilder must still be forbidden from disk.reset")

        // Physical target check via coordinator: emulator-only tools reject physical handsets,
        // while target-agnostic `app_api` works for BOTH selected physical phone and Preview.
        var physicalBlocked = false
        do {
            _ = try await coordinator.execute(
                capability: .status,
                context: CapabilityExecutionContext(caller: .macChat, supportDirectory: support, isEmulatorTarget: false)
            )
        } catch let err as CapabilityError {
            physicalBlocked = (err.httpStatus == 403)
        }
        try check(physicalBlocked, "Emulator capability must reject isEmulatorTarget == false")

        let physToolResult = await coordinator.executeCodexTool(
            name: "app_api",
            arguments: ["action": "discover"],
            context: CapabilityExecutionContext(caller: .macChat, supportDirectory: support, activePhoneKey: "phys-key-1", isEmulatorTarget: false)
        )
        try check(physToolResult["success"] as? Bool == true, "app_api must succeed for physical phone target")
        try check(backend.lastAppAPITargetIsEmulator == false && backend.lastAppAPIPhoneKey == "phys-key-1",
                  "Physical app_api call must route with physical phone key")

        let prevToolResult = await coordinator.executeCodexTool(
            name: "app_api",
            arguments: ["action": "call", "pid": 7, "method": "value"],
            context: CapabilityExecutionContext(caller: .emulatorBuilder, supportDirectory: support, activePhoneKey: "emu-key-1", isEmulatorTarget: true)
        )
        try check(prevToolResult["success"] as? Bool == true, "app_api must succeed for Preview target")
        try check(backend.lastAppAPITargetIsEmulator == true && backend.lastAppAPIPhoneKey == "emu-key-1",
                  "Preview app_api call must route with Preview target")

        // Queued app_api lifecycle guarantees:
        // (a) Cancelled while queued in inputPowerLane exits promptly and NEVER executes later.
        // (b) Expired while queued in inputPowerLane exits promptly and NEVER executes later.
        // (c) Session rotation / device switch while queued fails closed against original bound session.
        backend.slowInputDelayNs = 160_000_000
        let countBeforeQueueTests = backend.appAPIExecuteCount
        let blocker1 = Task {
            try? await coordinator.execute(
                capability: .inputTap,
                argumentsData: Data("{\"x\":10,\"y\":10}".utf8),
                context: CapabilityExecutionContext(caller: .macChat, supportDirectory: support, isEmulatorTarget: true)
            )
        }
        try? await Task.sleep(nanoseconds: 20_000_000)

        let queuedCancelTask = Task { () -> [String: Any] in
            var ctx = CapabilityExecutionContext(caller: .macChat, supportDirectory: support, activePhoneKey: "phys-key-1", isEmulatorTarget: false)
            ctx.appAPISession = .physical(phoneKey: "phys-key-1", linkEpoch: 1)
            let payload = try? await coordinator.execute(
                capability: .appApi,
                argumentsData: Data("{\"action\":\"call\",\"pid\":9,\"method\":\"state\"}".utf8),
                context: ctx
            )
            if case .json(let data) = payload,
               let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
                return obj
            }
            return [:]
        }
        let queuedExpireTask = Task { () -> [String: Any] in
            var ctx = CapabilityExecutionContext(caller: .macChat, supportDirectory: support, activePhoneKey: "emu-key-1", isEmulatorTarget: true)
            ctx.appAPISession = .preview(sessionID: 101)
            ctx.appAPIDeadlineUptimeNs = DispatchTime.now().uptimeNanoseconds &+ 35_000_000
            let payload = try? await coordinator.execute(
                capability: .appApi,
                argumentsData: Data("{\"action\":\"call\",\"pid\":7,\"method\":\"value\"}".utf8),
                context: ctx
            )
            if case .json(let data) = payload,
               let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
                return obj
            }
            return [:]
        }

        try? await Task.sleep(nanoseconds: 20_000_000)
        queuedCancelTask.cancel()
        let qCancelObj = await queuedCancelTask.value
        try check(qCancelObj["ok"] as? Bool == false && qCancelObj["errorCode"] as? String == "cancelled",
                  "Queued cancelled app_api call must fail immediately with cancelled, got \(qCancelObj)")
        let qExpireObj = await queuedExpireTask.value
        try check(qExpireObj["ok"] as? Bool == false && qExpireObj["errorCode"] as? String == "timeout",
                  "Queued expired app_api call must fail immediately with timeout, got \(qExpireObj)")
        _ = await blocker1.value
        try check(backend.appAPIExecuteCount == countBeforeQueueTests,
                  "Cancelled/expired queued app_api calls must NEVER execute after lane release (ran \(backend.appAPIExecuteCount - countBeforeQueueTests) times)")

        // Session rotation while queued: physical epoch change + preview session change + offline capture.
        let blocker2 = Task {
            try? await coordinator.execute(
                capability: .inputTap,
                argumentsData: Data("{\"x\":10,\"y\":10}".utf8),
                context: CapabilityExecutionContext(caller: .macChat, supportDirectory: support, isEmulatorTarget: true)
            )
        }
        try? await Task.sleep(nanoseconds: 20_000_000)

        let boundPhysTask = Task { () -> [String: Any] in
            var ctx = CapabilityExecutionContext(caller: .macChat, supportDirectory: support, activePhoneKey: "phys-key-1", isEmulatorTarget: false)
            ctx.appAPISession = .physical(phoneKey: "phys-key-1", linkEpoch: 1)
            let payload = try? await coordinator.execute(
                capability: .appApi,
                argumentsData: Data("{\"action\":\"call\",\"pid\":9,\"method\":\"state\"}".utf8),
                context: ctx
            )
            if case .json(let data) = payload,
               let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
                return obj
            }
            return [:]
        }
        let boundPrevTask = Task { () -> [String: Any] in
            var ctx = CapabilityExecutionContext(caller: .macChat, supportDirectory: support, activePhoneKey: "emu-key-1", isEmulatorTarget: true)
            ctx.appAPISession = .preview(sessionID: 101)
            let payload = try? await coordinator.execute(
                capability: .appApi,
                argumentsData: Data("{\"action\":\"call\",\"pid\":7,\"method\":\"value\"}".utf8),
                context: ctx
            )
            if case .json(let data) = payload,
               let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
                return obj
            }
            return [:]
        }
        let boundOfflineTask = Task { () -> [String: Any] in
            var ctx = CapabilityExecutionContext(caller: .macChat, supportDirectory: support, activePhoneKey: "phys-key-1", isEmulatorTarget: false)
            ctx.appAPISession = .unavailable(errorCode: "offline")
            let payload = try? await coordinator.execute(
                capability: .appApi,
                argumentsData: Data("{\"action\":\"discover\"}".utf8),
                context: ctx
            )
            if case .json(let data) = payload,
               let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
                return obj
            }
            return [:]
        }

        // Rotate both Preview session and physical link epoch while the calls are queued!
        backend.livePreviewSessionID = 102
        backend.livePhysicalSession = ("phys-key-1", 2)
        _ = await blocker2.value
        let boundPhysObj = await boundPhysTask.value
        let boundPrevObj = await boundPrevTask.value
        let boundOffObj = await boundOfflineTask.value
        try check(boundPhysObj["ok"] as? Bool == false && boundPhysObj["errorCode"] as? String == "disconnected",
                  "Physical app_api call must stay bound to original link epoch 1, got \(boundPhysObj)")
        try check(boundPrevObj["ok"] as? Bool == false && boundPrevObj["errorCode"] as? String == "disconnected",
                  "Preview app_api call must stay bound to original session 101, got \(boundPrevObj)")
        try check(boundOffObj["ok"] as? Bool == false && boundOffObj["errorCode"] as? String == "offline",
                  "Call captured while offline must never rebind to a newly online session, got \(boundOffObj)")
        backend.slowInputDelayNs = 5_000_000

        // Authenticated Unix HTTP route POST /v1/app-api (discover, call, invalid -> 400, oversize -> 413).
        let discResp = try unixHTTP(
            socketPath: sockPath,
            method: "POST",
            path: "/v1/app-api",
            headers: ["Authorization": "Bearer \(token)", "Content-Type": "application/json"],
            body: Data("{\"action\":\"discover\"}".utf8)
        )
        try check(discResp.status == 200, "Expected 200 on POST /v1/app-api discover, got \(discResp.status)")
        let discJSON = try JSONSerialization.jsonObject(with: discResp.body) as? [String: Any]
        try check(discJSON?["app"] as? String == "calculator" && (discJSON?["methods"] as? [String]) == ["value", "clear"],
                  "HTTP /v1/app-api discover payload mismatch")

        let callResp = try unixHTTP(
            socketPath: sockPath,
            method: "POST",
            path: "/v1/app-api",
            headers: ["Authorization": "Bearer \(token)", "Content-Type": "application/json"],
            body: Data("{\"action\":\"call\",\"pid\":7,\"method\":\"value\"}".utf8)
        )
        try check(callResp.status == 200, "Expected 200 on POST /v1/app-api call, got \(callResp.status)")
        let callJSON = try JSONSerialization.jsonObject(with: callResp.body) as? [String: Any]
        try check(callJSON?["payloadText"] as? String == "42" && callJSON?["id"] == nil,
                  "HTTP /v1/app-api call must resolve directly without exposing request ID")

        let badActionResp = try unixHTTP(
            socketPath: sockPath,
            method: "POST",
            path: "/v1/app-api",
            headers: ["Authorization": "Bearer \(token)", "Content-Type": "application/json"],
            body: Data("{\"action\":\"result\",\"id\":1}".utf8)
        )
        try check(badActionResp.status == 400, "Unsupported app_api action must return 400, got \(badActionResp.status)")

        let oversizeBody = Data("{\"action\":\"call\",\"pid\":7,\"method\":\"value\",\"payloadText\":\"\(String(repeating: "x", count: 209))\"}".utf8)
        let oversizeResp = try unixHTTP(
            socketPath: sockPath,
            method: "POST",
            path: "/v1/app-api",
            headers: ["Authorization": "Bearer \(token)", "Content-Type": "application/json"],
            body: oversizeBody
        )
        try check(oversizeResp.status == 413, "Oversize Preview app_api payload must return 413, got \(oversizeResp.status)")

        // Two-phase os.build_app: phase 1 (buildLane) releases before phase 2 (lifecycleLane).
        let buildAppBody = Data("{\"name\":\"home\",\"arch\":\"aarch64\",\"patchInitfs\":true,\"reboot\":true}".utf8)
        let buildResp = try unixHTTP(
            socketPath: sockPath,
            method: "POST",
            path: "/v1/os/build-app",
            headers: ["Authorization": "Bearer \(token)"],
            body: buildAppBody
        )
        try check(buildResp.status == 200, "Expected 200 on /v1/os/build-app, got \(buildResp.status)")
        let buildObj = try JSONSerialization.jsonObject(with: buildResp.body) as? [String: Any]
        try check(buildObj?["patched"] as? Bool == true, "Expected patched=true")
        try check(buildObj?["rebooted"] as? Bool == true, "Expected rebooted=true")
        try check(!backend.overlapBuildAndLifecycle, "buildLane and lifecycleLane must NEVER overlap")
        try check(backend.patchedAppsFromBuild == ["apps/home"], "Phase 2 must patch apps/home")

        // 32-client concurrent stress test: slow 250ms build + lifecycle MUST NOT stall /v1/status!
        backend.slowBuildDelayNs = 250_000_000
        backend.slowLifecycleDelayNs = 250_000_000

        let statusLatenciesMs: [Double] = try await withThrowingTaskGroup(of: (String, Int, Double).self) { group in
            // 2 slow build requests & 2 slow lifecycle requests
            for _ in 0..<2 {
                group.addTask {
                    let t0 = DispatchTime.now().uptimeNanoseconds
                    let resp = try unixHTTP(
                        socketPath: sockPath,
                        method: "POST",
                        path: "/v1/os/build-app",
                        headers: ["Authorization": "Bearer \(token)"],
                        body: Data("{\"name\":\"home\",\"patchInitfs\":false}".utf8)
                    )
                    let ms = Double(DispatchTime.now().uptimeNanoseconds - t0) / 1_000_000.0
                    return ("build", resp.status, ms)
                }
                group.addTask {
                    let t0 = DispatchTime.now().uptimeNanoseconds
                    let resp = try unixHTTP(
                        socketPath: sockPath,
                        method: "POST",
                        path: "/v1/os/reset",
                        headers: ["Authorization": "Bearer \(token)"],
                        body: Data("{\"reboot\":false}".utf8)
                    )
                    let ms = Double(DispatchTime.now().uptimeNanoseconds - t0) / 1_000_000.0
                    return ("lifecycle", resp.status, ms)
                }
            }
            // Brief 20ms head start so slow lanes are actively occupied, then blast 32 concurrent clients!
            try await Task.sleep(nanoseconds: 20_000_000)

            for i in 0..<32 {
                if i % 2 == 0 {
                    group.addTask {
                        let t0 = DispatchTime.now().uptimeNanoseconds
                        let resp = try unixHTTP(
                            socketPath: sockPath,
                            method: "GET",
                            path: "/v1/status",
                            headers: ["X-Violet-Control-Token": token]
                        )
                        let ms = Double(DispatchTime.now().uptimeNanoseconds - t0) / 1_000_000.0
                        return ("status", resp.status, ms)
                    }
                } else {
                    group.addTask {
                        let t0 = DispatchTime.now().uptimeNanoseconds
                        let resp = try unixHTTP(
                            socketPath: sockPath,
                            method: "POST",
                            path: "/v1/input/tap",
                            headers: ["Authorization": "Bearer \(token)"],
                            body: Data("{\"x\":100,\"y\":200}".utf8)
                        )
                        let ms = Double(DispatchTime.now().uptimeNanoseconds - t0) / 1_000_000.0
                        return ("input", resp.status, ms)
                    }
                }
            }

            var fastLatencies: [Double] = []
            for try await (kind, status, ms) in group {
                try check(status == 200, "Concurrent \(kind) request returned status \(status)")
                if kind == "status" {
                    fastLatencies.append(ms)
                }
            }
            return fastLatencies
        }

        let maxStatusMs = statusLatenciesMs.max() ?? 0
        try check(maxStatusMs < 150.0, "Fast /v1/status stalled behind slow lanes! max=\(maxStatusMs)ms")
        try check(backend.maxConcurrentBuild <= 1, "buildLane allowed concurrent execution: \(backend.maxConcurrentBuild)")
        try check(backend.maxConcurrentLifecycle <= 1, "lifecycleLane allowed concurrent execution: \(backend.maxConcurrentLifecycle)")
        try check(backend.maxConcurrentInput <= 1, "inputPowerLane allowed concurrent execution: \(backend.maxConcurrentInput)")

        EmulatorControlServer.shared.stop()

        // 2. Test explicit authRequired=false (opt-out mode).
        EmulatorControlServer.shared.start(
            coordinator: coordinator,
            backend: backend,
            authRequired: false,
            contextProvider: {
                CapabilityExecutionContext(caller: .http, supportDirectory: support, isEmulatorTarget: true)
            }
        )
        guard let sock2 = EmulatorControlServer.shared.socketPath else {
            throw Failure(message: "Failed to restart server with authRequired=false")
        }
        let noAuthResp = try unixHTTP(socketPath: sock2, method: "GET", path: "/v1/status")
        try check(noAuthResp.status == 200, "Expected 200 when authRequired=false, got \(noAuthResp.status)")
        let badTokEvenNoAuth = try unixHTTP(socketPath: sock2, method: "GET", path: "/v1/status", headers: ["Authorization": "Bearer wrong"])
        try check(badTokEvenNoAuth.status == 403, "Wrong token must still return 403 even when authRequired=false")
        EmulatorControlServer.shared.stop()
    }

    // MARK: - 4. RAMInspector, OSStore & BuyViolet Isolation

    private static func testRAMInspectorOSStoreAndBuyVioletIsolation() throws {
        let root = try makeTempDir(tag: "ram-os")
        defer { try? FileManager.default.removeItem(at: root) }

        // A. EmulatorRAMInspector concurrent drainRuntimeLog + rotation.
        let ramURL = root.appendingPathComponent("guest.ram")
        let ramFD = Darwin.open(ramURL.path, O_RDWR | O_CREAT | O_EXCL | O_CLOEXEC, 0o600)
        try check(ramFD >= 0, "Failed to create synthetic guest.ram")
        try check(ftruncate(ramFD, EmulatorRAMInspector.ramSize) == 0, "ftruncate failed")

        let mappedOLOG = Darwin.mmap(nil, 4096, PROT_READ | PROT_WRITE, MAP_SHARED, ramFD, EmulatorRAMInspector.ologOffset)
        Darwin.close(ramFD)
        guard let mappedOLOG, mappedOLOG != MAP_FAILED else {
            throw Failure(message: "mmap OLOG failed")
        }
        defer { Darwin.munmap(mappedOLOG, 4096) }

        let words = mappedOLOG.assumingMemoryBound(to: UInt32.self)
        words[0] = EmulatorRAMInspector.ologMagic.littleEndian
        let msg = Array("hello-olog-line\n".utf8)
        let ring = mappedOLOG.advanced(by: 8).assumingMemoryBound(to: UInt8.self)
        for (i, b) in msg.enumerated() { ring[i] = b }
        words[1] = UInt32(msg.count).littleEndian

        let inspector = EmulatorRAMInspector()
        try check(inspector.attach(ramURL: ramURL), "RAMInspector failed to attach")
        let logURL = root.appendingPathComponent("runtime.log")
        let q = DispatchQueue(label: "test.olog.concurrent", attributes: .concurrent)
        let grp = DispatchGroup()
        for _ in 0..<12 {
            grp.enter()
            q.async {
                _ = inspector.drainRuntimeLog(to: logURL, maxLogBytes: 128)
                grp.leave()
            }
        }
        grp.wait()
        let logData = try Data(contentsOf: logURL)
        try check(String(decoding: logData, as: UTF8.self).contains("hello-olog-line"), "OLOG drain missing log content")
        inspector.detach()

        // B. EmulatorOSStore stat cache + boot-state pre-swap + RENAME_SWAP rollback.
        let bundledDir = root.appendingPathComponent("bundled", isDirectory: true)
        try FileManager.default.createDirectory(at: bundledDir, withIntermediateDirectories: true)
        let stockQemu = bundledDir.appendingPathComponent("qemu-system-aarch64")
        try Data("#!/bin/sh\nexit 0\n".utf8).write(to: stockQemu)
        try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: stockQemu.path)
        let stockImg = bundledDir.appendingPathComponent("qemu64.bin")
        try Data(repeating: 0xAA, count: 4096).write(to: stockImg)
        let stockInitfs = bundledDir.appendingPathComponent("initfs.cpio")
        try EmulatorCPIO.write(entries: [
            CPIOEntry(path: "apps/home", mode: 0o100755, data: Data("home-stock".utf8))
        ], to: stockInitfs)
        let stockPlan = BundledEmulatorManifest(
            schemaVersion: 1,
            arch: "aarch64",
            qemuBinary: "qemu-system-aarch64",
            qemuShareDir: nil,
            imageDir: ".",
            imagePlan: "qemu64.json",
            initfs: "initfs.cpio",
            machine: "virt",
            cpu: "cortex-a53",
            cores: 2,
            memory: "1G",
            version: "1.0.0",
            sha256: nil
        )
        let imgPlan = EmulatorImagePlan(image: "qemu64.bin", load: 0x4000_0000, entry: 0x4000_0000)
        try JSONEncoder().encode(stockPlan).write(to: bundledDir.appendingPathComponent("manifest.json"))
        try JSONEncoder().encode(imgPlan).write(to: bundledDir.appendingPathComponent("qemu64.json"))
        let bundled = try BundledEmulatorSource.load(from: bundledDir)

        let storeSupport = root.appendingPathComponent("store-support", isDirectory: true)
        let store = EmulatorOSStore(supportDirectory: storeSupport)

        let v1Initfs = root.appendingPathComponent("v1.cpio")
        try EmulatorCPIO.write(entries: [
            CPIOEntry(path: "apps/home", mode: 0o100755, data: Data("home-v1".utf8))
        ], to: v1Initfs)
        let s1 = try store.applyOverride(initfsSource: v1Initfs, description: "v1", bundled: bundled)
        try check(s1.layer == .override && s1.overrideActive, "First override must activate")
        try check(s1.bootState.pendingVerify && !s1.bootState.verified && s1.bootState.pendingDigest != nil, "v1 must be pendingVerify")
        store.recordBootHealthy()

        let v2Initfs = root.appendingPathComponent("v2.cpio")
        try EmulatorCPIO.write(entries: [
            CPIOEntry(path: "apps/home", mode: 0o100755, data: Data("home-v2".utf8))
        ], to: v2Initfs)
        let s2 = try store.applyOverride(initfsSource: v2Initfs, description: "v2", bundled: bundled)
        try check(s2.hasPreviousOverride, "Second override must keep v1 in previous/")
        try check(s2.bootState.pendingDigest != s1.bootState.pendingDigest, "pendingDigest must update for v2")
        let s2Cached = store.status(bundled: bundled)
        try check(s2Cached.activeInitfsSha256 == s2.activeInitfsSha256, "Stat cache digest mismatch")

        // Fail v2 twice -> RENAME_SWAP rollback to v1!
        let rev1 = store.recordBootFailure(reason: "panic-1", maxAttempts: 2)
        try check(!rev1, "Attempt 1 must not rollback when maxAttempts=2")
        let rev2 = store.recordBootFailure(reason: "panic-2", maxAttempts: 2)
        try check(rev2, "Attempt 2 must trigger rollback")
        let postRollback = store.status(bundled: bundled)
        try check(postRollback.overrideActive, "Rollback must restore v1 override")
        try check(postRollback.activeInitfsSha256 == s1.activeInitfsSha256, "Rollback must restore v1 digest")

        // C. Physical phone named "emulator" on production relay must NOT be treated as emulator.
        let physNamedEmu = PairedPhone(
            key: String(repeating: "f", count: 64),
            name: "emulator",
            relay: Store.productionRelay
        )
        try check(!physNamedEmu.isEmulator, "Physical phone named 'emulator' must have isEmulator == false")
        try check(!BuyVioletVisibility.shouldShow(phones: [physNamedEmu]), "Physical phone named 'emulator' must hide Buy Violet")
    }

    // MARK: - Minimal Unix Domain Socket HTTP/1.1 Client

    private static func unixHTTP(
        socketPath: String,
        method: String,
        path: String,
        headers: [String: String] = [:],
        body: Data? = nil
    ) throws -> (status: Int, body: Data) {
        let fd = Darwin.socket(AF_UNIX, SOCK_STREAM, 0)
        guard fd >= 0 else {
            throw Failure(message: "socket() failed: errno=\(errno)")
        }
        defer { Darwin.close(fd) }

        var tv = timeval(tv_sec: 10, tv_usec: 0)
        setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, socklen_t(MemoryLayout<timeval>.size))
        setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &tv, socklen_t(MemoryLayout<timeval>.size))

        var addr = sockaddr_un()
        let pathBytes = Array(socketPath.utf8)
        guard pathBytes.count < MemoryLayout.size(ofValue: addr.sun_path) else {
            throw Failure(message: "Socket path too long: \(socketPath)")
        }
        addr.sun_len = UInt8(MemoryLayout<sockaddr_un>.size)
        addr.sun_family = sa_family_t(AF_UNIX)
        withUnsafeMutableBytes(of: &addr.sun_path) { raw in
            raw.initializeMemory(as: UInt8.self, repeating: 0)
            for (i, b) in pathBytes.enumerated() { raw[i] = b }
        }
        let rc = withUnsafePointer(to: &addr) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                Darwin.connect(fd, $0, socklen_t(MemoryLayout<sockaddr_un>.size))
            }
        }
        guard rc == 0 else {
            throw Failure(message: "connect(\(socketPath)) failed: errno=\(errno)")
        }

        var head = "\(method) \(path) HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n"
        for (k, v) in headers {
            head += "\(k): \(v)\r\n"
        }
        if let body {
            head += "Content-Type: application/json\r\nContent-Length: \(body.count)\r\n"
        }
        head += "\r\n"
        var reqData = Data(head.utf8)
        if let body { reqData.append(body) }

        try reqData.withUnsafeBytes { raw in
            guard let base = raw.baseAddress else { return }
            var sent = 0
            while sent < raw.count {
                let n = Darwin.send(fd, base.advanced(by: sent), raw.count - sent, 0)
                if n > 0 { sent += n }
                else if n < 0 && errno == EINTR { continue }
                else { throw Failure(message: "send() failed: errno=\(errno)") }
            }
        }

        var responseData = Data()
        var buf = [UInt8](repeating: 0, count: 16384)
        while true {
            let n = Darwin.recv(fd, &buf, buf.count, 0)
            if n > 0 {
                responseData.append(contentsOf: buf[0..<n])
            } else if n == 0 {
                break
            } else if errno == EINTR {
                continue
            } else {
                throw Failure(message: "recv() failed: errno=\(errno)")
            }
        }

        let sep = Data("\r\n\r\n".utf8)
        guard let range = responseData.range(of: sep) else {
            throw Failure(message: "Invalid HTTP response from \(method) \(path)")
        }
        let headerStr = String(decoding: responseData[..<range.lowerBound], as: UTF8.self)
        let bodyData = Data(responseData[range.upperBound...])
        let statusParts = (headerStr.components(separatedBy: "\r\n").first ?? "").split(separator: " ")
        guard statusParts.count >= 2, let status = Int(statusParts[1]) else {
            throw Failure(message: "Missing HTTP status line: \(headerStr)")
        }
        return (status, bodyData)
    }
}
