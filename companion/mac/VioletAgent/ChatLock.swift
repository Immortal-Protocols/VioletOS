// What the typed chat's Codex may read on this Mac: its own folder and the files the owner adds to a message.
// Foundation only, so Tests/ChatLockHost.swift checks it directly and Tests/ChatLockProbeHost.swift runs real
// commands under exactly the settings made here.
import Foundation

/// The folders of one typed chat. The chat works in `work` (the VioletOS source the app keeps for it, or a
/// developer's checkout) and reads what the app puts in `attachments` and `screenshots`; it writes its temporary
/// files in `scratch`. Nothing else of the chat's folder is its to read: not the saved words, not the builds.
struct ChatFolders: Equatable {
    /// where the chat runs its commands: it reads and writes here
    let work: URL
    /// the files the owner added to a message, copied here by the app: the chat reads them
    let attachments: URL
    /// the pictures of Preview the chat asked for, saved here by the app: the chat reads them
    let screenshots: URL
    /// the chat's temporary files
    let scratch: URL

    /// `chat`: the chat's own folder in the app's. `work`: the source it works on (nil: it works in `scratch`).
    init(chat: URL, work: URL?) {
        let chat = chat.standardizedFileURL
        attachments = chat.appendingPathComponent("attachments", isDirectory: true)
        screenshots = chat.appendingPathComponent("screenshots", isDirectory: true)
        scratch = chat.appendingPathComponent("scratch", isDirectory: true)
        self.work = work?.standardizedFileURL ?? scratch
    }

    var temporary: URL { scratch.appendingPathComponent(".tmp", isDirectory: true) }

