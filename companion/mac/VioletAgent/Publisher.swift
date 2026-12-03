// The public app URL can go to the builder. All credentials stay in this process.
import Foundation
import Security
import CryptoKit

struct PublisherFailure: LocalizedError {
    let message: String
    init(_ message: String) { self.message = message }
    var errorDescription: String? { message }
}

private final class PublisherRedirects: NSObject, URLSessionTaskDelegate {
    func urlSession(_ session: URLSession, task: URLSessionTask,
                    willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest,
                    completionHandler: @escaping (URLRequest?) -> Void) { completionHandler(nil) }
}

struct PublisherState: Codable {
    var workspace = ""
    var grant = ""
    var revisions: [String: Int] = [:]
    var pendingCodeHash: String?
    var pendingRevision: Int?
    var requestID: String?
}

enum PublisherKeychain {
    static func item(_ owner: String) -> [String: Any] {
        [kSecClass as String: kSecClassGenericPassword,
         kSecAttrService as String: "com.immortal.violet.publisher.v1",
         kSecAttrAccount as String: owner]
    }
    static func load(_ owner: String) throws -> PublisherState {
        var query = item(owner)
        query[kSecReturnData as String] = true
        var result: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &result)
        if status == errSecItemNotFound { return PublisherState() }
        guard status == errSecSuccess, let data = result as? Data else {
            throw PublisherFailure("Unlock the login Keychain to use publishing.")
        }
        return try JSONDecoder().decode(PublisherState.self, from: data)
    }
    static func save(_ state: PublisherState, _ owner: String) throws {
        let data = try JSONEncoder().encode(state)
        let attrs = [kSecValueData as String: data]
        let query = item(owner)
        var status = SecItemUpdate(query as CFDictionary, attrs as CFDictionary)
        if status == errSecItemNotFound {
            var insert = query
            insert[kSecValueData as String] = data
            insert[kSecAttrAccessible as String] = kSecAttrAccessibleWhenUnlockedThisDeviceOnly
            status = SecItemAdd(insert as CFDictionary, nil)
        }
        guard status == errSecSuccess else { throw PublisherFailure("Could not save the publishing link in Keychain.") }
    }
}

