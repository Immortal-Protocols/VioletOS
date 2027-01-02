// The end-to-end layer of docs/agent-protocol.md on the Mac: the HELLO
// handshake and ChaCha20-Poly1305 records. It mirrors
// apps/open/agent/src/secure.rs on the phone.
import CryptoKit
import Foundation

enum Wire {
    static let hello: UInt8 = 0x01
    static let record: UInt8 = 0x02
    static let phone: UInt8 = UInt8(ascii: "p")
    static let mac: UInt8 = UInt8(ascii: "m")
    static let session: UInt8 = 0
    static let pairing: UInt8 = 1
}

func sha256(_ parts: Data...) -> Data {
    var h = SHA256()
    for p in parts { h.update(data: p) }
    return Data(h.finalize())
}

func pairingRoom(_ secret: Data) -> Data {
    sha256(Data("violet-agent pair".utf8), secret).prefix(16)
}

func sessionRoom(phone: Data, mac: Data) -> Data {
    sha256(Data("violet-agent room".utf8), phone, mac).prefix(16)
}

extension Data {
    var hex: String { map { String(format: "%02x", $0) }.joined() }
    init?(hex: String) {
        guard hex.count % 2 == 0 else { return nil }
        var d = Data()
        var i = hex.startIndex
        while i < hex.endIndex {
            let j = hex.index(i, offsetBy: 2)
            guard let b = UInt8(hex[i..<j], radix: 16) else { return nil }
            d.append(b)
            i = j
        }
        self = d
    }
    init?(base64url s: String) {
        var t = s.replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/")
        while t.count % 4 != 0 { t += "=" }
        guard let d = Data(base64Encoded: t) else { return nil }
        self = d
    }
}

private func signed(role: UInt8, mode: UInt8, room: Data, ed: Data, x: Data, answer: Data) -> Data {
    var m = Data("violet-agent hello v1".utf8)
    m.append(contentsOf: [role, mode])
    m.append(room)
    m.append(ed)
    m.append(x)
    m.append(answer)
    return m
}

private func pairProof(secret: Data, ed: Data, x: Data) -> Data {
    var m = Data("violet-agent pair".utf8)
    m.append(ed)
    m.append(x)
    return Data(HMAC<SHA256>.authenticationCode(for: m, using: SymmetricKey(data: secret)))
}

struct Hello {
    let role: UInt8
    let mode: UInt8
    let ed: Data
    let x: Data
    let answer: Data
    let proof: Data?

    init?(_ m: Data, room: Data) {
        let b = [UInt8](m)
        guard b.count >= 163, b[0] == Wire.hello else { return nil }
        role = b[1]
        mode = b[2]
        ed = Data(b[3..<35])
        x = Data(b[35..<67])
        let sig = Data(b[67..<131])
        answer = Data(b[131..<163])
        guard let key = try? Curve25519.Signing.PublicKey(rawRepresentation: ed),
              key.isValidSignature(sig, for: signed(role: role, mode: mode, room: room, ed: ed, x: x, answer: answer)) else { return nil }
        proof = b.count >= 195 ? Data(b[163..<195]) : nil
    }
}

struct Offer {
    let key: Curve25519.KeyAgreement.PrivateKey
    let message: Data
    var x: Data { key.publicKey.rawRepresentation }

    /// The Mac's HELLO: an answer to the phone's offer `to` (its X25519 key).
    init(identity: Curve25519.Signing.PrivateKey, role: UInt8, mode: UInt8, room: Data, secret: Data? = nil, answering to: Data) {
        key = Curve25519.KeyAgreement.PrivateKey()
        let ed = identity.publicKey.rawRepresentation
        let x = key.publicKey.rawRepresentation
        var m = Data([Wire.hello, role, mode])
        m.append(ed)
        m.append(x)
        m.append((try? identity.signature(for: signed(role: role, mode: mode, room: room, ed: ed, x: x, answer: to))) ?? Data(count: 64))
        m.append(to)
        if let s = secret { m.append(pairProof(secret: s, ed: ed, x: x)) }
        message = m
    }
}

