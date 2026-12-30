enum RelayWiFiStatus: Equatable {
    case connected
    case awaitingAddress
    case waitingForNetwork
    /// A network with VioletOS's name but no password: someone else's.
    case unencrypted

    static let violetLease = "192.168.77.2"

    static func observed(targetSSID: String, currentSSID: String?, unencrypted: Bool = false, wifiIPv4: [String]) -> Self {
        if let currentSSID, currentSSID != targetSSID { return .waitingForNetwork }
        if unencrypted { return .unencrypted }
        if wifiIPv4.contains(violetLease) { return .connected }
        return currentSSID == targetSSID ? .awaitingAddress : .waitingForNetwork
    }
}
