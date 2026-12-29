import Foundation
import CryptoKit

/// An app installed or built-in on the paired VioletOS phone.
struct PhoneApp: Identifiable, Codable, Equatable, Hashable {
    var id: String { name }
    let name: String
    let title: String
    let bytes: Int?
    let builtIn: Bool
    var runningOnPhone: Bool
}

/// Exact artifact identity reported after an installation succeeds, retained on its build task.
struct InstalledAppReceipt: Equatable {
    let name: String
    let title: String
    let artifactPath: String
    private let taskGoal: String?
    private let taskStarted: Double?

    var artifactURL: URL? {
        let url = URL(fileURLWithPath: artifactPath)
        guard (try? url.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile) == true else { return nil }
        return url
    }

    func applying(to task: [String: Any]) -> [String: Any] {
        if let taskGoal, task["goal"] as? String != taskGoal { return task }
        if let taskStarted, task["started"] as? Double != taskStarted { return task }
        var result = task
        result["installed_app_name"] = name
        result["installed_app_title"] = title
        result["installed_artifact_path"] = artifactPath
        result["app_install_confirmed"] = true
        return result
    }

    init(name: String, title: String, artifactPath: String, task: [String: Any] = [:]) {
        self.taskGoal = task["goal"] as? String
        self.taskStarted = task["started"] as? Double
        self.name = name
        self.title = title
        self.artifactPath = artifactPath
    }

    init?(task: [String: Any]) {
        guard task["app_install_confirmed"] as? Bool == true,
              let name = task["installed_app_name"] as? String, !name.isEmpty,
              let title = task["installed_app_title"] as? String,
              let path = task["installed_artifact_path"] as? String else { return nil }
        self.init(name: name, title: title, artifactPath: path)
    }
}

/// Editorial shelves matching `apps/open/home/src/ui.rs`.
enum AppShelfCategory: Int, CaseIterable, Identifiable {
    case listenWatchLearn = 0
    case play = 1
    case work = 2
    case personal = 3
    case people = 4

    var id: Int { rawValue }

    var label: String {
        switch self {
        case .listenWatchLearn: return "LISTEN, WATCH & LEARN"
        case .play: return "PLAY"
        case .work: return "WORK"
        case .personal: return "PERSONAL"
        case .people: return "PEOPLE"
        }
    }
}

enum AppRunMode: String, CaseIterable, Identifiable {
    case macNative
    case phoneMirror

    var id: String { rawValue }

    var label: String {
        switch self {
        case .macNative: return "Mac Native"
        case .phoneMirror: return "Phone Live"
        }
    }
}

enum AppSourceKind: Equatable {
    case rustWorkspace(name: String, manifest: URL, packageDir: URL)
    case rustOpen(name: String, manifest: URL, packageDir: URL)
    case python(name: String, script: URL, workspace: URL)
}

struct AppExecutionCapability {
    let source: AppSourceKind?
    let defaultMode: AppRunMode

    var canRunOnMac: Bool { source != nil }
}

enum PhoneAppCatalog {
    /// Exact built-in ordering from `apps/open/home/src/ui.rs`.
    static let builtInOrder = ["ladybird", "agent", "music", "bitchat", "settings"]
    /// Internal/system packages that are not user-launchable custom apps.
    static let internalPackages: Set<String> = ["python", "home", "bitchat", "violetfont"]

    /// Whether a `PhoneApp` entry represents a dynamically installed custom app from the phone's package store
    /// (as opposed to a built-in ROM app or an internal runtime package such as `python` or `violetfont`).
    static func isInstalledCustomApp(_ app: PhoneApp) -> Bool {
        let name = app.name.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        guard !name.isEmpty, !app.builtIn, !internalPackages.contains(name) else { return false }
        return app.bytes != nil
    }

    static func displayLabel(for app: PhoneApp) -> String {
        switch app.name {
        case "locomo", "music": return "Music"
        case "afterglow": return "TV"
        case "kino": return "Kino"
        case "podcasts": return "Podcasts"
        case "books": return "Books"
        case "hypernova": return "Hypernova"
        case "moonlander": return "Moon Lander"
        case "orbit": return "Orbit"
        case "stack": return "Stack"
        case "meld": return "Meld"
        case "bastion": return "Bastion"
        case "skybreak": return "Skybreak"
        case "violetcity": return "Violet City"
        case "venice-storm": return "Venice Storm"
        case "store", "violet-repos": return "App Store"
        case "myviolet": return "My Violet"
        case "osstore": return "OS Store"
        case "faceplate-notes", "notes": return "Notes"
        case "wifi-speed", "wifispeed": return "Wi-Fi Speed"
        case "accel-test": return "Accel Test"
        case "agent": return "Agent"
        case "obskura": return "Camera"
        case "buzz": return "Chat"
        case "settings": return "Settings"
        default: return app.title.isEmpty ? app.name.capitalized : app.title
        }
    }