    /// Each mod keeps its own source after another project is opened in the same conversation.
    func projectWorkspace(_ id: String) -> URL? {
        guard !id.isEmpty, id.count <= 80,
              id.allSatisfy({ $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-" || $0 == "_") }) else { return nil }
        return scratch.appendingPathComponent("projects", isDirectory: true).appendingPathComponent(id, isDirectory: true)
    }

    /// Makes the folders the app owns. One that is not a plain folder (a link put in its place) is removed first.
    func prepare() throws {
        for folder in [attachments, screenshots, scratch, temporary] { try Self.makePlain(folder) }
    }

    /// What the app kept for the chat that ended: the added files, the screenshots, the temporary files.
    func clear() {
        for folder in [attachments, screenshots, scratch] { try? FileManager.default.removeItem(at: folder) }
    }

    static func makePlain(_ folder: URL) throws {
        let fm = FileManager.default
        if let type = try? fm.attributesOfItem(atPath: folder.path)[.type] as? FileAttributeType, type != .typeDirectory {
            try fm.removeItem(at: folder)
        }
        try fm.createDirectory(at: folder, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
    }
}

/// The permission profile a typed chat's Codex runs under, and the check that it is in force.
struct ChatLock: Equatable {
    /// What the owner is told when the lock is not in force: the chat does not answer.
    static let failure = "Violet couldn’t limit this chat to its own folder, so it won’t answer here. Quit Violet Agent and open it again."
    /// The rule, as the owner reads it.
    static let rule = "Violet can only read its own folder and the files you add to a message."
    /// Beside the files added to a message.
    static let hint = "Violet can read only the files you add here."
    /// What the chat is told, so that it asks for a file instead of failing to read it.
    static let instruction = "You can read only your own folder. If you need another file, ask the owner to add it with the + button."

    /// A setting of Codex's with the value it must read back with.
    enum Setting: Equatable {
        case flag(Bool)
        case word(String)
        case number(Int)
        case table([String: String])

        var written: String {
            switch self {
            case .flag(let on): return on ? "true" : "false"
            case .word(let word): return ChatLock.quoted(word)
            case .number(let n): return String(n)
            case .table(let values):
                return "{ " + values.keys.sorted().map { "\($0) = \(ChatLock.quoted(values[$0]!))" }.joined(separator: ", ") + " }"
            }
        }

        func holds(_ value: Any?) -> Bool {
            switch self {
            case .flag(let on): return value as? Bool == on
            case .word(let word): return value as? String == word
            case .number(let n): return (value as? NSNumber).map { CFGetTypeID($0) != CFBooleanGetTypeID() && $0.intValue == n } ?? false
            case .table(let values): return value as? [String: String] == values
            }
        }
    }

    /// What the chat is told of the commands it has, so that it does not reach for ones that are not there.
    var networkEnabled: Bool { id == "violet_chat" }
    static func commandInfo(direct: Bool) -> String {
        let access = direct ? "with network access" : "without the network"
        return "Your commands run \(access) and with the system's own tools only: grep, sed, awk, perl, python3 and git are there; rg, node, cargo, Homebrew and xcrun are not. Search with grep, script with python3, keep temporary files under $TMPDIR, and build only with the emulator tools."
    }

    let id: String
    /// what a rule names, and what it grants: "read", "write" or "deny"
    let rules: [String: String]
    /// the thread's workspace roots (`:project_roots` in the rules)
    let roots: [String]
    /// set for every command the thread runs
    let environment: [String: String]
    /// put before the rest of PATH
    let path: [String]
    /// features of Codex's that are turned off
    var without: [String] = []
    /// other settings of Codex's, by name (`features.x` for one of the features), each read back when a thread starts
    var settings: [String: Setting] = [:]

    /// Tools Codex itself runs, outside the profile, on what the model names: a helper agent is handed any
    /// picture on this Mac by its path, and apps, plugins, a browser or the screen reach further still. Hooks,
    /// memories, skills and goals are read from the owner's own Codex folders. A locked thread has none of them.
    static let reaching = ["multi_agent", "apps", "plugins", "browser_use", "browser_use_external", "in_app_browser",
                           "in_app_local_automation", "computer_use", "image_generation", "code_mode", "code_mode_host",
                           "hooks", "memories", "skill_search", "goals"]

    /// Locked defaults. Only direct conversation opts into live web search. No host skills. Codex lists the skills it finds in the owner's home and in its own
    /// folder to the model by name and description whatever the features say, unless that list is left out.
    /// No AGENTS.md of its folder is read either: one a chat wrote there would steer every chat after it, and
    /// under a profile that cannot read the folder (the writer's) Codex refuses to start the thread at all
    /// ("failed to load AGENTS.md instructions"), as it did for every "Build it" in the chat.
    static let closedSettings: [String: Setting] = ["web_search": .word("disabled"), "features.skip_host_skill_discovery": .flag(true),
                                                    "skills.include_instructions": .flag(false), "project_doc_max_bytes": .number(0)]

    /// Parts of the system a few everyday commands load (perl and shasum, ruby), which the least Codex allows
    /// leaves out. Nothing of the owner's is in them.
    static let systemLibraries = ["/System/Library/Perl", "/System/Library/Frameworks/Ruby.framework", "/Library/Ruby"]

    /// The typed chat: its own folders, the system files a command needs to start, with network access. `closed` are
    /// the app's own folder and the one that holds the sign-in: they stay closed even when a developer keeps
    /// them inside the source the chat works on, and only the chat's three folders in them are opened again.
    /// `temp` is this user's temporary folder, which stays closed to it too.
    static func chat(_ folders: ChatFolders, closed: [URL] = [], temp: String = perUserTemp(), developer: [String] = developerPaths()) -> ChatLock {
        let work = real(folders.work)
        let own = [real(folders.attachments), real(folders.screenshots), real(folders.scratch)]
        var rules = [":minimal": "read", ":slash_tmp": "deny", "/private/var/tmp": "deny"]
        if !temp.isEmpty { rules[temp] = "deny" }
        for library in systemLibraries where FileManager.default.fileExists(atPath: library) { rules[real(library)] = "read" }
        // (the history of a source that is a git worktree lies in the checkout it was made from)
        if let history = history(of: work, own: own) { rules[history] = "read" }
        for folder in closed { rules[real(folder)] = "deny" }
        // (a rule for a folder is stronger than one for a folder around it: these are set last)
        rules[":project_roots"] = "write"
        rules[own[0]] = "read"
        rules[own[1]] = "read"
        rules[own[2]] = "write"
        let temporary = real(folders.temporary)
        var settings = closedSettings
        settings["web_search"] = .word("live")
        // The native tool catalog needs the bundled helper for web search and Preview.
        settings["features.code_mode_host"] = .flag(true)
        // a login shell would put /usr/bin first again, and has no settings of the owner's to read here anyway
        settings["allow_login_shell"] = .flag(false)
        // git reads no settings of the owner's, and temporary files stay in the chat's folder: zsh, which runs the
        // chat's commands, keeps those of `<<` and `=(...)` by TMPPREFIX
        let environment = ["TMPDIR": temporary, "TMPPREFIX": temporary + "/zsh", "GIT_CONFIG_GLOBAL": "/dev/null"]
        // its commands are handed only what a command needs (PATH, HOME, the user, the temporary folder) and these,
        // not the app's whole environment, which a developer's shell can have filled with tokens
        settings["shell_environment_policy.inherit"] = .word("core")
        settings["shell_environment_policy.set"] = .table(environment)
        return ChatLock(id: "violet_chat", rules: rules, roots: [work],
                        environment: environment,
                        // /usr/bin/git and python3 only forward to the developer tools, and need the temporary
                        // folder to do it: the tools themselves come first
                        path: developer,
                        without: reaching.filter { $0 != "code_mode_host" },
                        settings: settings)
    }

    /// The app writer answers with one file as text and reads nothing.
    static let writer = ChatLock(id: "violet_writer", rules: [":root": "deny"], roots: [], environment: [:], path: [],
                                 without: reaching + ["shell_tool", "view_image"], settings: closedSettings)

    /// A build the app runs when the chat asks for one. The chat wrote what is built, and can have written the
    /// build's own scripts too, so the build runs under the chat's rules: it works in `source`, writes there and
    /// in `outputs`, and reads the `toolchain` besides. Nothing of the owner's, no network.
    static func build(source: URL, outputs: [URL], toolchain: [String], temporary: URL, closed: [URL], temp: String = perUserTemp()) -> ChatLock {
        var rules = [":minimal": "read", ":slash_tmp": "deny", "/private/var/tmp": "deny"]
        if !temp.isEmpty { rules[temp] = "deny" }
        for library in systemLibraries where FileManager.default.fileExists(atPath: library) { rules[real(library)] = "read" }
        for folder in toolchain { rules[folder] = "read" }
        for folder in closed { rules[real(folder)] = "deny" }
        rules[":project_roots"] = "write"
        for folder in outputs + [temporary] { rules[real(folder)] = "write" }
        let kept = real(temporary)
        return ChatLock(id: "violet_build", rules: rules, roots: [real(source)],
                        environment: ["TMPDIR": kept, "TMPPREFIX": kept + "/zsh", "GIT_CONFIG_GLOBAL": "/dev/null"], path: [])
    }

    /// What the app starts for a build the chat asked for: Codex's own sandbox around the build's command.
    struct LockedBuild {
        let executable: String
        let arguments: [String]
        let environment: [String: String]
        /// where it is started
        let folder: URL
        let lock: ChatLock
    }

    /// What the chat is told when a build cannot be run under its lock.
    static let buildUnavailable = "Building from the chat needs the toolchain Violet Agent ships with, and this copy has none. The build was not run."
    static let buildOutside = "The build named a result outside its own folders, so it was not used."

    /// Names of environment values that are never handed to a build the chat asked for.
    static func secret(_ name: String) -> Bool {
        let upper = name.uppercased()
        return ["KEY", "SECRET", "TOKEN", "PASSWORD", "CREDENTIAL", "AUTH"].contains { upper.contains($0) }
    }

    /// `command` (the build script and its arguments) as it runs for the chat: in `source`, which it may write
    /// when it is the chat's own (otherwise it is only read, and the build is started in its first output folder),
    /// writing in `outputs`, reading `toolchain` and `sources`. `support` and `signIn` stay closed. The compile cache and Codex's
    /// own settings are folders of this kind of build alone, in `support`: a build the chat steers shares
    /// neither with the app's other builds.
    static func lockedBuild(codex: String, command: [String], source: URL, own: Bool, outputs: [URL], sources: [URL] = [], toolchain: URL,
                            support: URL, signIn: URL, environment: [String: String], temp: String = perUserTemp()) throws -> LockedBuild {
        let kept = support.appendingPathComponent("chat-build", isDirectory: true)
        let home = kept.appendingPathComponent("codex-home", isDirectory: true), cache = kept.appendingPathComponent("cas", isDirectory: true)
        let folder = own ? source : (outputs.first ?? source)
        let temporary = folder.appendingPathComponent(own ? "build/chat-build-tmp" : "target/chat-build-tmp", isDirectory: true)
        for made in [home, cache, temporary] { try ChatFolders.makePlain(made) }
        var written = outputs
        var passed = environment.filter { !secret($0.key) }
        if passed["VIOLET_CAS_DIR"] != nil {
            passed["VIOLET_CAS_DIR"] = cache.path
            written.append(cache)
        }
        var read = toolchainFolders(toolchain)
        // (other copies of the VioletOS source the build may name, as an app's workspace names the one it was set up from)
        for folder in (own ? [] : [source]) + sources where real(folder) != real(source) || !own { read.append(real(folder)) }
        let lock = build(source: folder, outputs: written, toolchain: read, temporary: temporary, closed: [support, signIn], temp: temp)
        passed.merge(lock.environment) { _, mine in mine }
        passed["CODEX_HOME"] = home.path
        return LockedBuild(executable: codex, arguments: lock.sandboxed(command), environment: passed, folder: folder, lock: lock)
    }

    /// The folders of a toolchain the app keeps: the folder itself and, where its parts are links into another
    /// folder of the same name (in the app, Helpers/toolchain into Resources/toolchain), that one too.
    static func toolchainFolders(_ root: URL) -> [String] {
        let fm = FileManager.default
        var folders = [real(root)]
        for name in (try? fm.contentsOfDirectory(atPath: root.path)) ?? [] {
            let entry = root.appendingPathComponent(name)
            guard (try? fm.destinationOfSymbolicLink(atPath: entry.path)) != nil else { continue }
            let behind = URL(fileURLWithPath: real(entry)).deletingLastPathComponent()
            if behind.lastPathComponent == root.lastPathComponent, !folders.contains(behind.path) { folders.append(behind.path) }
        }
        return folders
    }

    /// `command` as Codex's own sandbox runs it under this lock (`codex sandbox`, no model and no account): the
    /// arguments for the Codex binary. It is started in the lock's root.
    func sandboxed(_ command: [String]) -> [String] {
        // (--strict-config is the app server's alone)
        ["sandbox"] + arguments.filter { $0 != "--strict-config" } + ["-P", id, "--"] + command
    }

    /// Whether a file a locked build names as its result lies where the build could write: its path with links
    /// followed, or nil.
    func produced(_ path: String) -> String? {
        let actual = Self.real(path)
        let written = roots + rules.filter { $0.value == "write" && $0.key.hasPrefix("/") }.keys
        let closed = rules.filter { $0.value == "deny" && $0.key.hasPrefix("/") }.keys
        func deepest(_ folders: [String]) -> Int { folders.filter { actual.hasPrefix($0 + "/") }.map(\.count).max() ?? -1 }
        // (as in the rules: the innermost folder around it decides)
        return deepest(written) > deepest(Array(closed)) ? actual : nil
    }

    /// Whether what is closed can be kept from the chat: the source it works on is not itself a closed folder.
    static func separable(_ folders: ChatFolders, closed: [URL]) -> Bool {
        !closed.contains { real($0) == real(folders.work) }
    }

    /// Where git keeps the history of a source that is a worktree of another checkout: that checkout's `.git`.
    /// Only a worktree git itself made counts: its folder there names this source back, and lies neither in the
    /// source nor in the chat's folders, where the chat could have written one that names any folder at all.
    static func history(of work: String, own: [String]) -> String? {
        let pointer = work + "/.git"
        guard let values = try? URL(fileURLWithPath: pointer).resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey]),
              values.isRegularFile == true, (values.fileSize ?? 0) < 4096,
              let text = try? String(contentsOfFile: pointer, encoding: .utf8), text.hasPrefix("gitdir: ") else { return nil }
        var named = text.dropFirst("gitdir: ".count).trimmingCharacters(in: .whitespacesAndNewlines)
        if !named.hasPrefix("/") { named = work + "/" + named }
        let folder = URL(fileURLWithPath: real(named))
        guard folder.deletingLastPathComponent().lastPathComponent == "worktrees" else { return nil }
        let common = folder.deletingLastPathComponent().deletingLastPathComponent().path
        func within(_ path: String, _ around: String) -> Bool { path == around || path.hasPrefix(around + "/") }
        guard common.count > 1, !([work] + own).contains(where: { within(common, $0) || within($0, common) }),
              let back = try? String(contentsOfFile: folder.path + "/gitdir", encoding: .utf8),
              real(back.trimmingCharacters(in: .whitespacesAndNewlines)) == real(pointer),
              FileManager.default.fileExists(atPath: common + "/HEAD"), FileManager.default.fileExists(atPath: common + "/objects") else { return nil }
        return common
    }

    /// Added to `codex app-server`. The profile is named as the default too: a Codex whose settings hold
    /// profiles starts only with one.
    var arguments: [String] {
        let listed = rules.keys.sorted().map { "\(Self.quoted($0)) = \(Self.quoted(rules[$0]!))" }.joined(separator: ", ")
        return ["--strict-config", "-c", "default_permissions=\(Self.quoted(id))",
                "-c", "permissions.\(id)={ filesystem = { \(listed) }, network = { enabled = \(networkEnabled) } }"]
            + without.flatMap { ["-c", "features.\($0)=false"] }
            + settings.keys.sorted().flatMap { ["-c", "\($0)=\(settings[$0]!.written)"] }
    }

    /// Added to `thread/start` and `turn/start`, in place of a sandbox mode.
    var thread: [String: Any] { ["permissions": id, "runtimeWorkspaceRoots": roots] }

    /// The process environment with what commands need under the lock.
    func applied(to environment: [String: String]) -> [String: String] {
        var out = environment.merging(self.environment) { _, mine in mine }
        if !path.isEmpty {
            out["PATH"] = (path + [environment["PATH"] ?? ""]).filter { !$0.isEmpty }.joined(separator: ":")
        }
        return out
    }

    /// Whether Codex runs with this profile and no other: `config` as `config/read` gives it, `started` as
    /// `thread/start` answers.
    func verified(config: [String: Any]?, started: [String: Any]?) -> Bool {
        func set(_ value: Any?) -> [String: Any] { ((value as? [String: Any]) ?? [:]).filter { !($0.value is NSNull) } }
        let fields = set(config)
        let profile = set(set(fields["permissions"])[id])
        let active = set(started?["activePermissionProfile"])
        let features = set(fields["features"])
        let actualRoots = (started?["runtimeWorkspaceRoots"] as? [String]) ?? ["?"]
        return fields["default_permissions"] as? String == id
            && fields["sandbox_mode"] == nil && fields["sandbox_workspace_write"] == nil && fields["profile"] == nil
            && Set(profile.keys) == ["filesystem", "network"]
            && set(profile["filesystem"]) as? [String: String] == rules
            && set(profile["network"]) as? [String: Bool] == ["enabled": networkEnabled]
            && without.allSatisfy { features[$0] as? Bool == false }
            && settings.allSatisfy { name, setting in
                var value: Any? = fields
                for part in name.split(separator: ".") { value = set(value)[String(part)] }
                return setting.holds(value)
            }
            // (a server of tools set up in Codex's own settings would run outside the profile)
            && set(fields["mcp_servers"]).values.allSatisfy { set($0)["enabled"] as? Bool == false }
            && active["id"] as? String == id && active["extends"] == nil
            && Set(actualRoots.map(Self.real)) == Set(roots)
    }

    fileprivate static func quoted(_ value: String) -> String {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.withoutEscapingSlashes]
        return String(decoding: (try? encoder.encode(value)) ?? Data("\"\"".utf8), as: UTF8.self)
    }

