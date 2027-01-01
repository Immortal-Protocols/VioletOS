// Shared loopback HTTP MCP server, symlink-aware path sandbox, and CLI process helpers
// used by CLI-backed cloud providers (Google Antigravity and Claude Code).
import Foundation
import Network
import Security

/// Authenticated loopback-only HTTP MCP server exposing Violet's dynamic tools to CLI cloud agents.
final class LoopbackMCPServer {
    private let queue = DispatchQueue(label: "violet.cloud.mcp", qos: .userInitiated)
    private let tokenLock = NSLock()
    private let tools: [[String: Any]]
    private var token: String?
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

    private var activeToken: String? {
        tokenLock.lock(); defer { tokenLock.unlock() }
        return token
    }

    /// Retires the session bearer credential immediately so no further requests can authenticate.
    func retireToken() {
        tokenLock.lock(); token = nil; tokenLock.unlock()
    }

    /// ACP-style MCP server config (`headers` array) for `agy acp` over private stdin.
    var acpConfig: [String: Any]? {
        guard port > 0, let token = activeToken else { return nil }
        return ["type": "http", "name": "violet", "url": "http://127.0.0.1:\(port)/mcp",
                "headers": [["name": "Authorization", "value": "Bearer \(token)"]]]
    }

    /// Claude Code `mcp_set_servers` server map delivered over private stdin (never CLI arguments).
    var claudeServersConfig: [String: Any]? {
        guard port > 0, let token = activeToken else { return nil }
        return ["violet": ["type": "http", "url": "http://127.0.0.1:\(port)/mcp",
                           "headers": ["Authorization": "Bearer \(token)"]]]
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

    func stop() { retireToken(); listener?.cancel(); listener = nil; port = 0 }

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
        guard let expected = activeToken, let auth = Self.header(header, "authorization"), Self.safeEqual(auth, "Bearer \(expected)") else { return sendHTTP(conn, 401) }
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

/// Symlink-aware authorized-root confinement and default-deny tool authorization for CLI cloud providers.
enum CloudPathSandbox {
    enum ClaudeToolMode: Equatable {
        case appAnswerer
        case readOnly
        case macChatWorkspace
        case builder
    }

    static let requiredPathTools: Set<String> = ["Read", "Edit", "Write", "MultiEdit"]
    static let optionalPathTools: Set<String> = ["Glob", "Grep", "LS"]
    static let antigravityReadOnlyTools: Set<String> = [
        "read_file", "view_file", "view_file_outline", "view_code_item",
        "list_dir", "find_by_name", "grep_search",
    ]
    /// Antigravity's shell tools. With the file tools above and Violet's own MCP tools, the only ones a builder
    /// or workspace chat may use: any other (browser, web fetch, a tool a later CLI adds) is refused.
    static let antigravityCommandTools: Set<String> = ["run_command", "command_status", "send_command_input"]
    static var antigravityMCPSchemaDirectory: URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent(".gemini/antigravity-cli/mcp", isDirectory: true)
    }
    private static let literalPathKeys: Set<String> = [
        "Path", "AbsolutePath", "File", "DirectoryPath", "SearchDirectory",
        "SearchPath", "TargetFile", "Cwd", "file_path", "path", "directory", "cwd",
    ]
    private static let allowedSystemBinaryPrefixes = ["/usr/bin/", "/bin/", "/opt/homebrew/bin/", "/usr/local/bin/"]
    private static let allowedSystemFiles: Set<String> = ["/dev/null"]

    static func effectiveDeniedDirectories(_ deniedDirectories: [URL]) -> [URL] {
        var out = deniedDirectories
        out.append(FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".chariot"))
        return out
    }

    static func normalizedAuthorizedRoots(workspace: URL, additionalWriteRoots: [URL]) -> [String] {
        var seen = Set<String>()
        var out: [String] = []
        for url in [workspace] + additionalWriteRoots {
            for p in [url.standardizedFileURL.path, resolveAncestors(url)] where seen.insert(p).inserted {
                out.append(p)
            }
        }
        return out
    }

    static func normalizedDeniedRoots(deniedDirectories: [URL]) -> [String] {
        var seen = Set<String>()
        var out: [String] = []
        for url in effectiveDeniedDirectories(deniedDirectories) {
            for p in [url.standardizedFileURL.path, resolveAncestors(url)] where seen.insert(p).inserted {
                out.append(p)
            }
        }
        return out
    }

