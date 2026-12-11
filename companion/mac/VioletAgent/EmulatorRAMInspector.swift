// Thread-safe memory-mapped inspector over the emulator's 1 GiB `guest.ram` file.
// Uses CoreGraphics + ImageIO + UniformTypeIdentifiers (no AppKit) so host tests compile standalone.
import CoreGraphics
import Darwin
import Foundation
import ImageIO
import UniformTypeIdentifiers

struct EmulatorCompositorTelemetry: Codable, Equatable {
    let ticksPerMs: UInt32
    let frames: UInt32
    let overBudget: UInt32
    let lastTicks: UInt32
    let maxTicks: UInt32
    let totalTicks: UInt32
    let kilopixels: UInt32
}

struct EmulatorPowerState: Codable, Equatable {
    let batteryPercent: UInt32
    let powerState: UInt32
    let thermalLevel: UInt32
    let oppIndex: UInt32
    let oppKHz: UInt32
    let oppMicrovolts: UInt32
    let flags: UInt32
    let screenOff: Bool
    let sleepDeferred: Bool
    let sensorFailed: Bool
    let wakeLocks: UInt32
    let wakeLockKinds: UInt32
    let governorTicks: UInt32
    let suspendedToIdle: Bool
    let lastWakeSources: UInt32
    let suspendCount: UInt32
    let screenWant: UInt32
    let powerKeyHeld: Bool
    let powerKeyPresses: UInt32
}

struct EmulatorDirtyState: Equatable {
    let hasMagic: Bool
    let y0: UInt32
    let y1: UInt32
    let seq: UInt32
    let seen: UInt32
}

final class EmulatorRAMInspector {
    static let width = 720
    static let height = 1600
    static let pitch = width * 4
    static let framebufferBytes = pitch * height
    static let trailerBytes = 4096
    static let ramBase: UInt64 = 0x4000_0000
    static let ramSize: off_t = 1024 * 1024 * 1024

    static let framebufferOffset: off_t = 0x7945_0000 - 0x4000_0000
    static let dirtyMagic: UInt32 = 0x5452_4944 // "DIRT"
    static let cmpsMagic: UInt32 = 0x5350_4d43 // "CMPS"
    static let cmpsTrailerByteOffset = 64

    static let powerOffset: off_t = 0x4900_2000 - 0x4000_0000
    static let powerPageSize = 4096

    static let ologOffset: off_t = 0x4922_0000 - 0x4000_0000
    static let ologPageSize = 4096
    static let ologMagic: UInt32 = 0x474f_4c4f // "OLOG"
    static let ologRingCapacity: UInt32 = 4088

    static let defaultLogRotationBytes = 2 * 1024 * 1024

    private struct MappedRegion {
        let base: UnsafeMutableRawPointer
        let mappedLength: Int
        let view: UnsafeMutableRawPointer
        let viewLength: Int

        static func map(fd: Int32, fileSize: off_t, offset: off_t, length: Int) -> MappedRegion? {
            guard offset >= 0, length > 0, fileSize >= offset + off_t(length) else { return nil }
            let pageSize = off_t(vm_page_size > 0 ? vm_page_size : 4096)
            let alignedOffset = (offset / pageSize) * pageSize
            let delta = Int(offset - alignedOffset)
            let mapLen = delta + length
            let ptr = Darwin.mmap(nil, mapLen, PROT_READ | PROT_WRITE, MAP_SHARED, fd, alignedOffset)
            guard let ptr, ptr != MAP_FAILED else { return nil }
            return MappedRegion(base: ptr, mappedLength: mapLen, view: ptr.advanced(by: delta), viewLength: length)
        }

        func unmap() {
            Darwin.munmap(base, mappedLength)
        }
    }

    private let lock = NSLock()
    private let pushLock = NSLock()
    private let logFileLock = NSLock()
    private var attachedURL: URL?
    private var generation: UInt64 = 0
    private var framebufferRegion: MappedRegion?
    private var powerRegion: MappedRegion?
    private var ologRegion: MappedRegion?
    private var lastOLOGHead: UInt32?

