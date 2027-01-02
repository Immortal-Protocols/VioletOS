// Host tests for AgentJail (companion/mac/VioletAgent/AgentJail.swift) and the violet-jail helper
// (companion/mac/AgentJail/main.c). These run real jobs under /usr/bin/sandbox-exec with the profile the app
// uses, so they check what macOS enforces, not only the profile's text:
//  1. a build reads and writes its workspace; it cannot read or write anything else under /Users, read another
//     temp folder, read ~/.ssh inside an allowed root, or write to /usr/local-style user-owned prefixes
//  2. a build has no network; the local builder reaches 127.0.0.1 only
//  3. osascript, open and launchctl cannot be started
//  4. credentials are scrubbed from the environment, except the one sign-in an agent keeps
//  5. the helper disclaims TCC responsibility, forwards termination, and returns the job's status
import Darwin
import Foundation

@main
enum AgentJailHost {
    private static var checks = 0

    static func expect(_ ok: Bool, _ what: String) {
        if !ok { print("FAIL: \(what)"); exit(1) }
        checks += 1
    }

    @discardableResult
    static func run(_ program: String, _ args: [String], policy: AgentJail.Policy?, helper: URL? = nil,
                    env: [String: String]? = nil, keeping: Set<String> = []) -> (status: Int32, out: String) {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: program)
        p.arguments = args
        p.environment = env ?? ["PATH": "/usr/bin:/bin"]
        AgentJail.confine(p, policy: policy, keeping: keeping, helper: helper)
        let pipe = Pipe()
        p.standardOutput = pipe
        p.standardError = pipe
        try! p.run()
        let data = pipe.fileHandleForReading.readDataToEndOfFile()
        p.waitUntilExit()
        return (p.terminationStatus, String(decoding: data, as: UTF8.self))
    }

    static func sh(_ script: String, _ policy: AgentJail.Policy?, helper: URL? = nil) -> Int32 {
        run("/bin/sh", ["-c", script], policy: policy, helper: helper).status
    }

    static func main() throws {
        guard FileManager.default.isExecutableFile(atPath: "/usr/bin/sandbox-exec") else {
            print("XFAIL: AgentJailHost needs /usr/bin/sandbox-exec (macOS)")
            return
        }
        let fm = FileManager.default
        let home = fm.homeDirectoryForCurrentUser
        let scratch = fm.temporaryDirectory.appendingPathComponent("agent-jail-\(UUID().uuidString)")
        let workspace = scratch.appendingPathComponent("work space")   // a space, as Application Support has
        let toolchain = scratch.appendingPathComponent("toolchain")
        let otherTemp = scratch.appendingPathComponent("other")
        for d in [workspace, toolchain, otherTemp] { try fm.createDirectory(at: d, withIntermediateDirectories: true) }
        try "tool".write(to: toolchain.appendingPathComponent("tool.txt"), atomically: true, encoding: .utf8)
        try "other".write(to: otherTemp.appendingPathComponent("secret.txt"), atomically: true, encoding: .utf8)
        // A file of this person's, where a build has no business.
        let homeProbe = home.appendingPathComponent("Library/Caches/violet-jail-probe-\(UUID().uuidString)")
        try fm.createDirectory(at: homeProbe, withIntermediateDirectories: true)
        try "mine".write(to: homeProbe.appendingPathComponent("note.txt"), atomically: true, encoding: .utf8)
        defer { try? fm.removeItem(at: scratch); try? fm.removeItem(at: homeProbe) }

        let build = AgentJail.buildPolicy(workspace: workspace, repo: nil, toolchain: toolchain)
        let w = workspace.path, t = toolchain.path
        // 1. files
        expect(sh("/usr/bin/true", nil) == 0, "an unconfined job runs")
        expect(sh("echo hi > '\(w)/out.txt' && cat '\(w)/out.txt' >/dev/null && mkdir -p '\(w)/target/tmp'", build) == 0,
               "a build writes and reads its own workspace")
        expect(sh("cd '\(w)' && /bin/pwd >/dev/null", build) == 0, "a build can stand in its workspace")
        expect(sh("cat '\(t)/tool.txt' >/dev/null", build) == 0, "a build reads its toolchain")
        expect(sh("echo x > '\(t)/planted.txt'", build) != 0, "a build cannot change its toolchain")
        expect(sh("cat '\(otherTemp.path)/secret.txt'", build) != 0, "a build cannot read another temp folder")
        expect(sh("cat '\(homeProbe.path)/note.txt'", build) != 0, "a build cannot read the person's files")
        expect(sh("ls '\(home.path)/Desktop' '\(home.path)/Documents'", build) != 0, "a build cannot list Desktop or Documents")
        expect(sh("echo x > '\(home.path)/violet-jail-escape-\(UUID().uuidString)'", build) != 0, "a build cannot write to the home folder")
        expect(sh("echo x > /private/tmp/violet-jail-escape-\(UUID().uuidString)", build) != 0, "a build cannot write to /tmp")
        expect(sh("ls /Users", build) != 0, "a build cannot list other people's homes")
        // a checkout under the home folder is readable, but ~/.ssh inside a readable root still is not
        let wide = AgentJail.Policy(writable: [workspace], readable: [home.appendingPathComponent("Library/Caches"), home], network: .none)
        expect(sh("cat '\(homeProbe.path)/note.txt' >/dev/null", wide) == 0, "a readable root under home is readable")
        if fm.fileExists(atPath: home.appendingPathComponent(".ssh").path) {
            expect(sh("ls '\(home.path)/.ssh'", wide) != 0, "~/.ssh stays closed inside a readable root")
        }
        expect(sh("ls '\(home.path)/Library/Keychains'", wide) != 0, "Keychains stay closed inside a readable root")
        let profile = AgentJail.profile(build)
        expect(!profile.contains("(allow file-write* (subpath \"/Users\")"), "the profile opens no blanket write")

        // 2. network
        let listener = socket(AF_INET, SOCK_STREAM, 0)
        var addr = sockaddr_in()
        addr.sin_family = sa_family_t(AF_INET); addr.sin_port = 0; addr.sin_addr.s_addr = inet_addr("127.0.0.1")
        var len = socklen_t(MemoryLayout<sockaddr_in>.size)
        _ = withUnsafePointer(to: &addr) { $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { bind(listener, $0, len) } }
        listen(listener, 8)
        _ = withUnsafeMutablePointer(to: &addr) { $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { getsockname(listener, $0, &len) } }
        let port = Int(UInt16(bigEndian: addr.sin_port))
        let probe = "/usr/bin/nc -z -G 2 127.0.0.1 \(port)"
        expect(sh(probe, nil) == 0, "the probe port answers outside the jail")
        expect(sh(probe, build) != 0, "a build has no network, not even this Mac")
        var loop = build; loop.network = .loopback
        expect(sh(probe, loop) == 0, "the local builder reaches 127.0.0.1")
        expect(sh("/usr/bin/nc -z -G 2 1.1.1.1 443", loop) != 0, "the local builder cannot reach the internet")
        close(listener)

        // 3. programs that reach outside the box
        expect(sh("/usr/bin/osascript -e 'return 1'", build) != 0, "a build cannot send Apple events")
        expect(sh("/usr/bin/open -a Terminal", build) != 0, "a build cannot open apps")
        expect(sh("/bin/launchctl list", build) != 0, "a build cannot use launchctl")
        expect(sh("/usr/bin/security find-generic-password -s none", build) != 0, "a build cannot use the Keychain tool")

        // 4. environment
        let env = ["PATH": "/usr/bin:/bin", "HOME": home.path, "SSH_AUTH_SOCK": "/tmp/agent.sock", "GITHUB_TOKEN": "ghp_x",
                   "GH_TOKEN": "gho_x", "AWS_SECRET_ACCESS_KEY": "a", "OPENAI_API_KEY": "sk-x", "ANTHROPIC_API_KEY": "sk-ant",
                   "CHARIOT_ROOM": "r", "MY_SERVICE_TOKEN": "t", "VIOLET_ARCH": "aarch64", "CARGO_HOME": "/c"]
        let seen = run("/usr/bin/env", [], policy: build, env: env, keeping: ["ANTHROPIC_API_KEY"]).out
        for gone in ["SSH_AUTH_SOCK", "GITHUB_TOKEN", "GH_TOKEN", "AWS_SECRET_ACCESS_KEY", "OPENAI_API_KEY", "CHARIOT_ROOM", "MY_SERVICE_TOKEN"] {
            expect(!seen.contains(gone + "="), "\(gone) is scrubbed")
        }
        for kept in ["VIOLET_ARCH=aarch64", "CARGO_HOME=/c", "ANTHROPIC_API_KEY=sk-ant", "PATH="] {
            expect(seen.contains(kept), "\(kept) is kept")
        }

        // 5. the helper
        let src = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("AgentJail/main.c")
        guard fm.isExecutableFile(atPath: "/usr/bin/clang") else {
            print("XFAIL: AgentJailHost helper checks need clang; \(checks) checks passed")
            return
        }
        let helper = scratch.appendingPathComponent("violet-jail")
        let probeSrc = scratch.appendingPathComponent("responsible.c")
        let probeBin = workspace.appendingPathComponent("responsible")
        try """
        #include <dlfcn.h>
        #include <stdio.h>
        #include <unistd.h>
        int main(void) {
            pid_t (*f)(pid_t) = (pid_t (*)(pid_t))dlsym(RTLD_DEFAULT, "responsibility_get_pid_responsible_for_pid");
            if (!f) return 2;
            printf("%d %d\\n", (int)getpid(), (int)f(getpid()));
            return 0;
        }
        """.write(to: probeSrc, atomically: true, encoding: .utf8)
        for (input, output) in [(src.path, helper.path), (probeSrc.path, probeBin.path)] {
            let cc = Process()
            cc.executableURL = URL(fileURLWithPath: "/usr/bin/clang")
            cc.arguments = ["-O2", "-Wall", "-Wextra", "-Werror", input, "-o", output]
            try cc.run(); cc.waitUntilExit()
            expect(cc.terminationStatus == 0, "compile \(input)")
        }
        func responsible(_ helper: URL?) -> (Int, Int) {
            let parts = run(probeBin.path, [], policy: build, helper: helper).out
                .split(whereSeparator: \.isWhitespace).compactMap { Int($0) }
            return parts.count == 2 ? (parts[0], parts[1]) : (-1, -2)
        }
        let before = responsible(nil)
        expect(before.0 != before.1, "without the helper a job is not responsible for itself (the test's parent is)")
        let after = responsible(helper)
        expect(after.0 == after.1, "under violet-jail a job is responsible for itself, so the app's TCC grants do not apply")
        expect(sh("exit 7", build, helper: helper) == 7, "the helper returns the job's status")
        expect(sh("cat '\(homeProbe.path)/note.txt'", build, helper: helper) != 0, "the helper keeps the Seatbelt profile")
        let sleeper = Process()
        sleeper.executableURL = URL(fileURLWithPath: "/bin/sleep")
        sleeper.arguments = ["30"]
        AgentJail.confine(sleeper, policy: nil, helper: helper)
        try sleeper.run()
        usleep(300_000)
        sleeper.terminate()
        let started = Date()
        sleeper.waitUntilExit()
        expect(Date().timeIntervalSince(started) < 5, "terminating the helper stops the job")
        expect(sleeper.terminationStatus == 128 + SIGTERM, "the job ends on the forwarded SIGTERM")
        // forceStop kills the job's children too, though they outlive a SIGKILLed helper otherwise
        let marker = "\(Int.random(in: 100_000...999_999))"
        let family = Process()
        family.executableURL = URL(fileURLWithPath: "/bin/sh")
        family.arguments = ["-c", "/bin/sleep 7\(marker) & wait"]
        AgentJail.confine(family, policy: nil, helper: helper)
        try family.run()
        usleep(300_000)
        AgentJail.forceStop(family)
        family.waitUntilExit()
        usleep(200_000)
        let look = Process()
        look.executableURL = URL(fileURLWithPath: "/usr/bin/pgrep")
        look.arguments = ["-f", "sleep 7\(marker)"]
        look.standardOutput = FileHandle.nullDevice
        try look.run(); look.waitUntilExit()
        expect(look.terminationStatus != 0, "forceStop leaves none of the job's processes running")
        let bad = Process()
        bad.executableURL = helper
        bad.arguments = ["--", "sh", "-c", "true"]
        bad.standardError = FileHandle.nullDevice
        try bad.run(); bad.waitUntilExit()
        expect(bad.terminationStatus == 64, "the helper refuses a program without an absolute path")
        print("AgentJailHost: \(checks) checks passed")
    }
}