/// Which counters arrived (the phone's `Window` in secure.rs). Each is accepted once: one higher than any
/// seen, or one of the `size` below the highest that has not come yet: records cross when the path changes
/// between the relay and the direct path, and those missed in a cut come after newer ones.
struct ReplayWindow {
    static let size: UInt64 = 4096
    private(set) var top: UInt64 = 0
    /// All up to here arrived (or are too old to be accepted).
    private(set) var low: UInt64 = 0
    private var bits = [UInt64](repeating: 0, count: Int(size / 64))

    private func at(_ c: UInt64) -> (Int, UInt64) { (Int(c % Self.size / 64), 1 << (c % 64)) }
    private func has(_ c: UInt64) -> Bool { let (i, bit) = at(c); return bits[i] & bit != 0 }

    func accepts(_ c: UInt64) -> Bool { c > top || (c > low && top - c < Self.size && !has(c)) }

    mutating func mark(_ c: UInt64) {
        if c > top {
            if c - top >= Self.size {
                bits = [UInt64](repeating: 0, count: bits.count)
            } else {
                for skipped in (top + 1)..<(c + 1) { let (i, bit) = at(skipped); bits[i] &= ~bit }
            }
            top = c
        }
        let (i, bit) = at(c)
        bits[i] |= bit
        if top > Self.size { low = max(low, top - Self.size) }
        while low < top, has(low + 1) { low += 1 }
    }
}

/// An established session: one key per direction and the counters. It outlives a connection to the relay: what
/// was sent is kept until the phone says it has it, so that after a cut each side can ask for exactly what it
/// missed (docs/agent-protocol.md, Resuming).
final class Session {
    /// At most this much is kept. More than that unconfirmed cannot be resumed after a cut.
    static let keepBytes = 16 << 20
    /// Confirm at least every this many records or bytes.
    static let tellRecords: UInt64 = 64
    static let tellBytes = 128 << 10
    private let send: SymmetricKey
    private let recv: SymmetricKey
    private var sent: UInt64 = 0
    private var window = ReplayWindow()
    /// Sealed records the phone has not confirmed, oldest first, and their size.
    private var kept: [(counter: UInt64, message: Data)] = []
    private var keptBytes = 0
    private var keep = true
    /// What the phone was last told arrived, and the bytes since.
    private var told: UInt64 = 0
    private var untold = 0

    /// Finish a handshake; `phone` and `mac` are the two Ed25519 keys.
    init?(ours: Offer, theirs: Hello, role: UInt8, room: Data, phone: Data, mac: Data) {
        guard let peer = try? Curve25519.KeyAgreement.PublicKey(rawRepresentation: theirs.x),
              let shared = try? ours.key.sharedSecretFromKeyAgreement(with: peer) else { return nil }
        let (px, mx) = role == Wire.phone ? (ours.x, theirs.x) : (theirs.x, ours.x)
        var info = Data("violet-agent v1".utf8)
        info.append(phone); info.append(mac); info.append(px); info.append(mx)
        let okm = shared.hkdfDerivedSymmetricKey(using: SHA256.self, salt: room, sharedInfo: info, outputByteCount: 64)
        let bytes = okm.withUnsafeBytes { Data($0) }
        let toMac = SymmetricKey(data: bytes.prefix(32))
        let toPhone = SymmetricKey(data: bytes.suffix(32))
        (send, recv) = role == Wire.phone ? (toMac, toPhone) : (toPhone, toMac)
    }

    private static func nonce(_ c: UInt64) -> ChaChaPoly.Nonce {
        var n = Data(count: 4)
        withUnsafeBytes(of: c.bigEndian) { n.append(contentsOf: $0) }
        return try! ChaChaPoly.Nonce(data: n)
    }

    func seal(_ plain: Data) -> Data {
        sent += 1
        let box = try! ChaChaPoly.seal(plain, using: send, nonce: Session.nonce(sent))
        var out = Data([Wire.record])
        withUnsafeBytes(of: sent.bigEndian) { out.append(contentsOf: $0) }
        out.append(box.ciphertext)
        out.append(box.tag)
        if keep {
            kept.append((sent, out))
            keptBytes += out.count
            if keptBytes > Self.keepBytes || kept.count >= ReplayWindow.size {
                // Down to three quarters: not one at a time from the front of a long array.
                var n = 0, bytes = keptBytes
                while n < kept.count, bytes > Self.keepBytes / 4 * 3 || kept.count - n > Int(ReplayWindow.size) / 4 * 3 {
                    bytes -= kept[n].message.count
                    n += 1
                }
                forget(n)
            }
        }
        return out
    }

