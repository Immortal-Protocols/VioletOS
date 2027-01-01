// Per-support-directory single-instance lock, PID identity tracking, and safe startup orphan reaping.
// Pure Darwin + Foundation so standalone host tests can compile it without AppKit.
import Darwin
import Foundation

final class EmulatorProcessGuard {
    struct PIDRecord: Codable, Equatable {
        var supervisorPid: Int32
        var qemuPid: Int32
        var qemuPgid: Int32
        var qemuStartTimeUsec: UInt64
        var diskPath: String
        var qmpSocketPath: String
        var sessionDir: String
        var sessionUUID: String

        init(
            supervisorPid: Int32 = 0,
            qemuPid: Int32,
            qemuPgid: Int32,
            qemuStartTimeUsec: UInt64,
            diskPath: String,
            qmpSocketPath: String,
            sessionDir: String,
            sessionUUID: String
        ) {
            self.supervisorPid = supervisorPid
            self.qemuPid = qemuPid
            self.qemuPgid = qemuPgid
            self.qemuStartTimeUsec = qemuStartTimeUsec
            self.diskPath = diskPath
            self.qmpSocketPath = qmpSocketPath
            self.sessionDir = sessionDir
            self.sessionUUID = sessionUUID
        }

        enum CodingKeys: String, CodingKey {
            case supervisorPid, qemuPid, qemuPgid, qemuStartTimeUsec
            case diskPath, qmpSocketPath, sessionDir, sessionUUID
        }

