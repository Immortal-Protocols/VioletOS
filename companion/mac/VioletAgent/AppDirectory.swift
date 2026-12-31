// Discover public VioletOS projects, verify their releases, then apply the Mac catalog selection.
import Combine
import CryptoKit
import Foundation

/// Only populated from the signed index, never inferred from a tag or URL.
struct StoreDownload: Equatable, Codable, Sendable {
    let owner, repo: Int64
    let digest, tag: String
    let reviewed: Bool
    var label: String { tag + (reviewed ? " · Reviewed" : " · Not reviewed") }

    func newer(than old: Self) -> Bool {
        func version(_ tag: String) -> [UInt64]? {
            let parts = (tag.hasPrefix("v") ? tag.dropFirst() : tag[...]).split(separator: ".", omittingEmptySubsequences: false)
            guard (1...3).contains(parts.count) else { return nil }
            var numbers = [UInt64](repeating: 0, count: 3)
            for (i, part) in parts.enumerated() {
                guard !part.isEmpty, part.allSatisfy({ $0.isASCII && $0.isNumber }), let n = UInt64(part) else { return nil }
                numbers[i] = n
            }
            return numbers
        }
        guard repo == old.repo, owner == old.owner, digest != old.digest,
              let a = version(old.tag), let b = version(tag) else { return false }
        return a.lexicographicallyPrecedes(b)
    }
}

/// Private Runtime report. A cached phone name or the host CPU cannot tell us
/// which image is currently running inside Preview or on the handset.
struct StoreTarget: Equatable, Sendable {
    let api: UInt32
    let arch: String
    let free: UInt64
    let features: Set<String>

    init?(_ text: String) {
        let fields = text.split(whereSeparator: { $0.isWhitespace })
        guard fields.count >= 3, let api = UInt32(fields[0]), let free = UInt64(fields[2]),
              fields[1] == "aarch64" || fields[1] == "aarch32" else { return nil }
        self.api = api
        self.arch = String(fields[1])
        self.free = free
        features = Set(fields.dropFirst(3).map(String.init))
    }
}

struct StoreRequirements: Codable, Equatable, Sendable {
    let program: String
    let min_api: UInt32
    let requires: [String]
    let staged_bytes: UInt64
}

struct DirectoryRelease: Equatable, Codable, Sendable {
    var name: String
    var url: URL
    var size: Int
    var architecture: String
    // A replacement upload can keep the same URL, tag and byte count.
    var assetID: Int64? = nil
    var modified: String? = nil
    var published: String? = nil
    var store: StoreDownload?
    var followDeveloper: Bool?
    var compatibility: StoreRequirements?
    var policyAPI: UInt32?
    var updatePolicy: String?

    func storageQuery(_ package: String) -> String? {
        let fresh = updatePolicy == "fresh-install-only" ? " fresh-install-only" : ""
        return compatibility.map { "store-fit " + package + " " + String($0.staged_bytes) + fresh }
    }

    func refusal(on device: StoreTarget?, installed: Bool) -> String? {
        guard let info = compatibility else { return "Compatibility unknown. Refresh the catalog." }
        guard let device else { return "Open or update Preview to check compatibility." }
        guard info.staged_bytes > 0, info.staged_bytes <= 512 << 20 else { return "Invalid app size." }
        let level = max(info.min_api, policyAPI ?? 0)
        if level > device.api { return "Needs VioletOS API \(level). This device has \(device.api)." }
        guard info.program == device.arch || info.program == "python" else { return "Needs a \(info.program) device." }
        if updatePolicy == "credential-migration" { return "Use the phone Store for this protected release." }
        if installed && updatePolicy == "fresh-install-only" { return "Fresh installs only. Existing app kept." }
        if let missing = info.requires.first(where: { !device.features.contains($0) }) {
            return "Requires \(missing) support."
        }
        // The companion can provision Python before the ordinary transfer.
        if info.staged_bytes > device.free { return "Free up app storage and try again." }
        return nil
    }
}

/// One app in the directory: shared on GitHub, or one Violet comes with.
struct DirectoryApp: Identifiable, Equatable, Codable, Sendable {
    enum Kind: String, Codable, Sendable { case games, tools, media }

    /// "owner/name" on GitHub; empty for a built-in app
    var repo: String
    /// who made it: the repository's owner
    var owner: String
    /// its name on the phone
    var package: String
    var title: String
    /// one line about it, in its maker's words
    var blurb: String
    var kind: Kind
    /// when its maker last changed it
    var updated: Date?
    var builtIn = false
    /// a built-in app's mark (an SF Symbol)
    var symbol: String?
    var release: DirectoryRelease? = nil
    var repositoryID: Int64? = nil
    var alternative: DirectoryRelease?
    var unavailable: String?
    var releaseLabel: String? { unavailable ?? release?.store?.label }

    func choosing(_ candidate: DirectoryRelease) -> DirectoryApp {
        var choice = self
        choice.release = candidate
        choice.alternative = nil
        return choice
    }

    // Only signed bundle resources are eligible for local installation.
    var bundledGame: URL? {
        guard !builtIn, owner == "Leanderlorenzo", kind == .games else { return nil }
        switch (repo, package) {
        case ("Leanderlorenzo/Dead-West-Violet-OS", "dead-west"), ("Leanderlorenzo/Violet-Apps", "roadkill"):
            return Bundle.main.url(forResource: package, withExtension: "elf", subdirectory: "MacGames")
        default: return nil
        }
    }
    var isMacGame: Bool { repo == "Leanderlorenzo/Violet-Apps" && release == nil && !builtIn && bundledGame == nil }
    var id: String { if repo == "Leanderlorenzo/Violet-Apps" { return "mac-game:" + package }; return builtIn ? "builtin:" + package : repo.lowercased() }
    var maker: String { builtIn ? "Violet" : owner }
    var page: URL? { builtIn ? nil : URL(string: "https://github.com/" + repo) }
}

enum AppDirectory {
    /// Metadata only for a phone Mod. Never add this to the Mac Get or Preview catalog.
    static func phoneStoreMod(package: String) -> DirectoryApp? {
        guard package == "west3d" else { return nil }
        return DirectoryApp(repo: "wonderdawg/violetos-west3d", owner: "wonderdawg", package: package,
                            title: "Dead West 3D", blurb: "", kind: .games, updated: nil)
    }

    // MARK: the phone Store's naming rules