    /// The path with its links followed, as the system names it (a folder that is not there yet keeps its name).
    static func real(_ url: URL) -> String { real(url.standardizedFileURL.path) }
    static func real(_ path: String) -> String {
        guard let resolved = realpath(path, nil) else { return path }
        defer { free(resolved) }
        return String(cString: resolved)
    }

    /// This user's temporary folder, whatever TMPDIR says.
    static func perUserTemp() -> String {
        var buffer = [CChar](repeating: 0, count: Int(PATH_MAX))
        guard confstr(_CS_DARWIN_USER_TEMP_DIR, &buffer, buffer.count) > 0 else { return "" }
        var path = String(cString: buffer)
        while path.count > 1, path.hasSuffix("/") { path.removeLast() }
        return path
    }

    /// Where the developer tools this Mac has chosen keep git and python3 themselves.
    static func developerPaths() -> [String] {
        let fm = FileManager.default
        let chosen = (try? fm.destinationOfSymbolicLink(atPath: "/var/db/xcode_select_link")) ?? "/Library/Developer/CommandLineTools"
        return [chosen + "/usr/bin", chosen + "/Toolchains/XcodeDefault.xctoolchain/usr/bin"].filter {
            var folder: ObjCBool = false
            return fm.fileExists(atPath: $0, isDirectory: &folder) && folder.boolValue
        }
    }
}

