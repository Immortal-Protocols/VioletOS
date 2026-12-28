import Foundation
import CryptoKit

/// Copies code only; never follows links or includes runtime data/build credentials.
enum ModSource {
    @discardableResult
    static func copy(source: URL, destination: URL, package: String, original: String, title: String,
                     attribution: [String: String] = [:]) throws -> Bool {
        let fm = FileManager.default
        guard !fm.fileExists(atPath: destination.path),
              (try source.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey])).isSymbolicLink != true else {
            throw CocoaError(.fileWriteFileExists)
        }
        try fm.createDirectory(at: destination, withIntermediateDirectories: true)
        var complete = false
        defer { if !complete { try? fm.removeItem(at: destination) } }
        let packagePrepared: Bool
        if original == "west3d" {
            try ModSourceIdentity.copyWest(source: source, destination: destination, package: package, attribution: attribution)
            packagePrepared = true
        } else {
            packagePrepared = try copyStandard(source: source, destination: destination, package: package, original: original)
        }
        try title.write(to: destination.appendingPathComponent("app.txt"), atomically: true, encoding: .utf8)
        var provenance = attribution
        provenance["originalPackage"] = original
        provenance["package"] = package
        provenance["title"] = title
        provenance["privateDerivative"] = "true"
        let record = try JSONSerialization.data(withJSONObject: provenance, options: [.sortedKeys])
        try record.write(to: destination.appendingPathComponent(".violet-mod.json"), options: .atomic)
        complete = true
        return packagePrepared
    }

    private static func copyStandard(source: URL, destination: URL, package: String, original: String) throws -> Bool {
        let fm = FileManager.default
        let excluded: Set<String> = [".git", ".violet-mod.json", ".violet-source.json", ".env", "data", "saves", "credentials", "secrets", "credentials.json", "secrets.json", "auth.json", "pairings.json", "pairing-keys.json"]
        // This edition tracks its game script, sound bank and compressed art in build/.
        // Only those inputs belong to the derivative, never binaries or repository scripts.
        let west = original == "dead-west" && fm.fileExists(atPath: source.appendingPathComponent("src/dead-west.c").path)
        let sourcePath = source.resolvingSymlinksInPath().path
        let keys: [URLResourceKey] = [.isDirectoryKey, .isRegularFileKey, .isSymbolicLinkKey]
        guard let files = fm.enumerator(at: source, includingPropertiesForKeys: keys) else { throw CocoaError(.fileReadUnknown) }
        for case let file as URL in files {
            let name = file.lastPathComponent
            let info = try file.resourceValues(forKeys: Set(keys))
            let filePath = file.standardizedFileURL.path
            guard filePath.hasPrefix(sourcePath + "/") else { throw CocoaError(.fileReadNoPermission) }
            let relative = String(filePath.dropFirst(sourcePath.count + 1))
            var skip = excluded.contains(name.lowercased())
            if west {
                if relative == "build" { skip = false }
                else if relative.hasPrefix("build/") {
                    let allowed = ["build/west.js", "build/timing.z", "build/bank.ul", "build/textures.h",
                                   "build/west_art.h", "build/west-art"]
                    skip = !allowed.contains(relative) && !(relative.hasPrefix("build/west-art/") && relative.hasSuffix(".z") && relative.split(separator: "/").count == 3)
                } else if ["originals", "build.py", "rebuild.sh", "art.py", "compare.cjs"].contains(relative) {
                    skip = true
                }
            }
            if skip || ["pem", "key", "p12", "pfx"].contains(file.pathExtension.lowercased()) {
                if info.isDirectory == true { files.skipDescendants() }; continue
            }
            guard info.isSymbolicLink != true else { throw CocoaError(.fileReadNoPermission) }
            let out = destination.appendingPathComponent(relative)
            if info.isDirectory == true { try fm.createDirectory(at: out, withIntermediateDirectories: true) }
            else if info.isRegularFile == true {
                try fm.copyItem(at: file, to: out)
            } else { throw CocoaError(.fileReadNoPermission) }
        }
        // A few built-ins share small Rust modules. Keep those modules inside the derivative.
        let sharedPattern = try NSRegularExpression(pattern: #"#\[path\s*=\s*"../../([a-z0-9-]+)/src/([a-zA-Z0-9_.-]+\.rs)"\]"#)
        if let members = fm.enumerator(at: destination, includingPropertiesForKeys: nil) {
            let rustFiles = members.compactMap { $0 as? URL }.filter { $0.pathExtension == "rs" }
            for file in rustFiles {
                var text = try String(contentsOf: file, encoding: .utf8)
                for match in sharedPattern.matches(in: text, range: NSRange(text.startIndex..., in: text)).reversed() {
                    let ns = text as NSString
                    let sibling = ns.substring(with: match.range(at: 1)), name = ns.substring(with: match.range(at: 2))
                    let allowed = ["arcade": ["home/games.rs", "home/tile.rs", "home/tremble.rs", "store/studio.rs"],
                                   "store": ["myviolet/mine.rs"], "settings": ["store/studio.rs"]]
                    guard source.deletingLastPathComponent().lastPathComponent == "open",
                          allowed[original]?.contains(sibling + "/" + name) == true else { throw CocoaError(.fileReadNoPermission) }
                    let shared = source.deletingLastPathComponent().appendingPathComponent(sibling + "/src/" + name)
                    guard (try shared.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey])).isRegularFile == true,
                          (try shared.resourceValues(forKeys: [.isSymbolicLinkKey])).isSymbolicLink != true else { throw CocoaError(.fileReadNoPermission) }
                    let local = file.deletingLastPathComponent().appendingPathComponent("_shared/" + sibling + "/" + name)
                    try fm.createDirectory(at: local.deletingLastPathComponent(), withIntermediateDirectories: true)
                    if !fm.fileExists(atPath: local.path) { try fm.copyItem(at: shared, to: local) }
                    text = (text as NSString).replacingCharacters(in: match.range, with: "#[path = \"_shared/" + sibling + "/" + name + "\"]")
                }
                try text.write(to: file, atomically: true, encoding: .utf8)
            }
        }
        if original == "missions", source.deletingLastPathComponent().lastPathComponent == "open" {
            let asset = source.deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent().appendingPathComponent("docs/missions.json")
            let main = destination.appendingPathComponent("src/main.rs")
            var code = try String(contentsOf: main, encoding: .utf8)
            if code.contains("../../../../docs/missions.json") {
                try fm.copyItem(at: asset, to: destination.appendingPathComponent("src/missions.json"))
                code = code.replacingOccurrences(of: "../../../../docs/missions.json", with: "missions.json")
                try code.write(to: main, atomically: true, encoding: .utf8)
            }
        }
        // Rewrite storage paths only in the derivative, including headers and Rust sources.
        if let members = fm.enumerator(at: destination, includingPropertiesForKeys: nil) {
            for case let file as URL in members where ["c", "h", "rs", "py"].contains(file.pathExtension) {
                let code = try String(contentsOf: file, encoding: .utf8)
                let rewritten = code.replacingOccurrences(of: "/data/" + original, with: "/data/" + package)
                if code != rewritten { try rewritten.write(to: file, atomically: true, encoding: .utf8) }
            }
        }
        if west {
            try "caps: audio-out\n".write(to: destination.appendingPathComponent("manifest.txt"), atomically: true, encoding: .utf8)
        }
        if original == "pluck", fm.fileExists(atPath: destination.appendingPathComponent("pluck.c").path),
           !fm.fileExists(atPath: destination.appendingPathComponent("phone.c").path) {
            try Data("#include \"pluck.c\"\n".utf8).write(to: destination.appendingPathComponent("phone.c"), options: .withoutOverwriting)
        }
        var packagePrepared = true
        let cargo = destination.appendingPathComponent("Cargo.toml")
        if fm.fileExists(atPath: cargo.path) {
            var text = try String(contentsOf: cargo, encoding: .utf8)
            let rust = (fm.enumerator(at: destination, includingPropertiesForKeys: nil)?.compactMap { $0 as? URL } ?? []).filter { $0.pathExtension == "rs" }
            if original == "settings" || rust.contains(where: { ((try? String(contentsOf: $0, encoding: .utf8)) ?? "").contains("violet::http") }) {
                text = text.replacingOccurrences(of: "violet.workspace = true", with: "violet = { workspace = true, features = [\"net\"] }")
            }
            text = text.replacingOccurrences(of: "name = \"\(original)\"", with: "name = \"\(package)\"")
            // Workspace manifests and other package formats stay available for model preparation.
            packagePrepared = text.contains("name = \"\(package)\"")
            try text.write(to: cargo, atomically: true, encoding: .utf8)
        }
        return packagePrepared
    }
}