    deinit {
        detach()
    }

    var ramURL: URL? {
        lock.lock()
        defer { lock.unlock() }
        return attachedURL
    }

    var isAttached: Bool {
        lock.lock()
        defer { lock.unlock() }
        return attachedURL != nil
    }

    @discardableResult
    func attach(ramURL: URL) -> Bool {
        let fd = Darwin.open(ramURL.path, O_RDWR | O_CLOEXEC)
        guard fd >= 0 else { return false }
        defer { Darwin.close(fd) }

        var st = stat()
        guard Darwin.fstat(fd, &st) == 0 else { return false }
        let fileSize = st.st_size

        let fb = MappedRegion.map(fd: fd, fileSize: fileSize, offset: Self.framebufferOffset, length: Self.framebufferBytes + Self.trailerBytes)
        let pw = MappedRegion.map(fd: fd, fileSize: fileSize, offset: Self.powerOffset, length: Self.powerPageSize)
        let ol = MappedRegion.map(fd: fd, fileSize: fileSize, offset: Self.ologOffset, length: Self.ologPageSize)
        guard fb != nil || pw != nil || ol != nil else { return false }

        lock.lock()
        unmapLocked()
        attachedURL = ramURL
        generation &+= 1
        framebufferRegion = fb
        powerRegion = pw
        ologRegion = ol
        lastOLOGHead = nil
        lock.unlock()
        return true
    }

    func detach() {
        lock.lock()
        unmapLocked()
        attachedURL = nil
        generation &+= 1
        lastOLOGHead = nil
        lock.unlock()
    }

    private func unmapLocked() {
        framebufferRegion?.unmap()
        framebufferRegion = nil
        powerRegion?.unmap()
        powerRegion = nil
        ologRegion?.unmap()
        ologRegion = nil
    }

    // MARK: - Framebuffer & Compositor Telemetry

    func readDirtyState() -> EmulatorDirtyState? {
        lock.lock()
        defer { lock.unlock() }
        guard let fb = framebufferRegion else { return nil }
        let dirty = fb.view.advanced(by: Self.framebufferBytes).assumingMemoryBound(to: UInt32.self)
        let magic = UInt32(littleEndian: dirty[0])
        return EmulatorDirtyState(
            hasMagic: magic == Self.dirtyMagic,
            y0: UInt32(littleEndian: dirty[1]),
            y1: UInt32(littleEndian: dirty[2]),
            seq: UInt32(littleEndian: dirty[3]),
            seen: UInt32(littleEndian: dirty[4])
        )
    }

    func hasVisiblePixels() -> Bool {
        lock.lock()
        defer { lock.unlock() }
        guard let fb = framebufferRegion else { return false }
        return Self.sampleVisiblePixels(in: fb.view)
    }

    /// Snapshot the current 720x1600 framebuffer unconditionally as a `CGImage`.
    func framebufferImage() -> CGImage? {
        let pixels: Data?
        lock.lock()
        if let fb = framebufferRegion {
            pixels = Data(bytes: fb.view, count: Self.framebufferBytes)
        } else {
            pixels = nil
        }
        lock.unlock()
        guard let pixels else { return nil }
        return Self.makeCGImage(from: pixels)
    }

