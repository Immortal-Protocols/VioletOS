// Discovery, read-only manifest validation, per-profile Application Support disk storage,
// and QEMU command construction for the bundled VioletOS AArch64 emulator.
// Foundation + CryptoKit + CommonCrypto only so Tests/BundledEmulatorHost.swift runs it directly.
import CommonCrypto
import CryptoKit
import Darwin
import Foundation

struct BundledEmulatorManifest: Codable, Equatable {
    var schemaVersion: Int
    var arch: String
    var qemuBinary: String
    var qemuShareDir: String?
    var imageDir: String
    var imagePlan: String
    var initfs: String
    var machine: String
    var cpu: String
    var cores: Int
    var memory: String
    var version: String?
    var sha256: [String: String]?
}

struct EmulatorImagePlan: Codable, Equatable {
    struct Verified: Codable, Equatable {
        var version: Int?
        var kernel: [UInt64]?
        var root: [UInt64]?
        var apps: [UInt64]?

        init(
            version: Int? = nil,
            kernel: [UInt64]? = nil,
            root: [UInt64]? = nil,
            apps: [UInt64]? = nil
        ) {
            self.version = version
            self.kernel = kernel
            self.root = root
            self.apps = apps
        }
    }

    var board: String?
    var image: String
    var load: UInt64
    var entry: UInt64
    var cores: Int?
    var verified: Verified?

    init(
        board: String? = nil,
        image: String,
        load: UInt64,
        entry: UInt64,
        cores: Int? = nil,
        verified: Verified? = nil
    ) {
        self.board = board
        self.image = image
        self.load = load
        self.entry = entry
        self.cores = cores
        self.verified = verified
    }

    var verifiedAppsBound: Bool {
        verified?.apps != nil
    }
}

struct BundledEmulatorSource: Equatable {
    let root: URL
    let manifest: BundledEmulatorManifest
    let plan: EmulatorImagePlan
    let qemuBinary: URL
    let qemuShareDir: URL?
    let imageBinary: URL
    let initfs: URL
    let rollbackFloor: Int?

    var supervisorBinary: URL? {
        Self.locateSupervisor(relativeToQemuBinary: qemuBinary)
    }

    static func locateSupervisor(
        relativeToQemuBinary qemuBinary: URL? = nil,
        bundleURL: URL = Bundle.main.bundleURL
    ) -> URL? {
        let fm = FileManager.default
        var candidates: [URL] = []
        if let qemuBinary {
            candidates.append(
                qemuBinary.deletingLastPathComponent()
                    .deletingLastPathComponent()
                    .appendingPathComponent("emulator-supervisor")
            )
        }
        candidates.append(bundleURL.appendingPathComponent("Contents/Helpers/emulator-supervisor"))
        return candidates.first { fm.isExecutableFile(atPath: $0.path) }
    }

    /// Discover a valid read-only bundled emulator:
    /// 1. `VIOLET_BUNDLED_EMULATOR_DIR` environment override (for tests/debugging)
    /// 2. `<bundleResourceURL>/Emulator` (shipped inside `Violet Agent.app/Contents/Resources/Emulator`)
    static func discover(
        bundleResourceURL: URL? = Bundle.main.resourceURL,
        environment: [String: String] = ProcessInfo.processInfo.environment
    ) -> BundledEmulatorSource? {
        var candidates: [URL] = []
        if let envDir = environment["VIOLET_BUNDLED_EMULATOR_DIR"]?.trimmingCharacters(in: .whitespacesAndNewlines),
           !envDir.isEmpty {
            candidates.append(URL(fileURLWithPath: envDir, isDirectory: true))
        }
        if let res = bundleResourceURL {
            candidates.append(res.appendingPathComponent("Emulator", isDirectory: true))
        }
        for candidate in candidates {
            if let source = try? load(from: candidate) {
                return source
            }
        }
        return nil
    }