/// The files the owner adds to a message, copied into the chat's own folder: the message names the copy.
struct ChatFiles {
    enum Failure: Error, Equatable {
        case unreadable(String)
        case tooLarge(String)
        case folder

        /// What the owner reads under the composer.
        var sentence: String {
            switch self {
            case .unreadable(let name): return "“\(name)” couldn’t be added. Choose a file this Mac can read."
            case .tooLarge(let name): return "“\(name)” is too large to add. Files up to 500 MB can be added."
            case .folder: return "Violet couldn’t add files to this chat. Start a new chat and try again."
            }
        }
    }

    static let limit: Int64 = 500 * 1024 * 1024

    let folder: URL

    /// Copies each file into the folder under its own name (a second file of the same name gets a number) and
    /// answers with the copies, in order. All of them, or none.
    func add(_ urls: [URL], limit: Int64 = ChatFiles.limit, avoiding reserved: URL? = nil) -> Result<[URL], Failure> {
        let fm = FileManager.default
        do { try ChatFolders.makePlain(folder) } catch { return .failure(.folder) }
        let home = ChatLock.real(folder)
        var copies: [URL] = [], made: [URL] = []
        for url in urls {
            let name = url.lastPathComponent
            let source = URL(fileURLWithPath: ChatLock.real(url))
            // a file added before is already here: the message names it again
            if source.deletingLastPathComponent().path == home, !copies.contains(source),
               reserved.map({ (try? fm.attributesOfItem(atPath: $0.appendingPathComponent(name).path)) == nil }) ?? true,
               let attrs = try? fm.attributesOfItem(atPath: source.path),
               attrs[.type] as? FileAttributeType == .typeRegular,
               let size = attrs[.size] as? NSNumber, size.int64Value <= limit, fm.isReadableFile(atPath: source.path) {
                copies.append(source)
                continue
            }
            let failure: Failure?
            if let values = try? source.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey]),
               values.isRegularFile == true, fm.isReadableFile(atPath: source.path) {
                failure = Int64(values.fileSize ?? 0) > limit ? .tooLarge(name) : nil
            } else {
                failure = .unreadable(name)
            }
            let target = failure == nil ? unused(Self.safeName(name), in: home, avoiding: reserved) : nil
            if let target, (try? fm.copyItem(at: source, to: target)) != nil {
                try? fm.setAttributes([.posixPermissions: 0o600], ofItemAtPath: target.path)
                copies.append(target)
                made.append(target)
                continue
            }
            for copy in made { try? fm.removeItem(at: copy) }
            return .failure(failure ?? .unreadable(name))
        }
        return .success(copies)
    }

    /// Takes back copies whose message did not go. Only what lies in the folder is removed.
    func remove(_ urls: [URL]) {
        let home = ChatLock.real(folder)
        for url in urls where ChatLock.real(url.deletingLastPathComponent()) == home {
            try? FileManager.default.removeItem(at: url)
        }
    }

    /// The copies a message names: its lines "- <path>" of a file in the folder.
    func named(in text: String) -> [URL] {
        let home = ChatLock.real(folder)
        return text.split(separator: "\n").compactMap { line -> URL? in
            guard line.hasPrefix("- /") else { return nil }
            let url = URL(fileURLWithPath: String(line.dropFirst(2)))
            return ChatLock.real(url.deletingLastPathComponent()) == home ? url : nil
        }
    }

    /// Messages that will not go: the copies they name go too, but for those another message still names.
    func forgo(_ gone: [String], keeping kept: [String]) {
        let still = Set(kept.flatMap(named(in:)).map(\.path))
        remove(gone.flatMap(named(in:)).filter { !still.contains($0.path) })
    }

    /// The chat was cleared or deleted: its copies go.
    func clear() { try? FileManager.default.removeItem(at: folder) }

    /// A name no file in the folder has yet, directly in the folder.
    private func unused(_ name: String, in home: String, avoiding reserved: URL? = nil) -> URL? {
        let base = (name as NSString).deletingPathExtension, ext = (name as NSString).pathExtension
        for n in 1...10_000 {
            let candidate = n == 1 ? name : base + " \(n)" + (ext.isEmpty ? "" : "." + ext)
            // (one component, directly in the folder)
            guard !candidate.contains("/"), candidate != ".", candidate != ".." else { return nil }
            let url = URL(fileURLWithPath: home + "/" + candidate)
            if let reserved, (try? FileManager.default.attributesOfItem(atPath: reserved.appendingPathComponent(candidate).path)) != nil { continue }
            // (a link that leads nowhere is a name taken too)
            if (try? FileManager.default.attributesOfItem(atPath: url.path)) == nil { return url }
        }
        return nil
    }

    /// The file's own name as one plain path component: no folder in it, not hidden, not `..`, not too long.
    static func safeName(_ name: String) -> String {
        var clean = String(name.unicodeScalars.map { scalar -> Character in
            scalar == "/" || scalar == ":" || scalar == "\\" || scalar.value < 0x20 || scalar.value == 0x7f ? "-" : Character(scalar)
        })
        clean = clean.trimmingCharacters(in: .whitespacesAndNewlines)
        while clean.hasPrefix(".") { clean.removeFirst() }
        clean = clean.trimmingCharacters(in: .whitespacesAndNewlines)
        if clean.isEmpty { return "File" }
        let ext = (clean as NSString).pathExtension
        var base = ext.isEmpty ? clean : (clean as NSString).deletingPathExtension
        if base.isEmpty { base = "File" }
        // (a numbered copy and the extension still fit in a file name of 255 bytes)
        while base.utf8.count > 180 { base.removeLast() }
        return ext.isEmpty || ext.utf8.count > 40 ? base : base + "." + ext
    }
}

