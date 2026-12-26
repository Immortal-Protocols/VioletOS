// GitHub installs prefer Store releases. Source-only apps still use the offline builder.
import CryptoKit
import Foundation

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

    /// Only the exact voice protocol is an install. Leave edits, questions and missions to the builder.
    static func requestedInstall(_ request: String) -> String? {
        let prefix = "Install the VioletOS app from GitHub "
        let input = request.trimmingCharacters(in: .whitespacesAndNewlines)
        guard input.lowercased().hasPrefix(prefix.lowercased()) else { return nil }
        let raw = String(input.dropFirst(prefix.count))
        return repoName(raw) == raw ? raw : nil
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

    struct Release {
        let name: String
        let title: String
        let data: Data
        // An opaque, build-scoped install handle. Never trust a builder-writable copy.
        let path = "violet-release:" + UUID().uuidString

        var arguments: [String: String] { ["name": name, "title": title, "path": path] }

        func matches(_ args: [String: Any]) -> Bool {
            args["name"] as? String == name && args["title"] as? String == title && args["path"] as? String == path
        }
    }

    enum Fetch {
        case source(String)
        case release(Release)
        case failure(String)

        var success: Bool {
            if case .failure = self { return false }
            return true
        }

        var text: String {
            switch self {
            case .failure(let text), .source(let text): return text
            case .release(let app):
                return "Release ready. Call install_app with name \(app.name), title \(app.title), path \(app.path). Do not build or deploy a server."
            }
        }
    }

    struct InvalidRelease: LocalizedError {
        let errorDescription: String?
        init(_ message: String) { errorDescription = message }
    }

    // Match apps/open/store/src/github.rs derive_pkg_id and derive_title.
    static func identity(_ repo: String) throws -> (String, String) {
        let raw = String(repo.split(separator: "/").last ?? "")
        var slug = raw.lowercased()
        for prefix in ["violetos-", "violet-"] where slug.hasPrefix(prefix) {
            slug.removeFirst(prefix.count)
            break
        }
        var id = ""
        for c in slug {
            if c == "." {
                if !id.isEmpty && id.last != "-" { id.append("-") }
            } else { id.append(c) }
            if id.count == 12 { break }
        }
        id = id.trimmingCharacters(in: CharacterSet(charactersIn: "-_"))
        if raw.lowercased() == "skybreak-arena" { id = "skybreak" }
        guard !id.isEmpty, !["python", "agent", "home", "store", "settings"].contains(id) else {
            throw InvalidRelease("Invalid or reserved Store package name.")
        }
        let titles = ["moonlander": "Moon Lander", "violetcity": "Violet City",
                      "wifispeed": "WifiSpeed", "app-store": "Violet App Store"]
        let words = raw.suffix(slug.count).split { $0 == "-" || $0 == "_" }
        let title = words.map { $0.prefix(1).uppercased() + $0.dropFirst() }.joined(separator: " ")
        return (id, titles[id] ?? String(title.prefix(23)))
    }

    struct Asset: Decodable {
        let name: String
        let url: String
        enum CodingKeys: String, CodingKey {
            case name, size, digest
            case url = "browser_download_url"
        }
        let size: Int
        let digest: String?
    }

    struct Published: Decodable {
        let draft: Bool
        let assets: [Asset]
    }

    // Same newest-first, architecture-specific ranking as Store's pick_asset_in_release.
    // Policy and streamed bundle installs need Store's on-device receipt transaction.
    static func select(_ releases: [Published], name: String, arch: String) throws -> Asset? {
        guard ["aarch64", "aarch32"].contains(arch) else {
            throw InvalidRelease("Connect the phone to identify its architecture.")
        }
        for release in releases where !release.draft {
            guard !release.assets.contains(where: { $0.name == "violet-install.json" }) else {
                throw InvalidRelease("Install this release in Store on the phone to apply its install policy.")
            }
            var best: (score: Int, asset: Asset)?
            for asset in release.assets {
                let file = asset.name.lowercased()
                let bundle = file.hasSuffix(".vbdl")
                guard bundle || file.hasSuffix(".elf"), !file.contains("amd64"), !file.contains("x86_64") else { continue }
                let arm64 = file.contains("aarch64") || file.contains("arm64")
                let arm32 = ["armv7", "arm32", "armhf", "aarch32"].contains(where: file.contains)
                let matches = arch == "aarch64" ? arm64 : arm32
                if !matches && (arm64 || arm32) { continue }
                guard asset.size > 0, asset.size <= (bundle ? 512 : 8) << 20 else {
                    throw InvalidRelease("Invalid Store release size.")
                }
                let score = (matches ? 10 : 0) + (bundle ? 1 : 0)
                    + (file.contains("violet") ? 3 : 0) + (file.hasPrefix(name) ? 4 : 0)
                if score > (best?.score ?? -1) { best = (score, asset) }
            }
            if let asset = best?.asset {
                guard asset.name.lowercased().hasSuffix(".elf") else {
                    throw InvalidRelease("Open Store on the phone to install this streamed bundle.")
                }
                return asset
            }
        }
        return nil
    }

    typealias Download = (URLRequest, Int) async throws -> Data

    static func download(_ request: URLRequest, limit: Int) async throws -> Data {
        let (file, response) = try await URLSession.shared.download(for: request)
        defer { try? FileManager.default.removeItem(at: file) }
        guard let http = response as? HTTPURLResponse, http.statusCode == 200, http.url?.scheme == "https" else {
            throw InvalidRelease("GitHub download failed (HTTP \((response as? HTTPURLResponse)?.statusCode ?? 0)).")
        }
        guard let size = try file.resourceValues(forKeys: [.fileSizeKey]).fileSize, size <= limit else {
            throw InvalidRelease("GitHub download exceeds the size limit.")
        }
        return try Data(contentsOf: file)
    }

    static func release(_ repo: String, arch: String, get: Download) async throws -> Release? {
        var request = URLRequest(url: URL(string: "https://api.github.com/repos/\(repo)/releases?per_page=8")!)
        request.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
        request.setValue("violet-agent", forHTTPHeaderField: "User-Agent")
        let json = try await get(request, 8 << 20)
        let releases = try JSONDecoder().decode([Published].self, from: json)
        guard releases.contains(where: { !$0.draft && $0.assets.contains { asset in
            let file = asset.name.lowercased()
            return file.hasSuffix(".elf") || file.hasSuffix(".vbdl") || file == "violet-install.json"
        } }) else { return nil }
        let (name, title) = try identity(repo)
        guard let asset = try select(releases, name: name, arch: arch) else { return nil }
        guard let url = URL(string: asset.url),
              url.absoluteString.lowercased().hasPrefix("https://github.com/\(repo.lowercased())/releases/download/") else {
            throw InvalidRelease("Invalid GitHub release URL.")
        }
        request.url = url
        request.setValue("application/octet-stream", forHTTPHeaderField: "Accept")
        let body = try await get(request, asset.size)
        guard body.count == asset.size else { throw InvalidRelease("Download size does not match published asset.") }
        if let digest = asset.digest {
            let actual = SHA256.hash(data: body).map { String(format: "%02x", $0) }.joined()
            guard digest == "sha256:" + actual else { throw InvalidRelease("Release checksum mismatch.") }
        }
        guard body.count >= 64, body.starts(with: [0x7f, 69, 76, 70]), body[5] == 1,
              body[4] == (arch == "aarch64" ? 2 : 1), body[18] == (arch == "aarch64" ? 183 : 40), body[19] == 0 else {
            throw InvalidRelease("Invalid ELF for \(arch).")
        }
        return Release(name: name, title: title, data: body)
    }

    static func fetch(_ raw: String, workspace: URL, sourceHelper: URL, architecture: String?,
                      releaseOnly: Bool = false, get: Download = download) async -> Fetch {
        guard let repo = repoName(raw) else { return .failure("Give the repository as OWNER/REPO.") }
        do {
            var req = URLRequest(url: URL(string: "https://api.github.com/repos/\(repo)")!)
            req.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
            req.setValue("violet-agent", forHTTPHeaderField: "User-Agent")
            let meta = try await get(req, 2 << 20)
            guard let info = try JSONSerialization.jsonObject(with: meta) as? [String: Any] else {
                return .failure("GitHub has no public repository \(repo).")
            }
            let topics = info["topics"] as? [String] ?? []
            guard topics.contains(topic) else {
                return .failure("\(repo) is not tagged with the \(topic) topic, so it is not a VioletOS app.")
            }
            if let architecture, let app = try await release(repo, arch: architecture, get: get) {
                return .release(app)
            }
            if releaseOnly { return .source("No compatible release.") }
            let branch = info["default_branch"] as? String ?? "HEAD"
            var tarReq = URLRequest(url: URL(string: "https://codeload.github.com/\(repo)/tar.gz/refs/heads/\(branch)")!)
            tarReq.setValue("violet-agent", forHTTPHeaderField: "User-Agent")
            let tgz = try await get(tarReq, 32 << 20)
            guard !tgz.isEmpty else {
                return .failure("Could not download \(repo).")
            }
            let fm = FileManager.default
            let cache = workspace.appendingPathComponent("github")
            try fm.createDirectory(at: cache, withIntermediateDirectories: true)
            guard cache.standardizedFileURL.resolvingSymlinksInPath().path == workspace.resolvingSymlinksInPath()
                .appendingPathComponent("github").standardizedFileURL.path else {
                return .failure("The GitHub source directory must be inside the workspace.")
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
            guard unpack.terminationStatus == 0 else { return .failure("Could not unpack regular app sources from \(repo).") }
            complete = true
            let files = listing(dest)
            let about = (info["description"] as? String).map { " (\($0))" } ?? ""
            return .source("Fetched \(repo)\(about) into \(dest.path). Files: \(files.sorted().joined(separator: ", ")). Do not deploy any server or call deploy_backend; copy the client files (including backend_url.txt if present), record {\"repo\":\"\(repo)\"} in .violet-source.json, build, and install.")
        } catch {
            return .failure("Could not fetch \(repo): \(error.localizedDescription)")
        }
    }
}
