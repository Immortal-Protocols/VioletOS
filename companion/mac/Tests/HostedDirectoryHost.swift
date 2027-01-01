import Foundation
import CryptoKit
final class CatalogHTTP: URLProtocol {
    static var requests: [String] = []
    static var expectedETag: String?
    static var signature = Data(repeating: 1, count: 64)
    static var status = 200
    static var bytes = Data()
    static var length: Int? = nil
    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func startLoading() {
        let isSignature = request.url == HostedDirectory.endpoint.appendingPathExtension("sig")
        precondition(isSignature || request.url == HostedDirectory.endpoint)
        precondition(request.value(forHTTPHeaderField: "If-None-Match") == (isSignature ? nil : Self.expectedETag))
        Self.requests.append(request.url!.lastPathComponent)
        precondition(request.value(forHTTPHeaderField: "Authorization") == nil)
        var headers = Self.length.map { ["Content-Length": String($0)] } ?? [:]
        headers["ETag"] = "\"catalog\""
        client?.urlProtocol(self, didReceive: HTTPURLResponse(url: request.url!,statusCode:Self.status,httpVersion:nil,headerFields:headers)!,
                           cacheStoragePolicy:.notAllowed)
        client?.urlProtocol(self,didLoad:isSignature ? Self.signature : Self.bytes)
        client?.urlProtocolDidFinishLoading(self)
    }
    override func stopLoading() {}
    static func session() -> URLSession {
        let config = URLSessionConfiguration.ephemeral
        config.protocolClasses = [CatalogHTTP.self]
        return URLSession(configuration:config,delegate:HostedDirectory.Transport(),delegateQueue:nil)
    }
}
@main struct HostedDirectoryHost {
    static let now = Date()
    static func item(_ repo: String = "maker/moonlander", privateRepo: Bool = false,
                     download: String = "https://github.com/maker/moonlander/releases/download/v1/moonlander-violet-aarch64.elf") -> [String: Any] {
        ["full_name":repo, "name":"moonlander", "owner":["login":"maker"], "private":privateRepo,
         "topics":["violetos"], "description":"A game",
         "releases":[["draft":false,"prerelease":false,"published_at":"2026-12-20T00:00:00Z",
                      "assets":[["name":"moonlander-violet-aarch64.elf","size":1000,"browser_download_url":download]]]]]
    }
    static func catalog(_ items: [[String:Any]], date: Date = now, version: Int = 1) -> Data {
        try! JSONSerialization.data(withJSONObject:["version":version,"generatedAt":ISO8601DateFormatter().string(from:date),"items":items])
    }
    static func rejects(_ data: Data) {
        do { _ = try HostedDirectory.parse(data, now:now); preconditionFailure("bad catalog accepted") } catch {}
    }
    @MainActor static func main() async throws {
        let good = catalog([item()])
        CatalogHTTP.bytes = good
        let downloaded = try await DirectoryRank.Snapshot.request(previous: nil, session: CatalogHTTP.session())
        precondition(downloaded.body == good && downloaded.signature == CatalogHTTP.signature)
        precondition(CatalogHTTP.requests == ["store-index.json", "store-index.json.sig"])
        precondition(downloaded.etag == "\"catalog\"")
        CatalogHTTP.requests = []
        CatalogHTTP.expectedETag = downloaded.etag
        CatalogHTTP.status = 304
        CatalogHTTP.bytes = Data()
        let same = try await DirectoryRank.Snapshot.request(previous: downloaded, session: CatalogHTTP.session())
        precondition(same.body == good && same.signature == downloaded.signature && CatalogHTTP.requests == ["store-index.json"])
        CatalogHTTP.expectedETag = nil
        CatalogHTTP.status = 200
        CatalogHTTP.bytes = good
        CatalogHTTP.signature.append(0)
        do { _ = try await DirectoryRank.Snapshot.request(previous: nil, session: CatalogHTTP.session()); preconditionFailure() } catch {}
        CatalogHTTP.signature.removeLast()
        for status in [304,404,429,503] {
            CatalogHTTP.status = status
            do { _ = try await DirectoryRank.Snapshot.request(previous: nil, session: CatalogHTTP.session()); preconditionFailure() } catch {}
        }
        CatalogHTTP.status = 200
        CatalogHTTP.length = HostedDirectory.maximumBytes + 1
        do { _ = try await DirectoryRank.Snapshot.request(previous: nil, session: CatalogHTTP.session()); preconditionFailure() } catch {}
        CatalogHTTP.length = nil
        CatalogHTTP.bytes = Data(repeating:0x20,count:HostedDirectory.maximumBytes+1)
        do { _ = try await DirectoryRank.Snapshot.request(previous: nil, session: CatalogHTTP.session()); preconditionFailure() } catch {}

        let apps = try HostedDirectory.parse(good, now:now).apps
        precondition(apps.count == 1 && apps[0].package == "moonlander")
        precondition(apps[0].release?.url.absoluteString.contains("/maker/moonlander/releases/download/") == true)
        precondition((try! HostedDirectory.parse(catalog([item(privateRepo:true),item()]),now:now).apps.count) == 1)
        var missingPublic = item(); missingPublic.removeValue(forKey:"private")
        rejects(catalog([missingPublic]))
        var missingTopic = item();missingTopic["topics"]=[]
        precondition((try! HostedDirectory.parse(catalog([missingTopic]),now:now).apps.isEmpty))
        var sourceOnly = item();sourceOnly["releases"]=[]
        precondition((try! HostedDirectory.parse(catalog([sourceOnly]),now:now).apps.isEmpty))
        for bad in ["https://evil.example/app", "https://github.com/other/repo/releases/download/v1/moonlander-violet-aarch64.elf",
                    "http://github.com/maker/moonlander/releases/download/v1/moonlander-violet-aarch64.elf"] {
            precondition((try! HostedDirectory.parse(catalog([item(download:bad)]),now:now).apps.isEmpty))
        }
        rejects(catalog([[:]]));rejects(Data("bad".utf8));rejects(catalog([item()], version:2))
        rejects(catalog([item()], date:now.addingTimeInterval(301)))
        let old = catalog([item()], date:now.addingTimeInterval(-86401))
        rejects(old)
        precondition((try! HostedDirectory.parse(old,now:now,allowOld:true).apps.count) == 1)
        rejects(Data(repeating:0x20,count:HostedDirectory.maximumBytes+1))
        rejects(catalog(Array(repeating:item(),count:1001)))
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at:root,withIntermediateDirectories:true)
        defer { try? FileManager.default.removeItem(at:root) }
        let bundle = root.appendingPathComponent("snapshot.json")
        try old.write(to:bundle)
        let cache = root.appendingPathComponent("app-directory.json")
        var calls = 0
        let store = AppDirectoryStore(cache: cache, keys: .init(index: Curve25519.Signing.PrivateKey().publicKey,
                                                               verdict: P256.Signing.PrivateKey().publicKey), bundled: bundle) { _ in
            calls += 1
            throw URLError(.notConnectedToInternet)
        }
        precondition(store.apps == apps && !store.permits(apps[0]), "bundle is for browsing only")
        await store.refresh(now: now)
        await store.refresh(force: true, now: now.addingTimeInterval(20))
        precondition(calls == 1, "rate-limit explicit retries")
        await store.refresh(now: now.addingTimeInterval(61))
        precondition(calls == 2 && store.apps == apps && store.gallery[0].unavailable != nil)
        guard case .failed = store.status else { preconditionFailure() }
        let bundled = URL(fileURLWithPath:#filePath).deletingLastPathComponent().deletingLastPathComponent().appendingPathComponent("VioletAgent/catalog-snapshot.json")
        let production=try HostedDirectory.parse(Data(contentsOf:bundled),allowOld:true)
        precondition(!production.apps.isEmpty)
        print("Hosted catalog validation, freshness, retry pacing, offline/relaunch, curated presentation and production snapshot passed")
    }
}
