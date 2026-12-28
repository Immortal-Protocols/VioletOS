// Apps shared on GitHub: public repositories with the violetos topic. Violet
// finds them (voice/violet_voice/conductor.py find_apps); the builder fetches one here
// into the workspace's github/ folder, then builds and installs it per AGENTS.md.
// The builder's sandbox has no network, so the download happens on this side.
import Foundation
import CryptoKit

enum GitHubApps {
    static let topic = "violetos"

    /// "OWNER/REPO", or nil for anything else (a URL is accepted and trimmed to that).
    static func repoName(_ raw: String) -> String? {
        var s = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        for prefix in ["https://", "http://", "github.com/", "www.github.com/"] where s.lowercased().hasPrefix(prefix) {
            s = String(s.dropFirst(prefix.count))
        }
        if s.hasSuffix(".git") { s = String(s.dropLast(4)) }
        let parts = s.split(separator: "/", omittingEmptySubsequences: true).prefix(2).map(String.init)
        let ok = CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_.")
        guard parts.count == 2, parts.allSatisfy({ !$0.isEmpty && $0 != "." && $0 != ".." && $0.unicodeScalars.allSatisfy(ok.contains) })
        else { return nil }
        return parts.joined(separator: "/")
    }


    typealias ModInput = ModSourceIdentity.Input

    /// A receipt label is not evidence of what is installed. Match the mounted
    /// program first, then resolve that publisher release's tag to immutable source.
    /// No standalone/default-branch override is allowed on this path.
    static func modSource(_ app: DirectoryApp, installedDigest: String? = nil,
                          workspace: URL, sourceHelper: URL, session: URLSession = .shared) async throws -> ModInput {
        guard let repo = repoName(app.repo), let release = app.release,
              AppDirectory.isCompatibleRelease(release, repo: repo, package: app.package, forInstalledMod: installedDigest != nil),
              let tag = ModSourceIdentity.releaseTag(url: release.url, repository: repo) else {
            throw ModSourceIdentity.Failure.unverifiableRelease
        }
        var request = URLRequest(url: release.url)
        request.setValue("violet-agent", forHTTPHeaderField: "User-Agent")
        let (artifact, response) = try await session.data(for: request)
        guard (response as? HTTPURLResponse)?.statusCode == 200, artifact.count == release.size,
              artifact.count <= 32 * 1024 * 1024,
              let program = BuildCardSource.twinProgramBytes(raw: artifact) else {
            throw ModSourceIdentity.Failure.unverifiableRelease
        }
        // No execution or installation here. Match the whole archive against the phone.
        if release.url.pathExtension == "vbdl" {
            guard installedDigest != nil, artifact.count >= 64, artifact.starts(with: Data("VBDL1\0\0\0".utf8)) else {
                throw ModSourceIdentity.Failure.unverifiableRelease
            }
        } else {
            try ReleasedAppDownload.validate(artifact, expectedSize: release.size, python: release.architecture == "python")
        }
        let digest = ModSourceIdentity.hash(program)
        // Store can wrap the exact published program into the same deterministic
        // bundle as the Mac. Match that representation without trusting its name.
        let mountedDigest: String
        if let installedDigest, installedDigest != digest, !artifact.starts(with: AppBundleDelivery.magic) {
            mountedDigest = ModSourceIdentity.hash(try EmulatorVBDL1.packSingleApp(name: app.package, binaryData: artifact))
        } else { mountedDigest = digest }
        try ModSourceIdentity.verify(installedDigest: installedDigest, artifactDigest: mountedDigest)
        let revision = try await releaseRevision(repository: repo, tag: tag, session: session)
        var folder: URL?
        let result = await fetch(repo, workspace: workspace, sourceHelper: sourceHelper,
                                 modPackage: app.package, exactRevision: revision, session: session) { folder = $0 }
        guard result.ok, let folder else { throw ModSourceIdentity.Failure.unavailableSource }
        if release.architecture == "python" {
            guard let bytes = try? Data(contentsOf: folder.appendingPathComponent("main.py")),
                  bytes == program else { throw ModSourceIdentity.Failure.changedSource }
        }
        var input = ModInput(folder: folder, repository: repo, release: tag, revision: revision, artifactDigest: mountedDigest)
        input.releaseURL = release.url
        input.releaseAssetID = release.assetID
        return input
    }

    private static func releaseRevision(repository: String, tag: String, session: URLSession) async throws -> String {
        var components = URLComponents(string: "https://api.github.com")!
        components.path = "/repos/" + repository + "/git/ref/tags/" + tag
        guard let start = components.url else { throw ModSourceIdentity.Failure.unverifiableRelease }
        var url = start
        for _ in 0..<5 {
            var request = URLRequest(url: url)
            request.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
            request.setValue("violet-agent", forHTTPHeaderField: "User-Agent")
            let (data, response) = try await session.data(for: request)
            guard (response as? HTTPURLResponse)?.statusCode == 200,
                  let value = try JSONSerialization.jsonObject(with: data) as? [String: Any],
                  let object = value["object"] as? [String: Any],
                  let sha = object["sha"] as? String,
                  sha.range(of: "^[0-9a-f]{40}$", options: .regularExpression) != nil else {
                throw ModSourceIdentity.Failure.unverifiableRelease
            }
            if object["type"] as? String == "commit" { return sha }
            guard object["type"] as? String == "tag" else { throw ModSourceIdentity.Failure.unverifiableRelease }
            url = URL(string: "https://api.github.com/repos/" + repository + "/git/tags/" + sha)!
        }
        throw ModSourceIdentity.Failure.unverifiableRelease
    }

