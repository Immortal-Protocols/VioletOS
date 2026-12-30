import XCTest
@testable import VioletRelay

final class RelayWiFiStatusTests: XCTestCase {
    private let violetSSID = "VioletRelay-ABCD"

    func testMatchingVioletNetworkWaitsForItsAddress() {
        XCTAssertEqual(RelayWiFiStatus.observed(
            targetSSID: violetSSID, currentSSID: violetSSID,
            wifiIPv4: ["169.254.11.24"]
        ), .awaitingAddress)
        XCTAssertEqual(RelayWiFiStatus.observed(
            targetSSID: violetSSID, currentSSID: violetSSID,
            wifiIPv4: ["192.168.77.2"]
        ), .connected)
    }

    func testLateLeaseConfirmsConnectionWithSSIDUnavailable() {
        XCTAssertEqual(RelayWiFiStatus.observed(
            targetSSID: violetSSID, currentSSID: nil, wifiIPv4: []
        ), .waitingForNetwork)
        XCTAssertEqual(RelayWiFiStatus.observed(
            targetSSID: violetSSID, currentSSID: nil,
            wifiIPv4: ["192.168.77.2"]
        ), .connected)
    }

    func testDifferentSSIDWithSameAddressIsNotThePairedNetwork() {
        XCTAssertEqual(RelayWiFiStatus.observed(
            targetSSID: violetSSID, currentSSID: "VioletRelay-1234",
            wifiIPv4: ["192.168.77.2"]
        ), .waitingForNetwork)
    }

    func testANetworkWithoutAPasswordIsNeverTheVioletOne() {
        XCTAssertEqual(RelayWiFiStatus.observed(
            targetSSID: violetSSID, currentSSID: violetSSID, unencrypted: true, wifiIPv4: ["192.168.77.2"]
        ), .unencrypted)
    }
}
