import CryptoKit
import XCTest
@testable import VioletRelay

final class RelayLinkTests: XCTestCase {
    private func hex(_ s: String) -> Data {
        var out = Data(), rest = Substring(s)
        while !rest.isEmpty { out.append(UInt8(rest.prefix(2), radix: 16)!); rest = rest.dropFirst(2) }
        return out
    }

    /// Cacophony's published vector for Noise_NNpsk0_25519_ChaChaPoly_SHA256. targets/moto-g-pure/ip/test/test_relay_link.c
    /// runs it for the phone's side.
    func testPublishedVector() throws {
        var handshake = RelayHandshake(psk: hex("54686973206973206d7920417573747269616e20706572737065637469766521"),
                                       prologue: hex("4a6f686e2047616c74"))
        let ephemeral = try Curve25519.KeyAgreement.PrivateKey(rawRepresentation: hex("bbdb4cdbd309f1a1f2e1456967fe288cadd6f712d65dc7b7793d5e63da6b375b"))
        var done = try XCTUnwrap(handshake.answer(
            hex("ca35def5ae56cec33dc2036731ab14896bc4c75dbb07a61f879f8e3afa4c794479b962b8aff8485742ac32f905ba45369e2465fb59e138a93d67a0d1266b6a54"),
            ephemeral: ephemeral, payload: hex("4d757272617920526f746862617264")))
        XCTAssertEqual(done.payload, hex("4c756477696720766f6e204d69736573"))
        XCTAssertEqual(done.reply, hex("95ebc60d2b1fa672c1f46a8aa265ef51bfe38e7ccb39ec5be34069f144808843d6062704d5a9c422a8e834423f8c1feada7e8d0d910a1a2cd030fb584221e3"))
        XCTAssertEqual(done.receive.open(hex("e632c3763d7669067383433197a3baddf146e9e70ad4b4e9e59e0f")), hex("462e20412e20486179656b"))
        XCTAssertEqual(done.send.seal(hex("4361726c204d656e676572")), hex("64c6bee32ea91c8474bb4c21d7a700109ad45af77b29764ba5eb1e"))
    }

    /// The same value as tests/integration/scenarios/phone_internet.rs.
    func testTheKeyMatchesThePhone() {
        XCTAssertEqual(RelayPairing(code: "3FA94C0B17DEHJKMNPQR").linkKey,
                       hex("d7d410480537fbddb3b0a832f13e13411941b0fa48c938a2b018f890a02ae852"))
    }

    func testARecordOpensOnceAndInItsPlace() {
        let key = SymmetricKey(size: .bits256)
        var sealer = RelayCipher(key: key)
        let records = (0..<3).map { sealer.seal(Data([UInt8($0)]))! }
        var opener = RelayCipher(key: key)
        XCTAssertEqual(opener.open(records[0]), Data([0]))
        XCTAssertNil(opener.open(records[0]), "repeated")
        opener = RelayCipher(key: key)
        XCTAssertNil(opener.open(records[1]), "out of its place")
        opener = RelayCipher(key: key)
        var changed = records[0]
        changed[changed.startIndex] ^= 1
        XCTAssertNil(opener.open(changed))
    }

    func testEveryWayToBeOutOfDateSaysWhatToUpdate() {
        XCTAssertTrue(ClientProblem.oldPhone.message.contains("Update VioletOS"))
        XCTAssertTrue(ClientProblem.oldApp.message.contains("Update Violet Relay"))
    }
}
