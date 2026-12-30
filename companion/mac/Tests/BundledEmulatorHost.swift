// Host tests for bundled VioletOS emulator discovery, read-only bundle safety,
// Application Support disk/rootkey isolation, QEMU command construction,
// in-process LocalRelayServer + PhoneLink auto-pairing, and NET2 shared-memory bridge.
import CryptoKit
import Darwin
import Foundation

@main
enum BundledEmulatorHost {
    static func main() throws {
        try testDiscoveryReadOnlyAndCommand()
        try testStorageIsolationAndRootKey()
        try testLocalRelayAndEmulatorPairing()
        try testNetRelayMemoryBridge()
        try testEmulatorProvisionerAndDataPush()
        try testChatTargetingPreservesPhysicalPhone()
        try testHVFCommandPreflightStoreAndBoardSpec()
        try testDiscoverCachingAndExplicitOverride()
        try testLocalEmulatorRegistrationIdempotency()
        try testLegacyDiskUpgradeTo1GiBSparse()
        print("BundledEmulatorHost: all tests passed")
    }

    // MARK: 1. Discovery, path-escape rejection, read-only bundle safety, and command args

    private static func testDiscoveryReadOnlyAndCommand() throws {
        let fm = FileManager.default
        let tmp = fm.temporaryDirectory.appendingPathComponent("violet-bundled-test-\(UUID().uuidString)")
        try fm.createDirectory(at: tmp, withIntermediateDirectories: true)
        defer {
            // Restore write bits so cleanup can delete the read-only bundle fixture.
            makeWritableRecursively(tmp)
            try? fm.removeItem(at: tmp)
        }

        let contents = tmp.appendingPathComponent("Violet Agent Preview.app/Contents", isDirectory: true)
        let resources = contents.appendingPathComponent("Resources", isDirectory: true)
        let emulatorDir = resources.appendingPathComponent("Emulator", isDirectory: true)
        let imageDir = emulatorDir.appendingPathComponent("image", isDirectory: true)
        let shareDir = emulatorDir.appendingPathComponent("share/qemu", isDirectory: true)
        let helpersDir = contents.appendingPathComponent("Helpers/emulator", isDirectory: true)

        try fm.createDirectory(at: imageDir, withIntermediateDirectories: true)
        try fm.createDirectory(at: shareDir, withIntermediateDirectories: true)
        try fm.createDirectory(at: helpersDir, withIntermediateDirectories: true)

        let qemuBin = helpersDir.appendingPathComponent("qemu-system-aarch64")
        try Data("#!/bin/sh\nexit 0\n".utf8).write(to: qemuBin)
        try fm.setAttributes([.posixPermissions: 0o755], ofItemAtPath: qemuBin.path)

        try Data("fake-kernel".utf8).write(to: imageDir.appendingPathComponent("qemu64.bin"))
        try Data("fake-initfs".utf8).write(to: imageDir.appendingPathComponent("initfs.cpio"))
        try Data("7\n".utf8).write(to: imageDir.appendingPathComponent("rollback-floor"))
        let plan = EmulatorImagePlan(board: "qemu64", image: "qemu64.bin", load: 0x4800_0000, entry: 0x4800_0000, cores: 4)
        try JSONEncoder().encode(plan).write(to: imageDir.appendingPathComponent("qemu64.json"))

        let manifest = BundledEmulatorManifest(
            schemaVersion: 1,
            arch: "aarch64",
            qemuBinary: "../../Helpers/emulator/qemu-system-aarch64",
            qemuShareDir: "share/qemu",
            imageDir: "image",
            imagePlan: "image/qemu64.json",
            initfs: "image/initfs.cpio",
            machine: "virt,gic-version=3",
            cpu: "cortex-a53",
            cores: 4,
            memory: "1G",
            version: "test-1.0",
            sha256: nil
        )
        try JSONEncoder().encode(manifest).write(to: emulatorDir.appendingPathComponent("manifest.json"))

        // Lock down the entire .app bundle read-only (0555 dirs / 0444 or 0555 files).
        makeReadOnlyRecursively(contents)

        let discovered = BundledEmulatorSource.discover(bundleResourceURL: resources, environment: [:])
        precondition(discovered != nil, "Expected bundled emulator to be discovered from read-only .app")
        let source = discovered!
        precondition(source.qemuBinary.standardizedFileURL == qemuBin.standardizedFileURL)
        precondition(source.qemuShareDir?.standardizedFileURL == shareDir.standardizedFileURL)
        precondition(source.plan.load == 0x4800_0000)
        precondition(source.rollbackFloor == 7)

        // Materialize writable storage in a separate support directory while bundle stays read-only.
        let support = tmp.appendingPathComponent("ApplicationSupport/Violet Agent DevPreview", isDirectory: true)
        let storage = try EmulatorStorage(supportDirectory: support).prepare()
        let ramURL = tmp.appendingPathComponent("guest.ram")
        let qmpURL = tmp.appendingPathComponent("power.sock")
        let args = BundledEmulatorCommand.arguments(source: source, storage: storage, ramURL: ramURL, qmpSocketURL: qmpURL)
        precondition(args.contains("-L"))
        precondition(args.contains("virt,gic-version=3"))
        precondition(args.contains("cortex-a53"))
        precondition(args.contains("tcg"))

        let hvfArgs = BundledEmulatorCommand.arguments(source: source, storage: storage, ramURL: ramURL, qmpSocketURL: qmpURL, accelerator: .hvf)
        if let cpuIdx = hvfArgs.firstIndex(of: "-cpu") {
            precondition(hvfArgs[cpuIdx + 1] == "host", "HVF mode must pass -cpu host")
        } else {
            preconditionFailure("Missing -cpu flag in HVF arguments")
        }
        if let accelIdx = hvfArgs.firstIndex(of: "-accel") {
            precondition(hvfArgs[accelIdx + 1] == "hvf", "HVF mode must pass -accel hvf")
        } else {
            preconditionFailure("Missing -accel flag in HVF arguments")
        }
        precondition(!hvfArgs.contains("tcg"), "HVF args must not contain tcg")
        precondition(!hvfArgs.contains("cortex-a53"), "HVF args must use host CPU instead of cortex-a53")
        precondition(args.contains { $0.contains("id=violetdisk") && $0.contains(storage.diskURL.path) })
        precondition(args.contains { $0.contains("id=packages") && $0.contains(storage.packagesURL.path) })
        precondition(args.contains { $0.contains("addr=0x49003000") && $0.contains(storage.rootKeyURL.path) })
        precondition(args.contains { $0.contains("addr=0x48000000") && $0.contains("qemu64.bin") })
        precondition(args.contains { $0.contains("addr=0x4a000000") && $0.contains("initfs.cpio") })
        precondition(args.contains { $0.contains("addr=0x47870000,data=1279672918") })
        precondition(args.contains { $0.contains("addr=0x47870004,data=7") })
        precondition(args.contains { $0.contains("addr=0x47870008,data=4294967288") })

        // Path traversal outside Helpers/emulator must be rejected.
        makeWritableRecursively(contents)
        var evil = manifest
        evil.qemuBinary = "../../../outside-binary"
        try JSONEncoder().encode(evil).write(to: emulatorDir.appendingPathComponent("manifest.json"))
        precondition(BundledEmulatorSource.discover(bundleResourceURL: resources, environment: [:]) == nil,
                     "Path traversal in qemuBinary must be rejected")

        var evilInitfs = manifest
        evilInitfs.initfs = "../../Helpers/emulator/qemu-system-aarch64"
        try JSONEncoder().encode(evilInitfs).write(to: emulatorDir.appendingPathComponent("manifest.json"))
        precondition(BundledEmulatorSource.discover(bundleResourceURL: resources, environment: [:]) == nil,
                     "Data path escaping Emulator/ must be rejected")
    }