    /// Validate a read-only bundled emulator directory without writing anything into it.
    static func load(from directory: URL) throws -> BundledEmulatorSource {
        let fm = FileManager.default
        let root = directory.standardizedFileURL
        let manifestURL = root.appendingPathComponent("manifest.json")
        guard fm.fileExists(atPath: manifestURL.path) else {
            throw CocoaError(.fileReadNoSuchFile)
        }
        let manifestData = try Data(contentsOf: manifestURL)
        let manifest = try JSONDecoder().decode(BundledEmulatorManifest.self, from: manifestData)
        guard manifest.schemaVersion == 1, manifest.arch == "aarch64" else {
            throw CocoaError(.fileReadCorruptFile)
        }

        // Data paths must stay strictly inside `root` (`Contents/Resources/Emulator`).
        func resolveDataPath(_ relative: String) throws -> URL {
            guard !relative.isEmpty, !relative.hasPrefix("/") else {
                throw CocoaError(.fileReadInvalidFileName)
            }
            let url = root.appendingPathComponent(relative).standardizedFileURL
            guard Self.isInside(url, directory: root) else {
                throw CocoaError(.fileReadNoPermission)
            }
            return url
        }

        // `qemuBinary` may live in `../../Helpers/emulator/...` (macOS app bundle code directory)
        // or inside `root` (standalone directory / tests). Never outside the enclosing `Contents/` dir.
        func resolveQemuBinary(_ relative: String) throws -> URL {
            guard !relative.isEmpty, !relative.hasPrefix("/") else {
                throw CocoaError(.fileReadInvalidFileName)
            }
            let url = root.appendingPathComponent(relative).standardizedFileURL
            let allowedInsideRoot = Self.isInside(url, directory: root)
            let contentsDir = root.deletingLastPathComponent().deletingLastPathComponent().standardizedFileURL
            let helpersEmulatorDir = contentsDir
                .appendingPathComponent("Helpers", isDirectory: true)
                .appendingPathComponent("emulator", isDirectory: true)
                .standardizedFileURL
            let allowedInHelpers = root.lastPathComponent == "Emulator"
                && root.deletingLastPathComponent().lastPathComponent == "Resources"
                && Self.isInside(url, directory: helpersEmulatorDir)
            guard allowedInsideRoot || allowedInHelpers else {
                throw CocoaError(.fileReadNoPermission)
            }
            guard fm.isExecutableFile(atPath: url.path) else {
                throw CocoaError(.fileReadNoPermission)
            }
            return url
        }

        let qemuBinary = try resolveQemuBinary(manifest.qemuBinary)
        let imageDir = try resolveDataPath(manifest.imageDir)
        let planURL = try resolveDataPath(manifest.imagePlan)
        let initfsURL = try resolveDataPath(manifest.initfs)

        let planData = try Data(contentsOf: planURL)
        let plan = try JSONDecoder().decode(EmulatorImagePlan.self, from: planData)
        let imageBinary = imageDir.appendingPathComponent(plan.image).standardizedFileURL
        guard Self.isInside(imageBinary, directory: root),
              fm.fileExists(atPath: imageBinary.path),
              fm.fileExists(atPath: initfsURL.path) else {
            throw CocoaError(.fileReadNoSuchFile)
        }

        var shareDir: URL?
        if let rawShare = manifest.qemuShareDir?.trimmingCharacters(in: .whitespacesAndNewlines), !rawShare.isEmpty {
            let resolved = try resolveDataPath(rawShare)
            var isDir: ObjCBool = false
            if fm.fileExists(atPath: resolved.path, isDirectory: &isDir), isDir.boolValue {
                shareDir = resolved
            }
        }

        var rollbackFloor: Int?
        let floorURL = imageDir.appendingPathComponent("rollback-floor")
        if fm.fileExists(atPath: floorURL.path),
           let text = try? String(contentsOf: floorURL, encoding: .utf8).trimmingCharacters(in: .whitespacesAndNewlines),
           let value = Int(text), value >= 0 {
            rollbackFloor = value
        }

        return BundledEmulatorSource(
            root: root,
            manifest: manifest,
            plan: plan,
            qemuBinary: qemuBinary,
            qemuShareDir: shareDir,
            imageBinary: imageBinary,
            initfs: initfsURL,
            rollbackFloor: rollbackFloor
        )
    }

    static func isInside(_ url: URL, directory: URL) -> Bool {
        let dirPath = directory.path.hasSuffix("/") ? directory.path : directory.path + "/"
        return url.path == directory.path || url.path.hasPrefix(dirPath)
    }
}

