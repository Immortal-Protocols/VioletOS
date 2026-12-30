// Unified QEMU Shared-Memory Command, Bulk, Event, Log, Telemetry & Touch Ring ("VSHM").
//
// Maps guest physical [0x4912_0000, 0x4919_0000) (448 KiB, 16 KiB-aligned on Apple Silicon)
// from QEMU's `share=on` `guest.ram` file, providing sub-millisecond lock-free SPSC rings
// and PL011 IRQ-33 doorbell wakeups between the Mac host (`Violet Agent.app`) and VioletOS
// (`services/display` + `runtime/open`).
//
// Framework constraint: Foundation/Darwin/CryptoKit ONLY so CLI test targets link without AppKit/SwiftUI.
import CryptoKit
import Darwin
import Foundation

struct ShmTouchContact: Equatable {
    let x: UInt16
    let y: UInt16
    let slotId: UInt8
    let state: UInt8 // 1 = down, 2 = move, 3 = up

    init(x: Int, y: Int, slotId: UInt8 = 0, state: UInt8) {
        self.x = UInt16(clamping: max(0, min(719, x)))
        self.y = UInt16(clamping: max(0, min(1599, y)))
        self.slotId = slotId & 0x0f
        self.state = state
    }
}

struct ShmTelemetry: Equatable {
    let guestState: UInt32
    let guestCaps: UInt32
    let bootEpoch: UInt32
    let cmdTail: UInt32
    let evHead: UInt32
    let bulkTail: UInt64
    let logHead: UInt64
    let flags: UInt32
    let locked: Bool
    let opened: Bool
    let pinSet: Bool
    let covers: Bool
    let asleep: Bool
    let focused: Bool
    let agentPaired: Bool
    let agentOn: Bool
    let homeReady: Bool
    let fgPid: UInt32
    let runningCount: UInt32
    let appLimit: UInt32
    let presentCount: UInt32
    let guestNowNs: UInt64
    let fgApp: String
    let modeName: String
    let displayTouchTail: UInt32
    let displayLastTouchSeq: UInt32
    let displayUiMode: UInt32
    let displayUiFlags: UInt32
    let displayLastTouchGuestNs: UInt64
    let openLastTouchGuestNs: UInt64
}

struct ShmCmdResult {
    let ok: Bool
    let status: Int32
    let arg0: UInt32
    let arg1: UInt32
    let guestTimestampNs: UInt64
    let data: Data
    let roundTripUs: Double

    static let sessionChanged = ShmCmdResult(
        ok: false, status: -125, arg0: 0, arg1: 0, guestTimestampNs: 0,
        data: Data("{\"ok\":false,\"error\":\"emulator session changed\"}".utf8), roundTripUs: 0
    )

    var text: String {
        String(data: data, encoding: .utf8) ?? ""
    }

    var json: [String: Any]? {
        guard !data.isEmpty,
              let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return nil
        }
        return obj
    }

    var errorMessage: String? {
        if let err = json?["error"] as? String, !err.isEmpty {
            return err
        }
        let t = text.trimmingCharacters(in: .whitespacesAndNewlines)
        return t.isEmpty ? nil : t
    }
}

/// A successful launch command only means Runtime created the process. Keep
/// startup confirmation separate so an import crash cannot be reported as open.
struct PreviewAppLaunchConfirmation {
    enum Decision: Equatable { case waiting, confirmed, failed(String) }
    static let startupObservationSeconds: TimeInterval = 2
    static let timeoutSeconds: TimeInterval = 5
    let name: String
    let expectedPID: UInt32
    private var bootEpoch: UInt32?
    private var observedPID: UInt32?
    private var firstForegroundAt: TimeInterval?

    init(name: String, pid: UInt32, bootEpoch: UInt32?) {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        self.name = trimmed.hasPrefix("/apps/") ? String(trimmed.dropFirst(6)) : trimmed
        self.expectedPID = pid
        self.bootEpoch = bootEpoch
    }

    mutating func observe(_ result: ShmCmdResult, bootEpoch currentEpoch: UInt32?, elapsed: TimeInterval) -> Decision {
        if let bootEpoch, let currentEpoch, bootEpoch != currentEpoch {
            return .failed("Preview restarted before the app's launch could be confirmed.")
        }
        if bootEpoch == nil { bootEpoch = currentEpoch }
        guard result.ok, let json = result.json, json["ok"] as? Bool == true,
              let rows = json["apps"] as? [[String: Any]] else {
            firstForegroundAt = nil
            return elapsed >= Self.timeoutSeconds ? .failed("Preview could not verify whether \(name) stayed open.") : .waiting
        }
        guard let row = rows.first(where: { $0["name"] as? String == name }),
              row["running"] as? Bool == true,
              let pid = row["pid"] as? NSNumber, pid.uint32Value != 0 else {
            return .failed("\(name) exited during startup. Check its runtime log for the error.")
        }
        if (expectedPID != 0 && pid.uint32Value != expectedPID) || (observedPID != nil && observedPID != pid.uint32Value) {
            return .failed("\(name)'s process changed before its launch could be confirmed.")
        }
        observedPID = pid.uint32Value
        guard row["fg"] as? Bool == true else {
            return .failed("\(name) left the foreground before its launch could be confirmed.")
        }
        if firstForegroundAt == nil { firstForegroundAt = elapsed }
        if elapsed - (firstForegroundAt ?? elapsed) >= Self.startupObservationSeconds { return .confirmed }
        return elapsed >= Self.timeoutSeconds ? .failed("Preview could not verify whether \(name) stayed open.") : .waiting
    }
}

/// Parsed snapshot of `runtime/open/appstore.rs::Store::list()` via VSHM `shellQuery("installed")`.
struct PreviewAppStoreInventory: Equatable {
    /// Matches `runtime/open/appstore.rs::ENTRIES` (31 directory slots including packages).
    static let maxEntries = 31

    struct Entry: Equatable {
        let name: String
        let bytes: UInt64
        let title: String
        let isPackage: Bool
    }

    struct Diagnosis: Equatable {
        let message: String
        let isConflict: Bool
    }

    let entries: [Entry]
    let freeBytes: UInt64?

    static func parse(shellInstalledOutput text: String) -> PreviewAppStoreInventory? {
        var entries: [Entry] = []
        var freeBytes: UInt64?
        var sawAnyLine = false
        for rawLine in text.split(whereSeparator: \.isNewline) {
            let line = String(rawLine)
            guard !line.isEmpty else { continue }
            sawAnyLine = true
            let parts = line.split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
            guard parts.count >= 2 else { continue }
            let name = parts[0]
            if name == ".free" {
                freeBytes = UInt64(parts[1])
                continue
            }
            let bytes = UInt64(parts[1]) ?? 0
            let title = parts.count >= 3 ? parts[2] : name
            let isPackage = parts.count >= 4 && parts[3] == "package"
            entries.append(Entry(name: name, bytes: bytes, title: title, isPackage: isPackage))
        }
        guard sawAnyLine, freeBytes != nil || !entries.isEmpty else { return nil }
        return PreviewAppStoreInventory(entries: entries, freeBytes: freeBytes)
    }

    /// Returns a specific, actionable conflict message if the guest app store cannot accept `name`
    /// (slot cap reached for a new app, package name collision, or insufficient free space).
    /// Returns `nil` when an existing non-package app is being updated and space is available.
    func installConflictMessage(for name: String, payloadBytes: Int) -> String? {
        if let existing = entries.first(where: { $0.name == name }) {
            if existing.isPackage {
                return "Cannot install '\(name)' in Preview because that name is reserved by a system package."
            }
            if let freeBytes, UInt64(max(0, payloadBytes)) > freeBytes {
                return "Preview app storage is full — remove an app in Preview to free space before updating '\(name)'."
            }
            return nil
        }
        if entries.count >= Self.maxEntries {
            return "Preview is full (\(entries.count)/\(Self.maxEntries) installed app slots used) — remove an app in Preview to install '\(name)'."
        }
        if let freeBytes, UInt64(max(0, payloadBytes)) > freeBytes {
            return "Preview app storage is full — remove an app in Preview to free space before installing '\(name)'."
        }
        return nil
    }

    static func diagnoseInstallFailure(
        name: String,
        payloadBytes: Int,
        result: ShmCmdResult,
        installedInventory: PreviewAppStoreInventory?
    ) -> Diagnosis {
        // A new guest can report exact storage or staging conflicts before
        // transfer. Older images still use the inventory fallback below.
        if [-28, -16].contains(result.status), let reason = result.errorMessage, !reason.isEmpty {
            return Diagnosis(message: "Preview could not install '\(name)' (\(reason)).", isConflict: true)
        }
        if let conflict = installedInventory?.installConflictMessage(for: name, payloadBytes: payloadBytes) {
            return Diagnosis(message: conflict, isConflict: true)
        }
        if let guestErr = result.errorMessage, !guestErr.isEmpty {
            return Diagnosis(message: "Preview could not install '\(name)' (\(guestErr)).", isConflict: false)
        }
        return Diagnosis(
            message: "Shared-RAM VBDL1 bundle push for '\(name)' failed or timed out.",
            isConflict: false
        )
    }
}

