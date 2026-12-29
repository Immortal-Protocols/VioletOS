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
        if CommandLine.arguments.count == 3, CommandLine.arguments[1] == "--write-c-example" {
            try BuildCardSource.cUIExample.write(toFile: CommandLine.arguments[2], atomically: true, encoding: .utf8)
        }
        if CommandLine.arguments.count == 3, CommandLine.arguments[1] == "--write-rust-example" {
            try BuildCardSource.rustUIExample.write(toFile: CommandLine.arguments[2], atomically: true, encoding: .utf8)
        }
        print("BuildCardTemplateHost: readiness and writer repair regressions passed")
    }
}
