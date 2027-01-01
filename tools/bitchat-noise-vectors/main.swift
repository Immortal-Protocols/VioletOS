import Foundation
import CryptoKit
// Golden vectors for VioletOS's Noise XX (apps/open/bitchat/src/noise.rs), made by bitchat iOS's
// own NoiseProtocol.swift: fixed static and ephemeral keys, the three handshake messages, then
// transport messages each way with the 4-byte nonce prefix the apps put on the wire.
func hex(_ d: Data) -> String { d.map { String(format: "%02x", $0) }.joined() }
func key(_ b: UInt8) -> Curve25519.KeyAgreement.PrivateKey { try! .init(rawRepresentation: Data(repeating: b, count: 32)) }
let kc = Keychain()
let i = NoiseHandshakeState(role: .initiator, pattern: .XX, keychain: kc, localStaticKey: key(0x11), predeterminedEphemeralKey: key(0x22))
let r = NoiseHandshakeState(role: .responder, pattern: .XX, keychain: kc, localStaticKey: key(0x33), predeterminedEphemeralKey: key(0x44))
let m1 = try! i.writeMessage(); _ = try! r.readMessage(m1)
let m2 = try! r.writeMessage(); _ = try! i.readMessage(m2)
let m3 = try! i.writeMessage(); _ = try! r.readMessage(m3)
let (isend, irecv, ih) = try! i.getTransportCiphers(useExtractedNonce: true)
let (rsend, rrecv, _) = try! r.getTransportCiphers(useExtractedNonce: true)
print("initiator_static_public", hex(key(0x11).publicKey.rawRepresentation))
print("responder_static_public", hex(key(0x33).publicKey.rawRepresentation))
print("msg1", hex(m1)); print("msg2", hex(m2)); print("msg3", hex(m3)); print("handshake_hash", hex(ih))
let pm = Data([0x01]) + Data(hex: "000c6d73672d7665632d30303031011268656c6c6f2066726f6d2062697463686174")
let t1 = try! isend.encrypt(plaintext: pm); print("i_to_r_0", hex(t1))
let t2 = try! isend.encrypt(plaintext: Data("second".utf8)); print("i_to_r_1", hex(t2))
let back = try! rsend.encrypt(plaintext: Data([0x03]) + Data("msg-vec-0001".utf8)); print("r_to_i_0", hex(back))
precondition(try! rrecv.decrypt(ciphertext: t2) == Data("second".utf8)) // out of order, then
precondition(try! rrecv.decrypt(ciphertext: t1) == pm)
precondition((try? rrecv.decrypt(ciphertext: t1)) == nil, "a replay is refused")
precondition(try! irecv.decrypt(ciphertext: back).first == 0x03)
extension Data { init(hex: String) { var d = Data(); var s = Substring(hex); while !s.isEmpty { d.append(UInt8(s.prefix(2), radix: 16)!); s = s.dropFirst(2) }; self = d } }