    /// "owner/repo" from that or from its GitHub address; nil for anything else.
    static func normalizeRepo(_ raw: String) -> String? {
        var s = raw.trimmingCharacters(in: .whitespaces)
        var cut = true
        while cut {
            cut = false
            for prefix in ["https://", "http://", "www.github.com/", "github.com/"] where s.lowercased().hasPrefix(prefix) {
                s = String(s.dropFirst(prefix.count))
                cut = true
            }
        }
        s = trim(s, "/")
        if s.hasSuffix(".git") { s = String(s.dropLast(4)) }
        s = trim(s, "/")
        let parts = s.split(separator: "/", omittingEmptySubsequences: false).map(String.init)
        let sound: (String) -> Bool = { p in
            !p.isEmpty && p != "." && p != ".." && p.utf8.allSatisfy { isAlnum($0) || $0 == 0x2d || $0 == 0x2e || $0 == 0x5f }
        }
        guard parts.count == 2, sound(parts[0]), sound(parts[1]) else { return nil }
        return parts[0] + "/" + parts[1]
    }

    /// The publisher scopes repositories to a device; the installed package keeps its original name.
    static func unscopedRepositoryName(_ name: String) -> String {
        guard let separator = name.lastIndex(of: "-") else { return name }
        let prefix = name[..<separator], suffix = name[name.index(after: separator)...]
        guard !prefix.isEmpty, prefix.utf8.count <= 12, (12...64).contains(suffix.utf8.count),
              suffix.utf8.allSatisfy({ (48...57).contains($0) || (97...102).contains($0) || (65...70).contains($0) }) else { return name }
        return String(prefix)
    }

    /// The app's name on the phone: 1 to 12 of a-z, 0-9, - and _, never one the system keeps.
    static func derivePackage(fullName: String, repoName: String) -> String? {
        let repo = unscopedRepositoryName(repoName).lowercased()
        let byFullName = ["leanderlorenzo/dead-west-violet-os": "dead-west",
                          "leanderlorenzo/violetos-mulholland-drive": "mulholland",
                          "ladybirdbrowser/ladybird": "ladybird", "nskpaun/skybreak-arena": "skybreak", "nskpaun/violet-app-store": "violet-repos"]
        let byRepo = [
            "skybreak-arena": "skybreak", "violetos-moonlander": "moonlander", "violetos-hypernova": "hypernova",
            "violetos-orbit": "orbit", "violetos-stack": "stack", "violetos-bastion": "bastion",
            "violetos-violetcity": "violetcity", "violetos-obskura": "obskura", "violetos-meld": "meld",
            "violetos-afterglow": "afterglow", "violetos-kino": "kino", "violetos-locomo": "locomo",
            "violet-app-store": "app-store",
        ]
        if let known = byFullName[fullName.lowercased()] ?? byRepo[repo] { return known }
        var rest = Substring(repo)
        if rest.hasPrefix("violetos-") { rest = rest.dropFirst(9) } else if rest.hasPrefix("violet-") { rest = rest.dropFirst(7) }
        var slug = ""
        for b in rest.utf8 {
            if (0x61...0x7a).contains(b) || (0x30...0x39).contains(b) || b == 0x2d || b == 0x5f {
                slug.append(Character(UnicodeScalar(b)))
            } else if b == 0x2e || b == 0x20, !slug.hasSuffix("-"), !slug.isEmpty {
                slug.append("-")
            }
            if slug.utf8.count == 12 { break }
        }
        let trimmed = slug.trimmingCharacters(in: CharacterSet(charactersIn: "-_"))
        guard !trimmed.isEmpty, trimmed.utf8.count <= 12, !["python", "agent", "home", "store", "settings"].contains(trimmed) else { return nil }
        return trimmed
    }

    static func deriveTitle(repoName: String, package: String) -> String {
        switch package {
        case "moonlander": return "Moon Lander"
        case "violetcity": return "Violet City"
        case "wifispeed": return "WifiSpeed"
        case "app-store", "violet-repos": return "Violet App Store"
        case "pixelstudio": return "Pixel Studio"
        default: break
        }
        var rest = Substring(unscopedRepositoryName(repoName))
        for prefix in ["violetos-", "violetOS-", "violet-"] where rest.hasPrefix(prefix) {
            rest = rest.dropFirst(prefix.count)
            break
        }
        let words = rest.split(whereSeparator: { $0 == "-" || $0 == "_" }).map { $0.prefix(1).uppercased() + $0.dropFirst() }
        let joined = words.isEmpty ? package : words.joined(separator: " ")
        let clean = String(String.UnicodeScalarView(joined.unicodeScalars.filter { !CharacterSet.controlCharacters.contains($0) }))
            .trimmingCharacters(in: .whitespaces)
        return String((clean.isEmpty ? package : clean).prefix(23))
    }

    static func classify(repoName: String, package: String, blurb: String, topics: [String]) -> DirectoryApp.Kind {
        let hay = [repoName, package, blurb, topics.joined(separator: " ")].joined(separator: " ").lowercased()
        let games = ["hypernova", "moonlander", "skybreak", "violetcity", "orbit", "stack", "bastion", "meld", "chess",
                     "arena", "shooter", "arcade", "game", "lander", "puzzle", "marble", "race", "circuit"]
        if games.contains(where: { hay.contains($0) }) { return .games }
        let media = ["afterglow", "kino", "locomo", "obskura", "camera", "video", "cinema", "movie", "music", "audio",
                     "player", "hls", "stream", "photo", "sketch", "paint", "draw"]
        if media.contains(where: { hay.contains($0) }) { return .media }
        return .tools
    }

    struct Malformed: LocalizedError {
        var errorDescription: String? { "The app catalog could not be read." }
    }

    /// Repository metadata from the bundled catalog or local preview. A repository whose names disagree, or that has no
    /// valid name on the phone, is left out, as the phone's Store leaves it out.
    static func parseSearch(_ data: Data) throws -> [DirectoryApp] {
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let items = root["items"] as? [Any] else { throw Malformed() }
        let dates = ISO8601DateFormatter()
        var seen = Set<String>()
        var out: [DirectoryApp] = []
        for case let item as [String: Any] in items {
            guard let full = item["full_name"] as? String, normalizeRepo(full) == full else { continue }
            let parts = full.split(separator: "/").map(String.init)
            let owner = parts[0], name = parts[1]
            if let field = item["name"] {
                guard let s = field as? String, s.lowercased() == name.lowercased() else { continue }
            }
            if let field = item["owner"] {
                guard let login = (field as? [String: Any])?["login"] as? String, login.lowercased() == owner.lowercased() else { continue }
            }
            guard let app = listing(owner: owner, name: name, id: item["id"] as? Int64,
                                    description: item["description"] as? String,
                                    topics: (item["topics"] as? [Any] ?? []).compactMap { $0 as? String },
                                    pushed: item["pushed_at"] as? String, dates: dates) else { continue }
            if seen.insert(app.id).inserted { out.append(app) }
        }
        return out
    }