/// A local VBDL uses one validated descriptor for both identity and delivery.
/// The guest still checks the digest, complete metadata and installed contents.
enum PreviewInstallPayload: Sendable {
    static let maxBundleBytes = 512 << 20
    static let legacyBundleBytes = 128 << 20
    static let chunkBytes = 64 << 10

    case bytes(Data)
    case bundle(FileHandle, length: Int, digest: Data)

    var count: Int {
        switch self {
        case .bytes(let data): return data.count
        case .bundle(_, let length, _): return length
        }
    }

    var digest: Data {
        switch self {
        case .bytes(let data): return Data(SHA256.hash(data: data))
        case .bundle(_, _, let digest): return digest
        }
    }

    enum Failure: LocalizedError {
        case invalid, changed
        var errorDescription: String? {
            switch self {
            case .invalid: return "Invalid VBDL1 header or declared bundle size."
            case .changed: return "The bundle changed during installation. Rebuild it and try again."
            }
        }
    }

    static func validatedBundle(_ file: FileHandle, count: Int) throws -> Self {
        guard (64...maxBundleBytes).contains(count) else { throw Failure.invalid }
        let header = try read(file, length: 64)
        func word(_ offset: Int) -> Int {
            (0..<4).reduce(0) { $0 | (Int(header[offset + $1]) << ($1 * 8)) }
        }
        guard header.starts(with: "VBDL1\0\0\0".utf8), word(8) == 1, word(12) <= 1,
              (1...16_384).contains(word(16)), word(44) == count else { throw Failure.invalid }

        // Pin the bytes before authorizing an install. Re-hash what is actually
        // sent so that in-place writes cannot silently change an approved build.
        var sha = SHA256()
        sha.update(data: header)
        var remaining = count - header.count
        while remaining > 0 {
            try Task.checkCancellation()
            let chunk = try read(file, length: min(chunkBytes, remaining))
            sha.update(data: chunk)
            remaining -= chunk.count
        }
        guard try file.seekToEnd() == count else { throw Failure.changed }
        try file.seek(toOffset: 0)
        return .bundle(file, length: count, digest: Data(sha.finalize()))
    }

    private static func read(_ file: FileHandle, length: Int) throws -> Data {
        // FileHandle may autorelease the backing NSData. Drain those temporary
        // references per read, even on a worker without a run loop.
        try autoreleasepool {
            guard let data = try file.read(upToCount: length), data.count == length else { throw Failure.changed }
            return data
        }
    }

    func install(
        name: String, title: String?, rawELF: Bool, replace: Bool,
        cancelled: () -> Bool = { Task.isCancelled },
        progress: (Int) -> Void = { _ in },
        waitForPoll: (DispatchTime) -> Bool = { deadline in
            Thread.sleep(forTimeInterval: 0.25)
            return DispatchTime.now() < deadline
        },
        send: (UInt16, UInt16, UInt32, Data, Data?) -> ShmCmdResult
    ) -> ShmCmdResult {
        func failure(_ message: String, status: Int32 = -22) -> ShmCmdResult {
            ShmCmdResult(ok: false, status: status, arg0: 0, arg1: 0, guestTimestampNs: 0,
                         data: Data(message.utf8), roundTripUs: 0)
        }
        guard count > 0, let size = UInt32(exactly: count) else { return failure("invalid artifact size") }
        guard !cancelled() else { return failure("install cancelled", status: -125) }
        let startNs = DispatchTime.now().uptimeNanoseconds
        let nameData = Data(name.utf8)
        var beginPayload = nameData
        beginPayload.append(0)
        beginPayload.append(contentsOf: (title?.isEmpty == false ? title! : name).utf8)
        let flags: UInt16 = (replace ? EmulatorShmRing.cmdFlagReplace : 0) | (rawELF ? EmulatorShmRing.cmdFlagRawELF : 0)
        let begin = send(EmulatorShmRing.cmdInstallBegin, flags, size, beginPayload, nil)
        guard begin.ok else { return begin }

        // A rejected BEGIN never owned the slot. A COMMIT releases it unless
        // the guest explicitly says it retained the upload for approval.
        var staged = true
        defer {
            if staged { _ = send(EmulatorShmRing.cmdInstallAbort, 0, 0, nameData, nil) }
        }
        var sha = SHA256()
        var offset = 0
        while offset < count {
            guard !cancelled() else { return failure("install cancelled", status: -125) }
            let length = min(Self.chunkBytes, count - offset)
            let chunk: Data
            switch self {
            case .bytes(let data):
                let start = data.startIndex + offset
                chunk = data.subdata(in: start..<(start + length))
            case .bundle(let file, _, _):
                do { chunk = try Self.read(file, length: length) }
                catch { return failure("Bundle read failed or the file was truncated.") }
            }
            sha.update(data: chunk)
            let result = send(EmulatorShmRing.cmdInstallChunk, 0, UInt32(offset), nameData, chunk)
            guard result.ok else { return result }
            offset += length
            progress(offset)
        }
        let digest = Data(sha.finalize())
        if case .bundle(let file, _, let expected) = self {
            guard digest == expected, (try? file.seekToEnd()) == UInt64(count) else {
                return failure(Failure.changed.localizedDescription)
            }
        }
        guard !cancelled() else { return failure("install cancelled", status: -125) }
        let commitFlags = rawELF ? flags : flags | EmulatorShmRing.cmdFlagWaitApproval
        var commit = send(EmulatorShmRing.cmdInstallCommit, commitFlags, size, digest, nil)
        let deadline = DispatchTime.now() + .seconds(120)
        // Poll only a retained, digest-checked upload. A timeout or a lost
        // reply leaves the outcome uncertain and must never trigger a retry.
        while !rawELF && commit.status == -115 && commit.errorMessage == "install approval pending" {
            guard waitForPoll(deadline) else { return failure("install approval expired", status: -110) }
            guard !cancelled() else { return failure("install cancelled", status: -125) }
            commit = send(EmulatorShmRing.cmdInstallCommit, commitFlags, size, digest, nil)
            // The guest starts its deadline before sending the first reply.
            // It can release the slot just before our final poll.
            if commit.status == -22 && commit.errorMessage == "no active install" {
                staged = false
                return failure("install approval expired", status: -110)
            }
        }
        staged = false
        return ShmCmdResult(ok: commit.ok, status: commit.status, arg0: commit.arg0, arg1: commit.arg1,
                            guestTimestampNs: commit.guestTimestampNs, data: commit.data,
                            roundTripUs: Double(DispatchTime.now().uptimeNanoseconds &- startNs) / 1000.0)
    }
}

final class EmulatorShmRing {
    // MARK: - VSHM Binary ABI Constants (must match runtime/open/shm_ring.rs & services/display/shm_touch.rs)
    static let vshmMagic: UInt32 = 0x4d48_5356 // "VSHM" LE
    static let vshmVersion: UInt32 = 1
    static let dblMagic: UInt32 = 0x4442_4c31  // "DBL1" LE at PA 0x4900_003c

    static let ramBase: UInt64 = 0x4000_0000
    static let dblFixtureOffset: off_t = 0x4900_003c - 0x4000_0000
    static let shmOffset: off_t = 0x4912_0000 - 0x4000_0000
    static let shmBytes: Int = 448 * 1024 // 0x4912_0000 .. 0x4919_0000

    static let offH2GTouchHdr = 0x00000
    static let offH2GTouchRing = 0x01000
    static let offG2HDisplayAck = 0x02000
    static let offH2GCmdHdr = 0x04000
    static let offG2HHdr = 0x08000
    static let offG2HEventRing = 0x09000
    static let offG2HLogRing = 0x10000
    static let offG2HLargeResp = 0x18000
    static let offH2GCmdRing = 0x20000
    static let offH2GBulkRing = 0x30000

    static let touchRingCap = 64
    static let touchFrameBytes = 64
    static let maxContacts = 6

    static let cmdRingCap = 128
    static let cmdBytes = 512
    static let cmdPayloadMax = 484

    static let eventRingCap = 64
    static let eventBytes = 256
    static let eventPayloadMax = 220
    static let h2gFlagLargeAck: UInt32 = 1
    static let h2gFlagsOffset = 0x0c
    static let h2gLargeAckOffset = 0x20

    static let logRingBytes = 32 * 1024
    static let largeRespBytes = 32 * 1024
    static let bulkRingBytes = 256 * 1024