/// Shared by sidebar Mod and direct voice. Never treats a catalog version label
/// or an old installation receipt as proof of the current mounted program.
enum ModSourceIdentity {
    struct Input {
        let folder: URL
        let repository: String
        let release: String?
        let revision: String
        let artifactDigest: String
        var releaseURL: URL? = nil
        var releaseAssetID: Int64? = nil
        var attribution: [String: String] {
            var fields = ["originalRepository": repository, "sourceRevision": revision,
                          "originalArtifactSHA256": artifactDigest]
            if let release { fields["release"] = release }
            if let releaseURL { fields["releaseURL"] = releaseURL.absoluteString }
            if let releaseAssetID { fields["releaseAssetID"] = String(releaseAssetID) }
            return fields
        }
    }

    enum Failure: LocalizedError {
        case unverifiableRelease, installedVersionMismatch, unavailableSource, changedSource, unavailableInstalledApp, ambiguousFork
        var errorDescription: String? {
            switch self {
            case .ambiguousFork: return "More than one private Mod matches this original build. Choose the project to continue; no source was changed."
            case .unavailableInstalledApp: return "Violet could not verify this installed app on its device. Exact installed source is required; its original files were not changed."
            case .unverifiableRelease: return "This app has no verifiable release source. Its original files were not changed."
            case .installedVersionMismatch: return "The installed app differs from this Store release. Exact source for the installed build is required; its original files were not changed."
            case .unavailableSource: return "The exact release source could not be downloaded. Its original files were not changed."
            case .changedSource: return "The release source does not match the installed app. Its original files were not changed."
            }
        }
    }
    static func hash(_ bytes: Data) -> String { SHA256.hash(data: bytes).map { String(format: "%02x", $0) }.joined() }
    static func verify(installedDigest: String?, artifactDigest: String) throws {
        guard artifactDigest.range(of: "^[0-9a-f]{64}$", options: .regularExpression) != nil else { throw Failure.unverifiableRelease }
        if let installedDigest, installedDigest != artifactDigest { throw Failure.installedVersionMismatch }
    }
    static func releaseTag(url: URL, repository: String) -> String? {
        guard url.scheme == "https", url.host?.lowercased() == "github.com", url.user == nil, url.password == nil,
              url.query == nil, url.fragment == nil else { return nil }
        let prefix = "/" + repository + "/releases/download/"
        guard url.path.hasPrefix(prefix) else { return nil }
        let rest = url.path.dropFirst(prefix.count).split(separator: "/", omittingEmptySubsequences: false)
        guard rest.count == 2, !rest[0].isEmpty, !rest[1].isEmpty,
              ![".", ".."].contains(String(rest[0])) else { return nil }
        return String(rest[0])
    }
}