/// Manages writable per-profile emulator disk images and device root key in Application Support,
/// keeping the shipped app bundle strictly read-only.
struct EmulatorStorage {
    static let defaultDiskBytes: UInt64 = 16 * 1024 * 1024
    static let packagesDiskBytes: UInt64 = 4 * 1024 * 1024
    static let rootKeyAddress: UInt64 = 0x4900_3000
    static let rootKeyBlobLength = 64

    struct Prepared: Equatable {
        let directory: URL
        let diskURL: URL
        let packagesURL: URL
        let rootKeyURL: URL
    }

    let supportDirectory: URL

    var emulatorDirectory: URL {
        supportDirectory.appendingPathComponent("emulator", isDirectory: true)
    }

    /// Materialize or validate the writable disk, packages volume, and VRK1 root key blob.
    func prepare(diskBytes: UInt64 = Self.defaultDiskBytes) throws -> Prepared {
        let fm = FileManager.default
        let dir = emulatorDirectory
        try fm.createDirectory(at: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])

        let diskURL = dir.appendingPathComponent("emulator.disk")
        let packagesURL = dir.appendingPathComponent("emulator.disk.packages")
        let rootKeyURL = dir.appendingPathComponent("emulator.disk.rootkey")

        try Self.ensureSparseFile(at: diskURL, minimumBytes: diskBytes)
        try Self.ensureSparseFile(at: packagesURL, minimumBytes: Self.packagesDiskBytes)
        try Self.ensureRootKey(at: rootKeyURL)

        return Prepared(
            directory: dir,
            diskURL: diskURL,
            packagesURL: packagesURL,
            rootKeyURL: rootKeyURL
        )
    }

    private static func ensureSparseFile(at url: URL, minimumBytes: UInt64) throws {
        let fm = FileManager.default
        if !fm.fileExists(atPath: url.path) {
            let fd = open(url.path, O_WRONLY | O_CREAT | O_EXCL, 0o600)
            if fd >= 0 {
                defer { close(fd) }
                guard ftruncate(fd, off_t(minimumBytes)) == 0 else {
                    throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
                }
                return
            }
            if errno != EEXIST {
                throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
            }
        }
        let attrs = try fm.attributesOfItem(atPath: url.path)
        let current = (attrs[.size] as? NSNumber)?.uint64Value ?? 0
        if current < minimumBytes {
            let fd = open(url.path, O_RDWR)
            guard fd >= 0 else {
                throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
            }
            defer { close(fd) }
            guard ftruncate(fd, off_t(minimumBytes)) == 0 else {
                throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
            }
        }
    }

    /// Build a 64-byte VRK1 provisioning blob matching `tools/root_key.py` byte-for-byte.
    static func makeRootKeyBlob(key: Data) throws -> Data {
        guard key.count == 32, key.contains(where: { $0 != 0 }) else {
            throw CocoaError(.fileReadCorruptFile)
        }
        var head = Data([0x56, 0x52, 0x4B, 0x31, 0x01, 0x00, 0x00, 0x00]) // "VRK1" + LE uint32(1)
        head.append(key)
        let digest = Data(SHA256.hash(data: head)).prefix(24)
        return head + digest
    }

    /// Validate a 64-byte VRK1 provisioning blob, returning the 32-byte key if valid.
    static func parseRootKeyBlob(_ data: Data) -> Data? {
        guard data.count >= rootKeyBlobLength else { return nil }
        let magic = Data([0x56, 0x52, 0x4B, 0x31, 0x01, 0x00, 0x00, 0x00])
        guard data.prefix(8) == magic else { return nil }
        let key = data[8..<40]
        guard key.contains(where: { $0 != 0 }) else { return nil }
        let expected = Data(SHA256.hash(data: data.prefix(40))).prefix(24)
        guard data[40..<64] == expected else { return nil }
        return Data(key)
    }

    static func ensureRootKey(at url: URL) throws {
        let fd = open(url.path, O_WRONLY | O_CREAT | O_EXCL, 0o600)
        if fd >= 0 {
            defer { close(fd) }
            var keyBytes = [UInt8](repeating: 0, count: 32)
            repeat {
                guard SecRandomCopyBytes(kSecRandomDefault, keyBytes.count, &keyBytes) == errSecSuccess else {
                    throw CocoaError(.fileWriteUnknown)
                }
            } while !keyBytes.contains(where: { $0 != 0 })
            let blob = try makeRootKeyBlob(key: Data(keyBytes))
            let written = blob.withUnsafeBytes { ptr in
                write(fd, ptr.baseAddress, ptr.count)
            }
            guard written == blob.count else {
                throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
            }
            return
        }
        if errno != EEXIST {
            throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
        }
        let existing = try Data(contentsOf: url)
        guard parseRootKeyBlob(existing) != nil else {
            throw CocoaError(.fileReadCorruptFile)
        }
    }
}

