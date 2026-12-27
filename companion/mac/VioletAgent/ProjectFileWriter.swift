// Host mediated project edits. Codex itself retains the deny-all writer profile.
import Foundation
import CryptoKit

final class ProjectFileWriter {
    enum Failure: Error, LocalizedError {
        case unsafe, changed, invalid, ambiguous, unchanged
        var errorDescription: String? {
            switch self {
            case .unsafe: return "Only this staged project's source files can be accessed."
            case .changed: return "The file changed. Read it again before editing."
            case .invalid: return "Use a bounded read, or an exact text edit with the current sha256."
            case .ambiguous: return "The old text must occur exactly once. Read a more specific region."
            case .unchanged: return "The assistant did not save a project change. Existing files were preserved. Try again."
            }
        }
    }
    let root: URL
    private let sourcePrefix: String
    private var paths: Set<String>
    private let initialHashes: [String: String]
    init(root: URL, source: BuildCardSource, files: [String: Data]) {
        self.root = root.standardizedFileURL
        sourcePrefix = source.directory + "/"
        paths = Set(files.keys)
        initialHashes = files.mapValues(Self.hash)
    }
    static let tool: [String: Any] = ["name": "project_file", "description": "Read and edit the staged project's actual files. List returns at most 100 paths and sizes; offset pages through them. Search finds a literal text and returns bounded excerpts with byte offsets. Read returns at most 16000 bytes starting at byte offset, plus sha256 and nextOffset. Edit replaces exactly one oldText occurrence using the sha256 from read; Write uses an empty sha256 string to create a new file, or the current sha256 to replace a small file. Prefer exact edits to rewriting files. Never return code as your answer.",
        "inputSchema": ["type": "object", "properties": [
            "operation": ["type": "string", "enum": ["list", "read", "search", "edit", "write"]],
            "path": ["type": "string"], "offset": ["type": "integer"],
            "query": ["type": "string"], "sha256": ["type": "string"], "oldText": ["type": "string"], "text": ["type": "string"]
        ], "required": ["operation"], "additionalProperties": false]]
    static let instruction = """
    Edit the actual staged project with project_file. Start by listing its files; read relevant regions as needed.
    The current files, including pending owner edits, are authoritative. Preserve behavior, dependencies, metadata,
    credits and assets; apply only the requested change. Use sha256 checked exact edits. Do not recreate the app
    from an example or return a complete source file. Finish with a short description after saving your edits.
    The host compiles and checkpoints these files, then handles the approved destination. You cannot run commands,
    install, publish, access other projects or access the network. If compilation fails, edit the same files to fix it.
    """
    func perform(_ args: [String: Any]) throws -> String {
        let result: [String: Any]
        switch args["operation"] as? String {
        case "list":
            let offset = (args["offset"] as? Int) ?? 0
            guard offset >= 0, offset <= paths.count else { throw Failure.invalid }
            let end = min(offset + 100, paths.count)
            result = ["nextOffset": end, "complete": end == paths.count, "files": try paths.sorted()[offset..<end].map { path -> [String: Any] in
                let data = try read(path)
                return ["path": path, "bytes": data.count]
            }]
        case "read":
            guard let path = args["path"] as? String else { throw Failure.invalid }
            let data = try read(path), offset = (args["offset"] as? Int) ?? 0
            guard offset >= 0, offset <= data.count else { throw Failure.invalid }
            let end = min(offset + 16_000, data.count)
            result = ["path": path, "sha256": Self.hash(data), "bytes": data.count,
                      "offset": offset, "nextOffset": end, "complete": end == data.count,
                      "text": String(decoding: data[offset..<end], as: UTF8.self)]
        case "search":
            guard let path = args["path"] as? String, let query = args["query"] as? String,
                  !query.isEmpty, query.utf8.count <= 1024 else { throw Failure.invalid }
            let data = try read(path), needle = Data(query.utf8)
            var offset = (args["offset"] as? Int) ?? 0
            guard offset >= 0, offset <= data.count else { throw Failure.invalid }
            var matches: [[String: Any]] = []
            while matches.count < 20, let range = data.range(of: needle, in: offset..<data.count) {
                let begin = max(0, range.lowerBound - 160), end = min(data.count, range.upperBound + 160)
                matches.append(["offset": range.lowerBound, "text": String(decoding: data[begin..<end], as: UTF8.self)])
                offset = range.upperBound
            }
            result = ["sha256": Self.hash(data), "matches": matches, "nextOffset": offset,
                      "complete": data.range(of: needle, in: offset..<data.count) == nil]
        case "edit", "write":
            guard let path = args["path"] as? String, let text = args["text"] as? String,
                  text.utf8.count <= 1 << 20 else { throw Failure.invalid }
            let url = try checked(path, creating: true)
            let exists = FileManager.default.fileExists(atPath: url.path)
            let previous = exists ? try read(path) : Data()
            guard args["sha256"] as? String == (exists ? Self.hash(previous) : "") else { throw Failure.changed }
            let replacement: Data
            if args["operation"] as? String == "edit" {
                guard let old = args["oldText"] as? String, !old.isEmpty,
                      let current = String(data: previous, encoding: .utf8) else { throw Failure.invalid }
                let parts = current.components(separatedBy: old)
                guard parts.count == 2 else { throw Failure.ambiguous }
                replacement = Data((parts[0] + text + parts[1]).utf8)
            } else { replacement = Data(text.utf8) }
            guard replacement.count <= 8 << 20 else { throw Failure.invalid }
            try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
            _ = try checked(path, creating: true)
            try replacement.write(to: url, options: .atomic)
            paths.insert(path)
            result = ["path": path, "sha256": Self.hash(replacement), "bytes": replacement.count, "saved": true]
        default: throw Failure.invalid
        }
        return String(decoding: try JSONSerialization.data(withJSONObject: result, options: [.sortedKeys]), as: UTF8.self)
    }
    /// Verify actual staged bytes, rather than trusting tool calls or completion prose.
    /// An identical write or edits reverted within the turn are still a no-op.
    func requireChanges() throws {
        for path in paths {
            if initialHashes[path] != Self.hash(try read(path)) { return }
        }
        throw Failure.unchanged
    }
    private func read(_ path: String) throws -> Data {
        let url = try checked(path)
        guard let size = try FileManager.default.attributesOfItem(atPath: url.path)[.size] as? NSNumber,
              size.intValue <= 8 << 20 else { throw Failure.invalid }
        return try Data(contentsOf: url)
    }
    private func checked(_ path: String, creating: Bool = false) throws -> URL {
        guard ProjectHistory.sourcePathAllowed(path), paths.contains(path) || (creating && path.hasPrefix(sourcePrefix)) else { throw Failure.unsafe }
        var node = root
        for component in [""] + path.split(separator: "/").map(String.init) {
            if !component.isEmpty { node.appendPathComponent(component) }
            if let attrs = try? FileManager.default.attributesOfItem(atPath: node.path) {
                guard let type = attrs[.type] as? FileAttributeType,
                      type == .typeDirectory || (node.path == root.appendingPathComponent(path).path && type == .typeRegular),
                      (attrs[.referenceCount] as? NSNumber)?.intValue ?? 1 <= 1 || type == .typeDirectory else { throw Failure.unsafe }
            } else if !creating { throw Failure.unsafe }
        }
        guard node.resolvingSymlinksInPath().path == node.path else { throw Failure.unsafe }
        return node
    }
    static func hash(_ data: Data) -> String { SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined() }
}