    static func customIconURL(for name: String, in directory: URL) -> URL? {
        guard !name.isEmpty, !name.contains("/"), !name.contains("..") else { return nil }
        guard (try? directory.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink) == false else { return nil }
        for ext in ["jpg", "jpeg", "png"] {
            let url = directory.appendingPathComponent("\(name).\(ext)")
            if let kind = try? url.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey]),
               kind.isRegularFile == true && kind.isSymbolicLink == false { return url }
        }
        return nil
    }

    private static func category(for name: String, hasPortrait: Bool) -> AppShelfCategory {
        if hasPortrait {
            return .people
        }
        switch name {
        case "locomo", "music", "afterglow", "kino", "podcasts", "books", "ladybird", "news", "radio", "wiki", "reader":
            return .listenWatchLearn
        case "hypernova", "moonlander", "orbit", "stack", "meld", "bastion", "skybreak", "violetcity", "venice-storm", "dice", "scorekeeper":
            return .play
        case "agent", "violet-repos", "notes", "calendar", "mail", "tasks", "docs", "terminal", "files", "calculator", "tips", "wifispeed", "wifi-speed", "example", "accel-test":
            return .work
        case "buzz", "phone", "contacts", "messages", "signal", "social", "chat":
            return .people
        default:
            return .personal
        }
    }

    private static func rank(for name: String, hasPortrait: Bool) -> Int {
        switch name {
        // LISTEN, WATCH & LEARN
        case "locomo", "music": return 0
        case "afterglow": return 1
        case "kino": return 2
        case "podcasts": return 3
        case "books": return 4
        case "ladybird": return 5
        // PLAY
        case "hypernova": return 0
        case "moonlander": return 1
        case "orbit": return 2
        case "stack": return 3
        case "meld": return 4
        case "bastion": return 5
        case "skybreak": return 6
        case "violetcity": return 7
        case "venice-storm": return 8
        // WORK
        case "agent": return 0
        case "violet-repos": return 1
        case "notes": return 2
        case "wifi-speed", "wifispeed": return 3
        case "accel-test": return 4
        // PERSONAL
        case "obskura": return 0
        case "settings": return 1
        case "photosync": return 2
        case "themes": return 3
        case "sounds": return 4
        // PEOPLE
        case "buzz": return 0
        case "phone": return 1
        case "contacts": return 2
        default: return hasPortrait ? 0 : 20
        }
    }

    /// Combine `/apps/.home` listing (`list_apps`) and `installed` catalog (`apps`).
    /// When `installedKnown` is true, any app present in `homeApps` but absent from `installed` is a built-in ROM app.
    static func merge(
        homeApps: [(package: String, label: String)],
        installed: [(name: String, title: String, bytes: Int)],
        running: Set<String>,
        installedKnown: Bool = true
    ) -> [PhoneApp] {
        var installedByName: [String: (title: String, bytes: Int)] = [:]
        for item in installed where !internalPackages.contains(item.name.lowercased()) {
            installedByName[item.name] = (item.title, item.bytes)
        }

        var ordered: [(name: String, title: String, bytes: Int?, builtIn: Bool)] = []
        var seen = Set<String>()

        for (pkg, label) in homeApps {
            let name = pkg.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !name.isEmpty, !internalPackages.contains(name.lowercased()), seen.insert(name).inserted else { continue }
            let inst = installedByName[name]
            let title = label.isEmpty ? (inst?.title ?? name) : label
            let isBuiltIn = inst == nil && (installedKnown || builtInOrder.contains(name))
            ordered.append((name, title, inst?.bytes, isBuiltIn))
        }

        for item in installed {
            guard !internalPackages.contains(item.name.lowercased()),
                  seen.insert(item.name).inserted else { continue }
            ordered.append((item.name, item.title.isEmpty ? item.name : item.title, item.bytes, false))
        }

        // `control.rs::apps()` omits `agent`, whereas Home shows Agent in WORK.
        if !ordered.isEmpty && !seen.contains("agent") {
            ordered.append(("agent", "Agent", nil, true))
        }

        // Prefer `locomo` over built-in `music` when both are present (matching `home/src/ui.rs`).
        if ordered.contains(where: { $0.name == "locomo" }) {
            ordered.removeAll { $0.name == "music" }
        }

        return ordered.map {
            PhoneApp(
                name: $0.name,
                title: $0.title,
                bytes: $0.bytes,
                builtIn: $0.builtIn,
                runningOnPhone: running.contains($0.name) || running.contains("/apps/\($0.name)")
            )
        }
    }

    static func sections(for apps: [PhoneApp], iconDirectory: URL, search: String = "") -> [(category: AppShelfCategory, apps: [PhoneApp])] {
        let needle = search.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let filtered = apps.enumerated().filter { _, app in
            guard !needle.isEmpty else { return true }
            return app.name.lowercased().contains(needle)
                || app.title.lowercased().contains(needle)
                || displayLabel(for: app).lowercased().contains(needle)
        }

        let portraits = Set(filtered.map(\.element.name).filter { customIconURL(for: $0, in: iconDirectory) != nil })
        return AppShelfCategory.allCases.compactMap { cat in
            let matches = filtered
                .filter { _, app in category(for: app.name, hasPortrait: portraits.contains(app.name)) == cat }
                .sorted { lhs, rhs in
                    let lr = rank(for: lhs.element.name, hasPortrait: portraits.contains(lhs.element.name))
                    let rr = rank(for: rhs.element.name, hasPortrait: portraits.contains(rhs.element.name))
                    return lr != rr ? lr < rr : lhs.offset < rhs.offset
                }
                .map(\.element)
            return matches.isEmpty ? nil : (cat, matches)
        }
    }

    static func capability(for name: String, repo: URL, workspace: URL) -> AppExecutionCapability {
        // Apps relying on phone hardware (camera, accelerometer, real Wi-Fi/settings) or
        // Linux ARM-only prebuilt static libs (FFmpeg / Ladybird) default to Phone Live Mirror.
        let phoneHardwareOnly: Set<String> = ["afterglow", "kino", "ladybird", "obskura", "agent"]
        let preferPhoneLive: Set<String> = ["settings", "wifi-speed", "accel-test"]

        let source = resolveSource(for: name, repo: repo, workspace: workspace)
        if phoneHardwareOnly.contains(name) {
            return AppExecutionCapability(source: nil, defaultMode: .phoneMirror)
        }
        if let source {
            let def: AppRunMode = preferPhoneLive.contains(name) ? .phoneMirror : .macNative
            return AppExecutionCapability(source: source, defaultMode: def)
        }
        return AppExecutionCapability(source: nil, defaultMode: .phoneMirror)
    }

    private static func resolveSource(for name: String, repo: URL, workspace: URL) -> AppSourceKind? {
        let fm = FileManager.default
        if InstalledPythonSources.hasRecord(package: name, workspace: workspace) {
            guard let installed = InstalledPythonSources.source(package: name, workspace: workspace) else { return nil }
            return .python(name: name, script: installed.script, workspace: installed.workspace)
        }

        let wsApp = workspace.appendingPathComponent("apps").appendingPathComponent(name)
        let wsManifest = wsApp.appendingPathComponent("Cargo.toml")
        if fm.fileExists(atPath: wsManifest.path), fm.fileExists(atPath: wsApp.appendingPathComponent("src/main.rs").path) {
            return .rustWorkspace(name: name, manifest: wsManifest, packageDir: wsApp)
        }

        let openApp = repo.appendingPathComponent("apps/open").appendingPathComponent(name)
        let openManifest = openApp.appendingPathComponent("Cargo.toml")
        if fm.fileExists(atPath: openManifest.path), fm.fileExists(atPath: openApp.appendingPathComponent("src/main.rs").path) {
            return .rustOpen(name: name, manifest: openManifest, packageDir: openApp)
        }

        let pyScript = workspace.appendingPathComponent("python").appendingPathComponent(name).appendingPathComponent("main.py")
        if fm.fileExists(atPath: pyScript.path) {
            return .python(name: name, script: pyScript, workspace: workspace)
        }

        // Check fetched GitHub repositories in `workspace/github/*`.
        let ghRoot = workspace.appendingPathComponent("github")
        if let dirs = try? fm.contentsOfDirectory(at: ghRoot, includingPropertiesForKeys: nil) {
            for dir in dirs {
                let py = dir.appendingPathComponent("main.py")
                if dir.lastPathComponent.lowercased().hasSuffix("-\(name)") && fm.fileExists(atPath: py.path) {
                    return .python(name: name, script: py, workspace: workspace)
                }
                let toml = dir.appendingPathComponent("Cargo.toml")
                if let text = try? String(contentsOf: toml, encoding: .utf8),
                   text.contains("name = \"\(name)\""),
                   fm.fileExists(atPath: dir.appendingPathComponent("src/main.rs").path) {
                    return .rustWorkspace(name: name, manifest: toml, packageDir: dir)
                }
            }
        }

        return nil
    }
}