/// Builds the exact `qemu-system-aarch64` argument list matching `tools/run.py` for AArch64.
enum BundledEmulatorCommand {
    struct VirtualNetwork: Equatable {
        let name: String
        let password: String?
        let stalls: Bool

        init(name: String, password: String? = nil, stalls: Bool = false) {
            self.name = name
            self.password = password
            self.stalls = stalls
        }
    }

    static let defaultNetworks: [VirtualNetwork] = [
        VirtualNetwork(name: "VIOLET LAB"),
        VirtualNetwork(name: "GUEST WIFI"),
        VirtualNetwork(name: "VIOLET HOME", password: "violet-home"),
    ]

    static func arguments(
        source: BundledEmulatorSource,
        storage: EmulatorStorage.Prepared,
        ramURL: URL,
        qmpSocketURL: URL,
        networks: [VirtualNetwork] = defaultNetworks
    ) -> [String] {
        arguments(
            resolved: ResolvedEmulatorSource(stock: source),
            storage: storage,
            ramURL: ramURL,
            qmpSocketURL: qmpSocketURL,
            networks: networks
        )
    }

    static func arguments(
        resolved: ResolvedEmulatorSource,
        storage: EmulatorStorage.Prepared,
        ramURL: URL,
        qmpSocketURL: URL,
        networks: [VirtualNetwork] = defaultNetworks
    ) -> [String] {
        func esc(_ url: URL) -> String {
            url.path.replacingOccurrences(of: ",", with: ",,")
        }

        let cores = max(1, resolved.plan.cores ?? resolved.manifest.cores)
        var args: [String] = []
        if let shareDir = resolved.qemuShareDir {
            args += ["-L", shareDir.path]
        }
        args += [
            "-machine", resolved.manifest.machine,
            "-cpu", resolved.manifest.cpu,
            "-accel", "tcg",
            "-m", resolved.manifest.memory,
            "-smp", String(cores),
            "-display", "none",
            "-monitor", "none",
            "-global", "virtio-mmio.force-legacy=false",
            "-netdev", "user,id=wifi,restrict=on",
            "-device", "virtio-net-device,netdev=wifi,bus=virtio-mmio-bus.8,mac=52:54:00:56:00:01",
            "-no-reboot",
            "-object", "rng-random,id=entropy,filename=/dev/urandom",
            "-device", "virtio-rng-device,rng=entropy,bus=virtio-mmio-bus.16",
            "-drive", "if=none,id=violetdisk,format=raw,file=\(esc(storage.diskURL))",
            "-device", "virtio-blk-device,drive=violetdisk,bus=virtio-mmio-bus.0",
            "-drive", "if=none,id=packages,format=raw,file=\(esc(storage.packagesURL))",
            "-device", "virtio-blk-device,drive=packages,bus=virtio-mmio-bus.24",
            "-device", String(format: "loader,file=%@,addr=0x%llx,force-raw=on", esc(storage.rootKeyURL), EmulatorStorage.rootKeyAddress),
            "-device", String(format: "loader,file=%@,addr=0x%llx,force-raw=on", esc(resolved.imageBinary), resolved.plan.load),
            "-device", String(format: "loader,addr=0x%llx,cpu-num=0", resolved.plan.entry),
        ]

        if let floor = resolved.rollbackFloor {
            // Verified boot rollback floor (tools/boot_manifest.py: FLOOR_ADDRESS 0x47870000, FLOOR_MAGIC "VBFL")
            let floorMagic: UInt32 = 0x4C46_4256 // "VBFL"
            let clamped = UInt32(clamping: floor)
            let inverse = clamped ^ 0xFFFF_FFFF
            args += ["-device", "loader,addr=0x47870000,data=\(floorMagic),data-len=4"]
            args += ["-device", "loader,addr=0x47870004,data=\(clamped),data-len=4"]
            args += ["-device", "loader,addr=0x47870008,data=\(inverse),data-len=4"]
        }

        args += [
            "-device", "loader,file=\(esc(resolved.initfs)),addr=0x4a000000,force-raw=on",
        ]

        // Discoverable virtual Wi-Fi networks (matching tools/run.py)
        for (i, network) in networks.prefix(8).enumerated() {
            let nameBytes = Array(network.name.utf8.prefix(16))
            let rawCrc = crc32(nameBytes)
            let identity: UInt32 = rawCrc == 0 ? 2 : rawCrc
            var record = Data(count: 20)
            var leID = identity.littleEndian
            withUnsafeBytes(of: &leID) { record.replaceSubrange(0..<4, with: $0) }
            record.replaceSubrange(4..<(4 + nameBytes.count), with: nameBytes)

            if let password = network.password, password.count >= 8, password.count <= 63 {
                let pmk = pbkdf2SHA1(password: password, salt: network.name, iterations: 4096, keyLength: 32)
                let flags: UInt32 = 1 | (network.stalls ? 2 : 0)
                var keyData = Data(count: 36)
                var leFlags = flags.littleEndian
                withUnsafeBytes(of: &leFlags) { keyData.replaceSubrange(0..<4, with: $0) }
                keyData.replaceSubrange(4..<36, with: pmk)
                for offset in stride(from: 0, to: 36, by: 4) {
                    let value = loadLE32(keyData, at: offset)
                    let addr = 0x4900_1200 + i * 36 + offset
                    args += ["-device", "loader,addr=\(addr),data=\(value),data-len=4"]
                }
            }
            for offset in stride(from: 0, to: 20, by: 4) {
                let value = loadLE32(record, at: offset)
                let addr = 0x4900_1100 + i * 20 + offset
                args += ["-device", "loader,addr=\(addr),data=\(value),data-len=4"]
            }
        }

        // Boot registers: Wi-Fi on, battery 85%, watchdog off, scenario 0
        for (addr, value) in [("0x49001000", 1), ("0x49002000", 85), ("0x49000000", 0), ("0x49000010", 0)] {
            args += ["-device", "loader,addr=\(addr),data=\(value),data-len=4"]
        }

        args += [
            "-object", "memory-backend-file,id=ram,size=\(resolved.manifest.memory),mem-path=\(esc(ramURL)),share=on",
            "-machine", "memory-backend=ram",
            "-serial", "stdio",
            "-qmp", "unix:\(esc(qmpSocketURL)),server=on,wait=off",
        ]
        return args
    }

