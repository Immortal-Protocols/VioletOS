// The app-question server is a stdio child just like Codex. Hold replies until the
// next phone starts so cancellations hit the real JSON-RPC dispatch path.
import Foundation

// No Chariot credentials are used by the synthetic child.
enum AgentSetupTool {
    static func withoutChariot(_ environment: [String: String]) -> [String: String] { environment }
}

enum AppModelCodexHost {
    static func run() throws {
        let fm = FileManager.default
        let work = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? fm.removeItem(at: work) }
        let login = CodexLogin(home: work, binary: URL(fileURLWithPath: CommandLine.arguments[0]).standardizedFileURL.path)
        let model = CodexAnswerer(login: login, workspace: work, log: { _ in })
        defer { model.stop() }
        func wait(_ predicate: () -> Bool) {
            let deadline = Date().addingTimeInterval(5)
            while !predicate(), Date() < deadline { RunLoop.main.run(until: Date().addingTimeInterval(0.01)) }
            precondition(predicate())
        }
        func ask(_ name: String, done: @escaping (Result<String, AppModelError>) -> Void) -> () -> Void {
            model.answer(AppQuestion(app: "test", system: "", prompt: name, images: [], schema: nil, maxTokens: nil), done: done)
        }
        let cancelA = ask("alpha") { _ in preconditionFailure("Cancelled thread returned a result") }
        wait { fm.fileExists(atPath: work.appendingPathComponent("thread-A").path) }
        cancelA()
        let cancelB = ask("bravo") { _ in preconditionFailure("Cancelled turn returned a result") }
        wait { fm.fileExists(atPath: work.appendingPathComponent("turn-B").path) }
        cancelB()
        var reply: String?
        _ = ask("charlie") { reply = try? $0.get() }
        wait { reply != nil }
        precondition(reply == "charlie")

        // A wrong active profile must fail before sending a phone's input.
        var rejected: AppModelError?
        _ = ask("private") { if case .failure(let error) = $0 { rejected = error } }
        wait { rejected != nil }
        precondition(rejected?.message == AppQuestionPermissions.failure)
    }

    static func serve() {
        let profile = AppQuestionPermissions.id
        let arguments = CommandLine.arguments
        precondition(AppQuestionPermissions.arguments.allSatisfy { arguments.contains($0) })
        var features = Dictionary(uniqueKeysWithValues: AppQuestionPermissions.disabledFeatures.map { ($0, false) })
        features["skip_host_skill_discovery"] = true
        let config: [String: Any] = ["default_permissions": profile, "permissions": [profile: ["filesystem": [":root": "deny"],
                                     "network": ["enabled": false]]], "features": features, "project_doc_max_bytes": 0,
                                     "web_search": "disabled", "mcp_servers": [String: Any]()]
        precondition(AppQuestionPermissions.verified(config))
        precondition(!AppQuestionPermissions.verified(config.merging(["mcp_servers": ["private": ["enabled": true]]]) { _, b in b }))
        func send(_ o: [String: Any]) {
            let data = try! JSONSerialization.data(withJSONObject: o)
            FileHandle.standardOutput.write(data + Data("\n".utf8))
        }
        func respond(_ id: Int, _ result: [String: Any]) { send(["id": id, "result": result]) }
        func started(_ id: Int, _ name: String, active: String) {
            respond(id, ["thread": ["id": name], "activePermissionProfile": ["id": active], "runtimeWorkspaceRoots": []])
        }
        var threads = 0
        var heldThread = 0
        var heldTurn = 0
        while let line = readLine(), let request = try? JSONSerialization.jsonObject(with: Data(line.utf8)) as? [String: Any] {
            guard let id = request["id"] as? Int else { continue }
            let params = request["params"] as? [String: Any] ?? [:]
            switch request["method"] as? String {
            case nil:
                precondition(id == 1000 && request["error"] is [String: Any])
                send(["method": "turn/completed", "params": ["threadId": "C", "turn": ["id": "turn-C", "status": "completed"]]])
            case "initialize", "turn/interrupt": respond(id, [:])
            case "account/read": respond(id, ["account": ["type": "chatgpt"]])
            case "model/list": respond(id, ["data": []])
            case "config/read": respond(id, ["config": config])
            case "thread/start":
                precondition(params["permissions"] as? String == profile && params["ephemeral"] as? Bool == true)
                precondition(params["environments"] as? [String] == [] && params["runtimeWorkspaceRoots"] as? [String] == [])
                precondition(params["dynamicTools"] as? [String] == [])
                threads += 1
                switch threads {
                case 1:
                    heldThread = id
                    FileManager.default.createFile(atPath: "thread-A", contents: nil)
                case 2:
                    started(id, "B", active: profile)
                    started(heldThread, "A", active: profile)
                case 3: started(id, "C", active: profile)
                case 4: started(id, "D", active: "other")
                default: preconditionFailure()
                }
            case "turn/start":
                let thread = params["threadId"] as! String
                precondition(params["permissions"] as? String == profile && params["environments"] as? [String] == [])
                if thread == "B" {
                    heldTurn = id
                    FileManager.default.createFile(atPath: "turn-B", contents: nil)
                } else {
                    precondition(thread == "C")
                    send(["id": heldTurn, "error": ["code": -32000, "message": "late B failure"]])
                    respond(id, ["turn": ["id": "turn-C"]])
                    for (key, text) in [("C", "charlie"), ("B", "stale B message")] {
                        send(["method": "item/completed", "params": ["threadId": key, "item": ["type": "agentMessage", "id": key, "text": text]]])
                    }
                    send(["method": "turn/completed", "params": ["threadId": "B", "turn": ["id": "turn-B", "status": "completed"]]])
                    send(["id": 1000, "method": "item/tool/requestUserInput", "params": ["threadId": "C"]])
                }
            default: preconditionFailure("Unexpected method")
            }
        }
    }
}