    private static func under(_ path: String, _ root: String) -> Bool {
        if root == "/" { return path.hasPrefix("/") }
        return path == root || path.hasPrefix(root + "/")
    }

    private static func resolveAncestors(_ url: URL) -> String {
        var cur = url.standardizedFileURL, tail: [String] = []
        while !FileManager.default.fileExists(atPath: cur.path) {
            let parent = cur.deletingLastPathComponent()
            if parent.path == cur.path { break }
            tail.append(cur.lastPathComponent)
            cur = parent
        }
        var res = cur.resolvingSymlinksInPath().standardizedFileURL
        for part in tail.reversed() { res.appendPathComponent(part) }
        return res.standardizedFileURL.path
    }

    /// Returns true iff `rawPath` (both standardized and symlink-resolved) stays strictly within
    /// `workspace` or `additionalWriteRoots` and is not inside any narrower `deniedDirectories` (or `~/.chariot`).
    static func isPathAuthorized(_ rawPath: String, workspace: URL, additionalWriteRoots: [URL], deniedDirectories: [URL]) -> Bool {
        let trimmed = rawPath.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, !trimmed.contains("\0"), !trimmed.contains("://") else { return false }
        let exp = (trimmed as NSString).expandingTildeInPath
        let url = exp.hasPrefix("/") ? URL(fileURLWithPath: exp) : workspace.appendingPathComponent(exp)
        let allowed = normalizedAuthorizedRoots(workspace: workspace, additionalWriteRoots: additionalWriteRoots)
        let denied = normalizedDeniedRoots(deniedDirectories: deniedDirectories)
        func permitted(_ candidate: String) -> Bool {
            guard let bestAllowed = allowed.filter({ under(candidate, $0) }).map(\.count).max() else { return false }
            if let bestDenied = denied.filter({ under(candidate, $0) }).map(\.count).max(), bestDenied >= bestAllowed {
                return false
            }
            return true
        }
        return permitted(url.standardizedFileURL.path) && permitted(resolveAncestors(url))
    }