/// Exact Python bytes from successful installations. Original author files remain untouched.
enum InstalledPythonSources {
    struct Record: Codable, Equatable {
        let package: String
        let sha256: String
        let sourceSha256: String
        let revision: String
    }
    struct Source {
        let record: Record
        let script: URL
        let artifact: URL
        let workspace: URL
        let working: URL
        let data: Data
        let installedData: Data
        var workingChanged: Bool { (try? Data(contentsOf: working)) != data }
    }
    struct Editable {
        let workspace: URL
        let script: URL
        let changed: Bool
    }
    /// Prepare a copy under the provider's existing writable root. Keep pending edits intact.
    static func editable(_ source: Source, scratch: URL, manifest: String?) throws -> Editable {
        lock.lock(); defer { lock.unlock() }
        let workspace = scratch.appendingPathComponent("installed-projects/\(source.record.package)/\(source.record.revision)", isDirectory: true)
        let script = workspace.appendingPathComponent("python/\(source.record.package)/main.py")
        let manifestFile = script.deletingLastPathComponent().appendingPathComponent("manifest.txt")
        guard safe(script, under: scratch), safe(manifestFile, under: scratch) else { throw Failure.unsafePath }
        let fm = FileManager.default
        try fm.createDirectory(at: script.deletingLastPathComponent(), withIntermediateDirectories: true)
        if !fm.fileExists(atPath: script.path) { try source.data.write(to: script, options: .withoutOverwriting) }
        if let manifest, !fm.fileExists(atPath: manifestFile.path) { try Data(manifest.utf8).write(to: manifestFile, options: .withoutOverwriting) }
        let changed = (try Data(contentsOf: script)) != source.data
            || (manifest.map { (try? String(contentsOf: manifestFile, encoding: .utf8)) != $0 } ?? fm.fileExists(atPath: manifestFile.path))
        return Editable(workspace: workspace, script: script, changed: changed)
    }
    enum Failure: Error { case unsafePath, invalidPackage, invalidPython, damagedRecord }
    static let damagedMessage = "The retained installed source is missing or changed. Recover the intended source before rebuilding this app."
    static func checkIntegrity(package: String, workspace: URL) throws {
        if hasRecord(package: package, workspace: workspace), source(package: package, workspace: workspace) == nil {
            throw Failure.damagedRecord
        }
    }

