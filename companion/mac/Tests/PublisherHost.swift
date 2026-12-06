import Foundation
import CryptoKit

private let workspace = String(repeating: "1", count: 32)
private let label = "a" + String(repeating: "2", count: 40)
private let ticket = "1234567890123." + String(repeating: "a", count: 32) + "." + String(repeating: "b", count: 64)
private let signature = String(repeating: "c", count: 64)

private final class Transport: URLProtocol {
    static var paths: [String] = []
    static var hash = ""
    static var revisions: [Int] = []
    static var usageStatus = 200
    static var serverRevision: Int? = nil
    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func stopLoading() {}
    override func startLoading() {
        precondition(request.value(forHTTPHeaderField: "Authorization") == nil)
        precondition(request.value(forHTTPHeaderField: "X-Chariot-Companion") == nil)
        var bytes = request.httpBody ?? Data()
        if let stream = request.httpBodyStream {
            stream.open()
            defer { stream.close() }
            var buffer = [UInt8](repeating: 0, count: 4096)
            while true {
                let n = stream.read(&buffer, maxLength: buffer.count)
                if n <= 0 { break }
                bytes.append(contentsOf: buffer.prefix(n))
            }
        }
        let body = try! JSONSerialization.jsonObject(with: bytes) as! [String: Any]
        let url = request.url!
        precondition(url.host == "publish.apps.chariots.sh" && body["workspace"] as? String == workspace)
        Self.paths.append(url.path)
        let result: [String: Any]
        var status = 200
        switch url.path {
        case "/phone/challenge":
            Self.hash = body["hash"] as! String
            result = ["challenge": ticket]
        case "/phone/publish":
            precondition(body["challenge"] as? String == ticket && body["proof"] as? String == signature)
            let payload = Data((body["payload"] as! String).utf8)
            precondition(SHA256.hash(data: payload).map { String(format: "%02x", $0) }.joined() == Self.hash)
            let fields = try! JSONSerialization.jsonObject(with: payload) as! [String: Any]
            let revision = fields["revision"] as! Int
            Self.revisions.append(revision)
            if let current = Self.serverRevision, revision != current {
                status = 409
                result = ["error": "revision conflict", "current_revision": current]
            } else {
                let next = revision + 1
                if Self.serverRevision != nil { Self.serverRevision = next }
                result = ["app": label, "url": "https://" + label + ".apps.chariots.sh", "revision": next]
            }
        case "/phone/usage":
            precondition(body["challenge"] as? String == ticket && body["proof"] as? String == signature)
            status = Self.usageStatus
            result = ["capacity": [:], "period": "2026-12"]
        default: fatalError("unexpected publisher endpoint")
        }
        client!.urlProtocol(self, didReceive: HTTPURLResponse(url: url, statusCode: status, httpVersion: nil, headerFields: nil)!, cacheStoragePolicy: .notAllowed)
        client!.urlProtocol(self, didLoad: try! JSONSerialization.data(withJSONObject: result))
        client!.urlProtocolDidFinishLoading(self)
    }
}

@main struct PublisherTest {
    @MainActor static func main() async throws {
        let queue = HostJobQueue()
        let first = UUID(), second = UUID(), third = UUID(), withdrawn = UUID()
        var ran: [UUID] = []
        for id in [first, second, withdrawn, third] { queue.submit(id) { ran.append(id) } }
        precondition(ran == [first] && queue.queued == 3)
        queue.finish(withdrawn)
        queue.finish(first)
        precondition(ran == [first, second] && queue.queued == 1)
        queue.finish(second)
        precondition(ran == [first, second, third] && queue.queued == 0)

        let config = URLSessionConfiguration.ephemeral
        config.protocolClasses = [Transport.self]
        let suite = UUID().uuidString
        let cache = UserDefaults(suiteName: suite)!
        defer { cache.removePersistentDomain(forName: suite) }
        let client = Publisher(defaults: cache, session: URLSession(configuration: config))
        do { _ = try await client.usage(); fatalError("offline usage") } catch is PublisherFailure {}
        precondition(Transport.paths.isEmpty)
        client.connect(peer: "a", workspace: workspace)
        client.send = { message in
            let id = message["id"] as! String
            precondition(message["workspace"] as? String == workspace && message["operation"] as? String == "publish")
            precondition(message["hash"] as? String == Transport.hash && message["challenge"] as? String == ticket)
            client.receive(peer: "b", id: id, proof: nil)
            client.receive(peer: "a", id: "old", proof: nil)
            client.receive(peer: "a", id: id, proof: signature)
        }
        async let a = client.publish(key: "counter", source: "export default {}")
        async let b = client.publish(key: "counter", source: "export default {}")
        _ = try await (a, b)
        precondition(Transport.revisions == [0,1])
        client.allowsPublishing = { false }
        do { _ = try await client.publish(key: "counter", source: nil); fatalError("publishing disabled") } catch is PublisherFailure {}
        client.allowsPublishing = { true }
        client.send = { message in
            client.disconnect()
            client.connect(peer: "a", workspace: workspace)
            client.receive(peer: "a", id: message["id"] as! String, proof: signature)
        }
        do { _ = try await client.publish(key: "counter", source: nil); fatalError("stale session proof") } catch is PublisherFailure {}
        client.send = { message in client.receive(peer: "a", id: message["id"] as! String, proof: nil) }
        do { _ = try await client.usage(); fatalError("absent phone entitlement") } catch is PublisherFailure {}
        client.connect(peer: "b", workspace: nil)
        do { _ = try await client.publish(key: "counter", source: nil); fatalError("missing entitlement") } catch is PublisherFailure {}
        precondition(Transport.paths == ["/phone/challenge", "/phone/publish", "/phone/challenge", "/phone/publish", "/phone/challenge", "/phone/challenge"])
        precondition(client.connectionID == nil)
        client.connect(peer: "a", workspace: workspace)
        let originalConnection = client.connectionID
        client.connect(peer: "a", workspace: workspace)
        precondition(originalConnection != nil && client.connectionID == originalConnection)
        client.disconnect()
        client.connect(peer: "a", workspace: workspace)
        precondition(client.connectionID != originalConnection)
        client.send = { message in
            precondition(message["operation"] as? String == "usage")
            client.receive(peer: "a", id: message["id"] as! String, proof: signature)
        }
        let usage = try await client.usage()
        precondition(usage == "Usage for 2026-12")
        for status in [401, 403, 503] {
            Transport.usageStatus = status
            do {
                _ = try await client.usage()
                fatalError("usage should fail on HTTP \(status)")
            } catch let error as PublisherFailure {
                precondition(error.authorizationDenied == (status != 503))
            }
        }

        // Stale local revision recovers automatically from a 409 carrying current_revision,
        // while an explicit mismatched revision fails cleanly.
        client.send = { message in
            client.receive(peer: "a", id: message["id"] as! String, proof: signature)
        }
        Transport.revisions = []
        Transport.serverRevision = 5
        let recovered = try await client.publish(key: "drifted", source: "export default {}")
        precondition(recovered.revision == 6 && Transport.revisions == [0, 5])
        do {
            _ = try await client.publish(key: "drifted", source: "export default {}", revision: 2)
            fatalError("explicit revision conflict should fail")
        } catch let err as PublisherFailure {
            precondition(err.message.contains("6"))
        }
        let hinted = try await client.publish(key: "hinted", source: "export default {}", cachedRevision: 6)
        precondition(hinted.revision == 7)
        print("phone publisher passed session, revision, 409 recovery and authorization checks")
    }
}