    /// Snapshot only when dirty sequence changed or `force == true` (for 30 Hz UI polling).
    func pollFramebufferIfChanged(
        lastSeq: UInt32,
        force: Bool,
        requireVisibleContent: Bool
    ) -> (image: CGImage, seq: UInt32, hasDirtyMagic: Bool)? {
        var snapshotData: Data?
        var nextSeq: UInt32 = 0
        var hasDirtyMagic = false

        lock.lock()
        if let fb = framebufferRegion {
            let dirty = fb.view.advanced(by: Self.framebufferBytes).assumingMemoryBound(to: UInt32.self)
            hasDirtyMagic = UInt32(littleEndian: dirty[0]) == Self.dirtyMagic
            if !requireVisibleContent || hasDirtyMagic || Self.sampleVisiblePixels(in: fb.view) {
                nextSeq = hasDirtyMagic ? UInt32(littleEndian: dirty[3]) : 0
                if nextSeq != lastSeq || force {
                    snapshotData = Data(bytes: fb.view, count: Self.framebufferBytes)
                }
            }
        }
        lock.unlock()

        guard let snapshotData, let image = Self.makeCGImage(from: snapshotData) else { return nil }
        return (image, nextSeq, hasDirtyMagic)
    }

    func framebufferPNG() -> Data? {
        guard let cg = framebufferImage() else { return nil }
        let out = NSMutableData()
        guard let dest = CGImageDestinationCreateWithData(out, UTType.png.identifier as CFString, 1, nil) else {
            return nil
        }
        CGImageDestinationAddImage(dest, cg, nil)
        guard CGImageDestinationFinalize(dest) else { return nil }
        return out as Data
    }

    func readCompositorTelemetry() -> EmulatorCompositorTelemetry? {
        lock.lock()
        defer { lock.unlock() }
        guard let fb = framebufferRegion else { return nil }
        let stats = fb.view
            .advanced(by: Self.framebufferBytes + Self.cmpsTrailerByteOffset)
            .assumingMemoryBound(to: UInt32.self)
        guard UInt32(littleEndian: stats[0]) == Self.cmpsMagic else { return nil }
        OSMemoryBarrier()
        let ticksPerMs = UInt32(littleEndian: stats[1])
        let frames = UInt32(littleEndian: stats[2])
        let overBudget = UInt32(littleEndian: stats[3])
        let lastTicks = UInt32(littleEndian: stats[4])
        let maxTicks = UInt32(littleEndian: stats[5])
        let totalTicks = UInt32(littleEndian: stats[6])
        let kilopixels = UInt32(littleEndian: stats[7])
        OSMemoryBarrier()
        guard UInt32(littleEndian: stats[0]) == Self.cmpsMagic else { return nil }
        return EmulatorCompositorTelemetry(
            ticksPerMs: ticksPerMs,
            frames: frames,
            overBudget: overBudget,
            lastTicks: lastTicks,
            maxTicks: maxTicks,
            totalTicks: totalTicks,
            kilopixels: kilopixels
        )
    }

    private static func sampleVisiblePixels(in base: UnsafeMutableRawPointer) -> Bool {
        let totalWords = framebufferBytes / MemoryLayout<UInt32>.size
        let words = base.assumingMemoryBound(to: UInt32.self)
        var i = 0
        while i < totalWords {
            if (UInt32(littleEndian: words[i]) & 0x00FF_FFFF) != 0 { return true }
            i += 1024
        }
        return false
    }

    private static func makeCGImage(from data: Data) -> CGImage? {
        guard data.count == framebufferBytes,
              let space = CGColorSpace(name: CGColorSpace.sRGB),
              let provider = CGDataProvider(data: data as CFData) else {
            return nil
        }
        return CGImage(
            width: width,
            height: height,
            bitsPerComponent: 8,
            bitsPerPixel: 32,
            bytesPerRow: pitch,
            space: space,
            bitmapInfo: CGBitmapInfo(rawValue: CGBitmapInfo.byteOrder32Little.rawValue | CGImageAlphaInfo.noneSkipFirst.rawValue),
            provider: provider,
            decode: nil,
            shouldInterpolate: true,
            intent: .defaultIntent
        )
    }

    // MARK: - Power Fixture (`0x4900_2000`)