    static func listing(owner: String, name: String, id: Int64?, description: String?,
                        topics: [String], pushed: String?, dates: ISO8601DateFormatter) -> DirectoryApp? {
        let full = owner + "/" + name
        guard normalizeRepo(full) == full, let package = derivePackage(fullName: full, repoName: name) else { return nil }
        let blurb = (description ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        return DirectoryApp(repo: full, owner: owner, package: package,
                            title: deriveTitle(repoName: name, package: package), blurb: blurb,
                            kind: classify(repoName: name, package: package, blurb: blurb, topics: topics),
                            updated: pushed.flatMap { dates.date(from: $0) }, repositoryID: id)
    }

    static func packages(for base: DirectoryApp) -> [String] {
        base.repo == "Leanderlorenzo/Violet-Apps" ? ["madmax", "roadkill"] : [base.package]
    }

    /// Published native AArch64 executables and standalone Violet Python programs are installable.
    static func releaseAsset(_ data: Data, for app: DirectoryApp, forInstalledMod: Bool = false) throws -> DirectoryRelease? {
        guard let releases = try JSONSerialization.jsonObject(with: data) as? [[String: Any]] else { throw Malformed() }
        for release in releases.sorted(by: { ($0["published_at"] as? String ?? "") > ($1["published_at"] as? String ?? "") }) {
            guard release["draft"] as? Bool == false, release["prerelease"] as? Bool == false,
                  release["published_at"] as? String != nil,
                  let assets = release["assets"] as? [[String: Any]] else { continue }
            for asset in assets {
                guard let name = asset["name"] as? String, let rawURL = asset["browser_download_url"] as? String,
                      let size = asset["size"] as? Int, size > 0,
                      let url = URL(string: rawURL), url.scheme == "https", url.host == "github.com",
                      url.user == nil, url.password == nil, url.query == nil, url.fragment == nil,
                      url.path.hasPrefix("/" + app.repo + "/releases/download/") else { continue }
                let selected = DirectoryRelease(name: name, url: url, size: size, architecture: name.lowercased().hasSuffix(".py") ? "python" : "aarch64",
                    assetID: asset["id"] as? Int64, modified: asset["updated_at"] as? String,
                    published: release["published_at"] as? String)
                if isCompatibleRelease(selected, repo: app.repo, package: app.package, forInstalledMod: forInstalledMod) { return selected }
            }
        }
        return nil
    }

    static func isCompatibleRelease(_ release: DirectoryRelease, repo: String, package: String, forInstalledMod: Bool = false) -> Bool {
        let url = release.url
        guard ["aarch64", "python"].contains(release.architecture), release.size > 0,
              normalizeRepo(repo) == repo, url.scheme == "https", url.host == "github.com",
              url.user == nil, url.password == nil, url.query == nil, url.fragment == nil,
              url.lastPathComponent == release.name,
              url.path.hasPrefix("/" + repo + "/releases/download/") else { return false }
        // These v2 apps stream from a companion Mac. Keep Preview on the standalone builds.
        switch repo.lowercased() {
        case "leanderlorenzo/violetos-mulholland-drive":
            // The truncated mulholland-d package is a streaming client. Reserve
            // the gallery slot for the standalone build, independent of tag.
            guard package == "mulholland", release.name == "mulholland-aarch64.elf",
                  url.lastPathComponent == release.name else { return false }
        case "leanderlorenzo/violetos-synth", "leanderlorenzo/violetos-scanner":
            guard url.path != "/\(repo)/releases/download/v2.0.0/\(package)-aarch64.elf",
                  release.name == package + "-aarch64.elf", url.lastPathComponent == release.name else { return false }
        default: break
        }
        let lower = release.name.lowercased()
        if release.architecture == "python" {
            return lower == package.lowercased() + "-violet.py" && release.size <= 8 * 1024 * 1024
        }
        if forInstalledMod, [package + ".vbdl", package + "-aarch64.vbdl"].contains(lower) {
            return release.architecture == "aarch64"
        }
        guard lower.hasSuffix(".elf") else { return false }
        let stem = String(lower.dropLast(4))
        let tokens = stem.split(whereSeparator: { $0 == "-" || $0 == "." || $0 == "_" }).map(String.init)
        return (stem.hasPrefix(package.lowercased() + "-") || stem.hasPrefix(package.lowercased() + "."))
            && (tokens.contains("aarch64") || tokens.contains("arm64"))
            && !tokens.contains(where: { ["armv7", "arm32", "armhf", "aarch32", "x86", "amd64", "emu", "debug", "simulator"].contains($0) })
            && !lower.contains("x86_64") && !lower.contains("emu-fast")
    }

    // MARK: what the page shows

    /// The shared apps that are not ones Violet comes with, split by whether they are games: games have their
    /// own page and never stand on the Apps page.
    private static func shared(_ shared: [DirectoryApp], builtIn: [DirectoryApp], games: Bool) -> [DirectoryApp] {
        let own = Set(builtIn.map(\.package))
        return shared.filter { !own.contains($0.package) && ($0.kind == .games) == games }
    }

    /// Prefer pictures within the highest available review tier.
    /// It stays there whatever kind is shown, so the page below it never jumps.
    static func featured(shared: [DirectoryApp], builtIn: [DirectoryApp], games: Bool = false, rank: DirectoryRank? = nil, pictured: (DirectoryApp) -> Bool) -> DirectoryApp? {
        let apps = Self.shared(shared, builtIn: builtIn, games: games)
        let now = Date()
        let reviewed = apps.filter { rank?.includes($0, now: now) == true }
        let pool = reviewed.isEmpty ? apps : reviewed
        return pool.first(where: pictured) ?? pool.first
    }

    /// Within each tier, shared apps in directory order, then built-ins, without
    /// the featured app, and without games. A shared app that Violet already comes with is shown once, as built in.
    static func listing(shared: [DirectoryApp], builtIn: [DirectoryApp],
                        featured: DirectoryApp? = nil, rank: DirectoryRank? = nil) -> [DirectoryApp] {
        let apps = Self.shared(shared, builtIn: builtIn, games: false)
            .filter { $0.id != featured?.id } + builtIn.filter { $0.kind != .games }
        return rank?.ordered(apps) ?? apps
    }

    /// Exclude the featured game and keep pictured games first within each tier.
    static func games(shared: [DirectoryApp], builtIn: [DirectoryApp], featured: DirectoryApp? = nil,
                      rank: DirectoryRank? = nil, pictured: (DirectoryApp) -> Bool) -> [DirectoryApp] {
        let all = Self.shared(shared, builtIn: builtIn, games: true).filter { $0.id != featured?.id } + builtIn.filter { $0.kind == .games }
        let wall = all.filter(pictured) + all.filter { !pictured($0) }
        return rank?.ordered(wall) ?? wall
    }

    /// A game's kind in a word or two, from what its maker says of it: "Puzzle", "Tower defence".
    static func genre(for app: DirectoryApp) -> String {
        let hay = [app.repo, app.package, app.blurb].joined(separator: " ").lowercased()
        let genres: [(String, [String])] = [
            ("Tower defence", ["tower defense", "tower defence"]), ("City builder", ["city builder", "violetcity"]),
            ("Shooter", ["shooter", "bullet-hell", "bullet hell", "arena"]), ("Puzzle", ["puzzle", "merge"]),
            ("Racing", ["racing", "race", "marble"]), ("Board game", ["chess", "board"]),
            ("Lander", ["lander", "lunar", "descent"]), ("Golf", ["golf"]), ("Stacking", ["stack"]),
        ]
        if let found = genres.first(where: { $0.1.contains(where: { hay.contains($0) }) }) { return found.0 }
        return app.builtIn ? "Built in" : "Arcade"
    }

    /// The one line under an app's name on the page: what its maker says of it, else its kind.
    static func line(for app: DirectoryApp) -> String {
        if app.builtIn { return "Built in" }
        // every app here is for VioletOS: the page does not say so on each one
        var words = app.blurb.trimmingCharacters(in: .whitespaces)
        if words.hasSuffix(".") && !words.dropLast().contains(".") { words.removeLast() }
        for tail in [" for VioletOS", " for Violet"] where words.lowercased().hasSuffix(tail.lowercased()) {
            words.removeLast(tail.count)
        }
        return words.isEmpty ? kindName(app.kind) : words
    }

    static func kindName(_ kind: DirectoryApp.Kind) -> String {
        kind == .games ? "Games" : kind == .media ? "Media" : "Tools"
    }

    /// "Tools · Updated December 12"
    static func detail(for app: DirectoryApp, now: Date = Date(), calendar: Calendar = .current) -> String {
        let kind = kindName(app.kind)
        guard let updated = app.updated else { return kind }
        let f = DateFormatter()
        f.calendar = calendar
        f.timeZone = calendar.timeZone
        f.locale = Locale(identifier: "en_US_POSIX")
        f.dateFormat = calendar.isDate(updated, equalTo: now, toGranularity: .year) ? "MMMM d" : "MMMM d, yyyy"
        return kind + " · Updated " + f.string(from: updated)
    }

    private static func isAlnum(_ b: UInt8) -> Bool {
        (0x30...0x39).contains(b) || (0x41...0x5a).contains(b) || (0x61...0x7a).contains(b)
    }

    private static func trim(_ s: String, _ c: Character) -> String {
        var sub = Substring(s)
        while sub.first == c { sub = sub.dropFirst() }
        while sub.last == c { sub = sub.dropLast() }
        return String(sub)
    }
}

/// The bundled list is the default. A local review file can override it without changing the shared cache.
struct DirectorySelection: Codable {
    struct Entry: Codable {
        var title: String; var package: String; var kind: DirectoryApp.Kind
        var owner: String? = nil
        var artwork: String? = nil
        var repository: String? = nil
        func matches(_ app: DirectoryApp) -> Bool {
            if let repository, repository.lowercased() != app.repo.lowercased() { return false }
            if let owner {
                return !app.builtIn && owner.lowercased() == app.owner.lowercased()
                    && package == app.package
            }
            return DirectorySelection.key(app.package) == DirectorySelection.key(package)
                || DirectorySelection.key(app.title) == DirectorySelection.key(title)
        }
    }
    var entries: [Entry]
    var builtIns: [Entry]? = nil
    static let systemPackages: Set<String> = ["home", "agent", "myviolet", "music", "recorder", "compass", "calculator", "notes", "maps", "health", "chess", "arcade", "ladybird", "pixels", "store", "missions", "settings"]
    func applyBuiltIns(_ defaults: [DirectoryApp]) -> [DirectoryApp] {
        guard let builtIns else { return defaults }
        return builtIns.compactMap { entry in
            guard var app = defaults.first(where: { $0.package == entry.package }) else { return nil }
            app.title = entry.title
            app.kind = entry.kind
            return app
        }
    }
    static func key(_ value: String) -> String { value.lowercased().replacingOccurrences(of: "&", with: "and").filter { $0.isLetter || $0.isNumber } }
    func apply(_ apps: [DirectoryApp]) -> [DirectoryApp] {
        let featured: [DirectoryApp] = entries.compactMap { entry in
            if builtIns != nil && Self.systemPackages.contains(entry.package) { return nil }
            if entry.owner == "Leanderlorenzo", entry.kind == .games,
               ["madmax", "roadkill"].contains(entry.package) {
                let repo = "Leanderlorenzo/Violet-Apps"
                if let native = apps.first(where: { entry.matches($0) && $0.release != nil }) {
                    var result = native
                    result.title = entry.title
                    result.kind = entry.kind
                    return result
                }
                if entry.package == "roadkill" {
                    let game = DirectoryApp(repo: repo, owner: "Leanderlorenzo", package: entry.package, title: entry.title,
                        blurb: "Standalone Preview edition. Audio is still in development.", kind: .games, updated: nil)
                    if game.bundledGame != nil { return game }
                }
            }
            guard var app = apps.first(where: {
                entry.matches($0)
            }), app.release != nil,
                  builtIns == nil || !Self.systemPackages.contains(app.package) else { return nil }
            app.title = entry.title
            app.kind = entry.kind
            return app
        }
        // Keep curated names, order and Mac editions. Reserve their package
        // identities so another publisher cannot claim an existing tile.
        let reserved = Set(entries.map(\.package) + featured.map(\.package))
        return featured + apps.filter { app in
            guard let release = app.release, !reserved.contains(app.package) else { return false }
            return AppDirectory.isCompatibleRelease(release, repo: app.repo, package: app.package)
                && (builtIns == nil || !Self.systemPackages.contains(app.package))
        }
    }
    static func load(beside cache: URL?, bundled: URL? = Bundle.main.url(forResource: "catalog-selection", withExtension: "json")) -> DirectorySelection? {
        let local = cache?.deletingLastPathComponent().appendingPathComponent("catalog-selection.json")
        for url in [local, bundled].compactMap({ $0 }) {
            if let data = try? Data(contentsOf: url),
               let selection = try? JSONDecoder().decode(Self.self, from: data) {
                return selection
            }
        }
        return nil
    }
}

/// Legacy bundle reader and bounded, unauthenticated transport for Pages.
enum HostedDirectory {
    static let endpoint = URL(string: "https://immortal-protocols.github.io/VioletOS/store-index.json")!
    static let maximumBytes = 4 * 1024 * 1024
    struct Snapshot { let generatedAt: Date; let apps: [DirectoryApp] }

