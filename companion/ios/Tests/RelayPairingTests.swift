import XCTest
@testable import VioletRelay

final class RelayPairingTests: XCTestCase {
    private let code = "3FA94C0B17DEHJKMNPQR"

    /// The same values as tests/integration/scenarios/phone_internet.rs.
    func testKeysMatchThePhone() {
        let pairing = RelayPairing(code: code)
        XCTAssertEqual(pairing.ssid, "VioletRelay-3FA9")
        XCTAssertEqual(pairing.passphrase, "EKA2EDRMYNMAAWH0")
    }

    func testACodeIsReadAsItIsTyped() {
        let pairing = RelayPairing(code: code)
        XCTAssertEqual(pairing.grouped, "3FA9 4C0B 17DE HJKM NPQR")
        for typed in [code, pairing.grouped, "3fa9-4cob-i7de-hjkm-npqr", "3FA9 4C0B L7DE HJKM NPQR\n"] {
            XCTAssertEqual(RelayPairing.read(typed), .pairing(pairing), typed)
        }
        for typed in ["", "3FA9", code + "0", String(code.dropLast()), "3FA94C0B17DEHJKMNPQU"] {
            XCTAssertEqual(RelayPairing.read(typed), .invalid, typed)
        }
    }

    /// A phone that was not updated shows 12 characters. They are never a pairing.
    func testAnOldCodeAsksForAnUpdate() {
        XCTAssertEqual(RelayPairing.read("3FA9 4C0B 17DE"), .outdated)
        XCTAssertTrue(RelayPairing.outdated.contains("Update VioletOS"))
    }

    func testOnlyTheEncryptedNetworkIsVioletOSs() {
        XCTAssertTrue(RelayPairing.isVioletNetwork("VioletRelay-3FA9"))
        for ssid in ["VioletRelayOpen-3FA9", "VioletRelay-", "VioletRelay-3FA94", "VioletRelay-3FAU", "3FA9"] {
            XCTAssertFalse(RelayPairing.isVioletNetwork(ssid), ssid)
        }
    }

    func testAnOldPairingIsDroppedAndAsksForANewOne() {
        let d = UserDefaults.standard
        defer { d.removeObject(forKey: "pairAgain") }
        d.removeObject(forKey: "pairAgain")
        RelayConfig.dropOpenPairing()
        XCTAssertFalse(RelayConfig.pairAgain)
        d.set("3FA94C0B17DE", forKey: "pairingCode")
        d.set("violet-dev", forKey: "pairingSecret")
        RelayConfig.dropOpenPairing()
        XCTAssertTrue(RelayConfig.pairAgain)
        XCTAssertNil(d.string(forKey: "pairingCode"))
        XCTAssertNil(d.string(forKey: "pairingSecret"))
    }
}