    // H2G Command Opcodes
    static let cmdPing: UInt16 = 1
    static let cmdStatus: UInt16 = 2
    static let cmdText: UInt16 = 3
    static let cmdKey: UInt16 = 4
    static let cmdLaunchApp: UInt16 = 5
    static let cmdHome: UInt16 = 6
    static let cmdListApps: UInt16 = 7
    static let cmdUninstallApp: UInt16 = 8
    static let cmdInstallBegin: UInt16 = 9
    static let cmdInstallChunk: UInt16 = 10
    static let cmdInstallCommit: UInt16 = 11
    static let cmdInstallAbort: UInt16 = 12
    static let cmdDataWrite: UInt16 = 13
    static let cmdDataRead: UInt16 = 14
    static let cmdPower: UInt16 = 15
    static let cmdSetSetting: UInt16 = 18
    static let cmdShellSys: UInt16 = 19

    // Command Flags
    static let cmdFlagNoWake: UInt16 = 1 << 0
    static let cmdFlagReplace: UInt16 = 1 << 1
    static let cmdFlagRawELF: UInt16 = 1 << 2
    static let cmdFlagAppend: UInt16 = 1 << 3
    static let cmdFlagWaitApproval: UInt16 = 1 << 4

    // Event Constants
    static let evCmdDone: UInt16 = 1
    static let evFlagLargeResp: UInt16 = 1 << 0

    // Telemetry Flags
    static let tfLocked: UInt32 = 1 << 0
    static let tfOpened: UInt32 = 1 << 1
    static let tfPinSet: UInt32 = 1 << 2
    static let tfCovers: UInt32 = 1 << 3
    static let tfAsleep: UInt32 = 1 << 4
    static let tfFocused: UInt32 = 1 << 5
    static let tfAgentPaired: UInt32 = 1 << 6
    static let tfAgentOn: UInt32 = 1 << 7
    static let tfHomeReady: UInt32 = 1 << 8

    // System Key Codes (runtime/open/abi.rs)
    static let keyVolUp: UInt16 = 1
    static let keyVolDown: UInt16 = 2
    static let keyHome: UInt16 = 3
    static let keyPower: UInt16 = 4
    static let keyHidBase: UInt16 = 0x100

    private final class CmdWaiter {
        let sem = DispatchSemaphore(value: 0)
        var result: ShmCmdResult?
    }

    // Fine-grained locks keep 30Hz framebuffer polling completely uncontended.
    private let stateLock = NSLock()
    private let touchLock = NSLock()
    private let cmdLock = NSLock()
    private let installLock = NSLock()
    private let waitersLock = NSLock()
    private let logLock = NSLock()

    private var basePtr: UnsafeMutableRawPointer?
    private var doorbellFD: Int32 = -1
    private var sessionId: UInt32 = 0

    /// Live VSHM owner session ID (`0` when detached). Used to scope Preview operations to one session.
    var currentSessionId: UInt32 {
        stateLock.lock()
        defer { stateLock.unlock() }
        return basePtr != nil ? sessionId : 0
    }
    private var nextReqId: UInt32 = 1
    private var touchSeq: UInt32 = 0
    private var cmdHead: UInt32 = 0
    private var bulkHead: UInt64 = 0
    private var evTail: UInt32 = 0
    private var logTail: UInt64 = 0
    private var cmdsSent: UInt64 = 0
    private var cmdsDone: UInt64 = 0
    private var bulkBytesSent: UInt64 = 0

    private var readerShouldStop = false
    private var readerRunning = false
    private var readerThread: Thread?
    private let readerDoneSem = DispatchSemaphore(value: 0)
    private let readerWakeCond = NSCondition()
    private var waiters: [UInt32: (waiter: CmdWaiter, sentAtNs: UInt64)] = [:]
    private var lateHandlers: [UInt32: (session: UInt32?, handler: @Sendable (ShmCmdResult) -> Void)] = [:]

    private static let sessionLock = NSLock()
    // Exactly one cold preparation can be adopted; a subsequent attach
    // (including after a Mac restart) starts a new owner session.
    private static var preparedSession: (path: String, id: UInt32)?
    private static var nextSessionSeed: UInt32 = UInt32(truncatingIfNeeded: DispatchTime.now().uptimeNanoseconds) | 1

    deinit {
        detach()
    }

    // MARK: - Lifecycle

    /// Pre-initializes `DBL1` + `VSHM` host headers in `guest.ram` BEFORE launching QEMU or before `system_reset`.
    @discardableResult
    static func prepareGuestRAMBeforeLaunch(ramURL: URL) -> UInt32 {
        let fd = Darwin.open(ramURL.path, O_RDWR | O_CLOEXEC)
        guard fd >= 0 else { return 0 }
        defer { Darwin.close(fd) }

        var st = stat()
        guard fstat(fd, &st) == 0, st.st_size >= shmOffset + off_t(shmBytes) else {
            return 0
        }

        // Write "DBL1" into test[15] (PA 0x4900_003c)
        var dbl = dblMagic.littleEndian
        _ = withUnsafeBytes(of: &dbl) { Darwin.pwrite(fd, $0.baseAddress!, 4, dblFixtureOffset) }

        guard let ptr = Darwin.mmap(nil, shmBytes, PROT_READ | PROT_WRITE, MAP_SHARED, fd, shmOffset),
              ptr != MAP_FAILED else {
            return 0
        }
        defer { Darwin.munmap(ptr, shmBytes) }

        let session = nextNonZeroSessionId()
        initShmMemory(base: ptr, sessionId: session)
        sessionLock.lock()
        preparedSession = (ramURL.standardizedFileURL.path, session)
        sessionLock.unlock()
        return session
    }

    private static func nextNonZeroSessionId() -> UInt32 {
        sessionLock.lock()
        defer { sessionLock.unlock() }
        nextSessionSeed = nextSessionSeed &+ 0x9e37_79b9
        if nextSessionSeed == 0 { nextSessionSeed = 1 }
        return nextSessionSeed
    }

    private static func consumePreparedSession(ramURL: URL, id: UInt32) -> Bool {
        sessionLock.lock()
        defer { sessionLock.unlock() }
        guard let prepared = preparedSession, prepared.path == ramURL.standardizedFileURL.path else {
            return false
        }
        preparedSession = nil
        return id == prepared.id
    }

    private static func initShmMemory(base: UnsafeMutableRawPointer, sessionId: UInt32) {
        // Zero headers and rings cleanly (skip leaving stale guest acks across boots/resets)
        memset(base + offH2GTouchHdr, 0, 4096)
        memset(base + offH2GTouchRing, 0, 4096)
        memset(base + offG2HDisplayAck, 0, 4096)
        memset(base + offH2GCmdHdr, 0, 4096)
        memset(base + offG2HHdr, 0, 4096)
        memset(base + offG2HEventRing, 0, eventRingCap * eventBytes)
        memset(base + offG2HLogRing, 0, logRingBytes + largeRespBytes)

        // H2G_TOUCH_HEADER
        storeU32(base, offH2GTouchHdr + 0x04, vshmVersion)
        storeU32(base, offH2GTouchHdr + 0x08, sessionId)
        storeU32(base, offH2GTouchHdr + 0x10, 0)
        // H2G_CMD_HEADER
        storeU32(base, offH2GCmdHdr + 0x04, vshmVersion)
        storeU32(base, offH2GCmdHdr + 0x08, sessionId)
        storeU32(base, offH2GCmdHdr + h2gFlagsOffset, h2gFlagLargeAck)
        storeU32(base, offH2GCmdHdr + 0x10, 0)
        storeU64(base, offH2GCmdHdr + 0x18, 0)
        OSMemoryBarrier()
        storeU32(base, offH2GTouchHdr + 0x00, vshmMagic)
        storeU32(base, offH2GCmdHdr + 0x00, vshmMagic)
    }

    @discardableResult
    func attach(ramURL: URL) -> Bool {
        detach(clearDoorbell: false)
        let fd = Darwin.open(ramURL.path, O_RDWR | O_CLOEXEC)
        guard fd >= 0 else { return false }
        defer { Darwin.close(fd) }

        var st = stat()
        guard fstat(fd, &st) == 0, st.st_size >= Self.shmOffset + off_t(Self.shmBytes) else {
            return false
        }
        guard let ptr = Darwin.mmap(nil, Self.shmBytes, PROT_READ | PROT_WRITE, MAP_SHARED, fd, Self.shmOffset),
              ptr != MAP_FAILED else {
            return false
        }

        stateLock.lock()
        // Adopt a freshly prepared cold boot once so early-boot events survive.
        // A reconnect or snapshot restore rotates the previous owner session.
        OSMemoryBarrier()
        let existingMagic = Self.loadU32(ptr, Self.offH2GCmdHdr + 0x00)
        let existingSess = Self.loadU32(ptr, Self.offH2GCmdHdr + 0x08)
        let sess: UInt32
        if Self.consumePreparedSession(ramURL: ramURL, id: existingSess),
           existingMagic == Self.vshmMagic && existingSess != 0 {
            sess = existingSess
            self.touchSeq = Self.loadU32(ptr, Self.offH2GTouchHdr + 0x10)
            self.cmdHead = Self.loadU32(ptr, Self.offH2GCmdHdr + 0x10)
            self.bulkHead = Self.loadU64(ptr, Self.offH2GCmdHdr + 0x18)
        } else {
            sess = Self.nextNonZeroSessionId()
            Self.initShmMemory(base: ptr, sessionId: sess)
            self.touchSeq = 0
            self.cmdHead = 0
            self.bulkHead = 0
        }
        self.basePtr = ptr
        self.sessionId = sess
        self.evTail = 0
        self.logTail = 0
        self.readerShouldStop = false
        self.readerRunning = true
        let t = Thread { [weak self] in
            self?.readerLoop()
        }
        t.name = "VioletVSHMReader"
        t.qualityOfService = .userInteractive
        self.readerThread = t
        stateLock.unlock()

        t.start()
        return true
    }

