// Shared loopback HTTP MCP server, symlink-aware path sandbox, and CLI process helpers
// used by CLI-backed cloud providers (Google Antigravity and Claude Code).
import Foundation
import Network
import Security

/// Authenticated loopback-only HTTP MCP server exposing Violet's dynamic tools to CLI cloud agents.
final class LoopbackMCPServer {
    private let queue = DispatchQueue(label: "violet.cloud.mcp", qos: .userInitiated)
    private let tools: [[String: Any]]
    private let token: String
    private let onTool: (String, [String: Any], @escaping ([String: Any]) -> Void) -> Void
    private var listener: NWListener?
    private(set) var port: UInt16 = 0
    private static let maxBodyBytes = 8 * 1024 * 1024, maxHeaderBytes = 64 * 1024, requestTimeout: TimeInterval = 10

    init(tools: [[String: Any]], onTool: @escaping (String, [String: Any], @escaping ([String: Any]) -> Void) -> Void) {
        self.tools = tools; self.onTool = onTool
        var bytes = [UInt8](repeating: 0, count: 24)
        _ = SecRandomCopyBytes(kSecRandomDefault, bytes.count, &bytes)
        token = bytes.map { String(format: "%02x", $0) }.joined()
    }

    /// ACP-style MCP server config (`headers` array) for `agy acp`.
    var acpConfig: [String: Any]? {
        guard port > 0 else { return nil }
        return ["type": "http", "name": "violet", "url": "http://127.0.0.1:\(port)/mcp",
                "headers": [["name": "Authorization", "value": "Bearer \(token)"]]]
    }

