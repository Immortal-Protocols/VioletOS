// Focused regression test for Codex("builder", ...) launch arguments and strict
// permissions: verifies web_search="disabled" is passed alongside the direct-tools
// catalog so Codex 0.167.1 does not emit the reserved `web.run` function schema
// rejected with HTTP 400 by gpt-6.2-sol, while preserving all folder denials,
// workspace/OS write roots, offline network policy, and dynamic tool calls.
import Foundation

enum AgentSetupTool {
    static func withoutChariot(_ environment: [String: String]) -> [String: String] { environment }
}

private func serveFakeCodex() -> Never {
    let args = CommandLine.arguments
    if args.dropFirst().first == "debug" && args.dropFirst(2).first == "models" {
        let payload = """
        {"models":[{"slug":"gpt-6.2-sol","tool_mode":"code_mode_only","web_search_tool_type":"text_and_image","supports_search_tool":true}]}
        """
        FileHandle.standardOutput.write(Data(payload.utf8))
        exit(0)
    }
    precondition(args.dropFirst().first == "app-server", "expected app-server")
    precondition(args.contains("--strict-config"), "expected --strict-config")
    precondition(args.contains("default_permissions=\"violet_phone_builder\""), "expected default_permissions")
    precondition(args.contains("web_search=\"disabled\""), "expected web_search=disabled to prevent reserved web.run HTTP 400")

    let profileArg = args.first { $0.hasPrefix("permissions.violet_phone_builder=") }
    precondition(profileArg != nil, "expected builder permission profile")
    precondition(profileArg!.contains("extends = \":workspace\""), "expected :workspace extends")
    precondition(profileArg!.contains("network = { enabled = false }"), "expected offline builder profile")
    precondition(profileArg!.contains(".chariot\" = \"deny\""), "expected ~/.chariot denied")
    precondition(profileArg!.contains("/Codex\" = \"deny\""), "expected Codex home denied")
    precondition(profileArg!.contains("/phones\" = \"deny\""), "expected phones root denied")
    precondition(profileArg!.contains("/phone-a/workspace\" = \"write\""), "expected workspace writable")
    precondition(profileArg!.contains("/os-workspace\" = \"write\""), "expected os-workspace writable")

    let catalogArg = args.first { $0.hasPrefix("model_catalog_json=") }
    precondition(catalogArg != nil && catalogArg!.contains(CodexDirectTools.fileName), "expected direct-tools model_catalog_json")

    func send(_ o: [String: Any]) {
        let data = try! JSONSerialization.data(withJSONObject: o)
        FileHandle.standardOutput.write(data + Data("\n".utf8))
    }
    func respond(_ id: Int, _ result: [String: Any]) { send(["id": id, "result": result]) }

    let threadID = "thread-builder-1413"
    while let line = readLine(),
          let request = try? JSONSerialization.jsonObject(with: Data(line.utf8)) as? [String: Any] {
        let method = request["method"] as? String
        if let id = request["id"] as? Int, method == nil {
            precondition(id == 900)
            let result = request["result"] as? [String: Any]
            precondition(result?["success"] as? Bool == true)
            send(["method": "item/completed", "params": ["threadId": threadID, "item": [
                "type": "agentMessage", "id": "msg-1", "text": "Installed Mint Tap."
            ]]])
            send(["method": "turn/completed", "params": ["threadId": threadID, "turn": [
                "id": "turn-1", "status": "completed"
            ]]])
            continue
        }
        guard let id = request["id"] as? Int else { continue }
        let params = request["params"] as? [String: Any] ?? [:]
        switch method {
        case "initialize":
            respond(id, ["userAgent": "codex-cli 0.167.1"])
        case "account/read":
            respond(id, ["account": ["type": "chatgpt", "email": "owner@example.com"]])
        case "model/list":
            respond(id, ["data": [["id": "gpt-6.2-sol", "isDefault": true, "serviceTiers": [["id": "ultrafast"]]]]])
        case "thread/start":
            precondition(params["permissions"] as? String == "violet_phone_builder")
            precondition(params["ephemeral"] as? Bool == true)
            let tools = params["dynamicTools"] as? [[String: Any]] ?? []
            precondition(tools.contains(where: { $0["name"] as? String == "install_app" }))
            let roots = params["runtimeWorkspaceRoots"] as? [String] ?? []
            precondition(roots.count == 2)
            respond(id, [
                "thread": ["id": threadID],
                "activePermissionProfile": ["id": "violet_phone_builder"],
                "runtimeWorkspaceRoots": roots,
            ])
        case "turn/start":
            precondition(params["permissions"] as? String == "violet_phone_builder")
            respond(id, ["turn": ["id": "turn-1"]])
            send([
                "id": 900,
                "method": "item/tool/call",
                "params": [
                    "threadId": threadID,
                    "tool": "install_app",
                    "arguments": ["name": "minttap", "title": "Mint Tap", "path": "build/minttap"],
                ],
            ])
        default:
            preconditionFailure("Unexpected method \(method ?? "<nil>")")
        }
    }
    exit(0)
}

