import CryptoKit
import Foundation
import Network

/// The encrypted link with VioletOS, inside the Wi-Fi network and around SOCKS5. The phone's side is
/// targets/moto-g-pure/ip/relay_link.c, where the format is described.
///
/// It is Noise_NNpsk0_25519_ChaChaPoly_SHA256: both sides prove that they know the pairing code, and
/// fresh keys for every connection keep recorded traffic closed even if the code is found later.
struct RelayHandshake {
    static let version: UInt8 = 2
    static let magic = Array("VRLK".utf8)
    /// The version is part of what both sides sign, so nobody between them can lower it.
    static let prologue = Data("VioletRelay link 2".utf8)

    private var chain: Data
    private var hash: Data
    private var key: SymmetricKey?

    init(psk: Data, prologue: Data = RelayHandshake.prologue) {
        hash = Data(SHA256.hash(data: Data("Noise_NNpsk0_25519_ChaChaPoly_SHA256".utf8)))
        chain = hash
        mixHash(prologue)
        let keys = derive(psk, 3)
        chain = keys[0]
        mixHash(keys[1])
        key = SymmetricKey(data: keys[2])
    }

    private mutating func mixHash(_ data: Data) { hash = Data(SHA256.hash(data: hash + data)) }

    private func derive(_ input: Data, _ count: Int) -> [Data] {
        let out = HKDF<SHA256>.deriveKey(inputKeyMaterial: SymmetricKey(data: input), salt: chain, info: Data(), outputByteCount: 32 * count)
        let all = out.withUnsafeBytes { Data($0) }
        return (0..<count).map { all.subdata(in: 32 * $0..<32 * ($0 + 1)) }
    }

    private mutating func mixKey(_ data: Data) {
        let keys = derive(data, 2)
        chain = keys[0]
        key = SymmetricKey(data: keys[1])
    }

    /// Read VioletOS's first message. Nil when it was made with another code.
    /// Returns its payload, what to answer, and the keys of the two directions.
    mutating func answer(_ message: Data, ephemeral: Curve25519.KeyAgreement.PrivateKey = .init(),
                         payload: Data = Data()) -> (payload: Data, reply: Data, receive: RelayCipher, send: RelayCipher)? {
        guard message.count >= 48 else { return nil }
        let theirs = Data(message.prefix(32)), sealed = Data(message.dropFirst(32))
        mixHash(theirs)
        mixKey(theirs)
        guard var opener = key.map(RelayCipher.init(key:)), let got = opener.open(sealed, authenticating: hash) else { return nil }
        mixHash(sealed)

        let mine = ephemeral.publicKey.rawRepresentation
        mixHash(mine)
        mixKey(mine)
        guard let peer = try? Curve25519.KeyAgreement.PublicKey(rawRepresentation: theirs),
              let shared = try? ephemeral.sharedSecretFromKeyAgreement(with: peer) else { return nil }
        mixKey(shared.withUnsafeBytes { Data($0) })
        guard var sealer = key.map(RelayCipher.init(key:)), let tag = sealer.seal(payload, authenticating: hash) else { return nil }
        mixHash(tag)
        let keys = derive(Data(), 2)
        return (got, mine + tag, RelayCipher(key: SymmetricKey(data: keys[0])), RelayCipher(key: SymmetricKey(data: keys[1])))
    }
}

/// ChaCha20-Poly1305 with a counter for a nonce: a record that is dropped, repeated or moved does not open.
struct RelayCipher {
    static let tag = 16
    private let key: SymmetricKey
    private var count: UInt64 = 0

    init(key: SymmetricKey) { self.key = key }

    private mutating func nonce() -> ChaChaPoly.Nonce? {
        guard count < .max else { return nil }
        defer { count += 1 }
        return try? ChaChaPoly.Nonce(data: Data(count: 4) + withUnsafeBytes(of: count.littleEndian) { Data($0) })
    }

    mutating func seal(_ plain: Data, authenticating aad: Data = Data()) -> Data? {
        guard let nonce = nonce(), let box = try? ChaChaPoly.seal(plain, using: key, nonce: nonce, authenticating: aad) else { return nil }
        return box.ciphertext + box.tag
    }

    mutating func open(_ sealed: Data, authenticating aad: Data = Data()) -> Data? {
        guard sealed.count >= Self.tag, let nonce = nonce(),
              let box = try? ChaChaPoly.SealedBox(nonce: nonce, ciphertext: sealed.dropLast(Self.tag), tag: sealed.suffix(Self.tag)) else { return nil }
        return try? ChaChaPoly.open(box, using: key, authenticating: aad)
    }
}

/// VioletOS's connection, decrypted. All of it runs on the relay's queue.
final class LinkStream: ClientStream {
    /// The most plaintext in a record (relay_link.h RELAY_RECORD).
    static let record = 4096

    private let connection: NWConnection
    private let psk: Data
    private var queue: DispatchQueue?
    private var receiving: RelayCipher?
    private var sending: RelayCipher?
    private var wire = Data()       // as it came
    private var plain = Data()      // opened, not yet read
    private var ended = false       // VioletOS said that it sends no more
    private var refusing = false

    init(_ connection: NWConnection, psk: Data) {
        self.connection = connection
        self.psk = psk
    }