    /// Claude Code `--mcp-config` JSON string (`headers` dictionary).
    var claudeConfigJSON: String {
        let servers: [String: Any] = port > 0
            ? ["violet": ["type": "http", "url": "http://127.0.0.1:\(port)/mcp",
                          "headers": ["Authorization": "Bearer \(token)"]]]
            : [:]
        guard let data = try? JSONSerialization.data(withJSONObject: ["mcpServers": servers]),
              let text = String(data: data, encoding: .utf8) else { return #"{"mcpServers":{}}"# }
        return text
    }

    func start(ready: @escaping (Bool) -> Void) {
        guard !tools.isEmpty else { return ready(true) }
        do {
            let params = NWParameters.tcp
            params.requiredLocalEndpoint = NWEndpoint.hostPort(host: .ipv4(.loopback), port: .any)
            let listener = try NWListener(using: params)
            self.listener = listener
            var settled = false
            listener.stateUpdateHandler = { [weak self] state in
                guard !settled else { return }
                switch state {
                case .ready:
                    settled = true; self?.port = listener.port?.rawValue ?? 0
                    DispatchQueue.main.async { ready((self?.port ?? 0) > 0) }
                case .failed, .cancelled:
                    settled = true; DispatchQueue.main.async { ready(false) }
                default: break
                }
            }
            listener.newConnectionHandler = { [weak self] conn in self?.accept(conn) }
            listener.start(queue: queue)
        } catch { ready(false) }
    }

    func stop() { listener?.cancel(); listener = nil; port = 0 }

    private func accept(_ conn: NWConnection) {
        conn.start(queue: queue)
        let deadline = DispatchWorkItem { conn.cancel() }
        queue.asyncAfter(deadline: .now() + Self.requestTimeout, execute: deadline)
        readHTTP(conn, buffer: Data(), deadline: deadline)
    }

    private func readHTTP(_ conn: NWConnection, buffer: Data, deadline: DispatchWorkItem) {
        conn.receive(minimumIncompleteLength: 1, maximumLength: 65536) { [weak self] data, _, done, err in
            guard let self else { deadline.cancel(); conn.cancel(); return }
            var acc = buffer
            if let data { acc.append(data) }
            if let sep = acc.range(of: Data("\r\n\r\n".utf8)) {
                let header = String(decoding: acc[..<sep.lowerBound], as: UTF8.self)
                let len = Self.header(header, "content-length").flatMap(Int.init) ?? 0
                if len < 0 || len > Self.maxBodyBytes { deadline.cancel(); return self.sendHTTP(conn, 413) }
                if acc.count - sep.upperBound >= len {
                    deadline.cancel()
                    return self.handleHTTP(conn, header, acc.subdata(in: sep.upperBound ..< (sep.upperBound + len)))
                }
            } else if acc.count > Self.maxHeaderBytes {
                deadline.cancel(); return self.sendHTTP(conn, 413)
            }
            if done || err != nil { deadline.cancel(); conn.cancel(); return }
            self.readHTTP(conn, buffer: acc, deadline: deadline)
        }
    }

    private static func header(_ text: String, _ name: String) -> String? {
        let lower = name.lowercased()
        for line in text.split(separator: "\r\n").dropFirst() {
            if let c = line.firstIndex(of: ":"), line[..<c].trimmingCharacters(in: .whitespaces).lowercased() == lower {
                return line[line.index(after: c)...].trimmingCharacters(in: .whitespaces)
            }
        }
        return nil
    }

    private static func safeEqual(_ a: String, _ b: String) -> Bool {
        let ab = Array(a.utf8), bb = Array(b.utf8)
        guard ab.count == bb.count else { return false }
        return zip(ab, bb).reduce(UInt8(0)) { $0 | ($1.0 ^ $1.1) } == 0
    }

    private func sendHTTP(_ conn: NWConnection, _ status: Int, body: Data? = nil) {
        let text = [200: "OK", 202: "Accepted", 401: "Unauthorized", 404: "Not Found", 413: "Payload Too Large"][status] ?? "Bad Request"
        var head = "HTTP/1.1 \(status) \(text)\r\nConnection: close\r\n"
        head += body != nil ? "Content-Type: application/json\r\nContent-Length: \(body!.count)\r\n\r\n" : "Content-Length: 0\r\n\r\n"
        var out = Data(head.utf8)
        if let body { out.append(body) }
        conn.send(content: out, completion: .contentProcessed { _ in conn.cancel() })
    }

    private func handleHTTP(_ conn: NWConnection, _ header: String, _ body: Data) {
        guard (header.split(separator: "\r\n").first ?? "").hasPrefix("POST /mcp ") else { return sendHTTP(conn, 404) }
        guard let auth = Self.header(header, "authorization"), Self.safeEqual(auth, "Bearer \(token)") else { return sendHTTP(conn, 401) }
        guard let json = try? JSONSerialization.jsonObject(with: body) as? [String: Any], let method = json["method"] as? String else { return sendHTTP(conn, 400) }
        if method.hasPrefix("notifications/") { return sendHTTP(conn, 202) }
        let id = json["id"] ?? NSNull(), params = json["params"] as? [String: Any] ?? [:]
        func reply(_ result: [String: Any]) {
            let data = (try? JSONSerialization.data(withJSONObject: ["jsonrpc": "2.0", "id": id, "result": result])) ?? Data("{}".utf8)
            self.sendHTTP(conn, 200, body: data)
        }
        switch method {
        case "initialize":
            reply(["protocolVersion": "2024-11-05", "capabilities": ["tools": [String: Any]()], "serverInfo": ["name": "violet", "version": "1.0.0"]])
        case "tools/list":
            reply(["tools": tools.compactMap { t -> [String: Any]? in
                guard let name = t["name"] as? String else { return nil }
                return ["name": name, "description": t["description"] as? String ?? "",
                        "inputSchema": t["inputSchema"] as? [String: Any] ?? ["type": "object", "properties": [String: Any]()]]
            }])
        case "tools/call":
            guard let name = params["name"] as? String, tools.contains(where: { $0["name"] as? String == name }) else {
                return reply(["content": [["type": "text", "text": "{\"status\":\"error\",\"reason\":\"unknown_tool\"}"]], "isError": true])
            }
            DispatchQueue.main.async {
                self.onTool(name, params["arguments"] as? [String: Any] ?? [:]) { res in
                    self.queue.async { reply(Self.convertResult(res)) }
                }
            }
        default: reply([:])
        }
    }

    private static func convertResult(_ result: [String: Any]) -> [String: Any] {
        var content: [[String: Any]] = []
        for item in result["contentItems"] as? [[String: Any]] ?? [] {
            if item["type"] as? String == "inputText", let text = item["text"] as? String {
                content.append(["type": "text", "text": text])
            } else if item["type"] as? String == "inputImage", let url = item["imageUrl"] as? String,
                      url.hasPrefix("data:"), let comma = url.firstIndex(of: ",") {
                let mime = String(url[url.index(url.startIndex, offsetBy: 5) ..< comma]).split(separator: ";").first.map(String.init) ?? "image/png"
                content.append(["type": "image", "mimeType": mime, "data": String(url[url.index(after: comma)...])])
            }
        }
        if content.isEmpty { content.append(["type": "text", "text": (result["success"] as? Bool) != false ? "{\"status\":\"ok\"}" : "{\"status\":\"error\"}"]) }
        return ["content": content, "isError": (result["success"] as? Bool) == false]
    }
}

/// Symlink-aware path sandbox blocking tool calls that reference denied directories (credentials, sibling workspaces, etc.).
enum CloudPathSandbox {
    static func argumentsTouchDeniedPath(_ value: Any, workspace: URL, additionalWriteRoots: [URL], deniedDirectories: [URL]) -> Bool {
        guard !deniedDirectories.isEmpty else { return false }
        let allowed = ([workspace] + additionalWriteRoots).flatMap { [$0.standardizedFileURL.path, $0.resolvingSymlinksInPath().standardizedFileURL.path] }
        let denied = deniedDirectories.flatMap { [$0.standardizedFileURL.path, $0.resolvingSymlinksInPath().standardizedFileURL.path] }
        func under(_ p: String, _ root: String) -> Bool { p == root || p.hasPrefix(root + "/") }
        func resolveAncestors(_ url: URL) -> String {
            var cur = url.standardizedFileURL, tail: [String] = []
            while !FileManager.default.fileExists(atPath: cur.path) {
                let parent = cur.deletingLastPathComponent(); if parent.path == cur.path { break }
                tail.append(cur.lastPathComponent); cur = parent
            }
            var res = cur.resolvingSymlinksInPath().standardizedFileURL
            for part in tail.reversed() { res.appendPathComponent(part) }
            return res.standardizedFileURL.path
        }
        func isDenied(_ raw: String) -> Bool {
            let exp = (raw as NSString).expandingTildeInPath
            let url: URL
            if exp.hasPrefix("/") { url = URL(fileURLWithPath: exp) }
            else if raw.contains("/") || raw == ".." { url = workspace.appendingPathComponent(exp) }
            else { return false }
            return [url.standardizedFileURL.path, resolveAncestors(url)].contains { c in
                !allowed.contains { under(c, $0) } && denied.contains { under(c, $0) }
            }
        }
        func inspect(_ node: Any) -> Bool {
            if let s = node as? String {
                if isDenied(s) { return true }
                let trim = CharacterSet(charactersIn: "\"'`;,()[]{}")
                for tok in s.split(whereSeparator: \.isWhitespace) {
                    let c = String(tok).trimmingCharacters(in: trim)
                    if isDenied(c) { return true }
                    if let eq = c.firstIndex(of: "="), isDenied(String(c[c.index(after: eq)...]).trimmingCharacters(in: trim)) { return true }
                }
                return false
            }
            if let d = node as? [String: Any] { return d.values.contains(where: inspect) }
            if let a = node as? [Any] { return a.contains(where: inspect) }
            return false
        }
        return inspect(value)
    }
}
