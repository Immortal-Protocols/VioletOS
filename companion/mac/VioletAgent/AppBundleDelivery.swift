import Foundation
import CryptoKit

/// Normal app transport for verified device VBDL builds. This is not build
/// provenance: a producer must supply a proof from its trusted release completion.
/// No current importer/sidecar/extension is allowed to mint that authority.
enum AppBundleDelivery {
    static let magic = Data("VBDL1\0\0\0".utf8)
    static let maxBytes = 512 << 20 // existing runtime bundle limit, not ordinary program limit
    static let maxPiece = 64 << 10

    struct VerifiedDeviceBuild {
        let package: String
        let artifactSHA256: String
        let architecture: String
        let profile: String
    }
    enum Failure: LocalizedError {
        case missingProvenance, unsupportedPhone, invalidBundle, wrongIdentity
        var errorDescription: String? {
            switch self {
            case .missingProvenance: return "This bundle has no verified device release build provenance. Simulator bundles cannot be sent to a Violet phone."
            case .unsupportedPhone: return "This phone does not support app bundle transfers. Its system needs the bundle streaming update."
            case .invalidBundle: return "The app bundle is incomplete or invalid. No app was sent."
            case .wrongIdentity: return "The device build proof does not match this app bundle. No app was sent."
            }
        }
    }
    static func hash(_ data: Data) -> String { SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined() }
    static func plan(_ data: Data, package: String, supportsStreaming: Bool, proof: VerifiedDeviceBuild?, piece: Int) throws -> Stream {
        // Deliberately no path, .vbdl extension, AArch64-only or receipt-label fallback.
        guard let proof else { throw Failure.missingProvenance }
        guard package.range(of: "^[a-z0-9_-]{1,12}$", options: .regularExpression) != nil else { throw Failure.wrongIdentity }
        guard proof.package == package, proof.profile == "release", proof.architecture == "aarch64",
              proof.artifactSHA256 == hash(data) else { throw Failure.wrongIdentity }
        guard supportsStreaming else { throw Failure.unsupportedPhone }
        guard data.count >= 64, data.count <= maxBytes, data.starts(with: magic), piece > 0, piece <= maxPiece else { throw Failure.invalidBundle }
        func u32(_ at: Int) -> Int { (0..<4).reduce(0) { $0 | (Int(data[at + $1]) << (8 * $1)) } }
        guard u32(8) == 1, [0, 1].contains(u32(12)), (1...16_384).contains(u32(16)), u32(44) == data.count else { throw Failure.invalidBundle }
        var metadataEnd = 64
        for (offset, length) in [(u32(20), u32(24)), (u32(28), u32(32)), (u32(36), u32(40)), (u32(48), u32(52))] where length > 0 {
            guard offset >= 64, offset <= data.count, length <= data.count - offset else { throw Failure.invalidBundle }
            metadataEnd = max(metadataEnd, offset + length)
        }
        guard metadataEnd <= 4 << 20, u32(24) > 0, (1...512).contains(u32(40)) else { throw Failure.invalidBundle }
        if u32(12) == 1 {
            let payload = (metadataEnd + 65_535) & ~65_535
            guard u32(56) == 16, payload <= data.count, (data.count - payload) % 65_536 == 0,
                  u32(52) == 32 * ((data.count - payload) / 65_536) else { throw Failure.invalidBundle }
        }
        return Stream(bytes: data, piece: piece)
    }

    /// Send four sequential chunks as one bounded burst. The next burst waits
    /// for its durable end ACK, so a transport switch cannot overtake older data.
    /// Receiver ACKs are cumulative (it persists chunks strictly in order), but
    /// only an actually issued chunk boundary may advance the acknowledged prefix.
    struct Stream {
        struct Chunk { let offset: Int; let bytes: Data }
        enum Action { case chunks([Chunk]), finish }
        static let window = 4
        let bytes: Data
        let piece: Int
        private(set) var nextOffset = 0
        private(set) var outstandingEnds: [Int] = []
        private(set) var lastAcknowledged = -1
        private(set) var finished = false
        private(set) var cancelled = false

        mutating func acknowledge(_ offset: Int) -> Action? {
            guard !finished, !cancelled, offset > lastAcknowledged else { return nil }
            if lastAcknowledged == -1 {
                guard offset == 0 else { return nil }
            } else {
                guard outstandingEnds.contains(offset) else { return nil }
                outstandingEnds.removeAll { $0 <= offset }
            }
            lastAcknowledged = offset
            if offset == bytes.count {
                guard outstandingEnds.isEmpty, nextOffset == bytes.count else { return nil }
                finished = true
                return .finish
            }
            // An intermediate ACK never refills a burst. The receiver has not
            // confirmed its tail drained from the previous transport yet.
            guard outstandingEnds.isEmpty else { return .chunks([]) }
            var chunks: [Chunk] = []
            while outstandingEnds.count < Self.window && nextOffset < bytes.count {
                let end = min(bytes.count, nextOffset + piece)
                chunks.append(Chunk(offset: nextOffset, bytes: Data(bytes[nextOffset..<end])))
                outstandingEnds.append(end)
                nextOffset = end
            }
            return .chunks(chunks)
        }
        mutating func cancel() { cancelled = true }
    }

    struct Pending {
        let name: String
        let request: UUID
        let phone: String
        var stream: Stream
        mutating func progress(_ packet: [String: Any], phone: String?) -> Stream.Action? {
            guard packet["name"] as? String == name, phone == self.phone, packet["stream"] as? Bool == true,
                  (packet["request"] as? String).flatMap(UUID.init(uuidString:)) == request,
                  let offset = packet["offset"] as? Int else { return nil }
            return stream.acknowledge(offset)
        }
    }
}
