import Foundation
import CryptoKit

@main
enum AppDirectoryHost {
    static func repo(_ full: String, _ description: String? = nil, topics: [String] = ["violetos"], pushed: String = "2026-12-12T09:30:00Z",
                     name: String? = nil, login: String? = nil) -> [String: Any] {
        let parts = full.split(separator: "/").map(String.init)
        var item: [String: Any] = ["full_name": full, "name": name ?? parts.last ?? "", "owner": ["login": login ?? parts.first ?? ""],
                                   "topics": topics, "pushed_at": pushed, "stargazers_count": 3]
        if let description { item["description"] = description }
        return item
    }

    static func search(_ items: [[String: Any]]) -> Data {
        try! JSONSerialization.data(withJSONObject: ["total_count": items.count, "items": items])
    }

    static func releases(_ repo: String, name: String? = nil, draft: Bool = false, prerelease: Bool = false,
                         size: Int = 1000, host: String = "github.com") -> Data {
        let package = AppDirectory.derivePackage(fullName: repo, repoName: String(repo.split(separator: "/").last!))!
        let asset = name ?? package + "-violet-aarch64.elf"
        return try! JSONSerialization.data(withJSONObject: [["draft": draft, "prerelease": prerelease,
            "published_at": "2026-12-19T00:00:00Z", "assets": [["name": asset, "size": size,
            "browser_download_url": "https://" + host + "/" + repo + "/releases/download/v1/" + asset]]]])
    }