        init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            supervisorPid = try c.decodeIfPresent(Int32.self, forKey: .supervisorPid) ?? 0
            qemuPid = try c.decode(Int32.self, forKey: .qemuPid)
            qemuPgid = try c.decodeIfPresent(Int32.self, forKey: .qemuPgid) ?? 0
            qemuStartTimeUsec = try c.decode(UInt64.self, forKey: .qemuStartTimeUsec)
            diskPath = try c.decode(String.self, forKey: .diskPath)
            qmpSocketPath = try c.decodeIfPresent(String.self, forKey: .qmpSocketPath) ?? ""
            sessionDir = try c.decodeIfPresent(String.self, forKey: .sessionDir) ?? ""
            sessionUUID = try c.decodeIfPresent(String.self, forKey: .sessionUUID) ?? ""
        }
    }

    enum ReapOutcome: Equatable {
        case none
        case staleCleaned
        case reaped(pid: pid_t)
        case skippedOwnedByLiveInstance
    }

    private static let allowedExecutables: Set<String> = [
        "qemu-system-aarch64",
        "emulator-supervisor",
    ]
    private static let zombieStatus: UInt32 = 5 // SZOMB in <sys/proc.h>

    let supportDirectory: URL
    var emulatorDirectory: URL { supportDirectory.appendingPathComponent("emulator", isDirectory: true) }
    var lockFileURL: URL { emulatorDirectory.appendingPathComponent("instance.lock") }
    var pidFileURL: URL { emulatorDirectory.appendingPathComponent("qemu.pid.json") }

    private let lock = NSLock()
    private var lockFD: Int32 = -1

    init(supportDirectory: URL) {
        self.supportDirectory = supportDirectory
    }

    deinit {
        releaseInstanceLock()
    }

    /// Acquire a non-blocking exclusive `flock` on `<support>/emulator/instance.lock` with `FD_CLOEXEC`.
    /// Returns `false` if another live Violet Agent owns this support directory.
    @discardableResult
    func acquireInstanceLock() throws -> Bool {
        lock.lock()
        defer { lock.unlock() }
        if lockFD >= 0 { return true }

        let fm = FileManager.default
        try fm.createDirectory(at: emulatorDirectory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])

        let fd = Darwin.open(lockFileURL.path, O_CREAT | O_RDWR | O_NOFOLLOW | O_CLOEXEC, 0o600)
        guard fd >= 0 else {
            throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
        }
        _ = Darwin.fcntl(fd, F_SETFD, FD_CLOEXEC)
        if flock(fd, LOCK_EX | LOCK_NB) != 0 {
            let err = errno
            Darwin.close(fd)
            if err == EWOULDBLOCK || err == EAGAIN {
                return false
            }
            throw POSIXError(POSIXErrorCode(rawValue: err) ?? .EIO)
        }
        lockFD = fd
        return true
    }

    func releaseInstanceLock() {
        lock.lock()
        let fd = lockFD
        lockFD = -1
        lock.unlock()
        if fd >= 0 {
            Darwin.close(fd)
        }
    }

    func readPIDRecord() -> PIDRecord? {
        guard let data = try? Data(contentsOf: pidFileURL) else { return nil }
        return try? JSONDecoder().decode(PIDRecord.self, from: data)
    }

    func writePIDRecord(_ record: PIDRecord) throws {
        let fm = FileManager.default
        try fm.createDirectory(at: emulatorDirectory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let data = try JSONEncoder().encode(record)
        let tmp = emulatorDirectory.appendingPathComponent(".qemu.pid.\(UUID().uuidString).tmp")
        guard fm.createFile(atPath: tmp.path, contents: data, attributes: [.posixPermissions: 0o600]) else {
            throw CocoaError(.fileWriteUnknown)
        }
        if Darwin.rename(tmp.path, pidFileURL.path) != 0 {
            let err = errno
            try? fm.removeItem(at: tmp)
            throw POSIXError(POSIXErrorCode(rawValue: err) ?? .EIO)
        }
    }

    func removePIDRecord(matchingSessionUUID: String? = nil) {
        if let expected = matchingSessionUUID, !expected.isEmpty {
            guard readPIDRecord()?.sessionUUID == expected else { return }
        }
        try? FileManager.default.removeItem(at: pidFileURL)
    }

    /// Check `<support>/emulator/qemu.pid.json` and safely terminate an orphaned QEMU/supervisor
    /// belonging ONLY to this support directory's `expectedDiskURL`.
    @discardableResult
    func reapOrphanIfNeeded(expectedDiskURL: URL) -> ReapOutcome {
        do {
            guard try acquireInstanceLock() else {
                return .skippedOwnedByLiveInstance
            }
        } catch {
            return .skippedOwnedByLiveInstance
        }

        let fm = FileManager.default
        guard fm.fileExists(atPath: pidFileURL.path) else {
            return .none
        }
        guard let record = readPIDRecord() else {
            try? fm.removeItem(at: pidFileURL)
            return .staleCleaned
        }

        guard Self.matchesDiskPath(record.diskPath, expectedDiskURL: expectedDiskURL) else {
            // Foreign disk path in our own support directory's stale file: never signal foreign PIDs.
            removePIDRecord(matchingSessionUUID: record.sessionUUID.isEmpty ? nil : record.sessionUUID)
            return .staleCleaned
        }

        var reapedPID: pid_t? = nil
        let myPID = getpid()

        if record.qemuPid > 1,
           record.qemuPid != myPID,
           Self.verifyTargetProcess(
               pid: record.qemuPid,
               expectedStartTimeUsec: record.qemuStartTimeUsec,
               requiredDiskPath: record.diskPath
           ) {
            terminateProcess(
                pid: record.qemuPid,
                pgid: record.qemuPgid,
                expectedStartTimeUsec: record.qemuStartTimeUsec,
                qmpSocketPath: record.qmpSocketPath
            )
            reapedPID = record.qemuPid
        }

        if record.supervisorPid > 1,
           record.supervisorPid != myPID,
           Self.verifySupervisorProcess(
               pid: record.supervisorPid,
               requiredDiskPath: record.diskPath,
               requiredSessionUUID: record.sessionUUID
           ) {
            if let supStart = Self.processStartTimeUsec(pid: record.supervisorPid) {
                // Give supervisor a short beat to exit on its own after QEMU died before escalating.
                if !Self.waitUntilDead(pid: record.supervisorPid, expectedStartTimeUsec: supStart, timeout: 0.25) {
                    terminateProcess(
                        pid: record.supervisorPid,
                        pgid: 0,
                        expectedStartTimeUsec: supStart,
                        qmpSocketPath: ""
                    )
                    if reapedPID == nil {
                        reapedPID = record.supervisorPid
                    }
                }
            }
        }

        Self.cleanTempSessionDir(record.sessionDir)
        removePIDRecord(matchingSessionUUID: record.sessionUUID.isEmpty ? nil : record.sessionUUID)

        if let reapedPID {
            return .reaped(pid: reapedPID)
        }
        return .staleCleaned
    }

    private func terminateProcess(pid: pid_t, pgid: Int32, expectedStartTimeUsec: UInt64, qmpSocketPath: String) {
        if !qmpSocketPath.isEmpty {
            let qmpDeadline = DispatchTime.now() + 1.5
            _ = EmulatorQMP.quit(socketURL: URL(fileURLWithPath: qmpSocketPath), timeout: 1.5)
            let remaining = Self.remainingSeconds(until: qmpDeadline)
            if Self.waitUntilDead(pid: pid, expectedStartTimeUsec: expectedStartTimeUsec, timeout: max(0.05, remaining)) {
                return
            }
        }

        let safePgid = (pgid > 1 && pgid == pid && pgid != getpgrp()) ? pgid : 0
        if safePgid > 0 {
            _ = Darwin.kill(-safePgid, SIGTERM)
        }
        _ = Darwin.kill(pid, SIGTERM)
        if Self.waitUntilDead(pid: pid, expectedStartTimeUsec: expectedStartTimeUsec, timeout: 1.0) {
            return
        }

        if safePgid > 0 {
            _ = Darwin.kill(-safePgid, SIGKILL)
        }
        _ = Darwin.kill(pid, SIGKILL)
        _ = Self.waitUntilDead(pid: pid, expectedStartTimeUsec: expectedStartTimeUsec, timeout: 2.0)
    }

    // MARK: - Process Identity & Inspection

    static func processStartTimeUsec(pid: pid_t) -> UInt64? {
        guard pid > 0 else { return nil }
        var info = proc_bsdinfo()
        let size = Int32(MemoryLayout<proc_bsdinfo>.stride)
        let rc = proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &info, size)
        guard rc == size,
              info.pbi_uid == getuid(),
              info.pbi_status != zombieStatus,
              info.pbi_start_tvsec > 0 else {
            return nil
        }
        return info.pbi_start_tvsec &* 1_000_000 &+ info.pbi_start_tvusec
    }

    static func processExecutableAndArgs(pid: pid_t) -> (executablePath: String, args: [String])? {
        guard pid > 1 else { return nil }
        var mib: [Int32] = [CTL_KERN, KERN_PROCARGS2, pid]
        for _ in 0..<3 {
            var size = 0
            guard Darwin.sysctl(&mib, 3, nil, &size, nil, 0) == 0, size >= 4 else {
                return nil
            }
            var buf = [UInt8](repeating: 0, count: size + 256)
            var actual = buf.count
            if Darwin.sysctl(&mib, 3, &buf, &actual, nil, 0) != 0 {
                if errno == ENOMEM { continue }
                return nil
            }
            guard actual >= 4 else { return nil }
            let argc = buf.withUnsafeBytes { $0.load(as: Int32.self) }
            guard argc > 0 else { return nil }

            var idx = 4
            func readCString() -> String? {
                guard idx < actual else { return nil }
                let start = idx
                while idx < actual && buf[idx] != 0 { idx += 1 }
                let s = String(decoding: buf[start..<idx], as: UTF8.self)
                if idx < actual { idx += 1 }
                return s
            }

            guard let execPath = readCString(), !execPath.isEmpty else { return nil }
            while idx < actual && buf[idx] == 0 { idx += 1 }

            var args: [String] = []
            args.reserveCapacity(Int(min(argc, 512)))
            for _ in 0..<argc {
                guard let arg = readCString() else { break }
                args.append(arg)
            }
            return (execPath, args)
        }
        return nil
    }

    static func verifyTargetProcess(pid: pid_t, expectedStartTimeUsec: UInt64, requiredDiskPath: String) -> Bool {
        guard expectedStartTimeUsec > 0,
              let liveStart = processStartTimeUsec(pid: pid),
              liveStart == expectedStartTimeUsec,
              let proc = processExecutableAndArgs(pid: pid) else {
            return false
        }
        let execName = URL(fileURLWithPath: proc.executablePath).lastPathComponent
        guard allowedExecutables.contains(execName) else {
            return false
        }
        return argsContainDiskPath(proc.args, diskPath: requiredDiskPath)
    }

    static func verifySupervisorProcess(pid: pid_t, requiredDiskPath: String, requiredSessionUUID: String) -> Bool {
        guard !requiredSessionUUID.isEmpty,
              processStartTimeUsec(pid: pid) != nil,
              let proc = processExecutableAndArgs(pid: pid) else {
            return false
        }
        let execName = URL(fileURLWithPath: proc.executablePath).lastPathComponent
        guard execName == "emulator-supervisor" else { return false }
        return argsContainDiskPath(proc.args, diskPath: requiredDiskPath)
            && proc.args.contains { $0 == requiredSessionUUID || $0.contains(requiredSessionUUID) }
    }

    static func waitUntilDead(pid: pid_t, expectedStartTimeUsec: UInt64? = nil, timeout: TimeInterval) -> Bool {
        guard pid > 1 else { return true }
        let deadline = DispatchTime.now() + max(0, timeout)
        while true {
            if Darwin.kill(pid, 0) != 0 && errno == ESRCH {
                return true
            }
            var info = proc_bsdinfo()
            let size = Int32(MemoryLayout<proc_bsdinfo>.stride)
            let rc = proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &info, size)
            if rc != size || info.pbi_status == zombieStatus {
                return true
            }
            if let expectedStartTimeUsec, expectedStartTimeUsec > 0 {
                let liveStart = info.pbi_start_tvsec &* 1_000_000 &+ info.pbi_start_tvusec
                if liveStart != expectedStartTimeUsec {
                    return true
                }
            }
            if DispatchTime.now() >= deadline {
                return false
            }
            usleep(20_000)
        }
    }

    static func cleanTempSessionDir(_ path: String) {
        let trimmed = path.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        let tmpRoot = FileManager.default.temporaryDirectory.resolvingSymlinksInPath().standardizedFileURL
        let target = URL(fileURLWithPath: trimmed, isDirectory: true).resolvingSymlinksInPath().standardizedFileURL
        guard target.lastPathComponent.hasPrefix("violet-emulator-"),
              target.deletingLastPathComponent().path == tmpRoot.path else {
            return
        }
        try? FileManager.default.removeItem(at: target)
    }

    private static func matchesDiskPath(_ recordPath: String, expectedDiskURL: URL) -> Bool {
        guard !recordPath.isEmpty else { return false }
        let a = URL(fileURLWithPath: recordPath).standardizedFileURL
        let b = expectedDiskURL.standardizedFileURL
        if a.path == b.path { return true }
        return a.resolvingSymlinksInPath().path == b.resolvingSymlinksInPath().path
    }

    private static func argsContainDiskPath(_ args: [String], diskPath: String) -> Bool {
        guard !diskPath.isEmpty else { return false }
        let resolved = URL(fileURLWithPath: diskPath).resolvingSymlinksInPath().path
        let candidates = Set([
            diskPath,
            diskPath.replacingOccurrences(of: ",", with: ",,"),
            resolved,
            resolved.replacingOccurrences(of: ",", with: ",,"),
        ])
        return args.contains { arg in
            candidates.contains { arg.contains($0) }
        }
    }

    private static func remainingSeconds(until deadline: DispatchTime) -> TimeInterval {
        let nowNs = DispatchTime.now().uptimeNanoseconds
        let endNs = deadline.uptimeNanoseconds
        if nowNs >= endNs { return 0 }
        return TimeInterval(endNs - nowNs) / 1_000_000_000.0
    }
}

