// Host tests for Claude Code CLI discovery, auth JSON parsing, stream-json session normalization,
// loopback HTTP MCP tool round-trips, can_use_tool sandbox enforcement, ModelSelection isolation,
// CloudProviderDefault / AppBuilderChoice routing, and HandsetModelPickerPolicy.
import Foundation

@main
enum ClaudeCodeHost {
    private static func expect(_ condition: @autoclosure () -> Bool, _ message: String, line: UInt = #line) {
        if !condition() {
            fputs("FAIL [line \(line)]: \(message)\n", stderr)
            exit(1)
        }
    }

    static func main() {
        testLoginParsingAndDiscovery()
        testModelNormalizationAndSelection()
        testCrossAccountBoundaryIsolation()
        testHandsetPickerAndBuilderChoice()
        testLiveStreamJSONAgainstFakeServer()
        testRPCTimeoutAndCleanup()
        print("ClaudeCodeHost: ok")
    }

    private static func testLoginParsingAndDiscovery() {
        expect(
            ClaudeCodeLogin.installURL.absoluteString == "https://code.claude.com/docs/en/setup#install-claude-code",
            "installURL links directly to the Claude Code CLI setup instructions"
        )
        let signedIn = ClaudeCodeLogin.parseStatus(#"{"loggedIn":true,"email":"alice@example.com","authMethod":"claude.ai"}"#, exitCode: 0)
        expect(signedIn == ClaudeCodeLogin.Status(signedIn: true, email: "alice@example.com"), "parses loggedIn JSON with email")

        let orgFallback = ClaudeCodeLogin.parseStatus(#"{"loggedIn":true,"orgName":"Acme Corp","authMethod":"api_key"}"#, exitCode: 0)
        expect(orgFallback == ClaudeCodeLogin.Status(signedIn: true, email: "Acme Corp"), "falls back to orgName when email absent")

        let signedOut = ClaudeCodeLogin.parseStatus(#"{"loggedIn":false,"authMethod":"none"}"#, exitCode: 1)
        expect(!signedOut.signedIn && signedOut.email == nil, "loggedIn:false is signed out")

        let found = ClaudeCodeLogin.binary(
            environment: ["VIOLET_CLAUDE_BIN": "/custom/bin/claude"],
            installed: [],
            isExecutable: { $0 == "/custom/bin/claude" }
        )
        expect(found == "/custom/bin/claude", "VIOLET_CLAUDE_BIN override wins")
    }

    private static func testModelNormalizationAndSelection() {
        let initResponse: [String: Any] = [
            "claude_code_version": "2.1.351",
            "models": [
                ["value": "default", "displayName": "Default (recommended)", "supportedEffortLevels": ["low", "medium", "high"]],
                ["value": "opus", "displayName": "Opus", "description": "Opus 5.5", "supportedEffortLevels": ["low", "medium", "high", "xhigh", "max"]],
                ["value": "sonnet", "displayName": "Sonnet", "description": "Sonnet 5.5", "supportedEffortLevels": ["low", "medium", "high"]],
                ["value": "haiku", "displayName": "Haiku", "description": "Haiku 5.5", "supportedEffortLevels": ["low", "medium"]],
            ],
        ]
        let rows = ClaudeCode.normalizeModels(from: initResponse)
        let models = CatalogModel.list(rows)
        expect(models.count == 3, "filters synthetic 'default' entry when concrete models exist")
        expect(models[0].id == "opus" && models[0].efforts == ["low", "medium", "high", "xhigh", "max"], "preserves opus effort levels")
        expect(models[2].id == "haiku" && models[2].efforts == ["low", "medium"], "preserves haiku effort levels")

        let defaults = UserDefaults(suiteName: "violet.test.claude.\(UUID().uuidString)")!
        let choices = ModelChoices(defaults: defaults)
        choices.claudeSignedIn(ChatGPTAccount(email: "alice@example.com", workspace: nil), client: "claude-code 2.1.351")
        choices.fetchClaudeModels = { done in
            done(FetchedModels(
                account: ChatGPTAccount(email: "alice@example.com", workspace: nil),
                client: "claude-code 2.1.351",
                models: models
            ))
            return {}
        }
        choices.refreshClaudeModels(.person)
        expect(choices.claudeCatalog?.models.count == 3, "populates Claude catalog")
        choices.choose(.claude, model: "opus", path: .typedChat)
        choices.choose(.claude, effort: "xhigh", path: .typedChat)
        expect(choices.route(.typedChat, provider: .claude) == ModelRoute(model: "opus", effort: "xhigh"), "persists Claude route")
        expect(choices.route(.typedChat, provider: .codex) == ModelDecision.unpicked(.typedChat, provider: .codex), "does not clobber ChatGPT route")
        expect(choices.route(.typedChat, provider: .antigravity) == ModelDecision.unpicked(.typedChat, provider: .antigravity), "does not clobber Antigravity route")

        let signedOutDecision = choices.decision(.claude) { $0.signedIn = false }
        expect(signedOutDecision.refusal?.contains("Claude Code") == true, "refuses when signed out")
    }

    private static func testCrossAccountBoundaryIsolation() {
        var clock = Date(timeIntervalSince1970: 1_700_000_000)
        let defaults = UserDefaults(suiteName: "violet.test.claude.boundary.\(UUID().uuidString)")!
        let choices = ModelChoices(defaults: defaults, now: { clock })

        let alice = ChatGPTAccount(email: "alice@example.com", workspace: nil)
        let bob = ChatGPTAccount(email: "bob@example.com", workspace: nil)
        choices.claudeSignedIn(alice, client: "claude-code 2.1.351")
        let aliceTime = clock
        expect(!choices.claudeAccountChanged, "initial Claude account has no boundary violation")
        expect(choices.mayShare(aliceTime, provider: .claude), "Alice's words may be shared with Alice")

        clock = clock.addingTimeInterval(60)
        choices.claudeSignedIn(bob, client: "claude-code 2.1.351")
        expect(choices.claudeAccountChanged, "switching Claude account trips boundary")
        expect(!choices.accountChanged && !choices.antigravityAccountChanged, "other cloud boundaries stay independent")

        let blocked = choices.decision(.claude) { $0.signedIn = true }
        expect(!blocked.canSend && blocked.needsNewChat, "blocks sending across Claude account switch until New Chat")
        expect(blocked.refusal?.contains("Claude Code") == true, "refusal names Claude Code")
        expect(!choices.mayShare(aliceTime, provider: .claude), "Alice's words never leak to Bob")

        clock = clock.addingTimeInterval(10)
        choices.newChat()
        expect(!choices.claudeAccountChanged, "newChat clears Claude accountChanged")
        expect(!choices.mayShare(aliceTime, provider: .claude), "words before boundary stay unshareable")
        expect(choices.mayShare(clock.addingTimeInterval(5), provider: .claude), "words after boundary may be shared with Bob")

        // Pre-Claude `violet.models.v2` record decodes cleanly
        let legacySuite = "violet.test.claude.legacy.\(UUID().uuidString)"
        let legacyDefaults = UserDefaults(suiteName: legacySuite)!
        defer { legacyDefaults.removePersistentDomain(forName: legacySuite) }
        let codexAccount = ChatGPTAccount(email: "codex@example.com", workspace: nil)
        let legacyJSON = """
        {"picks":{"\(codexAccount.key)":{"model":"gpt-6.2-sol","effort":"medium"}},"rejected":{},"broRejected":[],"account":{"person":"\(codexAccount.person)"},"chatAccount":{"person":"\(codexAccount.person)"},"boundary":false,"legacyAdopted":true}
        """
        legacyDefaults.set(Data(legacyJSON.utf8), forKey: "violet.models.v2")
        let upgraded = ModelChoices(defaults: legacyDefaults, now: { clock }, after: { _, _ in })
        expect(upgraded.account == codexAccount && upgraded.claudeAccount == nil, "legacy record upgrades cleanly with nil Claude account")
    }

    private static func testHandsetPickerAndBuilderChoice() {
        let options: [HandsetModelPickerPolicy.Option] = [
            .init(id: "local", label: "Violet", available: true, reason: ""),
            .init(id: "bro", label: "Bro", available: false, reason: "Set up Bro"),
            .init(id: "codex", label: "ChatGPT", available: false, reason: "Sign in to ChatGPT"),
            .init(id: "claude", label: "Claude", available: true, reason: ""),
            .init(id: "antigravity", label: "Antigravity", available: false, reason: "Sign in to Google Antigravity"),
        ]
        let reqID = String(repeating: "b", count: 32)
        let err = HandsetModelPickerPolicy.validate(
            id: "claude",
            revision: "rev-1",
            requestID: reqID,
            currentRevision: "rev-1",
            options: options,
            busy: false,
            identityBound: true
        )
        expect(err == nil, "allows selecting available claude option")

        expect(
            CloudProviderDefault.effective(preferred: nil, codexSignedIn: false, antigravitySignedIn: false, claudeSignedIn: true) == .claude,
            "auto-selects Claude Code when only Claude is signed in"
        )
        expect(
            CloudProviderDefault.effective(preferred: .claude, codexSignedIn: true, antigravitySignedIn: true, claudeSignedIn: true) == .claude,
            "honors Claude Code default when all three cloud accounts are signed in"
        )
        expect(
            AppBuilderChoice.select(codexSignedIn: false, antigravitySignedIn: false, claudeSignedIn: true, defaultCloud: .codex, preferLocal: false) == .claude,
            "routes builds to Claude Code when only Claude is signed in"
        )
        expect(
            AppBuilderChoice.select(codexSignedIn: true, antigravitySignedIn: true, claudeSignedIn: true, defaultCloud: .claude, preferLocal: true) == .local,
            "honors local preference over Claude Code"
        )
    }

    private static func testLiveStreamJSONAgainstFakeServer() {
        let fakePath = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .appendingPathComponent("voice/violet_voice/tests/fake_claude_cli.py")
        try? FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: fakePath.path)
        guard FileManager.default.isExecutableFile(atPath: fakePath.path) else {
            fputs("FAIL: fake_claude_cli.py not executable at \(fakePath.path)\n", stderr)
            exit(1)
        }
        let tmp = FileManager.default.temporaryDirectory.appendingPathComponent("violet-claude-swift-\(UUID().uuidString)")
        try? FileManager.default.createDirectory(at: tmp, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: tmp) }

        let tools: [[String: Any]] = [[
            "type": "function",
            "name": "find_apps",
            "description": "Search VioletOS apps",
            "inputSchema": ["type": "object", "properties": ["query": ["type": "string"]], "required": ["query"]],
        ]]
        let cc = ClaudeCode("chat", workspace: tmp, instructions: "Be brief.", tools: tools, sandbox: "read-only", effort: "low")
        cc.use(model: "sonnet")

        var started = false
        var toolCalled = false
        var replyText = ""
        var turnOk: Bool? = nil

        cc.onTool = { name, args, done in
            expect(name == "find_apps", "received expected tool name")
            expect(args["query"] as? String == "chess", "received expected tool args")
            toolCalled = true
            done(["success": true, "contentItems": [["type": "inputText", "text": "{\"apps\":[\"chess\"]}"]]])
        }
        cc.onMessage = { _, text in replyText = text }
        cc.onTurnEnd = { ok in turnOk = ok }

        cc.start(login: ClaudeCodeLogin(binary: fakePath.path), account: { signedIn in
            expect(signedIn, "fake claude reports signed in")
        }, ready: { err in
            expect(err == nil, "stream-json start succeeded: \(err ?? "")")
            started = true
            expect(cc.accountEmail == "tester@example.com", "captured account email")
            expect(cc.available.count == 3, "normalized 3 concrete models from fake claude")
            cc.say("TRIGGER_TOOL")
        })

        let deadline = Date().addingTimeInterval(15)
        while turnOk == nil && Date() < deadline {
            RunLoop.main.run(until: Date().addingTimeInterval(0.05))
        }
        cc.stop()
        expect(started, "ClaudeCode stream-json started")
        expect(toolCalled, "Loopback HTTP MCP tool round-trip succeeded")
        expect(turnOk == true, "turn completed cleanly")
        expect(replyText.contains("TOOL:{\"apps\":[\"chess\"]}"), "received MCP tool output in reply: \(replyText)")
    }

    private static func testRPCTimeoutAndCleanup() {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.appendingPathComponent("violet-claude-timeout-\(UUID().uuidString)")
        try? fm.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: root) }

