// PhoneTwinSync: One-way opaque mirroring engine (Physical Violet Phone -> Mac Preview).
// Zero OS feature schema coupling: mirrors only generic storage boundaries as opaque files + SHA-256
// hashes (base_commit, state_generation, /apps/* entries, optional non-secret prefs blob).
// Pure Foundation + CryptoKit + Darwin so standalone host tests compile directly with `swiftc`.
import Combine
import CryptoKit
import Darwin
import Foundation

// MARK: - Wire & State Models (Contract #48)

struct TwinAppEntry: Codable, Equatable, Hashable, Sendable {
    let path: String
    let size: UInt64
    let sha256: String

    /// Safe basename for `/apps/<name>`, or nil if the path is invalid/unsafe.
    var safeAppName: String? {
        PhoneTwinStore.validateAppPath(path)
    }
}

struct TwinManifest: Codable, Equatable, Sendable {
    let baseCommit: String
    let stateGeneration: UInt64
    let apps: [TwinAppEntry]
    let prefsSha256: String?

    enum CodingKeys: String, CodingKey {
        case baseCommit = "base_commit"
        case stateGeneration = "state_generation"
        case apps
        case prefsSha256 = "prefs_sha256"
    }

    static func parse(from json: [String: Any]) -> TwinManifest? {
        guard let baseCommit = json["base_commit"] as? String else { return nil }
        guard let generation = PhoneTwinSyncEngine.parseUInt64(json["state_generation"]) else { return nil }
        let rawApps = (json["apps"] as? [[String: Any]]) ?? []
        var parsedApps: [TwinAppEntry] = []
        parsedApps.reserveCapacity(rawApps.count)
        for row in rawApps {
            guard let path = row["path"] as? String,
                  let size = PhoneTwinSyncEngine.parseUInt64(row["size"]),
                  let sha = row["sha256"] as? String,
                  PhoneTwinStore.isValidSha256Hex(sha) else {
                return nil
            }
            parsedApps.append(TwinAppEntry(path: path, size: size, sha256: sha.lowercased()))
        }
        let prefsSha: String?
        if let rawPrefs = json["prefs_sha256"] as? String, !rawPrefs.isEmpty {
            guard PhoneTwinStore.isValidSha256Hex(rawPrefs) else { return nil }
            prefsSha = rawPrefs.lowercased()
        } else {
            prefsSha = nil
        }
        return TwinManifest(
            baseCommit: baseCommit,
            stateGeneration: generation,
            apps: parsedApps.sorted { $0.path < $1.path },
            prefsSha256: prefsSha
        )
    }
}

struct TwinPendingChange: Codable, Equatable, Sendable {
    let generation: UInt64
    let baseCommit: String
    let detectedAt: Date
}

enum TwinSyncMode: String, Codable, Equatable, Sendable {
    case stock
    case mirrored
}

struct TwinSyncMetrics: Codable, Equatable, Sendable {
    let durationMs: Double
    let manifestMs: Double
    let fetchMs: Double
    let applyMs: Double
    let filesTotal: Int
    let filesFetched: Int
    let filesDeduplicated: Int
    let bytesFetched: UInt64
    let bytesSavedByDedup: UInt64
}

struct TwinSyncStatus: Codable, Equatable, Sendable {
    var mode: TwinSyncMode = .stock
    var phoneKey: String? = nil
    var appliedGeneration: UInt64 = 0
    var appliedBaseCommit: String? = nil
    var pendingChange: TwinPendingChange? = nil
    var syncing: Bool = false
    var lastSyncedAt: Date? = nil
    var lastError: String? = nil
    var appliedAppCount: Int = 0
    var hasPrefsBlob: Bool = false
    var cachedBlobCount: Int = 0
    var cachedBlobBytes: UInt64 = 0
    var lastMetrics: TwinSyncMetrics? = nil
}

struct TwinDelta: Equatable, Sendable {
    let addedOrUpdatedApps: [TwinAppEntry]
    let removedAppNames: [String]
    let needsPrefsFetch: Bool
    let clearPrefs: Bool
    let unchangedAppCount: Int
}

enum PhoneTwinError: Error, LocalizedError, Equatable, Sendable {
    case phoneOffline(String)
    case transportSendFailed(String)
    case timeout(String)
    case invalidManifest(String)
    case unsafePath(String)
    case payloadTooLarge(String)
    case remoteError(String)
    case hashMismatch(expected: String, actual: String)
    case sizeMismatch(expected: UInt64, actual: UInt64)
    case generationDrift(expected: UInt64, actual: UInt64)
    case dirtyPreviewBlocked(String)
    case applyFailed(String)

    var errorDescription: String? {
        switch self {
        case .phoneOffline(let msg),
             .transportSendFailed(let msg),
             .timeout(let msg),
             .invalidManifest(let msg),
             .unsafePath(let msg),
             .payloadTooLarge(let msg),
             .remoteError(let msg),
             .dirtyPreviewBlocked(let msg),
             .applyFailed(let msg):
            return msg
        case .hashMismatch(let expected, let actual):
            return "SHA-256 mismatch (expected \(expected.prefix(12))…, got \(actual.prefix(12))…)."
        case .sizeMismatch(let expected, let actual):
            return "Byte size mismatch (expected \(expected), got \(actual))."
        case .generationDrift(let expected, let actual):
            return "Phone state changed mid-sync (generation \(expected) -> \(actual))."
        }
    }
}

// MARK: - Protocols for Decoupled Transport & Preview Application

protocol PhoneTwinTransport: AnyObject, Sendable {
    func sendTwinJSON(phoneKey: String, payload: [String: Any]) -> Bool
}

struct TwinAppApplyItem: Equatable, Sendable {
    let name: String
    let path: String
    let fileURL: URL
    let sha256: String
    let size: UInt64
}

struct TwinDiskState: Codable, Equatable, Sendable {
    let phoneKey: String
    let generation: UInt64
    let baseCommit: String
}

protocol PhoneTwinPreviewApplier: AnyObject, Sendable {
    func applyTwinDelta(
        addedOrUpdatedApps: [TwinAppApplyItem],
        removedAppNames: [String],
        prefsFileURL: URL?,
        clearPrefs: Bool
    ) async throws

    func resetPreviewToStock(mirroredAppNames: [String]) async throws

    func readPersistedTwinDiskState() async -> TwinDiskState?
    func writePersistedTwinDiskState(_ state: TwinDiskState?) async
}