    // MARK: 2. Application Support storage isolation and VRK1 root key format

    private static func testStorageIsolationAndRootKey() throws {
        let fm = FileManager.default
        let tmp = fm.temporaryDirectory.appendingPathComponent("violet-storage-test-\(UUID().uuidString)")
        try fm.createDirectory(at: tmp, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: tmp) }

        let devSupport = tmp.appendingPathComponent("Violet Agent Dev", isDirectory: true)
        let previewSupport = tmp.appendingPathComponent("Violet Agent DevPreview", isDirectory: true)

        let devPrepared = try EmulatorStorage(supportDirectory: devSupport).prepare()
        let previewPrepared = try EmulatorStorage(supportDirectory: previewSupport).prepare()

        precondition(devPrepared.directory != previewPrepared.directory)
        precondition(devPrepared.diskURL.path.hasPrefix(devSupport.path))
        precondition(previewPrepared.diskURL.path.hasPrefix(previewSupport.path))

        let diskAttrs = try fm.attributesOfItem(atPath: previewPrepared.diskURL.path)
        precondition((diskAttrs[.size] as? NSNumber)?.uint64Value == EmulatorStorage.defaultDiskBytes)
        let pkgAttrs = try fm.attributesOfItem(atPath: previewPrepared.packagesURL.path)
        precondition((pkgAttrs[.size] as? NSNumber)?.uint64Value == EmulatorStorage.packagesDiskBytes)

        let keyData1 = try Data(contentsOf: previewPrepared.rootKeyURL)
        precondition(keyData1.count == 64)
        precondition(EmulatorStorage.parseRootKeyBlob(keyData1) != nil)
        let keyAttrs = try fm.attributesOfItem(atPath: previewPrepared.rootKeyURL.path)
        precondition(((keyAttrs[.posixPermissions] as? NSNumber)?.intValue ?? 0) == 0o600)

        // Calling prepare() again preserves the existing key (idempotent).
        _ = try EmulatorStorage(supportDirectory: previewSupport).prepare()
        let keyData2 = try Data(contentsOf: previewPrepared.rootKeyURL)
        precondition(keyData1 == keyData2)