    static func parse(_ data: Data, now: Date = Date(), allowOld: Bool = false, forInstalledMod: Bool = false) throws -> Snapshot {
        guard data.count <= maximumBytes,
              let root = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              root["version"] as? Int == 1,
              let stamp = root["generatedAt"] as? String,
              let items = root["items"] as? [[String: Any]], items.count <= 1000 else { throw AppDirectory.Malformed() }
        let dates = ISO8601DateFormatter()
        dates.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        let generated = dates.date(from: stamp) ?? ISO8601DateFormatter().date(from: stamp)
        guard let generated, generated.timeIntervalSince(now) <= 300,
              allowOld || now.timeIntervalSince(generated) <= 86400 else { throw AppDirectory.Malformed() }
        var eligible: [DirectoryApp] = []
        var seen = Set<String>()
        for item in items {
            guard let isPrivate = item["private"] as? Bool,
                  let topics = item["topics"] as? [String],
                  let rawRepo = item["full_name"] as? String,
                  let releases = item["releases"] as? [[String: Any]] else { throw AppDirectory.Malformed() }
            guard !isPrivate, topics.contains("violetos"),
                  AppDirectory.normalizeRepo(rawRepo) == rawRepo else { continue }
            let repoData = try JSONSerialization.data(withJSONObject: ["items": [item]])
            guard let base = try AppDirectory.parseSearch(repoData).first else { continue }
            let data = try JSONSerialization.data(withJSONObject: releases)
            // Shared collections publish a separate native asset for each package.
            for package in AppDirectory.packages(for: base) {
                var app = base
                app.package = package
                guard seen.insert(app.id).inserted else { continue }
                app.release = try AppDirectory.releaseAsset(data, for: app, forInstalledMod: forInstalledMod)
                if app.release != nil { eligible.append(app) }
            }
        }
        return Snapshot(generatedAt: generated, apps: eligible)
    }

