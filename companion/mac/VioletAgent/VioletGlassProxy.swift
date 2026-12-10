// Forwards E2E-encrypted PhoneLink `glass_req` messages from a paired Violet handset
// to the local App-loopback VioletGlassDaemon (127.0.0.1:7842), injecting the per-launch
// VIOLET_GLASS_TOKEN locally and streaming responses back in PhoneLink-safe chunks.
import Foundation

enum VioletGlassProxy {
    private static let queue = DispatchQueue(label: "com.immortal.violet.glass-proxy", attributes: .concurrent)
    private static let chunkBytes = 18 * 1024
    private static let maxRequestBody = 512 * 1024
    private static let maxResponseBody = 2 * 1024 * 1024

    static func handle(_ req: [String: Any], send: @escaping ([String: Any], Bool) -> Void) {
        guard let id = req["id"] as? String, !id.isEmpty else { return }
        let method = ((req["method"] as? String) ?? "GET").uppercased()
        let path = (req["path"] as? String) ?? ""
        let contentType = req["content_type"] as? String
        let acceptEncoding = req["accept_encoding"] as? String
        let bodyB64 = req["body_b64"] as? String

        guard method == "GET" || method == "POST",
              path == "/health" || path.hasPrefix("/v1/"),
              !path.contains(".."), !path.contains("\r"), !path.contains("\n") else {
            sendError(id: id, status: 400, message: "invalid glass_req", send: send)
            return
        }

        let bodyData: Data
        if let bodyB64, !bodyB64.isEmpty {
            guard let decoded = Data(base64Encoded: bodyB64), decoded.count <= maxRequestBody else {
                sendError(id: id, status: 413, message: "request too large", send: send)
                return
            }
            bodyData = decoded
        } else {
            bodyData = Data()
        }

        queue.async {
            VioletGlassDaemon.shared.start()
            // Allow a brief cold-start window if VioletGlassDaemon was just launched.
            var baseURL = VioletGlassDaemon.shared.baseURL
            var token = VioletGlassDaemon.shared.token
            if baseURL == nil || token.isEmpty {
                for _ in 0..<25 {
                    Thread.sleep(forTimeInterval: 0.1)
                    baseURL = VioletGlassDaemon.shared.baseURL
                    token = VioletGlassDaemon.shared.token
                    if baseURL != nil && !token.isEmpty { break }
                }
            }
            guard let base = baseURL, !token.isEmpty,
                  let targetURL = URL(string: base.absoluteString + path) else {
                sendError(id: id, status: 503, message: "violet-glass unavailable", send: send)
                return
            }

            var urlReq = URLRequest(url: targetURL, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 25)
            urlReq.httpMethod = method
            urlReq.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
            if let contentType, !contentType.isEmpty {
                urlReq.setValue(contentType, forHTTPHeaderField: "Content-Type")
            }
            if let acceptEncoding, !acceptEncoding.isEmpty {
                urlReq.setValue(acceptEncoding, forHTTPHeaderField: "Accept-Encoding")
            }
            if method == "POST" && !bodyData.isEmpty {
                urlReq.httpBody = bodyData
            }

            let sem = DispatchSemaphore(value: 0)
            var outStatus = 502
            var outCT = "application/json"
            var outCE = ""
            var outBody = Data()
            var outErr: String?

            let cfg = URLSessionConfiguration.ephemeral
            cfg.timeoutIntervalForRequest = 25
            cfg.timeoutIntervalForResource = 30
            let session = URLSession(configuration: cfg)
            let task = session.dataTask(with: urlReq) { data, resp, err in
                defer {
                    session.finishTasksAndInvalidate()
                    sem.signal()
                }
                if let err {
                    outErr = err.localizedDescription
                    return
                }
                if let http = resp as? HTTPURLResponse {
                    outStatus = http.statusCode
                    outCT = http.value(forHTTPHeaderField: "Content-Type") ?? "application/octet-stream"
                    outCE = http.value(forHTTPHeaderField: "Content-Encoding") ?? ""
                }
                if let data {
                    outBody = data
                }
            }
            task.resume()
            if sem.wait(timeout: .now() + 26) == .timedOut {
                task.cancel()
                sendError(id: id, status: 504, message: "violet-glass timeout", send: send)
                return
            }
            if let outErr {
                sendError(id: id, status: 502, message: outErr, send: send)
                return
            }
            if outBody.count > maxResponseBody {
                sendError(id: id, status: 502, message: "response too large", send: send)
                return
            }

            if outBody.count <= chunkBytes {
                var msg: [String: Any] = [
                    "t": "glass_resp",
                    "id": id,
                    "status": outStatus,
                    "content_type": outCT,
                    "body_b64": outBody.base64EncodedString(),
                ]
                if !outCE.isEmpty { msg["content_encoding"] = outCE }
                send(msg, false)
            } else {
                var offset = 0
                while offset < outBody.count {
                    let end = min(offset + chunkBytes, outBody.count)
                    let slice = outBody[offset..<end]
                    send([
                        "t": "glass_chunk",
                        "id": id,
                        "data": slice.base64EncodedString(),
                    ], true)
                    offset = end
                }
                var done: [String: Any] = [
                    "t": "glass_end",
                    "id": id,
                    "status": outStatus,
                    "content_type": outCT,
                ]
                if !outCE.isEmpty { done["content_encoding"] = outCE }
                send(done, true)
            }
        }
    }

    private static func sendError(id: String, status: Int, message: String, send: ([String: Any], Bool) -> Void) {
        let escaped = message.replacingOccurrences(of: "\"", with: "'")
        let body = Data("{\"error\":\"\(escaped)\"}".utf8)
        send([
            "t": "glass_resp",
            "id": id,
            "status": status,
            "content_type": "application/json",
            "body_b64": body.base64EncodedString(),
        ], false)
    }
}