    private func forget(_ n: Int) {
        guard n > 0 else { return }
        for k in kept.prefix(n) { keptBytes -= k.message.count }
        kept.removeFirst(n)
    }

    /// The phone cannot resume: keep nothing for it.
    func keepNothing() {
        keep = false
        kept = []
        keptBytes = 0
    }

    /// Everything up to this record arrived here.
    var got: UInt64 { window.low }

    /// The same, when it is time to tell the phone.
    func tell() -> UInt64? {
        guard window.low > told, window.low - told >= Self.tellRecords || untold >= Self.tellBytes else { return nil }
        told = window.low
        untold = 0
        return told
    }

    /// The phone has everything up to `counter`.
    func confirmed(_ counter: UInt64) {
        forget(kept.firstIndex { $0.counter > counter } ?? kept.count)
    }

    /// What the phone, which has everything up to `counter`, may have missed, as it was sealed; nil when some
    /// of it is no longer kept.
    func missed(_ counter: UInt64) -> [Data]? {
        guard keep, counter <= sent else { return nil }
        confirmed(counter)
        return UInt64(kept.count) == sent - counter ? kept.map(\.message) : nil
    }

    func open(_ m: Data) -> Data? {
        let b = [UInt8](m)
        guard b.count >= 25, b[0] == Wire.record else { return nil }
        let counter = b[1..<9].reduce(UInt64(0)) { $0 << 8 | UInt64($1) }
        guard window.accepts(counter) else { return nil }
        let body = Data(b[9...])
        guard let box = try? ChaChaPoly.SealedBox(nonce: Session.nonce(counter), ciphertext: body.dropLast(16), tag: body.suffix(16)),
              let plain = try? ChaChaPoly.open(box, using: recv) else { return nil }
        window.mark(counter)
        untold += m.count
        return plain
    }
}

func proofOK(secret: Data, hello: Hello) -> Bool {
    guard let p = hello.proof else { return false }
    var m = Data("violet-agent pair".utf8)
    m.append(hello.ed)
    m.append(hello.x)
    return HMAC<SHA256>.isValidAuthenticationCode(p, authenticating: m, using: SymmetricKey(data: secret))
}

/// What a pairing code says: a phone's (`k` is the phone's key), or one this
/// Mac shows (`o=m`, `k` is the Mac's key) for the phone's camera.
struct Invitation {
    let relay: String
    let phoneKey: Data
    let secret: Data
    let name: String
    var fromMac = false

    /// The code this Mac shows: roles reversed, the phone proves it read `secret`.
    static func macCode(relay: String, macKey: Data, secret: Data, name: String) -> String {
        func b64(_ d: Data) -> String {
            d.base64EncodedString().replacingOccurrences(of: "+", with: "-").replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: "")
        }
        var allowed = CharacterSet.alphanumerics
        allowed.insert(charactersIn: "-._~")
        func q(_ s: String) -> String { s.addingPercentEncoding(withAllowedCharacters: allowed) ?? s }
        return "violet-agent:1?r=\(q(relay))&k=\(b64(macKey))&s=\(b64(secret))&n=\(q(name))&o=m"
    }

    init?(_ text: String) {
        guard text.hasPrefix("violet-agent:1?"), let q = URLComponents(string: "x://y?" + text.dropFirst("violet-agent:1?".count))?.queryItems else { return nil }
        func item(_ k: String) -> String? { q.first { $0.name == k }?.value }
        guard let r = item("r"), let k = item("k").flatMap({ Data(base64url: $0) }), k.count == 32,
              let s = item("s").flatMap({ Data(base64url: $0) }), s.count == 32 else { return nil }
        relay = r
        phoneKey = k
        secret = s
        name = item("n") ?? "Phone"
        fromMac = item("o") == "m"
    }
}

// MARK: signed rooms (docs/agent-protocol.md#signed-rooms)
//
// Once a phone and this Mac share a room key (the phone sends it inside the session), they meet in
// a signed room on the relay instead of their fixed one. Its name is a hash of an Ed25519 key derived
// from the room key and the day, so it changes every day, and only a holder of the room key can sign
// the relay's challenge to join it. Mirrors `secure::relay_seed`, `link::place` on the phone, and
// tools/chariot-relay/signed.rs.

