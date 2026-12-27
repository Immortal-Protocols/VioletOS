// Decode the real trusted-worker protocol, without starting a worker, model, compiler, or app.
import Foundation

final class HermeticToolchain {
    static let shared = HermeticToolchain()
    var pythonExecutable: String? { nil }
    func buildEnvironment(base: [String: String], workspace: URL, support: URL) -> [String: String] { base }
}
enum AgentSetupTool { static func withoutChariot(_ environment: [String: String]) -> [String: String] { environment } }
final class AppDelegate {
    static let shared = AppDelegate()
    var support: URL { FileManager.default.temporaryDirectory }
}

@main
enum LocalInklingSourcesHost {
    static func main() throws {
        let bytes = Data("print('exact source')".utf8)
        let inputs: [String: String] = ["python/counter/main.py": bytes.base64EncodedString(), "python/counter/app.txt": Data("Counter".utf8).base64EncodedString()]
        var message: [String: Any] = ["name": "counter", "lang": "python", "files": inputs]
        let decoded = LocalInklingBuilder.decodeSourceInputs(message)
        precondition(decoded?.files["python/counter/main.py"] == bytes)
        for path in ["credentials.json", "python/counter/.env", "target/secrets.txt", "saves/state.json", "../secret.py"] {
            var bad = inputs; bad[path] = bytes.base64EncodedString(); message["files"] = bad
            precondition(LocalInklingBuilder.decodeSourceInputs(message) == nil)
        }
        message["files"] = ["python/counter/app.txt": "Q291bnRlcg=="]
        precondition(LocalInklingBuilder.decodeSourceInputs(message) == nil)
        message["files"] = ["python/counter/main.py": "not base64", "python/counter/app.txt": "Q291bnRlcg=="]
        precondition(LocalInklingBuilder.decodeSourceInputs(message) == nil)
        message["files"] = inputs; message["name"] = "../counter"
        precondition(LocalInklingBuilder.decodeSourceInputs(message) == nil)

        let root = FileManager.default.temporaryDirectory
        let builder = LocalInklingBuilder(repo: root, workspace: root, codexHome: root, port: 0, architecture: "aarch64")
        var events: [String] = []
        var captured: [String: Data] = [:]
        builder.onSourceInputs = { name, language, files in
            precondition(name == "counter" && language == "python"); captured = files; events.append("source")
        }
        builder.onInstall = { _, _, _ in events.append("install") }
        builder.onDone = { ok, _ in events.append(ok ? "success" : "failure") }
        func feed(_ message: [String: Any]) throws {
            var data = try JSONSerialization.data(withJSONObject: message); data.append(10)
            builder.received(data) { _ in preconditionFailure("no worker started") }
        }
        builder.build("Build a counter")
        try feed(["ev": "source_inputs", "id": 1, "name": "counter", "lang": "python", "files": inputs])
        try feed(["ev": "install", "id": 1, "name": "counter", "title": "Counter", "path": "/test/artifact"])
        try feed(["ev": "done", "id": 1, "ok": true])
        precondition(events == ["source", "install", "success"] && captured["python/counter/main.py"] == bytes)
        builder.build("Next build")
        try feed(["ev": "source_inputs", "id": 1, "name": "counter", "lang": "python", "files": inputs])
        try feed(["ev": "install", "id": 2, "name": "counter", "title": "Counter", "path": "/test/artifact"])
        try feed(["ev": "done", "id": 2, "ok": true])
        precondition(events == ["source", "install", "success", "failure"], "old request's capture cannot authorize a new install")
        builder.build("Another build")
        try feed(["ev": "source_inputs", "id": 3, "name": "counter", "lang": "python", "files": inputs])
        builder.cancel()
        try feed(["ev": "install", "id": 3, "name": "counter", "title": "Counter", "path": "/test/artifact"])
        precondition(events.last == "source", "cancelled build cannot forward an install")
        print("LocalInklingSourcesHost: source allowlist, request binding, capture ordering and cancellation passed")
    }
}