    func setDoorbellFD(_ fd: Int32) {
        let duped: Int32
        if fd >= 0 {
            duped = Darwin.dup(fd)
            if duped >= 0 {
                let flags = Darwin.fcntl(duped, F_GETFL)
                if flags >= 0 {
                    _ = Darwin.fcntl(duped, F_SETFL, flags | O_NONBLOCK)
                }
                _ = Darwin.fcntl(duped, F_SETFD, FD_CLOEXEC)
            }
        } else {
            duped = -1
        }
        stateLock.lock()
        let old = doorbellFD
        doorbellFD = duped
        stateLock.unlock()
        if old >= 0 {
            Darwin.close(old)
        }
    }

    /// Resets host-guest session cleanly across QMP `system_reset`.
    func rotateSessionBeforeReset(ramURL: URL? = nil) {
        if let ramURL {
            let rfd = Darwin.open(ramURL.path, O_RDWR | O_CLOEXEC)
            if rfd >= 0 {
                var dbl = Self.dblMagic.littleEndian
                _ = withUnsafeBytes(of: &dbl) { Darwin.pwrite(rfd, $0.baseAddress!, 4, Self.dblFixtureOffset) }
                Darwin.close(rfd)
            }
        }
        touchLock.lock()
        cmdLock.lock()
        stateLock.lock()
        failAllWaiters(message: "emulator reset")
        if let ptr = basePtr {
            let sess = Self.nextNonZeroSessionId()
            Self.initShmMemory(base: ptr, sessionId: sess)
            self.sessionId = sess
            self.touchSeq = 0
            self.cmdHead = 0
            self.bulkHead = 0
            self.evTail = 0
            self.logTail = 0
        }
        stateLock.unlock()
        cmdLock.unlock()
        touchLock.unlock()
    }

    func detach() {
        detach(clearDoorbell: true)
    }

    private func detach(clearDoorbell: Bool) {
        stateLock.lock()
        let wasRunning = readerRunning
        let ptr = basePtr
        let oldFD = clearDoorbell ? doorbellFD : -1
        if clearDoorbell {
            doorbellFD = -1
        }
        // The guest must see the owner disconnect even if no subsequent
        // connection arrives. Leave its own header untouched.
        if let ptr {
            Self.storeU32(ptr, Self.offH2GCmdHdr, 0)
            Self.storeU32(ptr, Self.offH2GTouchHdr, 0)
            OSMemoryBarrier()
        }
        basePtr = nil
        readerShouldStop = true
        stateLock.unlock()

        readerWakeCond.lock()
        readerWakeCond.broadcast()
        readerWakeCond.unlock()

        if wasRunning {
            readerDoneSem.wait()
        }

        // basePtr is nil. Let any writer finish using the old mapping before
        // failing its waiter and unmapping the command and bulk rings.
        cmdLock.lock()
        failAllWaiters(message: "emulator detached")
        cmdLock.unlock()

        if oldFD >= 0 {
            Darwin.close(oldFD)
        }
        if let ptr {
            Darwin.munmap(ptr, Self.shmBytes)
        }
        stateLock.lock()
        readerThread = nil
        readerRunning = false
        stateLock.unlock()
    }

    private func failAllWaiters(message: String) {
        waitersLock.lock()
        defer { waitersLock.unlock() }
        let now = DispatchTime.now().uptimeNanoseconds
        let errData = Data("{\"ok\":false,\"error\":\"\(message)\"}".utf8)
        lateHandlers.removeAll()
        for (_, pair) in waiters {
            let rttUs = Double(now &- pair.sentAtNs) / 1000.0
            pair.waiter.result = ShmCmdResult(
                ok: false, status: -125, arg0: 0, arg1: 0,
                guestTimestampNs: 0, data: errData, roundTripUs: rttUs
            )
            pair.waiter.sem.signal()
        }
        waiters.removeAll()
    }

    // MARK: - Readiness Checks

    var isAttached: Bool {
        stateLock.lock()
        defer { stateLock.unlock() }
        return basePtr != nil
    }

    var isDisplayReady: Bool {
        guard let ptr = currentBasePtr() else { return false }
        OSMemoryBarrier()
        return Self.loadU32(ptr, Self.offG2HDisplayAck + 0x00) == Self.vshmMagic
            && Self.loadU32(ptr, Self.offG2HDisplayAck + 0x08) == sessionIdSnapshot()
    }

    var isGuestReady: Bool { readyGuestSession != nil }

    var readyGuestSession: UInt32? {
        stateLock.lock()
        defer { stateLock.unlock() }
        guard let ptr = basePtr else { return nil }
        OSMemoryBarrier()
        guard Self.loadU32(ptr, Self.offG2HHdr) == Self.vshmMagic,
              Self.loadU32(ptr, Self.offG2HHdr + 0x08) == sessionId else { return nil }
        return sessionId
    }

    private func currentBasePtr() -> UnsafeMutableRawPointer? {
        stateLock.lock()
        defer { stateLock.unlock() }
        return basePtr
    }

    // Called under cmdLock, including while waiting for ring capacity.
    private func canWriteCommand(to ptr: UnsafeMutableRawPointer, session: UInt32?) -> Bool {
        stateLock.lock()
        defer { stateLock.unlock() }
        return basePtr == ptr && (session == nil || session == sessionId)
    }

    private func sessionIdSnapshot() -> UInt32 {
        stateLock.lock()
        defer { stateLock.unlock() }
        return sessionId
    }

    // MARK: - Doorbell Signaling (PL011 GIC IRQ 33)

    private func ringDoorbell(tag: UInt8) {
        stateLock.lock()
        let fd = doorbellFD
        stateLock.unlock()
        guard fd >= 0 else { return }
        // Two identical bytes cross PL011 UARTIFLS RXIFLSEL=0 (2-byte trigger) immediately at 0us.
        var pair: (UInt8, UInt8) = (tag, tag)
        withUnsafeBytes(of: &pair) { buf in
            guard let base = buf.baseAddress else { return }
            _ = Darwin.write(fd, base, 2)
        }
    }

    // MARK: - Lock-Free Multi-Touch Ring (`DISPLAY` only)

    @discardableResult
    func sendTouchFrame(contacts: [ShmTouchContact], resetAll: Bool = false) -> (ok: Bool, seq: UInt32) {
        guard let ptr = currentBasePtr(), isDisplayReady else { return (false, 0) }
        touchLock.lock()
        defer { touchLock.unlock() }

        let nextSeq = touchSeq &+ 1
        touchSeq = nextSeq
        let slotIdx = Int((nextSeq &- 1) & UInt32(Self.touchRingCap - 1))
        let fBase = Self.offH2GTouchRing + slotIdx * Self.touchFrameBytes
        let count = min(contacts.count, Self.maxContacts)
        let flags: UInt16 = (resetAll ? 1 : 0) | (count > 1 ? 2 : 0)
        let nowNs = DispatchTime.now().uptimeNanoseconds

        Self.storeU32(ptr, fBase + 0x00, nextSeq)
        Self.storeU16(ptr, fBase + 0x04, UInt16(count))
        Self.storeU16(ptr, fBase + 0x06, flags)
        Self.storeU64(ptr, fBase + 0x08, nowNs)
        for i in 0..<Self.maxContacts {
            let cb = fBase + 0x10 + i * 8
            if i < count {
                let c = contacts[i]
                Self.storeU16(ptr, cb + 0, c.x)
                Self.storeU16(ptr, cb + 2, c.y)
                Self.storeU8(ptr, cb + 4, c.slotId)
                Self.storeU8(ptr, cb + 5, c.state)
                Self.storeU16(ptr, cb + 6, 0)
            } else {
                Self.storeU64(ptr, cb, 0)
            }
        }
        OSMemoryBarrier()
        Self.storeU32(ptr, Self.offH2GTouchHdr + 0x10, nextSeq)
        Self.storeU32(ptr, Self.offH2GTouchHdr + 0x14, nextSeq)
        Self.storeU64(ptr, Self.offH2GTouchHdr + 0x18, nowNs)
        OSMemoryBarrier()

        ringDoorbell(tag: 0x5a)
        return (true, nextSeq)
    }

