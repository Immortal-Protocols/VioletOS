// The real RelayLink against a loopback server that refuses the WebSocket upgrade:
// a temporary answer retries the WebSocket, any other refusal polls over HTTP.
import Foundation
import Network

private final class Refuser {
    let listener = try! NWListener(using: .tcp, on: .any)
    var paths: [String] = []
    init(_ status: String, ready: @escaping (UInt16) -> Void) {
        listener.newConnectionHandler = { [weak self] c in
            c.start(queue: .main)
            c.receive(minimumIncompleteLength: 1, maximumLength: 16384) { data, _, _, _ in
                let head = String(decoding: data ?? Data(), as: UTF8.self)
                if let path = head.split(separator: " ").dropFirst().first { self?.paths.append(String(path)) }
                let answer = "HTTP/1.1 \(status)\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                c.send(content: Data(answer.utf8), completion: .contentProcessed { _ in c.cancel() })
            }
        }
        listener.stateUpdateHandler = { [weak self] in
            if case .ready = $0, let port = self?.listener.port { ready(port.rawValue) }
        }
        listener.start(queue: .main)
    }
}

@main enum RelayRetryHost {
    static func main() {
        for (status, second) in [("429 Too Many Requests", "/v1/pipe/"), ("503 Service Unavailable", "/v1/pipe/"),
                                 ("403 Forbidden", "/v1/send/"), ("501 Not Implemented", "/v1/send/")] {
            var link: RelayLink?
            var lost: [String] = []
            let server = Refuser(status) { port in
                link = RelayLink(relay: "http://127.0.0.1:\(port)", room: Data(repeating: 7, count: 16), role: "mac") {
                    if case .lost(let why) = $0 { lost.append(why) }
                }
            }
            let end = Date().addingTimeInterval(10)
            while server.paths.count < 2 && Date() < end { RunLoop.main.run(until: Date().addingTimeInterval(0.02)) }
            precondition(server.paths.count >= 2, "\(status): no second request: \(server.paths) \(lost)")
            precondition(server.paths[0].hasPrefix("/v1/pipe/"), "\(status): first request \(server.paths[0])")
            precondition(server.paths[1].hasPrefix(second), "\(status): second request \(server.paths[1])")
            if second == "/v1/pipe/" { precondition(lost.first?.hasPrefix("relay busy") == true, "\(status): \(lost)") }
            link?.stop()
            server.listener.cancel()
        }
        print("relay retry: ok")
    }
}