    /// Up to 200 regular files under dir, relative to it.
    private static func listing(_ dir: URL) -> [String] {
        var files: [String] = []
        let root = dir.standardizedFileURL.path
        if let e = FileManager.default.enumerator(at: dir, includingPropertiesForKeys: [.isRegularFileKey]) {
            for case let f as URL in e where (try? f.resourceValues(forKeys: [.isRegularFileKey]))?.isRegularFile == true {
                files.append(String(f.standardizedFileURL.path.dropFirst(root.count + 1)))
                if files.count >= 200 { break }
            }
        }
        return files
    }

    /// Fetch OWNER/REPO's default branch into a fresh directory in workspace/github after checking it carries the violetos topic.
    /// Returns the folder and its files, or an error to hand back to the builder.
    static func fetch(_ raw: String, workspace: URL, sourceHelper: URL, modPackage: String? = nil, exactRevision: String? = nil, session: URLSession = .shared, destination: ((URL) -> Void)? = nil) async -> (ok: Bool, text: String) {
        guard let repo = repoName(raw) else { return (false, "Give the repository as OWNER/REPO.") }
        do {
            var downloadRepo = repo
            let ref: String
            let about: String
            // Use the standalone source for the exact catalog pair only. The default
            // branches also contain stream clients or an entire game collection.
            if let exactRevision {
                guard exactRevision.range(of: "^[0-9a-f]{40}$", options: .regularExpression) != nil else {
                    return (false, "The selected source revision is invalid.")
                }
                ref = exactRevision
                about = " (verified release source)"
            } else {
            switch (repo.lowercased(), modPackage ?? "") {
            case ("wonderdawg/violetos-windowseat", "windowseat"),
                 ("wonderdawg/violetos-metro", "metro"),
                 ("wonderdawg/violetos-inkwater", "inkwater"),
                 ("wonderdawg/violetos-watercolor", "watercolor"):
                let source = sourceHelper.deletingLastPathComponent().deletingLastPathComponent()
                    .appendingPathComponent("mod-sources").appendingPathComponent(modPackage ?? "")
                guard FileManager.default.fileExists(atPath: source.appendingPathComponent("src/main.rs").path)
                    else { return (false, "Bundled Mod source is missing.") }
                destination?(source)
                return (true, "Standalone source available.")
            case ("nskpaun/sketch", "sketch"):
                ref = "d4de62f970ab648200460c5491aa443c910387cf"
                about = " (standalone Sketch)"
            case ("leanderlorenzo/violet-apps", "madmax"):
                ref = "02f5a925bba454b5dbf84bab382e289ec078d6be"
                about = " (native MAD MAX preview)"
            case ("leanderlorenzo/violet-apps", "roadkill"):
                ref = "feed9cb87877f424f0f3e4992412d3e6ff92b653"
                about = " (standalone Roadkill)"
            case ("leanderlorenzo/violet-apps", "mulholland"),
                 ("leanderlorenzo/violetos-mulholland-drive", "mulholland"):
                downloadRepo = "Leanderlorenzo/Violet-Apps"
                ref = "920a253dd646a62f13549556189fb6a0d2548d53"
                about = " (experimental native Mulholland Drive)"
            case ("leanderlorenzo/violetos-synth", "synth"):
                ref = "4807ae8baed6c263b2409874d7de5c5424d5180e"
                about = " (standalone Synth)"
            case ("leanderlorenzo/violetos-scanner", "scanner"):
                ref = "22ab9af94fe5ff0c16ae60bd47ff1dc3f0447369"
                about = " (standalone Scanner)"
            case ("leanderlorenzo/violetos-arrakis", "arrakis"):
                ref = "a56b68a1c2152aed5383ead8b9386f2c2b508e1f"
                about = ""
            case ("conprogramming/violet-converter", "converter"):
                ref = "56aee200e1b7f9f948c94b3f79c6a87a5db4fe9d"
                about = ""
            case ("leanderlorenzo/violetos-dead-air", "dead-air"):
                ref = "120e9eea608c7ccc19c0e7645f6819f8b8be6b58"
                about = ""
            case ("leanderlorenzo/dead-west-violet-os", "dead-west"):
                ref = "b632644837abbef1c7d8b14b8218bb6867b8c38b"
                about = ""
            case ("leanderlorenzo/violetos-dead-west", "dead-west"):
                ref = "cb8d3b2ad1eea83e6e4c3e02409cc64209859106"
                about = ""
            case ("wonderdawg/violetos-hypernova", "hypernova"):
                ref = "00209768f78d0d991b18b9545fbb814899ffa247"
                about = ""
            case ("wonderdawg/violetos-meld", "meld"):
                ref = "3c6e91c818565a7d663de1c6160393bf542cb89e"
                about = ""
            case ("wonderdawg/violetos-moonlander", "moonlander"):
                ref = "f2c3b362518d2ef4d3852e431fea484cd632bd06"
                about = ""
            case ("leanderlorenzo/violetos-night-shift", "night-shift"):
                ref = "043ebb10a12a7ca0871b7dc1d6f71ce8046618fa"
                about = ""
            case ("wonderdawg/violetos-pluck", "pluck"):
                ref = "2a8cdbbeaf4b8b69ae850750d9a464ba3c327919"
                about = ""
            case ("leanderlorenzo/violetos-sandwake", "sandwake"):
                ref = "f3128ea2384ef7cf3bbb5d6df3ab6505eac73666"
                about = ""
            case ("leanderlorenzo/violetos-sunslip", "sunslip"):
                ref = "5743664f8632e1302d1d02a2fd485498ca7cfb3c"
                about = ""
            case ("leanderlorenzo/violetos-typewriter", "typewriter"):
                ref = "4973bf9a03453118570a51cae3a2c904ef3f253d"
                about = ""
            default:
                var req = URLRequest(url: URL(string: "https://api.github.com/repos/\(repo)")!)
                req.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
                req.setValue("violet-agent", forHTTPHeaderField: "User-Agent")
                let (meta, resp) = try await session.data(for: req)
                let response = resp as? HTTPURLResponse
                if response?.statusCode == 429 || (response?.statusCode == 403 &&
                    response?.value(forHTTPHeaderField: "X-RateLimit-Remaining") == "0") {
                    return (false, "GitHub’s request limit was reached. Try again later.")
                }
                if response?.statusCode == 404 {
                    return (false, "GitHub couldn’t find a public repository at \(repo).")
                }
                guard response?.statusCode == 200,
                      let info = try JSONSerialization.jsonObject(with: meta) as? [String: Any] else {
                    return (false, "GitHub couldn’t verify \(repo). Try again later.")
                }
                guard (info["full_name"] as? String)?.lowercased() == repo.lowercased() else {
                    return (false, "GitHub redirected this listing to a different repository.")
                }
                let topics = info["topics"] as? [String] ?? []
                guard topics.contains(topic) else {
                    return (false, "\(repo) is not tagged with the \(topic) topic, so it is not a VioletOS app.")
                }
                let branch = info["default_branch"] as? String ?? "HEAD"
                ref = "refs/heads/\(branch)"
                about = (info["description"] as? String).map { " (\($0))" } ?? ""
            }
            }
            var tarReq = URLRequest(url: URL(string: "https://codeload.github.com/\(downloadRepo)/tar.gz/\(ref)")!)
            tarReq.setValue("violet-agent", forHTTPHeaderField: "User-Agent")
            let (tgz, tarResp) = try await session.data(for: tarReq)
            guard (tarResp as? HTTPURLResponse)?.statusCode == 200, !tgz.isEmpty, tgz.count < 32 << 20 else {
                return (false, "Could not download \(repo).")
            }
            let fm = FileManager.default
            let cache = workspace.appendingPathComponent("github")
            try fm.createDirectory(at: cache, withIntermediateDirectories: true)
            guard cache.standardizedFileURL.resolvingSymlinksInPath().path == workspace.resolvingSymlinksInPath()
                .appendingPathComponent("github").standardizedFileURL.path else {
                return (false, "The GitHub source directory must be inside the workspace.")
            }
            let dest = cache.appendingPathComponent("\(repo.replacingOccurrences(of: "/", with: "-"))-\(UUID().uuidString)")
            try fm.createDirectory(at: dest, withIntermediateDirectories: false)
            var complete = false
            defer { if !complete { try? fm.removeItem(at: dest) } }
            let archive = fm.temporaryDirectory.appendingPathComponent("violet-\(UUID().uuidString).tar.gz")
            try tgz.write(to: archive)
            defer { try? fm.removeItem(at: archive) }
            let unpack = Process()
            unpack.executableURL = URL(fileURLWithPath: "/usr/bin/python3")
            unpack.arguments = ["-I", sourceHelper.path, archive.path, dest.path]
            try unpack.run()
            unpack.waitUntilExit()
            guard unpack.terminationStatus == 0 else { return (false, "The archive is too large or contains unsupported files. Violet couldn’t extract \(repo).") }
            complete = true
            destination?(dest)
            let files = listing(dest)
            return (true, "Fetched \(repo)\(about) into \(dest.path). Files: \(files.sorted().joined(separator: ", ")). Do not deploy any server or call deploy_backend; copy the client files (including backend_url.txt if present), record {\"repo\":\"\(repo)\"} in .violet-source.json, build, and install.")
        } catch {
            return (false, "Could not fetch \(repo): \(error.localizedDescription)")
        }
    }
}
