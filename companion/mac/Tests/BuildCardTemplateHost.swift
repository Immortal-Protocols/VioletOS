// First-launch Build card readiness. No app process, model or device is started.
import Foundation

@main
enum BuildCardTemplateHost {
    static func main() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let file = BuildCardSource(language: .rust, package: "counter")
        var warmed = false
        try await file.prepareTemplate(root) {
            // Setup has started but has not published its files when the card arrives.
            await Task.yield()
            for path in ["build", "pylib/violet.py", "Cargo.toml", "apps/example/src/main.rs"] {
                let destination = root.appendingPathComponent(path)
                try! FileManager.default.createDirectory(at: destination.deletingLastPathComponent(), withIntermediateDirectories: true)
                try! "SDK".write(to: destination, atomically: true, encoding: .utf8)
            }
            warmed = true
            return true
        }
        precondition(warmed, "first-launch card waits for shared warmup")
        let clone = root.deletingLastPathComponent().appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: clone) }
        try FileManager.default.copyItem(at: root, to: clone)
        precondition(FileManager.default.isReadableFile(atPath: clone.appendingPathComponent("apps/example/src/main.rs").path),
                     "the writer receives a complete template, not an empty fallback")
        do {
            try await file.prepareTemplate(root) { false }
            preconditionFailure("failed warmup must prevent writer preparation")
        } catch { precondition((error as NSError).code == 1) }
        try FileManager.default.removeItem(at: root.appendingPathComponent("apps/example/src/main.rs"))
        do {
            try await file.prepareTemplate(root) { true }
            preconditionFailure("partial SDK must fail before copying or starting the writer")
        } catch { precondition((error as NSError).code == 2) }
        // Python cards do not require a Rust example when only that runtime is available.
        try await BuildCardSource(language: .python, package: "counter").prepareTemplate(root) { true }
        let success = #"{"ok":true,"path":"target/agent-out/counter"}"#
        precondition(BuildCardSource.compilerResult(stdout: success, exitCode: 1) == nil)
        precondition(BuildCardSource.compilerResult(stdout: success + "\nwarning", exitCode: 0)?.path == "target/agent-out/counter")
        for invalid in ["", "garbage", #"{"ok":true}"#, #"{"ok":true,"path":""}"#, success + "\n" + #"{"ok":false}"#] {
            precondition(BuildCardSource.compilerResult(stdout: invalid, exitCode: 0) == nil)
        }
        let signature = "error[E0061]: this function takes 3 arguments\nApp::run(title: &str, state: S, view: F)"
        let compiler = String(repeating: "Compiling dependency\n", count: 150) + signature + String(repeating: "\nnote: other details", count: 120)
        let feedback = BuildCardSource.compilerFeedback(compiler)
        precondition(feedback.hasPrefix("error[E0061]"), "drop setup noise before the first diagnostic")
        precondition(feedback.contains("App::run(title: &str, state: S, view: F)"), "retain the SDK signature that tail-only feedback lost")
        let repair = file.repairPrompt(compiler)
        precondition(repair.contains("ui.card_stat(label: &str, value: &str)"))
        precondition(repair.contains("Buttons return bool; do not pass callbacks"))
        precondition(repair.contains(signature), "repair receives actual compiler details and correct API")
        let huge = signature + String(repeating: "x", count: 20_000) + "last diagnostic"
        let bounded = BuildCardSource.compilerFeedback(huge)
        precondition(bounded.contains(signature) && bounded.hasSuffix("last diagnostic") && bounded.count < 12_100)
        precondition(!BuildCardSource(language: .python, package: "counter").repairPrompt("SyntaxError").contains("App::run"))
        let c = BuildCardSource(language: .c, package: "counter")
        let cRepair = c.repairPrompt("error: undeclared identifier")
        precondition(c.filename == "phone.c" && cRepair.contains(BuildCardSource.cUIExample))
        for token in ["/dev/violet/screen", "/dev/violet/events", "0x5601", "MAP_SHARED",
                      "write(screen, rect, sizeof rect)", "read(events, &e, sizeof e)"] {
            precondition(BuildCardSource.cUIExample.contains(token), "missing C screen or event operation: \(token)")
        }
        precondition(cRepair.contains("error: undeclared identifier") && !cRepair.contains("App::run"))
        buildFailures()
        if CommandLine.arguments.count == 3, CommandLine.arguments[1] == "--write-c-example" {
            try BuildCardSource.cUIExample.write(toFile: CommandLine.arguments[2], atomically: true, encoding: .utf8)
        }
        if CommandLine.arguments.count == 3, CommandLine.arguments[1] == "--write-rust-example" {
            try BuildCardSource.rustUIExample.write(toFile: CommandLine.arguments[2], atomically: true, encoding: .utf8)
        }
        print("BuildCardTemplateHost: readiness and writer repair regressions passed")
    }

    /// What the owner's card and the agent are each told about a build that failed.
    static func buildFailures() {
        let errors = "error[E0308]: mismatched types\n --> apps/one/src/main.rs:4:31\n  |\n4 | ui.card_stat(\"Count\", *n);\n  | expected `&str`, found `i32`"
        let line = "mismatched types: expected `&str`, found `i32` (src/main.rs line 4)"
        let json = "{\"ok\": false, \"name\": \"one\", \"error\": \"\(line)\", \"errors\": 1, \"seconds\": 0.1}"
        let split = BuildFailure(stdout: json + "\n", stderr: errors + "\n")
        precondition(split.summary == line && split.diagnostics == errors && !split.setup)
        precondition(BuildFailure(stdout: errors + "\n" + json) == split, "one pipe or two, the same failure; the result line is not shown")
        precondition(split.card.hasPrefix(BuildFailure.lead + line + "\n\n") && split.card.hasSuffix(errors))

        // through the tool's answer to the agent and back to the card
        let answer: [String: Any] = CapabilityErrorPayload.buildFailed(split.forAgent)
        precondition(split.forAgent.contains(errors) && split.forAgent.hasSuffix(BuildFailure.repair))
        precondition(BuildFailure(toolResponse: answer) == split)
        precondition(BuildFailure(toolResponse: ["success": true, "contentItems": []]) == nil)
        precondition(BuildFailure(toolResponse: CapabilityErrorPayload.other) == nil, "a refused tool says nothing about the app")

        let setup = BuildFailure(stdout: #"{"ok": false, "name": "c", "error": "Install cargo", "setup": true}"#, stderr: "Install cargo")
        precondition(setup.setup && setup.forAgent.hasSuffix(BuildFailure.noRepair) && !setup.forAgent.contains(BuildFailure.repair))
        precondition(BuildFailure(toolResponse: CapabilityErrorPayload.buildFailed(setup.forAgent))?.setup == true)

        // tools that give no summary: cargo itself, clang, Python, silence
        let cargo = "   Compiling one\nwarning: unused\n" + errors + "\nerror: could not compile `one`"
        precondition(BuildFailure(stdout: "", stderr: cargo).summary == "mismatched types")
        precondition(BuildFailure(stdout: "", stderr: "In file included\nphone.c:3:5: error: expected ';'\n").summary == "phone.c:3:5: error: expected ';'")
        precondition(BuildFailure(stdout: "", stderr: "Traceback (most recent call last):\n  File \"main.py\", line 4\nNameError: x").summary == "NameError: x")
        precondition(BuildFailure(stdout: "", stderr: "").summary == "The build tools gave no reason.")

        // `./build NAME` in an agent's shell, and commands that are no build
        precondition(BuildFailure.shell(errors + "\n" + json)?.failure == split)
        let worked = BuildFailure.shell(#"{"ok": true, "name": "one", "path": "/w/one"}"#)
        precondition(worked?.name == "one" && worked?.failure == nil)
        for other in ["", "total 4", #"{"ok": true}"#, #"{"ok": false, "name": "x"}"#] { precondition(BuildFailure.shell(other) == nil) }

        let many = BuildFailure(summary: line, diagnostics: String(repeating: errors + "\n\n", count: 60))
        precondition(many.card.count < 4_300 && many.card.contains(errors), "a kept card stays small")
    }
}

/// The shapes CapabilityError.aiToolPayload gives (CapabilityCatalog.swift).
enum CapabilityErrorPayload {
    static func buildFailed(_ message: String) -> [String: Any] { payload("build_failed", message) }
    static let other = payload("forbidden", "Only the selected app may be changed.")
    private static func payload(_ code: String, _ message: String) -> [String: Any] {
        let data = try! JSONSerialization.data(withJSONObject: ["ok": false, "errorCode": code, "error": message])
        return ["success": false, "contentItems": [["type": "inputText", "text": String(decoding: data, as: UTF8.self)]]]
    }
}