    private static func loadLE32(_ data: Data, at offset: Int) -> UInt32 {
        UInt32(data[offset])
            | (UInt32(data[offset + 1]) << 8)
            | (UInt32(data[offset + 2]) << 16)
            | (UInt32(data[offset + 3]) << 24)
    }

    static func crc32(_ bytes: [UInt8]) -> UInt32 {
        var crc: UInt32 = 0xFFFF_FFFF
        for b in bytes {
            crc ^= UInt32(b)
            for _ in 0..<8 {
                crc = (crc & 1) != 0 ? (crc >> 1) ^ 0xEDB8_8320 : (crc >> 1)
            }
        }
        return ~crc
    }

    private static func pbkdf2SHA1(password: String, salt: String, iterations: UInt32, keyLength: Int) -> Data {
        let pw = Array(password.utf8)
        let saltBytes = Array(salt.utf8)
        var derived = [UInt8](repeating: 0, count: keyLength)
        _ = derived.withUnsafeMutableBytes { derivedBuf in
            saltBytes.withUnsafeBytes { saltBuf in
                CCKeyDerivationPBKDF(
                    CCPBKDFAlgorithm(kCCPBKDF2),
                    password,
                    pw.count,
                    saltBuf.bindMemory(to: UInt8.self).baseAddress,
                    saltBytes.count,
                    CCPseudoRandomAlgorithm(kCCPRFHmacAlgSHA1),
                    iterations,
                    derivedBuf.bindMemory(to: UInt8.self).baseAddress,
                    keyLength
                )
            }
        }
        return Data(derived)
    }
}