/// A checkout image needs the Mac's build tools. The signed app compiler's
/// Python cannot load pip's lxml extension, and its linker uses a reduced SDK.
enum CheckoutImageBuild {
    // Pre-VSHM images can draw Home into RAM without ever connecting to the
    // Mac display or command ring. Allow slow boots and compatible older builds.
    static func needsUpdate(healthyForMs: Int, displayReady: Bool, guestReady: Bool) -> Bool {
        healthyForMs >= 5000 && !displayReady && !guestReady
    }

    static func run(repo: URL, log: URL) throws -> Int32 {
        let process = Process()
        process.currentDirectoryURL = repo
        process.executableURL = URL(fileURLWithPath: "/usr/bin/make")
        // Recheck even an existing .deps stamp left by the old Terminal command.
        process.arguments = ["-W", "tools/requirements-sel4.txt", "qemu-image"]
        var env = ProcessInfo.processInfo.environment
        env["VIOLET_HERMETIC_TOOLCHAIN"] = "0"
        env["PATH"] = ["/opt/homebrew/opt/python@3.12/libexec/bin", "/opt/homebrew/bin",
                       "/usr/local/bin", NSHomeDirectory() + "/.cargo/bin",
                       env["PATH"] ?? "/usr/bin:/bin:/usr/sbin:/sbin"].joined(separator: ":")
        process.environment = env
        process.standardInput = FileHandle.nullDevice
        let fd = Darwin.open(log.path, O_CREAT | O_WRONLY | O_TRUNC | O_NOFOLLOW | O_CLOEXEC, 0o600)
        guard fd >= 0 else { throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO) }
        let output = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        process.standardOutput = output
        process.standardError = output
        try process.run()
        process.waitUntilExit()
        return process.terminationStatus
    }
}