    final class Transport: NSObject, URLSessionTaskDelegate {
        func urlSession(_ session: URLSession, task: URLSessionTask,
                        willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest,
                        completionHandler: @escaping (URLRequest?) -> Void) { completionHandler(nil) }
    }

    static func request(_ url: URL, limit: Int, session: URLSession, etag: String? = nil) async throws -> (Data, String?)? {
        var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 20)
        request.setValue(etag, forHTTPHeaderField: "If-None-Match")
        let (bytes, response) = try await session.bytes(for: request)
        guard let http = response as? HTTPURLResponse else { throw AppDirectory.Malformed() }
        if http.statusCode == 304 && etag != nil { return nil }
        guard http.statusCode == 200, response.expectedContentLength <= limit else { throw AppDirectory.Malformed() }
        var data = Data()
        for try await byte in bytes {
            guard data.count < limit else { throw AppDirectory.Malformed() }
            data.append(byte)
        }
        return (data, http.value(forHTTPHeaderField: "ETag"))
    }
}

/// The same signed bytes supply the gallery, download identity and offline review decisions.
struct DirectoryRank {
    struct Snapshot: Codable, Sendable {
        let body: Data
        let signature: Data
        var etag: String?

        static func request(previous: Self?, session suppliedSession: URLSession? = nil) async throws -> Self {
            let url = HostedDirectory.endpoint
            let session = suppliedSession ?? URLSession(configuration: .ephemeral, delegate: HostedDirectory.Transport(), delegateQueue: nil)
            defer { session.invalidateAndCancel() }
            guard let (body, etag) = try await HostedDirectory.request(url, limit: 2 << 20, session: session, etag: previous?.etag) else {
                guard let previous else { throw AppDirectory.Malformed() }
                return previous
            }
            guard let (signature, _) = try await HostedDirectory.request(url.appendingPathExtension("sig"), limit: 64, session: session)
            else { throw AppDirectory.Malformed() }
            return Self(body: body, signature: signature, etag: etag)
        }
    }

    struct Keys {
        let index: Curve25519.Signing.PublicKey
        let verdict: P256.Signing.PublicKey

        static func bundled() throws -> Self {
            func read(_ name: String) throws -> Data {
                guard let url = Bundle.main.url(forResource: name, withExtension: "pub") else { throw AppDirectory.Malformed() }
                return try hex(String(contentsOf: url, encoding: .utf8).trimmingCharacters(in: .whitespacesAndNewlines))
            }
            return try Self(index: .init(rawRepresentation: read("index")), verdict: .init(x963Representation: read("verdict")))
        }
    }

    private static func hex(_ value: String) throws -> Data {
        let bytes = Array(value.utf8)
        guard bytes.count.isMultiple(of: 2) else { throw AppDirectory.Malformed() }
        var data = Data()
        for i in stride(from: 0, to: bytes.count, by: 2) {
            guard let byte = UInt8(String(decoding: bytes[i...i+1], as: UTF8.self), radix: 16) else { throw AppDirectory.Malformed() }
            data.append(byte)
        }
        return data
    }

    private struct Index: Decodable {
        struct App: Decodable {
            struct Release: Decodable {
                let asset_id: Int64?
                let tag, published_at, updated_at: String?
                let compatibility: StoreRequirements?
                let policy_api: UInt32?
                let update_policy: String?
                let asset, url, sha256: String
                let size: Int
            }
            let repo_id: Int64
            let owner_id: Int64?
            let owner, repo: String
            let name: String?
            let description, pushed_at, language, title: String?
            let stars: Int?
            let topics: [String]?
            let releases: [Release]
            let mac_releases: [Release]?
        }
        struct Verdicts: Decodable { let body, signature: String }
        let sequence: UInt64
        let schema_version, generated_at, expires: Int
        let apps: [App]
        let verdicts: Verdicts
        let delegated: Delegated?
        struct Delegated: Decodable {
            struct Approval: Decodable {
                let repo_id: UInt64
                let sha256: String
            }
            let key, certificate, signature: String
            let reviews: [Approval]
        }
    }

    private static func grants(_ value: Index.Delegated?, decisions: Data, keys: Keys) throws -> Set<Data> {
        guard let value else { return [] }
        let key = try Curve25519.Signing.PublicKey(rawRepresentation: hex(value.key))
        let parent = Data(SHA256.hash(data: decisions))
        let cert = try P256.Signing.ECDSASignature(derRepresentation: hex(value.certificate))
        guard key.rawRepresentation != keys.index.rawRepresentation,
              (1...512).contains(value.reviews.count),
              keys.verdict.isValidSignature(cert, for: Data("VDA1".utf8) + parent + key.rawRepresentation)
        else { throw AppDirectory.Malformed() }
        var records = Set<Data>()
        for review in value.reviews {
            let hash = try hex(review.sha256)
            let repo = withUnsafeBytes(of: review.repo_id.littleEndian) { Data($0) }
            guard review.repo_id > 0, review.repo_id < (1 << 53), hash.count == 32,
                  hash != Data(count: 32), records.insert(repo + hash).inserted else { throw AppDirectory.Malformed() }
        }
        var payload = Data("VRA1".utf8) + parent
        for row in records.sorted(by: { $0.lexicographicallyPrecedes($1) }) { payload.append(row) }
        guard key.isValidSignature(try hex(value.signature), for: payload) else { throw AppDirectory.Malformed() }
        return records
    }

