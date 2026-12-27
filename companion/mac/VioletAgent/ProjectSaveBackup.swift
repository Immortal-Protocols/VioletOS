import Foundation
import CryptoKit
import Darwin

/// A trusted adapter must pin the authenticated device and installed package and
/// keep its writers stopped for this entire synchronous operation. A partial
/// listing, unsupported entry or unavailable volume must throw, never return [].
/// No generic Mac file access or device transport is implied by this interface.
protocol ProjectSaveSession {
    var target: ProjectSaveBackup.Target { get }
    func readAll() throws -> [ProjectSaveBackup.Entry]
    /// Compare and replace the entire namespace durably or leave it unchanged.
    /// A loop of per-file writes or uninstall/reinstall cannot satisfy this.
    func replaceAtomically(expected: [ProjectSaveBackup.Entry], with: [ProjectSaveBackup.Entry]) throws
}

/// Source rollback never rewinds saves. Only an explicit recovery of a selected
/// backup may replace them, after securing a separate undo copy of current progress.
final class ProjectSaveBackup {
    struct Target: Codable, Equatable {
        let projectID: UUID
        let deviceID: String
        let packageName: String
    }

    /// Path relative to /data, including the owning package. nil denotes a
    /// directory, distinct from an empty file. Include all parent directories.
    /// Mode is permission bits only. Reject links and non-UTF8 names at export.
    struct Entry: Codable, Equatable {
        let path: String
        let mode: UInt16
        let bytes: Data?
    }

    struct Receipt: Codable, Equatable {
        let id: UUID
        let target: Target
        let createdAt: Date
    }

    enum Failure: Error {
        case invalidTarget, invalidSnapshot, unsafeDirectory, invalidBackup, emptyRecovery
        case progressChanged, verificationFailed
        // Preserve the recovery handle even if installation or recovery fails.
        case operationFailed(backup: Receipt, cause: Error)
    }

    private struct Archive: Codable, Equatable {
        let receipt: Receipt
        let entries: [Entry]
    }

    private let directory: FileHandle
    private let key: SymmetricKey
    // Local memory budget. Larger exports must fail closed, never truncate.
    private static let maxSize = 64 * 1024 * 1024