actor Publisher {
    static let shared = Publisher()
    static let issuer = "https://app.chariots.sh"
    static let edge = "https://publish.apps.chariots.sh"
    private let session: URLSession
    private let loginFile: URL
    private let load: (String) throws -> PublisherState
    private let save: (PublisherState, String) throws -> Void

    init(session: URLSession? = nil, loginFile: URL = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".chariot/config.json"),
         load: @escaping (String) throws -> PublisherState = PublisherKeychain.load,
         save: @escaping (PublisherState, String) throws -> Void = PublisherKeychain.save) {
        self.session = session ?? URLSession(configuration: .ephemeral, delegate: PublisherRedirects(), delegateQueue: nil)
        self.loginFile = loginFile
        self.load = load
        self.save = save
    }
    private var busy = false

    private func begin() throws {
        guard !busy else { throw PublisherFailure("Another publishing operation is in progress.") }
        busy = true
    }
    private func post(_ url: String, _ body: [String: Any], bearer: String, grant: String? = nil) async throws -> [String: Any] {
        var request = URLRequest(url: URL(string: url)!)
        request.httpMethod = "POST"
        request.timeoutInterval = 30
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.setValue("Bearer " + bearer, forHTTPHeaderField: "Authorization")
        request.setValue(grant, forHTTPHeaderField: "X-Chariot-Companion")
        request.httpBody = try JSONSerialization.data(withJSONObject: body)
        let (data, response) = try await session.data(for: request)
        let status = (response as? HTTPURLResponse)?.statusCode ?? 0
        guard (200..<300).contains(status) else {
            throw HTTPFailure(status: status)
        }
        guard let fields = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw PublisherFailure("Unexpected Chariot response.")
        }
        return fields
    }
    struct HTTPFailure: LocalizedError {
        let status: Int
        var errorDescription: String? {
            switch status {
            case 401, 403: return "Chariot denied access. Check the signed-in account and companion link."
            case 409: return "The revision changed. Confirm the current revision before retrying."
            case 429: return "The Chariot allowance or rate limit was reached."
            default: return "Chariot returned HTTP \(status)."
            }
        }
    }
    private func identity() async throws -> (owner: String, token: String) {
        guard let data = try? Data(contentsOf: loginFile),
              let config = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              let login = config["token"] as? String, !login.isEmpty,
              [nil, "", Self.issuer].contains(config["api_url"] as? String) else {
            throw PublisherFailure("Sign in to the production Chariot account in Settings.")
        }
        let reply = try await post(Self.issuer + "/v1/publishing/token", [:], bearer: login)
        // The issuer authenticates this response over TLS. The subject selects a local Keychain item.
        guard let token = reply["access_token"] as? String else { throw PublisherFailure("Missing publisher token.") }
        let parts = token.split(separator: ".")
        guard parts.count == 3 else { throw PublisherFailure("Malformed publisher token.") }
        var b64 = String(parts[1]).replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/")
        b64 += String(repeating: "=", count: (4 - b64.count % 4) % 4)
        guard let payload = Data(base64Encoded: b64),
              let claims = try JSONSerialization.jsonObject(with: payload) as? [String: Any],
              let subject = claims["sub"] as? String, !subject.isEmpty else { throw PublisherFailure("Missing publisher identity.") }
        return (subject, token)
    }

    static func validCode(_ code: String) -> Bool {
        code.utf8.count == 65 && code.range(of: #"^[0-9a-f]{32}\.[0-9a-f]{32}$"#, options: .regularExpression) != nil
    }

    func link(code: String, firstPairing: Bool = false) async throws {
        try begin()
        defer { busy = false }
        guard Self.validCode(code) else {
            throw PublisherFailure("Enter the complete code printed with the phone.")
        }
        let (owner, bearer) = try await identity()
        var state = try load(owner)
        let fingerprint = Data(SHA256.hash(data: Data(code.utf8))).base64EncodedString()
        if state.pendingCodeHash != fingerprint || state.requestID == nil {
            let reply = try await post(Self.edge + "/companion/revision", ["code": code], bearer: bearer)
            guard let revision = reply["revision"] as? Int else { throw PublisherFailure("Missing companion revision.") }
            if firstPairing && revision != 0 {
                throw PublisherFailure("Publishing was previously linked. Choose Link with paired phone to replace the active link.")
            }
            state.pendingCodeHash = fingerprint
            state.pendingRevision = revision
            state.requestID = UUID().uuidString.replacingOccurrences(of: "-", with: "").lowercased()
            try save(state, owner)
        }
        guard let id = state.requestID, let revision = state.pendingRevision else { throw PublisherFailure("Invalid pending link.") }
        let reply: [String: Any]
        do {
            reply = try await post(Self.edge + "/companion/link", ["code": code, "revision": revision, "request_id": id], bearer: bearer)
        } catch let failure as HTTPFailure where failure.status == 409 {
            state.requestID = nil
            try save(state, owner)
            throw failure
        }
        guard let workspace = reply["workspace"] as? String, workspace == String(code.prefix(32)),
              let grant = reply["publishing_token"] as? String, !grant.isEmpty else { throw PublisherFailure("Invalid companion grant.") }
        if state.workspace != workspace { state.revisions = [:] }
        state.workspace = workspace
        state.grant = grant
        state.pendingCodeHash = nil
        state.requestID = nil
        state.pendingRevision = nil
        try save(state, owner)
    }

    func publish(key: String, source: String?, revision: Int? = nil) async throws -> (url: String, revision: Int) {
        try begin()
        defer { busy = false }
        let (owner, bearer) = try await identity()
        var state = try load(owner)
        guard !state.grant.isEmpty else { throw PublisherFailure("Link this Mac in Chariot publishing settings.") }
        let body: [String: Any] = ["workspace": state.workspace, "app_key": key,
                                   "source": source as Any? ?? NSNull(), "revision": revision ?? state.revisions[key] ?? 0]
        let result = try await post(Self.edge + "/workspace/publish", body, bearer: bearer, grant: state.grant)
        guard let url = result["url"] as? String, let label = result["app"] as? String,
              label.range(of: "^a[0-9a-f]{40}$", options: .regularExpression) != nil,
              url == "https://" + label + ".apps.chariots.sh", let next = result["revision"] as? Int else {
            throw PublisherFailure("Invalid published app URL or revision.")
        }
        state.revisions[key] = next
        try save(state, owner)
        return (url, next)
    }

    func usage() async throws -> String {
        let (owner, bearer) = try await identity()
        let state = try load(owner)
        guard !state.grant.isEmpty else { throw PublisherFailure("Link this Mac first.") }
        let reply = try await post(Self.edge + "/workspace/usage", ["workspace": state.workspace], bearer: bearer, grant: state.grant)
        guard let capacity = reply["capacity"] as? [String: [String: Any]], let period = reply["period"] as? String else {
            throw PublisherFailure("Missing workspace usage.")
        }
        var lines = ["Usage for " + period]
        for (key, title) in [("requests","App requests"), ("publishes","Publishes"), ("reads","Record reads"), ("mutations","Record writes"),
                             ("logical_bytes","Database bytes"), ("file_bytes","File bytes"), ("puts","File uploads"), ("gets","File downloads")] {
            guard let meter = capacity[key], let used = meter["used"] as? Int, let limit = meter["limit"] as? Int else { continue }
            lines.append("\(title): \(used.formatted()) / \(limit.formatted())" + (meter["warning"] as? Bool == true ? " (80% or more used)" : ""))
        }
        return lines.joined(separator: "\n")
    }
}
