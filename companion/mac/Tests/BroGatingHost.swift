// Compile alongside VioletAgent/LocalModelsStatus.swift, VioletAgent/VoiceBackend.swift, and VioletAgent/BroAgent.swift.
import Foundation

@main
enum BroGatingHost {
    private static func fail(_ message: String) -> Never {
        fputs("FAIL: \(message)\n", stderr)
        exit(1)
    }

    private static func assertTrue(_ cond: @autoclosure () -> Bool, _ message: String) {
        if !cond() { fail(message) }
    }

    private static func assertEqual<T: Equatable>(_ actual: T, _ expected: T, _ message: String) {
        if actual != expected {
            fail("\(message) (expected \(expected), got \(actual))")
        }
    }

    static func main() throws {
        try testTokenPathAndPairTokenValidation()
        try testBackendKindGating()
        try testLiveModelChoicesAndPickAction()
        print("BroGatingHost: ok")
    }

    private static func testTokenPathAndPairTokenValidation() throws {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.appendingPathComponent("violet-bro-gating-\(UUID().uuidString)", isDirectory: true)
        try fm.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: root) }

        // Empty or whitespace BRO_PAIR_TOKEN_PATH must resolve to nil and return false (never "/" or ~/.config fallback).
        assertTrue(BroAgent.resolvedTokenPath(environment: ["BRO_PAIR_TOKEN_PATH": ""]) == nil,
                   "empty BRO_PAIR_TOKEN_PATH must resolve to nil")
        assertTrue(BroAgent.resolvedTokenPath(environment: ["BRO_PAIR_TOKEN_PATH": "   \n\t "]) == nil,
                   "whitespace BRO_PAIR_TOKEN_PATH must resolve to nil")
        assertTrue(!BroAgent.hasPairToken(environment: ["BRO_PAIR_TOKEN_PATH": ""]),
                   "empty BRO_PAIR_TOKEN_PATH must not report a pair token")
        assertTrue(!BroAgent.hasPairToken(environment: ["BRO_PAIR_TOKEN_PATH": "   \t\n"]),
                   "whitespace BRO_PAIR_TOKEN_PATH must not report a pair token")

        // Tilde expansion.
        let tildeURL = BroAgent.resolvedTokenPath(environment: ["BRO_PAIR_TOKEN_PATH": "~/.config/test-bro-token"])
        assertEqual(tildeURL?.path, NSHomeDirectory() + "/.config/test-bro-token", "tilde path should expand")

        // Nonexistent file.
        let missingPath = root.appendingPathComponent("missing-pair-token")
        assertTrue(!BroAgent.hasPairToken(environment: ["BRO_PAIR_TOKEN_PATH": missingPath.path]),
                   "missing token file must return false")

        // Directory instead of regular file.
        let dirPath = root.appendingPathComponent("token-dir", isDirectory: true)
        try fm.createDirectory(at: dirPath, withIntermediateDirectories: true)
        assertTrue(!BroAgent.hasPairToken(environment: ["BRO_PAIR_TOKEN_PATH": dirPath.path]),
                   "directory at BRO_PAIR_TOKEN_PATH must return false")

        // Empty file & whitespace-only file.
        let emptyFile = root.appendingPathComponent("empty-token")
        try Data().write(to: emptyFile)
        assertTrue(!BroAgent.hasPairToken(environment: ["BRO_PAIR_TOKEN_PATH": emptyFile.path]),
                   "0-byte token file must return false")

        let wsFile = root.appendingPathComponent("whitespace-token")
        try Data("   \n\t  \n".utf8).write(to: wsFile)
        assertTrue(!BroAgent.hasPairToken(environment: ["BRO_PAIR_TOKEN_PATH": wsFile.path]),
                   "whitespace-only token file must return false")

        // Oversized file (> 65,536 bytes).
        let hugeFile = root.appendingPathComponent("huge-token")
        try Data(repeating: 0x61, count: 65_537).write(to: hugeFile)
        assertTrue(!BroAgent.hasPairToken(environment: ["BRO_PAIR_TOKEN_PATH": hugeFile.path]),
                   "oversized token file must return false")

        // Broken symlink.
        let brokenLink = root.appendingPathComponent("broken-link")
        try fm.createSymbolicLink(at: brokenLink, withDestinationURL: missingPath)
        assertTrue(!BroAgent.hasPairToken(environment: ["BRO_PAIR_TOKEN_PATH": brokenLink.path]),
                   "broken symlink must return false")

        // Valid regular file (with surrounding whitespace/newline) and valid symlink.
        let validFile = root.appendingPathComponent("valid-token")
        try Data("  bro-pair-secret-123 \n".utf8).write(to: validFile)
        assertEqual(BroAgent.readPairToken(at: validFile), "bro-pair-secret-123",
                    "valid token file should trim whitespace and return token")
        assertTrue(BroAgent.hasPairToken(environment: ["BRO_PAIR_TOKEN_PATH": validFile.path]),
                   "valid token file must return true")

        let validLink = root.appendingPathComponent("valid-link")
        try fm.createSymbolicLink(at: validLink, withDestinationURL: validFile)
        assertEqual(BroAgent.readPairToken(at: validLink), "bro-pair-secret-123",
                    "valid symlink should resolve and return trimmed token")
        assertTrue(BroAgent.hasPairToken(environment: ["BRO_PAIR_TOKEN_PATH": validLink.path]),
                   "valid symlink must return true")

        // Dynamic creation and deletion against process environment & live BroAgent telemetrySnapshot.
        let prevEnv = ProcessInfo.processInfo.environment["BRO_PAIR_TOKEN_PATH"]
        defer {
            if let prevEnv {
                setenv("BRO_PAIR_TOKEN_PATH", prevEnv, 1)
            } else {
                unsetenv("BRO_PAIR_TOKEN_PATH")
            }
        }

        let dynamicPath = root.appendingPathComponent("dynamic-token")
        let receiptPath = root.appendingPathComponent("bro-build-receipt.json")
        setenv("BRO_PAIR_TOKEN_PATH", dynamicPath.path, 1)

        // Instantiate BroAgent while the token file does NOT exist.
        let bro = BroAgent(buildReceipt: receiptPath)
        assertTrue(!BroAgent.hasPairToken(), "hasPairToken() must be false before dynamic file creation")
        assertTrue(!bro.telemetrySnapshot(selected: false, activity: "idle").hasPairToken,
                   "telemetrySnapshot must report false before token creation")

        // Create the token file after BroAgent was initialized.
        try Data("dynamic-secret\n".utf8).write(to: dynamicPath)
        assertTrue(BroAgent.hasPairToken(), "hasPairToken() must update dynamically on token creation")
        assertTrue(bro.telemetrySnapshot(selected: true, activity: "idle").hasPairToken,
                   "telemetrySnapshot must dynamically detect newly created token")

        // Delete the token file at runtime.
        try fm.removeItem(at: dynamicPath)
        assertTrue(!BroAgent.hasPairToken(), "hasPairToken() must update dynamically on token deletion")
        assertTrue(!bro.telemetrySnapshot(selected: true, activity: "idle").hasPairToken,
                   "telemetrySnapshot must dynamically detect token deletion")
    }

    private static func testBackendKindGating() throws {
        assertEqual(AgentBackendKind.availableCases(hasBroPairToken: false), [.local, .codex],
                    "availableCases without token must exclude .bro")
        assertEqual(AgentBackendKind.availableCases(hasBroPairToken: true), [.local, .codex, .bro],
                    "availableCases with token must include .local and .bro")

        assertEqual(AgentBackendKind.resolved(.local, hasBroPairToken: false), .local,
                    "resolved(.local) without token stays .local")
        assertEqual(AgentBackendKind.resolved(.bro, hasBroPairToken: false), .local,
                    "resolved(.bro) without token falls back to .local")
        assertEqual(AgentBackendKind.resolved(.local, hasBroPairToken: true), .local,
                    "resolved(.local) with token stays .local")
        assertEqual(AgentBackendKind.resolved(.bro, hasBroPairToken: true), .bro,
                    "resolved(.bro) with token stays .bro")

        for stored in [nil, "", "local", "rose", "bro", "unknown"] {
            assertEqual(AgentBackendKind.resolved(fromStored: stored, hasBroPairToken: false), .local,
                        "stored backend '\(stored ?? "<nil>")' without token must resolve to .local")
        }
        assertEqual(AgentBackendKind.resolved(fromStored: "bro", hasBroPairToken: true), .bro,
                    "stored 'bro' with token resolves to .bro")
        assertEqual(AgentBackendKind.resolved(fromStored: "local", hasBroPairToken: true), .local,
                    "stored 'local' with token resolves to .local")
        assertEqual(AgentBackendKind.resolved(fromStored: "rose", hasBroPairToken: true), .local,
                    "stored legacy 'rose' with token resolves to .local")
        assertEqual(AgentBackendKind.resolved(fromStored: nil, hasBroPairToken: true), .local,
                    "stored nil with token defaults to .local")
    }

    private static func testLiveModelChoicesAndPickAction() throws {
        // Signing in makes ChatGPT available without changing the owner's selection.
        // The same explicit selection survives signed-out, signed-in and token changes.
        for signedIn in [false, true] {
            for token in [false, true] {
                let expectedIDs = token ? ["local", "codex", "bro"] : ["local", "codex"]
                for backend in [AgentBackendKind.local, .codex, .bro] {
                    let choices = AgentModelChoices.liveChoices(backendKind: backend, signedIn: signedIn,
                                                               hasBroPairToken: token)
                    assertEqual(choices.map(\.id), expectedIDs, "Only Bro requires a pair token")
                    let expected = backend == .bro && !token ? "local" : backend.rawValue
                    assertEqual(choices.filter(\.selected).map(\.id), [expected],
                                "Selection must depend on intent, never account sign-in")
                }
                assertEqual(AgentModelChoices.pickActionBackend(for: "codex", hasBroPairToken: token), .codex,
                            "Explicit ChatGPT selection must persist as its own backend")
                assertEqual(AgentModelChoices.pickActionBackend(for: "local", hasBroPairToken: token), .local,
                            "Explicit Violet must remain local")
                assertEqual(AgentModelChoices.pickActionBackend(for: "bro", hasBroPairToken: token),
                            token ? .bro : .local, "Bro availability follows its token")
                assertEqual(AgentBackendKind.resolved(fromStored: "codex", hasBroPairToken: token), .codex,
                            "Restart must restore ChatGPT independently of Bro availability")
            }
        }

        // Verify default-parameter behavior with process environment.
        let fm = FileManager.default
        let root = fm.temporaryDirectory.appendingPathComponent("violet-bro-env-choices-\(UUID().uuidString)", isDirectory: true)
        try fm.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: root) }

        let prevEnv = ProcessInfo.processInfo.environment["BRO_PAIR_TOKEN_PATH"]
        defer {
            if let prevEnv {
                setenv("BRO_PAIR_TOKEN_PATH", prevEnv, 1)
            } else {
                unsetenv("BRO_PAIR_TOKEN_PATH")
            }
        }

        setenv("BRO_PAIR_TOKEN_PATH", "", 1)
        assertEqual(AgentBackendKind.availableCases(), [.local, .codex], "default availableCases hides Bro when env empty")
        assertEqual(AgentModelChoices.liveChoices(backendKind: .bro, signedIn: false).map(\.id), ["local", "codex"],
                    "default liveChoices hides Bro when env empty")
        assertEqual(AgentModelChoices.pickActionBackend(for: "bro"), .local,
                    "default pickActionBackend rejects bro when env empty")

        let tokenFile = root.appendingPathComponent("pair-token")
        try Data("token-xyz\n".utf8).write(to: tokenFile)
        setenv("BRO_PAIR_TOKEN_PATH", tokenFile.path, 1)
        assertEqual(AgentBackendKind.availableCases(), [.local, .codex, .bro], "default availableCases shows Bro when token valid")
        assertEqual(AgentModelChoices.liveChoices(backendKind: .bro, signedIn: false).map(\.id), ["local", "codex", "bro"],
                    "default liveChoices shows Bro when token valid")
        assertEqual(AgentModelChoices.pickActionBackend(for: "bro"), .bro,
                    "default pickActionBackend allows bro when token valid")
    }
}