    /// A bundle can replace a Python app without superseding its saved source.
    static func promotionFiles(package: String, installedWorkspace: URL?, isVBDL: Bool,
                               artifact: URL?, workspace: URL?) -> (artifact: URL?, workspace: URL?)? {
        guard !isVBDL, let installedWorkspace, hasRecord(package: package, workspace: installedWorkspace) else {
            return (artifact, workspace)
        }
        guard let retained = source(package: package, workspace: installedWorkspace) else { return nil }
        return (retained.artifact, retained.workspace)
    }

    static let toolDefinition: [String: Any] = [
        "type": "function", "name": "app_source",
        "description": "Retrieve a registered Rust/C/Python project's source by exact package name or permanent project UUID, or legacy installed Python source by package. Returns a scoped editable copy inside this conversation's authorized workspace. Preserve projectID, package and language. Edit workingPath, then build with the returned package and buildWorkspace. If workingChanged or canonicalWorkingChanged is true, preserve pending edits and resolve conflicting versions before replacing anything.",
        "inputSchema": ["type": "object", "properties": ["name": ["type": "string"]],
                        "required": ["name"], "additionalProperties": false]
    ]
    static func hasRecord(package: String, workspace: URL) -> Bool {
        valid(package) && FileManager.default.fileExists(atPath: base(workspace, package).path)
    }
    private static let lock = NSRecursiveLock()
    private static func valid(_ name: String) -> Bool {
        !name.isEmpty && name.count <= 12 && name.utf8.allSatisfy {
            (97...122).contains($0) || (48...57).contains($0) || $0 == 45 || $0 == 95
        }
    }
    private static func digest(_ data: Data) -> String { SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined() }
    private static func base(_ workspace: URL, _ package: String) -> URL {
        workspace.appendingPathComponent(".violet-installed-python", isDirectory: true).appendingPathComponent(package, isDirectory: true)
    }
    private static func safe(_ path: URL, under root: URL) -> Bool {
        let root = root.standardizedFileURL
        guard root.resolvingSymlinksInPath().path == root.path else { return false }
        let clean = path.standardizedFileURL
        guard clean.path.hasPrefix(root.path + "/") else { return false }
        var check = clean
        while check.path != root.path {
            if (try? FileManager.default.destinationOfSymbolicLink(atPath: check.path)) != nil { return false }
            check.deleteLastPathComponent()
        }
        return true
    }
    static func source(package: String, workspace: URL) -> Source? {
        lock.lock(); defer { lock.unlock() }
        guard valid(package) else { return nil }
        let folder = base(workspace, package), index = folder.appendingPathComponent("current.json")
        guard safe(index, under: workspace),
              let bytes = try? Data(contentsOf: index),
              let record = try? JSONDecoder().decode(Record.self, from: bytes), record.package == package,
              UUID(uuidString: record.revision) != nil else { return nil }
        let revision = folder.appendingPathComponent(record.revision, isDirectory: true)
        let script = revision.appendingPathComponent("python/\(package)/main.py")
        guard safe(workspace.appendingPathComponent("python/\(package)/main.py"), under: workspace),
              safe(script, under: workspace), let data = try? Data(contentsOf: script),
              digest(data) == record.sourceSha256,
              safe(revision.appendingPathComponent("installed.py"), under: workspace),
              let artifact = try? Data(contentsOf: revision.appendingPathComponent("installed.py")),
              digest(artifact) == record.sha256 else { return nil }
        return Source(record: record, script: script, artifact: revision.appendingPathComponent("installed.py"), workspace: revision,
                      working: workspace.appendingPathComponent("python/\(package)/main.py"), data: data, installedData: artifact)
    }
    @discardableResult
    static func record(package: String, data: Data, program: Data? = nil, manifest: String? = nil, workspace: URL) throws -> Source {
        lock.lock(); defer { lock.unlock() }
        guard valid(package) else { throw Failure.invalidPackage }
        let program = program ?? data
        guard program.starts(with: Data("#!".utf8)), String(data: program, encoding: .utf8) != nil else { throw Failure.invalidPython }
        let fm = FileManager.default, previous = source(package: package, workspace: workspace)
        let record = Record(package: package, sha256: digest(data), sourceSha256: digest(program), revision: UUID().uuidString.lowercased())
        let folder = base(workspace, package)
        let revision = folder.appendingPathComponent(record.revision, isDirectory: true)
        let script = revision.appendingPathComponent("python/\(package)/main.py")
        let working = workspace.appendingPathComponent("python/\(package)/main.py")
        guard safe(script, under: workspace), safe(working, under: workspace),
              safe(folder.appendingPathComponent("current.json"), under: workspace) else { throw Failure.unsafePath }
        try fm.createDirectory(at: script.deletingLastPathComponent(), withIntermediateDirectories: true)
        try program.write(to: script, options: .withoutOverwriting)
        let artifact = revision.appendingPathComponent("installed.py")
        try data.write(to: artifact, options: .withoutOverwriting)
        if let manifest { try Data(manifest.utf8).write(to: script.deletingLastPathComponent().appendingPathComponent("manifest.txt"), options: .withoutOverwriting) }
        // Keep one ordinary working source for the existing build tools, but never overwrite unsaved edits.
        let oldWorking = try? Data(contentsOf: working)
        if (oldWorking == nil && !fm.fileExists(atPath: working.path)) || previous.map({ oldWorking == $0.data }) == true || oldWorking == program {
            try fm.createDirectory(at: working.deletingLastPathComponent(), withIntermediateDirectories: true)
            try program.write(to: working, options: .atomic)
        }
        let encoded = try JSONEncoder().encode(record)
        try encoded.write(to: folder.appendingPathComponent("current.json"), options: .atomic)
        return Source(record: record, script: script, artifact: artifact, workspace: revision, working: working, data: program, installedData: data)
    }
}