    /// Waits for Display (`G2H_DISPLAY_ACK`) to acknowledge `seq`. Used in tests and latency measurements.
    func waitForDisplayTouchAck(seq: UInt32, timeoutMs: Int = 100) -> (acked: Bool, displayGuestNs: UInt64, roundTripUs: Double) {
        guard let ptr = currentBasePtr(), seq > 0 else { return (false, 0, 0) }
        let start = DispatchTime.now().uptimeNanoseconds
        let deadline = start &+ UInt64(max(1, timeoutMs)) * 1_000_000
        while DispatchTime.now().uptimeNanoseconds < deadline {
            OSMemoryBarrier()
            let tail = Self.loadU32(ptr, Self.offG2HDisplayAck + 0x0c)
            let lastSeq = Self.loadU32(ptr, Self.offG2HDisplayAck + 0x10)
            if tail >= seq || lastSeq >= seq {
                let rttUs = Double(DispatchTime.now().uptimeNanoseconds &- start) / 1000.0
                let gns = Self.loadU64(ptr, Self.offG2HDisplayAck + 0x20)
                return (true, gns, rttUs)
            }
            if DispatchTime.now().uptimeNanoseconds &- start < 500_000 {
                sched_yield()
            } else {
                usleep(50)
            }
        }
        return (false, 0, Double(timeoutMs * 1000))
    }

    // MARK: - Command Submission (`OPEN_RT`)

    @discardableResult
    func sendCommand(
        op: UInt16,
        flags: UInt16 = 0,
        arg0: UInt32 = 0,
        arg1: UInt32 = 0,
        arg2: UInt64 = 0,
        payload: Data = Data(),
        timeoutMs: Int = 3000,
        expectedSession: UInt32? = nil,
        onLateResponse: (@Sendable (ShmCmdResult) -> Void)? = nil
    ) -> ShmCmdResult {
        guard let ptr = currentBasePtr(), isGuestReady else {
            return ShmCmdResult(
                ok: false, status: -11, arg0: 0, arg1: 0, guestTimestampNs: 0,
                data: Data("{\"ok\":false,\"error\":\"VSHM guest runtime not ready\"}".utf8),
                roundTripUs: 0
            )
        }
        guard payload.count <= Self.cmdPayloadMax else {
            return ShmCmdResult(
                ok: false, status: -22, arg0: 0, arg1: 0, guestTimestampNs: 0,
                data: Data("{\"ok\":false,\"error\":\"command payload exceeds 484 bytes\"}".utf8),
                roundTripUs: 0
            )
        }

        let waiter = CmdWaiter()
        let startNs = DispatchTime.now().uptimeNanoseconds

        cmdLock.lock()
        // Backpressure check against guest cmd_tail
        let backDeadline = startNs &+ UInt64(max(100, timeoutMs)) * 1_000_000
        while true {
            guard canWriteCommand(to: ptr, session: expectedSession) else {
                cmdLock.unlock()
                return .sessionChanged
            }
            OSMemoryBarrier()
            let cmdTail = Self.loadU32(ptr, Self.offG2HHdr + 0x18)
            if cmdHead &- cmdTail < UInt32(Self.cmdRingCap - 1) {
                break
            }
            if DispatchTime.now().uptimeNanoseconds >= backDeadline {
                cmdLock.unlock()
                return ShmCmdResult(
                    ok: false, status: -110, arg0: 0, arg1: 0, guestTimestampNs: 0,
                    data: Data("{\"ok\":false,\"error\":\"command ring full\"}".utf8),
                    roundTripUs: Double(DispatchTime.now().uptimeNanoseconds &- startNs) / 1000.0
                )
            }
            usleep(50)
        }

        let reqId = nextReqId
        nextReqId = nextReqId &+ 1
        if nextReqId == 0 { nextReqId = 1 }

        waitersLock.lock()
        waiters[reqId] = (waiter, startNs)
        waitersLock.unlock()

        let slot = Int(cmdHead & UInt32(Self.cmdRingCap - 1))
        enqueueCmdSlotLocked(ptr: ptr, slot: slot, reqId: reqId, op: op, flags: flags, arg0: arg0, arg1: arg1, arg2: arg2, payload: payload)
        let newHead = cmdHead &+ 1
        cmdHead = newHead
        cmdsSent &+= 1
        OSMemoryBarrier()
        Self.storeU32(ptr, Self.offH2GCmdHdr + 0x10, newHead)
        Self.storeU32(ptr, Self.offH2GCmdHdr + 0x14, newHead)
        OSMemoryBarrier()
        cmdLock.unlock()

        wakeReader()
        ringDoorbell(tag: 0xa5)

        let timeout = DispatchTime.now() + .milliseconds(max(1, timeoutMs))
        if waiter.sem.wait(timeout: timeout) == .timedOut {
            waitersLock.lock()
            let completed = waiters.removeValue(forKey: reqId)?.waiter.result
            if completed == nil, let onLateResponse {
                if lateHandlers.count >= 32 {
                    lateHandlers.removeAll()
                }
                lateHandlers[reqId] = (session: expectedSession, handler: onLateResponse)
            }
            waitersLock.unlock()
            if let completed { return completed }
            return ShmCmdResult(
                ok: false, status: -110, arg0: 0, arg1: 0, guestTimestampNs: 0,
                data: Data("{\"ok\":false,\"error\":\"VSHM command timed out\"}".utf8),
                roundTripUs: Double(DispatchTime.now().uptimeNanoseconds &- startNs) / 1000.0
            )
        }
        return waiter.result ?? ShmCmdResult(
            ok: false, status: -5, arg0: 0, arg1: 0, guestTimestampNs: 0, data: Data(),
            roundTripUs: Double(DispatchTime.now().uptimeNanoseconds &- startNs) / 1000.0
        )
    }

    private func enqueueCmdSlotLocked(
        ptr: UnsafeMutableRawPointer,
        slot: Int,
        reqId: UInt32,
        op: UInt16,
        flags: UInt16,
        arg0: UInt32,
        arg1: UInt32,
        arg2: UInt64,
        payload: Data
    ) {
        let base = Self.offH2GCmdRing + slot * Self.cmdBytes
        Self.storeU32(ptr, base + 0x00, reqId)
        Self.storeU16(ptr, base + 0x04, op)
        Self.storeU16(ptr, base + 0x06, flags)
        Self.storeU32(ptr, base + 0x08, arg0)
        Self.storeU32(ptr, base + 0x0c, arg1)
        Self.storeU64(ptr, base + 0x10, arg2)
        Self.storeU16(ptr, base + 0x18, UInt16(payload.count))
        Self.storeU16(ptr, base + 0x1a, 0)
        if !payload.isEmpty {
            payload.withUnsafeBytes { raw in
                guard let src = raw.baseAddress else { return }
                memcpy(ptr + base + 0x1c, src, payload.count)
            }
        }
    }

    // MARK: - High-Level Commands

    func ping(timeoutMs: Int = 1000) -> ShmCmdResult {
        sendCommand(op: Self.cmdPing, timeoutMs: timeoutMs)
    }

    func status(timeoutMs: Int = 1000) -> ShmCmdResult {
        sendCommand(op: Self.cmdStatus, timeoutMs: timeoutMs)
    }

    func listApps(timeoutMs: Int = 2000) -> ShmCmdResult {
        sendCommand(op: Self.cmdListApps, timeoutMs: timeoutMs)
    }

    func launchApp(name: String, wakeIfAsleep: Bool = true, timeoutMs: Int = 8000) -> ShmCmdResult {
        let flags: UInt16 = wakeIfAsleep ? 0 : Self.cmdFlagNoWake
        return sendCommand(op: Self.cmdLaunchApp, flags: flags, payload: Data(name.utf8), timeoutMs: timeoutMs)
    }

    func goHome(wakeIfAsleep: Bool = true, timeoutMs: Int = 3000) -> ShmCmdResult {
        let flags: UInt16 = wakeIfAsleep ? 0 : Self.cmdFlagNoWake
        return sendCommand(op: Self.cmdHome, flags: flags, timeoutMs: timeoutMs)
    }

    func uninstallApp(name: String, timeoutMs: Int = 4000) -> ShmCmdResult {
        sendCommand(op: Self.cmdUninstallApp, payload: Data(name.utf8), timeoutMs: timeoutMs)
    }

    func pushText(_ text: String, timeoutMs: Int = 2000) -> ShmCmdResult {
        let utf8 = Data(text.utf8)
        if utf8.isEmpty {
            return sendCommand(op: Self.cmdText, timeoutMs: timeoutMs)
        }
        // Split safely on UTF-8 character boundaries into <=484-byte frames
        var lastResult: ShmCmdResult?
        var cur = ""
        for ch in text {
            let nextLen = cur.utf8.count + String(ch).utf8.count
            if nextLen > Self.cmdPayloadMax && !cur.isEmpty {
                let res = sendCommand(op: Self.cmdText, payload: Data(cur.utf8), timeoutMs: timeoutMs)
                if !res.ok { return res }
                lastResult = res
                cur = ""
            }
            cur.append(ch)
        }
        if !cur.isEmpty {
            return sendCommand(op: Self.cmdText, payload: Data(cur.utf8), timeoutMs: timeoutMs)
        }
        return lastResult!
    }