extension PhoneTwinPreviewApplier {
    func readPersistedTwinDiskState() async -> TwinDiskState? { nil }
    func writePersistedTwinDiskState(_ state: TwinDiskState?) async {}
}

// MARK: - Content-Addressed Store & Atomic Snapshot Manager

final class PhoneTwinStore: @unchecked Sendable {
    static let maxAppBytes: UInt64 = 64 * 1024 * 1024
    static let maxPrefsBytes: UInt64 = 2 * 1024 * 1024
    static let maxManifestApps = 256

    struct PersistedState: Codable, Equatable {
        var schemaVersion: Int = 1
        var mode: TwinSyncMode = .stock
        var phoneKey: String? = nil
        var appliedGeneration: UInt64 = 0
        var appliedBaseCommit: String? = nil
        var appliedManifest: TwinManifest? = nil
        var pausedAtGeneration: UInt64? = nil
        var lastSyncedAt: Date? = nil
    }

    let supportDirectory: URL
    var twinDirectory: URL { supportDirectory.appendingPathComponent("emulator/twin", isDirectory: true) }
    var blobsDirectory: URL { twinDirectory.appendingPathComponent("blobs", isDirectory: true) }
    var activeDirectory: URL { twinDirectory.appendingPathComponent("active", isDirectory: true) }
    var previousDirectory: URL { twinDirectory.appendingPathComponent("previous", isDirectory: true) }
    var stateURL: URL { twinDirectory.appendingPathComponent("state.json") }

    private let lock = NSLock()
    private let fm = FileManager.default
    private static let encoder: JSONEncoder = {
        let enc = JSONEncoder()
        enc.outputFormatting = [.prettyPrinted, .sortedKeys]
        return enc
    }()
    private static let decoder = JSONDecoder()

    init(supportDirectory: URL) {
        self.supportDirectory = supportDirectory.standardizedFileURL
        cleanupStaleStagingDirs()
    }

    // MARK: - Validation Helpers

    static func isValidSha256Hex(_ s: String) -> Bool {
        guard s.count == 64 else { return false }
        for b in s.utf8 {
            let ok = (b >= 48 && b <= 57) || (b >= 97 && b <= 102) || (b >= 65 && b <= 70)
            if !ok { return false }
        }
        return true
    }

    static func sha256Hex(of data: Data) -> String {
        let digest = SHA256.hash(data: data)
        return digest.map { String(format: "%02x", $0) }.joined()
    }

    static func sha256Hex(ofFileAt url: URL) throws -> String {
        let handle = try FileHandle(forReadingFrom: url)
        defer { try? handle.close() }
        var hasher = SHA256()
        while true {
            let chunk = try handle.read(upToCount: 64 * 1024) ?? Data()
            if chunk.isEmpty { break }
            hasher.update(data: chunk)
        }
        return hasher.finalize().map { String(format: "%02x", $0) }.joined()
    }

    /// Validates an opaque phone app path (`/apps/<name>`). Rejects traversal, unknown dotfiles, `.tmp`, and nested slashes,
    /// while explicitly allowing `/apps/.home` and `/apps/.manifests` metadata files.
    static func validateAppPath(_ rawPath: String) -> String? {
        guard rawPath.hasPrefix("/apps/") else { return nil }
        let name = String(rawPath.dropFirst("/apps/".count))
        if name == ".home" || name == ".manifests" {
            return name
        }
        guard !name.isEmpty,
              name.utf8.count <= 96,
              !name.hasPrefix("."),
              !name.hasSuffix(".tmp"),
              !name.contains("/"),
              !name.contains("\\"),
              !name.contains("\0"),
              name != ".",
              name != ".." else {
            return nil
        }
        // Reject obvious secret/credential filenames defensively even if phone already filters them.
        let lower = name.lowercased()
        if lower.contains("key") && (lower.hasSuffix(".pem") || lower.hasSuffix(".key") || lower == "agent") {
            return nil
        }
        return name
    }

    static func validateManifest(_ manifest: TwinManifest) throws {
        guard manifest.apps.count <= maxManifestApps else {
            throw PhoneTwinError.invalidManifest("Manifest contains \(manifest.apps.count) apps (max \(maxManifestApps)).")
        }
        var seenNames = Set<String>()
        for entry in manifest.apps {
            guard let name = validateAppPath(entry.path) else {
                throw PhoneTwinError.unsafePath("Unsafe or unsupported app path '\(entry.path)'.")
            }
            guard !seenNames.contains(name) else {
                throw PhoneTwinError.invalidManifest("Duplicate app entry '\(entry.path)' in manifest.")
            }
            seenNames.insert(name)
            guard entry.size <= maxAppBytes else {
                throw PhoneTwinError.payloadTooLarge("App '\(entry.path)' size \(entry.size) exceeds limit \(maxAppBytes).")
            }
            guard isValidSha256Hex(entry.sha256) else {
                throw PhoneTwinError.invalidManifest("Invalid SHA-256 for '\(entry.path)'.")
            }
        }
        if let prefsSha = manifest.prefsSha256, !isValidSha256Hex(prefsSha) {
            throw PhoneTwinError.invalidManifest("Invalid prefs SHA-256.")
        }
    }

    // MARK: - Delta Calculation

    static func computeDelta(previous: TwinManifest?, next: TwinManifest) -> TwinDelta {
        var prevByName: [String: TwinAppEntry] = [:]
        if let previous {
            for app in previous.apps {
                if let name = app.safeAppName {
                    prevByName[name] = app
                }
            }
        }
        var nextByName: [String: TwinAppEntry] = [:]
        var addedOrUpdated: [TwinAppEntry] = []
        var unchanged = 0
        for app in next.apps {
            guard let name = app.safeAppName else { continue }
            nextByName[name] = app
            if let old = prevByName[name], old.sha256 == app.sha256 && old.size == app.size {
                unchanged += 1
            } else {
                addedOrUpdated.append(app)
            }
        }
        let removed = prevByName.keys.filter { nextByName[$0] == nil }.sorted()
        let prevPrefs = previous?.prefsSha256
        let nextPrefs = next.prefsSha256
        let needsPrefs = (nextPrefs != nil) && (nextPrefs != prevPrefs)
        let clearPrefs = (prevPrefs != nil) && (nextPrefs == nil)
        return TwinDelta(
            addedOrUpdatedApps: addedOrUpdated,
            removedAppNames: removed,
            needsPrefsFetch: needsPrefs,
            clearPrefs: clearPrefs,
            unchangedAppCount: unchanged
        )
    }

