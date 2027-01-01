// AgentJail: how Violet Agent starts code it did not write on this Mac (app builds, Mac previews, the local
// builder, and the Codex, Claude Code and Antigravity CLIs), so a build or an agent cannot reach the rest of the Mac.
// The design is Invariant 4 of docs/agent-security-rfc.md (PR #602), part of M6 in docs/security-privacy-rfc.md.
//
// Three layers, each independent of the others:
//
//  1. Responsibility. Every job starts through Contents/Helpers/violet-jail (companion/mac/AgentJail/main.c), which
//     spawns it with TCC responsibility disclaimed. The microphone, camera, screen recording, Accessibility,
//     Automation and protected-folder grants the person gave Violet Agent then do not apply to the job.
//  2. Seatbelt. Builds, previews and the local builder run under `sandbox-exec` with `profile(_:)`: nothing under
//     /Users, /Volumes or the shared temp folders except the roots the job is given, writes only to its own
//     folders, no Apple events, pasteboard, Keychain or TCC services, no `open`/`osascript`/`launchctl`, and the
//     network the job needs (none for a build). Coding-agent CLIs are not wrapped: each applies its own Seatbelt
//     profile to the commands it runs, and macOS does not let a sandboxed process apply another one.
//  3. Environment. `scrubbed(_:keeping:)` drops the SSH agent socket, API tokens and other credentials from what
//     the job inherits, except the one variable an agent needs to sign in.
import Foundation

enum AgentJail {
    enum Network: Equatable {
        /// no sockets at all, other than Unix-domain ones (a build)
        case none
        /// this Mac only: 127.0.0.1 and ::1 (the local builder talks to its model server)
        case loopback
        /// any host (a preview of an app that talks to its backend)
        case outbound
    }

    struct Policy: Equatable {
        /// read and write: the job's workspace, its target and temp folders
        var writable: [URL]
        /// read only: toolchains, the OS checkout the app builds against
        var readable: [URL] = []
        var network: Network = .none
        /// closed even inside a readable root: other phones' workspaces, other worktrees
        var closed: [URL] = []
        var home = FileManager.default.homeDirectoryForCurrentUser
    }

    /// Folders in the home directory that stay closed even inside a readable root (a checkout under ~/Documents,
    /// say), and files that look like keys anywhere in it.
    static let privateHomeFolders = [".ssh", ".gnupg", ".aws", ".config/gh", ".netrc", ".docker", ".kube",
                                     "Library/Keychains", "Library/Cookies", "Library/Mail", "Library/Messages",
                                     "Library/Safari", "Library/Application Support/com.apple.TCC"]

    /// System services a build has no use for and that reach outside its box.
    static let closedServices = ["com.apple.tccd", "com.apple.tccd.system", "com.apple.pasteboard.1",
                                 "com.apple.SecurityServer", "com.apple.security.agent", "com.apple.securityd.xpc",
                                 "com.apple.screencapture.interactive", "com.apple.replayd",
                                 "com.apple.coreservices.appleevents", "com.apple.accessibility.AXVisualSupportAgent"]
    /// LaunchServices would let a job have an app opened outside the sandbox. Sound still plays without it.
    static let launchServices = ["com.apple.coreservices.launchservicesd", "com.apple.lsd.mapdb", "com.apple.lsd.modifydb"]
    /// Programs that hand work to something outside the sandbox.
    static let closedPrograms = ["/usr/bin/osascript", "/usr/bin/open", "/bin/launchctl", "/usr/bin/security",
                                 "/usr/bin/pbcopy", "/usr/bin/pbpaste", "/usr/sbin/screencapture",
                                 "/usr/bin/automator", "/usr/bin/shortcuts"]

    /// The path Seatbelt sees: every symlink resolved, /var and /tmp as /private/var and /private/tmp (which
    /// `resolvingSymlinksInPath` undoes). A path that does not exist yet keeps its missing tail.
    static func real(_ url: URL) -> String {
        var path = url.standardizedFileURL.path
        var tail: [String] = []
        while true {
            if let resolved = realpath(path, nil) {
                defer { free(resolved) }
                return ([String(cString: resolved)] + tail.reversed()).joined(separator: "/")
                    .replacingOccurrences(of: "//", with: "/")
            }
            let parent = (path as NSString).deletingLastPathComponent
            if parent == path || parent.isEmpty { return url.standardizedFileURL.path }
            tail.append((path as NSString).lastPathComponent)
            path = parent
        }
    }

    private static func quote(_ s: String) -> String {
        "\"" + s.replacingOccurrences(of: "\\", with: "\\\\").replacingOccurrences(of: "\"", with: "\\\"") + "\""
    }

    private static func regexQuote(_ s: String) -> String {
        let special = Set("\\^$.|?*+()[]{}")
        return String(s.flatMap { special.contains($0) ? ["\\", $0] : [$0] })
    }

