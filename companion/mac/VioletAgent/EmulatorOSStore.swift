// Immutable .app bundle + mutable per-support-dir layered VioletOS OS storage,
// boot verification / auto-rollback state, and stock app-update reconciliation.
// Pure Foundation + CryptoKit + Darwin so standalone host tests can compile it directly.
import CryptoKit
import Darwin
import Foundation

enum EmulatorOSLayer: String, Codable, Equatable {
    case stock
    case override
    case checkout
}

struct EmulatorBootState: Codable, Equatable {
    var pendingVerify: Bool = false
    var verified: Bool = true
    var attempts: Int = 0
    var autoFallbackEnabled: Bool = true
    var lastError: String? = nil
    var lastFallbackAt: Date? = nil
    var lastFallbackReason: String? = nil
    var lastBootStartedAt: Date? = nil
    var lastHealthyAt: Date? = nil
    var pendingDigest: String? = nil

    init(
        pendingVerify: Bool = false,
        verified: Bool = true,
        attempts: Int = 0,
        autoFallbackEnabled: Bool = true,
        lastError: String? = nil,
        lastFallbackAt: Date? = nil,
        lastFallbackReason: String? = nil,
        lastBootStartedAt: Date? = nil,
        lastHealthyAt: Date? = nil,
        pendingDigest: String? = nil
    ) {
        self.pendingVerify = pendingVerify
        self.verified = verified
        self.attempts = attempts
        self.autoFallbackEnabled = autoFallbackEnabled
        self.lastError = lastError
        self.lastFallbackAt = lastFallbackAt
        self.lastFallbackReason = lastFallbackReason
        self.lastBootStartedAt = lastBootStartedAt
        self.lastHealthyAt = lastHealthyAt
        self.pendingDigest = pendingDigest
    }
}

struct EmulatorOSMetadata: Codable, Equatable {
    var schemaVersion: Int = 1
    var stockVersion: String? = nil
    var stockImageSha256: String? = nil
    var stockInitfsSha256: String? = nil
    var overrideImageSha256: String? = nil
    var overrideInitfsSha256: String? = nil
    var overrideDescription: String? = nil
    var updatedAt: Date? = nil
}

struct EmulatorOSStatus: Codable, Equatable {
    let layer: EmulatorOSLayer
    let stockAvailable: Bool
    let overrideActive: Bool
    let hasPreviousOverride: Bool
    let checkoutRoot: String?
    let stockVersion: String?
    let stockImageSha256: String?
    let stockInitfsSha256: String?
    let activeImagePath: String?
    let activeImageSha256: String?
    let activeImageBytes: Int?
    let activeInitfsPath: String?
    let activeInitfsSha256: String?
    let activeInitfsBytes: Int?
    let overrideDescription: String?
    let bootState: EmulatorBootState
    let stockUpdateAvailable: Bool
    let appsBound: Bool
}

struct ResolvedEmulatorSource: Equatable {
    let layer: EmulatorOSLayer
    let qemuBinary: URL
    let qemuShareDir: URL?
    let manifest: BundledEmulatorManifest
    let plan: EmulatorImagePlan
    let imageBinary: URL
    let initfs: URL
    let rollbackFloor: Int?
    let checkoutRoot: URL?
    let usesBundledQemu: Bool
    let stockUpdateAvailable: Bool

    init(
        layer: EmulatorOSLayer,
        qemuBinary: URL,
        qemuShareDir: URL?,
        manifest: BundledEmulatorManifest,
        plan: EmulatorImagePlan,
        imageBinary: URL,
        initfs: URL,
        rollbackFloor: Int?,
        checkoutRoot: URL?,
        usesBundledQemu: Bool,
        stockUpdateAvailable: Bool
    ) {
        self.layer = layer
        self.qemuBinary = qemuBinary
        self.qemuShareDir = qemuShareDir
        self.manifest = manifest
        self.plan = plan
        self.imageBinary = imageBinary
        self.initfs = initfs
        self.rollbackFloor = rollbackFloor
        self.checkoutRoot = checkoutRoot
        self.usesBundledQemu = usesBundledQemu
        self.stockUpdateAvailable = stockUpdateAvailable
    }

    init(stock source: BundledEmulatorSource) {
        self.init(
            layer: .stock,
            qemuBinary: source.qemuBinary,
            qemuShareDir: source.qemuShareDir,
            manifest: source.manifest,
            plan: source.plan,
            imageBinary: source.imageBinary,
            initfs: source.initfs,
            rollbackFloor: source.rollbackFloor,
            checkoutRoot: nil,
            usesBundledQemu: true,
            stockUpdateAvailable: false
        )
    }

    var supervisorBinary: URL? {
        BundledEmulatorSource.locateSupervisor(relativeToQemuBinary: usesBundledQemu ? qemuBinary : nil)
    }
}

enum EmulatorOSStoreError: Error, LocalizedError, Equatable {
    case missingInput
    case fileNotFound(String)
    case emptyImage(String)
    case invalidPlan(String)
    case invalidRollbackFloor
    case invalidPatchBase(String)
    case missingStockBundle
    case appsBoundMismatch(String)
    case shadowedByExternalRoot(String)

    var errorDescription: String? {
        switch self {
        case .missingInput:
            return "Specify at least one OS artifact (initfs.cpio, qemu64.bin, qemu64.json, or rollback-floor)."
        case .fileNotFound(let path):
            return "File not found: \(path)"
        case .emptyImage(let path):
            return "OS image file is empty: \(path)"
        case .invalidPlan(let reason):
            return "Invalid qemu64.json image plan: \(reason)"
        case .invalidRollbackFloor:
            return "Invalid rollback-floor file: expected a non-negative integer."
        case .invalidPatchBase(let base):
            return "Invalid patch base '\(base)': expected 'active' or 'stock'."
        case .missingStockBundle:
            return "Bundled stock VioletOS emulator assets are unavailable."
        case .appsBoundMismatch(let detail):
            return "OS verification mismatch (/apps bound): \(detail)"
        case .shadowedByExternalRoot(let detail):
            return detail
        }
    }
}

final class EmulatorOSStore {
    struct BootManifestInfo: Equatable {
        let keyID: UInt32
        let version: UInt32
        let target: String
        let kernelLen: UInt32
        let rootLen: UInt32
        let appsLen: UInt32
        let flags: UInt32
        let appsDigest: Data

        var appsBound: Bool { (flags & 1) != 0 }
    }

    let supportDirectory: URL
    var osDirectory: URL { supportDirectory.appendingPathComponent("emulator/os", isDirectory: true) }
    var overrideDirectory: URL { osDirectory.appendingPathComponent("override", isDirectory: true) }
    var previousDirectory: URL { osDirectory.appendingPathComponent("previous", isDirectory: true) }
    var quarantineDirectory: URL { osDirectory.appendingPathComponent("quarantine", isDirectory: true) }
    var hotswapLKGDirectory: URL { osDirectory.appendingPathComponent(".hotswap-lkg", isDirectory: true) }
    var metadataURL: URL { osDirectory.appendingPathComponent("meta.json") }
    var bootStateURL: URL { osDirectory.appendingPathComponent("boot-state.json") }

    private struct StatCacheKey: Equatable {
        let ino: UInt64
        let mtimeSec: Int
        let mtimeNsec: Int
        let size: off_t
    }

    private struct StatCacheEntry {
        let key: StatCacheKey
        let sha256: String
    }

    private let lock = NSLock()
    private var digestCache: [String: StatCacheEntry] = [:]
    private static let jsonDecoder = JSONDecoder()
    private static let jsonEncoder: JSONEncoder = {
        let enc = JSONEncoder()
        enc.outputFormatting = [.prettyPrinted, .sortedKeys]
        return enc
    }()

    init(supportDirectory: URL) {
        self.supportDirectory = supportDirectory.standardizedFileURL
        cleanupStaleTempDirs()
    }

    // MARK: - Resolution