    func sendKey(code: UInt16, action: UInt32 = 2, timeoutMs: Int = 1500) -> ShmCmdResult {
        sendCommand(op: Self.cmdKey, arg0: UInt32(code), arg1: action, timeoutMs: timeoutMs)
    }

    func power(op: UInt32, timeoutMs: Int = 2000) -> ShmCmdResult {
        sendCommand(op: Self.cmdPower, arg0: op, timeoutMs: timeoutMs)
    }

    func setSetting(key: String, value: String, timeoutMs: Int = 2000) -> ShmCmdResult {
        sendCommand(op: Self.cmdSetSetting, payload: Data("\(key) \(value)".utf8), timeoutMs: timeoutMs)
    }

    func shellQuery(
        _ query: String,
        timeoutMs: Int = 2000,
        expectedSession: UInt32? = nil,
        onLateResponse: (@Sendable (ShmCmdResult) -> Void)? = nil
    ) -> ShmCmdResult {
        sendCommand(
            op: Self.cmdShellSys,
            payload: Data(query.utf8),
            timeoutMs: timeoutMs,
            expectedSession: expectedSession,
            onLateResponse: onLateResponse
        )
    }

    // MARK: - Pipelined 256 KiB Bulk Ring Streaming

    func installArtifact(
        name: String,
        title: String? = nil,
        data: Data,
        rawELF: Bool,
        replace: Bool = true,
        timeoutMs: Int = 15000
    ) -> ShmCmdResult {
        installArtifact(name: name, title: title, source: .bytes(data), session: sessionIdSnapshot(),
                        rawELF: rawELF, replace: replace, timeoutMs: timeoutMs)
    }

    func installArtifact(
        name: String,
        title: String? = nil,
        source: PreviewInstallPayload,
        session: UInt32,
        rawELF: Bool = false,
        replace: Bool = true,
        timeoutMs: Int = 15000,
        cancelled: () -> Bool = { Task.isCancelled },
        progress: (Int) -> Void = { _ in }
    ) -> ShmCmdResult {
        // The guest has one staging slot. Phone Twin can also install between chunks.
        guard installLock.try() else {
            return ShmCmdResult(
                ok: false, status: -16, arg0: 0, arg1: 0, guestTimestampNs: 0,
                data: Data("install already in progress".utf8), roundTripUs: 0
            )
        }
        defer { installLock.unlock() }

        // Keep every command, including a best-effort abort, on the original guest.
        return source.install(name: name, title: title, rawELF: rawELF, replace: replace,
                              cancelled: cancelled, progress: progress) { op, flags, arg, payload, bulk in
            if let bulk {
                return writeBulkAndCmdSync(op: op, flags: flags, arg0: arg, payload: payload, bulkBytes: bulk,
                                           timeoutMs: timeoutMs, expectedSession: session)
            }
            return sendCommand(op: op, flags: flags, arg0: arg, payload: payload,
                               timeoutMs: op == Self.cmdInstallAbort ? 1000 : timeoutMs, expectedSession: session)
        }
    }

    func diagnoseInstallFailure(name: String, payloadBytes: Int, result: ShmCmdResult) -> PreviewAppStoreInventory.Diagnosis {
        let inventory: PreviewAppStoreInventory?
        if result.status == -5 || result.errorMessage == "chunk install failed" || result.errorMessage == "install commit failed" {
            let q = shellQuery("installed", timeoutMs: 2000)
            inventory = q.ok ? PreviewAppStoreInventory.parse(shellInstalledOutput: q.text) : nil
        } else {
            inventory = nil
        }
        return PreviewAppStoreInventory.diagnoseInstallFailure(
            name: name,
            payloadBytes: payloadBytes,
            result: result,
            installedInventory: inventory
        )
    }

    func pushData(relativePath: String, data: Data, append: Bool = false, timeoutMs: Int = 15000) -> ShmCmdResult {
        let startNs = DispatchTime.now().uptimeNanoseconds
        let rel = relativePath.hasPrefix("/data/") ? String(relativePath.dropFirst(6)) : relativePath
        let pathData = Data(rel.utf8)
        let chunkLimit = 64 * 1024
        var offset = 0
        repeat {
            let chunkLen = min(chunkLimit, max(0, data.count - offset))
            let chunk = chunkLen > 0 ? data.subdata(in: offset..<(offset + chunkLen)) : Data()
            let res = writeBulkAndCmdSync(
                op: Self.cmdDataWrite,
                flags: append ? Self.cmdFlagAppend : 0,
                arg0: UInt32(offset),
                payload: pathData,
                bulkBytes: chunk,
                timeoutMs: timeoutMs
            )
            if !res.ok { return res }
            offset += chunkLen
        } while offset < data.count

        let totalUs = Double(DispatchTime.now().uptimeNanoseconds &- startNs) / 1000.0
        return ShmCmdResult(
            ok: true, status: 0, arg0: UInt32(data.count), arg1: 0, guestTimestampNs: 0,
            data: Data("{\"ok\":true,\"path\":\"/data/\(rel)\",\"bytes\":\(data.count)}".utf8),
            roundTripUs: totalUs
        )
    }

    func readData(relativePath: String, offset: UInt32 = 0, maxLen: UInt32 = 32768, timeoutMs: Int = 3000) -> ShmCmdResult {
        sendCommand(
            op: Self.cmdDataRead,
            arg0: offset,
            arg1: maxLen,
            payload: Data(relativePath.utf8),
            timeoutMs: timeoutMs
        )
    }

    private func writeBulkAndCmdSync(
        op: UInt16,
        flags: UInt16,
        arg0: UInt32,
        payload: Data,
        bulkBytes: Data,
        timeoutMs: Int,
        expectedSession: UInt32? = nil
    ) -> ShmCmdResult {
        guard let ptr = currentBasePtr(), isGuestReady else {
            return ShmCmdResult(
                ok: false, status: -11, arg0: 0, arg1: 0, guestTimestampNs: 0,
                data: Data("{\"ok\":false,\"error\":\"VSHM guest runtime not ready\"}".utf8),
                roundTripUs: 0
            )
        }
        guard bulkBytes.count <= Self.bulkRingBytes, payload.count <= Self.cmdPayloadMax else {
            return ShmCmdResult(
                ok: false, status: -22, arg0: 0, arg1: 0, guestTimestampNs: 0,
                data: Data("{\"ok\":false,\"error\":\"bulk chunk too large\"}".utf8),
                roundTripUs: 0
            )
        }

        let waiter = CmdWaiter()
        let startNs = DispatchTime.now().uptimeNanoseconds
        let deadline = startNs &+ UInt64(max(100, timeoutMs)) * 1_000_000

        cmdLock.lock()
        while true {
            guard canWriteCommand(to: ptr, session: expectedSession) else {
                cmdLock.unlock()
                return .sessionChanged
            }
            OSMemoryBarrier()
            let cmdTail = Self.loadU32(ptr, Self.offG2HHdr + 0x18)
            let bulkTail = Self.loadU64(ptr, Self.offG2HHdr + 0x20)
            let cmdRoom = (cmdHead &- cmdTail) < UInt32(Self.cmdRingCap - 1)
            let bulkUsed = bulkHead &- bulkTail
            let bulkRoom = bulkUsed &+ UInt64(bulkBytes.count) <= UInt64(Self.bulkRingBytes)
            if cmdRoom && bulkRoom { break }
            if DispatchTime.now().uptimeNanoseconds >= deadline {
                cmdLock.unlock()
                return ShmCmdResult(
                    ok: false, status: -110, arg0: 0, arg1: 0, guestTimestampNs: 0,
                    data: Data("{\"ok\":false,\"error\":\"bulk ring backpressure timeout\"}".utf8),
                    roundTripUs: Double(DispatchTime.now().uptimeNanoseconds &- startNs) / 1000.0
                )
            }
            usleep(50)
        }

        let bulkOff = bulkHead
        if !bulkBytes.isEmpty {
            let mask = Self.bulkRingBytes - 1
            let startIdx = Int(bulkOff & UInt64(mask))
            let first = min(Self.bulkRingBytes - startIdx, bulkBytes.count)
            bulkBytes.withUnsafeBytes { raw in
                guard let src = raw.baseAddress else { return }
                memcpy(ptr + Self.offH2GBulkRing + startIdx, src, first)
                if first < bulkBytes.count {
                    memcpy(ptr + Self.offH2GBulkRing, src.advanced(by: first), bulkBytes.count - first)
                }
            }
            bulkHead = bulkOff &+ UInt64(bulkBytes.count)
            bulkBytesSent &+= UInt64(bulkBytes.count)
        }

        let reqId = nextReqId
        nextReqId = nextReqId &+ 1
        if nextReqId == 0 { nextReqId = 1 }

        waitersLock.lock()
        waiters[reqId] = (waiter, startNs)
        waitersLock.unlock()

        let slot = Int(cmdHead & UInt32(Self.cmdRingCap - 1))
        enqueueCmdSlotLocked(
            ptr: ptr, slot: slot, reqId: reqId, op: op, flags: flags,
            arg0: arg0, arg1: UInt32(bulkBytes.count), arg2: bulkOff, payload: payload
        )
        let newHead = cmdHead &+ 1
        cmdHead = newHead
        cmdsSent &+= 1
        OSMemoryBarrier()
        Self.storeU64(ptr, Self.offH2GCmdHdr + 0x18, bulkHead)
        Self.storeU32(ptr, Self.offH2GCmdHdr + 0x10, newHead)
        Self.storeU32(ptr, Self.offH2GCmdHdr + 0x14, newHead)
        OSMemoryBarrier()
        cmdLock.unlock()

        wakeReader()
        ringDoorbell(tag: 0xa5)

        let timeout = DispatchTime.now() + .milliseconds(max(1, timeoutMs))
        if waiter.sem.wait(timeout: timeout) == .timedOut {
            waitersLock.lock()
            let completed = waiters.removeValue(forKey: reqId)?.waiter.result
            waitersLock.unlock()
            if let completed { return completed }
            return ShmCmdResult(
                ok: false, status: -110, arg0: 0, arg1: 0, guestTimestampNs: 0,
                data: Data("{\"ok\":false,\"error\":\"bulk chunk timed out\"}".utf8),
                roundTripUs: Double(DispatchTime.now().uptimeNanoseconds &- startNs) / 1000.0
            )
        }
        return waiter.result ?? ShmCmdResult(
            ok: false, status: -5, arg0: 0, arg1: 0, guestTimestampNs: 0, data: Data(),
            roundTripUs: Double(DispatchTime.now().uptimeNanoseconds &- startNs) / 1000.0
        )
    }

