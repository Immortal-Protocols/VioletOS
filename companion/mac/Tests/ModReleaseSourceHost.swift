import Foundation

final class ModReleaseProtocol: URLProtocol {
    static var replies: [String: Data] = [:]
    static var paths: [String] = []
    static var statuses: [String: Int] = [:]
    static var responseURLs: [String: URL] = [:]
    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func startLoading() {
        let url = request.url!
        Self.paths.append(url.absoluteString)
        if url.path.contains("/contents/") {
            precondition(request.value(forHTTPHeaderField: "Accept") == "application/vnd.github.raw+json")
        }
        let body = Self.replies[url.absoluteString]
        client?.urlProtocol(self, didReceive: HTTPURLResponse(url: Self.responseURLs[url.absoluteString] ?? url, statusCode: Self.statuses[url.absoluteString] ?? (body == nil ? 404 : 200), httpVersion: nil, headerFields: nil)!, cacheStoragePolicy: .notAllowed)
        client?.urlProtocol(self, didLoad: body ?? Data())
        client?.urlProtocolDidFinishLoading(self)
    }
    override func stopLoading() {}
}

@main enum ModReleaseSourceHost {
    static func main() async throws {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.appendingPathComponent("mod-release-" + UUID().uuidString)
        try fm.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: root) }
        let config = URLSessionConfiguration.ephemeral
        config.protocolClasses = [ModReleaseProtocol.self]
        let session = URLSession(configuration: config)
        let sha = String(repeating: "a", count: 40)
        let repo = "owner/game"
        let url = URL(string: "https://github.com/owner/game/releases/download/v2/game-aarch64.elf")!
        var elf = Data(repeating: 0, count: 64)
        elf.replaceSubrange(0..<6, with: [127, 69, 76, 70, 2, 1]); elf[18] = 183
        var app = DirectoryApp(repo: repo, owner: "owner", package: "game", title: "Game", blurb: "", kind: .games, updated: nil,
            release: .init(name: "game-aarch64.elf", url: url, size: elf.count, architecture: "aarch64"))
        let archive = root.appendingPathComponent("source.tar.gz")
        func pack(_ files: [String: String]) throws -> Data {
            let process = Process(); process.executableURL = URL(fileURLWithPath: "/usr/bin/python3")
            process.arguments = ["-I", "-c", "import tarfile,io,sys,json\nt=tarfile.open(sys.argv[1],'w:gz')\nfor p,s in json.loads(sys.argv[2]).items():\n b=s.encode();i=tarfile.TarInfo('repo/'+p);i.size=len(b);t.addfile(i,io.BytesIO(b))\nt.close()", archive.path,
                String(decoding: try JSONSerialization.data(withJSONObject: files), as: UTF8.self)]
            try process.run(); process.waitUntilExit(); precondition(process.terminationStatus == 0)
            return try Data(contentsOf: archive)
        }
        let rust = try pack(["src/main.rs": "fn main() {}", "Cargo.toml": "[package]\nname=\"game\""])
        ModReleaseProtocol.replies = [url.absoluteString: elf,
            "https://api.github.com/repos/owner/game/git/ref/tags/v2": Data("{\"object\":{\"type\":\"commit\",\"sha\":\"\(sha)\"}}".utf8),
            "https://codeload.github.com/owner/game/tar.gz/\(sha)": rust]
        let helper = URL(fileURLWithPath: CommandLine.arguments.dropFirst().first ?? "companion/mac/scripts/github_source.py")
        let verified = try await GitHubApps.modSource(app, installedDigest: ModSourceIdentity.hash(elf), workspace: root,
                                                    sourceHelper: helper, session: session)
        precondition(verified.revision == sha && verified.release == "v2" && verified.repository == repo)
        precondition(fm.fileExists(atPath: verified.folder.appendingPathComponent("src/main.rs").path))
        precondition(!ModReleaseProtocol.paths.contains { $0.contains("refs/heads") })
        let wrapped = try EmulatorVBDL1.packSingleApp(name: app.package, binaryData: elf)
        let wrappedSource = try await GitHubApps.modSource(app, installedDigest: ModSourceIdentity.hash(wrapped), workspace: root,
                                                         sourceHelper: helper, session: session)
        precondition(wrappedSource.revision == verified.revision && wrappedSource.artifactDigest == ModSourceIdentity.hash(wrapped))
        // A stale catalog/receipt must fail before consulting source or tag metadata.
        ModReleaseProtocol.paths = []
        do {
            _ = try await GitHubApps.modSource(app, installedDigest: String(repeating: "0", count: 64), workspace: root,
                                               sourceHelper: helper, session: session)
            fatalError("stale installed bytes accepted")
        } catch ModSourceIdentity.Failure.installedVersionMismatch {}
        precondition(ModReleaseProtocol.paths == [url.absoluteString])
        // Native C sources use the same release identity path; annotated tags resolve
        // to their commit, never a mutable default branch or the standalone map.
        let annotated = String(repeating: "b", count: 40)
        ModReleaseProtocol.replies["https://api.github.com/repos/owner/game/git/ref/tags/v2"] = Data("{\"object\":{\"type\":\"tag\",\"sha\":\"\(annotated)\"}}".utf8)
        ModReleaseProtocol.replies["https://api.github.com/repos/owner/game/git/tags/\(annotated)"] = Data("{\"object\":{\"type\":\"commit\",\"sha\":\"\(sha)\"}}".utf8)
        ModReleaseProtocol.replies["https://codeload.github.com/owner/game/tar.gz/\(sha)"] = try pack(["phone.c": "int main(void) { return 0; }"])
        let c = try await GitHubApps.modSource(app, installedDigest: ModSourceIdentity.hash(elf), workspace: root, sourceHelper: helper, session: session)
        precondition(fm.fileExists(atPath: c.folder.appendingPathComponent("phone.c").path) && c.revision == sha)

        let python = "#!/bin/python3\nprint('exact source')\n"
        let pythonURL = URL(string: "https://github.com/owner/game/releases/download/v2/game-violet.py")!
        app.release = .init(name: "game-violet.py", url: pythonURL, size: python.utf8.count, architecture: "python")
        ModReleaseProtocol.replies[pythonURL.absoluteString] = Data(python.utf8)
        ModReleaseProtocol.replies["https://codeload.github.com/owner/game/tar.gz/\(sha)"] = try pack(["main.py": python])
        let py = try await GitHubApps.modSource(app, installedDigest: ModSourceIdentity.hash(Data(python.utf8)), workspace: root, sourceHelper: helper, session: session)
        precondition(try! String(contentsOf: py.folder.appendingPathComponent("main.py"), encoding: .utf8) == python)
        let wrappedPython = try EmulatorVBDL1.packSingleApp(name: app.package, binaryData: Data(python.utf8))
        let bundledPy = try await GitHubApps.modSource(app, installedDigest: ModSourceIdentity.hash(wrappedPython), workspace: root,
                                                     sourceHelper: helper, session: session)
        precondition(bundledPy.artifactDigest == ModSourceIdentity.hash(wrappedPython))
        ModReleaseProtocol.replies["https://codeload.github.com/owner/game/tar.gz/\(sha)"] = rust
        do {
            _ = try await GitHubApps.modSource(app, installedDigest: ModSourceIdentity.hash(Data(python.utf8)), workspace: root, sourceHelper: helper, session: session)
            fatalError("Python source without exact bytes accepted")
        } catch ModSourceIdentity.Failure.changedSource {}
        app.release = nil
        do {
            _ = try await GitHubApps.modSource(app, workspace: root, sourceHelper: helper, session: session)
            fatalError("unverifiable release accepted")
        } catch ModSourceIdentity.Failure.unverifiableRelease {}
        precondition(ModSourceIdentity.releaseTag(url: URL(string: "https://github.com/other/game/releases/download/v2/a")!, repository: repo) == nil)
        precondition(ModSourceIdentity.releaseTag(url: URL(string: "https://github.com/owner/game/releases/download/v2/a?x=1")!, repository: repo) == nil)
        print("ModReleaseSourceHost: native exact release, immutable revision, mismatch refusal and provenance passed")
        try await phoneRelease(root: root, session: session)
    }

    static func phoneRelease(root: URL, session: URLSession) async throws {
        let repo = "wonderdawg/violetos-west3d", tag = "v1.0.0"
        let sha = "4cc8804a95d15f3e2aae93927e1ada0aef8d70db"
        let digest = "2b43146079c67233c55f2ac918f9b7761a2853f7e44b54babf0912fb24031375"
        let path = "tools/vulkan/dead-west/app.c"
        let asset = "west3d-aarch64.vbdl"
        let download = "https://github.com/\(repo)/releases/download/\(tag)/\(asset)"
        let release = "https://api.github.com/repos/\(repo)/releases/tags/\(tag)"
        let ref = "https://api.github.com/repos/\(repo)/git/ref/tags/\(tag)"
        let raw = "https://raw.githubusercontent.com/\(repo)/\(sha)/\(path)"
        let app = AppDirectory.phoneStoreMod(package: "west3d")!
        precondition(app.repo == repo && app.release == nil && app.bundledGame == nil && !app.isMacGame)
        precondition(AppDirectory.phoneStoreMod(package: "dead-west") == nil)
        let bundle = DirectoryRelease(name: asset, url: URL(string: download)!, size: 17_104_896, architecture: "aarch64")
        precondition(!AppDirectory.isCompatibleRelease(bundle, repo: repo, package: app.package))
        let entry = #"{"id":945527059,"name":"\#(asset)","size":17104896,"digest":"sha256:\#(digest)","browser_download_url":"\#(download)"}"#
        let published = #"{"tag_name":"v1.0.0","draft":false,"prerelease":false,"assets":[\#(entry)]}"#
        func resolve(_ package: String, _ installed: String?) async throws -> ModSourceIdentity.Input {
            try await ModSourceIdentity.phoneStoreSource(package: package, installedDigest: installed,
                                                        workspace: root, session: session)
        }
        func reject(_ package: String, _ installed: String?, _ expected: [String]) async throws {
            ModReleaseProtocol.paths = []
            do {
                _ = try await resolve(package, installed)
                fatalError("unverified phone bundle accepted")
            } catch is ModSourceIdentity.Failure {}
            precondition(ModReleaseProtocol.paths == expected)
        }
        try await reject("west3d", nil, [])
        try await reject("dead-west", digest, [])
        try await reject("west3d", String(repeating: "0", count: 64), [])
        for (before, after) in [(digest, String(repeating: "0", count: 64)), ("945527059", "945527060"),
                                ("17104896", "123"), (download, download + "?x"), ("false", "true"),
                                ("v1.0.0", "v2.0.0"), (entry, entry + "," + entry)] {
            ModReleaseProtocol.replies = [release: Data(published.replacingOccurrences(of: before, with: after).utf8)]
            try await reject("west3d", digest, [release])
        }
        ModReleaseProtocol.replies = [release: Data(published.utf8), ref: Data(#"{"object":{"type":"commit","sha":"moved"}}"#.utf8)]
        try await reject("west3d", digest, [release, ref])
        ModReleaseProtocol.replies[ref] = Data(#"{"object":{"type":"commit","sha":"\#(sha)"}}"#.utf8)
        ModReleaseProtocol.replies[raw] = Data("different source".utf8)
        try await reject("west3d", digest, [release, ref, raw])
        print("Phone Store: stale install, release substitution, moved tag and changed source refused")
        let alternate = "https://api.github.com/repos/\(repo)/contents/\(path)?ref=\(sha)"
        for status in [401, 403, 404, 429] {
            ModReleaseProtocol.statuses = [raw: status]
            try await reject("west3d", digest, [release, ref, raw])
        }
        ModReleaseProtocol.statuses = [raw: 503]
        ModReleaseProtocol.responseURLs[raw] = URL(string: alternate)!
        try await reject("west3d", digest, [release, ref, raw])
        ModReleaseProtocol.responseURLs = [:]
        let fallbackPaths = [release, ref, raw, alternate]
        for invalid in [Data("corrupted".utf8), Data(), Data(repeating: 1, count: 65537)] {
            ModReleaseProtocol.replies[alternate] = invalid
            try await reject("west3d", digest, fallbackPaths)
        }
        ModReleaseProtocol.statuses[alternate] = 503
        try await reject("west3d", digest, fallbackPaths)
        ModReleaseProtocol.statuses = [:]
        // Optional pinned real file, treated as bytes only. No downloaded code runs.
        guard let fixture = ProcessInfo.processInfo.environment["VIOLET_WEST_SOURCE_FIXTURE"] else { return }
        let original = try Data(contentsOf: URL(fileURLWithPath: fixture))
        ModReleaseProtocol.replies[alternate] = original
        ModReleaseProtocol.statuses = [raw: 503]
        ModReleaseProtocol.paths = []
        let recovered = try await resolve("west3d", digest)
        let recoveredBytes = try Data(contentsOf: recovered.folder.appendingPathComponent(path))
        precondition(recoveredBytes == original && recovered.revision == sha && ModReleaseProtocol.paths == fallbackPaths)
        ModReleaseProtocol.responseURLs[alternate] = URL(string: raw)!
        try await reject("west3d", digest, fallbackPaths)
        ModReleaseProtocol.responseURLs = [:]
        ModReleaseProtocol.statuses = [:]
        var corrupt = original
        corrupt[0] ^= 1
        ModReleaseProtocol.replies[raw] = corrupt
        try await reject("west3d", digest, [release, ref, raw])
        ModReleaseProtocol.statuses = [raw: 503]
        ModReleaseProtocol.replies[alternate] = corrupt
        try await reject("west3d", digest, fallbackPaths)
        ModReleaseProtocol.statuses = [:]
        ModReleaseProtocol.paths = []
        ModReleaseProtocol.replies[raw] = original
        let input = try await resolve("west3d", digest)
        precondition(ModReleaseProtocol.paths == [release, ref, raw])
        print("Phone Store: raw 503 recovered via pinned Contents API, corrupt bytes and unexpected origins refused")
        precondition(input.revision == sha && input.releaseAssetID == 945527059 && input.repository == app.repo)
        let fork = root.appendingPathComponent("fork")
        let file = input.folder.appendingPathComponent(path)
        try Data("not imported".utf8).write(to: input.folder.appendingPathComponent("build.py"))
        func copy(_ fields: [String: String]) throws {
            try ModSource.copy(source: input.folder, destination: fork, package: "mod012345678",
                               original: "west3d", title: "Dead West 3D Mod", attribution: fields)
        }
        do { try copy([:]); fatalError("missing provenance") } catch ModSourceIdentity.Failure.unverifiableRelease {}
        try copy(input.attribution)
        let fm = FileManager.default
        let code = try String(contentsOf: fork.appendingPathComponent(path), encoding: .utf8)
        precondition(code.contains("/data/mod012345678.web") && code.components(separatedBy: "/data/mod012345678.new").count == 4)
        precondition(!code.contains("/data/west3d") && !code.contains(#"SAVE ".new""#))
        precondition(!fm.fileExists(atPath: fork.appendingPathComponent("build.py").path))
        precondition(try! Data(contentsOf: file) == original)
        precondition(try! Data(contentsOf: fork.appendingPathComponent("manifest.txt")) == Data("caps: audio-out\n".utf8))
        try fm.removeItem(at: fork)
        var changed = original; changed[0] ^= 1
        try changed.write(to: file)
        do { try copy(input.attribution); fatalError("edited input copied") } catch ModSourceIdentity.Failure.changedSource {}
        precondition(!fm.fileExists(atPath: fork.path))
        print("Phone Store: exact tagged app.c, private save and temporary names, provenance and copy recheck passed")
    }
}