    /// Supply a persistent private key and a dedicated, app-owned directory
    /// outside project workspaces. Never generate a replacement key on read.
    init(root: URL, key: SymmetricKey) throws {
        let root = root.standardizedFileURL
        guard key.bitCount == 256, root.isFileURL,
              root.resolvingSymlinksInPath().path == root.path else { throw Failure.unsafeDirectory }
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true,
                                               attributes: [.posixPermissions: 0o700])
        let fd = open(root.path, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC)
        guard fd >= 0 else { throw Failure.unsafeDirectory }
        directory = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        self.key = key
        var info = stat()
        guard fstat(fd, &info) == 0, info.st_uid == geteuid(), info.st_mode & 0o077 == 0,
              root.resolvingSymlinksInPath().path == root.path else { throw Failure.unsafeDirectory }
    }

    /// Persist the receipt with the rollback record before starting the install.
    /// A failed backup or a changed device snapshot never reaches this closure.
    func rollback(target: Target, session: ProjectSaveSession,
                  recordBackup: (Receipt) throws -> Void, install: () throws -> Void) throws -> Receipt {
        try protect(target: target, session: session, recordBackup: recordBackup) { current in
            try install()
            guard try self.snapshot(target, session) == current else { throw Failure.progressChanged }
        }
    }

    /// Call only on owner approval for this specific receipt. Returns the backup
    /// of the displaced state so later progress remains independently recoverable.
    func recover(_ selected: Receipt, session: ProjectSaveSession,
                 recordBackup: (Receipt) throws -> Void) throws -> Receipt {
        let saved = try load(selected)
        guard saved.contains(where: { $0.bytes != nil }) else { throw Failure.emptyRecovery }
        return try protect(target: selected.target, session: session, recordBackup: recordBackup) { current in
            try session.replaceAtomically(expected: current, with: saved)
            guard try self.snapshot(selected.target, session) == saved else { throw Failure.verificationFailed }
        }
    }

    private func protect(target: Target, session: ProjectSaveSession,
                         recordBackup: (Receipt) throws -> Void, action: ([Entry]) throws -> Void) throws -> Receipt {
        let current = try snapshot(target, session)
        let receipt = Receipt(id: UUID(), target: target, createdAt: Date())
        let archive = Archive(receipt: receipt, entries: current)
        let encoder = PropertyListEncoder()
        encoder.outputFormat = .binary
        let payload = try encoder.encode(archive)
        guard payload.count <= Self.maxSize,
              let sealed = try AES.GCM.seal(payload, using: key).combined else { throw Failure.invalidSnapshot }
        let fd = openat(directory.fileDescriptor, receipt.id.uuidString,
                        O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC | O_NOFOLLOW, 0o600)
        guard fd >= 0 else { throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO) }
        var verified = false
        defer {
            if !verified { _ = unlinkat(directory.fileDescriptor, receipt.id.uuidString, 0) }
        }
        let file = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        try file.write(contentsOf: sealed)
        try file.synchronize()
        try file.close()
        try directory.synchronize()
        guard try load(receipt) == current else { throw Failure.verificationFailed }
        verified = true
        do {
            // A crash after replacement must not strand the only recovery handle.
            try recordBackup(receipt)
            guard try snapshot(target, session) == current else { throw Failure.progressChanged }
            try action(current)
        } catch { throw Failure.operationFailed(backup: receipt, cause: error) }
        return receipt
    }

    private func load(_ receipt: Receipt) throws -> [Entry] {
        let fd = openat(directory.fileDescriptor, receipt.id.uuidString,
                        O_RDONLY | O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK)
        guard fd >= 0 else { throw Failure.invalidBackup }
        let file = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        defer { try? file.close() }
        var info = stat()
        guard fstat(fd, &info) == 0, info.st_mode & S_IFMT == S_IFREG, info.st_nlink == 1,
              info.st_size > 0, info.st_size <= Self.maxSize + 28,
              let data = try file.read(upToCount: Int(info.st_size)), data.count == info.st_size,
              let payload = try? AES.GCM.open(AES.GCM.SealedBox(combined: data), using: key),
              let archive = try? PropertyListDecoder().decode(Archive.self, from: payload),
              archive.receipt == receipt else { throw Failure.invalidBackup }
        return archive.entries
    }

    private func snapshot(_ target: Target, _ session: ProjectSaveSession) throws -> [Entry] {
        let owner = target.packageName
        guard target == session.target, !target.deviceID.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
              (1...12).contains(owner.utf8.count),
              owner.utf8.allSatisfy({ (97...122).contains($0) || (48...57).contains($0) || $0 == 45 || $0 == 95 }),
              owner != "networks", owner != "relay" else { throw Failure.invalidTarget }
        let entries = try session.readAll()
        guard entries.count <= 8192, session.target == target else { throw Failure.invalidSnapshot }
        var seen = Set<String>(), directories = Set<String>(), remaining = Self.maxSize
        // services/storage/vfs.rs owner_key uses the first component before '.'.
        // Reject ambiguous paths instead of silently losing any part of a save.
        for entry in entries {
            let path = entry.path
            let size = entry.bytes?.count ?? 0
            guard path.utf8.count <= 1024, size <= remaining, entry.mode & ~0o777 == 0,
                  path.utf8.elementsEqual(path.precomposedStringWithCanonicalMapping.utf8),
                  !path.contains("\\"), !path.utf8.contains(0), seen.insert(path).inserted else {
                throw Failure.invalidSnapshot
            }
            remaining -= size
            let parts = path.split(separator: "/", omittingEmptySubsequences: false)
            guard let top = parts.first, top == owner || top.hasPrefix(owner + "."),
                  parts.allSatisfy({ !$0.isEmpty && $0 != "." && $0 != ".." && $0.utf8.count <= 255 })
            else { throw Failure.invalidSnapshot }
            if entry.bytes == nil { directories.insert(path) }
        }
        for entry in entries {
            if let slash = entry.path.lastIndex(of: "/"),
               !directories.contains(String(entry.path[..<slash])) { throw Failure.invalidSnapshot }
        }
        return entries.sorted { $0.path < $1.path }
    }
}