extension ChatFolders {
    /// Owner storage is deliberately absent from prepare(), clear() and the provider's grants.
    var general: URL { attachments.deletingLastPathComponent().appendingPathComponent("General", isDirectory: true) }
    var generalFiles: ChatFiles { ChatFiles(folder: general) }
}

extension ChatFiles {
    enum GeneralError: LocalizedError {
        case chooseProject, selectFile, unsafe, tooLarge
        var errorDescription: String? {
            switch self {
            case .chooseProject: return "Ask which project should receive this file. Use one confirmed project ID from app_source."
            case .selectFile: return "Ask the owner to select the file or give its exact General filename."
            case .unsafe: return "Couldn’t save this file safely. Existing files were preserved."
            case .tooLarge: return "Choose a file up to 8 MB for project history."
            }
        }
    }

    // Reject links even in a missing directory's parents. Never repair a project path by deleting it.
    private static func plain(_ url: URL) -> Bool {
        guard url.isFileURL else { return false }
        var path = URL(fileURLWithPath: "/")
        for part in url.standardizedFileURL.pathComponents.dropFirst() {
            path.appendPathComponent(part)
            if let target = try? FileManager.default.destinationOfSymbolicLink(atPath: path.path) {
                let aliases = ["/var": "private/var", "/tmp": "private/tmp"]
                if aliases[path.path] != target.trimmingCharacters(in: CharacterSet(charactersIn: "/")) { return false }
            }
        }
        return true
    }