    func resolve(
        bundled: BundledEmulatorSource?,
        envRoot: URL?,
        chosenRoot: URL?,
        localCheckout: URL?
    ) -> ResolvedEmulatorSource? {
        lock.lock()
        defer { lock.unlock() }
        return resolveLocked(bundled: bundled, envRoot: envRoot, chosenRoot: chosenRoot, localCheckout: localCheckout)
    }

    func status(
        bundled: BundledEmulatorSource?,
        resolved: ResolvedEmulatorSource? = nil,
        envRoot: URL? = nil,
        chosenRoot: URL? = nil,
        localCheckout: URL? = nil
    ) -> EmulatorOSStatus {
        lock.lock()
        defer { lock.unlock() }
        return statusLocked(
            bundled: bundled,
            resolved: resolved,
            envRoot: envRoot,
            chosenRoot: chosenRoot,
            localCheckout: localCheckout
        )
    }

    // MARK: - Mutation & OS Layering

    @discardableResult
    func applyOverride(
        initfsSource: URL? = nil,
        imageSource: URL? = nil,
        planSource: URL? = nil,
        rollbackFloorSource: URL? = nil,
        description: String? = nil,
        bundled: BundledEmulatorSource?,
        envRoot: URL? = nil,
        chosenRoot: URL? = nil,
        localCheckout: URL? = nil,
        allowWhenShadowed: Bool = false
    ) throws -> EmulatorOSStatus {
        lock.lock()
        defer { lock.unlock() }
        return try applyOverrideLocked(
            initfsSource: initfsSource,
            imageSource: imageSource,
            planSource: planSource,
            rollbackFloorSource: rollbackFloorSource,
            description: description,
            bundled: bundled,
            envRoot: envRoot,
            chosenRoot: chosenRoot,
            localCheckout: localCheckout,
            allowWhenShadowed: allowWhenShadowed
        )
    }

