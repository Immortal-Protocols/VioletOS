enum RelayWiFiStatus: Equatable {
    case connected
    case awaitingAddress
    case waitingForNetwork
    /// A network with VioletOS's name but no password: someone else's.
    case unencrypted

    /// The address VioletOS leases this iPhone, on the iPhone's Wi-Fi.
    static let violetLease = "192.168.77.2"
    static let wifi = "en0"

    /// Where the relay may listen: only at VioletOS's lease, and not while the Wi-Fi is known to be another network.
    var reach: RelayReach? {
        self == .connected ? RelayReach(address: Self.violetLease, interface: Self.wifi) : nil
    }

    static func observed(targetSSID: String, currentSSID: String?, unencrypted: Bool = false, wifiIPv4: [String]) -> Self {
        if let currentSSID, currentSSID != targetSSID { return .waitingForNetwork }
        if unencrypted { return .unencrypted }
        if wifiIPv4.contains(violetLease) { return .connected }
        return currentSSID == targetSSID ? .awaitingAddress : .waitingForNetwork
    }
}