    static func bundledMoonLander() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: directory) }
        let repo = "wonderdawg/violetos-moonlander"
        let name = "moonlander-violet-aarch64.elf"
        let url = "https://github.com/" + repo + "/releases/download/v0.1.0/" + name
        let asset: [String: Any] = ["id": 816741846, "name": name, "size": 1123408,
                                    "updated_at": "2026-12-01T09:44:49Z", "browser_download_url": url]
        let feed = try JSONSerialization.data(withJSONObject: [["draft": false, "prerelease": false,
            "published_at": "2026-12-01T09:44:50Z", "assets": [asset]]])
        var game = DirectoryApp(repo: repo, owner: "wonderdawg", package: "moonlander", title: "Moon Lander",
                                blurb: "", kind: .games, updated: nil)
        game.release = try AppDirectory.releaseAsset(feed, for: game)
        precondition(game.release?.assetID == 816741846)
        var stock = CatalogReceipts(directory: directory, bundledPackages: ["moonlander"])
        precondition(!stock.offersUpdate(game))
        precondition(CatalogReceipts(directory: directory).offersUpdate(game))
        precondition(!FileManager.default.fileExists(atPath: directory.appendingPathComponent("catalog-installs.json").path))
        var other = game
        other.repo = "other/violetos-moonlander"
        precondition(stock.offersUpdate(other))
        var changed = game
        changed.release?.modified = "2026-12-02T00:00:00Z"
        precondition(stock.offersUpdate(changed))
        changed = game
        changed.release?.assetID = 816741847
        precondition(stock.offersUpdate(changed))
        changed.release?.published = "2026-11-30T09:44:50Z"
        try stock.record(changed)
        let reopened = CatalogReceipts(directory: directory, bundledPackages: ["moonlander"])
        precondition(!reopened.offersUpdate(changed) && reopened.offersUpdate(game), "real receipt takes precedence")
    }

    @MainActor static func approvedGallery() async throws {
        let mac = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
        let resources = mac.appendingPathComponent("VioletAgent")
        let selection = try JSONDecoder().decode(DirectorySelection.self, from: Data(contentsOf: resources.appendingPathComponent("catalog-selection.json")))
        let approved = selection.entries
        precondition(approved.count == 22)
        var items: [[String: Any]] = []
        for entry in approved {
            let full = entry.repository!
            var item = repo(full)
            item["private"] = false
            item["releases"] = try JSONSerialization.jsonObject(with: releases(full, name: entry.package + "-aarch64.elf"))
            if let i = items.firstIndex(where: { $0["full_name"] as? String == full }) {
                items[i]["releases"] = (items[i]["releases"] as! [Any]) + (item["releases"] as! [Any])
            } else { items.append(item) }
            for n in 1...2 where entry.artwork != nil {
                let image = resources.appendingPathComponent("DirectoryArt/directory-\(entry.artwork!)-\(n).jpg")
                precondition((try? Data(contentsOf: image).count) ?? 0 > 1000)
            }
            // A matching title/package from another owner must never win selection or borrow art.
            var impostor = repo("other/" + entry.package)
            impostor["private"] = false
            impostor["releases"] = try JSONSerialization.jsonObject(with: releases("other/" + entry.package))
            items.insert(impostor, at: 0)
        }
        func payload(_ items: [[String: Any]]) throws -> Data {
            try JSONSerialization.data(withJSONObject: ["version": 1, "generatedAt": "2026-12-20T10:00:00Z", "items": items])
        }
        let eligible = try HostedDirectory.parse(payload(items), allowOld: true).apps
        let selected = selection.apply(eligible)
        precondition(selected.count == approved.count)
        for entry in approved {
            let matches = selected.filter { entry.matches($0) }
            precondition(matches.count == 1 && matches[0].owner == entry.owner && matches[0].title == entry.title)
        }
        let profile = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: profile, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: profile) }
        var receipts = CatalogReceipts(directory: profile)
        for original in selected {
            precondition(receipts.offersUpdate(original))
            try receipts.record(original)
        }
        receipts = CatalogReceipts(directory: profile)
        for original in selected {
            precondition(!receipts.offersUpdate(original))
            var replacement = original
            replacement.release?.assetID = 123456
            precondition(receipts.offersUpdate(replacement))
            replacement.release?.published = "2026-12-18T00:00:00Z"
            precondition(!receipts.offersUpdate(replacement))
            replacement.release?.published = "2026-12-20T00:00:00Z"
            precondition(receipts.offersUpdate(replacement))
            try receipts.record(replacement)
            precondition(!receipts.offersUpdate(original))
            precondition(!receipts.offersUpdate(replacement))
        }
        // Exercise the JSON boundary too. A same-tag asset replacement must
        // beat an older release even when the server lists the older one first.
        let changed = items.map { item -> [String: Any] in
            var copy = item
            let old = item["releases"] as! [[String: Any]]
            let newer = old.map { source -> [String: Any] in
                var row = source
                row["published_at"] = "2026-12-21T00:00:00Z"
                var assets = row["assets"] as! [[String: Any]]
                assets[0]["id"] = 987654321
                assets[0]["updated_at"] = "2026-12-21T00:00:01Z"
                row["assets"] = assets
                return row
            }
            copy["releases"] = old + newer
            return copy
        }
        let fresh = try HostedDirectory.parse(payload(changed), allowOld: true)
        let updates = selection.apply(fresh.apps)
        precondition(updates.count == 22)
        for app in updates {
            precondition(app.release?.assetID == 987654321 && receipts.offersUpdate(app))
            try receipts.record(app)
            precondition(!receipts.offersUpdate(app))
            var replaced = app
            replaced.release?.assetID = 987654322
            precondition(receipts.offersUpdate(replaced))
            replaced = app
            replaced.release?.modified = "2026-12-21T00:00:02Z"
            precondition(receipts.offersUpdate(replaced))
            replaced.release?.modified = "2026-12-20T00:00:00Z"
            precondition(!receipts.offersUpdate(replaced))
        }
        let noReleases = items.map { item -> [String: Any] in var copy = item; copy["releases"] = []; return copy }
        let absent = try HostedDirectory.parse(payload(noReleases), allowOld: true)
        precondition(absent.apps.isEmpty)
        precondition(selection.apply(absent.apps).isEmpty, "curation cannot invent a missing download")
        precondition(selected.filter { $0.package == "madmax" }.count == 1)
        let draftItems = items.map { item -> [String: Any] in
            var copy = item
            var releases = copy["releases"] as! [[String: Any]]
            for i in releases.indices { releases[i]["draft"] = true }
            copy["releases"] = releases
            return copy
        }
        let drafts = try HostedDirectory.parse(payload(draftItems), allowOld: true)
        precondition(drafts.apps.isEmpty)
        // Exercise the offline bundle entry point with the review selection, without touching user state.
        let temporary = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: temporary, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: temporary) }
        try Data(contentsOf: resources.appendingPathComponent("catalog-selection.json")).write(to: temporary.appendingPathComponent("catalog-selection.json"))
        let driveRepo = "Leanderlorenzo/violetos-mulholland-drive"
        var drive = repo(driveRepo)
        drive["private"] = false
        func driveAssets(_ name: String) throws -> [[String: Any]] {
            try JSONSerialization.jsonObject(with: releases(driveRepo, name: name)) as! [[String: Any]]
        }
        let companion = try driveAssets("mulholland-d-aarch64.elf")
        drive["releases"] = companion
        let initial = try HostedDirectory.parse(payload([drive]), allowOld: true)
        precondition(initial.apps.isEmpty)
        drive["releases"] = try companion + driveAssets("mulholland-aarch64.elf")
        let native = try HostedDirectory.parse(payload([drive]), allowOld: true)
        let matches = selection.apply(native.apps).filter { $0.package == "mulholland" }
        precondition(matches.count == 1 && matches[0].title == "Mulholland Drive")
        precondition(matches[0].release?.name == "mulholland-aarch64.elf")
        let bundle = temporary.appendingPathComponent("snapshot.json")
        try payload(items).write(to: bundle)
        let store = AppDirectoryStore(cache: temporary.appendingPathComponent("cache.json"), bundled: bundle)
        precondition(store.apps == selected && store.gallery.allSatisfy { $0.unavailable != nil })
        let path = ProcessInfo.processInfo.environment["VIOLET_GALLERY_CATALOG"]
        let snapshot = path.map { URL(fileURLWithPath: $0) } ?? resources.appendingPathComponent("catalog-snapshot.json")
        let production = try HostedDirectory.parse(Data(contentsOf: snapshot), allowOld: true)
        let currentlySelected = selection.apply(production.apps)
        print("Approved gallery: 22 future releases selected; absent/draft releases excluded; current catalog: \(currentlySelected.count) selected, \(currentlySelected.filter { app in approved.contains { $0.matches(app) } }.count) approved titles live")
    }

    @MainActor static func reviewedFirst() async throws {
        let index = Curve25519.Signing.PrivateKey(), offline = P256.Signing.PrivateKey()
        let keys = DirectoryRank.Keys(index: index.publicKey, verdict: offline.publicKey)
        let now = Date()
        let name = "radio-violet-aarch64.elf"
        let url = "https://github.com/maker/radio/releases/download/v1/" + name
        let hash = Data(repeating: 7, count: 32)
        let repoID = Data([11,0,0,0,0,0,0,0])
        func hex(_ bytes: Data) -> String { bytes.map { String(format: "%02x", $0) }.joined() }
        func signed(_ seq: Int, _ version: UInt8, block: Data? = nil, asset: Int? = 42, newer: Bool = false) throws -> DirectoryRank.Snapshot {
            let header = Data("VVT1".utf8) + Data([version,0,0,0,0,0,0,0,1,0,block == nil ? 0 : 1,0])
            let decisions = header + repoID + hash + (block ?? Data())
            let sig = try offline.signature(for: decisions).derRepresentation
            var release: [String: Any] = ["url": url, "size": 1000, "asset": name, "sha256": hex(hash)]
            let facts: [String: Any] = ["program": "aarch64", "min_api": 1, "requires": [], "staged_bytes": 131072]
            release["compatibility"] = facts
            release["asset_id"] = asset
            release["tag"] = "v1"
            release["published_at"] = "2026-12-19T00:00:00Z"
            var entry: [String: Any] = ["repo_id": 11, "owner_id": 21, "owner": "maker", "repo": "radio", "releases": [release]]
            if newer {
                var macFacts = facts
                macFacts["staged_bytes"] = (9 << 20) + 65536
                let mac: [String: Any] = ["compatibility": macFacts, "asset_id": 44, "tag": "v2", "published_at": "2026-12-20T00:00:00Z",
                                 "asset": name, "size": 9 << 20, "sha256": hex(Data(repeating: 8, count: 32)),
                                 "url": url.replacingOccurrences(of: "/v1/", with: "/v2/")]
                entry["mac_releases"] = [mac]
            }
            let time = Int(now.timeIntervalSince1970)
            let body = try JSONSerialization.data(withJSONObject: [
                "schema_version": 1, "sequence": seq, "generated_at": time, "expires": time + 3600,
                "verdicts": ["body": hex(decisions), "signature": hex(sig)],
                "apps": [entry]])
            return try DirectoryRank.Snapshot(body: body, signature: index.signature(for: body))
        }
        let cache = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: cache) }
        let file = cache.appendingPathComponent("apps.json")
        let snapshot = try signed(1, 1)
        let delegate = Curve25519.Signing.PrivateKey()
        func granting(_ source: DirectoryRank.Snapshot, tamper: Bool = false) throws -> DirectoryRank {
            var doc = try JSONSerialization.jsonObject(with: source.body) as! [String: Any]
            let encoded = (doc["verdicts"] as! [String: String])["body"]!
            let raw = Array(encoded.utf8)
            let bytes = Data(stride(from: 0, to: raw.count, by: 2).map {
                UInt8(String(decoding: raw[$0..<$0+2], as: UTF8.self), radix: 16)!
            })
            let parent = Data(SHA256.hash(data: bytes))
            let key = delegate.publicKey.rawRepresentation
            let cert = try offline.signature(for: Data("VDA1".utf8) + parent + key)
            let digest = Data(repeating: 8, count: 32)
            var payload = Data("VRA1".utf8) + parent
            payload.append(repoID)
            payload.append(digest)
            let approval: [String: Any] = ["repo_id": tamper ? 12 : 11, "sha256": hex(digest), "tag": "v2"]
            doc["delegated"] = ["key": hex(key), "certificate": hex(cert.derRepresentation),
                                "signature": hex(try delegate.signature(for: payload)), "reviews": [approval]] as [String: Any]
            let body = try JSONSerialization.data(withJSONObject: doc)
            return try DirectoryRank(.init(body: body, signature: index.signature(for: body)), keys: keys)
        }
        let approved = try granting(signed(1, 1, newer: true))
        precondition(approved.apps.first?.release?.store?.reviewed == true)
        let proof = StoreDownload(owner: 21, repo: 11, digest: hex(Data(repeating: 8, count: 32)), tag: "v2", reviewed: false)
        precondition(approved.installedLabel(proof, now: now) == "v2 · Reviewed")
        let withdrawn = try granting(signed(2, 2, block: repoID + Data(count: 32)))
        precondition(withdrawn.installedLabel(proof, now: now) == "v2 · Revoked")
        let dropped = try DirectoryRank(signed(2, 1), keys: keys)
        precondition(!dropped.accepts(after: approved, now: now))
        precondition((try? granting(snapshot, tamper: true)) == nil)
        var next = snapshot
        let store = AppDirectoryStore(cache: file, keys: keys, bundled: nil) { _ in next }
        await store.refresh(now: now)
        let rank = store.rank!
        var app = store.apps.first!
        precondition(rank.includes(app))
        let restored = AppDirectoryStore(cache: file, keys: keys)
        precondition(restored.rank?.includes(app) == true)
        let later = now.addingTimeInterval(3601)
        precondition(!rank.includes(app, now: later) && !rank.accepts(after: nil, now: later))
        func replaceApps(_ apps: [[String: Any]], sequence: Int) throws -> DirectoryRank.Snapshot {
            var doc = try JSONSerialization.jsonObject(with: snapshot.body) as! [String: Any]
            doc["apps"] = apps
            doc["sequence"] = sequence
            let body = try JSONSerialization.data(withJSONObject: doc)
            return try .init(body: body, signature: index.signature(for: body), etag: "test")
        }
        let sources: [[String: Any]] = (1...12).map { n in
            ["repo_id": n + 100, "owner_id": 42, "owner": "source", "repo": "meter-\(n)",
             "title": "Sound meter", "description": "Decibel display", "topics": ["audio"],
             "stars": n, "language": "Rust", "releases": [] as [String]]
        }
        let projects = try replaceApps(sources, sequence: 2)
        var requests = 0
        let directory = AppDirectoryStore(cache: nil, keys: keys, bundled: nil) { _ in
            requests += 1
            await Task.yield()
            return projects
        }
        let opening = Task { @MainActor in await directory.refresh() }
        await Task.yield()
        let results = await directory.search("SOUND  rust AUDIO decibel")
        await opening.value
        precondition(results?.count == 10 && results?.first?["repo"] as? String == "source/meter-12")
        let narrowed = await directory.search("source/meter-7")
        precondition(narrowed?.count == 1 && requests == 1 && directory.gallery.isEmpty)
        precondition(directory.rank?.search("no-match")?.isEmpty == true)
        precondition(directory.rank?.search("", now: later) == nil)
        let original = try JSONSerialization.jsonObject(with: snapshot.body) as! [String: Any]
        var row = (original["apps"] as! [[String: Any]])[0]
        row["name"] = "radio"
        let py = "radio-violet.py"
        var mac: [String: Any] = ["asset_id": 71, "asset": py, "tag": "v3", "size": 1234,
                                  "published_at": "2026-12-21T00:00:00Z", "updated_at": "2026-12-21T01:00:00Z",
                                  "url": "https://github.com/maker/radio/releases/download/v3/" + py,
                                  "sha256": hex(Data(repeating: 9, count: 32))]
        mac["compatibility"] = ["program": "python", "min_api": 1, "requires": [], "staged_bytes": 131072] as [String: Any]
        row["mac_releases"] = [mac]
        next = try replaceApps([row], sequence: 2)
        await store.refresh(now: now.addingTimeInterval(61))
        precondition(store.gallery[0].unavailable != nil)
        let preview = StoreTarget("1 aarch64 500000 preview")
        let room = ["store-fit radio 131072": "ok"]
        store.previewInventory([], target: preview, storage: room)
        let reviewed = store.gallery[0]
        precondition(reviewed.release?.store?.tag == "v1" && store.permits(reviewed))
        let developer = reviewed.choosing(reviewed.alternative!)
        precondition(developer.release?.architecture == "python" && developer.release?.store?.tag == "v3")
        precondition(developer.release?.modified == "2026-12-21T01:00:00Z" && store.permits(developer))
        let cached = AppDirectoryStore(cache: file, keys: keys, bundled: nil) { previous in
            precondition(previous?.etag == "test")
            return previous!
        }
        cached.previewInventory([], target: preview, storage: room)
        await cached.refresh(now: now.addingTimeInterval(122))
        precondition(cached.status == .idle && cached.gallery == [reviewed])
        await cached.refresh(now: later)
        guard case .failed = cached.status else { preconditionFailure("304 must not extend expiry") }
        for (offset, bad) in [snapshot, try replaceApps([], sequence: 2), try replaceApps([row, row], sequence: 3),
                    .init(body: next.body, signature: snapshot.signature)].enumerated() {
            next = bad
            await store.refresh(now: now.addingTimeInterval(180 + 61 * Double(offset)))
            guard case .failed = store.status else { preconditionFailure("invalid transition") }
            precondition(store.gallery == [reviewed])
        }
        var copy = row
        copy["repo_id"] = 12
        copy["owner"] = "second"
        copy["name"] = "radio2"
        copy["releases"] = []
        mac["url"] = "https://github.com/second/radio/releases/download/v3/" + py
        copy["mac_releases"] = [mac]
        let conflict = try DirectoryRank(replaceApps([copy, row], sequence: 3), keys: keys)
        precondition(conflict.apps.count == 2 && conflict.selected(using: nil).map(\.repo) == ["maker/radio"])
        mac["asset"] = "radio.vbdl"
        mac["url"] = "https://github.com/second/radio/releases/download/v3/radio.vbdl"
        copy["releases"] = [mac]
        copy["mac_releases"] = nil
        next = try replaceApps([copy], sequence: 3)
        await store.refresh(now: now.addingTimeInterval(600))
        precondition(store.gallery.isEmpty && !store.permits(developer) && !store.permits(reviewed))
        precondition(store.installedModCandidates(package: "radio").count == 1)
        next = try replaceApps([], sequence: 4)
        await store.refresh(now: now.addingTimeInterval(700))
        precondition(store.installedModCandidates(package: "radio").isEmpty)
        let empty = AppDirectoryStore(cache: file, keys: keys, bundled: URL(fileURLWithPath: "companion/mac/VioletAgent/catalog-snapshot.json"))
        precondition(empty.rank != nil && empty.gallery.isEmpty, "a removed listing must not return offline")
        let split = try DirectoryRank(signed(2, 2, newer: true), keys: keys)
        var raw = app
        let target = StoreTarget("1 aarch64 12000000 preview")
        let storage = ["store-fit radio 131072": "ok", "store-fit radio 9502720": "ok"]
        let limited = split.listing(app, target: StoreTarget("1 aarch64 500000 preview"), storage: storage)
        precondition(limited.release?.store?.tag == "v1" && limited.alternative == nil)
        precondition(split.storageQueries(for: [app], target: target!, installed: []) == Set(storage.keys))
        precondition(split.listing(app, target: target, storage: [:]).unavailable != nil)
        precondition(split.listing(app, target: target, storage: storage.mapValues { _ in "App storage full" }).unavailable == "App storage full")
        precondition(split.listing(app, target: nil, storage: storage).unavailable != nil)
        precondition(split.listing(app, target: StoreTarget("0 aarch64 500000 preview"), storage: storage).unavailable != nil)
        precondition(split.listing(app, target: StoreTarget("1 aarch32 500000 phone"), storage: storage).unavailable != nil)
        precondition(split.listing(app, target: StoreTarget("1 aarch64 1000 preview"), storage: storage).unavailable != nil)
        raw.release = split.listing(app, target: target, storage: storage).alternative
        let primary = split.listing(raw, target: target, storage: storage)
        precondition(primary.release?.store?.tag == "v1" && split.includes(primary))
        precondition(primary.alternative?.store?.tag == "v2" && primary.alternative?.store?.reviewed == false)
        precondition(split.listing(raw, target: target, storage: storage, now: later).unavailable != nil)
        let dev = primary.choosing(primary.alternative!)
        precondition(!split.includes(dev))
        var choices = CatalogReceipts(directory: cache)
        try choices.record(primary)
        precondition(!choices.offersUpdate(primary))
        try choices.toggle(primary)
        choices = CatalogReceipts(directory: cache)
        precondition(choices.offersUpdate(primary) && choices.candidate(primary) == dev)
        try choices.record(dev)
        try choices.toggle(primary)
        precondition(!choices.offersUpdate(primary), "switching must not downgrade")
        precondition(!choices.developer(primary))
        try choices.toggle(primary)
        var transferred = primary
        transferred.release?.store = StoreDownload(owner: 99, repo: 11, digest: "changed", tag: "v9", reviewed: true)
        precondition(!choices.developer(transferred) && !choices.offersUpdate(transferred))
        try choices.record(primary, replacing: false)
        precondition(!choices.developer(primary), "a new install must clear prior preferences")
        let identical = StoreDownload(owner: 21, repo: 11, digest: hex(hash), tag: "v8", reviewed: false)
        precondition(!identical.newer(than: primary.release!.store!))
        var other = app
        other.repositoryID = 12
        precondition(!rank.includes(other))
        other = app
        other.release?.assetID = 43
        precondition(!rank.includes(other))
        other.repo = "other/radio"
        for game in [false, true] {
            app.kind = game ? .games : .tools
            other.kind = app.kind
            let list = [other, app]
            let picture: (DirectoryApp) -> Bool = { $0.id == other.id }
            precondition(AppDirectory.featured(shared: list, builtIn: [], games: game, rank: rank, pictured: picture) == app)
            let ranked = game ? AppDirectory.games(shared: list, builtIn: [], rank: rank, pictured: picture)
                              : AppDirectory.listing(shared: list, builtIn: [], rank: rank)
            precondition(ranked == [app, other])
        }
        let legacy = try DirectoryRank(signed(1, 1, asset: nil), keys: keys)
        precondition(!legacy.includes(app))
        let wrong = DirectoryRank.Keys(index: keys.index, verdict: P256.Signing.PrivateKey().publicKey)
        precondition((try? DirectoryRank(snapshot, keys: wrong)) == nil)
        precondition((try? DirectoryRank(.init(body: snapshot.body + Data([32]), signature: snapshot.signature), keys: keys)) == nil)
        for block in [repoID + Data(count: 32), Data(count: 8) + hash] {
            let revoked = try DirectoryRank(signed(2, 2, block: block), keys: keys)
            precondition(revoked.search("radio")?.isEmpty == true)
            precondition(revoked.accepts(after: rank, now: now) && !revoked.includes(app))
            precondition(!rank.accepts(after: revoked, now: now))
            let rollback = try DirectoryRank(signed(3, 3), keys: keys)
            precondition(!rollback.accepts(after: revoked, now: now))
        }
        print("Signed Reviewed-first Apps and Games, cache, expiry, reuploads and revocations passed")
    }

    @MainActor static func main() async throws {
        try await reviewedFirst()
        try bundledMoonLander()
        try await approvedGallery()
        for package in ["synth", "scanner"] {
            let full = "Leanderlorenzo/violetos-" + package
            let app = try AppDirectory.parseSearch(search([repo(full)])).first!
            let data = releases(full, name: package + "-aarch64.elf")
            let fixture = try JSONSerialization.jsonObject(with: data) as! [[String: Any]]
            let versions = ["v2.0.0", "v1.0.0"].map { tag in
                var release = fixture[0]
                var assets = release["assets"] as! [[String: Any]]
                assets[0]["browser_download_url"] = "https://github.com/\(full)/releases/download/\(tag)/\(package)-aarch64.elf"
                release["assets"] = assets
                return release
            }
            let feed = try JSONSerialization.data(withJSONObject: versions)
            let selected = try AppDirectory.releaseAsset(feed, for: app)
            precondition(selected?.url.path.contains("/download/v1.0.0/") == true)
        }
        precondition(AppDirectory.derivePackage(fullName: "owner/pyshareui-61a6815cf084", repoName: "pyshareui-61a6815cf084") == "pyshareui")
        precondition(AppDirectory.derivePackage(fullName: "owner/bunnybounce-61a6815cf084", repoName: "bunnybounce-61a6815cf084") == "bunnybounce")
        precondition(AppDirectory.deriveTitle(repoName: "pyshareui-61a6815cf084", package: "pyshareui") == "Pyshareui")
        precondition(AppDirectory.unscopedRepositoryName("night-shift") == "night-shift")

        // the phone Store's naming rules (apps/open/store/src/github.rs)
        precondition(AppDirectory.normalizeRepo("https://github.com/owner/repo.git/") == "owner/repo")
        precondition(AppDirectory.normalizeRepo("http://www.github.com/owner/repo.git") == "owner/repo")
        precondition(AppDirectory.normalizeRepo("owner/repo/extra") == nil)
        precondition(AppDirectory.normalizeRepo("owner/..") == nil)
        precondition(AppDirectory.derivePackage(fullName: "WonderDawg/violetos-kino", repoName: "violetos-kino") == "kino")
        precondition(AppDirectory.derivePackage(fullName: "a/violet-Tea.Timer", repoName: "violet-Tea.Timer") == "tea-timer")
        precondition(AppDirectory.derivePackage(fullName: "a/a-very-long-repository-name", repoName: "a-very-long-repository-name") == "a-very-long")
        precondition(AppDirectory.derivePackage(fullName: "a/violetos-settings", repoName: "violetos-settings") == nil)
        precondition(AppDirectory.derivePackage(fullName: "a/violet-store", repoName: "violet-store") == nil)
        precondition(AppDirectory.deriveTitle(repoName: "violetos-moonlander", package: "moonlander") == "Moon Lander")
        precondition(AppDirectory.deriveTitle(repoName: "violetos-tea_timer", package: "tea_timer") == "Tea Timer")
        precondition(AppDirectory.deriveTitle(repoName: "pocket-notes", package: "pocket-notes") == "Pocket Notes")
        precondition(AppDirectory.derivePackage(fullName: "nskpaun/violet-app-store", repoName: "violet-app-store") == "violet-repos")
        precondition(AppDirectory.deriveTitle(repoName: "violet-app-store", package: "violet-repos") == "Violet App Store")
        precondition(AppDirectory.deriveTitle(repoName: "pixelstudio-dfff724b0692", package: "pixelstudio") == "Pixel Studio")
        precondition(AppDirectory.classify(repoName: "brick-drop", package: "brick-drop", blurb: "A puzzle", topics: []) == .games)
        precondition(AppDirectory.classify(repoName: "loop-pad", package: "loop-pad", blurb: "Four audio tracks", topics: []) == .media)
        precondition(AppDirectory.classify(repoName: "trailhead", package: "trailhead", blurb: "Offline hiking maps", topics: []) == .tools)

        // GitHub's answer: order kept, bad entries left out
        let data = search([
            repo("maya/trailhead", "Offline hiking maps"),
            repo("lena/violetos-brick-drop", "Falling blocks, a puzzle game"),
            repo("dev/loop-pad", "Four audio tracks and a metronome"),
            repo("x/violetos-settings", "takes a system name"),
            repo("spoof/app", "names disagree", name: "other"),
            repo("spoof/app2", "owner disagrees", login: "someone"),
            repo("Maya/Trailhead", "the same repository again"),
            repo("sam/violetos-chess", "A chess board"),
            repo("jo/tea-timer"),
        ])
        let shared = try AppDirectory.parseSearch(data)
        precondition(shared.map(\.repo) == ["maya/trailhead", "lena/violetos-brick-drop", "dev/loop-pad", "sam/violetos-chess", "jo/tea-timer"],
                     "unexpected directory: \(shared.map(\.repo))")
        precondition(shared[0].title == "Trailhead" && shared[0].maker == "maya" && shared[0].blurb == "Offline hiking maps")
        precondition(shared[1].package == "brick-drop" && shared[1].kind == .games)
        precondition(shared[4].blurb.isEmpty && shared[4].kind == .tools)
        precondition(shared[0].page == URL(string: "https://github.com/maya/trailhead"))
        do {
            _ = try AppDirectory.parseSearch(Data("{\"message\":\"rate limited\"}".utf8))
            preconditionFailure("an answer without items must not read as an empty directory")
        } catch {}

        // Local review choices annotate only verified listings and never fabricate a missing release.
        let selection = DirectorySelection(entries: [
            .init(title: "Moon Lander", package: "moonlander", kind: .games),
            .init(title: "Ink and Water", package: "inkandwater", kind: .tools),
            .init(title: "Missing app", package: "missing", kind: .tools)
        ])
        var lander = DirectoryApp(repo: "maker/moonlander", owner: "maker", package: "moonlander", title: "Moonlander", blurb: "", kind: .tools, updated: nil)
        precondition(selection.apply([lander]).isEmpty, "a selection cannot bypass release eligibility")
        lander.release = DirectoryRelease(name: "moonlander-aarch64.elf", url: URL(string: "https://github.com/maker/moonlander/releases/download/v1/moonlander-aarch64.elf")!, size: 5000, architecture: "aarch64")
        var ink = lander
        ink.package = "ink-water"
        ink.title = "Ink & Water"
        let selected = selection.apply([ink, lander])
        precondition(selected.map(\.title) == ["Moon Lander", "Ink and Water"])
        precondition(selected[0].kind == .games && selected[1].kind == .tools)
        let resource = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .deletingLastPathComponent().appendingPathComponent("VioletAgent/catalog-selection.json")
        let temp = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: temp, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: temp) }
        let local = temp.appendingPathComponent("catalog-selection.json")
        let directoryCache = temp.appendingPathComponent("app-directory.json")
        let marked = DirectorySelection.load(beside: directoryCache, bundled: resource)!
        precondition(marked.entries.count == 22)
        precondition(marked.apply([ink, lander]).isEmpty, "unrelated repositories cannot replace catalog packages")
        try JSONEncoder().encode(selection).write(to: local)
        precondition(DirectorySelection.load(beside: directoryCache, bundled: resource)?.entries.count == selection.entries.count)
        try Data("invalid".utf8).write(to: local)
        precondition(DirectorySelection.load(beside: directoryCache, bundled: resource)?.entries.count == 22)
        let allSystem = DirectorySelection.systemPackages.map { DirectoryApp(repo: "", owner: "", package: $0, title: $0, blurb: "", kind: .games, updated: nil, builtIn: true) }
        let chosen = marked.applyBuiltIns(allSystem)
        precondition(chosen.map(\.package) == ["chess", "recorder", "calculator", "arcade", "store", "missions", "settings", "home", "agent", "myviolet"])
        precondition(chosen.filter { $0.kind == .games }.map(\.package) == ["chess"])
        precondition(chosen.last?.title == "My Violet" && chosen.allSatisfy(\.builtIn))
        precondition(selection.applyBuiltIns(allSystem) == allSystem, "unconfigured machines preserve their catalog")
        var forbidden = lander
        forbidden.package = "ladybird"
        forbidden.title = "Browser"
        let restricted = DirectorySelection(entries: [.init(title: "Browser", package: "ladybird", kind: .tools)], builtIns: [])
        precondition(restricted.apply([forbidden]).isEmpty, "removed system apps cannot reappear as downloads")

        // the page: featured first, a built-in app shown once, kinds and search
        let builtIn = [
            DirectoryApp(repo: "", owner: "", package: "chess", title: "Chess", blurb: "", kind: .games, updated: nil, builtIn: true, symbol: "checkerboard.rectangle"),
            DirectoryApp(repo: "", owner: "", package: "notes", title: "Notes", blurb: "", kind: .tools, updated: nil, builtIn: true, symbol: "note.text"),
        ]
        let top = AppDirectory.featured(shared: shared, builtIn: builtIn, pictured: { _ in false })
        precondition(top?.repo == "maya/trailhead", "with no pictures the first shared app is featured")
        precondition(AppDirectory.featured(shared: shared, builtIn: builtIn, pictured: { $0.package == "loop-pad" })?.repo == "dev/loop-pad")
        precondition(AppDirectory.featured(shared: shared, builtIn: builtIn, pictured: { $0.kind == .games })?.repo == "maya/trailhead",
                     "a game is never featured on the Apps page, nor a shared copy of a built-in app")
        precondition(AppDirectory.featured(shared: [], builtIn: builtIn, pictured: { _ in true }) == nil)
        let listed = AppDirectory.listing(shared: shared, builtIn: builtIn, featured: top).map(\.id)
        precondition(listed == ["dev/loop-pad", "jo/tea-timer", "builtin:notes"], "all apps appear without games, duplicate built-ins or the featured app")
        precondition(AppDirectory.listing(shared: shared, builtIn: builtIn).count == 4, "with none featured every app that is not a game is listed")
        precondition(AppDirectory.line(for: shared[0]) == "Offline hiking maps" && AppDirectory.line(for: shared[4]) == "Tools" && AppDirectory.line(for: builtIn[0]) == "Built in")

        let said = try AppDirectory.parseSearch(search([repo("a/focus", "A minimal focus timer for VioletOS.")]))
        precondition(AppDirectory.line(for: said[0]) == "A minimal focus timer", "the page does not say for VioletOS on every app")

        // the Games page: the shared games, then the built-in ones; pictured ones first; one at the top
        let more = shared + (try AppDirectory.parseSearch(search([repo("ana/violetos-orbit", "Gravity slingshot golf arcade game")])))
        let game = AppDirectory.featured(shared: more, builtIn: builtIn, games: true, pictured: { $0.package == "orbit" })
        precondition(game?.repo == "ana/violetos-orbit")
        precondition(AppDirectory.games(shared: more, builtIn: builtIn, featured: game, pictured: { $0.package == "orbit" || $0.package == "chess" }).map(\.id)
                     == ["builtin:chess", "lena/violetos-brick-drop"], "pictured games come first")
        precondition(AppDirectory.games(shared: more, builtIn: builtIn, pictured: { _ in false }).map(\.id)
                     == ["lena/violetos-brick-drop", "ana/violetos-orbit", "builtin:chess"])
        precondition(AppDirectory.genre(for: shared[1]) == "Puzzle" && AppDirectory.genre(for: builtIn[0]) == "Board game" && AppDirectory.genre(for: more[5]) == "Golf")

        // words
        var utc = Calendar(identifier: .gregorian)
        utc.timeZone = TimeZone(identifier: "UTC")!
        let dates = ISO8601DateFormatter()
        precondition(AppDirectory.detail(for: shared[0], now: dates.date(from: "2026-12-19T00:00:00Z")!, calendar: utc) == "Tools · Updated December 12")
        precondition(AppDirectory.detail(for: shared[0], now: dates.date(from: "2027-01-02T00:00:00Z")!, calendar: utc) == "Tools · Updated December 12, 2026")
        precondition(AppDirectory.detail(for: builtIn[0]) == "Games")

        let preview = AppDirectoryStore(preview: data)
        await preview.refresh()
        precondition(preview.apps == shared)

        let target = shared[0]
        let compatible = try AppDirectory.releaseAsset(releases(target.repo), for: target)
        precondition(compatible != nil)
        let large = try AppDirectory.releaseAsset(releases(target.repo, size: 33 << 20), for: target)
        precondition(large?.size == 33 << 20)
        for name in ["trailhead-x86_64.elf", "trailhead-armv7.elf", "trailhead.vbdl", "trailhead.zip", "trailhead.elf", "other-aarch64.elf", "trailhead-emu-fast-aarch64.elf", "trailhead-debug-aarch64.elf"] {
            let selected = try AppDirectory.releaseAsset(releases(target.repo, name: name), for: target)
            precondition(selected == nil, "incompatible asset admitted: \(name)")
        }
        for bytes in [releases(target.repo, draft: true), releases(target.repo, prerelease: true),
                      releases(target.repo, size: 0),
                      releases(target.repo, host: "evil.example"), Data("[]".utf8)] {
            let selected = try AppDirectory.releaseAsset(bytes, for: target)
            precondition(selected == nil)
        }
        let python = try AppDirectory.releaseAsset(releases(target.repo, name: target.package + "-violet.py"), for: target)
        precondition(python?.architecture == "python")
        for name in ["main.py", "other-violet.py", target.package + "-debug.py", target.package + "-aarch64.py"] {
            precondition(try! AppDirectory.releaseAsset(releases(target.repo, name: name), for: target) == nil)
        }
        precondition(try! AppDirectory.releaseAsset(releases(target.repo, name: target.package + "-violet.py", size: 9 << 20), for: target) == nil)

        print("App directory naming, parsing, listing and store tests passed")
    }
}
