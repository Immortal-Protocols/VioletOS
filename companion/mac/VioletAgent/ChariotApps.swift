// Full-stack apps: the builder writes a backend in the workspace's
// servers/NAME/ and calls deploy_backend; this side puts it on the app's own
// Chariot agent with tools/chariot_app.py (the Chariot CLI, signed in on this
// Mac), since the builder's sandbox has no network. The phone app then talks
// to the HTTPS URL it returns.
import Foundation

enum ChariotApps {
    /// Deploy workspace/servers/NAME. Returns the tool result text for the builder.
    static func deploy(_ name: String, repo: URL, workspace: URL, log: @escaping (String) -> Void) async -> (ok: Bool, text: String) {
        guard name.range(of: #"^[a-zA-Z0-9_-]{1,80}$"#, options: .regularExpression) != nil else {
            return (false, "Invalid backend app key.")
        }
        let dir = workspace.appendingPathComponent("servers/\(name)")
        let module = dir.appendingPathComponent("worker.mjs")
        if FileManager.default.fileExists(atPath: module.path) {
            do {
                let expected = workspace.resolvingSymlinksInPath().appendingPathComponent("servers").appendingPathComponent(name).appendingPathComponent("worker.mjs")
                guard module.resolvingSymlinksInPath().standardizedFileURL == expected.standardizedFileURL else {
                    throw PublisherFailure("The module must be a file in this backend directory.")
                }
                let source = try String(contentsOf: module, encoding: .utf8)
                let release = try await Publisher.shared.publish(key: name, source: source)
                return (true, "Published backend revision \(release.revision) at " + release.url)
            } catch { return (false, error.localizedDescription) }
        }
        guard FileManager.default.fileExists(atPath: dir.appendingPathComponent("server.py").path) else {
            return (false, "Write servers/\(name)/server.py first (start from servers/example).")
        }
        guard let chariot = await CompanionAccounts.command("binary").path else {
            return (false, "Could not prepare the managed Chariot CLI. Open Settings to check it.")
        }
        defer { Task { @MainActor in await CompanionAccounts.shared.refresh() } }
        return await withCheckedContinuation { done in
            DispatchQueue.global().async {
                let p = Process()
                p.executableURL = URL(fileURLWithPath: "/usr/bin/python3")
                p.arguments = [repo.appendingPathComponent("tools/chariot_app.py").path, "deploy", name, dir.path]
                var env = ProcessInfo.processInfo.environment
                env["VIOLET_CHARIOT"] = chariot
                env["PATH"] = "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:" + (env["PATH"] ?? "")
                p.environment = env
                let out = Pipe(), err = Pipe()
                p.standardOutput = out
                p.standardError = err
                // Progress lines go to the log as they come.
                err.fileHandleForReading.readabilityHandler = { h in
                    let d = h.availableData
                    if !d.isEmpty, let s = String(data: d, encoding: .utf8) {
                        for line in s.split(separator: "\n") { log("chariot \(name): \(line)") }
                    }
                }
                do { try p.run() } catch {
                    return done.resume(returning: (false, "Could not run the deploy: \(error.localizedDescription)"))
                }
                let data = out.fileHandleForReading.readDataToEndOfFile()
                p.waitUntilExit()
                err.fileHandleForReading.readabilityHandler = nil
                let line = String(data: data, encoding: .utf8)?.split(separator: "\n").last.map(String.init) ?? ""
                let json = (try? JSONSerialization.jsonObject(with: Data(line.utf8))) as? [String: Any]
                if p.terminationStatus == 0, let url = json?["url"] as? String {
                    let fresh = (json?["created"] as? Bool) == true ? " on a new Chariot agent" : ""
                    done.resume(returning: (true, "Deployed servers/\(name)\(fresh). Its URL is \(url) (\(url)/health answers). Use this exact URL in the phone app."))
                } else {
                    done.resume(returning: (false, "The deploy failed: \(json?["error"] as? String ?? line)"))
                }
            }
        }
    }
}