    // MARK: - Content-Addressed Blob Cache

    func blobURL(for sha256: String) -> URL {
        blobsDirectory.appendingPathComponent(sha256.lowercased())
    }

    /// Returns true iff `blobs/<sha256>` exists, matches `expectedSize` (if provided), and verifies SHA-256.
    func hasVerifiedBlob(sha256: String, expectedSize: UInt64? = nil) -> Bool {
        let lower = sha256.lowercased()
        guard Self.isValidSha256Hex(lower) else { return false }
        lock.lock()
        defer { lock.unlock() }
        let url = blobURL(for: lower)
        guard fm.fileExists(atPath: url.path) else { return false }
        if let expectedSize {
            guard let attrs = try? fm.attributesOfItem(atPath: url.path),
                  let actual = (attrs[.size] as? NSNumber)?.uint64Value,
                  actual == expectedSize else {
                try? fm.removeItem(at: url)
                return false
            }
        }
        guard let actualSha = try? Self.sha256Hex(ofFileAt: url), actualSha == lower else {
            try? fm.removeItem(at: url)
            return false
        }
        return true
    }

    /// Verifies `data` against `expectedSha256` and stores atomically in `blobs/<sha256>`.
    @discardableResult
    func storeVerifiedBlob(data: Data, expectedSha256: String) throws -> URL {
        let lower = expectedSha256.lowercased()
        let actual = Self.sha256Hex(of: data)
        guard actual == lower else {
            throw PhoneTwinError.hashMismatch(expected: lower, actual: actual)
        }
        lock.lock()
        defer { lock.unlock() }
        try ensureDirectoriesLocked()
        let dest = blobURL(for: lower)
        if fm.fileExists(atPath: dest.path) {
            return dest
        }
        let tmp = blobsDirectory.appendingPathComponent(".\(lower).\(UUID().uuidString).tmp")
        defer { try? fm.removeItem(at: tmp) }
        guard fm.createFile(atPath: tmp.path, contents: data, attributes: [.posixPermissions: 0o600]) else {
            throw CocoaError(.fileWriteUnknown)
        }
        if Darwin.rename(tmp.path, dest.path) != 0 {
            throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
        }
        return dest
    }

    func cacheStats() -> (count: Int, bytes: UInt64) {
        lock.lock()
        defer { lock.unlock() }
        guard let items = try? fm.contentsOfDirectory(at: blobsDirectory, includingPropertiesForKeys: [.fileSizeKey], options: [.skipsHiddenFiles]) else {
            return (0, 0)
        }
        var count = 0
        var total: UInt64 = 0
        for item in items {
            if let vals = try? item.resourceValues(forKeys: [.fileSizeKey]), let sz = vals.fileSize {
                count += 1
                total += UInt64(max(0, sz))
            }
        }
        return (count, total)
    }

    // MARK: - Atomic Staging & Snapshot Swap

    struct PreparedStaging {
        let directory: URL
        let appItems: [TwinAppApplyItem]
        let prefsURL: URL?
    }

    /// Materializes a complete staged snapshot from verified `blobs/<sha256>` entries.
    func prepareStaging(manifest: TwinManifest, delta: TwinDelta, forcePrefs: Bool = false) throws -> PreparedStaging {
        lock.lock()
        defer { lock.unlock() }
        try ensureDirectoriesLocked()

        let stageDir = twinDirectory.appendingPathComponent(".staging-\(UUID().uuidString)", isDirectory: true)
        let appsDir = stageDir.appendingPathComponent("apps", isDirectory: true)
        try fm.createDirectory(at: appsDir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])

