import Foundation

@main enum ProjectHistoryHost {
    static let fm = FileManager.default
    static func require(_ condition: @autoclosure () throws -> Bool, _ description: String) throws {
        if try !condition() { throw TestFailure(message: description) }
    }
    struct TestFailure: Error { let message: String }
    static func refused(_ description: String, _ action: () throws -> Void) throws {
        do { try action() } catch { return }
        throw TestFailure(message: description)
    }
    static func main() throws {
        let root = fm.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent("violet-history-" + UUID().uuidString)
        try fm.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: root) }
        let privateRoot = root.appendingPathComponent("private-history")
        let writable = root.appendingPathComponent("editable")
        try fm.createDirectory(at: writable, withIntermediateDirectories: true)
        let git = URL(fileURLWithPath: "/usr/bin/git")
        let history = try ProjectHistory(root: privateRoot, gitExecutable: git, writableRoots: [writable])
        let id = UUID(), otherID = UUID()
        let meta = ProjectHistory.Metadata(artifactSHA256: String(repeating: "a", count: 64),
            toolchain: "bundled-rust-1", dependencies: ["libc": "0.2.191"], createdAt: Date(timeIntervalSince1970: 123))
        let firstFiles = ["src/main.rs": Data("first +1".utf8), "Cargo.toml": Data("manifest".utf8),
                          "Cargo.lock": Data("lock".utf8), "assets/circle.png": Data([0, 1, 2])]
        let first = try history.checkpoint(projectID: id, files: firstFiles, metadata: meta)
        var secondFiles = firstFiles
        secondFiles["src/main.rs"] = Data("second +3".utf8)
        secondFiles.removeValue(forKey: "assets/circle.png")
        let second = try history.checkpoint(projectID: id, files: secondFiles, metadata: meta)
        try require(first.commit != second.commit, "different source gets its own commit")
        let restarted = try ProjectHistory(root: privateRoot, gitExecutable: git, writableRoots: [writable])
        try require(try restarted.revisions(projectID: id) == [second, first], "ordered history and provenance survive restart")
        let restored = writable.appendingPathComponent("restored")
        try restarted.restore(projectID: id, revision: first.commit, to: restored)
        for (path, bytes) in firstFiles {
            try require(try Data(contentsOf: restored.appendingPathComponent(path)) == bytes, "restore exact source: " + path)
        }
        let restoredSecond = writable.appendingPathComponent("restored-second")
        try restarted.restore(projectID: id, revision: second.commit, to: restoredSecond)
        try require(!fm.fileExists(atPath: restoredSecond.appendingPathComponent("assets/circle.png").path), "deleted source files stay absent in the matching revision")
        try require(try restarted.revisions(projectID: id) == [second, first], "restore does not discard newer revisions")
        try refused("existing source folder was replaced") {
            try restarted.restore(projectID: id, revision: second.commit, to: restored)
        }
        try require(try Data(contentsOf: restored.appendingPathComponent("src/main.rs")) == firstFiles["src/main.rs"], "existing restored source stays intact")
        let rollback = try restarted.checkpoint(projectID: id, files: firstFiles, metadata: meta)
        try require(try restarted.revisions(projectID: id) == [rollback, second, first], "rollback rebuild can append while preserving later history")
        let separate = try history.checkpoint(projectID: otherID, files: ["main.py": Data("print(7)".utf8)], metadata: meta)
        try refused("another project's hash was restored") {
            try history.restore(projectID: id, revision: separate.commit, to: writable.appendingPathComponent("cross-project"))
        }
        try require(try history.revisions(projectID: otherID) == [separate], "projects have isolated histories")
        for path in ["../main.rs", "/main.rs", "src//main.rs", "src/./main.rs", ".git/config", ".env", "credentials.json",
                     "secrets.json", "pairing-keys.json", ".git/hooks/item", ".violet-mod.json", "saves/progress.json", "data/user.txt", "a/../app.bin"] {
            try require(!ProjectHistory.sourcePathAllowed(path), "rejected non-source path: " + path)
            try refused("unsafe file accepted") { _ = try history.checkpoint(projectID: id, files: [path: Data("private".utf8)], metadata: meta) }
        }
        try refused("conflicting file and directory accepted") {
            _ = try history.checkpoint(projectID: id, files: ["src.rs": Data(), "src.rs/main.rs": Data()], metadata: meta)
        }
        try require(try history.revisions(projectID: id).count == 3, "failed checkpoint does not change history")
        try refused("history created within model-writable root") {
            _ = try ProjectHistory(root: writable.appendingPathComponent("history"), gitExecutable: git, writableRoots: [writable])
        }
        let linked = writable.appendingPathComponent("linked")
        try fm.createSymbolicLink(at: linked, withDestinationURL: privateRoot)
        try refused("restore traversed a link") { try history.restore(projectID: id, revision: first.commit, to: linked.appendingPathComponent("escape")) }
        try refused("argument was used as a revision") { try history.restore(projectID: id, revision: "--all", to: writable.appendingPathComponent("argument")) }

        // Local repository config is private app data, but reject a changed one rather
        // than evaluating includes, external commands, remotes or user hooks.
        let repo = privateRoot.appendingPathComponent(otherID.uuidString.lowercased() + ".git")
        try Data("[include]\npath = /etc/gitconfig\n".utf8).write(to: repo.appendingPathComponent("config"))
        try refused("untrusted repository config read") { _ = try history.revisions(projectID: otherID) }
        let control = privateRoot.appendingPathComponent(id.uuidString.lowercased() + ".git/objects/info/alternates")
        try Data("/outside/objects\n".utf8).write(to: control)
        try refused("alternate object source accepted") { _ = try history.revisions(projectID: id) }
        try fm.removeItem(at: control)

        // The injected executable receives a clean environment even when its caller
        // has Git-specific or credential environment variables set.
        let wrapper = root.appendingPathComponent("git-wrapper")
        let envLog = root.appendingPathComponent("environment.txt")
        let script = "#!/bin/sh\n/usr/bin/env > '" + envLog.path + "'\nexec /usr/bin/git \"$@\"\n"
        try Data(script.utf8).write(to: wrapper)
        try fm.setAttributes([.posixPermissions: 0o700], ofItemAtPath: wrapper.path)
        setenv("GIT_CONFIG_COUNT", "1", 1)
        setenv("GIT_CONFIG_KEY_0", "core.hooksPath", 1)
        setenv("GIT_CONFIG_VALUE_0", "/outside/hooks", 1)
        setenv("VIOLET_TEST_SECRET", "not-for-git", 1)
        defer { unsetenv("GIT_CONFIG_COUNT"); unsetenv("GIT_CONFIG_KEY_0"); unsetenv("GIT_CONFIG_VALUE_0"); unsetenv("VIOLET_TEST_SECRET") }
        let injected = try ProjectHistory(root: root.appendingPathComponent("injected"), gitExecutable: wrapper)
        _ = try injected.checkpoint(projectID: UUID(), files: ["main.py": Data("print(1)".utf8)], metadata: meta)
        let environment = try String(contentsOf: envLog, encoding: .utf8)
        try require(!environment.contains("not-for-git") && !environment.contains("/outside/hooks"), "Git inherits no caller secrets or injected config")
        try require(environment.contains("GIT_CONFIG_GLOBAL=/dev/null") && environment.contains("GIT_TERMINAL_PROMPT=0"), "Git ignores user configuration and interactive authentication")
        print("ProjectHistoryHost: all tests passed")
    }
}
