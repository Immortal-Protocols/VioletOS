// Host tests for Google Antigravity CLI discovery, ACP session normalization,
// MCP tool round-trips, ModelSelection isolation, and HandsetModelPickerPolicy.
import Foundation

@main
enum AntigravityHost {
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
        testPathSandboxHardening()
        testEditFilePermissionPayload()
        testWriteFilePermissionPayload()
        testLiveWriteFilePermission()
        testHandsetPickerAllowsAntigravity()
        testBuilderChoiceAndReadiness()
        testLiveACPAgainstFakeServer()
        testRPCTimeoutAndStatusTimeoutCleanup()
        print("AntigravityHost: ok")
    }

    private static func testLoginParsingAndDiscovery() {
        expect(
            AntigravityLogin.installURL.absoluteString == "https://antigravity.google/docs/getting-started/?tab=cli",
            "installURL links directly to the Antigravity CLI installation instructions"
        )
        let parsed = AntigravityLogin.parseStatus("Signed in as alice@example.com (Google OAuth).\n", exitCode: 0)
        expect(parsed == AntigravityLogin.Status(signedIn: true, email: "alice@example.com"), "parses email")

        let signedOut = AntigravityLogin.parseStatus("Not signed in.", exitCode: 1)
        expect(!signedOut.signedIn && signedOut.email == nil, "non-zero exit is signed out")

        let found = AntigravityLogin.binary(
            environment: ["VIOLET_AGY_BIN": "/custom/bin/agy"],
            installed: [],
            isExecutable: { $0 == "/custom/bin/agy" }
        )
        expect(found == "/custom/bin/agy", "VIOLET_AGY_BIN override wins")

        let authSample = """
        Opening your browser to sign in with Google...
        If the browser doesn't open automatically, visit:

          https://accounts.google.com/o/oauth2/auth?client_id=abc&redirect_uri=http%3A%2F%2Flocalhost%3A12345%2Fauth%2Fcallback&state=xyz

        Waiting for sign-in to complete...
        """
        let extracted = AntigravitySignIn.extractAuthURL(from: authSample)
        expect(extracted?.host == "accounts.google.com", "extracts Google OAuth URL from agy login stdout")
    }

    private static func testModelNormalizationAndSelection() {
        let sessionResult: [String: Any] = [
            "sessionId": "s-1",
            "models": [
                "currentModelId": "gemini-4-neon-high",
                "availableModels": [
                    ["modelId": "gemini-4-neon-low", "name": "Gemini Neon (Low)"],
                    ["modelId": "gemini-4-neon-high", "name": "Gemini Neon (High)"],
                    ["modelId": "gemini-4-neon-xhigh", "name": "Gemini Neon (XHigh)"],
                    ["modelId": "gemini-pro-orchestrator-neon", "name": "Orchestrator (Neon)"],
                ],
            ],
            "configOptions": [
                [
                    "id": "model",
                    "category": "model",
                    "options": [
                        ["value": "gemini-4-neon", "name": "Gemini Neon"],
                        ["value": "gemini-pro-orchestrator-neon", "name": "Orchestrator (Neon)"],
                    ],
                ],
            ],
        ]
        let normalized = Antigravity.normalizeModels(from: sessionResult)
        let models = CatalogModel.list(normalized.catalog)
        expect(models.count == 2, "groups effort variants under base models")
        expect(models[0].id == "gemini-4-neon", "first base id")
        expect(models[0].name == "Gemini Neon", "uses config option display name")
        expect(models[0].efforts == ["low", "high", "xhigh"], "preserves known efforts in order")
        expect(models[1].id == "gemini-pro-orchestrator-neon", "standalone model without effort suffix")
        expect(models[1].efforts.isEmpty, "standalone model has no efforts")

        let defaults = UserDefaults(suiteName: "violet.test.antigravity.\(UUID().uuidString)")!
        let choices = ModelChoices(defaults: defaults)
        choices.antigravitySignedIn(ChatGPTAccount(email: "alice@example.com", workspace: nil), client: "antigravity-acp 1.6.1")
        choices.fetchAntigravityModels = { done in
            done(FetchedModels(
                account: ChatGPTAccount(email: "alice@example.com", workspace: nil),
                client: "antigravity-acp 1.6.1",
                models: models
            ))
            return {}
        }
        choices.refreshAntigravityModels(.person)
        expect(choices.antigravityCatalog?.models.count == 2, "populates Antigravity catalog")
        choices.choose(.antigravity, model: "gemini-4-neon", path: .typedChat)
        choices.choose(.antigravity, effort: "xhigh", path: .typedChat)
        expect(choices.route(.typedChat, provider: .antigravity) == ModelRoute(model: "gemini-4-neon", effort: "xhigh"), "persists Antigravity route")
        expect(choices.route(.typedChat, provider: .codex) == ModelDecision.unpicked(.typedChat, provider: .codex), "does not clobber ChatGPT route")

        let signedOutDecision = choices.decision(.antigravity) { $0.signedIn = false }
        expect(signedOutDecision.refusal?.contains("Google Antigravity") == true, "refuses when signed out")
    }

    private static func testCrossAccountBoundaryIsolation() {
        var clock = Date(timeIntervalSince1970: 1_700_000_000)
        let defaults = UserDefaults(suiteName: "violet.test.antigravity.boundary.\(UUID().uuidString)")!
        let choices = ModelChoices(defaults: defaults, now: { clock })

        let alice = ChatGPTAccount(email: "alice@gmail.com", workspace: nil)
        let bob = ChatGPTAccount(email: "bob@gmail.com", workspace: nil)
        let codexUser = ChatGPTAccount(email: "codex@example.com", workspace: nil)

        choices.signedIn(codexUser, client: "codex 1.0.0")
        choices.antigravitySignedIn(alice, client: "antigravity-acp 1.6.1")
        expect(!choices.antigravityAccountChanged, "initial Antigravity account has no boundary violation")
        let aliceTime = clock
        expect(choices.mayShare(aliceTime, provider: .antigravity), "Alice's words may be shared with Alice")

        // Switch Google account to Bob mid-chat
        clock = clock.addingTimeInterval(60)
        choices.antigravitySignedIn(bob, client: "antigravity-acp 1.6.1")
        expect(choices.antigravityAccountChanged, "switching to Bob trips Antigravity account boundary")
        expect(!choices.accountChanged, "ChatGPT account boundary stays independent")

        let blocked = choices.decision(.antigravity) { $0.signedIn = true }
        expect(!blocked.canSend && blocked.needsNewChat, "blocks sending across Google account switch until New Chat")
        expect(blocked.refusal?.contains("Google Antigravity") == true, "refusal names Google Antigravity")
        expect(!choices.mayShare(aliceTime, provider: .antigravity), "Alice's words are never shared with Bob")

        let cloudLines = choices.voiceContext([(true, "Alice secret", aliceTime)], onMac: false, provider: .antigravity)
        expect(cloudLines.isEmpty, "cloud voiceContext omits prior account's lines")
        let localLines = choices.voiceContext([(true, "Alice secret", aliceTime)], onMac: true, provider: .antigravity)
        expect(localLines.count == 1 && localLines[0]["private"] as? Bool == true, "local voiceContext keeps lines marked private")

        // New Chat advances the boundary to now
        clock = clock.addingTimeInterval(10)
        choices.newChat()
        expect(!choices.antigravityAccountChanged, "newChat clears Antigravity accountChanged")
        expect(!choices.mayShare(aliceTime, provider: .antigravity), "words before boundary stay unshareable")
        let bobTime = clock.addingTimeInterval(5)
        expect(choices.mayShare(bobTime, provider: .antigravity), "words after boundary may be shared with Bob")

        // Worker-reported account_changed refusal trips boundary
        choices.antigravityRefused(.accountChanged, route: ModelRoute(model: "gemini-4-neon", effort: "high"))
        expect(choices.antigravityAccountChanged, "worker account_changed sets boundary")

        // Pre-Antigravity `violet.models.v2` record decodes cleanly without losing ChatGPT picks
        let legacySuite = "violet.test.legacy.\(UUID().uuidString)"
        let legacyDefaults = UserDefaults(suiteName: legacySuite)!
        defer { legacyDefaults.removePersistentDomain(forName: legacySuite) }
        let legacyAccount = ChatGPTAccount(email: "codex@example.com", workspace: nil)
        let legacyJSON = """
        {"picks":{"\(legacyAccount.key)":{"model":"gpt-6.2-sol","effort":"medium"}},"rejected":{},"broRejected":[],"account":{"person":"\(legacyAccount.person)"},"chatAccount":{"person":"\(legacyAccount.person)"},"boundary":false,"legacyAdopted":true}
        """
        legacyDefaults.set(Data(legacyJSON.utf8), forKey: "violet.models.v2")
        let upgraded = ModelChoices(defaults: legacyDefaults, now: { clock }, after: { _, _ in })
        expect(upgraded.account == legacyAccount, "legacy record preserves ChatGPT account")
        expect(upgraded.pick == ModelRoute(model: "gpt-6.2-sol", effort: "medium"), "legacy record preserves ChatGPT pick")
        expect(upgraded.antigravityAccount == nil, "legacy record starts with nil Antigravity account")
    }

    private static func testWriteFilePermissionPayload() {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.appendingPathComponent("violet-agy-write-\(UUID().uuidString)")
        let workspace = root.appendingPathComponent("workspace")
        let denied = workspace.appendingPathComponent("closed")
        try! fm.createDirectory(at: denied, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: root) }
        let target = workspace.appendingPathComponent("build/agent-workspace/Cargo.toml").path
        let source = "[workspace.dependencies]\nviolet = { path = \"/Applications/Violet.app/Contents/Resources/violet-runtime/apps/lib/violet\" }\n# reads /dev/violet/screen"
        func allowed(_ input: [String: Any]) -> Bool {
            CloudPathSandbox.authorizeAntigravityWriteFile(input, workspace: workspace, additionalWriteRoots: [], deniedDirectories: [denied])
        }
        var input: [String: Any] = ["TargetFile": target, "CodeContent": source, "Overwrite": true]
        expect(allowed(input), "literal Cargo dependencies and device paths in source do not authorize extra accesses")
        input["Append"] = true
        expect(!allowed(input), "overwrite and append cannot both be true")
        input["Overwrite"] = false
        expect(allowed(input), "append validates the same target")
        input["UnknownPath"] = target
        expect(!allowed(input), "unknown arguments fail closed")
        for bad: Any in [NSNull(), [target], 12, "", "relative/Cargo.toml", "/tmp/outside", target + "\0", " " + target] {
            expect(!allowed(["TargetFile": bad, "CodeContent": source]), "malformed or unauthorized target fails closed")
        }
        expect(allowed(["Path": target, "Content": source]), "live ACP write treats content as text")
        expect(!allowed(["Path": "/dev/violet/screen", "Content": source]), "outside ACP target rejected")
        expect(!allowed(["Path": target, "Content": source, "TargetFile": "/etc/passwd"]), "ambiguous targets rejected")
        expect(!allowed(["TargetFile": target]), "content is required")
        expect(!allowed(["CodeContent": source]), "target is required")
        expect(!allowed(["TargetFile": target, "CodeContent": ["path": target]]), "content must be literal text")
        expect(!allowed(["TargetFile": target, "CodeContent": source, "Overwrite": 1]), "numeric flags fail closed")
        expect(!allowed(["TargetFile": target, "CodeContent": source, "Append": "true"]), "text flags fail closed")
        expect(!allowed(["TargetFile": denied.appendingPathComponent("auth.json").path, "CodeContent": source]), "closed target stays denied")
        let escape = workspace.appendingPathComponent("escape")
        try! fm.createSymbolicLink(at: escape, withDestinationURL: root)
        expect(!allowed(["TargetFile": escape.appendingPathComponent("outside").path, "CodeContent": source]), "symlink targets stay confined")
    }

    private static func testEditFilePermissionPayload() {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent(UUID().uuidString)
        let workspace = root.appendingPathComponent("active workspace")
        let denied = workspace.appendingPathComponent("private")
        try! fm.createDirectory(at: denied, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: root) }
        let file = workspace.appendingPathComponent("main.rs")
        let source = "// device /dev/violet/screen\nfn main() {}"
        try! Data(source.utf8).write(to: file)
        let valid: [String: Any] = ["Path": file.path, "Target": source, "Replacement": source + "\n// /tmp/example"]
        func allowed(_ changes: [String: Any]) -> Bool {
            CloudPathSandbox.authorizeAntigravityEditFile(valid.merging(changes) { _, new in new },
                workspace: workspace, additionalWriteRoots: [], deniedDirectories: [denied])
        }
        expect(allowed([:]), "multiline edit data is literal")
        let change = ["Target": source, "Replacement": "// /dev/example"]
        func batch(_ edits: [[String: String]]) -> Bool {
            CloudPathSandbox.authorizeAntigravityEditFile(["Path": file.path, "Edits": edits],
                workspace: workspace, additionalWriteRoots: [], deniedDirectories: [denied])
        }
        expect(batch([change, change]), "single-file array of edits")
        expect(!batch([]) && !batch([change, ["Path": file.path]]) && !batch([["Target": source]]), "malformed batch")
        expect(!allowed(["Edits": [change]]), "mixed edit schemas")
        expect(!allowed(["Path": "main.rs"]), "relative target")
        for name in [root.appendingPathComponent("outside"), denied.appendingPathComponent("inside")] {
            try! Data(source.utf8).write(to: name)
            expect(!allowed(["Path": name.path]), "denied and outside roots stay closed")
        }
        let alias = workspace.appendingPathComponent("alias")
        try! fm.createSymbolicLink(at: alias, withDestinationURL: file)
        expect(!allowed(["Path": alias.path]), "symlink")
        expect(!allowed(["Path": workspace.path]), "directory")
        expect(!allowed(["TargetFile": file.path]), "secondary target")
        expect(!allowed(["Replacement": NSNull()]) && !allowed(["Target": ""]) && !allowed(["Target": "x\0"]), "malformed")
        try! fm.linkItem(at: file, to: root.appendingPathComponent("hardlink"))
        expect(!allowed([:]), "hardlink")
    }

    private static func testLiveWriteFilePermission() {
        let fake = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("voice/violet_voice/tests/fake_antigravity_acp.py")
        let fm = FileManager.default
        let workspace = fm.temporaryDirectory.appendingPathComponent("violet-agy-write-live-\(UUID().uuidString)")
        try! fm.createDirectory(at: workspace, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: workspace) }
        for sandbox in ["workspace-write", "read-only"] {
            let agy = Antigravity("chat", workspace: workspace, instructions: "", tools: [], sandbox: sandbox)
            var started = false
            agy.start(login: AntigravityLogin(binary: fake.path), account: { _ in }, ready: { error in
                expect(error == nil, "write permission fixture starts")
                started = true
            })
            let startLimit = Date().addingTimeInterval(5)
            while !started && Date() < startLimit { RunLoop.main.run(until: Date().addingTimeInterval(0.01)) }
            expect(started, "write permission fixture became ready")
            let target = workspace.appendingPathComponent("Cargo.toml").path
            let content = "violet = { path = \"/Applications/Violet.app/Contents/Resources/runtime/apps/lib/violet\" }"
            for (arguments, permitted): ([String: Any], Bool) in [
                (["Path": target, "Content": content], sandbox == "workspace-write"),
                (["TargetFile": target, "CodeContent": content, "Overwrite": true], sandbox == "workspace-write"),
                (["TargetFile": "/tmp/outside-write", "CodeContent": content], false),
                (["TargetFile": target, "CodeContent": content, "Unexpected": "value"], false),
                (["TargetFile": target], false)
            ] {
                var outcome: String? = nil
                agy.onMessage = { _, words in outcome = words }
                let data = try! JSONSerialization.data(withJSONObject: ["name": "write_file", "args": arguments])
                agy.say("TRIGGER_PERMISSION:" + String(data: data, encoding: .utf8)!)
                let limit = Date().addingTimeInterval(5)
                while outcome == nil && Date() < limit { RunLoop.main.run(until: Date().addingTimeInterval(0.01)) }
                expect(outcome == "PERMISSION_OUTCOME:" + (permitted ? "allow" : "deny"), "actual ACP write gate enforces target and sandbox schema")
                // Wait for this turn to settle before asking another one of the same fake session.
                while agy.activeTurn != nil && Date() < limit { RunLoop.main.run(until: Date().addingTimeInterval(0.01)) }
            }
            agy.stop()
        }
    }

    private static func testPathSandboxHardening() {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.appendingPathComponent("violet-sandbox-\(UUID().uuidString)")
        let workspace = root.appendingPathComponent("workspace")
        let denied = root.appendingPathComponent("Codex")
        let osRoot = root.appendingPathComponent("os-repo")
        try? fm.createDirectory(at: workspace, withIntermediateDirectories: true)
        try? fm.createDirectory(at: denied, withIntermediateDirectories: true)
        try? fm.createDirectory(at: osRoot, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: root) }

        // Create a symlink inside workspace pointing into denied directory
        let symlink = workspace.appendingPathComponent("sneaky-link")
        try? fm.createSymbolicLink(at: symlink, withDestinationURL: denied)

        func blocked(_ args: [String: Any]) -> Bool {
            Antigravity.argumentsTouchDeniedPath(
                args,
                workspace: workspace,
                additionalWriteRoots: [osRoot],
                deniedDirectories: [denied, fm.homeDirectoryForCurrentUser.appendingPathComponent(".chariot")]
            )
        }

        expect(blocked(["Path": denied.appendingPathComponent("auth.json").path]), "blocks direct denied path")
        expect(blocked(["Path": "../Codex/auth.json"]), "blocks relative .. traversal into denied dir")
        expect(blocked(["Path": "~/.chariot/token"]), "blocks tilde path into denied dir")
        expect(blocked(["Path": symlink.appendingPathComponent("auth.json").path]), "blocks symlink escape into denied dir")
        expect(blocked(["nested": ["files": ["../Codex/auth.json"]]]), "blocks nested array/dict traversal")
        expect(blocked(["CommandLine": "cat \(denied.path)/auth.json"]), "blocks shell command touching denied path")
        expect(blocked(["CommandLine": "tool --config=\(denied.path)/cfg"]), "blocks key=value flag touching denied path")

        expect(!blocked(["Path": workspace.appendingPathComponent("python/tally/main.py").path]), "allows workspace file")
        expect(!blocked(["Path": osRoot.appendingPathComponent("apps/open/home/src/main.rs").path]), "allows additionalWriteRoots")
        expect(!blocked(["CommandLine": "cargo test -p tally"]), "allows benign command without denied paths")
    }

    private static func testRPCTimeoutAndStatusTimeoutCleanup() {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.appendingPathComponent("violet-agy-timeout-\(UUID().uuidString)")
        try? fm.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: root) }

        // Fake `agy` that hangs on `login --status` or `session/prompt`
        let hangScript = root.appendingPathComponent("hang-agy.py")
        let script = """
        #!/usr/bin/env python3
        import json, sys, time
        if sys.argv[1:3] == ["login", "--status"]:
            if "HANG_STATUS" in __import__("os").environ:
                time.sleep(30)
            print("Signed in as timeout@example.com (Google OAuth).")
            sys.exit(0)
        for line in sys.stdin:
            msg = json.loads(line)
            mid, method = msg.get("id"), msg.get("method")
            if method == "initialize":
                print(json.dumps({"jsonrpc":"2.0","id":mid,"result":{"protocolVersion":1,"agentInfo":{"name":"Hang","version":"1.0"}}}), flush=True)
            elif method == "session/new":
                print(json.dumps({"jsonrpc":"2.0","id":mid,"result":{"sessionId":"s-hang","models":{"availableModels":[],"currentModelId":"gemini-4-neon"}}}), flush=True)
            elif method == "session/prompt":
                time.sleep(30)
        """
        try! Data(script.utf8).write(to: hangScript)
        try! fm.setAttributes([.posixPermissions: 0o755], ofItemAtPath: hangScript.path)

        // 1. Bounded login --status timeout
        setenv("HANG_STATUS", "1", 1)
        var statusDone = false
        var statusSignedIn = true
        AntigravityLogin(binary: hangScript.path).checkStatus(timeout: 0.4) { st in
            statusSignedIn = st.signedIn
            statusDone = true
        }
        let statusDeadline = Date().addingTimeInterval(5)
        while !statusDone && Date() < statusDeadline {
            RunLoop.main.run(until: Date().addingTimeInterval(0.05))
        }
        unsetenv("HANG_STATUS")
        expect(statusDone && !statusSignedIn, "hung login --status times out cleanly as signed out")

        // 2. Bounded session/prompt RPC timeout + stopAll() cleanup
        let agy = Antigravity("chat", workspace: root, instructions: "", tools: [], sandbox: "read-only", effort: nil)
        agy.rpcTimeout = 5
        agy.promptTimeout = 0.4
        var turnResult: Bool? = nil
        agy.onTurnEnd = { ok in turnResult = ok }
        agy.start(login: AntigravityLogin(binary: hangScript.path), account: { _ in }, ready: { err in
            expect(err == nil, "hang server starts session cleanly: \(err ?? "")")
            agy.say("hang forever")
        })
        let turnDeadline = Date().addingTimeInterval(6)
        while turnResult == nil && Date() < turnDeadline {
            RunLoop.main.run(until: Date().addingTimeInterval(0.05))
        }
        expect(turnResult == false, "hung session/prompt fails cleanly on timeout")
        expect(agy.activeTurn == nil, "activeTurn clears after RPC timeout")
        Antigravity.stopAll()
    }

    private static func testHandsetPickerAllowsAntigravity() {
        let options: [HandsetModelPickerPolicy.Option] = [
            .init(id: "local", label: "Violet", available: true, reason: ""),
            .init(id: "bro", label: "Bro", available: false, reason: "Set up Bro"),
            .init(id: "codex", label: "ChatGPT", available: false, reason: "Sign in to ChatGPT"),
            .init(id: "antigravity", label: "Antigravity", available: true, reason: ""),
        ]
        let reqID = String(repeating: "a", count: 32)
        let err = HandsetModelPickerPolicy.validate(
            id: "antigravity",
            revision: "rev-1",
            requestID: reqID,
            currentRevision: "rev-1",
            options: options,
            busy: false,
            identityBound: true
        )
        expect(err == nil, "allows selecting available antigravity option")
    }

    private static func testBuilderChoiceAndReadiness() {
        expect(
            CloudProviderDefault.effective(preferred: nil, codexSignedIn: false, antigravitySignedIn: true) == .antigravity,
            "auto-selects Antigravity when only Antigravity is signed in"
        )
        expect(
            CloudProviderDefault.effective(preferred: .codex, codexSignedIn: false, antigravitySignedIn: true) == .antigravity,
            "falls back to signed-in Antigravity even when Codex is preferred but signed out"
        )
        expect(
            CloudProviderDefault.effective(preferred: .antigravity, codexSignedIn: true, antigravitySignedIn: true) == .antigravity,
            "honors Antigravity default when both cloud accounts are signed in"
        )
        expect(
            CloudProviderDefault.effective(preferred: .codex, codexSignedIn: true, antigravitySignedIn: true) == .codex,
            "honors ChatGPT default when both cloud accounts are signed in"
        )
        expect(
            AppBuilderChoice.select(codexSignedIn: false, antigravitySignedIn: true, defaultCloud: .codex, preferLocal: false) == .antigravity,
            "routes builds to Antigravity when only Antigravity is signed in"
        )
        expect(
            AppBuilderChoice.select(codexSignedIn: true, antigravitySignedIn: true, defaultCloud: .antigravity, preferLocal: false) == .antigravity,
            "routes builds to Antigravity when Antigravity is the default cloud provider"
        )
        expect(
            AppBuilderChoice.select(codexSignedIn: true, antigravitySignedIn: true, defaultCloud: .codex, preferLocal: true) == .local,
            "honors local preference"
        )
        let readiness = ChatSendRouter.macReadiness(for: .signIn, providerName: "Google Antigravity")
        expect(!readiness.canCompose && readiness.hint.contains("Google Antigravity"), "provider-aware readiness hint")
    }

    private static func testLiveACPAgainstFakeServer() {
        let fakePath = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .appendingPathComponent("voice/violet_voice/tests/fake_antigravity_acp.py")
        guard FileManager.default.isExecutableFile(atPath: fakePath.path) else {
            fputs("FAIL: fake_antigravity_acp.py not executable at \(fakePath.path)\n", stderr)
            exit(1)
        }
        let tmp = FileManager.default.temporaryDirectory.appendingPathComponent("violet-agy-swift-\(UUID().uuidString)")
        try? FileManager.default.createDirectory(at: tmp, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: tmp) }

        let tools: [[String: Any]] = [[
            "type": "function",
            "name": "find_apps",
            "description": "Search VioletOS apps",
            "inputSchema": ["type": "object", "properties": ["query": ["type": "string"]], "required": ["query"]],
        ]]
        let agy = Antigravity("chat", workspace: tmp, instructions: "Be brief.", tools: tools, sandbox: "read-only", effort: "low")
        agy.use(model: "gemini-4-hydrogen")

        var started = false
        var toolCalls = 0
        var replyIDs = Set<String>()
        var streamed: [(String, String)] = []
        var replyText = ""
        var turnOk: Bool? = nil

        agy.onTool = { name, args, done in
            expect(name == "find_apps", "received expected tool name")
            expect(args["query"] as? String == "chess", "received expected tool args")
            toolCalls += 1
            done(["success": true, "contentItems": [["type": "inputText", "text": "{\"apps\":[\"chess\"]}"]]])
        }
        agy.onDelta = { streamed.append(($0, $1)) }
        agy.onMessage = { id, text in
            expect(streamed.allSatisfy { $0.0 == id }, "stream and stored reply share one ID")
            expect(streamed.map { $0.1 }.joined() == text, "streamed chunks match the stored reply")
            expect(replyIDs.insert(id).inserted, "reply IDs survive provider ID reuse and relaunch")
            replyText = text
        }
        agy.onTurnEnd = { ok in
            turnOk = ok
        }

        agy.start(login: AntigravityLogin(binary: fakePath.path), account: { signedIn in
            expect(signedIn, "fake server reports signed in")
        }, ready: { err in
            expect(err == nil, "ACP start succeeded: \(err ?? "")")
            started = true
            expect(agy.accountEmail == "tester@example.com", "captured account email")
            expect(agy.available.count == 3, "normalized 3 base models from fake server")
            agy.say("TRIGGER_TOOL")
        })

        let deadline = Date().addingTimeInterval(15)
        while turnOk == nil && Date() < deadline {
            RunLoop.main.run(until: Date().addingTimeInterval(0.05))
        }
        expect(started, "Antigravity ACP started")
        expect(toolCalls == 1, "Loopback HTTP MCP tool round-trip succeeded")
        expect(turnOk == true, "turn completed cleanly")
        expect(replyText.contains("TOOL:{\"apps\":[\"chess\"]}"), "received MCP tool output in reply: \(replyText)")

        func send(_ client: Antigravity, _ prompt: String, success: Bool) {
            turnOk = nil
            streamed.removeAll()
            replyText = ""
            client.say(prompt)
            let limit = Date().addingTimeInterval(5)
            while turnOk == nil && Date() < limit { RunLoop.main.run(until: Date().addingTimeInterval(0.01)) }
            expect(turnOk == success && client.activeTurn == nil, "settle \(prompt) with the expected outcome")
            if success {
                expect(client.turnFailure == nil && replyText.contains(prompt), "a new turn recovers after failure")
            } else {
                expect(client.turnFailure?.info as? String == "turn_failed" && replyText.isEmpty && streamed.isEmpty,
                       "empty reply raises a visible failure without a blank chat line")
            }
        }
        send(agy, "TRIGGER_TOOL_EMPTY", success: false)
        expect(toolCalls == 2, "an empty answer must not replay a tool")
        send(agy, "TRIGGER_WHITESPACE", success: false)
        send(agy, "TRIGGER_FORMATTED", success: true)
        expect(replyText == "    TRIGGER_FORMATTED", "preserve leading whitespace in a real answer")
        agy.stop()

        // The fake reuses msg-1, just as a fresh ACP session can start again at step-1.
        let reopened = Antigravity("chat", workspace: tmp, instructions: "", tools: [])
        defer { reopened.stop() }
        reopened.onDelta = agy.onDelta
        reopened.onMessage = agy.onMessage
        reopened.onTurnEnd = agy.onTurnEnd
        started = false
        reopened.start(login: AntigravityLogin(binary: fakePath.path), account: { _ in }, ready: { err in
            expect(err == nil, "reopened ACP session is ready")
            started = true
        })
        let limit = Date().addingTimeInterval(5)
        while !started && Date() < limit { RunLoop.main.run(until: Date().addingTimeInterval(0.01)) }
        expect(started, "reopened ACP session starts")
        send(reopened, "reopened", success: true)
        expect(replyIDs.count == 3, "three distinct nonempty replies across two ACP sessions")
    }
}