        // Deterministic vector check against tools/root_key.py format.
        let fixedKey = Data(repeating: 0x42, count: 32)
        let blob = try EmulatorStorage.makeRootKeyBlob(key: fixedKey)
        precondition(blob.count == 64)
        precondition(EmulatorStorage.parseRootKeyBlob(blob) == fixedKey)
        var corrupted = blob
        corrupted[63] ^= 0xFF
        precondition(EmulatorStorage.parseRootKeyBlob(corrupted) == nil)
    }

    // MARK: 3. In-process LocalRelayServer + PhoneLink first-launch auto-pairing

    private static func testLocalRelayAndEmulatorPairing() throws {
        let relay = LocalRelayServer()
        let port = try relay.start()
        defer { relay.stop() }
        precondition(port > 0)

        // Verify /health endpoint responds with 200 OK JSON.
        let healthResp = try httpGet(host: "127.0.0.1", port: port, path: "/health")
        precondition(healthResp.contains("200 OK") && healthResp.contains("\"ok\":true"), "Unexpected /health: \(healthResp)")

        // Perform a full end-to-end PhoneLink pairing handshake over the in-process LocalRelayServer.
        let macIdentity = Curve25519.Signing.PrivateKey()
        let phoneIdentity = Curve25519.Signing.PrivateKey()
        let pairedSem = DispatchSemaphore(value: 0)
        var pairedPhone: PairedPhone?

        let link = PhoneLink(identity: macIdentity) { event in
            if case .paired(let p) = event {
                pairedPhone = p
                pairedSem.signal()
            }
        }
        link.localRelayPort = port
        defer { link.stop() }

        let code = link.invite(relay: PhoneLink.emulatorRelay, name: "CleanMac")
        guard let inv = Invitation(code), inv.fromMac else {
            fatalError("Failed to parse mac invitation code")
        }
        precondition(inv.relay == PhoneLink.emulatorRelay)
        let room = pairingRoom(inv.secret)

        // Connect simulated VioletOS emulator as WebSocket phone peer.
        let phoneFD = try connectWebSocket(host: "127.0.0.1", port: port, path: "/v1/pipe/\(room.hex)?role=phone")
        defer { Darwin.close(phoneFD) }

        // Wait for {"peer":"up"} (or send HELLO right after Mac joins).
        let phoneOffer = Offer(identity: phoneIdentity, role: Wire.phone, mode: Wire.pairing, room: room, secret: inv.secret, answering: Data(count: 32))
        // Wait briefly for Mac's RelayLink WebSocket to connect, then send phone's HELLO.
        var sentHello = false
        let deadline = Date().addingTimeInterval(5)
        while Date() < deadline {
            if let (opcode, payload) = readOneWSFrame(fd: phoneFD, timeoutMs: 250) {
                if opcode == 1, String(decoding: payload, as: UTF8.self).contains("\"up\""), !sentHello {
                    try sendMaskedWSBinary(fd: phoneFD, payload: phoneOffer.message)
                    sentHello = true
                } else if opcode == 2, payload.first == Wire.hello {
                    // Mac answered our HELLO with its Offer!
                    break
                }
            } else if !sentHello {
                // Retry once if peerUp arrived before read
                try sendMaskedWSBinary(fd: phoneFD, payload: phoneOffer.message)
                sentHello = true
            }
        }

        // Pump main RunLoop briefly since URLSessionWebSocketDelegate delivers on .main.
        let waitDeadline = Date().addingTimeInterval(5)
        while pairedPhone == nil && Date() < waitDeadline {
            RunLoop.main.run(until: Date().addingTimeInterval(0.05))
        }
        precondition(pairedPhone != nil, "Expected PhoneLink to complete pairing over LocalRelayServer")
        precondition(pairedPhone?.name == "VioletOS emulator")
        precondition(pairedPhone?.relay == PhoneLink.emulatorRelay)
        precondition(pairedPhone?.key == phoneIdentity.publicKey.rawRepresentation.hex)
    }

    // MARK: 4. In-process EmulatorNetRelay NET2 shared-memory bridge

    private static func testNetRelayMemoryBridge() throws {
        let relay = LocalRelayServer()
        let relayPort = try relay.start()
        defer { relay.stop() }

        let fm = FileManager.default
        let tmp = fm.temporaryDirectory.appendingPathComponent("violet-net2-test-\(UUID().uuidString)")
        try fm.createDirectory(at: tmp, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: tmp) }

        let ramURL = tmp.appendingPathComponent("net2.ram")
        let fd = Darwin.open(ramURL.path, O_RDWR | O_CREAT | O_EXCL, 0o600)
        precondition(fd >= 0)
        precondition(ftruncate(fd, off_t(EmulatorNetRelay.mapSize)) == 0)
        let mem = mmap(nil, EmulatorNetRelay.mapSize, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0)!
        precondition(mem != MAP_FAILED)
        defer {
            munmap(mem, EmulatorNetRelay.mapSize)
            Darwin.close(fd)
        }

        let companion = EmulatorNetRelay.LocalCompanionInfo(
            pid: ProcessInfo.processInfo.processIdentifier,
            relayPort: relayPort,
            socksPort: 1,
            password: "test-password"
        )
        let netRelay = EmulatorNetRelay(ramURL: ramURL, offset: 0) { companion }
        try netRelay.start()
        defer { netRelay.stop() }

        // Wait for NET2 magic in header.
        let headerPtr = mem.assumingMemoryBound(to: UInt32.self)
        let magicDeadline = Date().addingTimeInterval(2)
        while UInt32(littleEndian: headerPtr[0]) != EmulatorNetRelay.magic && Date() < magicDeadline {
            usleep(5000)
        }
        precondition(UInt32(littleEndian: headerPtr[0]) == EmulatorNetRelay.magic, "NET2 magic not written")
        precondition(UInt32(littleEndian: headerPtr[1]) == 3)
        precondition(UInt32(littleEndian: headerPtr[2]) == UInt32(EmulatorNetRelay.slots))

        // Issue CMD_CONNECT on slot 0 to agent-relay.violet:80 -> routed to LocalRelayServer!
        let slotBase = EmulatorNetRelay.headersOffset
        func putWord(_ i: Int, _ v: UInt32) {
            mem.advanced(by: slotBase + 4 * i).assumingMemoryBound(to: UInt32.self).pointee = v.littleEndian
        }
        func getWord(_ i: Int) -> UInt32 {
            UInt32(littleEndian: mem.advanced(by: slotBase + 4 * i).assumingMemoryBound(to: UInt32.self).pointee)
        }

        let hostBytes = Array("agent-relay.violet\0".utf8)
        for (i, b) in hostBytes.enumerated() {
            mem.storeBytes(of: b, toByteOffset: slotBase + 64 + i, as: UInt8.self)
        }
        putWord(5, 0)
        putWord(6, 80)
        putWord(1, 1) // CMD_CONNECT
        OSMemoryBarrier()
        putWord(0, 1) // seq = 1

        let openDeadline = Date().addingTimeInterval(3)
        while getWord(3) != 2 && Date() < openDeadline { // stateOpen == 2
            usleep(5000)
        }
        precondition(getWord(3) == 2, "Expected NET2 slot 0 to reach OPEN, got state \(getWord(3)) errno \(getWord(4))")

        // Write HTTP GET /health into slot 0 TX ring.
        let req = Array("GET /health HTTP/1.1\r\nHost: agent-relay.violet\r\nConnection: close\r\n\r\n".utf8)
        let ringBase = EmulatorNetRelay.ringsA
        for (i, b) in req.enumerated() {
            mem.storeBytes(of: b, toByteOffset: ringBase + i, as: UInt8.self)
        }
        OSMemoryBarrier()
        putWord(7, UInt32(req.count)) // tx_head

        // Wait for response bytes in RX ring.
        let rxDeadline = Date().addingTimeInterval(3)
        while getWord(9) == 0 && Date() < rxDeadline {
            usleep(5000)
        }
        let rxCount = Int(getWord(9))
        precondition(rxCount > 0, "Expected HTTP response in NET2 RX ring")
        var rxData = Data(count: rxCount)
        _ = rxData.withUnsafeMutableBytes { dst in
            memcpy(dst.baseAddress!, mem.advanced(by: ringBase + EmulatorNetRelay.txSize), rxCount)
        }
        let responseText = String(decoding: rxData, as: UTF8.self)
        precondition(responseText.contains("200 OK") && responseText.contains("\"ok\":true"),
                     "Unexpected NET2 HTTP response: \(responseText)")
    }

    // MARK: 5. EmulatorProvisioner (Wi-Fi /data/networks + /data/agent shared-RAM push)

    private static func testEmulatorProvisionerAndDataPush() throws {
        let fm = FileManager.default
        let tmp = fm.temporaryDirectory.appendingPathComponent("violet-prov-test-\(UUID().uuidString)")
        try fm.createDirectory(at: tmp, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: tmp) }

        let macPub = String(repeating: "a", count: 64)
        let state = EmulatorProvisioner.makeState(existing: nil, macPublicKeyHex: macPub)
        precondition(state.emulatorSeedHex.count == 64 && state.emulatorPublicKeyHex.count == 64)
        precondition(state.pairingIDHex.count == 32 && state.wifiSSID == "VIOLET LAB")

        try EmulatorProvisioner.saveState(state, in: tmp)
        let loaded = EmulatorProvisioner.loadState(in: tmp)
        precondition(loaded == state, "Provisioned state must round-trip cleanly")

        let networks = String(decoding: EmulatorProvisioner.networksPayload(), as: UTF8.self)
        precondition(networks == "56494f4c4554204c4142 open\n", "Unexpected /data/networks payload: \(networks)")

        let agent = String(decoding: EmulatorProvisioner.agentPayload(state: state, macName: "My Mac"), as: UTF8.self)
        precondition(agent.contains("seed \(state.emulatorSeedHex)\n"))
        precondition(agent.contains("peer \(macPub)\n"))
        precondition(agent.contains("peer_name My Mac\n"))
        precondition(agent.contains("pairing \(state.pairingIDHex)\n"))
        precondition(agent.contains("relay http://agent-relay.violet\n"))

        // Exercise the 0x49100000 shared-RAM usb_installs protocol against a simulated guest thread.
        let ramURL = tmp.appendingPathComponent("usb.ram")
        let fd = Darwin.open(ramURL.path, O_RDWR | O_CREAT | O_EXCL, 0o600)
        precondition(fd >= 0)
        precondition(ftruncate(fd, off_t(EmulatorProvisioner.windowSize)) == 0)
        let mem = mmap(nil, EmulatorProvisioner.windowSize, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0)!
        precondition(mem != MAP_FAILED)
        defer {
            munmap(mem, EmulatorProvisioner.windowSize)
            Darwin.close(fd)
        }

        var receivedName = ""
        var receivedBytes = Data()
        var stopGuest = false
        let guestDone = DispatchSemaphore(value: 0)
        DispatchQueue.global(qos: .userInitiated).async {
            let ctrl = mem.assumingMemoryBound(to: UInt32.self)
            var done: UInt32 = 0
            while !stopGuest {
                let commit = UInt32(littleEndian: ctrl[0])
                if commit != done {
                    let len = Int(UInt32(littleEndian: ctrl[5]))
                    var nameBuf: [UInt8] = []
                    for i in 0..<192 {
                        let b = mem.load(fromByteOffset: 24 + i, as: UInt8.self)
                        if b == 0 { break }
                        nameBuf.append(b)
                    }
                    receivedName = String(decoding: nameBuf, as: UTF8.self)
                    if len > 0 {
                        receivedBytes.append(Data(bytes: mem.advanced(by: 0x1000), count: len))
                    }
                    if receivedName == "bundle/notes" {
                        let report = Array("bundle needs 8192 contiguous bytes, largest gap 4096 of 6144 available".utf8) + [0]
                        report.withUnsafeBytes { mem.advanced(by: 24).copyMemory(from: $0.baseAddress!, byteCount: $0.count) }
                        ctrl[2] = 0x56535043 // VSPC
                    } else {
                        ctrl[2] = 0
                    }
                    OSMemoryBarrier()
                    ctrl[1] = commit.littleEndian
                    done = commit
                }
                usleep(1000)
            }
            guestDone.signal()
        }

        let payload = EmulatorProvisioner.agentPayload(state: state, macName: "TestMac")
        let ok = EmulatorProvisioner.pushData(ramURL: ramURL, offset: 0, name: "data/agent", data: payload, firstTimeoutSeconds: 3)
        precondition(ok, "Expected shared-RAM data/agent push to succeed")
        precondition(receivedName == "data/agent")
        precondition(receivedBytes == payload)
        var spaceError: String?
        let accepted = EmulatorProvisioner.pushData(
            ramURL: ramURL, offset: 0, name: "bundle/notes", data: Data(count: 8192),
            firstTimeoutSeconds: 3, onSpaceError: { spaceError = $0 })
        precondition(!accepted && spaceError == "bundle needs 8192 contiguous bytes, largest gap 4096 of 6144 available")
        stopGuest = true
        _ = guestDone.wait(timeout: .now() + 2)
    }

    // MARK: 6. Chat targeting prefers active emulator while preserving physical phone pairing

    private static func testChatTargetingPreservesPhysicalPhone() throws {
        let physicalKey = String(repeating: "1", count: 64)
        let emuKey1 = String(repeating: "2", count: 64)
        let emuKey2 = String(repeating: "3", count: 64)

        var saved = Saved(seed: String(repeating: "f", count: 64), phones: [])
        let physical = saved.paired(PairedPhone(key: physicalKey, name: "Violet phone", relay: Store.productionRelay))
        precondition(physical.isPrimary == true)

        // Register emulator: physical phone stays primary and untouched.
        let emu1 = saved.registerLocalEmulator(key: emuKey1, relay: PhoneLink.emulatorRelay)
        precondition(saved.phones.count == 2)
        precondition(saved.phones[0].key == physicalKey && saved.phones[0].isPrimary == true)
        precondition(emu1.key == emuKey1 && !emu1.discreet)

        // When emulator is active, chat targets the emulator; when off, chat returns to physical phone.
        precondition(saved.activeShownPhone(emulatorActive: true, emulatorRelay: PhoneLink.emulatorRelay)?.key == emuKey1)
        precondition(saved.activeShownPhone(emulatorActive: false, emulatorRelay: PhoneLink.emulatorRelay)?.key == physicalKey)

        // Re-provisioning emulator with a new key replaces only the old emulator entry.
        _ = saved.registerLocalEmulator(key: emuKey2, relay: PhoneLink.emulatorRelay)
        precondition(saved.phones.count == 2)
        precondition(saved.phones[0].key == physicalKey && saved.phones[0].isPrimary == true)
        precondition(saved.activeShownPhone(emulatorActive: true, emulatorRelay: PhoneLink.emulatorRelay)?.key == emuKey2)
        precondition(saved.activeShownPhone(emulatorActive: false, emulatorRelay: PhoneLink.emulatorRelay)?.key == physicalKey)
    }

    // MARK: 7. Default BundledEmulatorSource.discover() caching vs explicit-arg uncached discovery

    private static func testDiscoverCachingAndExplicitOverride() throws {
        // Default no-arg discover() is cached and stable across repeated calls.
        let firstDefault = BundledEmulatorSource.discover()
        let secondDefault = BundledEmulatorSource.discover()
        precondition(firstDefault == secondDefault)

        // Explicit-argument discover(bundleResourceURL:environment:) stays uncached for tests.
        let fm = FileManager.default
        let tmp = fm.temporaryDirectory.appendingPathComponent("violet-discover-cache-\(UUID().uuidString)")
        try fm.createDirectory(at: tmp, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: tmp) }
        let res = tmp.appendingPathComponent("Resources", isDirectory: true)
        try fm.createDirectory(at: res, withIntermediateDirectories: true)

        precondition(BundledEmulatorSource.discover(bundleResourceURL: res, environment: [:]) == nil)

        let emuDir = res.appendingPathComponent("Emulator", isDirectory: true)
        let imageDir = emuDir.appendingPathComponent("image", isDirectory: true)
        try fm.createDirectory(at: imageDir, withIntermediateDirectories: true)
        let qemuBin = emuDir.appendingPathComponent("qemu-system-aarch64")
        try Data("#!/bin/sh\nexit 0\n".utf8).write(to: qemuBin)
        try fm.setAttributes([.posixPermissions: 0o755], ofItemAtPath: qemuBin.path)
        try Data([0x01, 0x02]).write(to: imageDir.appendingPathComponent("kernel.bin"))
        try Data([0x03, 0x04]).write(to: imageDir.appendingPathComponent("initfs.bin"))
        let plan = EmulatorImagePlan(board: "qemu-aarch64", image: "kernel.bin", load: 0x4008_0000, entry: 0x4008_0000, cores: 4)
        try JSONEncoder().encode(plan).write(to: imageDir.appendingPathComponent("qemu64.json"))
        let manifest = BundledEmulatorManifest(
            schemaVersion: 1, arch: "aarch64", qemuBinary: "qemu-system-aarch64", qemuShareDir: nil,
            imageDir: "image", imagePlan: "image/qemu64.json", initfs: "image/initfs.bin",
            machine: "virt", cpu: "cortex-a53", cores: 4, memory: "1024M", version: "1", sha256: nil
        )
        try JSONEncoder().encode(manifest).write(to: emuDir.appendingPathComponent("manifest.json"))

        let discovered = BundledEmulatorSource.discover(bundleResourceURL: res, environment: [:])
        precondition(discovered != nil, "Explicit-arg discover() must remain uncached and observe new fixtures")
        precondition(discovered?.qemuBinary == qemuBin.standardizedFileURL)
    }

    // MARK: 8. Idempotent local emulator registration fast path

    private static func testLocalEmulatorRegistrationIdempotency() throws {
        let physicalKey = String(repeating: "a", count: 64)
        let emuKey1 = String(repeating: "b", count: 64)
        let emuKey2 = String(repeating: "c", count: 64)

        var saved = Saved(seed: String(repeating: "9", count: 64), phones: [])
        _ = saved.paired(PairedPhone(key: physicalKey, name: "Violet phone", relay: Store.productionRelay))

        // Before registration: fast path must not match.
        precondition(!saved.hasRegisteredLocalEmulator(key: emuKey1, relay: PhoneLink.emulatorRelay))

        // After registration: fast path matches so relaunch skips Store.save() Keychain IPC.
        _ = saved.registerLocalEmulator(key: emuKey1, relay: PhoneLink.emulatorRelay)
        precondition(saved.hasRegisteredLocalEmulator(key: emuKey1, relay: PhoneLink.emulatorRelay))

        // If a stale emulator entry or modified metadata exists, fast path must return false.
        saved.phones[1].discreetOnMac = true
        precondition(!saved.hasRegisteredLocalEmulator(key: emuKey1, relay: PhoneLink.emulatorRelay))
        _ = saved.registerLocalEmulator(key: emuKey1, relay: PhoneLink.emulatorRelay)
        precondition(saved.hasRegisteredLocalEmulator(key: emuKey1, relay: PhoneLink.emulatorRelay))

        // Different emulator key requires re-registration.
        precondition(!saved.hasRegisteredLocalEmulator(key: emuKey2, relay: PhoneLink.emulatorRelay))
        _ = saved.registerLocalEmulator(key: emuKey2, relay: PhoneLink.emulatorRelay)
        precondition(saved.hasRegisteredLocalEmulator(key: emuKey2, relay: PhoneLink.emulatorRelay))
        precondition(!saved.hasRegisteredLocalEmulator(key: emuKey1, relay: PhoneLink.emulatorRelay))
    }

    // MARK: Helpers

    private static func makeReadOnlyRecursively(_ root: URL) {
        let fm = FileManager.default
        if let enumerator = fm.enumerator(at: root, includingPropertiesForKeys: [.isDirectoryKey]) {
            var dirs: [URL] = [root]
            for case let url as URL in enumerator {
                let isDir = (try? url.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) ?? false
                if isDir {
                    dirs.append(url)
                } else {
                    let isExec = fm.isExecutableFile(atPath: url.path)
                    try? fm.setAttributes([.posixPermissions: isExec ? 0o555 : 0o444], ofItemAtPath: url.path)
                }
            }
            for dir in dirs.reversed() {
                try? fm.setAttributes([.posixPermissions: 0o555], ofItemAtPath: dir.path)
            }
        }
    }

    private static func makeWritableRecursively(_ root: URL) {
        let fm = FileManager.default
        try? fm.setAttributes([.posixPermissions: 0o755], ofItemAtPath: root.path)
        if let enumerator = fm.enumerator(at: root, includingPropertiesForKeys: [.isDirectoryKey]) {
            for case let url as URL in enumerator {
                let isDir = (try? url.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) ?? false
                try? fm.setAttributes([.posixPermissions: isDir ? 0o755 : 0o644], ofItemAtPath: url.path)
            }
        }
    }

    private static func httpGet(host: String, port: UInt16, path: String) throws -> String {
        let fd = try connectLoopback(port: port)
        defer { Darwin.close(fd) }
        let req = Data("GET \(path) HTTP/1.1\r\nHost: \(host)\r\nConnection: close\r\n\r\n".utf8)
        _ = req.withUnsafeBytes { Darwin.send(fd, $0.baseAddress!, $0.count, 0) }
        var out = Data()
        var buf = [UInt8](repeating: 0, count: 4096)
        while true {
            let n = Darwin.recv(fd, &buf, buf.count, 0)
            if n <= 0 { break }
            out.append(contentsOf: buf[0..<n])
        }
        return String(decoding: out, as: UTF8.self)
    }

    private static func connectLoopback(port: UInt16) throws -> Int32 {
        let fd = Darwin.socket(AF_INET, SOCK_STREAM, 0)
        precondition(fd >= 0)
        var addr = sockaddr_in()
        addr.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
        addr.sin_family = sa_family_t(AF_INET)
        addr.sin_port = port.bigEndian
        addr.sin_addr = in_addr(s_addr: inet_addr("127.0.0.1"))
        let res = withUnsafePointer(to: &addr) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                Darwin.connect(fd, $0, socklen_t(MemoryLayout<sockaddr_in>.size))
            }
        }
        precondition(res == 0)
        return fd
    }

    private static func connectWebSocket(host: String, port: UInt16, path: String) throws -> Int32 {
        let fd = try connectLoopback(port: port)
        let req = "GET \(path) HTTP/1.1\r\nHost: \(host):\(port)\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
        let reqData = Data(req.utf8)
        _ = reqData.withUnsafeBytes { Darwin.send(fd, $0.baseAddress!, $0.count, 0) }
        var head = Data()
        let sep = Data("\r\n\r\n".utf8)
        var b: UInt8 = 0
        while head.range(of: sep) == nil {
            let n = Darwin.recv(fd, &b, 1, 0)
            precondition(n == 1)
            head.append(b)
        }
        let headerStr = String(decoding: head, as: UTF8.self)
        precondition(headerStr.contains("101 Switching Protocols"), "Expected 101, got: \(headerStr)")
        return fd
    }

    private static func sendMaskedWSBinary(fd: Int32, payload: Data) throws {
        var frame = Data()
        frame.append(0x82) // FIN + binary
        let n = payload.count
        if n < 126 {
            frame.append(0x80 | UInt8(n))
        } else {
            frame.append(0x80 | 126)
            frame.append(UInt8((n >> 8) & 0xFF))
            frame.append(UInt8(n & 0xFF))
        }
        let mask: [UInt8] = [0x11, 0x22, 0x33, 0x44]
        frame.append(contentsOf: mask)
        for (i, b) in payload.enumerated() {
            frame.append(b ^ mask[i & 3])
        }
        _ = frame.withUnsafeBytes { Darwin.send(fd, $0.baseAddress!, $0.count, 0) }
    }

    private static func readOneWSFrame(fd: Int32, timeoutMs: Int32) -> (UInt8, Data)? {
        var pfd = pollfd(fd: fd, events: Int16(POLLIN), revents: 0)
        guard poll(&pfd, 1, timeoutMs) > 0 else { return nil }
        func readExact(_ count: Int) -> Data? {
            var buf = [UInt8](repeating: 0, count: count)
            var got = 0
            while got < count {
                let n = buf.withUnsafeMutableBytes { Darwin.recv(fd, $0.baseAddress!.advanced(by: got), count - got, 0) }
                if n <= 0 { return nil }
                got += n
            }
            return Data(buf)
        }
        guard let h = readExact(2) else { return nil }
        let opcode = h[0] & 0x0F
        var len = Int(h[1] & 0x7F)
        if len == 126, let ext = readExact(2) {
            len = (Int(ext[0]) << 8) | Int(ext[1])
        }
        guard let payload = readExact(len) else { return nil }
        return (opcode, payload)
    }

    // MARK: 7. HVF policy, preflight, fallback state store, and checkout board spec

    private static func testHVFCommandPreflightStoreAndBoardSpec() throws {
        let fm = FileManager.default
        let tmp = fm.temporaryDirectory.appendingPathComponent("violet-hvf-test-\(UUID().uuidString)")
        try fm.createDirectory(at: tmp, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: tmp) }

        // 1. Policy precedence: VIOLET_EMULATOR_ACCEL env > UserDefaults > .auto
        let suiteName = "violet-hvf-policy-test-\(UUID().uuidString)"
        let defs = UserDefaults(suiteName: suiteName)!
        defer { defs.removePersistentDomain(forName: suiteName) }
        precondition(EmulatorAccelPolicy.resolvePolicy(environment: [:], defaults: defs) == .auto)
        defs.set("tcg", forKey: EmulatorAccelPolicy.defaultsKey)
        precondition(EmulatorAccelPolicy.resolvePolicy(environment: [:], defaults: defs) == .tcg)
        precondition(EmulatorAccelPolicy.resolvePolicy(environment: ["VIOLET_EMULATOR_ACCEL": "hvf"], defaults: defs) == .hvf)
        precondition(EmulatorAccelPolicy.resolvePolicy(environment: ["VIOLET_EMULATOR_ACCEL": "invalid"], defaults: defs) == .tcg)

        // 2. Machine string filtering keeps gic-version=3 and strips incompatible or conflicting HVF options
        precondition(BundledEmulatorCommand.effectiveMachine("virt,gic-version=3,accel=tcg,virtualization=on,its=on,mte=on,secure=on", accelerator: .hvf) == "virt,gic-version=3")
        precondition(BundledEmulatorCommand.effectiveMachine("virt,gic-version=2", accelerator: .hvf) == "virt,gic-version=3")
        precondition(BundledEmulatorCommand.effectiveMachine("virt,gic-version=3,accel=tcg", accelerator: .tcg) == "virt,gic-version=3,accel=tcg")

        // 3. Preflight rejects shell script lacking com.apple.security.hypervisor entitlement
        let fakeQemu = tmp.appendingPathComponent("fake-qemu")
        try Data("#!/bin/sh\nexit 0\n".utf8).write(to: fakeQemu)
        try fm.setAttributes([.posixPermissions: 0o755], ofItemAtPath: fakeQemu.path)
        let pre = EmulatorHVFPreflight.check(qemuBinary: fakeQemu)
        precondition(!pre.supported && pre.reason != nil, "Non-MachO/non-entitled binary must fail HVF preflight")

        // 4. EmulatorHVFStore persistence, failure thresholds, fingerprint invalidation, and symlink safety
        let support = tmp.appendingPathComponent("support", isDirectory: true)
        let store = EmulatorHVFStore(supportDirectory: support)
        let fp1 = EmulatorHVFStore.Fingerprint(
            qemuBinarySha256: "q1",
            imageSha256: "img1",
            initfsSha256: "init1",
            macOSBuild: "25G72",
            cores: 4
        )
        let fp2 = EmulatorHVFStore.Fingerprint(
            qemuBinarySha256: "q1",
            imageSha256: "img1",
            initfsSha256: "init2",
            macOSBuild: "25G72",
            cores: 4
        )

        // Watchdog timeout during unverified os/override never blacklists HVF
        store.recordFailure(fingerprint: fp1, kind: .watchdogTimeout, reason: "override timeout 1", isOverridePendingVerify: true)
        store.recordFailure(fingerprint: fp1, kind: .watchdogTimeout, reason: "override timeout 2", isOverridePendingVerify: true)
        precondition(!store.shouldSkipHVF(for: fp1).skip, "Unverified override failure must not blacklist HVF")

        // Normal watchdog timeout requires 2 consecutive failures to blacklist
        store.clear()
        store.recordFailure(fingerprint: fp1, kind: .watchdogTimeout, reason: "timeout 1", isOverridePendingVerify: false)
        precondition(!store.shouldSkipHVF(for: fp1).skip, "Single timeout should not blacklist HVF yet")
        store.recordFailure(fingerprint: fp1, kind: .watchdogTimeout, reason: "timeout 2", isOverridePendingVerify: false)
        precondition(store.shouldSkipHVF(for: fp1).skip, "Two consecutive timeouts should blacklist HVF for fp1")

        // Fingerprint change (e.g. new initfs) clears skip decision
        precondition(!store.shouldSkipHVF(for: fp2).skip, "Different fingerprint fp2 must retry HVF")

        // Hypervisor exit blacklists immediately when healthy was not yet confirmed
        store.clear()
        store.recordFailure(fingerprint: fp1, kind: .hypervisorExit, reason: "HV_ERROR", isOverridePendingVerify: false)
        precondition(store.shouldSkipHVF(for: fp1).skip, "Immediate hypervisorExit should blacklist HVF")
        store.recordHealthy(fingerprint: fp1)
        precondition(!store.shouldSkipHVF(for: fp1).skip, "recordHealthy should re-enable HVF")

        // Symlink resistance at hvf-state.json
        store.clear()
        let externalVictim = tmp.appendingPathComponent("external-secret.txt")
        try Data("DO-NOT-OVERWRITE".utf8).write(to: externalVictim)
        try fm.createDirectory(at: store.emulatorDirectory, withIntermediateDirectories: true)
        try fm.createSymbolicLink(at: store.stateURL, withDestinationURL: externalVictim)
        precondition(store.loadState() == nil, "Symlink at hvf-state.json must be rejected on read")
        store.recordFailure(fingerprint: fp1, kind: .hypervisorExit, reason: "symlink test", isOverridePendingVerify: false)
        let victimText = try String(contentsOf: externalVictim, encoding: .utf8)
        precondition(victimText == "DO-NOT-OVERWRITE",
                     "saveState must replace symlink atomically without overwriting symlink target")
        precondition(store.loadState()?.disabledForFingerprint == true)

        // 5. EmulatorOSStore checkout resolver reads targets/board/qemu64.json
        let checkout = tmp.appendingPathComponent("checkout", isDirectory: true)
        try fm.createDirectory(at: checkout.appendingPathComponent("tools"), withIntermediateDirectories: true)
        try fm.createDirectory(at: checkout.appendingPathComponent("targets/board"), withIntermediateDirectories: true)
        try fm.createDirectory(at: checkout.appendingPathComponent("build/sel4/qemu-aarch64"), withIntermediateDirectories: true)
        try Data("pass\n".utf8).write(to: checkout.appendingPathComponent("tools/run.py"))
        try Data("kernel\n".utf8).write(to: checkout.appendingPathComponent("build/sel4/qemu-aarch64/qemu64.bin"))
        try Data("initfs\n".utf8).write(to: checkout.appendingPathComponent("build/sel4/qemu-aarch64/initfs.cpio"))
        try Data("""
        {
          "board": "qemu64",
          "image": "qemu64.bin",
          "load": 1207959552,
          "entry": 1207959552
        }
        """.utf8).write(to: checkout.appendingPathComponent("build/sel4/qemu-aarch64/qemu64.json"))
        try Data("""
        {
          "arch": "aarch64",
          "cores": 6,
          "cpu": "cortex-a53",
          "emulator": {
            "binary": "qemu-system-aarch64",
            "machine": "virt,gic-version=3"
          }
        }
        """.utf8).write(to: checkout.appendingPathComponent("targets/board/qemu64.json"))

        let osStore = EmulatorOSStore(supportDirectory: support)
        let resolvedCheckout = osStore.resolve(bundled: nil, envRoot: nil, chosenRoot: checkout, localCheckout: nil)
        precondition(resolvedCheckout != nil, "Expected checkout resolver to load synthetic checkout")
        precondition(resolvedCheckout?.manifest.cores == 6, "Expected cores=6 from targets/board/qemu64.json")
        precondition(resolvedCheckout?.manifest.machine == "virt,gic-version=3")
    }

    // MARK: 9. Legacy < 1 GiB emulator.disk auto-upgrade to 1 GiB sparse disk

    private static func testLegacyDiskUpgradeTo1GiBSparse() throws {
        let fm = FileManager.default
        let tmp = fm.temporaryDirectory.appendingPathComponent("violet-disk-upgrade-\(UUID().uuidString)")
        try fm.createDirectory(at: tmp, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: tmp) }

        // 1. Seed a legacy 16 MiB disk with non-zero bytes + companion state (provisioned.json, packages, snapshots).
        let support = tmp.appendingPathComponent("support", isDirectory: true)
        let storageHelper = EmulatorStorage(supportDirectory: support)
        let legacy = try storageHelper.prepare(diskBytes: EmulatorStorage.legacyMinDiskBytes)
        precondition(!legacy.upgradedLegacyDisk, "Initial creation should report upgradedLegacyDisk=false")
        let legacyAttrs = try fm.attributesOfItem(atPath: legacy.diskURL.path)
        precondition((legacyAttrs[.size] as? NSNumber)?.uint64Value == EmulatorStorage.legacyMinDiskBytes)

        // Write simulated formatted QEMU_FIRST header bytes and packages data to prove in-place truncate is NOT used.
        let legacyHeader = Data("LEGACY_QEMU_FIRST_DISK_DATA".utf8)
        let diskHandle = try FileHandle(forWritingTo: legacy.diskURL)
        try diskHandle.write(contentsOf: legacyHeader)
        try diskHandle.close()
        let pkgHandle = try FileHandle(forWritingTo: legacy.packagesURL)
        try pkgHandle.write(contentsOf: Data("OLD_PACKAGES".utf8))
        try pkgHandle.close()

        let macPub = String(repeating: "b", count: 64)
        let provState = EmulatorProvisioner.makeState(existing: nil, macPublicKeyHex: macPub)
        try EmulatorProvisioner.saveState(provState, in: legacy.directory)
        let staleSnap = legacy.directory.appendingPathComponent("snapshots/stale-key", isDirectory: true)
        try fm.createDirectory(at: staleSnap, withIntermediateDirectories: true)
        try Data("{}".utf8).write(to: staleSnap.appendingPathComponent("meta.json"))
        let rootKeyBefore = try Data(contentsOf: legacy.rootKeyURL)

        // 2. Default prepare() detects < 1 GiB and replaces cleanly with a fresh 1 GiB sparse disk.
        let upgraded = try storageHelper.prepare()
        precondition(upgraded.upgradedLegacyDisk, "16 MiB disk must be auto-upgraded to 1 GiB")
        let upgradedAttrs = try fm.attributesOfItem(atPath: upgraded.diskURL.path)
        precondition((upgradedAttrs[.size] as? NSNumber)?.uint64Value == EmulatorStorage.defaultDiskBytes)
        var st = Darwin.stat()
        precondition(stat(upgraded.diskURL.path, &st) == 0 && st.st_blocks == 0,
                     "Upgraded 1 GiB emulator.disk must be sparse (0 allocated blocks)")
        let readHandle = try FileHandle(forReadingFrom: upgraded.diskURL)
        let headBytes = try readHandle.read(upToCount: 4096) ?? Data()
        try readHandle.close()
        precondition(headBytes.count == 4096 && headBytes.allSatisfy { $0 == 0 },
                     "Upgraded 1 GiB disk must be cleanly zeroed (not grown in place)")
        precondition(!fm.fileExists(atPath: EmulatorProvisioner.stateURL(in: upgraded.directory).path),
                     "Legacy upgrade must remove provisioned.json so first boot re-provisions /data")
        let pkgRead = try FileHandle(forReadingFrom: upgraded.packagesURL)
        let pkgHead = try pkgRead.read(upToCount: 64) ?? Data()
        try pkgRead.close()
        precondition(pkgHead.count == 64 && pkgHead.allSatisfy { $0 == 0 },
                     "Upgraded packages volume must be recreated cleanly")
        precondition(!fm.fileExists(atPath: staleSnap.path),
                     "Legacy upgrade must purge stale VM snapshots")
        let rootKeyAfter = try Data(contentsOf: upgraded.rootKeyURL)
        precondition(rootKeyAfter == rootKeyBefore,
                     "Valid VRK1 rootKey should be preserved across disk upgrade")

        // 3. Subsequent default prepare() is idempotent and preserves existing 1 GiB disk & provisioned.json.
        let marker = Data("LIVE_1GIB_DATA".utf8)
        let w1 = try FileHandle(forWritingTo: upgraded.diskURL)
        try w1.write(contentsOf: marker)
        try w1.close()
        try EmulatorProvisioner.saveState(provState, in: upgraded.directory)

        let idempotent = try storageHelper.prepare()
        precondition(!idempotent.upgradedLegacyDisk, "Already-1GiB disk must not be recreated")
        let r1 = try FileHandle(forReadingFrom: idempotent.diskURL)
        let r1Head = try r1.read(upToCount: marker.count) ?? Data()
        try r1.close()
        precondition(r1Head == marker, "1 GiB disk contents must be preserved across prepare()")
        precondition(EmulatorProvisioner.loadState(in: idempotent.directory) == provState,
                     "provisioned.json must be preserved when disk is already 1 GiB")

        // 4. Symlink safety: a symlink at emulator.disk must be replaced atomically without clobbering target.
        let symlinkSupport = tmp.appendingPathComponent("symlink-support", isDirectory: true)
        let symlinkStorage = EmulatorStorage(supportDirectory: symlinkSupport)
        let victim = tmp.appendingPathComponent("external-victim.bin")
        try Data("DO-NOT-OVERWRITE".utf8).write(to: victim)
        try fm.createDirectory(at: symlinkStorage.emulatorDirectory, withIntermediateDirectories: true)
        try fm.createSymbolicLink(at: symlinkStorage.emulatorDirectory.appendingPathComponent("emulator.disk"), withDestinationURL: victim)
        let symPrepared = try symlinkStorage.prepare()
        precondition(symPrepared.upgradedLegacyDisk, "Symlink at emulator.disk must be replaced")
        let victimAfter = try String(contentsOf: victim, encoding: .utf8)
        precondition(victimAfter == "DO-NOT-OVERWRITE")
        var symSt = Darwin.stat()
        precondition(lstat(symPrepared.diskURL.path, &symSt) == 0 && (symSt.st_mode & S_IFMT) == S_IFREG)

        // 5. Explicit custom diskBytes: idempotent at custom size, upgraded when target size grows.
        let customSupport = tmp.appendingPathComponent("custom-support", isDirectory: true)
        let customStorage = EmulatorStorage(supportDirectory: customSupport)
        let size8M: UInt64 = 8 * 1024 * 1024
        let size32M: UInt64 = 32 * 1024 * 1024
        let c1 = try customStorage.prepare(diskBytes: size8M)
        precondition(!c1.upgradedLegacyDisk)
        let cw = try FileHandle(forWritingTo: c1.diskURL)
        try cw.write(contentsOf: Data("CUSTOM_8M".utf8))
        try cw.close()
        let c2 = try customStorage.prepare(diskBytes: size8M)
        precondition(!c2.upgradedLegacyDisk, "Repeated prepare(diskBytes: 8M) must preserve existing 8M disk")
        let cr = try FileHandle(forReadingFrom: c2.diskURL)
        let cHead = try cr.read(upToCount: 9) ?? Data()
        try cr.close()
        precondition(cHead == Data("CUSTOM_8M".utf8))
        let c3 = try customStorage.prepare(diskBytes: size32M)
        precondition(c3.upgradedLegacyDisk, "Growing custom diskBytes from 8M to 32M must recreate cleanly")
        let c3Attrs = try fm.attributesOfItem(atPath: c3.diskURL.path)
        precondition((c3Attrs[.size] as? NSNumber)?.uint64Value == size32M)
    }
}