    private struct Offer: Hashable {
        let repo, asset: Int64
        let name, url: String
        let size: Int
    }
    private let sequence, verdictSequence: UInt64
    private let start, end: Date
    private let decisions: Data
    private let revoked: Set<Data>
    private let delegated: Set<Data>
    private var offers = Set<Offer>()
    private var indexed = [Int64: [DirectoryRelease]]()
    private var blocked = Set<Int64>()
    private var projects = [Index.App]()
    private var reviewed = Set<Data>()
    private var packages = [Int64: String]()
    private(set) var apps = [DirectoryApp]()
    private(set) var mods = [DirectoryApp]()

    init(_ snapshot: Snapshot, keys: Keys) throws {
        guard snapshot.body.count <= 2 << 20, keys.index.isValidSignature(snapshot.signature, for: snapshot.body)
        else { throw AppDirectory.Malformed() }
        let doc = try JSONDecoder().decode(Index.self, from: snapshot.body)
        sequence = doc.sequence
        start = Date(timeIntervalSince1970: Double(doc.generated_at))
        end = Date(timeIntervalSince1970: Double(doc.expires))
        let sig = try P256.Signing.ECDSASignature(derRepresentation: Self.hex(doc.verdicts.signature))
        decisions = try Self.hex(doc.verdicts.body)
        guard doc.schema_version == 1, sequence > 0, end > start, end.timeIntervalSince(start) <= 48 * 3600,
              keys.verdict.isValidSignature(sig, for: decisions),
              decisions.count >= 16, decisions.prefix(4) == Data("VVT1".utf8) else { throw AppDirectory.Malformed() }

        // VVT1 groups 40-byte (little-endian repository, digest) rows by decision.
        verdictSequence = decisions.withUnsafeBytes { UInt64(littleEndian: $0.loadUnaligned(fromByteOffset: 4, as: UInt64.self)) }
        let count = Int(decisions[12]) + 256 * Int(decisions[13])
        let total = count + Int(decisions[14]) + 256 * Int(decisions[15])
        guard verdictSequence > 0, total <= 512, decisions.count == 16 + total * 40 else { throw AppDirectory.Malformed() }
        let rows = stride(from: 16, to: decisions.count, by: 40).map { [decisions] i in decisions.subdata(in: i..<i+40) }
        for (i, row) in rows.enumerated() {
            let repo = row.prefix(8) != Data(count: 8)
            let hash = row.suffix(32) != Data(count: 32)
            guard i < count ? (repo && hash) : (repo != hash) else { throw AppDirectory.Malformed() }
        }
        delegated = try Self.grants(doc.delegated, decisions: decisions, keys: keys)
        reviewed = Set(rows.prefix(count)).union(delegated)
        revoked = Set(rows.dropFirst(count))
        let dates = ISO8601DateFormatter()
        var ids = Set<Int64>(), names = Set<String>()
        for app in doc.apps {
            let full = app.owner + "/" + app.repo
            guard app.repo_id > 0, ids.insert(app.repo_id).inserted, names.insert(full.lowercased()).inserted,
                  AppDirectory.normalizeRepo(full) == full else { throw AppDirectory.Malformed() }
            let repo = withUnsafeBytes(of: app.repo_id.littleEndian) { Data($0) }
            if revoked.contains(repo + Data(count: 32)) {
                blocked.insert(app.repo_id)
                continue
            }
            packages[app.repo_id] = app.name
            indexed[app.repo_id] = []
            // Old signed caches lack mac_releases. Never infer ordering from which array held a release.
            let releases = (app.releases + (app.mac_releases ?? [])).sorted { ($0.published_at ?? "") > ($1.published_at ?? "") }
            var searchable = releases.isEmpty
            for r in releases {
                let hash = try Self.hex(r.sha256)
                guard hash.count == 32, !revoked.contains(Data(count: 8) + hash) else { continue }
                searchable = true
                guard let asset = r.asset_id, asset > 0, r.size > 0, r.size <= (r.asset.hasSuffix(".vbdl") ? 512 : 32) << 20 else { continue }
                let passed = reviewed.contains(repo + hash)
                if passed {
                    offers.insert(Offer(repo: app.repo_id, asset: asset, name: r.asset, url: r.url, size: r.size))
                }
                guard let owner = app.owner_id, owner > 0, let tag = r.tag, let url = URL(string: r.url) else { continue }
                let proof = StoreDownload(owner: owner, repo: app.repo_id, digest: r.sha256, tag: tag, reviewed: passed)
                indexed[app.repo_id, default: []].append(DirectoryRelease(name: r.asset, url: url, size: r.size,
                    architecture: r.asset.lowercased().hasSuffix(".py") ? "python" : "aarch64",
                    assetID: asset, modified: r.updated_at, published: r.published_at, store: proof,
                    compatibility: r.compatibility, policyAPI: r.policy_api, updatePolicy: r.update_policy))
            }
            if searchable { projects.append(app) }
            guard let base = AppDirectory.listing(owner: app.owner, name: app.repo, id: app.repo_id,
                                                  description: app.description, topics: app.topics ?? [],
                                                  pushed: app.pushed_at, dates: dates) else { continue }
            for package in AppDirectory.packages(for: base) {
                var entry = base
                entry.package = package
                let candidates = indexed[app.repo_id] ?? []
                if let release = candidates.first(where: { AppDirectory.isCompatibleRelease($0, repo: full, package: package) }) {
                    entry.release = release
                    apps.append(entry)
                } else if let bundle = candidates.first(where: {
                    $0.url.pathExtension == "vbdl" && AppDirectory.isCompatibleRelease($0, repo: full, package: package, forInstalledMod: true)
                }) {
                    entry.release = bundle
                    mods.append(entry)
                }
            }
        }
    }

    /// Public project discovery includes source-only repositories. It never selects a download.
    func search(_ query: String, now: Date = Date()) -> [[String: Any]]? {
        guard now >= start.addingTimeInterval(-300), now < end else { return nil }
        let terms = query.lowercased().split(whereSeparator: \.isWhitespace).map(String.init)
        return projects.filter { app in
            let fields = [app.owner + "/" + app.repo, app.name, app.title, app.description, app.language]
            let text = (fields.compactMap { $0 } + (app.topics ?? [])).joined(separator: " ").lowercased()
            return terms.allSatisfy { text.contains($0) }
        }.sorted { ($0.stars ?? 0) > ($1.stars ?? 0) }.prefix(10).map { app in
            ["repo": app.owner + "/" + app.repo, "description": app.description ?? "",
             "stars": app.stars ?? 0, "language": app.language ?? ""]
        }
    }

    func selected(using selection: DirectorySelection?) -> [DirectoryApp] {
        let selected = selection?.apply(apps) ?? apps
        // Curation already reserves its package names. If several other repositories would
        // overwrite the same Preview package, only its signed namesake may occupy that slot.
        let byPackage = Dictionary(grouping: selected, by: \.package)
        return selected.filter { app in
            guard let release = app.release else { return true }
            guard let proof = release.store else { return false }
            return byPackage[app.package]?.count == 1 || packages[proof.repo] == app.package
        }
    }