    private static func ensureDirectory(_ url: URL) throws {
        guard plain(url) else { throw GeneralError.unsafe }
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
    }

    /// The app supplies the root. A provider can supply bytes, never a host path to read.
    func save(text: String, named name: String) throws -> URL {
        try save(data: Data(text.utf8), named: name)
    }

    private func save(data: Data, named name: String) throws -> URL {
        guard !name.isEmpty, name == Self.safeName(name), data.count <= Self.limit else { throw GeneralError.unsafe }
        try Self.ensureDirectory(folder)
        return try writeNew(data, name: name)
    }

    private static func directoryFD(_ url: URL) -> Int32 {
        let path = url.standardizedFileURL.path
        let physical = path.hasPrefix("/var/") || path.hasPrefix("/tmp/") ? "/private" + path : path
        return open(physical, O_RDONLY | O_DIRECTORY | O_NOFOLLOW_ANY | O_CLOEXEC)
    }

    // Pin the directory for the entire write, including cleanup. A project can be edited concurrently.
    private func writeNew(_ data: Data, name: String) throws -> URL {
        let path = folder.standardizedFileURL.path
        let directory = Self.directoryFD(folder)
        guard directory >= 0 else { throw GeneralError.unsafe }
        defer { close(directory) }
        guard let url = unused(name, in: path) else { throw GeneralError.unsafe }
        let leaf = url.lastPathComponent
        let fd = openat(directory, leaf, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0o600)
        guard fd >= 0 else { throw GeneralError.unsafe }
        let output = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        do {
            try output.write(contentsOf: data)
            try output.close()
        } catch {
            unlinkat(directory, leaf, 0)
            throw error
        }
        return url
    }

