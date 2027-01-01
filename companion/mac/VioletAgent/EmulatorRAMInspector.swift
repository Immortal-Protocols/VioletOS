// Thread-safe memory-mapped inspector over the emulator's 1 GiB `guest.ram` file.
// Uses CoreGraphics + ImageIO + UniformTypeIdentifiers (no AppKit) so host tests compile standalone.
import CoreGraphics
import CryptoKit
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

    var lastFrameMs: Double {
        ticksPerMs > 0 ? Double(lastTicks) / Double(ticksPerMs) : 0
    }

    var maxFrameMs: Double {
        ticksPerMs > 0 ? Double(maxTicks) / Double(ticksPerMs) : 0
    }

    var avgFrameMs: Double {
        (frames > 0 && ticksPerMs > 0) ? (Double(totalTicks) / Double(frames)) / Double(ticksPerMs) : 0
    }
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

struct EmulatorHotSwapState: Codable, Equatable {
    let magicValid: Bool
    let version: UInt32
    let guestFlags: UInt32
    let ready: Bool
    let shadowSupported: Bool
    let maxPayload: UInt32
    let reqSeq: UInt32
    let ackSeq: UInt32
    let op: UInt32
    let status: UInt32
    let rollbackSeq: UInt32
    let newPID: UInt32
    let guestSwapNs: UInt64
    let guestFirstFrameNs: UInt64
    let appName: String
    let rollbackApp: String
    let detail: String
}

struct EmulatorHotSwapResult: Codable, Equatable {
    let appName: String
    let ok: Bool
    let rolledBack: Bool
    let status: UInt32
    let statusLabel: String
    let newPID: UInt32
    let rollbackSeq: UInt32
    let hostMs: Double
    let guestSwapMs: Double
    let guestFirstFrameMs: Double
    let frameAdvanced: Bool
    var persisted: Bool
    let detail: String
    let timestamp: Date
}

enum EmulatorHotSwapError: Error, LocalizedError, Equatable {
    case notAttached
    case guestNotReady(String)
    case invalidAppName(String)
    case payloadTooLarge(Int, Int)
    case invalidBinary(String)
    case timedOut(String)

    var errorDescription: String? {
        switch self {
        case .notAttached:
            return "Emulator RAM is not attached."
        case .guestNotReady(let msg):
            return msg
        case .invalidAppName(let name):
            return "Invalid hot-swap app name '\(name)'."
        case .payloadTooLarge(let actual, let max):
            return "Hot-swap ELF size \(actual) bytes exceeds 16 MiB VHSP window limit (\(max) bytes)."
        case .invalidBinary(let detail):
            return detail
        case .timedOut(let detail):
            return detail
        }
    }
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

    // Live RAM Hot-Swap (`0x5900_0000`, 16 MiB cacheable QEMU AArch64 VHSP window)
    static let hotswapOffset: off_t = 0x5900_0000 - 0x4000_0000
    static let hotswapSize = 16 * 1024 * 1024
    static let hotswapHeaderBytes = 4096
    static let hotswapMaxPayloadBytes = hotswapSize - hotswapHeaderBytes
    static let vhspMagic: UInt32 = 0x5053_4856 // "VHSP"
    static let vhspVersion: UInt32 = 1
    static let vhspFlagReady: UInt32 = 1 << 0
    static let vhspFlagShadowLaunch: UInt32 = 1 << 1
    static let vhspOpSwapApp: UInt32 = 1
    static let vhspOpRollbackApp: UInt32 = 2
    static let vhspOpUnshadowToStock: UInt32 = 3
    static let vhspOpQuery: UInt32 = 4
    static let vhspStatusOK: UInt32 = 0
    static let vhspStatusRolledBack: UInt32 = 1
    static let vhspStatusInvalidELF: UInt32 = 2
    static let vhspStatusShaMismatch: UInt32 = 3
    static let vhspStatusUnsupportedApp: UInt32 = 4
    static let vhspStatusTimeoutHang: UInt32 = 5
    static let vhspStatusInternalErr: UInt32 = 6
    static let vhspStatusBusy: UInt32 = 7
    static let vhspSwapFlagLaunch: UInt32 = 1 << 0
    static let vhspSwapFlagShadowPrefer: UInt32 = 1 << 1
    static let vhspSwapFlagAllowProbation: UInt32 = 1 << 2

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