    func accepts(after old: Self?, now: Date) -> Bool {
        guard now >= start.addingTimeInterval(-300), now < end else { return false }
        guard let old else { return true }
        return sequence > old.sequence && revoked.isSuperset(of: old.revoked)
            && (verdictSequence > old.verdictSequence ||
                (decisions == old.decisions && delegated.isSuperset(of: old.delegated)))
    }

    func includes(_ app: DirectoryApp, now: Date = Date()) -> Bool {
        guard now >= start.addingTimeInterval(-300), now < end, !app.builtIn, app.unavailable == nil, let repo = app.repositoryID,
              let r = app.release, let asset = r.assetID else { return false }
        return offers.contains(Offer(repo: repo, asset: asset, name: r.name, url: r.url.absoluteString, size: r.size))
    }

    func installedLabel(_ install: StoreDownload, now: Date = Date()) -> String {
        let repo = withUnsafeBytes(of: install.repo.littleEndian) { Data($0) }
        guard let hash = try? Self.hex(install.digest) else { return "Review status unavailable" }
        if revoked.contains(repo + Data(count: 32)) || revoked.contains(Data(count: 8) + hash) {
            return install.tag + " · Revoked"
        }
        guard now >= start.addingTimeInterval(-300), now < end else { return install.tag + " · Review status unavailable" }
        return install.tag + (reviewed.contains(repo + hash) ? " · Reviewed" : " · Not reviewed")
    }

    // Check each distinct package and allocation size once per inventory.
    func storageQueries(for apps: [DirectoryApp], target: StoreTarget, installed: Set<String>) -> Set<String> {
        var queries = Set<String>()
        for app in apps where !app.builtIn {
            guard let repo = app.repositoryID, let rows = indexed[repo] else { continue }
            for row in rows where AppDirectory.isCompatibleRelease(row, repo: app.repo, package: app.package) {
                if row.refusal(on: target, installed: installed.contains(app.package)) == nil,
                   let query = row.storageQuery(app.package) { queries.insert(query) }
            }
        }
        return queries
    }

    func listing(_ base: DirectoryApp, target: StoreTarget?, installed: Bool = false,
                 storage: [String: String], now: Date = Date()) -> DirectoryApp {
        guard let current = base.release, !base.builtIn else { return base }
        var app = base
        guard let repo = base.repositoryID, let rows = indexed[repo] else {
            app.unavailable = base.repositoryID.map { blocked.contains($0) } == true ? "Revoked" : "Compatibility unknown. Refresh the catalog."
            return app
        }
        guard now >= start.addingTimeInterval(-300), now < end else {
            app.unavailable = "Catalog expired. Refresh to install."
            return app
        }
        let formats = rows.filter { AppDirectory.isCompatibleRelease($0, repo: base.repo, package: base.package) }
        func refusal(_ row: DirectoryRelease) -> String? {
            if let why = row.refusal(on: target, installed: installed) { return why }
            guard let query = row.storageQuery(app.package), let result = storage[query], !result.isEmpty else {
                return "Checking Preview storage…"
            }
            return result == "ok" ? nil : result
        }
        let candidates = formats.filter { refusal($0) == nil }
        guard let latest = candidates.first else {
            app.unavailable = formats.first.flatMap(refusal) ?? "No eligible release"
            return app
        }
        // The same URL may have been reused for a replacement upload.
        guard !formats.contains(where: {
            $0.url == current.url && ($0.assetID != current.assetID || $0.name != current.name || $0.size != current.size)
        }) else {
            app.unavailable = "Release changed. Refresh to install."
            return app
        }
        let primary = candidates.first { $0.store?.reviewed == true } ?? latest
        app.release = primary
        app.alternative = primary.store?.digest == latest.store?.digest ? nil : latest
        app.updated = primary.published.flatMap { ISO8601DateFormatter().date(from: $0) }
        return app
    }

    func ordered(_ apps: [DirectoryApp]) -> [DirectoryApp] {
        let now = Date()
        return apps.sorted { includes($0, now: now) && !includes($1, now: now) }
    }
}

/// The directory as the page reads it: the last list that was fetched (kept on disk, so the page is never empty
/// off the network) and whether a newer one is on its way.
@MainActor
final class AppDirectoryStore: ObservableObject {
    enum Status: Equatable { case idle, loading, failed(String) }

    @Published private(set) var apps: [DirectoryApp] = []
    @Published private(set) var status: Status = .idle
    @Published private(set) var rank: DirectoryRank?
    typealias Fetch = (DirectoryRank.Snapshot?) async throws -> DirectoryRank.Snapshot
    private let fetch: Fetch?
    private let keys: DirectoryRank.Keys?
    private var saved: DirectoryRank.Snapshot?
    private var fetched: Date?
    private let cache: URL?
    private var rankCache: URL? { cache?.appendingPathExtension("rank") }
    @Published private(set) var previewTarget: StoreTarget?
    private var previewPackages = Set<String>()

    private var previewStorage = [String: String]()

    func previewInventory(_ packages: Set<String>?, target: StoreTarget?, storage: [String: String]) {
        guard previewPackages != (packages ?? []) || previewTarget != target || previewStorage != storage else { return }
        previewPackages = packages ?? []
        previewStorage = storage
        previewTarget = target
    }

    var gallery: [DirectoryApp] {
        apps.map { app in
            if let rank { return rank.listing(app, target: previewTarget, installed: previewPackages.contains(app.package), storage: previewStorage) }
            var unverified = app
            if fetch != nil && app.release != nil {
                unverified.unavailable = "Review status unavailable. Refresh to install."
            }
            return unverified
        }
    }

    func permits(_ selection: DirectoryApp) -> Bool {
        guard let current = gallery.first(where: { $0.id == selection.id && $0.package == selection.package }),
              current.unavailable == nil, selection.unavailable == nil else { return false }
        if current == selection { return true }
        return current.alternative.map { current.choosing($0) == selection } ?? false
    }

    init(preview: Data) {
        cache = nil
        keys = nil
        fetch = nil
        apps = (try? AppDirectory.parseSearch(preview)) ?? []
    }

    init(cache: URL?, keys: DirectoryRank.Keys? = try? DirectoryRank.Keys.bundled(),
         bundled: URL? = Bundle.main.url(forResource: "catalog-snapshot", withExtension: "json"),
         fetch: @escaping Fetch = { try await DirectoryRank.Snapshot.request(previous: $0) }) {
        self.cache = cache
        self.fetch = fetch
        self.keys = keys
        // Re-verify the previous .rank cache even if expired, so its rollback floor survives relaunch.
        if let keys, let rankCache, let bytes = try? Data(contentsOf: rankCache),
           let snapshot = try? JSONDecoder().decode(DirectoryRank.Snapshot.self, from: bytes),
           let verified = try? DirectoryRank(snapshot, keys: keys) {
            adopt(verified, snapshot)
        } else if let bundled, let data = try? Data(contentsOf: bundled),
                  let snapshot = try? HostedDirectory.parse(data, allowOld: true) {
            // First launch offline. The shipped snapshot is for browsing only.
            apps = DirectorySelection.load(beside: cache)?.apply(snapshot.apps) ?? snapshot.apps
        }
    }

