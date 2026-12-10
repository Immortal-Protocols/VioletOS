// Forwards E2E-encrypted PhoneLink `glass_req` messages from a paired Violet handset
// to the local App-loopback VioletGlassDaemon (127.0.0.1:7842), injecting the per-launch
// VIOLET_GLASS_TOKEN locally and streaming responses back in PhoneLink-safe chunks.
import Compression
import Foundation

enum VioletGlassProxy {
    private static let queue = DispatchQueue(label: "com.immortal.violet.glass-proxy", attributes: .concurrent)
    // Reuse HTTP/1.1 keep-alive connections to 127.0.0.1:7842 instead of creating
    // and tearing down a fresh URLSession + TCP socket on every open/tile/tap/close.
    private static let urlSession: URLSession = {
        let cfg = URLSessionConfiguration.ephemeral
        cfg.timeoutIntervalForRequest = 22
        cfg.timeoutIntervalForResource = 25
        cfg.httpMaximumConnectionsPerHost = 12
        return URLSession(configuration: cfg)
    }()
    // 256 KiB raw -> ~341 KiB base64 JSON (comfortably below RelayLink.maxPost 512 KiB
    // and relay.py MAX_MESSAGE 1 MiB): lets every normal Retina tile (30–200 KiB) travel
    // as a single `glass_resp` frame so relay.py's per-frame `forward()` delivers the
    // whole tile in ONE GET /v1/recv instead of splitting chunks across multiple polls!
    private static let chunkBytes = 256 * 1024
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

            // Always request uncompressed bytes over 127.0.0.1 loopback: URLSession
            // transparently gunzips `Content-Encoding: gzip` bodies while leaving the
            // response header intact, which would otherwise cause the phone to double-gunzip.
            let isClose = (method == "POST" && path == "/v1/close")
            let reqTimeout: TimeInterval = isClose ? 5 : 22
            var urlReq = URLRequest(url: targetURL, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: reqTimeout)
            urlReq.httpMethod = method
            urlReq.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
            urlReq.setValue("identity", forHTTPHeaderField: "Accept-Encoding")
            if let contentType, !contentType.isEmpty {
                urlReq.setValue(contentType, forHTTPHeaderField: "Content-Type")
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

            let task = urlSession.dataTask(with: urlReq) { data, resp, err in
                defer { sem.signal() }
                if let err {
                    outErr = err.localizedDescription
                    return
                }
                if let http = resp as? HTTPURLResponse {
                    outStatus = http.statusCode
                    outCT = http.value(forHTTPHeaderField: "Content-Type") ?? "application/octet-stream"
                }
                if let data {
                    outBody = data
                }
            }
            task.resume()
            if sem.wait(timeout: .now() + reqTimeout + 1) == .timedOut {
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

            // Re-compress explicitly with real RFC 1952 gzip when the phone asked for
            // gzip and the payload compresses meaningfully (cuts relay traffic 3-4x).
            let wantsGzip = acceptEncoding?.lowercased().contains("gzip") == true
            if wantsGzip && outBody.count >= 512, let gz = gzipCompress(outBody), gz.count + 32 < outBody.count {
                outBody = gz
                outCE = "gzip"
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

    static func gzipCompress(_ input: Data) -> Data? {
        guard !input.isEmpty else { return nil }
        let dstCap = max(input.count + 64, 512)
        var deflated = Data(count: dstCap)
        let written: Int = input.withUnsafeBytes { srcBuf in
            guard let srcPtr = srcBuf.bindMemory(to: UInt8.self).baseAddress else { return 0 }
            return deflated.withUnsafeMutableBytes { dstBuf in
                guard let dstPtr = dstBuf.bindMemory(to: UInt8.self).baseAddress else { return 0 }
                return compression_encode_buffer(dstPtr, dstCap, srcPtr, input.count, nil, COMPRESSION_ZLIB)
            }
        }
        guard written > 0 else { return nil }
        let crc = crc32IEEE(input)
        let isize = UInt32(truncatingIfNeeded: input.count)
        var out = Data(capacity: 10 + written + 8)
        out.append(contentsOf: [0x1f, 0x8b, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xff])
        out.append(deflated.prefix(written))
        var crcLE = crc.littleEndian
        var sizeLE = isize.littleEndian
        withUnsafeBytes(of: &crcLE) { out.append(contentsOf: $0) }
        withUnsafeBytes(of: &sizeLE) { out.append(contentsOf: $0) }
        return out
    }

    private static let crc32Table: [UInt32] = (0..<256).map { i in
        var c = UInt32(i)
        for _ in 0..<8 {
            c = (c & 1) != 0 ? (0xedb8_8320 ^ (c >> 1)) : (c >> 1)
        }
        return c
    }

    private static func crc32IEEE(_ data: Data) -> UInt32 {
        var crc: UInt32 = 0xffff_ffff
        for b in data {
            crc = crc32Table[Int((crc ^ UInt32(b)) & 0xff)] ^ (crc >> 8)
        }
        return crc ^ 0xffff_ffff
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