    let shmRing = EmulatorShmRing()

    private let lock = NSLock()
    private let pushLock = NSLock()
    private let hotswapLock = NSLock()
    private let logFileLock = NSLock()
    private var attachedURL: URL?
    private var generation: UInt64 = 0
    private var framebufferRegion: MappedRegion?
    private var powerRegion: MappedRegion?
    private var ologRegion: MappedRegion?
    private var hotswapRegion: MappedRegion?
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
        let hs = MappedRegion.map(fd: fd, fileSize: fileSize, offset: Self.hotswapOffset, length: Self.hotswapSize)
        guard fb != nil || pw != nil || ol != nil || hs != nil else { return false }

        lock.lock()
        unmapLocked()
        attachedURL = ramURL
        generation &+= 1
        framebufferRegion = fb
        powerRegion = pw
        ologRegion = ol
        hotswapRegion = hs
        lastOLOGHead = nil
        lock.unlock()
        _ = shmRing.attach(ramURL: ramURL)
        return true
    }

    func detach() {
        shmRing.detach()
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
        hotswapRegion?.unmap()
        hotswapRegion = nil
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

    /// Snapshot only when dirty sequence changed or `force == true` (for 60 Hz UI polling).
    func pollFramebufferIfChanged(
        lastSeq: UInt32,
        force: Bool,
        requireVisibleContent: Bool
    ) -> (image: CGImage, seq: UInt32, hasDirtyMagic: Bool, seqChanged: Bool)? {
        var snapshotData: Data?
        var nextSeq: UInt32 = 0
        var hasDirtyMagic = false
        var seqChanged = false

        lock.lock()
        if let fb = framebufferRegion {
            let dirty = fb.view.advanced(by: Self.framebufferBytes).assumingMemoryBound(to: UInt32.self)
            hasDirtyMagic = UInt32(littleEndian: dirty[0]) == Self.dirtyMagic
            if !requireVisibleContent || hasDirtyMagic || Self.sampleVisiblePixels(in: fb.view) {
                nextSeq = hasDirtyMagic ? UInt32(littleEndian: dirty[3]) : 0
                seqChanged = (nextSeq != lastSeq)
                if seqChanged || force {
                    snapshotData = Data(bytes: fb.view, count: Self.framebufferBytes)
                }
            }
        }
        lock.unlock()

        guard let snapshotData, let image = Self.makeCGImage(from: snapshotData) else { return nil }
        return (image, nextSeq, hasDirtyMagic, seqChanged)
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

    struct RegionColorSample: Codable, Equatable {
        let dominantHue: String
        let medianHueDeg: Double
        let medianSaturation: Double
        let medianValue: Double
        let dominantFraction: Double
        let medianHex: String
        let sampleCount: Int
    }

    /// Sample inset interior pixels of `[x, y, w, h]` directly from mapped `guest.ram` BGRA8888
    /// framebuffer (zero PNG encode/decode, immune to Mac window resize/move/DPI).
    func sampleRegionColor(x: Int, y: Int, w: Int, h: Int) -> RegionColorSample? {
        let x0 = max(0, x + Int(Double(w) * 0.15))
        let x1 = min(Self.width, x + Int(Double(w) * 0.85))
        let y0 = max(0, y + Int(Double(h) * 0.18))
        let y1 = min(Self.height, y + Int(Double(h) * 0.82))
        guard x1 > x0, y1 > y0 else { return nil }

        let stepX = max(1, (x1 - x0) / 24)
        let stepY = max(1, (y1 - y0) / 24)
        var buckets: [String: [(h: Double, s: Double, v: Double, r: UInt8, g: UInt8, b: UInt8)]] = [:]
        var total = 0

        lock.lock()
        guard let fb = framebufferRegion else {
            lock.unlock()
            return nil
        }
        let words = fb.view.assumingMemoryBound(to: UInt32.self)
        var py = y0
        while py < y1 {
            let rowBase = py * Self.width
            var px = x0
            while px < x1 {
                let pxVal = UInt32(littleEndian: words[rowBase + px])
                let r = UInt8((pxVal >> 16) & 0xFF)
                let g = UInt8((pxVal >> 8) & 0xFF)
                let b = UInt8(pxVal & 0xFF)
                let (hh, ss, vv) = Self.rgbToHSV(r: r, g: g, b: b)
                let bucket = Self.classifyHue(hDeg: hh, s: ss, v: vv)
                buckets[bucket, default: []].append((hh, ss, vv, r, g, b))
                total += 1
                px += stepX
            }
            py += stepY
        }
        lock.unlock()

        guard total > 0, let best = buckets.max(by: { $0.value.count < $1.value.count }) else {
            return nil
        }
        let items = best.value
        let mid = items.count / 2
        let hs = items.map(\.h).sorted()
        let ss = items.map(\.s).sorted()
        let vs = items.map(\.v).sorted()
        let rs = items.map(\.r).sorted()
        let gs = items.map(\.g).sorted()
        let bs = items.map(\.b).sorted()
        let hex = String(format: "#%02X%02X%02X", rs[mid], gs[mid], bs[mid])
        return RegionColorSample(
            dominantHue: best.key,
            medianHueDeg: (hs[mid] * 10.0).rounded() / 10.0,
            medianSaturation: (ss[mid] * 1000.0).rounded() / 1000.0,
            medianValue: (vs[mid] * 1000.0).rounded() / 1000.0,
            dominantFraction: (Double(items.count) / Double(total) * 1000.0).rounded() / 1000.0,
            medianHex: hex,
            sampleCount: total
        )
    }

    private static func rgbToHSV(r: UInt8, g: UInt8, b: UInt8) -> (Double, Double, Double) {
        let rf = Double(r) / 255.0
        let gf = Double(g) / 255.0
        let bf = Double(b) / 255.0
        let maxC = max(rf, max(gf, bf))
        let minC = min(rf, min(gf, bf))
        let delta = maxC - minC
        let v = maxC
        let s = maxC > 0 ? (delta / maxC) : 0.0
        var h: Double = 0.0
        if delta > 0 {
            if maxC == rf {
                h = 60.0 * (((gf - bf) / delta).truncatingRemainder(dividingBy: 6.0))
            } else if maxC == gf {
                h = 60.0 * (((bf - rf) / delta) + 2.0)
            } else {
                h = 60.0 * (((rf - gf) / delta) + 4.0)
            }
            if h < 0 { h += 360.0 }
        }
        return (h, s, v)
    }

    private static func classifyHue(hDeg: Double, s: Double, v: Double) -> String {
        if v < 0.14 { return "black" }
        if s < 0.14 { return v > 0.85 ? "white" : "neutral" }
        let h = hDeg.truncatingRemainder(dividingBy: 360.0)
        if h >= 345.0 || h < 15.0 { return "red" }
        if h < 42.0 { return "orange" }
        if h < 72.0 { return "yellow" }
        if h < 165.0 { return "green" }
        if h < 200.0 { return "cyan" }
        if h < 255.0 { return "blue" }
        if h < 305.0 { return "violet" }
        return "pink"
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
        // QEMU WAKE_TOUCH is ignored when awake. WAKE_KEY would request
        // sleep if a delayed command or an earlier wake already succeeded.
        Self.atomicOrWord(words.advanced(by: 13), bit: 2)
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
        if shmRing.isGuestReady { return true }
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

        if shmRing.isGuestReady {
            return shmRing.drainLogs(to: logFileURL, maxLogBytes: maxLogBytes)
        }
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
        onSpaceError: (String) -> Void = { _ in },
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
            onSpaceError: onSpaceError,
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
    ) -> PreviewAppStoreInventory.Diagnosis? {
        let cleanName = name
            .replacingOccurrences(of: "\t", with: "")
            .replacingOccurrences(of: "\n", with: "")
            .replacingOccurrences(of: "\0", with: "")
            .trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cleanName.isEmpty, !cleanName.contains("/") else { return .init(message: "Invalid Preview bundle name.", isConflict: true) }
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
        var spaceError: String?
        let ok = pushData(
            name: target,
            data: vbdlData,
            firstTimeoutSeconds: firstTimeoutSeconds,
            blockTimeoutSeconds: blockTimeoutSeconds,
            onSpaceError: { spaceError = $0 },
            cancelled: cancelled
        )
        if ok { return nil }
        if let spaceError {
            return .init(message: "Preview cannot install '\(cleanName)'. \(spaceError). Free space before retrying.", isConflict: true)
        }
        return .init(message: "Shared-RAM VBDL1 bundle push for '\(cleanName)' failed or timed out.", isConflict: false)
    }

    // MARK: - Live RAM Hot-Swap (`0x5900_0000` "VHSP")

    static func vhspStatusLabel(_ status: UInt32) -> String {
        switch status {
        case vhspStatusOK: return "ok"
        case vhspStatusRolledBack: return "rolled_back"
        case vhspStatusInvalidELF: return "invalid_elf"
        case vhspStatusShaMismatch: return "sha_mismatch"
        case vhspStatusUnsupportedApp: return "unsupported_app"
        case vhspStatusTimeoutHang: return "timeout_hang"
        case vhspStatusInternalErr: return "internal_error"
        case vhspStatusBusy: return "busy"
        default: return "status_\(status)"
        }
    }

    static func isValidHotSwapAppName(_ name: String) -> Bool {
        guard !name.isEmpty, name.utf8.count < 64,
              name != ".", name != "..",
              !name.hasPrefix("."),
              !name.contains("/"), !name.contains("\\"), !name.contains("\0") else {
            return false
        }
        return name.utf8.allSatisfy {
            ($0 >= 97 && $0 <= 122) || ($0 >= 48 && $0 <= 57) || $0 == 95 || $0 == 45 || $0 == 46
        }
    }

    func isVHSPAvailable() -> Bool {
        guard let st = readHotSwapState() else { return false }
        return st.magicValid && st.version == Self.vhspVersion && st.ready
    }

    func readHotSwapState() -> EmulatorHotSwapState? {
        lock.lock()
        defer { lock.unlock() }
        guard let hs = hotswapRegion else { return nil }
        return Self.decodeVHSPHeader(hs.view)
    }

    private func readHotSwapState(matchingGeneration expectedGen: UInt64) -> EmulatorHotSwapState? {
        lock.lock()
        defer { lock.unlock() }
        guard generation == expectedGen, let hs = hotswapRegion else { return nil }
        return Self.decodeVHSPHeader(hs.view)
    }

    /// Clear VHSP readiness flags before QMP `system_reset` so host does not read stale pre-reset state.
    func clearVHSPForReset() {
        lock.lock()
        defer { lock.unlock() }
        guard let hs = hotswapRegion else { return }
        Self.writeUInt32(hs.view, at: 0x08, value: 0)
        Self.writeUInt32(hs.view, at: 0x00, value: 0)
        OSMemoryBarrier()
    }

    /// Single-shot zero-I/O live RAM hot-swap via the 16 MiB `0x5900_0000` `VHSP` window.
    func hotSwap(
        name: String,
        elfData: Data,
        launch: Bool = true,
        shadowPrefer: Bool = true,
        allowProbation: Bool = true,
        readyTimeoutSeconds: TimeInterval = 3.0,
        timeoutSeconds: TimeInterval = 8.0,
        waitForFrameSeconds: TimeInterval = 4.5,
        cancelled: () -> Bool = { false }
    ) throws -> EmulatorHotSwapResult {
        let startNs = DispatchTime.now().uptimeNanoseconds
        guard Self.isValidHotSwapAppName(name) else {
            throw EmulatorHotSwapError.invalidAppName(name)
        }
        guard !elfData.isEmpty else {
            throw EmulatorHotSwapError.invalidBinary("Hot-swap ELF payload for '\(name)' is empty.")
        }
        guard elfData.count <= Self.hotswapMaxPayloadBytes else {
            throw EmulatorHotSwapError.payloadTooLarge(elfData.count, Self.hotswapMaxPayloadBytes)
        }
        do {
            try EmulatorCPIO.validateAArch64PIEELF(elfData)
        } catch {
            throw EmulatorHotSwapError.invalidBinary(error.localizedDescription)
        }

        let digest = Data(SHA256.hash(data: elfData))
        let nameBytes = Array(name.utf8)

        hotswapLock.lock()
        defer { hotswapLock.unlock() }

        let targetGen: UInt64
        lock.lock()
        guard let _ = hotswapRegion else {
            lock.unlock()
            throw EmulatorHotSwapError.notAttached
        }
        targetGen = generation
        lock.unlock()

        let readyDeadline = DispatchTime.now() + max(0.05, readyTimeoutSeconds)
        var initialState: EmulatorHotSwapState?
        while true {
            if cancelled() {
                throw EmulatorHotSwapError.timedOut("Hot-swap cancelled.")
            }
            guard let st = readHotSwapState(matchingGeneration: targetGen) else {
                throw EmulatorHotSwapError.notAttached
            }
            if st.magicValid && st.version == Self.vhspVersion && st.ready {
                initialState = st
                break
            }
            if DispatchTime.now() >= readyDeadline {
                throw EmulatorHotSwapError.guestNotReady(
                    "Guest VHSP live hot-swap window is not active (ensure VioletOS QEMU AArch64 image supports VHSP)."
                )
            }
            usleep(2000)
        }

        guard let readyState = initialState else {
            throw EmulatorHotSwapError.guestNotReady("Guest VHSP window unavailable.")
        }
        let maxPay = Int(readyState.maxPayload > 0 ? readyState.maxPayload : UInt32(Self.hotswapMaxPayloadBytes))
        guard elfData.count <= maxPay else {
            throw EmulatorHotSwapError.payloadTooLarge(elfData.count, maxPay)
        }

        let preDirtySeq = readDirtyState()?.seq
        let preRollbackSeq = readyState.rollbackSeq
        let reqSeq: UInt32

        lock.lock()
        guard generation == targetGen, let hs = hotswapRegion else {
            lock.unlock()
            throw EmulatorHotSwapError.notAttached
        }
        let curReq = Self.readUInt32(hs.view, at: 0x10)
        let curAck = Self.readUInt32(hs.view, at: 0x14)
        if curReq != curAck {
            lock.unlock()
            throw EmulatorHotSwapError.guestNotReady("Guest VHSP channel is busy with an in-flight operation.")
        }
        let nextReq = curReq &+ 1
        reqSeq = nextReq

        // Write payload into +0x1000.. first, then control header metadata, then fence + req_seq.
        let payloadPtr = hs.view.advanced(by: Self.hotswapHeaderBytes)
        elfData.withUnsafeBytes { raw in
            if let base = raw.baseAddress {
                memcpy(payloadPtr, base, elfData.count)
            }
        }

        Self.writeUInt32(hs.view, at: 0x18, value: Self.vhspOpSwapApp)
        Self.writeUInt32(hs.view, at: 0x1C, value: 0)
        Self.writeUInt32(hs.view, at: 0x24, value: 0)
        Self.writeUInt64(hs.view, at: 0x28, value: 0)
        Self.writeUInt64(hs.view, at: 0x30, value: 0)
        Self.writeUInt32(hs.view, at: 0x38, value: UInt32(elfData.count))
        var swapFlags: UInt32 = 0
        if launch { swapFlags |= Self.vhspSwapFlagLaunch }
        if shadowPrefer { swapFlags |= Self.vhspSwapFlagShadowPrefer }
        if allowProbation { swapFlags |= Self.vhspSwapFlagAllowProbation }
        Self.writeUInt32(hs.view, at: 0x3C, value: swapFlags)
        digest.withUnsafeBytes { raw in
            if let base = raw.baseAddress {
                memcpy(hs.view.advanced(by: 0x40), base, 32)
            }
        }
        memset(hs.view.advanced(by: 0x60), 0, 64)
        nameBytes.withUnsafeBytes { raw in
            if let base = raw.baseAddress {
                memcpy(hs.view.advanced(by: 0x60), base, min(63, nameBytes.count))
            }
        }
        memset(hs.view.advanced(by: 0xE0), 0, 128)
        OSMemoryBarrier()
        Self.writeUInt32(hs.view, at: 0x10, value: nextReq)
        OSMemoryBarrier()
        lock.unlock()

        let ackDeadline = DispatchTime.now() + max(0.1, timeoutSeconds)
        var ackState: EmulatorHotSwapState?
        var polls = 0
        while true {
            if cancelled() {
                throw EmulatorHotSwapError.timedOut("Hot-swap cancelled.")
            }
            guard let st = readHotSwapState(matchingGeneration: targetGen) else {
                throw EmulatorHotSwapError.notAttached
            }
            if st.ackSeq == reqSeq {
                ackState = st
                break
            }
            if DispatchTime.now() >= ackDeadline {
                throw EmulatorHotSwapError.timedOut("Timed out waiting for guest VHSP ack on '\(name)'.")
            }
            polls += 1
            usleep(polls < 500 ? 200 : 1000)
        }

        guard var finalState = ackState else {
            throw EmulatorHotSwapError.timedOut("Missing VHSP acknowledgement.")
        }

        // If guest acked on launch before first present(), wait briefly for first-frame cutover or crash/watchdog rollback.
        var frameAdvanced = false
        if finalState.status == Self.vhspStatusOK && launch && waitForFrameSeconds > 0 {
            let frameDeadline = DispatchTime.now() + min(waitForFrameSeconds, max(0.05, timeoutSeconds))
            var firstFrameGraceDeadline: DispatchTime? = nil
            var fPolls = 0
            while true {
                if cancelled() { break }
                guard let st = readHotSwapState(matchingGeneration: targetGen) else { break }
                finalState = st
                let dirtyNow = readDirtyState()?.seq
                let dirtChanged = (preDirtySeq != nil && dirtyNow != nil && dirtyNow != preDirtySeq)
                if dirtChanged {
                    frameAdvanced = true
                }
                if st.rollbackSeq != preRollbackSeq || st.status == Self.vhspStatusRolledBack || st.status == Self.vhspStatusTimeoutHang {
                    break
                }
                if st.guestFirstFrameNs > 0 {
                    if dirtChanged || preDirtySeq == nil {
                        break
                    }
                    // App presented frame 0 (possibly offscreen behind foreground app); give Display 35 ms to flip.
                    let grace = firstFrameGraceDeadline ?? (DispatchTime.now() + 0.035)
                    firstFrameGraceDeadline = grace
                    if DispatchTime.now() >= grace {
                        break
                    }
                }
                if DispatchTime.now() >= frameDeadline {
                    break
                }
                fPolls += 1
                usleep(fPolls < 400 ? 250 : 1000)
            }
        } else if let preDirtySeq, let curDirty = readDirtyState()?.seq, curDirty != preDirtySeq {
            frameAdvanced = true
        }

        let elapsedMs = Double(DispatchTime.now().uptimeNanoseconds &- startNs) / 1_000_000.0
        let rolledBack = (finalState.rollbackSeq != preRollbackSeq)
            || finalState.status == Self.vhspStatusRolledBack
            || finalState.status == Self.vhspStatusTimeoutHang
        let ok = (finalState.status == Self.vhspStatusOK) && !rolledBack

        return EmulatorHotSwapResult(
            appName: name,
            ok: ok,
            rolledBack: rolledBack,
            status: finalState.status,
            statusLabel: Self.vhspStatusLabel(finalState.status),
            newPID: finalState.newPID,
            rollbackSeq: finalState.rollbackSeq,
            hostMs: (elapsedMs * 100).rounded() / 100,
            guestSwapMs: (Double(finalState.guestSwapNs) / 1_000_000.0 * 100).rounded() / 100,
            guestFirstFrameMs: (Double(finalState.guestFirstFrameNs) / 1_000_000.0 * 100).rounded() / 100,
            frameAdvanced: frameAdvanced,
            persisted: false,
            detail: finalState.detail,
            timestamp: Date()
        )
    }

    /// Issue a guest-side `ROLLBACK_APP` or `UNSHADOW_TO_STOCK` command over `VHSP`.
    func rollbackHotSwap(
        appName: String,
        toStock: Bool,
        timeoutSeconds: TimeInterval = 5.0
    ) throws -> EmulatorHotSwapResult {
        let startNs = DispatchTime.now().uptimeNanoseconds
        guard Self.isValidHotSwapAppName(appName) else {
            throw EmulatorHotSwapError.invalidAppName(appName)
        }
        let nameBytes = Array(appName.utf8)

        hotswapLock.lock()
        defer { hotswapLock.unlock() }

        let targetGen: UInt64
        lock.lock()
        guard let hs = hotswapRegion else {
            lock.unlock()
            throw EmulatorHotSwapError.notAttached
        }
        targetGen = generation
        let curState = Self.decodeVHSPHeader(hs.view)
        guard curState.magicValid && curState.version == Self.vhspVersion && curState.ready else {
            lock.unlock()
            throw EmulatorHotSwapError.guestNotReady("Guest VHSP window is not ready.")
        }
        if curState.reqSeq != curState.ackSeq {
            lock.unlock()
            throw EmulatorHotSwapError.guestNotReady("Guest VHSP channel is busy.")
        }
        let nextReq = curState.reqSeq &+ 1
        let preDirtySeq = Self.readDirtySeq(framebufferRegion)
        Self.writeUInt32(hs.view, at: 0x18, value: toStock ? Self.vhspOpUnshadowToStock : Self.vhspOpRollbackApp)
        Self.writeUInt32(hs.view, at: 0x1C, value: 0)
        Self.writeUInt32(hs.view, at: 0x38, value: 0)
        Self.writeUInt32(hs.view, at: 0x3C, value: Self.vhspSwapFlagLaunch)
        memset(hs.view.advanced(by: 0x60), 0, 64)
        nameBytes.withUnsafeBytes { raw in
            if let base = raw.baseAddress {
                memcpy(hs.view.advanced(by: 0x60), base, min(63, nameBytes.count))
            }
        }
        memset(hs.view.advanced(by: 0xE0), 0, 128)
        OSMemoryBarrier()
        Self.writeUInt32(hs.view, at: 0x10, value: nextReq)
        OSMemoryBarrier()
        lock.unlock()

        let deadline = DispatchTime.now() + max(0.1, timeoutSeconds)
        while true {
            guard let st = readHotSwapState(matchingGeneration: targetGen) else {
                throw EmulatorHotSwapError.notAttached
            }
            if st.ackSeq == nextReq {
                let elapsedMs = Double(DispatchTime.now().uptimeNanoseconds &- startNs) / 1_000_000.0
                let curDirty = readDirtyState()?.seq
                let frameAdv = (preDirtySeq != nil && curDirty != nil && curDirty != preDirtySeq)
                return EmulatorHotSwapResult(
                    appName: appName,
                    ok: st.status == Self.vhspStatusOK || st.status == Self.vhspStatusRolledBack,
                    rolledBack: true,
                    status: st.status,
                    statusLabel: Self.vhspStatusLabel(st.status),
                    newPID: st.newPID,
                    rollbackSeq: st.rollbackSeq,
                    hostMs: (elapsedMs * 100).rounded() / 100,
                    guestSwapMs: (Double(st.guestSwapNs) / 1_000_000.0 * 100).rounded() / 100,
                    guestFirstFrameMs: (Double(st.guestFirstFrameNs) / 1_000_000.0 * 100).rounded() / 100,
                    frameAdvanced: frameAdv,
                    persisted: false,
                    detail: st.detail,
                    timestamp: Date()
                )
            }
            if DispatchTime.now() >= deadline {
                throw EmulatorHotSwapError.timedOut("Timed out waiting for guest VHSP rollback on '\(appName)'.")
            }
            usleep(500)
        }
    }

    private static func readDirtySeq(_ fb: MappedRegion?) -> UInt32? {
        guard let fb else { return nil }
        let dirty = fb.view.advanced(by: framebufferBytes).assumingMemoryBound(to: UInt32.self)
        guard UInt32(littleEndian: dirty[0]) == dirtyMagic else { return nil }
        return UInt32(littleEndian: dirty[3])
    }

    private static func decodeVHSPHeader(_ base: UnsafeMutableRawPointer) -> EmulatorHotSwapState {
        OSMemoryBarrier()
        let magic = readUInt32(base, at: 0x00)
        let version = readUInt32(base, at: 0x04)
        let guestFlags = readUInt32(base, at: 0x08)
        let maxPayload = readUInt32(base, at: 0x0C)
        let reqSeq = readUInt32(base, at: 0x10)
        let ackSeq = readUInt32(base, at: 0x14)
        let op = readUInt32(base, at: 0x18)
        let status = readUInt32(base, at: 0x1C)
        let rollbackSeq = readUInt32(base, at: 0x20)
        let newPID = readUInt32(base, at: 0x24)
        let guestSwapNs = readUInt64(base, at: 0x28)
        let guestFirstFrameNs = readUInt64(base, at: 0x30)
        let appName = readCString(base.advanced(by: 0x60), maxLen: 64)
        let rollbackApp = readCString(base.advanced(by: 0xA0), maxLen: 64)
        let detail = readCString(base.advanced(by: 0xE0), maxLen: 128)
        let valid = (magic == vhspMagic && version == vhspVersion)
        return EmulatorHotSwapState(
            magicValid: valid,
            version: version,
            guestFlags: guestFlags,
            ready: valid && (guestFlags & vhspFlagReady) != 0,
            shadowSupported: valid && (guestFlags & vhspFlagShadowLaunch) != 0,
            maxPayload: maxPayload,
            reqSeq: reqSeq,
            ackSeq: ackSeq,
            op: op,
            status: status,
            rollbackSeq: rollbackSeq,
            newPID: newPID,
            guestSwapNs: guestSwapNs,
            guestFirstFrameNs: guestFirstFrameNs,
            appName: appName,
            rollbackApp: rollbackApp,
            detail: detail
        )
    }

    private static func readUInt32(_ base: UnsafeMutableRawPointer, at offset: Int) -> UInt32 {
        UInt32(littleEndian: base.advanced(by: offset).assumingMemoryBound(to: UInt32.self).pointee)
    }

    private static func writeUInt32(_ base: UnsafeMutableRawPointer, at offset: Int, value: UInt32) {
        base.advanced(by: offset).assumingMemoryBound(to: UInt32.self).pointee = value.littleEndian
    }

    private static func readUInt64(_ base: UnsafeMutableRawPointer, at offset: Int) -> UInt64 {
        var le: UInt64 = 0
        withUnsafeMutableBytes(of: &le) { dst in
            _ = memcpy(dst.baseAddress!, base.advanced(by: offset), 8)
        }
        return UInt64(littleEndian: le)
    }

    private static func writeUInt64(_ base: UnsafeMutableRawPointer, at offset: Int, value: UInt64) {
        var le = value.littleEndian
        withUnsafeBytes(of: &le) { src in
            _ = memcpy(base.advanced(by: offset), src.baseAddress!, 8)
        }
    }

    private static func readCString(_ ptr: UnsafeMutableRawPointer, maxLen: Int) -> String {
        let bytes = ptr.assumingMemoryBound(to: UInt8.self)
        var out: [UInt8] = []
        out.reserveCapacity(min(maxLen, 64))
        for i in 0..<maxLen {
            let b = bytes[i]
            if b == 0 { break }
            out.append(b)
        }
        return String(decoding: out, as: UTF8.self)
    }
}