/// First-boot emulator-only provisioning via VioletOS's shared-RAM `data/` window (0x49100000,
/// matching tools/emulator_push.py and runtime/open/mod.rs `usb_installs`).
/// Provisions virtual Wi-Fi (`/data/networks` -> open `VIOLET LAB`) and local Mac pairing
/// (`/data/agent` -> `http://agent-relay.violet`) on the emulator disk only, with zero guest rebuild
/// and without touching any physical phone pairing.
enum EmulatorProvisioner {
    static let pushLock = NSLock()
    static let windowOffset: off_t = 0x4910_0000 - 0x4000_0000
    static let windowSize = 0x11000
    static let blockSize = 65536
    static let defaultSSID = "VIOLET LAB"
    static let localRelay = "http://agent-relay.violet"

    struct State: Codable, Equatable {
        let schemaVersion: Int
        let emulatorSeedHex: String
        let emulatorPublicKeyHex: String
        let macPublicKeyHex: String
        let pairingIDHex: String
        let wifiSSID: String
    }

    static func stateURL(in emulatorDirectory: URL) -> URL {
        emulatorDirectory.appendingPathComponent("provisioned.json")
    }

    static func loadState(in emulatorDirectory: URL) -> State? {
        guard let data = try? Data(contentsOf: stateURL(in: emulatorDirectory)),
              let state = try? JSONDecoder().decode(State.self, from: data),
              state.schemaVersion == 1,
              state.emulatorSeedHex.count == 64,
              state.emulatorPublicKeyHex.count == 64,
              state.macPublicKeyHex.count == 64 else {
            return nil
        }
        return state
    }

    static func saveState(_ state: State, in emulatorDirectory: URL) throws {
        let data = try JSONEncoder().encode(state)
        let fm = FileManager.default
        try fm.createDirectory(
            at: emulatorDirectory,
            withIntermediateDirectories: true,
            attributes: [.posixPermissions: 0o700]
        )
        let url = stateURL(in: emulatorDirectory)
        let tmp = emulatorDirectory.appendingPathComponent(".\(url.lastPathComponent).\(UUID().uuidString).tmp")
        defer { try? fm.removeItem(at: tmp) }
        guard fm.createFile(atPath: tmp.path, contents: data, attributes: [.posixPermissions: 0o600]) else {
            throw CocoaError(.fileWriteUnknown)
        }
        if Darwin.rename(tmp.path, url.path) != 0 {
            throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
        }
    }

    /// Generate or reuse an emulator Ed25519 identity bound to `macPublicKeyHex`.
    static func makeState(existing: State?, macPublicKeyHex: String, ssid: String = defaultSSID) -> State {
        let seedHex: String
        let pubHex: String
        if let existing, existing.emulatorSeedHex.count == 64, existing.emulatorPublicKeyHex.count == 64 {
            seedHex = existing.emulatorSeedHex
            pubHex = existing.emulatorPublicKeyHex
        } else {
            let key = Curve25519.Signing.PrivateKey()
            seedHex = key.rawRepresentation.map { String(format: "%02x", $0) }.joined()
            pubHex = key.publicKey.rawRepresentation.map { String(format: "%02x", $0) }.joined()
        }
        var pairingBytes = [UInt8](repeating: 0, count: 16)
        _ = SecRandomCopyBytes(kSecRandomDefault, pairingBytes.count, &pairingBytes)
        let pairingIDHex = pairingBytes.map { String(format: "%02x", $0) }.joined()
        return State(
            schemaVersion: 1,
            emulatorSeedHex: seedHex,
            emulatorPublicKeyHex: pubHex,
            macPublicKeyHex: macPublicKeyHex,
            pairingIDHex: pairingIDHex,
            wifiSSID: ssid
        )
    }

    /// `/data/networks` entry matching `runtime/open/wifi.rs` (`<hex-ssid> open\n`).
    static func networksPayload(ssid: String = defaultSSID) -> Data {
        let hexSSID = ssid.utf8.map { String(format: "%02x", $0) }.joined()
        return Data("\(hexSSID) open\n".utf8)
    }