    /// Preserve one private copy. Only a deliberately attached file gets a second, provider-readable copy.
    func share(_ urls: [URL], staging: ChatFiles?) -> Result<[URL], Failure> {
        guard !urls.isEmpty else { return .success([]) }
        guard Self.plain(folder), staging.map({ Self.plain($0.folder) }) ?? true else { return .failure(.folder) }
        let existing = Set(urls.map { ChatLock.real($0) })
        let saved = add(urls, avoiding: staging?.folder)
        guard let staging, case .success(let originals) = saved else { return saved }
        let staged = staging.add(originals)
        if case .success(let copies) = staged {
            if copies.map(\.lastPathComponent) == originals.map(\.lastPathComponent) { return staged }
            // A competing writer claimed the reserved name. Never point a message at a different asset.
            staging.remove(copies)
            remove(originals.filter { !existing.contains($0.path) })
            return .failure(.folder)
        }
        remove(originals.filter { !existing.contains($0.path) })
        return staged
    }

    /// Only the app resolves destination URLs. The tool never accepts a destination path.
    func copyAsset(named name: String, to projects: [URL], within workspace: URL) throws -> URL {
        guard projects.count == 1, let project = projects.first else { throw GeneralError.chooseProject }
        guard name == Self.safeName(name), !name.isEmpty else { throw GeneralError.selectFile }
        let source = folder.appendingPathComponent(name)
        let fm = FileManager.default
        guard Self.plain(source), let attrs = try? fm.attributesOfItem(atPath: source.path),
              attrs[.type] as? FileAttributeType == .typeRegular,
              (attrs[.referenceCount] as? NSNumber)?.intValue == 1,
              let size = attrs[.size] as? NSNumber else { throw GeneralError.selectFile }
        guard size.int64Value <= 8 * 1024 * 1024 else { throw GeneralError.tooLarge }
        let destination = project.appendingPathComponent("assets", isDirectory: true)
        guard project.standardizedFileURL.path.hasPrefix(workspace.standardizedFileURL.path + "/"),
              Self.plain(destination),
              (try? fm.attributesOfItem(atPath: project.path)[.type]) as? FileAttributeType == .typeDirectory else { throw GeneralError.unsafe }
        let data = try Data(contentsOf: source)
        guard data.count == size.intValue else { throw GeneralError.unsafe }
        let parent = Self.directoryFD(project)
        guard parent >= 0 else { throw GeneralError.unsafe }
        defer { close(parent) }
        guard mkdirat(parent, "assets", 0o700) == 0 || errno == EEXIST else { throw GeneralError.unsafe }
        return try ChatFiles(folder: destination).writeNew(data, name: name)
    }

