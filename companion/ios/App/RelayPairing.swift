import CryptoKit
import Foundation

/// What VioletOS's pairing code gives. The phone derives the same keys in
/// targets/moto-g-pure/ip/relay_link.c, and the Mac's moto-relay in Python.
///
/// The first four characters name the Wi-Fi network; the other 16 are 80 secret bits.
struct RelayPairing: Equatable {
    static let alphabet = "0123456789ABCDEFGHJKMNPQRSTVWXYZ"
    static let length = 20
    static let ssidPrefix = "VioletRelay-"
    /// VioletOS hosted an open network with this name, and showed 12 characters, until Violet Relay 2.0.
    /// This app never joins one.
    static let openPrefix = "VioletRelayOpen-"

    let code: String

    enum Entry: Equatable {
        case pairing(RelayPairing)
        /// A code of the open network's time: VioletOS has to be updated.
        case outdated
        case invalid
    }

    static let outdated = "This code is from an older VioletOS, whose Phone Internet network was not encrypted. Update VioletOS, then enter the new code it shows."

    /// Spaces, dashes and case do not matter, nor does O for 0, or I and L for 1.
    static func read(_ text: String) -> Entry {
        let typed = text.uppercased().filter { !$0.isWhitespace && $0 != "-" }
        if typed.count == 12, typed.allSatisfy({ "0123456789ABCDEF".contains($0) }) { return .outdated }
        let code = String(typed.map { $0 == "O" ? "0" : $0 == "I" || $0 == "L" ? "1" : $0 })
        guard code.count == length, code.allSatisfy({ alphabet.contains($0) }) else { return .invalid }
        return .pairing(RelayPairing(code: code))
    }

    /// The code as VioletOS shows it, in groups of four.
    var grouped: String {
        stride(from: 0, to: code.count, by: 4).map { String(code.dropFirst($0).prefix(4)) }.joined(separator: " ")
    }

    var ssid: String { Self.ssidPrefix + code.prefix(4) }

    static func isVioletNetwork(_ ssid: String) -> Bool {
        guard ssid.hasPrefix(ssidPrefix) else { return false }
        let tag = ssid.dropFirst(ssidPrefix.count)
        return tag.count == 4 && tag.allSatisfy { alphabet.contains($0) }
    }

    private func derive(_ use: String) -> [UInt8] {
        let root = HMAC<SHA256>.authenticationCode(for: Data(code.utf8), using: SymmetricKey(data: Data("VioletOS Phone Internet 2".utf8)))
        return Array(HMAC<SHA256>.authenticationCode(for: Data(use.utf8), using: SymmetricKey(data: Data(root))))
    }

    /// The network's WPA2 password. The code cannot be found from it, so an iPhone that
    /// shares its Wi-Fi passwords shares nothing else.
    var passphrase: String {
        let bits = derive("wifi"), signs = Array(Self.alphabet)
        return String((0..<16).map { i in
            let at = i * 5
            let pair = Int(bits[at / 8]) << 8 | Int(bits[at / 8 + 1])
            return signs[pair >> (11 - at % 8) & 31]
        })
    }

    /// The key of the encrypted link (RelayLink.swift).
    var linkKey: Data { Data(derive("link")) }
}
