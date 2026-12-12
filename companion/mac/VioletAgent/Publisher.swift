import Foundation
import CryptoKit

struct PublisherFailure: LocalizedError {
    let message: String
    let authorizationDenied: Bool
    init(_ message: String, authorizationDenied: Bool = false) {
        self.message = message
        self.authorizationDenied = authorizationDenied
    }
    var errorDescription: String? { message }
}

private struct PublisherRevisionConflict: Error {
    let currentRevision: Int?
    let detail: String?
}

private final class PublisherRedirects: NSObject, URLSessionTaskDelegate {
    func urlSession(_ session: URLSession, task: URLSessionTask,
                    willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest,
                    completionHandler: @escaping (URLRequest?) -> Void) { completionHandler(nil) }
}

/// The only publishing authority is a fresh response over the authenticated phone link.
@MainActor
final class Publisher {
    private struct Connection: Equatable {
        let peer: String
        let workspace: String
        let generation: UUID
    }
    private var connection: Connection?
    private var pending: (id: String, reply: CheckedContinuation<String, Error>)?
    private static var busy = false
    private static var waiters: [CheckedContinuation<Void, Never>] = []
    var allowsPublishing: () -> Bool = { true }

    private static func acquire() async {
        if busy {
            await withCheckedContinuation { waiters.append($0) }
        } else {
            busy = true
        }
    }

    private static func release() {
        if waiters.isEmpty { busy = false }
        else { waiters.removeFirst().resume() }
    }
    private let edge: URL
    private let appsDomain: String
    private let defaults: UserDefaults
    private let session: URLSession
    var send: (([String: Any]) -> Void)?
    var connectionID: UUID? { connection?.generation }

    init(edge: URL = URL(string: "https://publish.apps.chariots.sh")!, appsDomain: String = "apps.chariots.sh",
         defaults: UserDefaults = AgentIsolation.defaults, session: URLSession? = nil) {
        self.edge = edge
        self.appsDomain = appsDomain
        self.defaults = defaults
        self.session = session ?? URLSession(configuration: .ephemeral, delegate: PublisherRedirects(), delegateQueue: nil)
    }

    func connect(peer: String, workspace: String?) {
        guard let workspace, Self.isHex(workspace, length: 32) else { return disconnect() }
        if connection?.peer == peer && connection?.workspace == workspace { return }
        disconnect()
        connection = Connection(peer: peer, workspace: workspace, generation: UUID())
    }

    func disconnect() {
        connection = nil
        let waiting = pending
        pending = nil
        waiting?.reply.resume(throwing: PublisherFailure("The publishing phone disconnected."))
    }

    private static func isHex(_ value: String, length: Int) -> Bool {
        value.utf8.count == length && value.utf8.allSatisfy { (48...57).contains($0) || (97...102).contains($0) }
    }

    func receive(peer: String, id: String, proof: String?) {
        guard connection?.peer == peer, let waiting = pending, waiting.id == id else { return }
        pending = nil
        guard let proof, Self.isHex(proof, length: 64) else {
            waiting.reply.resume(throwing: PublisherFailure("The phone could not authorize this workspace."))
            return
        }
        waiting.reply.resume(returning: proof)
    }

    private func getProof(_ fields: [String: Any]) async throws -> String {
        let id = UUID().uuidString
        guard let send else { throw PublisherFailure("The paired phone is unavailable.") }
        return try await withCheckedThrowingContinuation { reply in
            pending = (id, reply)
            var message = fields
            message["t"] = "publisher_proof_request"
            message["id"] = id
            send(message)
            Task { @MainActor [weak self] in
                try? await Task.sleep(nanoseconds: 10_000_000_000)
                guard let self, let waiting = self.pending, waiting.id == id else { return }
                self.pending = nil
                waiting.reply.resume(throwing: PublisherFailure("The phone did not answer the publishing request."))
            }
        }
    }