        let hangScript = root.appendingPathComponent("hang-claude.py")
        let script = """
        #!/usr/bin/env python3
        import json, sys, time
        if sys.argv[1:3] == ["auth", "status"]:
            print(json.dumps({"loggedIn": True, "email": "timeout@example.com", "authMethod": "claude.ai"}))
            sys.exit(0)
        for line in sys.stdin:
            msg = json.loads(line)
            if msg.get("type") == "control_request" and (msg.get("request") or {}).get("subtype") == "initialize":
                print(json.dumps({"type":"control_response","response":{"subtype":"success","request_id":msg["request_id"],"response":{"claude_code_version":"2.1","models":[]}}}), flush=True)
            elif msg.get("type") == "user":
                time.sleep(30)
        """
        try! Data(script.utf8).write(to: hangScript)
        try! fm.setAttributes([.posixPermissions: 0o755], ofItemAtPath: hangScript.path)

        let cc = ClaudeCode("chat", workspace: root, instructions: "", tools: [], sandbox: "read-only", effort: nil)
        cc.rpcTimeout = 5
        cc.promptTimeout = 0.4
        var turnResult: Bool? = nil
        cc.onTurnEnd = { ok in turnResult = ok }
        cc.start(login: ClaudeCodeLogin(binary: hangScript.path), account: { _ in }, ready: { err in
            expect(err == nil, "hang server starts cleanly: \(err ?? "")")
            cc.say("hang forever")
        })
        let deadline = Date().addingTimeInterval(6)
        while turnResult == nil && Date() < deadline {
            RunLoop.main.run(until: Date().addingTimeInterval(0.05))
        }
        expect(turnResult == false, "hung prompt fails cleanly on timeout")
        expect(cc.activeTurn == nil, "activeTurn clears after timeout")
        ClaudeCode.stopAll()
    }
}
