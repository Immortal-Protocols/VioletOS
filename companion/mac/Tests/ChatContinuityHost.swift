// Compile with VioletAgent/{AgentIsolation,BuildPlace,TaskLifecycle,ChatDatabase,UnifiedChatStore,PhoneChats}.swift.
import Foundation

@main
enum ChatContinuityHost {
    static func main() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: root) }

        let store = ChatStore(folder: root)
        let id = store.ensureConversation()
        let boundary = Date(timeIntervalSince1970: 1000)
        let now = boundary.addingTimeInterval(10)
        let allowed: (Date?) -> Bool = { ($0 ?? .distantPast) >= boundary }
        var rows = [
            ChatFile.Line(id: "prior", user: true, text: "orbit private", at: now,
                          saidAt: boundary.addingTimeInterval(-1)),
            ChatFile.Line(id: "original", user: true, text: "Orbit tint #ab12cd", at: now)
        ]
        for i in 0..<1000 {
            rows.append(ChatFile.Line(id: "m\(i)", user: i.isMultiple(of: 2),
                                      text: "violet 🪐 project discussion turn \(i)", at: now))
        }
        store.setLines(rows, chat: id)
        let opened = ChatStore(folder: root)
        let saved = opened.current?.lines ?? []
        precondition(saved == rows, "history changed on restart")
        let context = ChatStore.context(saved.map { SavedLine(user: $0.user, text: $0.text) })
        precondition(context.count <= 24_000 && !context.contains("#ab12cd"))
        precondition(context.hasSuffix("Me: \(rows[1000].text)\nYou: \(rows[1001].text)"))
        precondition(opened.search("TINT  orbit", mayShare: allowed) == [rows[1]])
        precondition(opened.search("", lineID: "original", mayShare: allowed) == [rows[1]])
        precondition(opened.search("orbit", mayShare: allowed) == [rows[1]])
        precondition(opened.search("", lineID: "prior", mayShare: allowed).isEmpty)
        precondition(opened.search("project", mayShare: allowed) == Array(rows.suffix(12)))

        opened.deleteCurrent()
        let cleared = ChatStore(folder: root)
        precondition(cleared.currentID != nil && cleared.currentID != id)
        precondition(cleared.current?.lines.isEmpty == true)
        precondition(cleared.search("orbit", mayShare: { _ in true }).isEmpty)
        precondition(cleared.search("", lineID: "original", mayShare: { _ in true }).isEmpty)
        precondition(cleared.file(id) == nil, "retired conversation loaded after clear")
        print("ChatContinuityHost passed: 1002 lines, \(context.count) context characters, search and clear across restart")
    }
}