@main
enum CodexBuilderPermissionsHost {
    static func main() throws {
        let first = CommandLine.arguments.dropFirst().first
        if first == "app-server" || first == "debug" {
            serveFakeCodex()
        }
        // Hard recursion guard: never re-enter test harness from a child process.
        if ProcessInfo.processInfo.environment["VIOLET_BUILDER_TEST_CHILD"] == "1" {
            fputs("Unexpected child invocation\n", stderr)
            exit(2)
        }
        setenv("VIOLET_BUILDER_TEST_CHILD", "1", 1)

        let fm = FileManager.default
        let root = fm.temporaryDirectory.appendingPathComponent("codex-builder-1413-" + UUID().uuidString)
        let codexHome = root.appendingPathComponent("Codex")
        let phonesDir = root.appendingPathComponent("phones")
        let workspace = phonesDir.appendingPathComponent("phone-a/workspace")
        let osWorkspace = root.appendingPathComponent("os-workspace")
        try fm.createDirectory(at: codexHome, withIntermediateDirectories: true)
        try fm.createDirectory(at: workspace, withIntermediateDirectories: true)
        try fm.createDirectory(at: osWorkspace, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: root) }

        let selfBin = URL(fileURLWithPath: CommandLine.arguments[0]).standardizedFileURL.path
        let login = CodexLogin(home: codexHome, binary: selfBin)
        let tools: [[String: Any]] = [[
            "type": "function",
            "name": "install_app",
            "description": "Install an app on the phone.",
            "inputSchema": [
                "type": "object",
                "properties": [
                    "name": ["type": "string"],
                    "title": ["type": "string"],
                    "path": ["type": "string"],
                ],
                "required": ["name", "title", "path"],
            ],
        ]]
        let codex = Codex("builder", workspace: workspace, instructions: "Build apps.", tools: tools)
        codex.deniedDirectories = [phonesDir, codexHome]
        codex.additionalWriteRoots = [osWorkspace]

        var readyError: String? = "pending"
        var toolCalled: String?
        var turnCompleted: Bool?

        codex.onTool = { name, args, done in
            toolCalled = name
            precondition(args["name"] as? String == "minttap")
            done(["success": true, "contentItems": [["type": "inputText", "text": "Installed Mint Tap."]]])
        }
        codex.onTurnEnd = { ok in turnCompleted = ok }
        codex.start(login: login, account: { precondition($0) }, ready: { readyError = $0 })
        defer { codex.stop() }

        func wait(_ predicate: () -> Bool) {
            let deadline = Date().addingTimeInterval(5)
            while !predicate(), Date() < deadline {
                RunLoop.main.run(until: Date().addingTimeInterval(0.01))
            }
            precondition(predicate(), "Timed out waiting for Codex builder test condition")
        }

        wait { readyError != "pending" }
        precondition(readyError == nil, "Builder failed to start: \(readyError ?? "")")

        codex.say("Build Mint Tap")
        wait { turnCompleted != nil }
        precondition(toolCalled == "install_app")
        precondition(turnCompleted == true)
        precondition(codex.turnFailure == nil)
        print("CodexBuilderPermissionsHost: PASS")
    }
}