    func readPowerState() -> EmulatorPowerState? {
        lock.lock()
        defer { lock.unlock() }
        guard let pw = powerRegion else { return nil }
        let words = pw.view.assumingMemoryBound(to: UInt32.self)
        OSMemoryBarrier()
        let flags = UInt32(littleEndian: words[8])
        let lastWake = UInt32(littleEndian: words[15])
        return EmulatorPowerState(
            batteryPercent: min(100, UInt32(littleEndian: words[0])),
            powerState: UInt32(littleEndian: words[1]),
            thermalLevel: UInt32(littleEndian: words[4]),
            oppIndex: UInt32(littleEndian: words[5]),
            oppKHz: UInt32(littleEndian: words[6]),
            oppMicrovolts: UInt32(littleEndian: words[7]),
            flags: flags,
            screenOff: (flags & 1) != 0,
            sleepDeferred: (flags & 2) != 0,
            sensorFailed: (flags & 4) != 0,
            wakeLocks: UInt32(littleEndian: words[9]),
            wakeLockKinds: UInt32(littleEndian: words[10]),
            governorTicks: UInt32(littleEndian: words[11]),
            suspendedToIdle: UInt32(littleEndian: words[12]) == 1,
            lastWakeSources: lastWake & 0xFF,
            suspendCount: lastWake >> 8,
            screenWant: UInt32(littleEndian: words[16]),
            powerKeyHeld: UInt32(littleEndian: words[17]) != 0,
            powerKeyPresses: UInt32(littleEndian: words[18])
        )
    }

    @discardableResult
    func wake() -> Bool {
        lock.lock()
        defer { lock.unlock() }
        guard let pw = powerRegion else { return false }
        let words = pw.view.assumingMemoryBound(to: UInt32.self)
        Self.atomicOrWord(words.advanced(by: 13), bit: 1)
        return true
    }

    @discardableResult
    func setBattery(percent: Int) -> Bool {
        lock.lock()
        defer { lock.unlock() }
        guard let pw = powerRegion else { return false }
        let clamped = UInt32(max(0, min(100, percent)))
        let words = pw.view.assumingMemoryBound(to: UInt32.self)
        words[0] = clamped.littleEndian
        OSMemoryBarrier()
        return true
    }

    @discardableResult
    func pressPowerKey(holdMs: Int = 80) -> Bool {
        let clampedMs = max(0, min(5000, holdMs))
        let gen: UInt64
        lock.lock()
        guard let pw = powerRegion else {
            lock.unlock()
            return false
        }
        gen = generation
        let words = pw.view.assumingMemoryBound(to: UInt32.self)
        words[17] = UInt32(1).littleEndian
        let prevPresses = UInt32(littleEndian: words[18])
        words[18] = (prevPresses &+ 1).littleEndian
        OSMemoryBarrier()
        Self.atomicOrWord(words.advanced(by: 13), bit: 1)
        lock.unlock()

        if clampedMs > 0 {
            Thread.sleep(forTimeInterval: TimeInterval(clampedMs) / 1000.0)
        }

        lock.lock()
        if generation == gen, let pw2 = powerRegion {
            let words2 = pw2.view.assumingMemoryBound(to: UInt32.self)
            words2[17] = 0
            OSMemoryBarrier()
        }
        lock.unlock()
        return true
    }

    @discardableResult
    func pressPowerKeyAsync(holdMs: Int = 80) async -> Bool {
        let clampedMs = max(0, min(5000, holdMs))
        guard let gen = pressPowerKeyDown() else {
            return false
        }
        if clampedMs > 0 {
            try? await Task.sleep(nanoseconds: UInt64(clampedMs) * 1_000_000)
        }
        releasePowerKey(expectedGeneration: gen)
        return true
    }

    private func pressPowerKeyDown() -> UInt64? {
        lock.lock()
        defer { lock.unlock() }
        guard let pw = powerRegion else { return nil }
        let gen = generation
        let words = pw.view.assumingMemoryBound(to: UInt32.self)
        words[17] = UInt32(1).littleEndian
        let prevPresses = UInt32(littleEndian: words[18])
        words[18] = (prevPresses &+ 1).littleEndian
        OSMemoryBarrier()
        Self.atomicOrWord(words.advanced(by: 13), bit: 1)
        return gen
    }

