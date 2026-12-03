// The Mac's identity and the phones it is paired with, kept in the login
// Keychain so a restart (or a move to another network) needs no new scan.
import CryptoKit
import Foundation
import Security

struct PairedPhone: Codable, Equatable {
    var key: String      // the phone's Ed25519 public key, hex
    var name: String
    var relay: String
}

struct Saved: Codable {
    var seed: String     // the Mac's Ed25519 seed, hex
    var phones: [PairedPhone]
    var name: String?    // what the user calls the agent; "Violet" when unset
    var voice: String?   // the RoseOS (Phonon) voice
    var backend: String? // "rose" (default) or "bro" (pixel-voice)
    var useCodexStack: Bool?
    var phonesWithFirstApp: Set<String>?
}

enum Store {
    private static let service = "com.immortal.violet.agent"
    /// VIOLET_AGENT_PROFILE keeps a separate identity and pairing (the QEMU test uses "test").
    private static var profileAccount: String {
        let p = ProcessInfo.processInfo.environment["VIOLET_AGENT_PROFILE"] ?? ""
        return p.isEmpty ? "identity" : "identity-\(p)"
    }

    // The login keychain uses legacy access controls. Disable their prompts
    // before any companion keychain access, including the Shield signer.
    private static let noninteractive = SecKeychainSetUserInteractionAllowed(false) == errSecSuccess
    private static var selectionKey: String { "pairing-account." + profileAccount }
    private static var account: String { UserDefaults.standard.string(forKey: selectionKey) ?? profileAccount }
    static private(set) var initial = load()

    static func createReplacement(_ saved: Saved) -> OSStatus {
        guard noninteractive else { return errSecInteractionNotAllowed }
        let replacement = profileAccount + "-" + UUID().uuidString
        let status = add(saved, account: replacement)
        if status == errSecSuccess {
            UserDefaults.standard.set(replacement, forKey: selectionKey)
            initial = saved
        }
        return status
    }

    private static var item: [String: Any] {
        [kSecClass as String: kSecClassGenericPassword,
         kSecAttrService as String: service,
         kSecAttrAccount as String: account]
    }

    private static func load() -> Saved? {
        guard noninteractive else { return nil }
        var query = item
        query[kSecReturnData as String] = true
        var out: AnyObject?
        let status = SecItemCopyMatching(query as CFDictionary, &out)
        if status == errSecItemNotFound {
            let fresh = Saved(seed: Curve25519.Signing.PrivateKey().rawRepresentation.hex, phones: [])
            // Add only. A concurrent launch may already have created the item.
            let added = add(fresh)
            if added == errSecSuccess { return fresh }
            guard added == errSecDuplicateItem,
                  SecItemCopyMatching(query as CFDictionary, &out) == errSecSuccess else { return nil }
        } else if status != errSecSuccess {
            return nil
        }
        guard let data = out as? Data, var saved = try? JSONDecoder().decode(Saved.self, from: data) else {
            return nil
        }
        let legacy = "https://agent-2af29451c05342fcbb9db79b4df48ce1.apps.chariots.sh"
        let migrated = saved.phones.indices.filter { saved.phones[$0].relay == legacy }
        for index in migrated {
            saved.phones[index].relay = AgentModel.productionRelay
        }
        if !migrated.isEmpty { update(saved) }
        return saved
    }

    static func save(_ saved: Saved) {
        guard initial != nil else { return }
        if update(saved) == errSecItemNotFound { add(saved) }
    }

    @discardableResult
    private static func update(_ saved: Saved) -> OSStatus {
        guard let data = try? JSONEncoder().encode(saved) else { return errSecParam }
        let values = [kSecValueData as String: data]
        return SecItemUpdate(item as CFDictionary, values as CFDictionary)
    }

    @discardableResult
    private static func add(_ saved: Saved, account: String = account) -> OSStatus {
        guard let data = try? JSONEncoder().encode(saved) else { return errSecParam }
        var attributes = item
        attributes[kSecAttrAccount as String] = account
        attributes[kSecValueData as String] = data
        attributes[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlock
        attributes[kSecAttrLabel as String] = "Violet Agent pairing keys"
        return SecItemAdd(attributes as CFDictionary, nil)
    }

    static func identity(_ s: Saved) -> Curve25519.Signing.PrivateKey {
        (Data(hex: s.seed)).flatMap { try? Curve25519.Signing.PrivateKey(rawRepresentation: $0) } ?? Curve25519.Signing.PrivateKey()
    }
}