    private func post(_ path: String, _ body: [String: Any]) async throws -> [String: Any] {
        var request = URLRequest(url: edge.appendingPathComponent("phone/" + path))
        request.httpMethod = "POST"
        request.timeoutInterval = 30
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.httpBody = try JSONSerialization.data(withJSONObject: body)
        let (data, response) = try await session.data(for: request)
        let status = (response as? HTTPURLResponse)?.statusCode ?? 0
        guard (200..<300).contains(status) else {
            switch status {
            case 401, 403:
                throw PublisherFailure("Chariot denied this phone's publishing proof.", authorizationDenied: true)
            case 409:
                let obj = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
                let current = (obj?["current_revision"] as? Int)
                    ?? (obj?["expected_revision"] as? Int)
                    ?? (obj?["revision"] as? Int)
                let detail = (obj?["message"] as? String) ?? (obj?["error"] as? String)
                throw PublisherRevisionConflict(currentRevision: current, detail: detail)
            case 429: throw PublisherFailure("The Chariot allowance or rate limit was reached.")
            default: throw PublisherFailure("Chariot returned HTTP \(status).")
            }
        }
        guard let fields = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw PublisherFailure("Unexpected Chariot response.")
        }
        return fields
    }

    private func perform(_ operation: String, _ fields: [String: Any], using phone: Connection) async throws -> [String: Any] {
        guard connection == phone else { throw PublisherFailure("The publishing phone disconnected.") }
        var body = fields
        body["workspace"] = phone.workspace
        let bytes = try JSONSerialization.data(withJSONObject: body, options: [.sortedKeys])
        let hash = SHA256.hash(data: bytes).map { String(format: "%02x", $0) }.joined()
        var binding: [String: Any] = ["workspace": phone.workspace, "operation": operation, "hash": hash]
        let reply = try await post("challenge", binding)
        guard connection == phone, let challenge = reply["challenge"] as? String else {
            throw PublisherFailure("The publishing phone or challenge changed.")
        }
        binding["challenge"] = challenge
        let proof = try await getProof(binding)
        guard connection == phone else { throw PublisherFailure("The publishing phone disconnected.") }
        if operation == "publish" && !allowsPublishing() {
            throw PublisherFailure("Publishing is disabled for this phone on this Mac.")
        }
        let result = try await post(operation, ["workspace": phone.workspace, "payload": String(decoding: bytes, as: UTF8.self),
                                           "challenge": challenge, "proof": proof])
        guard connection == phone else { throw PublisherFailure("The phone disconnected after submission. Check the revision before retrying.") }
        return result
    }

    private func activePhone() throws -> Connection {
        guard let connection else { throw PublisherFailure("Connect a phone provisioned for Chariot publishing.") }
        return connection
    }

    func publish(key: String, source: String?, revision: Int? = nil, cachedRevision: Int? = nil) async throws -> (url: String, revision: Int) {
        let phone = try activePhone()
        await Self.acquire()
        defer { Self.release() }
        guard allowsPublishing() else { throw PublisherFailure("Publishing is disabled for this phone on this Mac.") }
        // The edge derives the public app label from (phone-proved workspace, app key).
        // Keeping that namespace also preserves every existing single-phone URL.
        let cacheKey = "violet.publisher.revision." + phone.workspace + "." + key
        let knownRevision = max(defaults.integer(forKey: cacheKey), cachedRevision ?? 0)
        func submit(expectedRevision: Int) async throws -> [String: Any] {
            let body: [String: Any] = ["app_key": key, "source": source as Any? ?? NSNull(),
                                       "revision": expectedRevision]
            return try await perform("publish", body, using: phone)
        }
        let result: [String: Any]
        do {
            result = try await submit(expectedRevision: revision ?? knownRevision)
        } catch let conflict as PublisherRevisionConflict {
            if revision == nil, let current = conflict.currentRevision, current >= 0, current != knownRevision {
                defaults.set(current, forKey: cacheKey)
                do {
                    result = try await submit(expectedRevision: current)
                } catch is PublisherRevisionConflict {
                    throw PublisherFailure("The revision changed (last seen revision \(current)). Confirm the current revision before retrying.")
                }
            } else if let current = conflict.currentRevision {
                defaults.set(current, forKey: cacheKey)
                throw PublisherFailure("The revision changed (current revision is \(current)). Retry with revision \(current).")
            } else if let detail = conflict.detail, !detail.isEmpty {
                throw PublisherFailure("The revision changed (\(detail)). Confirm the current revision before retrying.")
            } else {
                throw PublisherFailure("The revision changed. Confirm the current revision before retrying.")
            }
        }
        guard let url = result["url"] as? String, let label = result["app"] as? String,
              label.first == "a", Self.isHex(String(label.dropFirst()), length: 40),
              url == "https://" + label + "." + appsDomain, let next = result["revision"] as? Int else {
            throw PublisherFailure("Invalid published app URL or revision.")
        }
        defaults.set(next, forKey: cacheKey)
        return (url, next)
    }

    func usage() async throws -> String {
        let phone = try activePhone()
        await Self.acquire()
        defer { Self.release() }
        let reply = try await perform("usage", [:], using: phone)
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
