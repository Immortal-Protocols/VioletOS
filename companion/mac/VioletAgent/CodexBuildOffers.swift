import Foundation

struct CodexBuildOffers: Codable {
    static let buildDelay: TimeInterval = 30
    private static let cooldown: TimeInterval = 7 * 24 * 60 * 60
    private var initialOffers = 0
    private var lastOffer: Date?

    mutating func recordOffer(at now: Date) -> Bool {
        if initialOffers >= 3, let lastOffer,
           now.timeIntervalSince(lastOffer) < Self.cooldown {
            return false
        }
        initialOffers = min(initialOffers + 1, 3)
        lastOffer = now
        return true
    }
}