    /// Return only the destination words of this request. Neither an attachment
    /// path nor a filename such as Radio.png can select a project called Radio.
    func copyRequest(_ text: String, named name: String, staging: ChatFiles) throws -> String {
        guard !name.isEmpty, name == Self.safeName(name) else { throw GeneralError.selectFile }
        let parts = text.components(separatedBy: "Files added to this chat:\n")
        let draft = parts[0].components(separatedBy: "Files on this Mac:\n")[0]
        // Quotation marks delimit one selection, including its spaces. Remove
        // whole spans before looking for unquoted names or project references.
        let quotes = try NSRegularExpression(pattern: #""[^"\n]*"|“[^”\n]*”|‘[^’\n]*’|(?<![\p{L}\p{N}])'[^'\n]*'(?![\p{L}\p{N}])|`[^`\n]*`"#)
        let start = #"(?<![^\s(\[,:])"#
        let end = #"(?=$|[\s),;:!?\]]|\.(?:\s|$))"#
        var words = draft
        var selected = false
        for match in quotes.matches(in: draft, range: NSRange(draft.startIndex..., in: draft)).reversed() {
            guard let span = Range(match.range, in: words) else { throw GeneralError.selectFile }
            if words[span].dropFirst().dropLast() == name {
                let quoted = NSRegularExpression.escapedPattern(for: String(words[span]))
                let standalone = try NSRegularExpression(pattern: start + quoted + end)
                let options: NSRegularExpression.MatchingOptions = [.anchored, .withTransparentBounds, .withoutAnchoringBounds]
                if standalone.firstMatch(in: draft, options: options, range: match.range) != nil { selected = true }
            }
            words.replaceSubrange(span, with: " ")
        }

        // Mask names independently of authorization. Even a case variant or
        // a path can hide a shorter filename and must never name a project.
        guard Self.plain(folder) else { throw GeneralError.selectFile }
        var names: Set<String> = [name]
        if FileManager.default.fileExists(atPath: folder.path) {
            let local = try FileManager.default.contentsOfDirectory(atPath: folder.path)
            // A case-insensitive volume may resolve a tool-supplied alias.
            if !local.contains(name), local.contains(where: { $0.caseInsensitiveCompare(name) == .orderedSame }) {
                throw GeneralError.selectFile
            }
            names.formUnion(local.filter { words.range(of: $0, options: .caseInsensitive) != nil })
        }
        let full = NSRange(words.startIndex..., in: words)
        let escaped = NSRegularExpression.escapedPattern(for: name)
        let token = try NSRegularExpression(pattern: start + escaped + end)
        var exact = token.matches(in: words, range: full).map(\.range)
        var masked = IndexSet()
        for candidate in names {
            let literal = NSRegularExpression.escapedPattern(for: candidate)
            let mask = candidate.contains(where: { $0.isWhitespace }) ? literal :
                #"(?<![\p{L}\p{N}_])"# + literal + #"(?![\p{L}\p{N}_])"#
            let pattern = try NSRegularExpression(pattern: mask, options: .caseInsensitive)
            for match in pattern.matches(in: words, range: full) {
                let span = match.range
                exact.removeAll { span.length > $0.length && NSIntersectionRange(span, $0).length > 0 }
                masked.insert(integersIn: span.location..<NSMaxRange(span))
            }
        }
        for range in masked.rangeView.reversed() {
            guard let span = Range(NSRange(range), in: words) else { throw GeneralError.selectFile }
            words.replaceSubrange(span, with: " ")
        }
        if selected || !exact.isEmpty { return words }
        guard parts.count == 2 else { throw GeneralError.selectFile }
        let paths = Set(parts[1].split(separator: "\n").map(String.init))
        for directory in [staging.folder, folder] {
            let file = directory.appendingPathComponent(name)
            let physical = URL(fileURLWithPath: ChatLock.real(directory)).appendingPathComponent(name)
            guard paths.contains("- " + file.path) || paths.contains("- " + physical.path), Self.plain(directory),
                  (try? FileManager.default.attributesOfItem(atPath: file.path)[.type]) as? FileAttributeType == .typeRegular
            else { continue }
            return words
        }
        throw GeneralError.selectFile
    }

    /// A model-supplied UUID alone cannot disambiguate two projects the owner could mean.
    /// File paths in a composer footer are not project choices.
    static func selectedProject(_ id: UUID, in request: String,
                                candidates: [(id: UUID, title: String, package: String)]) -> Bool {
        let words = request.components(separatedBy: "Files added to this chat:\n")[0]
        func mentions(_ value: String) -> Bool {
            guard !value.isEmpty else { return false }
            let pattern = #"(?<![\p{L}\p{N}_./-])"# + NSRegularExpression.escapedPattern(for: value)
                + #"(?![\p{L}\p{N}_/-]|\.[\p{L}\p{N}_-])"#
            return words.range(of: pattern, options: [.regularExpression, .caseInsensitive]) != nil
        }
        let exact = candidates.filter { mentions($0.id.uuidString) }
        if !exact.isEmpty { return exact.count == 1 && exact[0].id == id }
        let matches = candidates.filter { mentions($0.package) || mentions($0.title) }
        return matches.count == 1 && matches[0].id == id
    }

    static var generalTool: [String: Any] {
        ["type": "function", "name": "general_file",
         "description": """
         For an explicit request to create a loose file, save it in the owner's General folder with name and text or dataBase64.
         Report the returned filename. Never save ordinary answers.
         For an owner-selected file, copy by exact filename into one project's editable assets using projectID from app_source.
         The same request must attach or name the exact file and identify the project by title, package or ID. Ask if uncertain. Never upload or guess.
         """,
         "inputSchema": ["type": "object", "properties": [
            "action": ["type": "string", "enum": ["save", "copy"]], "name": ["type": "string"],
            "text": ["type": "string"], "dataBase64": ["type": "string"], "projectID": ["type": "string"]
         ], "required": ["action", "name"], "additionalProperties": false]]
    }

    func perform(_ args: [String: Any], copy: (String, UUID) throws -> URL) throws -> String {
        guard let name = args["name"] as? String, !name.isEmpty, name == Self.safeName(name) else { throw GeneralError.selectFile }
        switch args["action"] as? String {
        case "save":
            guard Set(args.keys).isSubset(of: ["action", "name", "text", "dataBase64"]) else { throw GeneralError.unsafe }
            let saved: URL
            if let text = args["text"] as? String, args["dataBase64"] == nil {
                saved = try save(text: text, named: name)
            } else if let raw = args["dataBase64"] as? String, args["text"] == nil, let data = Data(base64Encoded: raw) {
                saved = try save(data: data, named: name)
            } else { throw GeneralError.unsafe }
            return "Saved locally in General as " + saved.lastPathComponent
        case "copy":
            guard Set(args.keys) == ["action", "name", "projectID"],
                  let raw = args["projectID"] as? String, let id = UUID(uuidString: raw) else { throw GeneralError.chooseProject }
            return "Copied into the editable project at " + (try copy(name, id)).path
        default: throw GeneralError.unsafe
        }
    }
}