    private static func isAllowedSystemBinary(_ token: String, denied: [String]) -> Bool {
        guard token.hasPrefix("/"), !token.contains(".."), !token.contains("\0") else { return false }
        if allowedSystemFiles.contains(token) { return true }
        var prefixes = allowedSystemBinaryPrefixes
        if Bundle.main.bundleURL.pathExtension == "app" {
            prefixes.append(Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers").standardizedFileURL.path + "/")
        }
        guard prefixes.contains(where: { token.hasPrefix($0) }) else { return false }
        let resolved = resolveAncestors(URL(fileURLWithPath: token))
        return !denied.contains { under(resolved, $0) }
    }

    /// Quote-aware POSIX shell tokenizer for sandbox inspection.
    /// Preserves spaces inside `'...'`, `"..."`, and `\ ` escapes, splits unquoted shell
    /// separators (`;`, `|`, `&`, `(`, `)`, `<`, `>`, `` ` ``), recursively tokenizes `$(...)`
    /// and `` `...` `` command substitutions inside double quotes, and returns `nil` (fail closed)
    /// on NUL bytes, unclosed quotes, unclosed substitutions, or trailing bare backslashes.
    static func tokenizeShell(_ raw: String) -> [String]? {
        guard !raw.contains("\0") else { return nil }
        let chars = Array(raw)
        let n = chars.count
        var i = 0
        var tokens: [String] = []
        var cur = ""
        var inToken = false
        let separators: Set<Character> = [";", "|", "&", "(", ")", "<", ">", "`"]

        func flush() {
            if inToken {
                tokens.append(cur)
                cur = ""
                inToken = false
            }
        }

        while i < n {
            let ch = chars[i]
            if ch.isWhitespace {
                flush()
                i += 1
            } else if separators.contains(ch) {
                flush()
                i += 1
            } else if ch == "\\" {
                guard i + 1 < n else { return nil }
                inToken = true
                cur.append(chars[i + 1])
                i += 2
            } else if ch == "'" {
                inToken = true
                i += 1
                var closed = false
                while i < n {
                    if chars[i] == "'" {
                        closed = true
                        i += 1
                        break
                    }
                    cur.append(chars[i])
                    i += 1
                }
                guard closed else { return nil }
            } else if ch == "\"" {
                inToken = true
                i += 1
                var closed = false
                while i < n {
                    let c = chars[i]
                    if c == "\"" {
                        closed = true
                        i += 1
                        break
                    } else if c == "\\" {
                        guard i + 1 < n else { return nil }
                        let next = chars[i + 1]
                        if next == "\"" || next == "\\" || next == "$" || next == "`" || next == "\n" {
                            cur.append(next)
                        } else {
                            cur.append("\\")
                            cur.append(next)
                        }
                        i += 2
                    } else if c == "$" && i + 1 < n && chars[i + 1] == "(" {
                        // Recursively inspect `$(...)` command substitution inside double quotes.
                        i += 2
                        var depth = 1
                        var inner = ""
                        var inSingle = false
                        var inDouble = false
                        while i < n && depth > 0 {
                            let sc = chars[i]
                            if inSingle {
                                if sc == "'" { inSingle = false }
                                inner.append(sc)
                                i += 1
                            } else if inDouble {
                                if sc == "\\" && i + 1 < n {
                                    inner.append(sc)
                                    inner.append(chars[i + 1])
                                    i += 2
                                    continue
                                }
                                if sc == "\"" { inDouble = false }
                                inner.append(sc)
                                i += 1
                            } else {
                                if sc == "\\" && i + 1 < n {
                                    inner.append(sc)
                                    inner.append(chars[i + 1])
                                    i += 2
                                    continue
                                }
                                if sc == "'" { inSingle = true; inner.append(sc); i += 1; continue }
                                if sc == "\"" { inDouble = true; inner.append(sc); i += 1; continue }
                                if sc == "(" { depth += 1; inner.append(sc); i += 1; continue }
                                if sc == ")" {
                                    depth -= 1
                                    if depth > 0 { inner.append(sc) }
                                    i += 1
                                    continue
                                }
                                inner.append(sc)
                                i += 1
                            }
                        }
                        guard depth == 0, let subTokens = tokenizeShell(inner) else { return nil }
                        flush()
                        tokens.append(contentsOf: subTokens)
                        inToken = true
                    } else if c == "`" {
                        // Recursively inspect backtick command substitution inside double quotes.
                        i += 1
                        var inner = ""
                        var subClosed = false
                        while i < n {
                            let sc = chars[i]
                            if sc == "\\" && i + 1 < n {
                                let next = chars[i + 1]
                                if next == "`" || next == "\\" || next == "$" {
                                    inner.append(next)
                                } else {
                                    inner.append("\\")
                                    inner.append(next)
                                }
                                i += 2
                                continue
                            }
                            if sc == "`" {
                                subClosed = true
                                i += 1
                                break
                            }
                            inner.append(sc)
                            i += 1
                        }
                        guard subClosed, let subTokens = tokenizeShell(inner) else { return nil }
                        flush()
                        tokens.append(contentsOf: subTokens)
                        inToken = true
                    } else {
                        cur.append(c)
                        i += 1
                    }
                }
                guard closed else { return nil }
            } else {
                inToken = true
                cur.append(ch)
                i += 1
            }
        }
        flush()
        return tokens
    }

    /// Validates Antigravity read-only filesystem tools (`read_file`, `view_file`, `list_dir`,
    /// `find_by_name`, `grep_search`, etc.) against explicit literal-path arguments so macOS paths
    /// with spaces, search queries containing apostrophes/quotes, and read-only roots (such as
    /// `~/.gemini/antigravity-cli/mcp` and reference OS sources) work without granting write access.
    static func authorizeAntigravityReadOnlyTool(
        name: String,
        input: [String: Any],
        workspace: URL,
        additionalReadRoots: [URL],
        deniedDirectories: [URL],
        requireAbsolutePath: Bool = false
    ) -> Bool {
        guard antigravityReadOnlyTools.contains(name) else { return false }
        let pathKey: String
        switch name {
        case "read_file": pathKey = "Path"
        case "view_file", "view_file_outline": pathKey = "AbsolutePath"
        case "view_code_item": pathKey = "File"
        case "list_dir": pathKey = "DirectoryPath"
        case "find_by_name": pathKey = "SearchDirectory"
        case "grep_search": pathKey = "SearchPath"
        default: return false
        }
        let targetKeys = literalPathKeys.filter { input[$0] != nil }
        guard targetKeys == [pathKey],
              let rawPath = input[pathKey] as? String,
              !rawPath.isEmpty,
              (!requireAbsolutePath || rawPath.hasPrefix("/") || rawPath.hasPrefix("~")),
              isPathAuthorized(rawPath, workspace: workspace, additionalWriteRoots: additionalReadRoots, deniedDirectories: deniedDirectories) else {
            return false
        }
        func isSafeRelativePattern(_ pattern: String) -> Bool {
            !pattern.contains("\0")
                && !pattern.hasPrefix("/")
                && !pattern.hasPrefix("~")
                && pattern != ".."
                && !pattern.contains("../")
                && !pattern.contains("/..")
        }
        for (key, value) in input where key != pathKey {
            if name == "grep_search", key == "Query" {
                guard let q = value as? String, !q.contains("\0") else { return false }
                continue
            }
            if (name == "grep_search" && key == "Includes")
                || (name == "find_by_name" && (key == "Pattern" || key == "Excludes" || key == "Extensions")) {
                if let s = value as? String {
                    guard isSafeRelativePattern(s) else { return false }
                } else if let arr = value as? [String] {
                    guard arr.allSatisfy(isSafeRelativePattern) else { return false }
                } else {
                    return false
                }
                continue
            }
            if argumentsEscapeAuthorizedRoots(value, workspace: workspace, additionalWriteRoots: additionalReadRoots, deniedDirectories: deniedDirectories) {
                return false
            }
        }
        return true
    }

    /// `write_file`'s source text is data, not another filesystem access. Validate its target using
    /// the CLI's explicit argument schema so a Cargo dependency path inside CodeContent is not rejected.
    static func authorizeAntigravityWriteFile(
        _ input: [String: Any], workspace: URL, additionalWriteRoots: [URL], deniedDirectories: [URL]
    ) -> Bool {
        // The live ACP request uses Path/Content. Never mix competing path fields.
        let (pathKey, contentKey) = input["Path"] != nil ? ("Path", "Content") : ("TargetFile", "CodeContent")
        let known: Set<String> = [pathKey, contentKey, "Overwrite", "Append"]
        guard Set(input.keys).isSubset(of: known),
              let target = input[pathKey] as? String,
              target.hasPrefix("/"), target == target.trimmingCharacters(in: .whitespacesAndNewlines),
              input[contentKey] is String,
              isPathAuthorized(target, workspace: workspace, additionalWriteRoots: additionalWriteRoots,
                               deniedDirectories: deniedDirectories) else { return false }
        for key in ["Overwrite", "Append"] {
            if let value = input[key], CFGetTypeID(value as CFTypeRef) != CFBooleanGetTypeID() { return false }
        }
        guard !((input["Overwrite"] as? Bool) == true && (input["Append"] as? Bool) == true) else { return false }
        return true
    }

    /// ACP edit_file carries literal code fragments and exactly one filesystem path.
    /// Reuse the write_file gate and require an existing, unaliased regular file.
    static func authorizeAntigravityEditFile(
        _ input: [String: Any], workspace: URL, additionalWriteRoots: [URL], deniedDirectories: [URL]
    ) -> Bool {
        func literalPair(_ pair: [String: Any]) -> Bool {
            guard Set(pair.keys) == ["Target", "Replacement"],
                  let target = pair["Target"] as? String, !target.isEmpty, !target.contains("\0"),
                  let replacement = pair["Replacement"] as? String, !replacement.contains("\0") else { return false }
            return true
        }
        if let edits = input["Edits"] as? [[String: Any]] {
            guard Set(input.keys) == ["Path", "Edits"], !edits.isEmpty, edits.allSatisfy(literalPair) else { return false }
        } else {
            guard literalPair(input.filter { $0.key != "Path" }) else { return false }
        }
        guard let path = input["Path"] as? String,
              authorizeAntigravityWriteFile(["Path": path, "Content": ""], workspace: workspace,
                  additionalWriteRoots: additionalWriteRoots, deniedDirectories: deniedDirectories),
              URL(fileURLWithPath: path).standardizedFileURL.resolvingSymlinksInPath().path == path,
              let attrs = try? FileManager.default.attributesOfItem(atPath: path),
              attrs[.type] as? FileAttributeType == .typeRegular,
              (attrs[.referenceCount] as? NSNumber)?.intValue == 1 else { return false }
        return true
    }

    /// Returns true if any path-like value inside `value` escapes the authorized roots or touches a denied directory.
    static func argumentsEscapeAuthorizedRoots(
        _ value: Any,
        workspace: URL,
        additionalWriteRoots: [URL],
        deniedDirectories: [URL],
        allowSystemBinaries: Bool = false
    ) -> Bool {
        let denied = normalizedDeniedRoots(deniedDirectories: deniedDirectories)
        let trim = CharacterSet(charactersIn: "\"'`;,[]{}")
        let redirPrefix = CharacterSet(charactersIn: "<>&0123456789")
        let pathEmbeddedSeparators = CharacterSet.whitespacesAndNewlines.union(CharacterSet(charactersIn: ";|&<>\"'`"))
        let embeddedSeparators = pathEmbeddedSeparators.union(CharacterSet(charactersIn: "()"))

        func singlePieceEscapes(_ rawPiece: String, requireExplicitPrefix: Bool = false) -> Bool {
            var c = rawPiece.trimmingCharacters(in: trim)
            if c.isEmpty || c.contains("://") { return false }
            if c.hasPrefix(">") || c.hasPrefix("<") || c.hasPrefix("1>") || c.hasPrefix("2>") || c.hasPrefix("&>") {
                c = String(c.drop(while: { ch in ch.unicodeScalars.allSatisfy { redirPrefix.contains($0) } })).trimmingCharacters(in: trim)
            }
            guard !c.isEmpty else { return false }
            let isExplicit = c.hasPrefix("/") || c.hasPrefix("~") || c == ".." || c.contains("../") || c.contains("/..")
            if isExplicit || (!requireExplicitPrefix && c.contains("/")) {
                if allowSystemBinaries && isAllowedSystemBinary(c, denied: denied) { return false }
                return !isPathAuthorized(c, workspace: workspace, additionalWriteRoots: additionalWriteRoots, deniedDirectories: deniedDirectories)
            }
            // Catch a bare filename inside workspace that is a symlink pointing outside authorized roots.
            let candidate = workspace.appendingPathComponent(c)
            if let attrs = try? FileManager.default.attributesOfItem(atPath: candidate.path),
               attrs[.type] as? FileAttributeType == .typeSymbolicLink {
                return !isPathAuthorized(c, workspace: workspace, additionalWriteRoots: additionalWriteRoots, deniedDirectories: deniedDirectories)
            }
            return false
        }

        func tokenEscapes(_ rawToken: String, depth: Int = 0) -> Bool {
            let trimmed = rawToken.trimmingCharacters(in: trim)
            if trimmed.isEmpty || trimmed.contains("://") { return false }
            let hasWhitespace = trimmed.contains(where: \.isWhitespace)
            let hasEmbeddedDelims = trimmed.unicodeScalars.contains { embeddedSeparators.contains($0) }
            if !hasWhitespace && !hasEmbeddedDelims {
                return singlePieceEscapes(trimmed)
            }
            // A quoted or escaped token containing whitespace or delimiters (for example a macOS path under
            // `~/Library/Application Support/Violet Agent/...` or an inline script `python3 -c 'open("/etc/passwd")'`).
            let startsLikeExplicitPath = trimmed.hasPrefix("/") || trimmed.hasPrefix("~")
            let wholeLooksLikePath = startsLikeExplicitPath
                || trimmed == ".." || trimmed.contains("../") || trimmed.contains("/..") || trimmed.contains("/")
            if startsLikeExplicitPath && !singlePieceEscapes(trimmed) {
                // Still inspect embedded sub-pieces after the leading path segment so strings like
                // `"/ws/ok /etc/passwd"` or `"/ws/ok;cat /etc/passwd"` cannot smuggle an outside path,
                // while preserving literal parentheses inside directory names like `My App (v2)/file.rs`.
                let pieces = trimmed.components(separatedBy: pathEmbeddedSeparators).filter { !$0.isEmpty }
                for piece in pieces.dropFirst() {
                    if singlePieceEscapes(piece, requireExplicitPrefix: true) { return true }
                    if let eq = piece.firstIndex(of: "=") {
                        let rhs = String(piece[piece.index(after: eq)...])
                        if singlePieceEscapes(rhs, requireExplicitPrefix: true) { return true }
                    }
                }
                return false
            }
            if !startsLikeExplicitPath && wholeLooksLikePath && singlePieceEscapes(trimmed) {
                return true
            }
            // If the quoted payload looks like a nested command containing quotes (e.g. `sh -c 'cat "/etc/passwd"'`),
            // recursively tokenize it when valid; otherwise fall back to scanning embedded sub-pieces.
            if depth < 2, (trimmed.contains("\"") || trimmed.contains("'")), let nested = tokenizeShell(trimmed) {
                for tok in nested {
                    if tokenEscapes(tok, depth: depth + 1) { return true }
                    if let eq = tok.firstIndex(of: "=") {
                        let rhs = String(tok[tok.index(after: eq)...])
                        if tokenEscapes(rhs, depth: depth + 1) { return true }
                    }
                }
                return false
            }
            let pieces = trimmed.components(separatedBy: embeddedSeparators).filter { !$0.isEmpty }
            for piece in pieces {
                if singlePieceEscapes(piece, requireExplicitPrefix: true) { return true }
                if let eq = piece.firstIndex(of: "=") {
                    let rhs = String(piece[piece.index(after: eq)...])
                    if singlePieceEscapes(rhs, requireExplicitPrefix: true) { return true }
                }
            }
            return false
        }

        func inspect(_ node: Any) -> Bool {
            if let s = node as? String {
                if s.contains("\0") { return true }
                guard let tokens = tokenizeShell(s) else { return true }
                for raw in tokens {
                    if let eq = raw.firstIndex(of: "=") {
                        let lhs = String(raw[..<eq])
                        let rhs = String(raw[raw.index(after: eq)...])
                        if tokenEscapes(lhs) || tokenEscapes(rhs) { return true }
                    } else if tokenEscapes(raw) {
                        return true
                    }
                }
                return false
            }
            if let d = node as? [String: Any] {
                for (key, val) in d {
                    if literalPathKeys.contains(key), let path = val as? String {
                        if path.contains("\0") { return true }
                        if !isPathAuthorized(path, workspace: workspace, additionalWriteRoots: additionalWriteRoots, deniedDirectories: deniedDirectories) {
                            return true
                        }
                        continue
                    }
                    if inspect(val) { return true }
                }
                return false
            }
            if let a = node as? [Any] { return a.contains(where: inspect) }
            return false
        }
        return inspect(value)
    }

    static func argumentsTouchDeniedPath(_ value: Any, workspace: URL, additionalWriteRoots: [URL], deniedDirectories: [URL]) -> Bool {
        argumentsEscapeAuthorizedRoots(value, workspace: workspace, additionalWriteRoots: additionalWriteRoots, deniedDirectories: deniedDirectories)
    }

    /// Default-deny tool gate for Claude Code `can_use_tool` permission callbacks.
    static func authorizeClaudeTool(
        name: String,
        input: [String: Any],
        mode: ClaudeToolMode,
        registeredMCPTools: Set<String>,
        workspace: URL,
        additionalWriteRoots: [URL],
        deniedDirectories: [URL]
    ) -> Bool {
        guard mode != .appAnswerer else { return false }
        if name.hasPrefix("mcp__violet__") {
            let tool = String(name.dropFirst("mcp__violet__".count))
            return registeredMCPTools.contains(tool)
        }
        guard mode == .macChatWorkspace || mode == .builder else { return false }
        if requiredPathTools.contains(name) {
            guard let path = (input["file_path"] as? String) ?? (input["path"] as? String),
                  isPathAuthorized(path, workspace: workspace, additionalWriteRoots: additionalWriteRoots, deniedDirectories: deniedDirectories) else {
                return false
            }
            return true
        }
        if optionalPathTools.contains(name) {
            if let path = (input["path"] as? String) ?? (input["directory"] as? String), !path.isEmpty {
                guard isPathAuthorized(path, workspace: workspace, additionalWriteRoots: additionalWriteRoots, deniedDirectories: deniedDirectories) else {
                    return false
                }
            } else if !isPathAuthorized(workspace.path, workspace: workspace, additionalWriteRoots: additionalWriteRoots, deniedDirectories: deniedDirectories) {
                return false
            }
            if let pattern = input["pattern"] as? String, !pattern.isEmpty {
                if pattern.hasPrefix("/") || pattern.hasPrefix("~") || pattern == ".." || pattern.contains("../") || pattern.contains("/..") {
                    return false
                }
            }
            return true
        }
        if name == "Bash" {
            guard mode == .builder else { return false }
            if (input["dangerouslyDisableSandbox"] as? Bool) == true { return false }
            guard let cmd = input["command"] as? String,
                  !cmd.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return false }
            return !argumentsEscapeAuthorizedRoots(
                cmd,
                workspace: workspace,
                additionalWriteRoots: additionalWriteRoots,
                deniedDirectories: deniedDirectories,
                allowSystemBinaries: true
            )
        }
        return false
    }
}