    private func releasePowerKey(expectedGeneration gen: UInt64) {
        lock.lock()
        if generation == gen, let pw2 = powerRegion {
            let words2 = pw2.view.assumingMemoryBound(to: UInt32.self)
            words2[17] = 0
            OSMemoryBarrier()
        }
        lock.unlock()
    }

    private static func atomicOrWord(_ ptr: UnsafeMutablePointer<UInt32>, bit: UInt32) {
        let iptr = UnsafeMutableRawPointer(ptr).assumingMemoryBound(to: Int32.self)
        let leBit = bit.littleEndian
        while true {
            let cur = iptr.pointee
            let next = Int32(bitPattern: UInt32(bitPattern: cur) | leBit)
            if OSAtomicCompareAndSwap32Barrier(cur, next, iptr) {
                break
            }
        }
    }

    // MARK: - Open Runtime Log Ring (`0x4922_0000` "OLOG")

    func hasOLOGActivity() -> Bool {
        lock.lock()
        defer { lock.unlock() }
        guard let ol = ologRegion else { return false }
        let words = ol.view.assumingMemoryBound(to: UInt32.self)
        guard UInt32(littleEndian: words[0]) == Self.ologMagic else { return false }
        return UInt32(littleEndian: words[1]) > 0
    }

    /// Drain newly written bytes from `0x4922_0000` (`OLOG`) into `logFileURL` incrementally,
    /// handling ring wraparound and rotating the log file above `maxLogBytes`.
    @discardableResult
    func drainRuntimeLog(to logFileURL: URL, maxLogBytes: Int = defaultLogRotationBytes) -> Int {
        logFileLock.lock()
        defer { logFileLock.unlock() }

        let chunk: Data?
        lock.lock()
        chunk = drainOLOGChunkLocked()
        lock.unlock()

        guard let chunk, !chunk.isEmpty else { return 0 }
        Self.appendLogData(chunk, to: logFileURL, maxBytes: maxLogBytes)
        return chunk.count
    }

    private func drainOLOGChunkLocked() -> Data? {
        guard let ol = ologRegion else { return nil }
        let words = ol.view.assumingMemoryBound(to: UInt32.self)
        guard UInt32(littleEndian: words[0]) == Self.ologMagic else { return nil }

        let head = UInt32(littleEndian: words[1])
        OSMemoryBarrier()
        let ring = ol.view.advanced(by: 8).assumingMemoryBound(to: UInt8.self)
        let cap = Int(Self.ologRingCapacity)

        let out: Data
        if let prev = lastOLOGHead {
            let delta = head &- prev
            if delta == 0 {
                return nil
            } else if delta <= Self.ologRingCapacity {
                out = Self.readRingSlice(ring: ring, capacity: cap, start: Int(prev % Self.ologRingCapacity), count: Int(delta))
            } else {
                var buf = Data("[log wrapped]\n".utf8)
                if head <= Self.ologRingCapacity && prev < 0x8000_0000 {
                    buf.append(Self.readRingSlice(ring: ring, capacity: cap, start: 0, count: Int(head)))
                } else {
                    buf.append(Self.readRingSlice(ring: ring, capacity: cap, start: Int(head % Self.ologRingCapacity), count: cap))
                }
                out = buf
            }
        } else {
            if head == 0 {
                lastOLOGHead = 0
                return nil
            } else if head <= Self.ologRingCapacity {
                out = Self.readRingSlice(ring: ring, capacity: cap, start: 0, count: Int(head))
            } else {
                var buf = Data("[log wrapped]\n".utf8)
                buf.append(Self.readRingSlice(ring: ring, capacity: cap, start: Int(head % Self.ologRingCapacity), count: cap))
                out = buf
            }
        }
        lastOLOGHead = head
        return out
    }