    // MARK: - Live Telemetry (Seqlock) & 32 KiB Log Ring

    func readTelemetry() -> ShmTelemetry? {
        guard let ptr = currentBasePtr() else { return nil }
        OSMemoryBarrier()
        let gMagic = Self.loadU32(ptr, Self.offG2HHdr + 0x00)
        guard gMagic == Self.vshmMagic else { return nil }

        // Seqlock read loop (3 tries max so a live writer never stalls the UI)
        for _ in 0..<3 {
            let s0 = Self.loadU32(ptr, Self.offG2HHdr + 0x80)
            OSMemoryBarrier()
            if (s0 & 1) != 0 {
                sched_yield()
                continue
            }
            let guestState = Self.loadU32(ptr, Self.offG2HHdr + 0x0c)
            let guestCaps = Self.loadU32(ptr, Self.offG2HHdr + 0x10)
            let bootEpoch = Self.loadU32(ptr, Self.offG2HHdr + 0x14)
            let cmdTail = Self.loadU32(ptr, Self.offG2HHdr + 0x18)
            let evHead = Self.loadU32(ptr, Self.offG2HHdr + 0x1c)
            let bulkTail = Self.loadU64(ptr, Self.offG2HHdr + 0x20)
            let logHead = Self.loadU64(ptr, Self.offG2HHdr + 0x28)
            let openTouchNs = Self.loadU64(ptr, Self.offG2HHdr + 0x38)

            let flags = Self.loadU32(ptr, Self.offG2HHdr + 0x84)
            let fgPid = Self.loadU32(ptr, Self.offG2HHdr + 0x88)
            let runCnt = Self.loadU32(ptr, Self.offG2HHdr + 0x8c)
            let appLim = Self.loadU32(ptr, Self.offG2HHdr + 0x90)
            let presentCnt = Self.loadU32(ptr, Self.offG2HHdr + 0x94)
            let guestNow = Self.loadU64(ptr, Self.offG2HHdr + 0x98)
            let fgApp = Self.loadFixedCString(ptr, Self.offG2HHdr + 0xa0, maxLen: 32)
            let modeName = Self.loadFixedCString(ptr, Self.offG2HHdr + 0xc0, maxLen: 32)

            let dTail = Self.loadU32(ptr, Self.offG2HDisplayAck + 0x0c)
            let dLastSeq = Self.loadU32(ptr, Self.offG2HDisplayAck + 0x10)
            let dMode = Self.loadU32(ptr, Self.offG2HDisplayAck + 0x14)
            let dFlags = Self.loadU32(ptr, Self.offG2HDisplayAck + 0x18)
            let dTouchNs = Self.loadU64(ptr, Self.offG2HDisplayAck + 0x20)

            OSMemoryBarrier()
            let s1 = Self.loadU32(ptr, Self.offG2HHdr + 0x80)
            if s0 == s1 {
                return ShmTelemetry(
                    guestState: guestState,
                    guestCaps: guestCaps,
                    bootEpoch: bootEpoch,
                    cmdTail: cmdTail,
                    evHead: evHead,
                    bulkTail: bulkTail,
                    logHead: logHead,
                    flags: flags,
                    locked: (flags & Self.tfLocked) != 0,
                    opened: (flags & Self.tfOpened) != 0,
                    pinSet: (flags & Self.tfPinSet) != 0,
                    covers: (flags & Self.tfCovers) != 0,
                    asleep: (flags & Self.tfAsleep) != 0,
                    focused: (flags & Self.tfFocused) != 0,
                    agentPaired: (flags & Self.tfAgentPaired) != 0,
                    agentOn: (flags & Self.tfAgentOn) != 0,
                    homeReady: (flags & Self.tfHomeReady) != 0,
                    fgPid: fgPid,
                    runningCount: runCnt,
                    appLimit: appLim,
                    presentCount: presentCnt,
                    guestNowNs: guestNow,
                    fgApp: fgApp,
                    modeName: modeName,
                    displayTouchTail: dTail,
                    displayLastTouchSeq: dLastSeq,
                    displayUiMode: dMode,
                    displayUiFlags: dFlags,
                    displayLastTouchGuestNs: dTouchNs,
                    openLastTouchGuestNs: openTouchNs
                )
            }
        }
        return nil
    }

    @discardableResult
    func drainLogs(to logFileURL: URL, maxLogBytes: Int = 2 * 1024 * 1024) -> Int {
        logLock.lock()
        defer { logLock.unlock() }
        guard let ptr = currentBasePtr() else { return 0 }
        OSMemoryBarrier()
        guard Self.loadU32(ptr, Self.offG2HHdr + 0x00) == Self.vshmMagic else { return 0 }
        let head = Self.loadU64(ptr, Self.offG2HHdr + 0x28)
        if head == logTail { return 0 }
        var tail = logTail
        if head < tail || head &- tail > UInt64(Self.logRingBytes) {
            tail = head > UInt64(Self.logRingBytes) ? head &- UInt64(Self.logRingBytes) : 0
        }
        let count = Int(head &- tail)
        guard count > 0 else { return 0 }
        let mask = Self.logRingBytes - 1
        let start = Int(tail & UInt64(mask))
        let first = min(Self.logRingBytes - start, count)
        var chunk = Data(bytes: ptr + Self.offG2HLogRing + start, count: first)
        if first < count {
            chunk.append(Data(bytes: ptr + Self.offG2HLogRing, count: count - first))
        }
        OSMemoryBarrier()
        // Verify head didn't lap tail while copying
        let headAfter = Self.loadU64(ptr, Self.offG2HHdr + 0x28)
        if headAfter &- tail > UInt64(Self.logRingBytes) {
            logTail = headAfter &- UInt64(Self.logRingBytes)
        } else {
            logTail = head
        }
        Self.appendLogData(chunk, to: logFileURL, maxBytes: maxLogBytes)
        return chunk.count
    }

    func statsSnapshot() -> [String: Any] {
        let t = readTelemetry()
        stateLock.lock()
        let attached = basePtr != nil
        let sess = sessionId
        let tSeq = touchSeq
        let cHead = cmdHead
        let cSent = cmdsSent
        let cDone = cmdsDone
        let bBytes = bulkBytesSent
        stateLock.unlock()

        var out: [String: Any] = [
            "attached": attached,
            "sessionId": sess,
            "displayReady": isDisplayReady,
            "guestReady": isGuestReady,
            "touchFramesSent": tSeq,
            "cmdHead": cHead,
            "cmdsSent": cSent,
            "cmdsDone": cDone,
            "bulkBytesSent": bBytes,
        ]
        if let t {
            out["guestState"] = t.guestState
            out["guestCaps"] = t.guestCaps
            out["bootEpoch"] = t.bootEpoch
            out["cmdTail"] = t.cmdTail
            out["evHead"] = t.evHead
            out["bulkTail"] = t.bulkTail
            out["logHead"] = t.logHead
            out["locked"] = t.locked
            out["opened"] = t.opened
            out["pinSet"] = t.pinSet
            out["covers"] = t.covers
            out["asleep"] = t.asleep
            out["focused"] = t.focused
            out["agentPaired"] = t.agentPaired
            out["agentOn"] = t.agentOn
            out["fgApp"] = t.fgApp
            out["fgPid"] = t.fgPid
            out["mode"] = t.modeName
            out["displayTouchTail"] = t.displayTouchTail
            out["displayLastTouchSeq"] = t.displayLastTouchSeq
            out["displayUiMode"] = t.displayUiMode
            out["displayUiFlags"] = t.displayUiFlags
            out["displayLastTouchGuestNs"] = t.displayLastTouchGuestNs
            out["openLastTouchGuestNs"] = t.openLastTouchGuestNs
        }
        return out
    }

