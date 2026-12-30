// Focused owner persistence, generated file and editable-project coverage. No providers or devices.
import Foundation

@main enum GeneralFilesHost {
    struct Failure: Error { let reason: String }
    static func check(_ value: @autoclosure () throws -> Bool, _ reason: String) throws {
        if try !value() { throw Failure(reason: reason) }
    }

    static func main() throws {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try fm.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: root) }
        let store = ChatStore(folder: root)
        let owner = store.ensureConversation()
        let folders = ChatFolders(chat: store.folder(of: owner)!, work: nil)
        let general = folders.generalFiles
        try check(!fm.fileExists(atPath: folders.general.path), "eager storage")
        let text = ["action": "save", "name": "plan.txt", "text": "radio"]
        let reply = try general.perform(text) { _, _ in throw Failure(reason: "unexpected project") }
        try check(reply.contains("plan.txt"), "missing saved filename")
        let binary = ["action": "save", "name": "plan.txt", "dataBase64": Data("later".utf8).base64EncodedString()]
        _ = try general.perform(binary) { _, _ in throw Failure(reason: "unexpected project") }
        let plan = folders.general.appendingPathComponent("plan.txt")
        try check(Data(contentsOf: plan) == Data("radio".utf8), "overwrote earlier file")
        try check(Data(contentsOf: folders.general.appendingPathComponent("plan 2.txt")) == Data("later".utf8), "collision")
        try check(!fm.fileExists(atPath: folders.attachments.path), "automatic upload staging")
        let staging = ChatFiles(folder: folders.attachments)
        let repeated = try general.share([plan, plan], staging: staging).get()
        try check(repeated.count == 2 && repeated[0] != repeated[1], "repeat attachment")
        store.deleteCurrent()
        let reopened = ChatStore(folder: root)
        try check(reopened.currentID != owner && reopened.current?.generalOwnerID == owner, "lost General on clear")
        _ = reopened.beginAccountBoundary()
        let next = ChatStore(folder: root)
        try check(next.current?.generalOwnerID == nil && next.currentID != owner, "owner crossed boundary")
        let first = UUID(), second = UUID()
        let projects = [(first, "Christmas Radio", "radio1"), (second, "Christmas Radio", "radio2")]
        try check(!ChatFiles.selectedProject(first, in: "Use this in Christmas Radio", candidates: projects), "guessed title")
        try check(!ChatFiles.selectedProject(second, in: "Use radio1 or radio2", candidates: projects), "guessed package")
        try check(!ChatFiles.selectedProject(first, in: "Which?\nFiles added to this chat:\n- /radio1/art.png", candidates: projects), "attachment chose project")
        try check(ChatFiles.selectedProject(second, in: "Use radio2", candidates: projects), "explicit destination")
        try check(ChatFiles.selectedProject(first, in: "Use " + first.uuidString.lowercased(), candidates: projects), "exact ID")
        // Only this message can select the file and the project. A previous
        // attachment, a similar basename or a project named in a path is insufficient.
        let radio = [(first, "Radio", "radio1"), (second, "News", "news2")]
        let logo = try general.save(text: "art", named: "logo.png")
        let attached = try general.share([logo], staging: staging).get()[0]
        let footer = "\n\nFiles added to this chat:\n- "
        func permits(_ request: String, _ name: String = "logo.png") -> Bool {
            guard let destination = try? general.copyRequest(request, named: name, staging: staging) else { return false }
            return ChatFiles.selectedProject(first, in: destination, candidates: radio)
        }
        for text in ["Remember mylogo.png", "How is Radio?", "Move mylogo.png to Radio", "Move logo.png.bak to Radio",
                     "Use their-logo.png for Radio", "Use /outside/logo.png for Radio", "Move LOGO.png to Radio",
                     "Use this in Radio" + footer + "/outside/logo.png", "Use this" + footer + attached.path,
                     "Use logo.png for Radio or News", "Use logo.png for radio10", "Use logo.png for radio1-beta",
                     "Use logo.png for /other/radio1", "Use logo.png for unrelated"] {
            try check(!permits(text), "unrelated file or project authorized by \(text)")
        }
        try check(!permits("Copy Radio.png", "Radio.png"), "filename selected a project")
        try check(permits("Copy logo.png to Radio"), "exact filename")
        try check(permits("Radio should use logo.png."), "sentence punctuation")
        try check(permits("Use “holiday [1].png” for Radio", "holiday [1].png"), "quoted filename")
        try check(permits("Use this in Radio" + footer + attached.path), "explicit staged attachment")
        try check(permits("Use this in radio1" + footer + logo.path), "explicit General attachment")
        // A quote is one name, never a source and destination inferred from its parts.
        for (left, right) in [("“", "”"), ("‘", "’"), ("\"", "\""), ("'", "'"), ("`", "`")] {
            let holiday = left + "holiday logo.png" + right
            let radioName = left + "Radio logo.png" + right
            try check(!permits("Use " + holiday + " in Radio"), "quoted suffix selected a different file")
            try check(!permits("Use " + radioName), "quoted filename supplied both file and project")
            try check(!permits("Use " + radioName, "Radio logo.png"), "quoted name supplied project")
            try check(!permits("Use " + radioName + footer + attached.path), "footer unmasked a project")
            try check(permits("Use " + holiday + " in Radio", "holiday logo.png"), "whole quoted name rejected")
        }
        for name in ["holiday logo.png", "Radio logo.png"] {
            _ = try general.save(text: "another file", named: name)
        }
        try check(!permits("Use holiday logo.png in Radio"), "short suffix eclipsed longer General name")
        try check(!permits("Use Radio logo.png"), "project inferred from unquoted filename")
        try check(!permits("Use Radio logo.png" + footer + attached.path), "unquoted filename chose a project")
        try check(permits("Use holiday logo.png in Radio", "holiday logo.png"), "full unquoted name")
        try check(permits("Use “logo.png” in Radio"), "explicit short name")
        try check(permits("Use logo.png in Radio"), "unambiguous short name")
        // Mask overlapping names even where the longer spelling cannot authorize a copy.
        for request in ["Use radio logo.png", "Use RADIO logo.png for Radio",
                        "Use /tmp/Radio logo.png for Radio", "Use /tmp/radio logo.png for Radio",
                        "Use /tmp/Radio logo.png.bak for Radio"] {
            try check(!permits(request), "case or path selected short filename: " + request)
            try check(!permits(request, "Radio logo.png"), "nonliteral long filename: " + request)
        }
        try check(!permits("Use radio logo.png for Radio", "radio logo.png"), "tool supplied a case alias")
        try check(!permits("Use radio logo.png" + footer + attached.path), "case variant chose project via footer")
        try check(!permits("Use /tmp/“Radio logo.png” for Radio", "Radio logo.png"), "quoted path")
        try check(permits("Use Radio logo.png in Radio", "Radio logo.png"), "explicit longer name")
        try check(permits("Use “Radio logo.png” in radio1", "Radio logo.png"), "quoted longer name")
        try check(permits("Use logo.png in Radio"), "short name with separate project")
        try check(permits("Use this for Radio" + footer + attached.path), "exact attachment after collision")
        print("GeneralFilesHost: ok")
    }
}