extension ModSourceIdentity {
    // The paired manifest hashes the entire mounted VBDL, not its inner ELF.
    // Only this release has a matching trusted local build recipe. A replacement
    // upload, moved tag or different source file requires a new reviewed pin.
    private enum West {
        static let repo = "wonderdawg/violetos-west3d"
        static let tag = "v1.0.0"
        static let revision = "4cc8804a95d15f3e2aae93927e1ada0aef8d70db"
        static let bundle = "2b43146079c67233c55f2ac918f9b7761a2853f7e44b54babf0912fb24031375"
        static let source = "dd7d9a09f417f6de331e9aad66a83f042a64ffb57e7e609920b165c0cef469cd"
        static let path = "tools/vulkan/dead-west/app.c"
        static let asset = "west3d-aarch64.vbdl"
        static let url = URL(string: "https://github.com/\(repo)/releases/download/\(tag)/\(asset)")!
        static let assetID: Int64 = 945527059
    }

    static func phoneStoreSource(package: String, installedDigest: String?, workspace: URL,
                                 session: URLSession = .shared) async throws -> Input {
        guard package == "west3d", let installedDigest else { throw Failure.unavailableInstalledApp }
        try verify(installedDigest: installedDigest, artifactDigest: West.bundle)
        enum RawFailure: Error { case transient }
        func read(_ address: String, limit: Int, raw: Bool = false, accept: String? = nil) async throws -> Data {
            guard let url = URL(string: address) else { throw Failure.unverifiableRelease }
            var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 30)
            request.setValue("violet-agent", forHTTPHeaderField: "User-Agent")
            if let accept { request.setValue(accept, forHTTPHeaderField: "Accept") }
            let (bytes, response): (Data, URLResponse)
            do {
                (bytes, response) = try await session.data(for: request)
            } catch let error as URLError where raw && [.timedOut, .networkConnectionLost, .cannotConnectToHost].contains(error.code)
                && error.failingURL == url {
                throw RawFailure.transient
            }
            guard response.url == url, let http = response as? HTTPURLResponse else { throw Failure.unavailableSource }
            if raw && [408, 500, 502, 503, 504].contains(http.statusCode) { throw RawFailure.transient }
            guard http.statusCode == 200, !bytes.isEmpty, bytes.count <= limit else { throw Failure.unavailableSource }
            return bytes
        }
        struct Release: Decodable {
            struct Asset: Decodable {
                let name: String, id: Int64, size: Int, browser_download_url: String
                let digest: String?
            }
            let tag_name: String, draft: Bool, prerelease: Bool, assets: [Asset]
        }
        struct Ref: Decodable {
            struct Object: Decodable { let type: String, sha: String }
            let object: Object
        }
        let api = "https://api.github.com/repos/" + West.repo
        let decoder = JSONDecoder()
        let data = try await read(api + "/releases/tags/" + West.tag, limit: 1 << 20)
        let release = try decoder.decode(Release.self, from: data)
        let matches = release.assets.filter { $0.name == West.asset }
        guard !release.draft, !release.prerelease, release.tag_name == West.tag,
              matches.count == 1, let asset = matches.first, asset.id == West.assetID,
              asset.size == 17_104_896, asset.digest == "sha256:" + West.bundle,
              asset.browser_download_url == West.url.absoluteString else { throw Failure.unverifiableRelease }
        let ref = try await read(api + "/git/ref/tags/" + West.tag, limit: 64 << 10)
        let commit = try decoder.decode(Ref.self, from: ref).object
        guard commit.type == "commit", commit.sha == West.revision else { throw Failure.changedSource }
        // Only the editable translation unit is needed. No repository scripts, binaries or archives.
        let file: Data
        do {
            file = try await read("https://raw.githubusercontent.com/\(West.repo)/\(West.revision)/\(West.path)",
                                  limit: 64 << 10, raw: true)
        } catch RawFailure.transient {
            try Task.checkCancellation()
            file = try await read(api + "/contents/\(West.path)?ref=\(West.revision)",
                                  limit: 64 << 10, accept: "application/vnd.github.raw+json")
        }
        guard hash(file) == West.source else { throw Failure.changedSource }
        let folder = workspace.appendingPathComponent(UUID().uuidString)
        let dest = folder.appendingPathComponent(West.path)
        let fm = FileManager.default
        try fm.createDirectory(at: workspace, withIntermediateDirectories: true)
        try fm.createDirectory(at: folder, withIntermediateDirectories: false)
        do {
            try fm.createDirectory(at: dest.deletingLastPathComponent(), withIntermediateDirectories: true)
            try file.write(to: dest, options: .withoutOverwriting)
        } catch {
            try? fm.removeItem(at: folder)
            throw error
        }
        return Input(folder: folder, repository: West.repo, release: West.tag, revision: West.revision,
                     artifactDigest: West.bundle, releaseURL: West.url, releaseAssetID: West.assetID)
    }

    fileprivate static func copyWest(source: URL, destination: URL, package: String, attribution: [String: String]) throws {
        guard package.range(of: #"^mod[0-9a-f]{9}$"#, options: .regularExpression) != nil, package.utf8.count == 12,
              attribution["originalRepository"] == West.repo, attribution["release"] == West.tag,
              attribution["sourceRevision"] == West.revision, attribution["originalArtifactSHA256"] == West.bundle,
              attribution["releaseURL"] == West.url.absoluteString,
              attribution["releaseAssetID"] == String(West.assetID) else { throw Failure.unverifiableRelease }
        var file = source
        for component in West.path.split(separator: "/") {
            file.appendPathComponent(String(component))
            guard try file.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink == false else { throw Failure.changedSource }
        }
        let info = try file.resourceValues(forKeys: [.fileSizeKey, .isRegularFileKey])
        guard info.isRegularFile == true, info.fileSize == 5549 else { throw Failure.changedSource }
        let bytes = try Data(contentsOf: file)
        guard hash(bytes) == West.source else { throw Failure.changedSource }
        let code = String(decoding: bytes, as: UTF8.self)
            .replacingOccurrences(of: "/data/west3d.web", with: "/data/\(package).web")
            .replacingOccurrences(of: #"SAVE ".new""#, with: "\"/data/\(package).new\"")
        let dest = destination.appendingPathComponent(West.path)
        try FileManager.default.createDirectory(at: dest.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data(code.utf8).write(to: dest, options: .withoutOverwriting)
        try Data("caps: audio-out\n".utf8).write(to: destination.appendingPathComponent("manifest.txt"), options: .withoutOverwriting)
    }
}