    /// Every ancestor of `path`, for the metadata that `realpath` and `getcwd` need on the way down.
    static func ancestors(_ path: String) -> [String] {
        var out: [String] = []
        var p = (path as NSString).deletingLastPathComponent
        while p.count > 1 { out.append(p); p = (p as NSString).deletingLastPathComponent }
        return out
    }

    /// The Seatbelt profile for `policy`. Rules are in order: in SBPL the last rule that matches decides.
    static func profile(_ policy: Policy) -> String {
        let writable = Array(Set(policy.writable.map(real))).sorted()
        let readable = Array(Set(policy.readable.map(real) + writable)).sorted()
        let home = real(policy.home)
        var lines = ["(version 1)", "(allow default)"]
        lines.append("(deny appleevent-send)")
        let services = closedServices + launchServices
        lines.append("(deny mach-lookup " + services.map { "(global-name \(quote($0)))" }.joined(separator: " ") + ")")
        lines.append("(deny process-exec " + closedPrograms.map { "(literal \(quote($0)))" }.joined(separator: " ") + ")")
        // Files: other people's and this person's files, removable volumes and other programs' temp folders are
        // closed; the roots below open again.
        lines.append("(deny file-read* file-write* (subpath \"/Users\") (subpath \"/Volumes\") (subpath \"/private/var/folders\") (subpath \"/private/tmp\") (subpath \"/Library/Keychains\"))")
        let metadata = Set(readable.flatMap(ancestors)).sorted()
        if !metadata.isEmpty {
            lines.append("(allow file-read-metadata " + metadata.map { "(literal \(quote($0)))" }.joined(separator: " ") + ")")
        }
        if !readable.isEmpty {
            lines.append("(allow file-read* " + readable.map { "(subpath \(quote($0)))" }.joined(separator: " ") + ")")
        }
        let privateFolders = privateHomeFolders.map { "(subpath \(quote(home + "/" + $0)))" }.joined(separator: " ")
        let keyFiles = "(regex #\"^" + regexQuote(home) + "/.*\\.(pem|p12|pfx|key|keychain-db|mobileprovision)$\")"
        let closed = policy.closed.map { "(subpath \(quote(real($0))))" }.joined(separator: " ")
        lines.append("(deny file-read* file-write* \(privateFolders) \(keyFiles) \(closed))")
        if !writable.isEmpty {
            lines.append("(allow file-read* " + writable.map { "(subpath \(quote($0)))" }.joined(separator: " ") + ")")
        }
        // Writes: nowhere but the job's own folders (Homebrew's prefix and /usr/local belong to this user too).
        lines.append("(deny file-write*)")
        var writes = writable.map { "(subpath \(quote($0)))" }
        writes += ["(literal \"/dev/null\")", "(literal \"/dev/zero\")", "(literal \"/dev/dtracehelper\")",
                   "(regex #\"^/dev/tty\")", "(subpath \"/dev/fd\")"]
        lines.append("(allow file-write* " + writes.joined(separator: " ") + ")")
        switch policy.network {
        case .outbound:
            break
        case .loopback:
            lines.append("(deny network*)")
            lines.append("(allow network* (remote unix-socket))")
            lines.append("(allow network-outbound (remote ip \"localhost:*\"))")
            lines.append("(allow network-bind network-inbound (local ip \"localhost:*\"))")
        case .none:
            lines.append("(deny network*)")
            lines.append("(allow network* (remote unix-socket))")
        }
        return lines.joined(separator: "\n") + "\n"
    }

    // MARK: environment

    static let secretNames: Set<String> = [
        "SSH_AUTH_SOCK", "SSH_AGENT_PID", "GPG_AGENT_INFO", "GITHUB_TOKEN", "GH_TOKEN", "GH_ENTERPRISE_TOKEN",
        "GITHUB_PAT", "OPENAI_API_KEY", "ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "GEMINI_API_KEY", "GOOGLE_API_KEY",
        "GOOGLE_APPLICATION_CREDENTIALS", "AWS_ACCESS_KEY_ID", "AWS_SECRET_ACCESS_KEY", "AWS_SESSION_TOKEN",
        "AWS_PROFILE", "NPM_TOKEN", "NODE_AUTH_TOKEN", "CARGO_REGISTRY_TOKEN", "HF_TOKEN", "HUGGING_FACE_HUB_TOKEN",
        "KUBECONFIG", "DOCKER_AUTH_CONFIG", "OP_SESSION", "VAULT_TOKEN", "AZURE_CLIENT_SECRET",
    ]
    static let secretSuffixes = ["_TOKEN", "_SECRET", "_PASSWORD", "_PASSWD", "_KEY", "_CREDENTIALS", "_COOKIE"]
    static let secretPrefixes = ["CHARIOT_", "VIOLET_CHARIOT", "OP_SESSION_", "AWS_"]

