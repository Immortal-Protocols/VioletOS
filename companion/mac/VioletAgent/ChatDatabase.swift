// One owner-visible conversation. The app keeps a ChatFile snapshot for the UI and
// phone protocol. Only changed messages cross the SQLite write boundary.
import Darwin
import Foundation
import SQLite3

final class ChatDatabase {
    enum Failure: Error { case storage, invalidHistory, staleWriter }
    private let db: OpaquePointer
    private let encode: JSONEncoder
    private let decode: JSONDecoder
    private var revision: Int64 = 0

    init(folder: URL) throws {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true,
                                                attributes: [.posixPermissions: 0o700])
        // Foundation preserves the /var alias on macOS. SQLite NOFOLLOW
        // checks every component, so canonicalize only the trusted parent.
        guard let parent = realpath(folder.path, nil) else { throw Failure.storage }
        defer { free(parent) }
        let path = String(cString: parent) + "/history.sqlite3"
        var connection: OpaquePointer?
        let flags = SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE | SQLITE_OPEN_NOFOLLOW
        guard sqlite3_open_v2(path, &connection, flags, nil) == SQLITE_OK, let connection else {
            sqlite3_close(connection)
            throw Failure.storage
        }
        db = connection
        (encode, decode) = ChatStore.coder()
        sqlite3_busy_timeout(db, 1000)
        try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: path)
        try execute("PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL; PRAGMA secure_delete=ON")
    }

    deinit { sqlite3_close(db) }

    private func execute(_ sql: String) throws {
        guard sqlite3_exec(db, sql, nil, nil, nil) == SQLITE_OK else { throw Failure.storage }
    }

    private func transaction<T>(_ body: () throws -> T) throws -> T {
        try execute("BEGIN IMMEDIATE")
        do {
            let value = try body()
            try execute("COMMIT")
            return value
        } catch {
            try? execute("ROLLBACK")
            throw error
        }
    }

    private enum Value { case text(String), integer(Int64), blob(Data), null }
    private func statement<T>(_ sql: String, _ body: (OpaquePointer) throws -> T) throws -> T {
        var raw: OpaquePointer?
        guard sqlite3_prepare_v2(db, sql, -1, &raw, nil) == SQLITE_OK, let raw else { throw Failure.storage }
        defer { sqlite3_finalize(raw) }
        return try body(raw)
    }

    private func bind(_ stmt: OpaquePointer, _ values: [Value]) throws {
        let copy = unsafeBitCast(-1, to: sqlite3_destructor_type.self)
        for (offset, value) in values.enumerated() {
            let i = Int32(offset + 1)
            let result: Int32
            switch value {
            case .text(let s):
                result = sqlite3_bind_text(stmt, i, s, Int32(s.utf8.count), copy)
            case .integer(let n): result = sqlite3_bind_int64(stmt, i, n)
            case .blob(let data):
                result = data.withUnsafeBytes { sqlite3_bind_blob(stmt, i, $0.baseAddress, Int32($0.count), copy) }
            case .null: result = sqlite3_bind_null(stmt, i)
            }
            guard result == SQLITE_OK else { throw Failure.storage }
        }
    }

    private func next(_ stmt: OpaquePointer) throws -> Bool {
        switch sqlite3_step(stmt) {
        case SQLITE_ROW: return true
        case SQLITE_DONE: return false
        default: throw Failure.storage
        }
    }

    private func run(_ sql: String, _ values: [Value]) throws {
        try statement(sql) { stmt in
            try bind(stmt, values)
            guard try !next(stmt) else { throw Failure.storage }
        }
    }

    private func data(_ stmt: OpaquePointer, _ i: Int32) throws -> Data {
        guard let p = sqlite3_column_blob(stmt, i) else { throw Failure.invalidHistory }
        return Data(bytes: p, count: Int(sqlite3_column_bytes(stmt, i)))
    }

    // Keep provider line IDs verbatim. Older providers can reuse an ID, so the
    // stable phone cursor (conversation, position) is the unique ordering key.
    private static let schema = """
        CREATE TABLE conversations(
            id TEXT PRIMARY KEY NOT NULL, active INTEGER NOT NULL, revision INTEGER NOT NULL,
            metadata BLOB NOT NULL, last_model BLOB, has_content INTEGER NOT NULL
        );
        CREATE UNIQUE INDEX one_active ON conversations(active) WHERE active=1;
        CREATE TABLE messages(
            row_id INTEGER PRIMARY KEY, conversation TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
            position INTEGER NOT NULL, line_id TEXT NOT NULL, mid TEXT, payload BLOB NOT NULL,
            UNIQUE(conversation, position)
        );
        CREATE INDEX by_line ON messages(conversation, line_id, position);
        CREATE INDEX by_mid ON messages(conversation, mid) WHERE mid IS NOT NULL;
        CREATE VIRTUAL TABLE words USING fts5(body, tokenize='trigram case_sensitive 1');
        INSERT INTO words(words,rank) VALUES('secure-delete',1);
        CREATE TRIGGER forget_words AFTER DELETE ON messages BEGIN
            DELETE FROM words WHERE rowid=old.row_id;
        END;
        PRAGMA user_version=1;
        """

    private func schemaVersion() throws -> Int64 {
        try statement("PRAGMA user_version") { stmt in
            guard try next(stmt) else { throw Failure.storage }
            let version = sqlite3_column_int64(stmt, 0)
            guard version == 0 || version == 1 else { throw Failure.invalidHistory }
            return version
        }
    }

    /// Recover a blocked switch without reading the former owner's payloads.
    func pendingOwnerIfInitialized() throws -> String? {
        if try schemaVersion() == 0 { return nil }
        return try statement("SELECT id,revision FROM conversations WHERE active=1") { stmt in
            guard try next(stmt), let id = String(data: try data(stmt, 0), encoding: .utf8),
                  ChatStore.validID(id) else { throw Failure.invalidHistory }
            revision = sqlite3_column_int64(stmt, 1)
            return id
        }
    }

    /// The migration closure runs only on a database without a committed schema.
    /// A bad source or interrupted import leaves the database uninitialized.
    func open(seed: () throws -> (ChatFile, ChatModelPick?)) throws -> (ChatFile, ChatModelPick?) {
        try transaction {
            if try schemaVersion() == 0 {
                let (file, model) = try seed()
                try execute(Self.schema)
                try insert(file, model: model)
                try changeLines(file, from: [])
            }
            return try statement("SELECT metadata,last_model,revision,id FROM conversations WHERE active=1") { stmt in
                guard try next(stmt) else { throw Failure.invalidHistory }
                var file = try decode.decode(ChatFile.self, from: data(stmt, 0))
                guard ChatStore.validID(file.id), Data(file.id.utf8) == (try data(stmt, 3)),
                      file.lines.isEmpty else { throw Failure.invalidHistory }
                let model = sqlite3_column_type(stmt, 1) == SQLITE_NULL ? nil :
                    try decode.decode(ChatModelPick.self, from: data(stmt, 1))
                revision = sqlite3_column_int64(stmt, 2)
                try statement("SELECT position,payload FROM messages WHERE conversation=? ORDER BY position") { rows in
                    try bind(rows, [.text(file.id)])
                    while try next(rows) {
                        guard sqlite3_column_int64(rows, 0) == file.lines.count else { throw Failure.invalidHistory }
                        file.lines.append(try decode.decode(ChatFile.Line.self, from: data(rows, 1)))
                    }
                }
                return (file, model)
            }
        }
    }

    private func metadata(_ file: ChatFile, model: ChatModelPick?) throws -> [Value] {
        var header = file
        header.lines = []
        return [.blob(try encode.encode(header)), try model.map { .blob(try encode.encode($0)) } ?? .null,
                .integer(file.lines.isEmpty && file.cards.isEmpty && file.mission == nil ? 0 : 1), .text(file.id)]
    }

    private func insert(_ file: ChatFile, model: ChatModelPick?) throws {
        try run("INSERT INTO conversations(metadata,last_model,has_content,id,active,revision) VALUES(?,?,?,?,1,0)",
                metadata(file, model: model))
    }

    func save(_ file: ChatFile, previous: ChatFile, model: ChatModelPick?) throws {
        try transaction {
            try run("""
                UPDATE conversations SET metadata=?, last_model=?, has_content=?, revision=revision+1
                WHERE id=? AND active=1 AND revision=?
                """, metadata(file, model: model) + [.integer(revision)])
            guard sqlite3_changes(db) == 1 else { throw Failure.staleWriter }
            if file.lines != previous.lines { try changeLines(file, from: previous.lines) }
        }
        revision += 1
    }

    /// Clear removes the former messages. A change of account retires the
    /// previous owner's records without loading them into the new session.
    func rotate(from old: String, to fresh: ChatFile, model: ChatModelPick?, clearing: Bool) throws {
        try transaction {
            let operation = clearing ? "DELETE FROM conversations" : "UPDATE conversations SET active=0"
            try run(operation + " WHERE id=? AND active=1 AND revision=?", [.text(old), .integer(revision)])
            guard sqlite3_changes(db) == 1 else { throw Failure.staleWriter }
            try insert(fresh, model: model)
        }
        revision = 0
    }

    private static func folded(_ text: String) -> String {
        text.lowercased().precomposedStringWithCanonicalMapping.replacingOccurrences(of: "\0", with: " ")
    }

    private func changeLines(_ file: ChatFile, from old: [ChatFile.Line]) throws {
        if old.count > file.lines.count {
            try run("DELETE FROM messages WHERE conversation=? AND position>=?",
                    [.text(file.id), .integer(Int64(file.lines.count))])
        }
        try statement("INSERT INTO messages(conversation,position,line_id,mid,payload) VALUES(?,?,?,?,?)") { line in
            try statement("INSERT INTO words(rowid,body) VALUES(?,?)") { words in
                for (i, item) in file.lines.enumerated() {
                    if i < old.count {
                        if item == old[i] { continue }
                        try run("DELETE FROM messages WHERE conversation=? AND position=?", [.text(file.id), .integer(Int64(i))])
                    }
                    try bind(line, [.text(file.id), .integer(Int64(i)), .text(item.id),
                                    item.mid.map(Value.text) ?? .null, .blob(try encode.encode(item))])
                    guard try !next(line) else { throw Failure.storage }
                    let rowID = sqlite3_last_insert_rowid(db)
                    sqlite3_reset(line)
                    try bind(words, [.integer(rowID), .text(Self.folded(item.text))])
                    guard try !next(words) else { throw Failure.storage }
                    sqlite3_reset(words)
                }
            }
        }
    }

    /// Narrow the candidates with a literal trigram phrase or exact ID. Swift
    /// verifies the full query and sharing predicate before counting a result.
    func search(in file: ChatFile, lineID: String?, terms: [String], accepts: (ChatFile.Line) -> Bool) throws -> [ChatFile.Line] {
        var source = "messages m"
        var predicate = ""
        var values: [Value] = [.text(file.id), .integer(revision)]
        if let lineID {
            predicate = "AND m.line_id=?"
            values.append(.text(lineID))
        } else if let term = terms.map(Self.folded).max(by: { $0.unicodeScalars.count < $1.unicodeScalars.count }),
                  term.unicodeScalars.count >= 3 {
            // Start at FTS hits, then look up each message by rowid. An IN
            // subquery can instead scan every position to satisfy ORDER BY.
            source = "words CROSS JOIN messages m ON m.row_id=words.rowid"
            predicate = "AND words MATCH ?"
            values.append(.text("\"" + term.replacingOccurrences(of: "\"", with: "\"\"") + "\""))
        }
        // The revision pins these positions to the snapshot used by the UI.
        // Sorting only integers avoids duplicating large message bodies.
        return try statement("""
            SELECT m.position FROM \(source) JOIN conversations c ON c.id=m.conversation
            WHERE c.active=1 AND m.conversation=? AND c.revision=? \(predicate)
            ORDER BY m.position DESC
            """) { stmt in
            try bind(stmt, values)
            var matches = [ChatFile.Line]()
            while matches.count < 12, try next(stmt) {
                let index = Int(sqlite3_column_int64(stmt, 0))
                guard file.lines.indices.contains(index) else { throw Failure.invalidHistory }
                let item = file.lines[index]
                if accepts(item) { matches.append(item) }
            }
            return matches.reversed()
        }
    }
}