enum SignedRooms {
    static let day: UInt64 = 86_400
    /// Near midnight (UTC) both days are tried, for clocks that differ by up to this.
    static let skew: UInt64 = 120
    /// Alone in one of several places to try, a link moves on after this (plus up to 10 s at random).
    static let dwell: TimeInterval = 15

    static func seed(key: Data, epoch: UInt64) -> Data {
        var m = Data("chariot relay seed v2".utf8)
        withUnsafeBytes(of: epoch.bigEndian) { m.append(contentsOf: $0) }
        return Data(HMAC<SHA256>.authenticationCode(for: m, using: SymmetricKey(data: key)))
    }

    static func publicKey(seed: Data) -> Data {
        ((try? Curve25519.Signing.PrivateKey(rawRepresentation: seed))?.publicKey.rawRepresentation) ?? Data()
    }

    static func room(seed: Data) -> Data {
        sha256(Data("chariot room v2".utf8), publicKey(seed: seed)).prefix(16)
    }

    /// The answer to the relay's challenge: `{"key": HEX, "sig": HEX}` (plus `nonce` for a polling join).
    static func answer(seed: Data, nonce: Data, room: Data, role: String) -> [String: String] {
        guard let k = try? Curve25519.Signing.PrivateKey(rawRepresentation: seed) else { return [:] }
        var m = Data("chariot join v2".utf8)
        m.append(nonce)
        m.append(room)
        m.append(contentsOf: Array(role.utf8.prefix(1)))
        let sig = (try? k.signature(for: m)) ?? Data()
        return ["key": k.publicKey.rawRepresentation.hex, "sig": sig.hex]
    }
}

/// Where a link may meet its peer on the relay.
enum RelayPlace: Equatable {
    /// A fixed room (pairing, or a pair without a room key): anyone who knows its name may join it.
    case fixed(Data)
    /// A signed room, with the seed that signs the challenge to join it.
    case signed(seed: Data, room: Data)

    var room: Data {
        switch self {
        case .fixed(let r): return r
        case .signed(_, let r): return r
        }
    }
    var isSigned: Bool { if case .signed = self { return true } else { return false } }
}

/// What a link knows to find its peer: the fixed room, and the pair's room key once both hold it.
struct RelayRooms: Equatable {
    var legacy: Data
    var key: Data?
    /// They have met in a signed room: the fixed one is not tried again (it would show the pair's
    /// lasting name to the relay whenever the other is away).
    var verified = false

    /// The places to try now, in turn: today's signed room, the neighbouring day's near midnight,
    /// and the fixed room until the pair has met in a signed one. A relay without signed rooms
    /// (`signedOK` false) and a pair without a key use the fixed room alone.
    func candidates(now: UInt64, signedOK: Bool = true) -> [RelayPlace] {
        guard let key, key.count == 32, signedOK else { return [.fixed(legacy)] }
        let (epoch, off) = (now / SignedRooms.day, now % SignedRooms.day)
        var days = [epoch]
        if off < SignedRooms.skew, epoch > 0 { days.append(epoch - 1) }
        if off >= SignedRooms.day - SignedRooms.skew { days.append(epoch + 1) }
        var out = days.map { e -> RelayPlace in
            let s = SignedRooms.seed(key: key, epoch: e)
            return .signed(seed: s, room: SignedRooms.room(seed: s))
        }
        if !verified { out.append(.fixed(legacy)) }
        return out
    }

    /// The place for attempt `turn`, and how long to wait there alone before the next (nil: stay).
    /// `jitter` (0 to 10 s) keeps two ends that alternate from keeping in step.
    func place(now: UInt64, turn: Int, jitter: TimeInterval = 0, signedOK: Bool = true) -> (RelayPlace, TimeInterval?) {
        let c = candidates(now: now, signedOK: signedOK)
        let p = c[turn % c.count]
        if c.count > 1 { return (p, SignedRooms.dwell + jitter) }
        guard p.isSigned else { return (p, nil) }
        // Alone in today's room: until the neighbouring day is worth a try.
        return (p, TimeInterval(SignedRooms.day - SignedRooms.skew - now % SignedRooms.day))
    }
}
