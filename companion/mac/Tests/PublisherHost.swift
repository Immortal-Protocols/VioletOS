// swiftc Publisher.swift PublisherHost.swift -o publisher-test
import Foundation

private let workspace = String(repeating: "1", count: 32)
private let label = "a" + String(repeating: "2", count: 40)

private final class Transport: URLProtocol {
    static var linkBodies: [[String: AnyHashable]] = []
    static var revisions: [Int] = []
    static var revisionReads = 0
    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func stopLoading() {}
    override func startLoading() {
        let url = request.url!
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
        let body = try! JSONSerialization.jsonObject(with: bytes) as! [String: AnyHashable]
        let auth = request.value(forHTTPHeaderField: "Authorization")
        let grant = request.value(forHTTPHeaderField: "X-Chariot-Companion")
        let token = "head." + Data(#"{"sub":"owner"}"#.utf8).base64EncodedString() + ".sig"
        var result: [String: Any] = [:]
        if url.path == "/v1/publishing/token" {
            precondition(url.host == "app.chariots.sh" && auth == "Bearer login" && grant == nil)
            result = ["access_token": token]
        } else {
            precondition(url.host == "publish.apps.chariots.sh" && auth == "Bearer " + token)
            switch url.path {
            case "/companion/revision":
                Self.revisionReads += 1
                result = ["revision": 8]
            case "/companion/link":
                Self.linkBodies.append(body)
                if Self.linkBodies.count == 1 {
                    client!.urlProtocol(self, didFailWithError: URLError(.networkConnectionLost))
                    return
                }
                precondition((body["revision"] as? Int) == 8 && Self.linkBodies.first == body)
                result = ["workspace": workspace, "publishing_token": "grant", "revision": 9]
            case "/workspace/publish":
                precondition(grant == "grant" && body["workspace"] == AnyHashable(workspace))
                if Self.revisions.count == 2 { precondition(body["source"]?.base is NSNull) }
                let revision = body["revision"] as! Int
                Self.revisions.append(revision)
                result = ["app": label, "url": "https://" + label + ".apps.chariots.sh", "revision": revision + 1]
            default: fatalError("Unexpected route")
            }
        }
        client!.urlProtocol(self, didReceive: HTTPURLResponse(url: url, statusCode: 200, httpVersion: nil, headerFields: nil)!, cacheStoragePolicy: .notAllowed)
        client!.urlProtocol(self, didLoad: try! JSONSerialization.data(withJSONObject: result))
        client!.urlProtocolDidFinishLoading(self)
    }
}

@main struct PublisherTest {
    static func main() async throws {
        let file = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: file) }
        try Data(#"{"token":"login"}"#.utf8).write(to: file)
        let config = URLSessionConfiguration.ephemeral
        config.protocolClasses = [Transport.self]
        var state = PublisherState()
        let client = Publisher(session: URLSession(configuration: config), loginFile: file,
                               load: { owner in precondition(owner == "owner"); return state },
                               save: { value, _ in state = value })
        let code = workspace + "." + String(repeating: "a", count: 32)
        do { try await client.link(code: code); fatalError("lost response must fail") }
        catch is URLError {}
        let pending = try JSONEncoder().encode(state)
        precondition(!String(decoding: pending, as: UTF8.self).contains(code))
        try await client.link(code: code)
        for _ in 0..<2 { _ = try await client.publish(key: "notes", source: "export default {}") }
        _ = try await client.publish(key: "notes", source: nil)
        do {
            try await client.link(code: code, firstPairing: true)
            fatalError("Pairing must not replace an existing link without an explicit relink.")
        } catch is PublisherFailure {}
        precondition(Transport.linkBodies.count == 2 && Transport.revisionReads == 2)
        precondition(Transport.revisions == [0, 1, 2])
        print("Companion link replay, account exchange, and publish revisions passed.")
    }
}