        do {
            // Link/copy every app in the manifest into staging/apps/<name>.
            var applyItems: [TwinAppApplyItem] = []
            let deltaNames = Set(delta.addedOrUpdatedApps.compactMap(\.safeAppName))
            let hasAppDelta = !delta.addedOrUpdatedApps.isEmpty || !delta.removedAppNames.isEmpty
            for entry in manifest.apps {
                guard let name = entry.safeAppName else {
                    throw PhoneTwinError.unsafePath("Unsafe app path '\(entry.path)'.")
                }
                let src = blobURL(for: entry.sha256)
                guard fm.fileExists(atPath: src.path) else {
                    throw PhoneTwinError.applyFailed("Missing cached blob for '\(entry.path)'.")
                }
                let dst = appsDir.appendingPathComponent(name)
                try linkOrCopy(from: src, to: dst)
                let isTwinMeta = (name == ".home" || name == ".manifests")
                if deltaNames.contains(name) || (hasAppDelta && isTwinMeta) {
                    applyItems.append(TwinAppApplyItem(
                        name: name,
                        path: entry.path,
                        fileURL: dst,
                        sha256: entry.sha256,
                        size: entry.size
                    ))
                }
            }

            var stagedPrefsURL: URL? = nil
            if let prefsSha = manifest.prefsSha256 {
                let src = blobURL(for: prefsSha)
                guard fm.fileExists(atPath: src.path) else {
                    throw PhoneTwinError.applyFailed("Missing cached prefs blob.")
                }
                let dst = stageDir.appendingPathComponent("prefs.blob")
                try linkOrCopy(from: src, to: dst)
                if delta.needsPrefsFetch || forcePrefs {
                    stagedPrefsURL = dst
                }
            }

            let manifestData = try Self.encoder.encode(manifest)
            let manifestFile = stageDir.appendingPathComponent("manifest.json")
            guard fm.createFile(atPath: manifestFile.path, contents: manifestData, attributes: [.posixPermissions: 0o600]) else {
                throw CocoaError(.fileWriteUnknown)
            }

            return PreparedStaging(directory: stageDir, appItems: applyItems, prefsURL: stagedPrefsURL)
        } catch {
            try? fm.removeItem(at: stageDir)
            throw error
        }
    }

    /// Atomically swaps `staging` into `active/` (saving previous `active/` into `previous/` for rollback).
    func commitStaging(_ staging: PreparedStaging) throws {
        lock.lock()
        defer { lock.unlock() }
        try ensureDirectoriesLocked()

        let hadActive = fm.fileExists(atPath: activeDirectory.path)
        if fm.fileExists(atPath: previousDirectory.path) {
            try? fm.removeItem(at: previousDirectory)
        }
        if hadActive {
            if Darwin.rename(activeDirectory.path, previousDirectory.path) != 0 {
                throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
            }
        }
        if Darwin.rename(staging.directory.path, activeDirectory.path) != 0 {
            let err = errno
            // Roll back active/ if rename failed.
            if hadActive {
                _ = Darwin.rename(previousDirectory.path, activeDirectory.path)
            }
            throw POSIXError(POSIXErrorCode(rawValue: err) ?? .EIO)
        }
        if fm.fileExists(atPath: previousDirectory.path) {
            try? fm.removeItem(at: previousDirectory)
        }
    }

    func discardStaging(_ staging: PreparedStaging) {
        lock.lock()
        defer { lock.unlock() }
        try? fm.removeItem(at: staging.directory)
    }

    func clearActiveSnapshot() {
        lock.lock()
        defer { lock.unlock() }
        if fm.fileExists(atPath: activeDirectory.path) {
            try? fm.removeItem(at: activeDirectory)
        }
        if fm.fileExists(atPath: previousDirectory.path) {
            try? fm.removeItem(at: previousDirectory)
        }
    }

    // MARK: - Persisted State

    func loadState() -> PersistedState {
        lock.lock()
        defer { lock.unlock() }
        guard let data = try? Data(contentsOf: stateURL),
              let state = try? Self.decoder.decode(PersistedState.self, from: data) else {
            return PersistedState()
        }
        return state
    }

    func saveState(_ state: PersistedState) throws {
        lock.lock()
        defer { lock.unlock() }
        try ensureDirectoriesLocked()
        let data = try Self.encoder.encode(state)
        let tmp = twinDirectory.appendingPathComponent(".state.\(UUID().uuidString).tmp")
        defer { try? fm.removeItem(at: tmp) }
        guard fm.createFile(atPath: tmp.path, contents: data, attributes: [.posixPermissions: 0o600]) else {
            throw CocoaError(.fileWriteUnknown)
        }
        if Darwin.rename(tmp.path, stateURL.path) != 0 {
            throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
        }
    }

    // MARK: - Internals

    private func ensureDirectoriesLocked() throws {
        try fm.createDirectory(at: twinDirectory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        try fm.createDirectory(at: blobsDirectory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
    }

    private func linkOrCopy(from src: URL, to dst: URL) throws {
        if Darwin.link(src.path, dst.path) == 0 {
            return
        }
        try fm.copyItem(at: src, to: dst)
    }

    private func cleanupStaleStagingDirs() {
        lock.lock()
        defer { lock.unlock() }
        guard let entries = try? fm.contentsOfDirectory(at: twinDirectory, includingPropertiesForKeys: nil) else { return }
        for url in entries where url.lastPathComponent.hasPrefix(".staging-") || url.lastPathComponent.hasSuffix(".tmp") {
            try? fm.removeItem(at: url)
        }
    }
}

// MARK: - Phone Twin Sync Engine

final class PhoneTwinSyncEngine: ObservableObject, @unchecked Sendable {
    @Published private(set) var status: TwinSyncStatus

    let store: PhoneTwinStore
    weak var transport: PhoneTwinTransport?
    weak var applier: PhoneTwinPreviewApplier?

    /// Returns true when the Mac Preview has unpromoted local edits (`N ready for Violet`).
    var isPreviewDirty: () -> Bool = { false }

    /// Optional log sink.
    var onLog: ((String) -> Void)?

    /// Request timeout for `twin_manifest` and `twin_fetch` (seconds).
    var requestTimeoutSeconds: TimeInterval = 20.0

    private let stateLock = NSLock()
    private var lockedStatus: TwinSyncStatus
    private var persisted: PhoneTwinStore.PersistedState
    private var nextReqID: UInt32 = 1
    private var syncInFlight = false
    private var pendingFollowUp: (phoneKey: String, generation: UInt64, baseCommit: String)? = nil

    private struct ManifestWaiter {
        let phoneKey: String
        let continuation: CheckedContinuation<TwinManifest, Error>
    }

    private final class FetchTransfer {
        let reqID: UInt32
        let phoneKey: String
        let expectedSha256: String
        let expectedSize: UInt64?
        let expectedGeneration: UInt64
        let maxBytes: UInt64
        var started = false
        var announcedSize: UInt64 = 0
        var announcedSha256: String = ""
        var buffer = Data()
        var receivedBytes: UInt64 = 0
        var nextExpectedOffset: UInt64 = 0
        var outOfOrderChunks: [UInt64: Data] = [:]
        var continuation: CheckedContinuation<Data, Error>?

        init(
            reqID: UInt32,
            phoneKey: String,
            expectedSha256: String,
            expectedSize: UInt64?,
            expectedGeneration: UInt64,
            maxBytes: UInt64,
            continuation: CheckedContinuation<Data, Error>
        ) {
            self.reqID = reqID
            self.phoneKey = phoneKey
            self.expectedSha256 = expectedSha256.lowercased()
            self.expectedSize = expectedSize
            self.expectedGeneration = expectedGeneration
            self.maxBytes = maxBytes
            self.continuation = continuation
        }

        func finish(_ result: Result<Data, Error>) {
            guard let cont = continuation else { return }
            continuation = nil
            cont.resume(with: result)
        }
    }

    private var manifestWaiters: [UInt32: ManifestWaiter] = [:]
    private var fetchTransfers: [UInt32: FetchTransfer] = [:]

    init(supportDirectory: URL) {
        self.store = PhoneTwinStore(supportDirectory: supportDirectory)
        let loaded = store.loadState()
        self.persisted = loaded
        let cache = store.cacheStats()
        let initial = TwinSyncStatus(
            mode: loaded.mode,
            phoneKey: loaded.phoneKey,
            appliedGeneration: loaded.appliedGeneration,
            appliedBaseCommit: loaded.appliedBaseCommit,
            pendingChange: nil,
            syncing: false,
            lastSyncedAt: loaded.lastSyncedAt,
            lastError: nil,
            appliedAppCount: loaded.appliedManifest?.apps.count ?? 0,
            hasPrefsBlob: loaded.appliedManifest?.prefsSha256 != nil,
            cachedBlobCount: cache.count,
            cachedBlobBytes: cache.bytes,
            lastMetrics: nil
        )
        self.lockedStatus = initial
        self.status = initial
    }

    // MARK: - PhoneLink Event Entry Points

    /// Called when a physical phone's `hello` advertises `twin: true`, `base_commit`, and `state_generation`.
    func handlePhoneHello(phoneKey: String, baseCommit: String, stateGeneration: UInt64, twinSupported: Bool) {
        guard twinSupported else { return }
        handleRemoteGeneration(phoneKey: phoneKey, generation: stateGeneration, baseCommit: baseCommit, reason: "reconnect")
    }

    /// Called on unsolicited `phone_state_changed { generation, base_commit }` from a physical phone.
    func handleStateChanged(phoneKey: String, generation: UInt64, baseCommit: String) {
        handleRemoteGeneration(phoneKey: phoneKey, generation: generation, baseCommit: baseCommit, reason: "phone_state_changed")
    }

    private func handleRemoteGeneration(phoneKey: String, generation: UInt64, baseCommit: String, reason: String) {
        stateLock.lock()
        let samePhone = (persisted.phoneKey == nil || persisted.phoneKey == phoneKey)
        let alreadyApplied = samePhone
            && persisted.mode == .mirrored
            && persisted.appliedGeneration == generation
            && persisted.appliedBaseCommit == baseCommit
        let pausedAtSameGen = (persisted.mode == .stock) && (persisted.pausedAtGeneration == generation)
        let inFlight = syncInFlight
        if inFlight && !alreadyApplied && !pausedAtSameGen {
            if let existing = pendingFollowUp,
               existing.phoneKey == phoneKey,
               existing.generation > generation {
                // Keep the higher monotonic generation already queued.
            } else {
                pendingFollowUp = (phoneKey: phoneKey, generation: generation, baseCommit: baseCommit)
            }
        }
        stateLock.unlock()

        if alreadyApplied {
            clearPendingChange()
            return
        }
        if pausedAtSameGen {
            // User explicitly reset Preview to stock at this generation; surface non-blocking banner instead of auto-clobbering.
            setPendingChange(TwinPendingChange(generation: generation, baseCommit: baseCommit, detectedAt: Date()), phoneKey: phoneKey)
            return
        }

        if isPreviewDirty() {
            // NEVER silently clobber unpromoted local edits (`N ready for Violet`).
            onLog?("Phone Twin: Preview has unpromoted edits — deferring gen \(generation) (\(reason)) to banner.")
            setPendingChange(TwinPendingChange(generation: generation, baseCommit: baseCommit, detectedAt: Date()), phoneKey: phoneKey)
            return
        }

        if inFlight {
            return
        }

        // Clean Preview: auto-pull delta in background.
        Task.detached(priority: .utility) { [weak self] in
            guard let self else { return }
            _ = try? await self.syncNow(phoneKey: phoneKey, force: false)
        }
    }

    func handlePhoneOffline(phoneKey: String) {
        stateLock.lock()
        let mWaiters = manifestWaiters.filter { $0.value.phoneKey == phoneKey }
        for key in mWaiters.keys { manifestWaiters.removeValue(forKey: key) }
        let fTransfers = fetchTransfers.filter { $0.value.phoneKey == phoneKey }
        for key in fTransfers.keys { fetchTransfers.removeValue(forKey: key) }
        stateLock.unlock()

        let err = PhoneTwinError.phoneOffline("Phone went offline during Phone Twin sync.")
        for (_, waiter) in mWaiters {
            waiter.continuation.resume(throwing: err)
        }
        for (_, transfer) in fTransfers {
            transfer.finish(.failure(err))
        }
    }

    func handleManifestResponse(phoneKey: String, json: [String: Any]) {
        stateLock.lock()
        let reqID = Self.parseUInt32(json["id"])
        let waiter: ManifestWaiter?
        if let reqID, let exact = manifestWaiters.removeValue(forKey: reqID) {
            waiter = exact
        } else if let firstKey = manifestWaiters.first(where: { $0.value.phoneKey == phoneKey })?.key {
            waiter = manifestWaiters.removeValue(forKey: firstKey)
        } else {
            waiter = nil
        }
        stateLock.unlock()

        guard let waiter else { return }
        if let manifest = TwinManifest.parse(from: json) {
            waiter.continuation.resume(returning: manifest)
        } else {
            waiter.continuation.resume(throwing: PhoneTwinError.invalidManifest("Malformed twin_manifest response."))
        }
    }

    func handleFetchStart(phoneKey: String, json: [String: Any]) {
        guard let reqID = Self.parseUInt32(json["id"]) else { return }
        stateLock.lock()
        guard let transfer = fetchTransfers[reqID], transfer.phoneKey == phoneKey else {
            stateLock.unlock()
            return
        }
        guard let size = Self.parseUInt64(json["size"]),
              let sha = json["sha256"] as? String,
              PhoneTwinStore.isValidSha256Hex(sha) else {
            fetchTransfers.removeValue(forKey: reqID)
            stateLock.unlock()
            transfer.finish(.failure(PhoneTwinError.invalidManifest("Malformed twin_fetch_start.")))
            return
        }
        if size > transfer.maxBytes {
            fetchTransfers.removeValue(forKey: reqID)
            stateLock.unlock()
            transfer.finish(.failure(PhoneTwinError.payloadTooLarge("Fetch size \(size) exceeds limit \(transfer.maxBytes).")))
            return
        }
        if let gen = Self.parseUInt64(json["state_generation"]), gen != transfer.expectedGeneration {
            fetchTransfers.removeValue(forKey: reqID)
            stateLock.unlock()
            transfer.finish(.failure(PhoneTwinError.generationDrift(expected: transfer.expectedGeneration, actual: gen)))
            return
        }
        if sha.lowercased() != transfer.expectedSha256 {
            fetchTransfers.removeValue(forKey: reqID)
            stateLock.unlock()
            transfer.finish(.failure(PhoneTwinError.hashMismatch(expected: transfer.expectedSha256, actual: sha.lowercased())))
            return
        }
        transfer.started = true
        transfer.announcedSize = size
        transfer.announcedSha256 = sha.lowercased()
        transfer.buffer.reserveCapacity(Int(min(size, 16 * 1024 * 1024)))
        stateLock.unlock()
    }

    func handleFetchChunk(phoneKey: String, reqID: UInt32, offset: UInt32, data: Data) {
        stateLock.lock()
        guard let transfer = fetchTransfers[reqID], transfer.phoneKey == phoneKey else {
            stateLock.unlock()
            return
        }
        let off = UInt64(offset)
        let end = off + UInt64(data.count)
        let limit = transfer.started ? transfer.announcedSize : transfer.maxBytes
        if end > limit || end > transfer.maxBytes {
            fetchTransfers.removeValue(forKey: reqID)
            stateLock.unlock()
            transfer.finish(.failure(PhoneTwinError.payloadTooLarge("Chunk offset \(off)+\(data.count) exceeds expected size \(limit).")))
            return
        }
        if off == transfer.nextExpectedOffset {
            transfer.buffer.append(data)
            transfer.receivedBytes += UInt64(data.count)
            transfer.nextExpectedOffset = end
            while let next = transfer.outOfOrderChunks.removeValue(forKey: transfer.nextExpectedOffset) {
                transfer.buffer.append(next)
                transfer.receivedBytes += UInt64(next.count)
                transfer.nextExpectedOffset += UInt64(next.count)
            }
        } else if off > transfer.nextExpectedOffset {
            // Buffer out-of-order chunk (bounded to prevent memory abuse).
            if transfer.outOfOrderChunks.count >= 512 {
                fetchTransfers.removeValue(forKey: reqID)
                stateLock.unlock()
                transfer.finish(.failure(PhoneTwinError.payloadTooLarge("Too many out-of-order twin_fetch chunks.")))
                return
            }
            if transfer.outOfOrderChunks[off] == nil {
                transfer.outOfOrderChunks[off] = data
            }
        }
        stateLock.unlock()
    }

    func handleFetchEnd(phoneKey: String, json: [String: Any]) {
        guard let reqID = Self.parseUInt32(json["id"]) else { return }
        stateLock.lock()
        guard let transfer = fetchTransfers.removeValue(forKey: reqID), transfer.phoneKey == phoneKey else {
            stateLock.unlock()
            return
        }
        let ok = (json["ok"] as? Bool) ?? false
        if !ok {
            let msg = (json["error"] as? String) ?? "Remote twin_fetch failed."
            stateLock.unlock()
            transfer.finish(.failure(PhoneTwinError.remoteError(msg)))
            return
        }
        if let gen = Self.parseUInt64(json["state_generation"]), gen != transfer.expectedGeneration {
            stateLock.unlock()
            transfer.finish(.failure(PhoneTwinError.generationDrift(expected: transfer.expectedGeneration, actual: gen)))
            return
        }
        let expectedSize = Self.parseUInt64(json["size"]) ?? transfer.announcedSize
        let assembled = transfer.buffer
        let unresolvedOutOfOrder = !transfer.outOfOrderChunks.isEmpty
        stateLock.unlock()

        guard !unresolvedOutOfOrder, UInt64(assembled.count) == expectedSize else {
            transfer.finish(.failure(PhoneTwinError.sizeMismatch(expected: expectedSize, actual: UInt64(assembled.count))))
            return
        }
        let actualSha = PhoneTwinStore.sha256Hex(of: assembled)
        guard actualSha == transfer.expectedSha256 else {
            transfer.finish(.failure(PhoneTwinError.hashMismatch(expected: transfer.expectedSha256, actual: actualSha)))
            return
        }
        transfer.finish(.success(assembled))
    }

    // MARK: - Sync Execution

    /// Pulls delta from `phoneKey` and applies atomically to Preview.
    /// - Parameter force: When false, refuses to clobber a dirty Preview (`N ready for Violet`).
    @discardableResult
    func syncNow(phoneKey: String, force: Bool = false) async throws -> TwinSyncStatus {
        if !force && isPreviewDirty() {
            throw PhoneTwinError.dirtyPreviewBlocked("Preview has unpromoted edits. Use Refresh to sync from phone.")
        }

        let alreadyInFlight: TwinSyncStatus? = stateLock.withLock {
            if syncInFlight {
                return lockedStatus
            }
            syncInFlight = true
            return nil
        }
        if let alreadyInFlight {
            return alreadyInFlight
        }
        publishStatus { $0.syncing = true; $0.lastError = nil }

        defer {
            let followUp: (phoneKey: String, generation: UInt64, baseCommit: String)? = stateLock.withLock {
                syncInFlight = false
                let f = pendingFollowUp
                pendingFollowUp = nil
                guard let f else { return nil }
                let alreadySatisfied = (persisted.mode == .mirrored)
                    && (persisted.phoneKey == f.phoneKey)
                    && (persisted.appliedGeneration >= f.generation)
                    && (persisted.appliedBaseCommit == f.baseCommit)
                return alreadySatisfied ? nil : f
            }
            publishStatus { $0.syncing = false }

            if let followUp, !isPreviewDirty() {
                Task.detached(priority: .utility) { [weak self] in
                    _ = try? await self?.syncNow(phoneKey: followUp.phoneKey, force: false)
                }
            }
        }

        do {
            let metrics = try await performSyncAttempt(phoneKey: phoneKey, force: force, retriesRemaining: 3)
            let cache = store.cacheStats()
            let p = stateLock.withLock { persisted }
            publishStatus {
                $0.mode = p.mode
                $0.phoneKey = p.phoneKey
                $0.appliedGeneration = p.appliedGeneration
                $0.appliedBaseCommit = p.appliedBaseCommit
                $0.pendingChange = nil
                $0.lastSyncedAt = p.lastSyncedAt
                $0.lastError = nil
                $0.appliedAppCount = p.appliedManifest?.apps.count ?? 0
                $0.hasPrefsBlob = p.appliedManifest?.prefsSha256 != nil
                $0.cachedBlobCount = cache.count
                $0.cachedBlobBytes = cache.bytes
                $0.lastMetrics = metrics
            }
            return statusSnapshot()
        } catch {
            let msg = error.localizedDescription
            publishStatus { $0.lastError = msg }
            throw error
        }
    }

    private func performSyncAttempt(phoneKey: String, force: Bool, retriesRemaining: Int) async throws -> TwinSyncMetrics {
        let totalStart = ContinuousClock.now

        // 1. Request manifest
        let manifestStart = ContinuousClock.now
        let manifest = try await requestManifest(phoneKey: phoneKey)
        try PhoneTwinStore.validateManifest(manifest)
        let manifestMs = durationMs(since: manifestStart)

        // 2. Compute delta against currently applied manifest (if same phone and mirrored)
        let prevManifest: TwinManifest? = stateLock.withLock {
            (persisted.mode == .mirrored && persisted.phoneKey == phoneKey) ? persisted.appliedManifest : nil
        }

        let delta = PhoneTwinStore.computeDelta(previous: prevManifest, next: manifest)

        // 3. Fetch only missing/changed opaque blobs (dedup by SHA-256)
        let fetchStart = ContinuousClock.now
        var filesFetched = 0
        var filesDeduped = 0
        var bytesFetched: UInt64 = 0
        var bytesSaved: UInt64 = 0

        do {
            for entry in manifest.apps {
                if store.hasVerifiedBlob(sha256: entry.sha256, expectedSize: entry.size) {
                    filesDeduped += 1
                    bytesSaved += entry.size
                } else {
                    let data = try await requestFetch(
                        phoneKey: phoneKey,
                        path: entry.path,
                        kind: nil,
                        expectedSha256: entry.sha256,
                        expectedSize: entry.size,
                        expectedGeneration: manifest.stateGeneration,
                        maxBytes: PhoneTwinStore.maxAppBytes
                    )
                    try store.storeVerifiedBlob(data: data, expectedSha256: entry.sha256)
                    filesFetched += 1
                    bytesFetched += UInt64(data.count)
                }
            }

            if let prefsSha = manifest.prefsSha256 {
                if store.hasVerifiedBlob(sha256: prefsSha) {
                    filesDeduped += 1
                } else {
                    let data = try await requestFetch(
                        phoneKey: phoneKey,
                        path: nil,
                        kind: "prefs",
                        expectedSha256: prefsSha,
                        expectedSize: nil,
                        expectedGeneration: manifest.stateGeneration,
                        maxBytes: PhoneTwinStore.maxPrefsBytes
                    )
                    try store.storeVerifiedBlob(data: data, expectedSha256: prefsSha)
                    filesFetched += 1
                    bytesFetched += UInt64(data.count)
                }
            }
        } catch PhoneTwinError.generationDrift where retriesRemaining > 0 {
            onLog?("Phone Twin: generation drifted mid-fetch; retrying manifest cleanly.")
            return try await performSyncAttempt(phoneKey: phoneKey, force: force, retriesRemaining: retriesRemaining - 1)
        } catch PhoneTwinError.sizeMismatch where retriesRemaining > 0 {
            onLog?("Phone Twin: transient transfer size mismatch (e.g. relay/direct handoff); retrying uncached blobs.")
            return try await performSyncAttempt(phoneKey: phoneKey, force: force, retriesRemaining: retriesRemaining - 1)
        }
        let fetchMs = durationMs(since: fetchStart)

        // 4. Stage & apply atomically to Preview (rollback staging if apply fails)
        let applyStart = ContinuousClock.now
        let staging = try store.prepareStaging(manifest: manifest, delta: delta, forcePrefs: force)
        do {
            if let applier {
                try await applier.applyTwinDelta(
                    addedOrUpdatedApps: staging.appItems,
                    removedAppNames: delta.removedAppNames,
                    prefsFileURL: staging.prefsURL,
                    clearPrefs: delta.clearPrefs
                )
                await applier.writePersistedTwinDiskState(TwinDiskState(
                    phoneKey: phoneKey,
                    generation: manifest.stateGeneration,
                    baseCommit: manifest.baseCommit
                ))
            }
            try store.commitStaging(staging)
        } catch {
            store.discardStaging(staging)
            throw error
        }
        let applyMs = durationMs(since: applyStart)

        // 5. Persist committed mirror state
        let now = Date()
        let nextState = PhoneTwinStore.PersistedState(
            schemaVersion: 1,
            mode: .mirrored,
            phoneKey: phoneKey,
            appliedGeneration: manifest.stateGeneration,
            appliedBaseCommit: manifest.baseCommit,
            appliedManifest: manifest,
            pausedAtGeneration: nil,
            lastSyncedAt: now
        )
        try store.saveState(nextState)
        stateLock.withLock {
            persisted = nextState
        }

        let totalMs = durationMs(since: totalStart)
        let filesTotal = manifest.apps.count + (manifest.prefsSha256 != nil ? 1 : 0)
        return TwinSyncMetrics(
            durationMs: totalMs,
            manifestMs: manifestMs,
            fetchMs: fetchMs,
            applyMs: applyMs,
            filesTotal: filesTotal,
            filesFetched: filesFetched,
            filesDeduplicated: filesDeduped,
            bytesFetched: bytesFetched,
            bytesSavedByDedup: bytesSaved
        )
    }

    // MARK: - Re-apply Cached Mirror on Preview Boot / Restart

    /// Re-applies the persisted mirrored snapshot from the local content-addressed blob cache
    /// into a freshly booted QEMU Preview session (zero network traffic).
    /// When Preview's virtual disk (`emulator.disk`) already holds this exact `(phoneKey, generation, baseCommit)`,
    /// skips all redundant VSHM binary re-pushes (0 ms no-op).
    func reapplyCachedMirrorIfNeeded() async {
        let (mode, phoneKey, manifest, inFlight) = stateLock.withLock {
            (persisted.mode, persisted.phoneKey, persisted.appliedManifest, syncInFlight)
        }
        guard mode == .mirrored, let manifest, !inFlight, let applier else {
            return
        }
        if let phoneKey,
           let diskState = await applier.readPersistedTwinDiskState(),
           diskState.phoneKey == phoneKey,
           diskState.generation == manifest.stateGeneration,
           diskState.baseCommit == manifest.baseCommit {
            onLog?("Phone Twin: disk already at gen \(manifest.stateGeneration) (\(manifest.baseCommit.prefix(8))) — skipping redundant VSHM re-push.")
            return
        }
        // Build a full delta from nil -> manifest so every cached mirrored app + prefs blob is applied.
        let fullDelta = PhoneTwinStore.computeDelta(previous: nil, next: manifest)
        do {
            let staging = try store.prepareStaging(manifest: manifest, delta: fullDelta)
            do {
                try await applier.applyTwinDelta(
                    addedOrUpdatedApps: staging.appItems,
                    removedAppNames: [],
                    prefsFileURL: staging.prefsURL,
                    clearPrefs: false
                )
                if let phoneKey {
                    await applier.writePersistedTwinDiskState(TwinDiskState(
                        phoneKey: phoneKey,
                        generation: manifest.stateGeneration,
                        baseCommit: manifest.baseCommit
                    ))
                }
                try store.commitStaging(staging)
                onLog?("Phone Twin: re-applied cached mirror (gen \(manifest.stateGeneration), \(manifest.apps.count) apps) into Preview.")
            } catch {
                store.discardStaging(staging)
                onLog?("Phone Twin: cached mirror re-apply failed: \(error.localizedDescription)")
            }
        } catch {
            onLog?("Phone Twin: cached mirror staging skipped: \(error.localizedDescription)")
        }
    }

    // MARK: - Reset Preview to Stock VioletOS

    @discardableResult
    func resetToStock() async throws -> TwinSyncStatus {
        let (currentManifest, currentGen, currentPhoneKey) = stateLock.withLock {
            (persisted.appliedManifest, persisted.appliedGeneration, persisted.phoneKey)
        }

        let mirroredNames = currentManifest?.apps.compactMap(\.safeAppName) ?? []
        if let applier {
            try await applier.resetPreviewToStock(mirroredAppNames: mirroredNames)
        }

        store.clearActiveSnapshot()
        let nextState = PhoneTwinStore.PersistedState(
            schemaVersion: 1,
            mode: .stock,
            phoneKey: currentPhoneKey,
            appliedGeneration: 0,
            appliedBaseCommit: nil,
            appliedManifest: nil,
            pausedAtGeneration: currentGen > 0 ? currentGen : nil,
            lastSyncedAt: nil
        )
        try store.saveState(nextState)
        stateLock.withLock {
            persisted = nextState
        }

        let cache = store.cacheStats()
        publishStatus {
            $0.mode = .stock
            $0.appliedGeneration = 0
            $0.appliedBaseCommit = nil
            $0.pendingChange = nil
            $0.lastError = nil
            $0.appliedAppCount = 0
            $0.hasPrefsBlob = false
            $0.cachedBlobCount = cache.count
            $0.cachedBlobBytes = cache.bytes
        }
        return statusSnapshot()
    }

    // MARK: - Wire Requests with Timeout

    private func requestManifest(phoneKey: String) async throws -> TwinManifest {
        guard let transport else {
            throw PhoneTwinError.phoneOffline("No PhoneLink transport attached.")
        }
        let reqID = allocateReqID()
        let timeoutNs = UInt64(max(0.1, requestTimeoutSeconds) * 1_000_000_000)

        return try await withCheckedThrowingContinuation { cont in
            stateLock.lock()
            manifestWaiters[reqID] = ManifestWaiter(phoneKey: phoneKey, continuation: cont)
            stateLock.unlock()

            let sent = transport.sendTwinJSON(phoneKey: phoneKey, payload: [
                "t": "twin_manifest",
                "id": Int(reqID)
            ])
            if !sent {
                stateLock.lock()
                let w = manifestWaiters.removeValue(forKey: reqID)
                stateLock.unlock()
                w?.continuation.resume(throwing: PhoneTwinError.transportSendFailed("Failed to send twin_manifest (phone offline)."))
                return
            }

            Task.detached { [weak self] in
                try? await Task.sleep(nanoseconds: timeoutNs)
                guard let self else { return }
                let w = self.stateLock.withLock { self.manifestWaiters.removeValue(forKey: reqID) }
                w?.continuation.resume(throwing: PhoneTwinError.timeout("Timed out waiting for twin_manifest."))
            }
        }
    }

    private func requestFetch(
        phoneKey: String,
        path: String?,
        kind: String?,
        expectedSha256: String,
        expectedSize: UInt64?,
        expectedGeneration: UInt64,
        maxBytes: UInt64
    ) async throws -> Data {
        guard let transport else {
            throw PhoneTwinError.phoneOffline("No PhoneLink transport attached.")
        }
        let reqID = allocateReqID()
        let timeoutNs = UInt64(max(0.1, requestTimeoutSeconds) * 1_000_000_000)

        return try await withCheckedThrowingContinuation { cont in
            let transfer = FetchTransfer(
                reqID: reqID,
                phoneKey: phoneKey,
                expectedSha256: expectedSha256,
                expectedSize: expectedSize,
                expectedGeneration: expectedGeneration,
                maxBytes: maxBytes,
                continuation: cont
            )
            stateLock.lock()
            fetchTransfers[reqID] = transfer
            stateLock.unlock()

            var payload: [String: Any] = ["t": "twin_fetch", "id": Int(reqID)]
            if let path { payload["path"] = path }
            if let kind { payload["kind"] = kind }

            let sent = transport.sendTwinJSON(phoneKey: phoneKey, payload: payload)
            if !sent {
                stateLock.lock()
                let removed = fetchTransfers.removeValue(forKey: reqID)
                stateLock.unlock()
                removed?.finish(.failure(PhoneTwinError.transportSendFailed("Failed to send twin_fetch (phone offline).")))
                return
            }

            Task.detached { [weak self] in
                try? await Task.sleep(nanoseconds: timeoutNs)
                guard let self else { return }
                let removed = self.stateLock.withLock { self.fetchTransfers.removeValue(forKey: reqID) }
                removed?.finish(.failure(PhoneTwinError.timeout("Timed out waiting for twin_fetch (\(path ?? kind ?? "blob")).")))
            }
        }
    }

    // MARK: - Helpers

    func statusSnapshot() -> TwinSyncStatus {
        stateLock.withLock { lockedStatus }
    }

    private func setPendingChange(_ change: TwinPendingChange, phoneKey: String) {
        publishStatus {
            $0.phoneKey = phoneKey
            $0.pendingChange = change
        }
    }

    private func clearPendingChange() {
        publishStatus {
            $0.pendingChange = nil
        }
    }

    private func publishStatus(_ mutate: @escaping (inout TwinSyncStatus) -> Void) {
        let snapshot: TwinSyncStatus = stateLock.withLock {
            mutate(&lockedStatus)
            return lockedStatus
        }
        if Thread.isMainThread {
            status = snapshot
        } else {
            DispatchQueue.main.async { [weak self] in
                self?.status = snapshot
            }
        }
    }

    private func allocateReqID() -> UInt32 {
        stateLock.lock()
        defer { stateLock.unlock() }
        let id = nextReqID
        nextReqID = nextReqID == UInt32.max ? 1 : nextReqID + 1
        return id
    }

    private func durationMs(since start: ContinuousClock.Instant) -> Double {
        let d = start.duration(to: ContinuousClock.now)
        return Double(d.components.seconds) * 1000.0 + Double(d.components.attoseconds) / 1e15
    }

    static func parseUInt64(_ raw: Any?) -> UInt64? {
        if let u = raw as? UInt64 { return u }
        if let i = raw as? Int, i >= 0 { return UInt64(i) }
        if let n = raw as? NSNumber {
            let v = n.int64Value
            return v >= 0 ? UInt64(v) : nil
        }
        return nil
    }

    static func parseUInt32(_ raw: Any?) -> UInt32? {
        guard let u = parseUInt64(raw), u <= UInt64(UInt32.max) else { return nil }
        return UInt32(u)
    }
}
