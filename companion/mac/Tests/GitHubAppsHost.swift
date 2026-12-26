// swiftc VioletAgent/{GitHubApps,AppManifest}.swift Tests/GitHubAppsHost.swift -o /tmp/github-apps
// Run with --flowerpod for the live, clean-workspace test. Default tests use no network.
import CryptoKit
import Foundation

@main
enum GitHubAppsHost {
    static let repo = "JSuttHoops/FlowerPod"

    static func main() async throws {
        let command = "Install the VioletOS app from GitHub " + repo
        precondition(GitHubApps.requestedInstall(command) == repo)
        precondition(GitHubApps.requestedInstall(command + " and edit it") == nil)
        precondition(GitHubApps.requestedInstall("Explain " + command) == nil)
        let fm = FileManager.default
        let dir = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try fm.createDirectory(at: dir, withIntermediateDirectories: false)
        defer { try? fm.removeItem(at: dir) }
        let helper = dir.appendingPathComponent("no-source-helper")
        if CommandLine.arguments.contains("--flowerpod") {
            let result = await GitHubApps.fetch(repo, workspace: dir, sourceHelper: helper, architecture: "aarch64")
            guard case let .release(app) = result else { fatalError(result.text) }
            precondition(app.name == "flowerpod" && app.title == "FlowerPod")
            precondition(AppManifest.needsNetwork(app.data))
            let files = try fm.contentsOfDirectory(atPath: dir.path)
            precondition(files.isEmpty)
            let sha = SHA256.hash(data: app.data).map { String(format: "%02x", $0) }.joined()
            print("Clean workspace: \(app.name) \(app.data.count) bytes, SHA256 \(sha)")
            return
        }

        var elf = Data(repeating: 0, count: 64)
        elf.replaceSubrange(0..<6, with: [0x7f, 69, 76, 70, 2, 1])
        elf[18] = 183
        let digest = "sha256:" + SHA256.hash(data: elf).map { String(format: "%02x", $0) }.joined()
        func asset(_ file: String, size: Int = 64, checksum: String? = nil) -> [String: Any] {
            ["name": file, "size": size, "digest": checksum ?? digest,
             "browser_download_url": "https://github.com/\(repo)/releases/download/v1/\(file)"]
        }
        let arm64 = asset("flowerpod-aarch64.elf")
        let arm32 = asset("flowerpod-armv7.elf")
        func fetch(_ assets: [[String: Any]], body: Data? = nil, tagged: Bool = true) async -> GitHubApps.Fetch {
            await GitHubApps.fetch(repo, workspace: dir, sourceHelper: helper, architecture: "aarch64") { req, _ in
                switch req.url!.lastPathComponent {
                case "FlowerPod": return Data((tagged ? #"{"topics":["violetos"]}"# : #"{"topics":[]}"#).utf8)
                case "releases":
                    return try JSONSerialization.data(withJSONObject: [
                        ["draft": true, "assets": [asset("draft.elf")]],
                        ["draft": false, "assets": assets],
                        ["draft": false, "assets": [asset("older.elf")]]
                    ])
                case "flowerpod-aarch64.elf": return body ?? elf
                default: fatalError("Unexpected download or source fallback")
                }
            }
        }
        guard case let .release(app) = await fetch([arm32, asset("generic.elf"), arm64]) else { fatalError() }
        precondition(app.data == elf && app.name == "flowerpod" && app.title == "FlowerPod")
        precondition(app.matches(["name": app.name, "title": app.title, "path": app.path]))
        precondition(!app.matches(["name": "other", "title": app.title, "path": app.path]))
        precondition(!app.matches(["name": app.name, "title": app.title, "path": "/tmp/app"]))
        for result in [
            await fetch([arm64], tagged: false),
            await fetch([arm64], body: elf.dropLast()),
            await fetch([asset("flowerpod-aarch64.elf", checksum: "sha256:invalid")]),
            await fetch([asset("flowerpod-aarch64.elf", size: 9 << 20)]),
            await fetch([arm64, asset("violet-install.json")]),
            await fetch([asset("flowerpod-aarch64.vbdl")])
        ] {
            guard case .failure = result else { fatalError("Invalid release accepted") }
        }
        elf[18] = 40
        let bad = "sha256:" + SHA256.hash(data: elf).map { String(format: "%02x", $0) }.joined()
        guard case .failure = await fetch([asset("flowerpod-aarch64.elf", checksum: bad)]) else { fatalError() }
        let empty = try GitHubApps.select([], name: app.name, arch: "aarch64")
        precondition(empty == nil)
        let catalog = try JSONDecoder().decode([GitHubApps.Published].self,
            from: JSONSerialization.data(withJSONObject: [["draft": false, "assets": [arm64, arm32]]]))
        let selected = try GitHubApps.select(catalog, name: app.name, arch: "aarch32")
        precondition(selected?.name == "flowerpod-armv7.elf")
        for json in ["[]", "invalid"] {
            let result = await GitHubApps.fetch(repo, workspace: dir, sourceHelper: helper,
                                               architecture: "aarch64", releaseOnly: true) { req, _ in
                switch req.url!.lastPathComponent {
                case "FlowerPod": return Data(#"{"topics":["violetos"]}"#.utf8)
                case "releases": return Data(json.utf8)
                default: fatalError("Unexpected source download")
                }
            }
            if json == "[]" {
                guard case .source = result else { fatalError("Missing source fallback") }
            } else {
                guard case .failure = result else { fatalError("Malformed metadata enabled source fallback") }
            }
        }
        print("GitHub Store release checks passed")
    }
}