    static func isSecret(_ name: String) -> Bool {
        let upper = name.uppercased()
        return secretNames.contains(upper)
            || secretSuffixes.contains { upper.hasSuffix($0) }
            || secretPrefixes.contains { upper.hasPrefix($0) }
    }

    /// `env` without credentials, keeping the names in `keeping` (the sign-in an agent CLI needs).
    static func scrubbed(_ env: [String: String], keeping: Set<String> = []) -> [String: String] {
        env.filter { key, _ in keeping.contains(key) || !isSecret(key) }
    }

    /// The sign-in each coding-agent CLI reads from the environment, kept when everything else is scrubbed.
    static let codexKeys: Set<String> = ["OPENAI_API_KEY"]
    static let claudeKeys: Set<String> = ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "CLAUDE_CODE_OAUTH_TOKEN"]
    static let antigravityKeys: Set<String> = ["GEMINI_API_KEY", "GOOGLE_API_KEY", "GOOGLE_APPLICATION_CREDENTIALS"]

    // MARK: launching

    static let sandboxExec = URL(fileURLWithPath: "/usr/bin/sandbox-exec")

    /// Contents/Helpers/violet-jail in the app. Host tests name a freshly built one in VIOLET_JAIL_HELPER.
    static func helper(bundle: URL = Bundle.main.bundleURL,
                       environment: [String: String] = ProcessInfo.processInfo.environment) -> URL? {
        var candidates = [bundle.appendingPathComponent("Contents/Helpers/violet-jail")]
        if let override = environment["VIOLET_JAIL_HELPER"], override.hasPrefix("/") {
            candidates.insert(URL(fileURLWithPath: override), at: 0)
        }
        return candidates.first { FileManager.default.isExecutableFile(atPath: $0.path) }
    }

    /// The executable and arguments that run `program arguments` under `policy` (nil: responsibility and
    /// environment only, for CLIs that sandbox their own commands). Without the helper (a host test, or an app
    /// built without its Helpers) the Seatbelt layer still applies; responsibility is not disclaimed.
    static func command(_ program: URL, _ arguments: [String], policy: Policy?, helper: URL?) -> (URL, [String]) {
        var argv = [program.path] + arguments
        if let policy { argv = [sandboxExec.path, "-p", profile(policy)] + argv }
        if let helper { return (helper, ["--"] + argv) }
        return (URL(fileURLWithPath: argv[0]), Array(argv.dropFirst()))
    }

    /// Rewrite `process` (executable, arguments and environment already set) to start inside the jail.
    static func confine(_ process: Process, policy: Policy?, keeping: Set<String> = [],
                        helper: URL? = AgentJail.helper()) {
        guard let program = process.executableURL else { return }
        let (exe, args) = command(program, process.arguments ?? [], policy: policy, helper: helper)
        process.executableURL = exe
        process.arguments = args
        process.environment = scrubbed(process.environment ?? ProcessInfo.processInfo.environment, keeping: keeping)
    }

    /// SIGKILL a job started by `confine`: the helper leads a process group holding the job and its children.
    static func forceStop(_ process: Process) {
        let pid = process.processIdentifier
        guard pid > 0 else { return }
        if killpg(pid, SIGKILL) != 0 { kill(pid, SIGKILL) }
    }

    /// The box for `agent_build.py build` and `cargo build` of a Mac preview: its workspace and target folders
    /// read-write, the checkout, the app and toolchains read-only, no network.
    static func buildPolicy(workspace: URL, writable extra: [URL] = [], repo: URL?, toolchain: URL?,
                            readable more: [URL] = [], closed: [URL] = [],
                            home: URL = FileManager.default.homeDirectoryForCurrentUser) -> Policy {
        var readable = more
        if let repo { readable.append(repo) }
        if let toolchain { readable.append(toolchain) }
        readable += toolchainRoots(home: home)
        return Policy(writable: [workspace] + extra, readable: readable, network: .none,
                      closed: closed + (repo.map(repoClosed) ?? []), home: home)
    }

    /// Inside a checkout: other phones' old shared workspace, and other sessions' worktrees.
    static func repoClosed(_ repo: URL) -> [URL] {
        [repo.appendingPathComponent("build/agent-workspace"), repo.appendingPathComponent(".claude")]
    }

    /// The installation an interpreter or compiler belongs to (`…/bin/python3` → `…`), symlinks resolved.
    static func installRoot(_ executable: String) -> URL {
        URL(fileURLWithPath: real(URL(fileURLWithPath: executable))).deletingLastPathComponent().deletingLastPathComponent()
    }

    /// Where a person's Rust, Python and Android toolchains usually live in their home directory.
    static func toolchainRoots(home: URL) -> [URL] {
        [".cargo", ".rustup", ".local/share/uv", ".local/bin", ".pyenv", "Library/Android/sdk/ndk"]
            .map { home.appendingPathComponent($0) }
            .filter { FileManager.default.fileExists(atPath: $0.path) }
    }
}