    func open(queue: DispatchQueue, closed: @escaping (String?) -> Void, ready: @escaping (ClientProblem?) -> Void) {
        self.queue = queue
        connection.stateUpdateHandler = { state in
            if case .failed(let error) = state { closed("client failed: \(error)") }
            if case .cancelled = state { closed(nil) }
        }
        connection.start(queue: queue)
        // One byte first: a VioletOS from before the link says SOCKS5's three and waits.
        take(1) { [weak self] first in
            guard let self else { return }
            guard let first else { return ready(.cut) }
            if first[0] == 0x05 {
                self.refuse([0x05, 0xFF])
                return ready(.oldPhone)
            }
            self.take(RelayHandshake.magic.count) { head in
                guard let head, first + head.dropLast() == Data(RelayHandshake.magic) else { return ready(.cut) }
                let version = head[head.endIndex - 1]
                guard version == RelayHandshake.version else {
                    self.refuse(self.status(2))
                    return ready(version < RelayHandshake.version ? .oldPhone : .oldApp)
                }
                self.take(48) { message in
                    guard let message else { return ready(.cut) }
                    var handshake = RelayHandshake(psk: self.psk)
                    guard let done = handshake.answer(message) else {
                        self.refuse(self.status(1))
                        return ready(.wrongCode)
                    }
                    self.receiving = done.receive
                    self.sending = done.send
                    self.connection.send(content: Data(self.status(0)) + done.reply, completion: .contentProcessed { _ in })
                    // The first message can be a recording. VioletOS is there once a record opens.
                    self.fill { error in ready(error == nil && !self.plain.isEmpty ? nil : .cut) }
                }
            }
        }
    }

    private func status(_ code: UInt8) -> [UInt8] { RelayHandshake.magic + [RelayHandshake.version, code] }

    /// Say why, and leave time for it to arrive: a connection closed with bytes unread is reset.
    private func refuse(_ bytes: [UInt8]) {
        refusing = true
        connection.send(content: Data(bytes), isComplete: true, completion: .contentProcessed { _ in })
        queue?.asyncAfter(deadline: .now() + 1) { [connection] in connection.cancel() }
    }

    /// Handshake bytes as they came. Nil when the connection ended first.
    private func take(_ count: Int, _ then: @escaping (Data?) -> Void) {
        if wire.count >= count {
            let out = Data(wire.prefix(count))
            wire = Data(wire.dropFirst(count))
            return then(out)
        }
        connection.receive(minimumIncompleteLength: 1, maximumLength: 64 * 1024) { [weak self] data, _, complete, error in
            guard let self else { return }
            if let data { self.wire += data }
            if (complete || error != nil) && self.wire.count < count { return then(nil) }
            self.take(count, then)
        }
    }

    /// Open the records that came until there is something to read, or no more will come.
    private func fill(_ then: @escaping (String?) -> Void) {
        var at = wire.startIndex
        while !ended, wire.endIndex - at >= 2 {
            let size = Int(wire[at]) << 8 | Int(wire[at + 1])
            guard size >= RelayCipher.tag, size <= Self.record + RelayCipher.tag else { return then("a record of \(size) bytes") }
            guard wire.endIndex - at - 2 >= size else { break }
            guard let opened = receiving?.open(Data(wire[at + 2..<at + 2 + size])) else { return then("a record did not open") }
            at += 2 + size
            // An empty record is the end. A connection that only closes may have been cut.
            if opened.isEmpty { ended = true } else { plain += opened }
        }
        wire = Data(wire[at...])
        if !plain.isEmpty || ended { return then(nil) }
        connection.receive(minimumIncompleteLength: 1, maximumLength: 64 * 1024) { [weak self] data, _, complete, error in
            guard let self else { return }
            if let data, !data.isEmpty {
                self.wire += data
                return self.fill(then)
            }
            if let error { return then("\(error)") }
            if complete { return then("cut off") }
            self.fill(then)
        }
    }

    func receive(atLeast: Int, atMost: Int, _ then: @escaping (Data?, Bool, String?) -> Void) {
        if plain.count >= atLeast || ended {
            let out = Data(plain.prefix(atMost))
            plain = Data(plain.dropFirst(atMost))
            return then(out.isEmpty ? nil : out, ended && plain.isEmpty, nil)
        }
        let had = plain
        plain = Data()
        fill { [weak self] error in
            guard let self else { return }
            self.plain = had + self.plain
            if let error { return then(nil, false, error) }
            self.receive(atLeast: atLeast, atMost: atMost, then)
        }
    }

    private func sealed(_ data: Data) -> Data? {
        guard let record = sending?.seal(data) else { return nil }
        return Data([UInt8(record.count >> 8), UInt8(record.count & 0xFF)]) + record
    }

    func send(_ data: Data, _ then: @escaping (String?) -> Void) {
        var out = Data(), at = data.startIndex
        while at < data.endIndex {
            let end = min(at + Self.record, data.endIndex)
            guard let record = sealed(Data(data[at..<end])) else { return then("cannot encrypt") }
            out += record
            at = end
        }
        connection.send(content: out, completion: .contentProcessed { error in then(error.map { "\($0)" }) })
    }

    func finish() {
        guard let end = sealed(Data()) else { return }
        connection.send(content: end, contentContext: .finalMessage, isComplete: true, completion: .contentProcessed { _ in })
    }

    func cancel() {
        connection.stateUpdateHandler = nil
        if !refusing { connection.cancel() }
    }
}