    @discardableResult
    func patchInitfs(
        base: String = "active",
        operation: EmulatorCPIO.PatchOperation,
        bundled: BundledEmulatorSource?,
        envRoot: URL? = nil,
        chosenRoot: URL? = nil,
        localCheckout: URL? = nil,
        allowWhenShadowed: Bool = false
    ) throws -> (status: EmulatorOSStatus, entryCount: Int, byteCount: Int) {
        lock.lock()
        defer { lock.unlock() }

        if !allowWhenShadowed, let shadowReason = externalShadowDescriptionLocked(envRoot: envRoot, chosenRoot: chosenRoot, bundled: bundled) {
            throw EmulatorOSStoreError.shadowedByExternalRoot(shadowReason)
        }

        let fm = FileManager.default
        let overrideInitfs = overrideDirectory.appendingPathComponent("initfs.cpio")
        let baseURL: URL
        switch base {
        case "stock":
            guard let bundled else { throw EmulatorOSStoreError.missingStockBundle }
            baseURL = bundled.initfs
        case "active", "":
            if fm.fileExists(atPath: overrideInitfs.path) {
                baseURL = overrideInitfs
            } else if let resolved = resolveLocked(bundled: bundled, envRoot: envRoot, chosenRoot: chosenRoot, localCheckout: localCheckout) {
                baseURL = resolved.initfs
            } else {
                throw EmulatorOSStoreError.missingStockBundle
            }
        default:
            throw EmulatorOSStoreError.invalidPatchBase(base)
        }

        try fm.createDirectory(at: osDirectory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let tmpDir = osDirectory.appendingPathComponent(".patch-\(UUID().uuidString)", isDirectory: true)
        try fm.createDirectory(at: tmpDir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        defer { try? fm.removeItem(at: tmpDir) }

        let stagedInitfs = tmpDir.appendingPathComponent("initfs.cpio")
        let result = try EmulatorCPIO.patch(
            baseURL: baseURL,
            outputURL: stagedInitfs,
            operation: operation,
            validateELFs: true
        )
        let status = try applyOverrideLocked(
            initfsSource: stagedInitfs,
            imageSource: nil,
            planSource: nil,
            rollbackFloorSource: nil,
            description: "Patched initfs.cpio (\(result.entryCount) entries)",
            bundled: bundled,
            envRoot: envRoot,
            chosenRoot: chosenRoot,
            localCheckout: localCheckout,
            allowWhenShadowed: allowWhenShadowed
        )
        return (status, result.entryCount, result.byteCount)
    }

    @discardableResult
    func persistHotSwappedApp(
        name: String,
        elfData: Data,
        title: String? = nil,
        bundled: BundledEmulatorSource?,
        fallbackBaseInitfs: URL? = nil
    ) throws -> EmulatorOSStatus {
        let cleanName = try validatedHotSwapAppName(name)
        try EmulatorCPIO.validateAArch64PIEELF(elfData)

        lock.lock()
        defer { lock.unlock() }

        let fm = FileManager.default
        let overrideInitfs = overrideDirectory.appendingPathComponent("initfs.cpio")
        let hasOverrideInitfs = fm.fileExists(atPath: overrideInitfs.path)
        let baseInitfsURL: URL
        if hasOverrideInitfs {
            baseInitfsURL = overrideInitfs
        } else if let bundled {
            baseInitfsURL = bundled.initfs
        } else if let fallbackBaseInitfs, fm.fileExists(atPath: fallbackBaseInitfs.path) {
            baseInitfsURL = fallbackBaseInitfs
        } else {
            throw EmulatorOSStoreError.missingStockBundle
        }

        let effImage = effectiveImageURLForAppsBindingLocked(bundled: bundled)
        let effPlan = effectivePlanForAppsBindingLocked(bundled: bundled)
        if effImage == nil, let effPlan, effPlan.verifiedAppsBound {
            throw EmulatorOSStoreError.appsBoundMismatch(
                "Active qemu64.json declares verified.apps binding; update qemu64.bin and qemu64.json together."
            )
        }

        try fm.createDirectory(at: osDirectory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        try fm.createDirectory(at: hotswapLKGDirectory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])

        let key = Self.hotSwapLKGKey(for: cleanName)
        let lkgMetaURL = hotswapLKGDirectory.appendingPathComponent("\(key).json")
        let lkgBinURL = hotswapLKGDirectory.appendingPathComponent("\(key).bin")

        // Capture pre-hotswap LKG once (without disturbing override/previous/) before overwriting override/initfs.cpio.
        if !fm.fileExists(atPath: lkgMetaURL.path) {
            let extracted = try Self.extractAppEntryAndTitle(appName: cleanName, from: baseInitfsURL)
            let isStock = !hasOverrideInitfs && (bundled != nil)
            let lkgEntry = HotSwapLKGEntry(
                appName: cleanName,
                isStock: isStock,
                hadAppBefore: extracted.entry != nil,
                mode: extracted.entry?.mode ?? 0o100755,
                hadTitleBefore: extracted.title != nil,
                previousTitle: extracted.title
            )
            if !isStock, let prevData = extracted.entry?.data {
                try prevData.write(to: lkgBinURL, options: .atomic)
            } else if fm.fileExists(atPath: lkgBinURL.path) {
                try? fm.removeItem(at: lkgBinURL)
            }
            let encoded = try Self.jsonEncoder.encode(lkgEntry)
            try encoded.write(to: lkgMetaURL, options: .atomic)
        }

        let tmpDir = osDirectory.appendingPathComponent(".hotswap-stage-\(UUID().uuidString)", isDirectory: true)
        try fm.createDirectory(at: tmpDir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        defer { try? fm.removeItem(at: tmpDir) }

        var titles: [String: String] = [:]
        if let cleanTitle = title?.trimmingCharacters(in: .whitespacesAndNewlines), !cleanTitle.isEmpty {
            titles[cleanName] = cleanTitle
        }
        let op = EmulatorCPIO.PatchOperation(
            setFiles: [(path: "apps/\(cleanName)", data: elfData, mode: 0o100755)],
            removePaths: [],
            homeTitles: titles
        )
        let stagedInitfs = tmpDir.appendingPathComponent("initfs.cpio")
        _ = try EmulatorCPIO.patch(
            baseURL: baseInitfsURL,
            outputURL: stagedInitfs,
            operation: op,
            validateELFs: false
        )

        if let effImage {
            try verifyAppsUnboundLocked(
                effImage: effImage,
                effInitfs: stagedInitfs,
                effectivePlan: effPlan,
                updatingInitfsOnly: true
            )
        }

        return try writeOverrideInitfsInPlaceLocked(
            stagedInitfs: stagedInitfs,
            description: "Live hot-swap: \(cleanName)",
            bundled: bundled
        )
    }

    @discardableResult
    func revertHotSwappedApp(
        name: String,
        toStock: Bool = false,
        bundled: BundledEmulatorSource?
    ) throws -> EmulatorOSStatus {
        let cleanName = try validatedHotSwapAppName(name)

        lock.lock()
        defer { lock.unlock() }

        let fm = FileManager.default
        let overrideInitfs = overrideDirectory.appendingPathComponent("initfs.cpio")
        let key = Self.hotSwapLKGKey(for: cleanName)
        let lkgMetaURL = hotswapLKGDirectory.appendingPathComponent("\(key).json")
        let lkgBinURL = hotswapLKGDirectory.appendingPathComponent("\(key).bin")

        func clearAppLKG() {
            try? fm.removeItem(at: lkgMetaURL)
            try? fm.removeItem(at: lkgBinURL)
        }

        guard fm.fileExists(atPath: overrideInitfs.path) else {
            clearAppLKG()
            return statusLocked(bundled: bundled, resolved: nil)
        }

        let storedLKG: HotSwapLKGEntry? = (try? Data(contentsOf: lkgMetaURL))
            .flatMap { try? Self.jsonDecoder.decode(HotSwapLKGEntry.self, from: $0) }

        var replacementEntry: (data: Data, mode: UInt32)?
        var removeAppPath = false
        var restoreTitle: String?

        if !toStock, let lkg = storedLKG, !lkg.isStock {
            if lkg.hadAppBefore {
                guard let prevData = try? Data(contentsOf: lkgBinURL) else {
                    throw EmulatorOSStoreError.missingStockBundle
                }
                replacementEntry = (data: prevData, mode: lkg.mode)
            } else {
                removeAppPath = true
            }
            if lkg.hadTitleBefore {
                restoreTitle = lkg.previousTitle
            }
        } else {
            guard let bundled else {
                clearAppLKG()
                throw EmulatorOSStoreError.missingStockBundle
            }
            let stock = try Self.extractAppEntryAndTitle(appName: cleanName, from: bundled.initfs)
            if let stockEntry = stock.entry {
                replacementEntry = (data: stockEntry.data, mode: stockEntry.mode)
            } else {
                removeAppPath = true
            }
            if let stockTitle = stock.title {
                restoreTitle = stockTitle
            }
        }

        let tmpDir = osDirectory.appendingPathComponent(".hotswap-revert-\(UUID().uuidString)", isDirectory: true)
        try fm.createDirectory(at: tmpDir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        defer { try? fm.removeItem(at: tmpDir) }

        var setFiles: [(path: String, data: Data, mode: UInt32)] = []
        var removePaths: [String] = []
        if let replacementEntry {
            setFiles.append((path: "apps/\(cleanName)", data: replacementEntry.data, mode: replacementEntry.mode))
        } else if removeAppPath {
            removePaths.append("apps/\(cleanName)")
        }
        var homeTitles: [String: String] = [:]
        if let restoreTitle, !restoreTitle.isEmpty, !removeAppPath {
            homeTitles[cleanName] = restoreTitle
        }

        let stagedInitfs = tmpDir.appendingPathComponent("initfs.cpio")
        _ = try EmulatorCPIO.patch(
            baseURL: overrideInitfs,
            outputURL: stagedInitfs,
            operation: EmulatorCPIO.PatchOperation(setFiles: setFiles, removePaths: removePaths, homeTitles: homeTitles),
            validateELFs: false
        )

        if let effImage = effectiveImageURLForAppsBindingLocked(bundled: bundled) {
            try verifyAppsUnboundLocked(
                effImage: effImage,
                effInitfs: stagedInitfs,
                effectivePlan: effectivePlanForAppsBindingLocked(bundled: bundled),
                updatingInitfsOnly: true
            )
        }

        // If reverting restored initfs.cpio to byte-identical stock and no other override files exist,
        // collapse `override/` back to stock without touching `previous/`.
        let hasOtherOverrides = ["qemu64.bin", "qemu64.json", "rollback-floor"].contains {
            fm.fileExists(atPath: overrideDirectory.appendingPathComponent($0).path)
        }
        if !hasOtherOverrides,
           let bundled,
           let stockSha = stockDigestLocked(for: bundled.initfs, key: "initfs", in: bundled.manifest),
           let stagedSha = Self.sha256File(stagedInitfs),
           stagedSha == stockSha {
            try? fm.removeItem(at: overrideInitfs)
            if !hasOverrideLocked() {
                try? fm.removeItem(at: overrideDirectory)
            }
            var meta = loadMetadataLocked() ?? EmulatorOSMetadata()
            meta.overrideImageSha256 = nil
            meta.overrideInitfsSha256 = nil
            meta.overrideDescription = nil
            meta.stockVersion = bundled.manifest.version
            meta.stockImageSha256 = stockDigestLocked(for: bundled.imageBinary, key: "image", in: bundled.manifest)
            meta.stockInitfsSha256 = stockSha
            meta.updatedAt = Date()
            try? saveMetadataLocked(meta)

            var boot = loadBootStateLocked()
            boot.pendingVerify = false
            boot.verified = true
            boot.attempts = 0
            boot.lastError = nil
            try? saveBootStateLocked(boot)
            clearAppLKG()
            return statusLocked(bundled: bundled, resolved: nil)
        }

        let status = try writeOverrideInitfsInPlaceLocked(
            stagedInitfs: stagedInitfs,
            description: "Reverted \(cleanName) (\(toStock ? "stock" : "last-known-good"))",
            bundled: bundled
        )
        clearAppLKG()
        return status
    }

    func clearHotSwapLKG() {
        lock.lock()
        defer { lock.unlock() }
        try? FileManager.default.removeItem(at: hotswapLKGDirectory)
    }

    func resetOS(bundled: BundledEmulatorSource? = nil) throws {
        lock.lock()
        defer { lock.unlock() }

        let fm = FileManager.default
        if fm.fileExists(atPath: overrideDirectory.path) {
            try fm.removeItem(at: overrideDirectory)
        }
        if fm.fileExists(atPath: previousDirectory.path) {
            try? fm.removeItem(at: previousDirectory)
        }
        if fm.fileExists(atPath: hotswapLKGDirectory.path) {
            try? fm.removeItem(at: hotswapLKGDirectory)
        }
        digestCache.removeAll()

        var meta = loadMetadataLocked() ?? EmulatorOSMetadata()
        meta.overrideImageSha256 = nil
        meta.overrideInitfsSha256 = nil
        meta.overrideDescription = nil
        if let bundled {
            meta.stockVersion = bundled.manifest.version
            meta.stockImageSha256 = stockDigestLocked(for: bundled.imageBinary, key: "image", in: bundled.manifest)
            meta.stockInitfsSha256 = stockDigestLocked(for: bundled.initfs, key: "initfs", in: bundled.manifest)
        }
        meta.updatedAt = Date()
        if fm.fileExists(atPath: osDirectory.path) {
            try saveMetadataLocked(meta)
            var boot = loadBootStateLocked()
            boot.pendingVerify = false
            boot.verified = true
            boot.attempts = 0
            boot.lastError = nil
            boot.pendingDigest = nil
            try saveBootStateLocked(boot)
        }
    }

    // MARK: - Boot Watchdog & Auto-Fallback

    func recordBootLaunch(layer: EmulatorOSLayer) {
        lock.lock()
        defer { lock.unlock() }

        let fm = FileManager.default
        try? fm.createDirectory(at: osDirectory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        var boot = loadBootStateLocked()
        boot.lastBootStartedAt = Date()
        if layer != .override {
            boot.pendingVerify = false
        }
        try? saveBootStateLocked(boot)
    }

    func recordBootHealthy() {
        lock.lock()
        defer { lock.unlock() }

        var boot = loadBootStateLocked()
        boot.pendingVerify = false
        boot.verified = true
        boot.attempts = 0
        boot.lastError = nil
        boot.pendingDigest = nil
        boot.lastHealthyAt = Date()
        try? saveBootStateLocked(boot)
    }

    @discardableResult
    func recordBootFailure(reason: String, serialTail: String = "", maxAttempts: Int = 2) -> Bool {
        lock.lock()
        defer { lock.unlock() }

        let fm = FileManager.default
        try? fm.createDirectory(at: osDirectory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        var boot = loadBootStateLocked()
        guard hasOverrideLocked(), boot.pendingVerify, !boot.verified else {
            return false
        }

        boot.attempts += 1
        boot.lastError = reason

        let limit = max(1, maxAttempts)
        guard boot.autoFallbackEnabled, boot.attempts >= limit else {
            try? saveBootStateLocked(boot)
            return false
        }

        // Red-Team #1: swap `previous/ <-> override/` atomically FIRST when `previous/` exists,
        // then quarantine the failing tree so `override/` is never transiently absent on crash.
        let restoredPrevious: Bool
        if hasFilesLocked(in: previousDirectory) {
            do {
                try swapDirectoriesLocked(previousDirectory, overrideDirectory)
                quarantineDirectoryLocked(previousDirectory, reason: reason, serialTail: serialTail)
                restoredPrevious = true
            } catch {
                quarantineDirectoryLocked(overrideDirectory, reason: reason, serialTail: serialTail)
                restoredPrevious = false
            }
        } else {
            quarantineDirectoryLocked(overrideDirectory, reason: reason, serialTail: serialTail)
            restoredPrevious = false
        }
        digestCache.removeAll()

        var meta = loadMetadataLocked() ?? EmulatorOSMetadata()
        let img = overrideDirectory.appendingPathComponent("qemu64.bin")
        let initfs = overrideDirectory.appendingPathComponent("initfs.cpio")
        meta.overrideImageSha256 = fm.fileExists(atPath: img.path) ? sha256FileLocked(img) : nil
        meta.overrideInitfsSha256 = fm.fileExists(atPath: initfs.path) ? sha256FileLocked(initfs) : nil
        if !restoredPrevious {
            meta.overrideDescription = nil
        } else {
            meta.overrideDescription = "Restored previous override"
        }
        meta.updatedAt = Date()
        try? saveMetadataLocked(meta)

        let now = Date()
        boot.lastFallbackAt = now
        boot.pendingDigest = nil
        if restoredPrevious {
            boot.pendingVerify = true
            boot.verified = false
            boot.attempts = 0
            boot.lastFallbackReason = "Reverted failing OS override to previous override: \(reason)"
        } else {
            boot.pendingVerify = false
            boot.verified = true
            boot.attempts = 0
            boot.lastFallbackReason = "Reverted failing OS override to stock bundled OS: \(reason)"
        }
        try? saveBootStateLocked(boot)
        return true
    }

    static func factoryResetDisk(supportDirectory: URL) throws {
        let fm = FileManager.default
        let emuDir = supportDirectory.standardizedFileURL.appendingPathComponent("emulator", isDirectory: true)
        let targets = [
            "emulator.disk",
            "emulator.disk.packages",
            "emulator.disk.rootkey",
            "provisioned.json",
        ]
        for name in targets {
            let file = emuDir.appendingPathComponent(name)
            if fm.fileExists(atPath: file.path) {
                try fm.removeItem(at: file)
            }
        }
    }

    // MARK: - VBM1 Boot Manifest Parsing

    /// Parse the trailing 192-byte `VBM1` boot manifest embedded in `qemu64.bin`
    /// (matching `tools/boot_manifest.py::parse` and `find`).
    static func parseBootManifest(in imageURL: URL) -> BootManifestInfo? {
        guard let data = try? Data(contentsOf: imageURL, options: .mappedIfSafe) else { return nil }
        return parseBootManifest(in: data)
    }

    static func parseBootManifest(in data: Data) -> BootManifestInfo? {
        let magic = Data("VBM1".utf8)
        let manifestSize = 192
        guard data.count >= manifestSize else { return nil }
        var searchRange = data.startIndex..<data.endIndex
        while let match = data.range(of: magic, options: .backwards, in: searchRange) {
            let at = match.lowerBound
            if at + manifestSize <= data.count {
                let slice = Data(data[at..<(at + manifestSize)])
                if let parsed = decodeManifestBlob(slice) {
                    return parsed
                }
            }
            if at == data.startIndex { break }
            searchRange = data.startIndex..<at
        }
        return nil
    }

    private static func decodeManifestBlob(_ blob: Data) -> BootManifestInfo? {
        guard blob.count == 192,
              blob[0] == 0x56, blob[1] == 0x42, blob[2] == 0x4D, blob[3] == 0x31 else { // "VBM1"
            return nil
        }
        let keyID = loadLE32(blob, at: 4)
        let version = loadLE32(blob, at: 8)
        let targetData = blob[12..<16]
        let target = String(bytes: targetData, encoding: .utf8) ?? ""
        let kernelLen = loadLE32(blob, at: 16)
        let rootLen = loadLE32(blob, at: 20)
        let appsLen = loadLE32(blob, at: 24)
        let flags = loadLE32(blob, at: 28)
        let appsDigest = Data(blob[96..<128])
        let zeroDigest = Data(count: 32)
        if (flags & ~UInt32(1)) != 0 { return nil }
        if flags == 0 && (appsLen != 0 || appsDigest != zeroDigest) { return nil }
        guard kernelLen > 0, rootLen > 0 else { return nil }
        return BootManifestInfo(
            keyID: keyID,
            version: version,
            target: target,
            kernelLen: kernelLen,
            rootLen: rootLen,
            appsLen: appsLen,
            flags: flags,
            appsDigest: appsDigest
        )
    }

    // MARK: - Private Implementation

    private func resolveLocked(
        bundled: BundledEmulatorSource?,
        envRoot: URL?,
        chosenRoot: URL?,
        localCheckout: URL?
    ) -> ResolvedEmulatorSource? {
        if let envResolved = resolveExternalLocked(envRoot, bundled: bundled) {
            return envResolved
        }
        if let chosenResolved = resolveExternalLocked(chosenRoot, bundled: bundled) {
            return chosenResolved
        }
        if let bundled {
            return resolveBundledWithOverrideLocked(bundled)
        }
        if let localResolved = resolveExternalLocked(localCheckout, bundled: nil) {
            return localResolved
        }
        return nil
    }

    private func resolveBundledWithOverrideLocked(_ bundled: BundledEmulatorSource) -> ResolvedEmulatorSource {
        let fm = FileManager.default
        let ovInitfs = overrideDirectory.appendingPathComponent("initfs.cpio")
        let ovImage = overrideDirectory.appendingPathComponent("qemu64.bin")
        let ovPlan = overrideDirectory.appendingPathComponent("qemu64.json")
        let ovFloor = overrideDirectory.appendingPathComponent("rollback-floor")

        var plan = bundled.plan
        var hasCustomPlan = false
        if fm.fileExists(atPath: ovPlan.path),
           let data = try? Data(contentsOf: ovPlan),
           let decoded = try? Self.jsonDecoder.decode(EmulatorImagePlan.self, from: data),
           !decoded.image.isEmpty,
           decoded.load != 0,
           decoded.entry != 0 {
            plan = decoded
            hasCustomPlan = true
        }

        let hasCustomInitfs = fm.fileExists(atPath: ovInitfs.path)
        let hasCustomImage = fm.fileExists(atPath: ovImage.path)
        let hasCustomFloor = fm.fileExists(atPath: ovFloor.path)
        let overrideActive = hasCustomInitfs || hasCustomImage || hasCustomPlan || hasCustomFloor

        let initfs = hasCustomInitfs ? ovInitfs : bundled.initfs
        let imageBinary = hasCustomImage ? ovImage : bundled.imageBinary
        var rollbackFloor = bundled.rollbackFloor
        if hasCustomFloor,
           let text = try? String(contentsOf: ovFloor, encoding: .utf8).trimmingCharacters(in: .whitespacesAndNewlines),
           let value = Int(text), value >= 0 {
            rollbackFloor = value
        }

        let updateAvailable = overrideActive && isStockUpdateAvailableLocked(bundled: bundled)
        return ResolvedEmulatorSource(
            layer: overrideActive ? .override : .stock,
            qemuBinary: bundled.qemuBinary,
            qemuShareDir: bundled.qemuShareDir,
            manifest: bundled.manifest,
            plan: plan,
            imageBinary: imageBinary,
            initfs: initfs,
            rollbackFloor: rollbackFloor,
            checkoutRoot: nil,
            usesBundledQemu: true,
            stockUpdateAvailable: updateAvailable
        )
    }

    private func resolveExternalLocked(_ root: URL?, bundled: BundledEmulatorSource?) -> ResolvedEmulatorSource? {
        guard let root else { return nil }
        let fm = FileManager.default
        let standardized = root.standardizedFileURL

        if let standalone = try? BundledEmulatorSource.load(from: standardized) {
            return ResolvedEmulatorSource(
                layer: .checkout,
                qemuBinary: standalone.qemuBinary,
                qemuShareDir: standalone.qemuShareDir,
                manifest: standalone.manifest,
                plan: standalone.plan,
                imageBinary: standalone.imageBinary,
                initfs: standalone.initfs,
                rollbackFloor: standalone.rollbackFloor,
                checkoutRoot: standardized,
                usesBundledQemu: true,
                stockUpdateAvailable: false
            )
        }

        let hasRunPy = fm.fileExists(atPath: standardized.appendingPathComponent("tools/run.py").path)
        let checkoutImageDir = standardized.appendingPathComponent("build/sel4/qemu-aarch64", isDirectory: true)
        let imageDir: URL?
        if fm.fileExists(atPath: checkoutImageDir.appendingPathComponent("qemu64.json").path) {
            imageDir = checkoutImageDir
        } else if fm.fileExists(atPath: standardized.appendingPathComponent("qemu64.json").path) {
            imageDir = standardized
        } else {
            imageDir = nil
        }

        guard let imgDir = imageDir,
              let planData = try? Data(contentsOf: imgDir.appendingPathComponent("qemu64.json")),
              let plan = try? Self.jsonDecoder.decode(EmulatorImagePlan.self, from: planData),
              !plan.image.isEmpty,
              !plan.image.hasPrefix("/"),
              !plan.image.contains("..") else {
            return nil
        }

        let imageBinary = imgDir.appendingPathComponent(plan.image).standardizedFileURL
        let initfs = imgDir.appendingPathComponent("initfs.cpio").standardizedFileURL
        guard BundledEmulatorSource.isInside(imageBinary, directory: imgDir),
              fm.fileExists(atPath: imageBinary.path),
              fm.fileExists(atPath: initfs.path) else {
            return nil
        }

        var rollbackFloor: Int?
        let floorURL = imgDir.appendingPathComponent("rollback-floor")
        if fm.fileExists(atPath: floorURL.path),
           let text = try? String(contentsOf: floorURL, encoding: .utf8).trimmingCharacters(in: .whitespacesAndNewlines),
           let value = Int(text), value >= 0 {
            rollbackFloor = value
        }

        let boardSpec = hasRunPy ? Self.loadCheckoutBoardSpec(repoRoot: standardized, boardName: plan.board ?? "qemu64") : nil
        let fallbackManifest = BundledEmulatorManifest(
            schemaVersion: 1,
            arch: "aarch64",
            qemuBinary: bundled?.manifest.qemuBinary ?? "qemu-system-aarch64",
            qemuShareDir: bundled?.manifest.qemuShareDir,
            imageDir: ".",
            imagePlan: "qemu64.json",
            initfs: "initfs.cpio",
            machine: boardSpec?.machine ?? bundled?.manifest.machine ?? "virt,gic-version=3",
            cpu: boardSpec?.cpu ?? bundled?.manifest.cpu ?? "cortex-a53",
            accel: bundled?.manifest.accel,
            cores: plan.cores ?? boardSpec?.cores ?? bundled?.manifest.cores ?? 4,
            memory: boardSpec?.memory ?? bundled?.manifest.memory ?? "1G",
            version: bundled?.manifest.version,
            sha256: nil
        )

        let usesBundled = bundled != nil
        return ResolvedEmulatorSource(
            layer: .checkout,
            qemuBinary: bundled?.qemuBinary ?? URL(fileURLWithPath: "/usr/bin/env"),
            qemuShareDir: bundled?.qemuShareDir,
            manifest: fallbackManifest,
            plan: plan,
            imageBinary: imageBinary,
            initfs: initfs,
            rollbackFloor: rollbackFloor,
            checkoutRoot: hasRunPy ? standardized : nil,
            usesBundledQemu: usesBundled,
            stockUpdateAvailable: false
        )
    }

    private func statusLocked(
        bundled: BundledEmulatorSource?,
        resolved: ResolvedEmulatorSource?,
        envRoot: URL? = nil,
        chosenRoot: URL? = nil,
        localCheckout: URL? = nil
    ) -> EmulatorOSStatus {
        let active = resolved ?? resolveLocked(
            bundled: bundled,
            envRoot: envRoot,
            chosenRoot: chosenRoot,
            localCheckout: localCheckout
        )
        let meta = loadMetadataLocked()
        let boot = loadBootStateLocked()

        let ovActive = hasOverrideLocked()
        let hasPrev = hasFilesLocked(in: previousDirectory)

        let activeImg = active?.imageBinary
        let activeInit = active?.initfs
        let activeImgBytes = activeImg.flatMap { fileSizeLocked($0) }
        let activeInitBytes = activeInit.flatMap { fileSizeLocked($0) }
        let activeImgSha = activeImg.flatMap { sha256FileLocked($0) }
        let activeInitSha = activeInit.flatMap { sha256FileLocked($0) }

        let vbm = activeImg.flatMap { Self.parseBootManifest(in: $0) }
        let appsBound = (vbm?.appsBound ?? false) || (active?.plan.verifiedAppsBound ?? false)

        let stockImgSha = bundled.flatMap { stockDigestLocked(for: $0.imageBinary, key: "image", in: $0.manifest) }
        let stockInitSha = bundled.flatMap { stockDigestLocked(for: $0.initfs, key: "initfs", in: $0.manifest) }

        return EmulatorOSStatus(
            layer: active?.layer ?? .stock,
            stockAvailable: bundled != nil,
            overrideActive: ovActive,
            hasPreviousOverride: hasPrev,
            checkoutRoot: active?.checkoutRoot?.path,
            stockVersion: bundled?.manifest.version,
            stockImageSha256: stockImgSha,
            stockInitfsSha256: stockInitSha,
            activeImagePath: activeImg?.path,
            activeImageSha256: activeImgSha,
            activeImageBytes: activeImgBytes,
            activeInitfsPath: activeInit?.path,
            activeInitfsSha256: activeInitSha,
            activeInitfsBytes: activeInitBytes,
            overrideDescription: ovActive ? meta?.overrideDescription : nil,
            bootState: boot,
            stockUpdateAvailable: active?.stockUpdateAvailable ?? false,
            appsBound: appsBound
        )
    }

    private func applyOverrideLocked(
        initfsSource: URL?,
        imageSource: URL?,
        planSource: URL?,
        rollbackFloorSource: URL?,
        description: String?,
        bundled: BundledEmulatorSource?,
        envRoot: URL? = nil,
        chosenRoot: URL? = nil,
        localCheckout: URL? = nil,
        allowWhenShadowed: Bool = false
    ) throws -> EmulatorOSStatus {
        guard initfsSource != nil || imageSource != nil || planSource != nil || rollbackFloorSource != nil else {
            throw EmulatorOSStoreError.missingInput
        }
        if !allowWhenShadowed, let shadowReason = externalShadowDescriptionLocked(envRoot: envRoot, chosenRoot: chosenRoot, bundled: bundled) {
            throw EmulatorOSStoreError.shadowedByExternalRoot(shadowReason)
        }

        let fm = FileManager.default
        if let initfsSource {
            guard fm.fileExists(atPath: initfsSource.path) else {
                throw EmulatorOSStoreError.fileNotFound(initfsSource.path)
            }
            let bytes = fileSizeLocked(initfsSource) ?? 0
            guard bytes > 0 else {
                throw EmulatorOSStoreError.emptyImage(initfsSource.path)
            }
            _ = try EmulatorCPIO.validateArchive(at: initfsSource)
        }

        var decodedPlan: EmulatorImagePlan?
        if let planSource {
            guard fm.fileExists(atPath: planSource.path) else {
                throw EmulatorOSStoreError.fileNotFound(planSource.path)
            }
            let data = try Data(contentsOf: planSource)
            guard let plan = try? Self.jsonDecoder.decode(EmulatorImagePlan.self, from: data) else {
                throw EmulatorOSStoreError.invalidPlan("unreadable JSON")
            }
            guard !plan.image.isEmpty,
                  !plan.image.hasPrefix("/"),
                  !plan.image.contains(".."),
                  plan.load != 0,
                  plan.entry != 0 else {
                throw EmulatorOSStoreError.invalidPlan("invalid image/load/entry values")
            }
            decodedPlan = plan
        }

        if let imageSource {
            guard fm.fileExists(atPath: imageSource.path) else {
                throw EmulatorOSStoreError.fileNotFound(imageSource.path)
            }
            guard (fileSizeLocked(imageSource) ?? 0) > 0 else {
                throw EmulatorOSStoreError.emptyImage(imageSource.path)
            }
        }

        if let rollbackFloorSource {
            guard fm.fileExists(atPath: rollbackFloorSource.path) else {
                throw EmulatorOSStoreError.fileNotFound(rollbackFloorSource.path)
            }
            let text = try String(contentsOf: rollbackFloorSource, encoding: .utf8)
                .trimmingCharacters(in: .whitespacesAndNewlines)
            guard let floorVal = Int(text), floorVal >= 0 else {
                throw EmulatorOSStoreError.invalidRollbackFloor
            }
        }

        let currentOvInitfs = overrideDirectory.appendingPathComponent("initfs.cpio")
        let currentOvImage = overrideDirectory.appendingPathComponent("qemu64.bin")
        let currentOvPlan = overrideDirectory.appendingPathComponent("qemu64.json")

        let fallbackSource = resolveLocked(bundled: bundled, envRoot: envRoot, chosenRoot: chosenRoot, localCheckout: localCheckout)
        let effectiveInitfs = initfsSource
            ?? (fm.fileExists(atPath: currentOvInitfs.path) ? currentOvInitfs : nil)
            ?? bundled?.initfs
            ?? fallbackSource?.initfs
        let effectiveImage = imageSource
            ?? (fm.fileExists(atPath: currentOvImage.path) ? currentOvImage : nil)
            ?? bundled?.imageBinary
            ?? fallbackSource?.imageBinary
        let effectivePlan: EmulatorImagePlan? = decodedPlan
            ?? (fm.fileExists(atPath: currentOvPlan.path)
                ? (try? Data(contentsOf: currentOvPlan)).flatMap { try? Self.jsonDecoder.decode(EmulatorImagePlan.self, from: $0) }
                : nil)
            ?? bundled?.plan
            ?? fallbackSource?.plan

        guard let effImage = effectiveImage, fm.fileExists(atPath: effImage.path) else {
            throw EmulatorOSStoreError.missingStockBundle
        }
        guard let effInitfs = effectiveInitfs, fm.fileExists(atPath: effInitfs.path) else {
            throw EmulatorOSStoreError.missingStockBundle
        }

        // Fail fast if `qemu64.bin` binds `/apps` (`VBM1` `APPS_BOUND = 1`) and initfs does not match.
        try verifyAppsUnboundLocked(
            effImage: effImage,
            effInitfs: effInitfs,
            effectivePlan: effectivePlan,
            updatingInitfsOnly: initfsSource != nil && imageSource == nil && planSource == nil
        )

        try fm.createDirectory(at: osDirectory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let staging = osDirectory.appendingPathComponent(".staging-\(UUID().uuidString)", isDirectory: true)
        try fm.createDirectory(at: staging, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        defer { try? fm.removeItem(at: staging) }

        // Seed staging with any preserved override files before overwriting with new inputs.
        if fm.fileExists(atPath: overrideDirectory.path) {
            for name in ["initfs.cpio", "qemu64.bin", "qemu64.json", "rollback-floor"] {
                let src = overrideDirectory.appendingPathComponent(name)
                if fm.fileExists(atPath: src.path) {
                    try fm.copyItem(at: src, to: staging.appendingPathComponent(name))
                }
            }
        }

        if let initfsSource {
            let dst = staging.appendingPathComponent("initfs.cpio")
            if fm.fileExists(atPath: dst.path) { try fm.removeItem(at: dst) }
            try fm.copyItem(at: initfsSource, to: dst)
        }
        if let imageSource {
            let dst = staging.appendingPathComponent("qemu64.bin")
            if fm.fileExists(atPath: dst.path) { try fm.removeItem(at: dst) }
            try fm.copyItem(at: imageSource, to: dst)
        }
        if let planSource {
            let dst = staging.appendingPathComponent("qemu64.json")
            if fm.fileExists(atPath: dst.path) { try fm.removeItem(at: dst) }
            try fm.copyItem(at: planSource, to: dst)
        }
        if let rollbackFloorSource {
            let dst = staging.appendingPathComponent("rollback-floor")
            if fm.fileExists(atPath: dst.path) { try fm.removeItem(at: dst) }
            try fm.copyItem(at: rollbackFloorSource, to: dst)
        }

        // Red-Team #1: persist boot-state.json (pendingVerify=true, verified=false, pendingDigest=v2)
        // atomically BEFORE touching `override/`, then use rename or RENAME_SWAP.
        let stagedImg = staging.appendingPathComponent("qemu64.bin")
        let stagedInit = staging.appendingPathComponent("initfs.cpio")
        let stagedImgSha = fm.fileExists(atPath: stagedImg.path) ? sha256FileLocked(stagedImg) : sha256FileLocked(effImage)
        let stagedInitSha = fm.fileExists(atPath: stagedInit.path) ? sha256FileLocked(stagedInit) : sha256FileLocked(effInitfs)
        let pendingDigest = "\(stagedImgSha ?? ""):\(stagedInitSha ?? "")"

        let previousBootState = loadBootStateLocked()
        var nextBoot = previousBootState
        nextBoot.pendingVerify = true
        nextBoot.verified = false
        nextBoot.attempts = 0
        nextBoot.lastError = nil
        nextBoot.pendingDigest = pendingDigest
        try saveBootStateLocked(nextBoot)

        do {
            if !hasOverrideLocked() {
                if fm.fileExists(atPath: overrideDirectory.path) {
                    try fm.removeItem(at: overrideDirectory)
                }
                if Darwin.rename(staging.path, overrideDirectory.path) != 0 {
                    throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
                }
            } else {
                try swapDirectoriesLocked(staging, overrideDirectory)
                if fm.fileExists(atPath: previousDirectory.path) {
                    try fm.removeItem(at: previousDirectory)
                }
                if Darwin.rename(staging.path, previousDirectory.path) != 0 {
                    try? fm.moveItem(at: staging, to: previousDirectory)
                }
            }
        } catch {
            try? saveBootStateLocked(previousBootState)
            throw error
        }
        try? fm.removeItem(at: hotswapLKGDirectory)
        digestCache.removeAll()

        let existingMeta = loadMetadataLocked() ?? EmulatorOSMetadata()
        var meta = existingMeta
        meta.schemaVersion = 1
        if let bundled {
            meta.stockVersion = bundled.manifest.version
            meta.stockImageSha256 = stockDigestLocked(for: bundled.imageBinary, key: "image", in: bundled.manifest)
            meta.stockInitfsSha256 = stockDigestLocked(for: bundled.initfs, key: "initfs", in: bundled.manifest)
        }
        let ovImg = overrideDirectory.appendingPathComponent("qemu64.bin")
        let ovInit = overrideDirectory.appendingPathComponent("initfs.cpio")
        meta.overrideImageSha256 = fm.fileExists(atPath: ovImg.path) ? sha256FileLocked(ovImg) : nil
        meta.overrideInitfsSha256 = fm.fileExists(atPath: ovInit.path) ? sha256FileLocked(ovInit) : nil
        if let description, !description.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            meta.overrideDescription = description
        } else if meta.overrideDescription == nil {
            meta.overrideDescription = "Custom OS override"
        }
        meta.updatedAt = Date()
        try saveMetadataLocked(meta)

        return statusLocked(
            bundled: bundled,
            resolved: nil,
            envRoot: envRoot,
            chosenRoot: chosenRoot,
            localCheckout: localCheckout
        )
    }

    private struct HotSwapLKGEntry: Codable {
        var appName: String
        var isStock: Bool
        var hadAppBefore: Bool
        var mode: UInt32
        var hadTitleBefore: Bool
        var previousTitle: String?
    }

    private func validatedHotSwapAppName(_ name: String) throws -> String {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty,
              !trimmed.contains("/"),
              !trimmed.contains(".."),
              !trimmed.contains("\t"),
              !trimmed.contains("\n"),
              !trimmed.hasPrefix(".") else {
            throw CPIOError.invalidPath(name)
        }
        return trimmed
    }

    private static func hotSwapLKGKey(for appName: String) -> String {
        Data(appName.utf8).map { String(format: "%02x", $0) }.joined()
    }

    private static func extractAppEntryAndTitle(
        appName: String,
        from initfsURL: URL
    ) throws -> (entry: CPIOEntry?, title: String?) {
        let entries = try EmulatorCPIO.readEntries(from: initfsURL)
        let targetPath = "apps/\(appName)"
        let entry = entries.first { $0.path == targetPath && !$0.isDirectory }
        var title: String?
        if let homeData = entries.first(where: { $0.path == "apps/.home" })?.data,
           let text = String(data: homeData, encoding: .utf8) {
            for line in text.split(separator: "\n", omittingEmptySubsequences: true) {
                let parts = line.split(separator: "\t", maxSplits: 1, omittingEmptySubsequences: false)
                if parts.count == 2, String(parts[0]) == appName {
                    title = String(parts[1])
                    break
                }
            }
        }
        return (entry, title)
    }

    private func effectiveImageURLForAppsBindingLocked(bundled: BundledEmulatorSource?) -> URL? {
        let fm = FileManager.default
        let ovImage = overrideDirectory.appendingPathComponent("qemu64.bin")
        if fm.fileExists(atPath: ovImage.path) {
            return ovImage
        }
        if let bundled, fm.fileExists(atPath: bundled.imageBinary.path) {
            return bundled.imageBinary
        }
        return nil
    }

    private func effectivePlanForAppsBindingLocked(bundled: BundledEmulatorSource?) -> EmulatorImagePlan? {
        let fm = FileManager.default
        let ovPlan = overrideDirectory.appendingPathComponent("qemu64.json")
        if fm.fileExists(atPath: ovPlan.path),
           let data = try? Data(contentsOf: ovPlan),
           let plan = try? Self.jsonDecoder.decode(EmulatorImagePlan.self, from: data) {
            return plan
        }
        return bundled?.plan
    }

    private func verifyAppsUnboundLocked(
        effImage: URL,
        effInitfs: URL,
        effectivePlan: EmulatorImagePlan?,
        updatingInitfsOnly: Bool
    ) throws {
        if let vbm = Self.parseBootManifest(in: effImage), vbm.appsBound {
            let initfsData = try Data(contentsOf: effInitfs, options: .mappedIfSafe)
            let initfsDigest = Data(SHA256.hash(data: initfsData))
            if UInt64(initfsData.count) != UInt64(vbm.appsLen) || initfsDigest != vbm.appsDigest {
                throw EmulatorOSStoreError.appsBoundMismatch(
                    "initfs.cpio (\(initfsData.count) B) does not match VBM1 bound /apps digest (\(vbm.appsLen) B)."
                )
            }
        } else if let effectivePlan, effectivePlan.verifiedAppsBound, updatingInitfsOnly {
            throw EmulatorOSStoreError.appsBoundMismatch(
                "Active qemu64.json declares verified.apps binding; update qemu64.bin and qemu64.json together."
            )
        }
    }

    private func writeOverrideInitfsInPlaceLocked(
        stagedInitfs: URL,
        description: String,
        bundled: BundledEmulatorSource?
    ) throws -> EmulatorOSStatus {
        let fm = FileManager.default
        try fm.createDirectory(at: overrideDirectory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let dst = overrideDirectory.appendingPathComponent("initfs.cpio")
        if fm.fileExists(atPath: dst.path) {
            _ = try fm.replaceItemAt(dst, withItemAt: stagedInitfs, backupItemName: nil, options: .usingNewMetadataOnly)
        } else {
            try fm.moveItem(at: stagedInitfs, to: dst)
        }
        digestCache.removeAll()

        var meta = loadMetadataLocked() ?? EmulatorOSMetadata()
        meta.schemaVersion = 1
        if let bundled {
            meta.stockVersion = bundled.manifest.version
            meta.stockImageSha256 = stockDigestLocked(for: bundled.imageBinary, key: "image", in: bundled.manifest)
            meta.stockInitfsSha256 = stockDigestLocked(for: bundled.initfs, key: "initfs", in: bundled.manifest)
        }
        let ovImg = overrideDirectory.appendingPathComponent("qemu64.bin")
        meta.overrideImageSha256 = fm.fileExists(atPath: ovImg.path) ? sha256FileLocked(ovImg) : nil
        meta.overrideInitfsSha256 = sha256FileLocked(dst)
        meta.overrideDescription = description
        meta.updatedAt = Date()
        try saveMetadataLocked(meta)

        var boot = loadBootStateLocked()
        boot.pendingVerify = true
        boot.verified = false
        boot.attempts = 0
        boot.lastError = nil
        boot.pendingDigest = nil
        try saveBootStateLocked(boot)

        return statusLocked(bundled: bundled, resolved: nil)
    }

    private func quarantineDirectoryLocked(_ targetDir: URL, reason: String, serialTail: String) {
        let fm = FileManager.default
        guard fm.fileExists(atPath: targetDir.path) else { return }
        try? fm.createDirectory(at: quarantineDirectory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])

        let stamp = ISO8601DateFormatter().string(from: Date()).replacingOccurrences(of: ":", with: "-")
        let dest = quarantineDirectory.appendingPathComponent("fail-\(stamp)-\(UUID().uuidString.prefix(6))", isDirectory: true)
        do {
            try fm.moveItem(at: targetDir, to: dest)
            let report = """
            timestamp: \(stamp)
            reason: \(reason)

            --- serial tail ---
            \(serialTail)
            """
            try? Data(report.utf8).write(to: dest.appendingPathComponent("failure.txt"), options: .atomic)
        } catch {
            try? fm.removeItem(at: targetDir)
        }

        // Retain at most 5 quarantined entries.
        if let items = try? fm.contentsOfDirectory(
            at: quarantineDirectory,
            includingPropertiesForKeys: [.creationDateKey],
            options: [.skipsHiddenFiles]
        ), items.count > 5 {
            let sorted = items.sorted { a, b in
                let da = (try? a.resourceValues(forKeys: [.creationDateKey]).creationDate) ?? .distantPast
                let db = (try? b.resourceValues(forKeys: [.creationDateKey]).creationDate) ?? .distantPast
                return da < db
            }
            for old in sorted.prefix(items.count - 5) {
                try? fm.removeItem(at: old)
            }
        }
    }

    private func swapDirectoriesLocked(_ a: URL, _ b: URL) throws {
        if Darwin.renamex_np(a.path, b.path, UInt32(RENAME_SWAP)) == 0 {
            return
        }
        let err = errno
        guard err == ENOTSUP || err == EINVAL else {
            throw POSIXError(POSIXErrorCode(rawValue: err) ?? .EIO)
        }
        // Fallback on filesystems without RENAME_SWAP support.
        let fm = FileManager.default
        let backup = osDirectory.appendingPathComponent(".swap-bak-\(UUID().uuidString)", isDirectory: true)
        try? fm.removeItem(at: backup)
        try fm.moveItem(at: b, to: backup)
        do {
            try fm.moveItem(at: a, to: b)
            try fm.moveItem(at: backup, to: a)
        } catch {
            if !fm.fileExists(atPath: b.path) && fm.fileExists(atPath: backup.path) {
                try? fm.moveItem(at: backup, to: b)
            }
            throw error
        }
    }

    private func externalShadowDescriptionLocked(
        envRoot: URL?,
        chosenRoot: URL?,
        bundled: BundledEmulatorSource?
    ) -> String? {
        if let envRoot, resolveExternalLocked(envRoot, bundled: bundled) != nil {
            return "External VIOLET_EMULATOR_ROOT (\(envRoot.path)) shadows os/override; clear it or pass allowWhenShadowed."
        }
        if let chosenRoot, resolveExternalLocked(chosenRoot, bundled: bundled) != nil {
            return "Selected checkout (\(chosenRoot.path)) shadows os/override; clear it or pass allowWhenShadowed."
        }
        return nil
    }

    private func cleanupStaleTempDirs() {
        let fm = FileManager.default
        guard let items = try? fm.contentsOfDirectory(at: osDirectory, includingPropertiesForKeys: nil) else {
            return
        }
        for item in items {
            let name = item.lastPathComponent
            if name.hasPrefix(".staging-") || name.hasPrefix(".patch-") || name.hasPrefix(".swap-bak-") {
                try? fm.removeItem(at: item)
            }
        }
    }

    private func hasOverrideLocked() -> Bool {
        hasFilesLocked(in: overrideDirectory)
    }

    private func hasFilesLocked(in dir: URL) -> Bool {
        let fm = FileManager.default
        for name in ["initfs.cpio", "qemu64.bin", "qemu64.json", "rollback-floor"] {
            if fm.fileExists(atPath: dir.appendingPathComponent(name).path) {
                return true
            }
        }
        return false
    }

    private func isStockUpdateAvailableLocked(bundled: BundledEmulatorSource) -> Bool {
        guard let meta = loadMetadataLocked() else { return false }
        if meta.stockVersion != bundled.manifest.version {
            return true
        }
        if let recordedImg = meta.stockImageSha256,
           let currentImg = stockDigestLocked(for: bundled.imageBinary, key: "image", in: bundled.manifest),
           recordedImg != currentImg {
            return true
        }
        if let recordedInit = meta.stockInitfsSha256,
           let currentInit = stockDigestLocked(for: bundled.initfs, key: "initfs", in: bundled.manifest),
           recordedInit != currentInit {
            return true
        }
        return false
    }

    private func stockDigestLocked(for url: URL, key: String, in manifest: BundledEmulatorManifest) -> String? {
        if let precomputed = manifest.sha256?[key], !precomputed.isEmpty {
            return precomputed
        }
        return sha256FileLocked(url)
    }

    private func loadMetadataLocked() -> EmulatorOSMetadata? {
        guard let data = try? Data(contentsOf: metadataURL) else { return nil }
        return try? Self.jsonDecoder.decode(EmulatorOSMetadata.self, from: data)
    }

    private func saveMetadataLocked(_ metadata: EmulatorOSMetadata) throws {
        try FileManager.default.createDirectory(at: osDirectory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let data = try Self.jsonEncoder.encode(metadata)
        try writeAtomically(data, to: metadataURL)
    }

    private func loadBootStateLocked() -> EmulatorBootState {
        guard let data = try? Data(contentsOf: bootStateURL),
              let decoded = try? Self.jsonDecoder.decode(EmulatorBootState.self, from: data) else {
            return EmulatorBootState()
        }
        return decoded
    }

    private func saveBootStateLocked(_ state: EmulatorBootState) throws {
        try FileManager.default.createDirectory(at: osDirectory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let data = try Self.jsonEncoder.encode(state)
        try writeAtomically(data, to: bootStateURL)
    }

    private func fileSizeLocked(_ url: URL) -> Int? {
        let attrs = try? FileManager.default.attributesOfItem(atPath: url.path)
        return (attrs?[.size] as? NSNumber)?.intValue
    }

    private func writeAtomically(_ data: Data, to url: URL) throws {
        let fm = FileManager.default
        let parent = url.deletingLastPathComponent()
        let tmp = parent.appendingPathComponent(".\(url.lastPathComponent).\(UUID().uuidString).tmp")
        defer { try? fm.removeItem(at: tmp) }
        guard fm.createFile(atPath: tmp.path, contents: data, attributes: [.posixPermissions: 0o600]) else {
            throw CocoaError(.fileWriteUnknown)
        }
        if Darwin.rename(tmp.path, url.path) != 0 {
            throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
        }
    }

    private static func loadCheckoutBoardSpec(repoRoot: URL, boardName: String) -> (machine: String?, cpu: String?, cores: Int?, memory: String?)? {
        guard !boardName.isEmpty, !boardName.contains("/"), !boardName.contains("..") else { return nil }
        let boardURL = repoRoot
            .appendingPathComponent("targets/board", isDirectory: true)
            .appendingPathComponent("\(boardName).json")
        guard let data = try? Data(contentsOf: boardURL),
              let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return nil
        }
        let emu = obj["emulator"] as? [String: Any]
        return (
            machine: emu?["machine"] as? String,
            cpu: obj["cpu"] as? String,
            cores: obj["cores"] as? Int,
            memory: emu?["memory"] as? String
        )
    }

    private func sha256FileLocked(_ url: URL) -> String? {
        var st = Darwin.stat()
        guard stat(url.path, &st) == 0 else {
            digestCache.removeValue(forKey: url.path)
            return nil
        }
        let key = StatCacheKey(
            ino: UInt64(st.st_ino),
            mtimeSec: st.st_mtimespec.tv_sec,
            mtimeNsec: st.st_mtimespec.tv_nsec,
            size: st.st_size
        )
        if let hit = digestCache[url.path], hit.key == key {
            return hit.sha256
        }
        guard let digest = Self.sha256File(url) else { return nil }
        digestCache[url.path] = StatCacheEntry(key: key, sha256: digest)
        return digest
    }

    private static func sha256File(_ url: URL) -> String? {
        guard let data = try? Data(contentsOf: url, options: .mappedIfSafe) else { return nil }
        return Data(SHA256.hash(data: data)).map { String(format: "%02x", $0) }.joined()
    }

    private static func loadLE32(_ data: Data, at offset: Int) -> UInt32 {
        UInt32(data[offset])
            | (UInt32(data[offset + 1]) << 8)
            | (UInt32(data[offset + 2]) << 16)
            | (UInt32(data[offset + 3]) << 24)
    }
}