    // MARK: - Background Event Reader Thread

    private func wakeReader() {
        readerWakeCond.lock()
        readerWakeCond.signal()
        readerWakeCond.unlock()
    }

    private func readerLoop() {
        defer { readerDoneSem.signal() }
        while true {
            stateLock.lock()
            let stop = readerShouldStop
            let ptr = basePtr
            let sess = sessionId
            stateLock.unlock()

            if stop || ptr == nil {
                break
            }
            if let ptr {
                drainEventsOnce(ptr: ptr, expectedSession: sess)
            }

            waitersLock.lock()
            let hasWaiters = !waiters.isEmpty || !lateHandlers.isEmpty
            waitersLock.unlock()

            if hasWaiters {
                // Sub-50 us adaptive backoff while synchronous requests are in flight
                usleep(40)
            } else {
                readerWakeCond.lock()
                if !shouldStopNow() {
                    // Host RPCs signal `readerWakeCond` immediately via `wakeReader()`;
                    // when no requests are in flight, a 50 ms poll (20 Hz) keeps idle CPU near zero.
                    _ = readerWakeCond.wait(until: Date(timeIntervalSinceNow: 0.050))
                }
                readerWakeCond.unlock()
            }
        }
    }

    private func shouldStopNow() -> Bool {
        stateLock.lock()
        defer { stateLock.unlock() }
        return readerShouldStop
    }

    private func drainEventsOnce(ptr: UnsafeMutableRawPointer, expectedSession: UInt32) {
        OSMemoryBarrier()
        guard Self.loadU32(ptr, Self.offG2HHdr + 0x00) == Self.vshmMagic,
              Self.loadU32(ptr, Self.offG2HHdr + 0x08) == expectedSession else {
            return
        }
        let head = Self.loadU32(ptr, Self.offG2HHdr + 0x1c)
        if head == evTail { return }
        if head &- evTail > UInt32(Self.eventRingCap) {
            evTail = head &- UInt32(Self.eventRingCap)
        }

        while evTail != head {
            OSMemoryBarrier()
            let slot = Int(evTail & UInt32(Self.eventRingCap - 1))
            let base = Self.offG2HEventRing + slot * Self.eventBytes
            let kind = Self.loadU16(ptr, base + 0x04)
            let flags = Self.loadU16(ptr, base + 0x06)
            let reqId = Self.loadU32(ptr, base + 0x08)
            let status = Int32(bitPattern: Self.loadU32(ptr, base + 0x0c))
            let arg0 = Self.loadU32(ptr, base + 0x10)
            let arg1 = Self.loadU32(ptr, base + 0x14)
            let guestTs = Self.loadU64(ptr, base + 0x18)
            let plen = min(Int(Self.loadU16(ptr, base + 0x20)), Self.eventPayloadMax)

            var payload: Data
            if (flags & Self.evFlagLargeResp) != 0 {
                let len = min(Int(arg0), Self.largeRespBytes)
                let seqBefore = Self.loadU32(ptr, Self.offG2HHdr + 0x34)
                OSMemoryBarrier()
                payload = len > 0 ? Data(bytes: ptr + Self.offG2HLargeResp, count: len) : Data()
                OSMemoryBarrier()
                let seqAfter = Self.loadU32(ptr, Self.offG2HHdr + 0x34)
                if seqBefore != arg1 || seqAfter != arg1 {
                    payload = Data("{\"ok\":false,\"error\":\"large response superseded\"}".utf8)
                } else {
                    // Data owns a copy now. The guest can reuse its large
                    // response window without changing either caller's bytes.
                    Self.storeU32(ptr, Self.offH2GCmdHdr + Self.h2gLargeAckOffset, arg1)
                    OSMemoryBarrier()
                    if Self.loadU32(ptr, Self.offH2GCmdHdr + 0x10) != Self.loadU32(ptr, Self.offG2HHdr + 0x18) {
                        ringDoorbell(tag: 0xa5)
                    }
                }
            } else {
                payload = plen > 0 ? Data(bytes: ptr + base + 0x24, count: plen) : Data()
            }

            evTail = evTail &+ 1
            if kind == Self.evCmdDone && reqId != 0 {
                let now = DispatchTime.now().uptimeNanoseconds
                waitersLock.lock()
                let entry = waiters.removeValue(forKey: reqId)
                let late = entry == nil ? lateHandlers.removeValue(forKey: reqId) : nil
                waitersLock.unlock()
                cmdsDone &+= 1
                if let entry {
                    let rttUs = Double(now &- entry.sentAtNs) / 1000.0
                    entry.waiter.result = ShmCmdResult(
                        ok: status >= 0,
                        status: status,
                        arg0: arg0,
                        arg1: arg1,
                        guestTimestampNs: guestTs,
                        data: payload,
                        roundTripUs: rttUs
                    )
                    entry.waiter.sem.signal()
                } else if let late, late.session == nil || late.session == expectedSession {
                    let lateResult = ShmCmdResult(
                        ok: status >= 0,
                        status: status,
                        arg0: arg0,
                        arg1: arg1,
                        guestTimestampNs: guestTs,
                        data: payload,
                        roundTripUs: 0
                    )
                    DispatchQueue.global(qos: .userInitiated).async {
                        late.handler(lateResult)
                    }
                }
            }
        }
    }

    // MARK: - Little-Endian Unaligned-Safe Memory Helpers & Log Append

    @inline(__always)
    private static func loadU16(_ base: UnsafeMutableRawPointer, _ offset: Int) -> UInt16 {
        UInt16(littleEndian: base.loadUnaligned(fromByteOffset: offset, as: UInt16.self))
    }

    @inline(__always)
    private static func loadU32(_ base: UnsafeMutableRawPointer, _ offset: Int) -> UInt32 {
        UInt32(littleEndian: base.loadUnaligned(fromByteOffset: offset, as: UInt32.self))
    }

    @inline(__always)
    private static func loadU64(_ base: UnsafeMutableRawPointer, _ offset: Int) -> UInt64 {
        UInt64(littleEndian: base.loadUnaligned(fromByteOffset: offset, as: UInt64.self))
    }

    @inline(__always)
    private static func storeU8(_ base: UnsafeMutableRawPointer, _ offset: Int, _ val: UInt8) {
        base.storeBytes(of: val, toByteOffset: offset, as: UInt8.self)
    }

    @inline(__always)
    private static func storeU16(_ base: UnsafeMutableRawPointer, _ offset: Int, _ val: UInt16) {
        base.storeBytes(of: val.littleEndian, toByteOffset: offset, as: UInt16.self)
    }

    @inline(__always)
    private static func storeU32(_ base: UnsafeMutableRawPointer, _ offset: Int, _ val: UInt32) {
        base.storeBytes(of: val.littleEndian, toByteOffset: offset, as: UInt32.self)
    }

    @inline(__always)
    private static func storeU64(_ base: UnsafeMutableRawPointer, _ offset: Int, _ val: UInt64) {
        base.storeBytes(of: val.littleEndian, toByteOffset: offset, as: UInt64.self)
    }

    private static func loadFixedCString(_ base: UnsafeMutableRawPointer, _ offset: Int, maxLen: Int) -> String {
        var bytes: [UInt8] = []
        bytes.reserveCapacity(maxLen)
        for i in 0..<maxLen {
            let b = base.load(fromByteOffset: offset + i, as: UInt8.self)
            if b == 0 { break }
            bytes.append(b)
        }
        return String(decoding: bytes, as: UTF8.self)
    }

    private static func appendLogData(_ data: Data, to url: URL, maxBytes: Int) {
        guard !data.isEmpty else { return }
        let fm = FileManager.default
        try? fm.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        if !fm.fileExists(atPath: url.path) {
            fm.createFile(atPath: url.path, contents: nil)
        }
        if let attrs = try? fm.attributesOfItem(atPath: url.path),
           let size = attrs[.size] as? NSNumber,
           size.intValue + data.count > maxBytes,
           let existing = try? Data(contentsOf: url) {
            let keep = existing.suffix(maxBytes / 2)
            var next = Data(keep)
            next.append(data)
            try? next.write(to: url, options: .atomic)
            return
        }
        guard let fh = try? FileHandle(forUpdating: url) else { return }
        defer { try? fh.close() }
        _ = try? fh.seekToEnd()
        try? fh.write(contentsOf: data)
    }
}