    /// `/data/agent` record matching `apps/open/agent/src/main.rs` (`Saved::load`/`save`).
    static func agentPayload(state: State, macName: String) -> Data {
        let cleanMacName = macName.replacingOccurrences(of: "\n", with: " ").trimmingCharacters(in: .whitespacesAndNewlines)
        let displayMac = cleanMacName.isEmpty ? "Mac" : cleanMacName
        let text = """
        seed \(state.emulatorSeedHex)
        name Violet
        peer \(state.macPublicKeyHex)
        peer_name \(displayMac)
        pairing \(state.pairingIDHex)
        relay \(localRelay)

        """
        return Data(text.utf8)
    }

    /// Push `data` to `/data/<rel>` or `"bundle/<app>[\\t<title>]"` through the guest's
    /// shared-RAM install window (`0x49100000`), followed by an EOF commit block.
    static func pushData(
        ramURL: URL,
        offset: off_t = windowOffset,
        name: String,
        data: Data,
        firstTimeoutSeconds: TimeInterval = 30,
        blockTimeoutSeconds: TimeInterval = 10,
        cancelled: () -> Bool = { false }
    ) -> Bool {
        pushLock.lock()
        defer { pushLock.unlock() }

        let encodedName = Array(name.utf8)
        guard !encodedName.isEmpty, encodedName.count < 192 else { return false }

        let fd = Darwin.open(ramURL.path, O_RDWR)
        guard fd >= 0 else { return false }
        defer { Darwin.close(fd) }

        let mapped = mmap(nil, windowSize, PROT_READ | PROT_WRITE, MAP_SHARED, fd, offset)
        guard let mapped, mapped != MAP_FAILED else { return false }
        defer { munmap(mapped, windowSize) }

        let ctrl = mapped.assumingMemoryBound(to: UInt32.self)
        var blocks: [Data] = []
        var cursor = 0
        while cursor < data.count {
            let end = min(cursor + blockSize, data.count)
            blocks.append(data.subdata(in: cursor..<end))
            cursor = end
        }
        blocks.append(Data()) // EOF commit block

        var fileOffset = 0
        for (idx, block) in blocks.enumerated() {
            if cancelled() { return false }

            // Red-Team #3: wait for ctrl[0] == ctrl[1] idle mailbox handshake before touching +0x1000.
            let idleDeadline = Date().addingTimeInterval(idx == 0 ? firstTimeoutSeconds : blockTimeoutSeconds)
            var mailboxIdle = false
            while true {
                if cancelled() { return false }
                OSMemoryBarrier()
                let reqSeq = UInt32(littleEndian: ctrl[0])
                let ackSeq = UInt32(littleEndian: ctrl[1])
                if reqSeq == ackSeq {
                    mailboxIdle = true
                    break
                }
                if Date() >= idleDeadline {
                    break
                }
                usleep(2000)
            }
            if !mailboxIdle { return false }

            if !block.isEmpty {
                block.withUnsafeBytes { raw in
                    if let base = raw.baseAddress {
                        memcpy(mapped.advanced(by: 0x1000), base, block.count)
                    }
                }
            }
            // Header bytes 16..216: LE uint32 offset, LE uint32 len, NUL-terminated name
            memset(mapped.advanced(by: 16), 0, 200)
            ctrl[4] = UInt32(fileOffset).littleEndian
            ctrl[5] = UInt32(block.count).littleEndian
            encodedName.withUnsafeBytes { raw in
                if let base = raw.baseAddress {
                    memcpy(mapped.advanced(by: 24), base, encodedName.count)
                }
            }
            msync(mapped, windowSize, MS_SYNC)
            usleep(1000)
            let nextSerial = UInt32(littleEndian: ctrl[0]) &+ 1
            OSMemoryBarrier()
            ctrl[0] = nextSerial.littleEndian

            let deadline = Date().addingTimeInterval(idx == 0 ? firstTimeoutSeconds : blockTimeoutSeconds)
            var accepted = false
            while Date() < deadline {
                if cancelled() { return false }
                let done = UInt32(littleEndian: ctrl[1])
                if done == nextSerial {
                    let result = UInt32(littleEndian: ctrl[2])
                    accepted = (result == 0)
                    break
                }
                usleep(2000)
            }
            if !accepted { return false }
            fileOffset += block.count
        }
        return true
    }
}