    private func adopt(_ candidate: DirectoryRank, _ snapshot: DirectoryRank.Snapshot) {
        apps = candidate.selected(using: DirectorySelection.load(beside: cache))
        rank = candidate
        saved = snapshot
    }

    // Lookup only. Never promote an installed bundle to a downloadable Mac app.
    func installedModCandidates(package: String) -> [DirectoryApp] {
        let matches = apps.filter { !$0.builtIn && $0.package == package }
        if !matches.isEmpty { return matches }
        if let rank { return rank.mods.filter { $0.package == package } }
        guard let url = Bundle.main.url(forResource: "catalog-snapshot", withExtension: "json"),
              let data = try? Data(contentsOf: url),
              let index = try? HostedDirectory.parse(data, allowOld: true, forInstalledMod: true)
        else { return [] }
        return index.apps.filter { $0.package == package && $0.release?.url.pathExtension == "vbdl" }
    }

    func refreshWhileVisible() async {
        repeat {
            await refresh()
            do { try await Task.sleep(nanoseconds: 60_000_000_000) }
            catch { return }
        } while !Task.isCancelled
    }

    private var searches: [CheckedContinuation<Void, Never>] = []

    func search(_ query: String) async -> [[String: Any]]? {
        if status == .loading {
            await withCheckedContinuation { searches.append($0) }
        } else {
            await refresh()
        }
        return rank?.search(query)
    }

    func refresh(force: Bool = false, now: Date = Date()) async {
        guard status != .loading, let fetch else { return }
        // Explicit retries share the one-minute budget with automatic refreshes.
        if let fetched, now >= fetched, now.timeIntervalSince(fetched) < 60 { return }
        fetched = now
        status = .loading
        defer {
            for waiter in searches { waiter.resume() }
            searches.removeAll()
        }
        do {
            guard let keys else { throw AppDirectory.Malformed() }
            let snapshot = try await fetch(saved)
            // A 304 or identical 200 can reuse the verified bytes, never extend their lifetime.
            let unchanged = snapshot.body == saved?.body && snapshot.signature == saved?.signature
            let candidate: DirectoryRank
            if unchanged, let rank {
                candidate = rank
            } else {
                candidate = try DirectoryRank(snapshot, keys: keys)
            }
            guard candidate.accepts(after: unchanged ? nil : rank, now: now) else { throw AppDirectory.Malformed() }
            if let rankCache, !unchanged || saved?.etag != snapshot.etag {
                try FileManager.default.createDirectory(at: rankCache.deletingLastPathComponent(), withIntermediateDirectories: true)
                try JSONEncoder().encode(snapshot).write(to: rankCache, options: .atomic)
            }
            adopt(candidate, snapshot)
            status = .idle
        } catch {
            status = .failed(apps.isEmpty ? "The catalog could not be loaded. Try again shortly."
                                         : "Showing the saved catalog. Updates are temporarily unavailable.")
        }
    }
}

// Receipts belong to this Preview profile. Never mark a failed install as current.
struct CatalogReceipts {
    private let file: URL
    private var installed: [String: DirectoryRelease]
    private let bundledPackages: Set<String>
    init(directory: URL, bundledPackages: Set<String> = []) {
        self.bundledPackages = bundledPackages
        file = directory.appendingPathComponent("catalog-installs.json")
        installed = (try? JSONDecoder().decode([String: DirectoryRelease].self, from: Data(contentsOf: file))) ?? [:]
    }
    func previous(_ app: DirectoryApp) -> StoreDownload? { installed[app.id]?.store }

    func developer(_ app: DirectoryApp) -> Bool {
        guard let old = previous(app), let offer = app.release?.store,
              old.owner == offer.owner, old.repo == offer.repo else { return false }
        return installed[app.id]?.followDeveloper ?? false
    }

    func candidate(_ app: DirectoryApp) -> DirectoryApp {
        guard developer(app), let alternate = app.alternative else { return app }
        return app.choosing(alternate)
    }

    mutating func toggle(_ app: DirectoryApp) throws {
        guard var old = installed[app.id], let source = old.store, let current = app.release?.store,
              source.owner == current.owner, source.repo == current.repo else { throw AppDirectory.Malformed() }
        old.followDeveloper = !developer(app)
        try persist(old, for: app.id)
    }

    func offersUpdate(_ base: DirectoryApp) -> Bool {
        let app = candidate(base)
        guard app.unavailable == nil else { return false }
        if installed[app.id]?.updatePolicy == "fresh-install-only" { return false }
        if let next = app.release?.store {
            guard let prior = installed[app.id], let old = prior.store, next.newer(than: old),
                  next.reviewed || developer(app) else { return false }
            guard let before = prior.published, !before.isEmpty else { return true }
            return (app.release?.published ?? "") > before
        }
        if installed[app.id]?.store != nil { return false }
        guard !app.builtIn, let next = app.release else { return false }
        guard let previous = installed[app.id] else {
            // The bundled game has the same main.rs as v0.1.0 (f2c3b362).
            // Its standalone ELF can miss the hot-swap first-frame deadline.
            // Only this exact upload is redundant. Never synthesize a receipt.
            let shipped = app.package == "moonlander" && bundledPackages.contains(app.package)
                && app.repo.lowercased() == "wonderdawg/violetos-moonlander"
                && next.assetID == 816741846 && next.size == 1123408
                && next.modified == "2026-12-01T09:44:49Z" && next.published == "2026-12-01T09:44:50Z"
                && next.url.path.hasSuffix("/releases/download/v0.1.0/moonlander-violet-aarch64.elf")
            return !shipped
        }
        // Never offer a bundled fallback over a newer live release.
        if let old = previous.published {
            guard let new = next.published, new >= old else { return false }
        }
        if previous.url == next.url, let old = previous.modified, let new = next.modified, new < old { return false }
        return previous != next
    }
    mutating func record(_ app: DirectoryApp, replacing: Bool = true) throws {
        guard !app.builtIn, let release = app.release else { return }
        var selected = release
        if let proof = release.store {
            selected.followDeveloper = !proof.reviewed || (replacing && developer(app))
        }
        try persist(selected, for: app.id)
    }

    private mutating func persist(_ release: DirectoryRelease, for id: String) throws {
        var updated = installed
        updated[id] = release
        try JSONEncoder().encode(updated).write(to: file, options: .atomic)
        installed = updated
    }
}