    private static func readRingSlice(ring: UnsafeMutablePointer<UInt8>, capacity: Int, start: Int, count: Int) -> Data {
        guard count > 0 else { return Data() }
        var bytes = [UInt8](repeating: 0, count: count)
        let first = min(count, capacity - start)
        for i in 0..<first {
            bytes[i] = ring[start + i]
        }
        if first < count {
            let rem = count - first
            for i in 0..<rem {
                bytes[first + i] = ring[i]
            }
        }
        return Data(bytes)
    }

    private static func appendLogData(_ data: Data, to url: URL, maxBytes: Int) {
        let fm = FileManager.default
        try? fm.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        if maxBytes > 0,
           let attrs = try? fm.attributesOfItem(atPath: url.path),
           let size = (attrs[.size] as? NSNumber)?.intValue,
           size + data.count > maxBytes {
            let rotated = url.appendingPathExtension("1")
            try? fm.removeItem(at: rotated)
            if (try? fm.moveItem(at: url, to: rotated)) == nil {
                try? fm.removeItem(at: url)
            }
        }
        let fd = Darwin.open(url.path, O_WRONLY | O_CREAT | O_APPEND | O_CLOEXEC, 0o600)
        guard fd >= 0 else { return }
        defer { Darwin.close(fd) }
        data.withUnsafeBytes { raw in
            guard let base = raw.baseAddress else { return }
            var written = 0
            while written < raw.count {
                let n = Darwin.write(fd, base.advanced(by: written), raw.count - written)
                if n <= 0 {
                    if n < 0 && errno == EINTR { continue }
                    break
                }
                written += n
            }
        }
    }

    // MARK: - Shared-RAM Data / Bundle Push (`0x4910_0000`)

    func pushData(
        name: String,
        data: Data,
        firstTimeoutSeconds: TimeInterval = 30,
        blockTimeoutSeconds: TimeInterval = 10,
        cancelled: () -> Bool = { false }
    ) -> Bool {
        lock.lock()
        let url = attachedURL
        let gen = generation
        lock.unlock()
        guard let url else { return false }

        pushLock.lock()
        defer { pushLock.unlock() }
        return EmulatorProvisioner.pushData(
            ramURL: url,
            name: name,
            data: data,
            firstTimeoutSeconds: firstTimeoutSeconds,
            blockTimeoutSeconds: blockTimeoutSeconds,
            cancelled: { [weak self] in
                if cancelled() { return true }
                guard let self else { return true }
                self.lock.lock()
                let invalid = self.generation != gen || self.attachedURL != url
                self.lock.unlock()
                return invalid
            }
        )
    }

    func pushBundle(
        name: String,
        title: String? = nil,
        vbdlData: Data,
        firstTimeoutSeconds: TimeInterval = 30,
        blockTimeoutSeconds: TimeInterval = 10,
        cancelled: () -> Bool = { false }
    ) -> Bool {
        let cleanName = name
            .replacingOccurrences(of: "\t", with: "")
            .replacingOccurrences(of: "\n", with: "")
            .replacingOccurrences(of: "\0", with: "")
            .trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cleanName.isEmpty, !cleanName.contains("/") else { return false }
        let cleanTitle = (title ?? "")
            .replacingOccurrences(of: "\t", with: " ")
            .replacingOccurrences(of: "\n", with: " ")
            .replacingOccurrences(of: "\0", with: "")
            .trimmingCharacters(in: .whitespacesAndNewlines)
        let target: String
        if cleanTitle.isEmpty || cleanTitle == cleanName {
            target = "bundle/\(cleanName)"
        } else {
            target = "bundle/\(cleanName)\t\(cleanTitle)"
        }
        return pushData(
            name: target,
            data: vbdlData,
            firstTimeoutSeconds: firstTimeoutSeconds,
            blockTimeoutSeconds: blockTimeoutSeconds,
            cancelled: cancelled
        )
    }
}
