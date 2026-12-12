import AppKit
import ApplicationServices
import Combine
import Darwin
import Foundation
import Network
import Security

/// Adapter for the signed 0.1.14 Mac release. Locomo owns its models, settings and library.
enum LocomoPlugin {
    static let maxBytes = 4 * 1024 * 1024
    private static let bundleID = "com.locomomusic.mac"
    static var encoder: String? {
        let localSupport = AgentIsolation.requestedSupportDirectory?
            .appendingPathComponent("ffmpeg").path
        let appSupport = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("Violet Agent/ffmpeg").path
        let candidates = localSupport.map { [$0, "/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg"] }
            ?? [appSupport, "/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg"]
        return candidates.first(where: FileManager.default.isExecutableFile(atPath:))
    }

    struct Song {
        let title: String
        let durationMs: Int
        let audio: Data
        let station: String
    }

    private static let stations = [
        "Future French House", "Latin House", "House", "Synth-Pop", "Indie Pop", "Classic Rock",
        "Punk Rock", "Boom Bap", "Lo-Fi Hip-Hop", "Country Pop", "Cool Jazz", "Jazz Fusion",
        "Techno", "Latin Techno", "Indie Folk", "Thrash Metal", "Progressive Metal", "Cinematic Hip-Hop"
    ]
    private static let durations = [0, 60, 90, 120, 150, 180, 240, 300, 360, 420, 480, 540, 600]

    struct Options {
        let station: String
        let length: Int?
        let count: Int
        let overnight: Bool

        init?(_ request: [String: Any]) {
            station = request["station"] as? String ?? "Cool Jazz"
            length = request["length"] as? Int
            count = request["count"] as? Int ?? 1
            overnight = request["overnight"] as? Bool ?? false
            guard stations.contains(station), (1...100).contains(count),
                  length.map(durations.contains) ?? true else { return nil }
        }

        var key: String { "existing/" + station.lowercased().replacingOccurrences(of: " ", with: "-") }
        var lengthLabel: String? {
            length.map { seconds in
                if seconds == 0 { return "Auto" }
                let minutes = seconds / 60
                return seconds % 60 == 0 ? "\(minutes) min." : "\(minutes).5 min."
            }
        }
    }

    private static var library: URL {
        FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent(bundleID).appendingPathComponent("library")
    }

    enum Failure: LocalizedError {
        case release, library, timeout, encoder
        var errorDescription: String? {
            switch self {
            case .release: return "Select the signed Locomo Music 0.1.14 release."
            case .library: return "Open Locomo Music and finish its first-run setup."
            case .timeout: return "No new track arrived from Locomo."
            case .encoder: return "Could not encode the Locomo track as MP3. Check that ffmpeg is installed."
            }
        }
    }

    static func verify(_ app: URL) throws {
        guard let bundle = Bundle(url: app),
              bundle.bundleIdentifier == bundleID,
              bundle.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String == "0.1.14" else {
            throw Failure.release
        }
        var code: SecStaticCode?
        var requirement: SecRequirement?
        let rule = #"anchor apple generic and identifier "com.locomomusic.mac" and certificate leaf[subject.OU] = "KP7VE59L3R""#
        guard SecStaticCodeCreateWithPath(app as CFURL, [], &code) == errSecSuccess,
              SecRequirementCreateWithString(rule as CFString, [], &requirement) == errSecSuccess,
              let code, let requirement,
              SecStaticCodeCheckValidity(code, SecCSFlags(rawValue: kSecCSCheckNestedCode | kSecCSStrictValidate), requirement) == errSecSuccess else {
            throw Failure.release
        }
    }

    @MainActor static let generationQueue = HostJobQueue()
    @MainActor private(set) static var activeStation: String?
    @MainActor private static var stationOwner: String?
    @MainActor private static var batchOwner: String?
    @MainActor private static var controlling = false
    @MainActor private static var controlWaiter: CheckedContinuation<Void, Never>?

    /// Event-driven tracker for whether Locomo Music is running, avoiding synchronous
    /// `NSWorkspace.shared.runningApplications` LaunchServices XPC on the Main Thread.
    private final class ProcessMonitor {
        static let shared = ProcessMonitor()

        private let lock = NSLock()
        private var running: Bool = false
        private var observers: [NSObjectProtocol] = []

        private init() {
            running = NSWorkspace.shared.runningApplications.contains { $0.bundleIdentifier == LocomoPlugin.bundleID }
            let nc = NSWorkspace.shared.notificationCenter
            let launchObs = nc.addObserver(forName: NSWorkspace.didLaunchApplicationNotification, object: nil, queue: .main) { [weak self] note in
                guard let app = note.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication,
                      app.bundleIdentifier == LocomoPlugin.bundleID else { return }
                self?.setRunning(true)
            }
            let termObs = nc.addObserver(forName: NSWorkspace.didTerminateApplicationNotification, object: nil, queue: .main) { [weak self] note in
                guard let app = note.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication,
                      app.bundleIdentifier == LocomoPlugin.bundleID else { return }
                let stillRunning = NSWorkspace.shared.runningApplications.contains { $0.bundleIdentifier == LocomoPlugin.bundleID }
                self?.setRunning(stillRunning)
            }
            observers = [launchObs, termObs]
        }

        private func setRunning(_ next: Bool) {
            lock.lock()
            let changed = (running != next)
            running = next
            lock.unlock()
            if changed {
                NotificationCenter.default.post(name: LocomoPlugin.runningStateDidChangeNotification, object: nil)
            }
        }

        var isRunning: Bool {
            lock.lock()
            defer { lock.unlock() }
            return running
        }
    }

    static let runningStateDidChangeNotification = Notification.Name("VioletLocomoRunningStateDidChange")

    static var isAppRunning: Bool {
        ProcessMonitor.shared.isRunning
    }

    @MainActor
    static func run(app: URL, options: Options, owner: String, valid: () -> Bool,
                    status: @escaping (String) -> Void) async throws -> Song? {
        let id = UUID()
        await withCheckedContinuation { (turn: CheckedContinuation<Void, Never>) in
            generationQueue.submit(id) { turn.resume() }
            if generationQueue.queued > 0 { status("Queued behind another song on this Mac…") }
        }
        defer { generationQueue.finish(id) }
        if controlling { await withCheckedContinuation { controlWaiter = $0 } }
        guard valid() else { throw CancellationError() }
        try verify(app)
        let running = try await NSWorkspace.shared.openApplication(at: app, configuration: .init())
        guard running.bundleURL?.resolvingSymlinksInPath() == app.resolvingSymlinksInPath() else {
            throw Failure.release
        }
        let application = AXUIElementCreateApplication(running.processIdentifier)
        if options.overnight {
            guard AXIsProcessTrusted(), await openSettings(application),
                  let arm = controls(application).first(where: { label($0) == "Arm" }),
                  press(arm) else {
                status("In Locomo Settings, use Overnight Batch → Arm.")
                return nil
            }
            batchOwner = owner
            status("Overnight batch armed on your Mac.")
            return nil
        }

        // A multi-song request can leave Locomo's automatic station running
        // after its first MP3 is delivered. Let the owning phone finish that batch.
        if AXIsProcessTrusted(), let previous = stationOwner, previous != owner {
            let deadline = Date().addingTimeInterval(900)
            var notified = false
            while controls(application).contains(where: { label($0) == "Stop continuous generation" }) {
                guard valid() else { throw CancellationError() }
                guard Date() < deadline else { throw Failure.timeout }
                if !notified {
                    status("Waiting for the previous automatic station to finish…")
                    notified = true
                }
                try await Task.sleep(for: .seconds(2))
            }
        }
        if controlling { await withCheckedContinuation { controlWaiter = $0 } }
        guard valid() else { throw CancellationError() }
        stationOwner = owner
        activeStation = options.station
        defer { if activeStation == options.station { activeStation = nil } }
        let started = Int64(Date().timeIntervalSince1970 * 1000)
        let triggered = AXIsProcessTrusted() ? await startStation(application, options: options) : false
        if triggered {
            status("Locomo is making \(options.station) music…")
        } else {
            let preferences = [options.lengthLabel, options.count > 1 ? "\(options.count) automatic songs" : nil]
                .compactMap { $0 }.joined(separator: ", ")
            let lead = preferences.isEmpty ? "" : "Set \(preferences) in Mac Settings. "
            status(lead + "Start \(options.station) on the Mac." + (options.count == 1 ? " Stop after it starts." : ""))
        }
        return try await Task.detached(priority: .utility) {
            let deadline = Date().addingTimeInterval(900)
            while Date() < deadline {
                let filter = "category_key = " + literal(options.key) + " AND created_at >= \(started)"
                if let row = try rows("WHERE " + filter + " AND id NOT IN (SELECT track_id FROM bundled_seed_receipt) ORDER BY created_at LIMIT 1").first,
                   let song = try audio(row) {
                    return song
                }
                try await Task.sleep(for: .seconds(1))
            }
            throw Failure.timeout
        }.value
    }

    @MainActor
    static func control(app: URL, action: String, owner: String) async throws -> String {
        guard owner == (action == "disarm" ? batchOwner : stationOwner) else {
            return "This phone has no matching Locomo job to stop."
        }
        guard !controlling else { return "The Mac is handling the previous Locomo control." }
        controlling = true
        defer {
            controlling = false
            controlWaiter?.resume()
            controlWaiter = nil
        }
        try verify(app)
        let running = try await NSWorkspace.shared.openApplication(at: app, configuration: .init())
        guard running.bundleURL?.resolvingSymlinksInPath() == app.resolvingSymlinksInPath() else {
            throw Failure.release
        }
        let application = AXUIElementCreateApplication(running.processIdentifier)
        if action == "stop" {
            if AXIsProcessTrusted(),
               let stop = controls(application).first(where: { label($0) == "Stop continuous generation" }),
               press(stop) {
                return "Automatic generation stopped. The current song can finish."
            }
            return "If a station is still generating, click Stop in Locomo on the Mac."
        }
        if AXIsProcessTrusted(), await openSettings(application),
           let disarm = controls(application).first(where: { label($0) == "Disarm" }),
           press(disarm) {
            return "Overnight batch disarmed."
        }
        return "If an overnight batch is armed, click Disarm in Locomo Settings."
    }

    @MainActor
    private static func openSettings(_ app: AXUIElement) async -> Bool {
        if controls(app).contains(where: { label($0) == "Song length" }) { return true }
        guard let barValue = value(app, kAXMenuBarAttribute) else { return false }
        let bar = barValue as! AXUIElement
        guard let menu = (value(bar, kAXChildrenAttribute) as? [AXUIElement])?.first(where: { label($0) == "Locomo Music" }) else {
            return false
        }
        let settings = descendants([menu]).first { label($0)?.hasPrefix("Settings…") == true }
        guard let settings, press(settings) else { return false }
        for _ in 0..<15 {
            if controls(app).contains(where: { label($0) == "Song length" }) { return true }
            try? await Task.sleep(for: .milliseconds(100))
        }
        return false
    }

    @MainActor
    private static func configure(_ app: AXUIElement, options: Options) async -> Bool {
        if options.length == nil && options.count == 1 { return true }
        guard await openSettings(app) else { return false }
        let fields = controls(app)
        if let length = options.lengthLabel {
            guard let popup = fields.first(where: { label($0) == "Song length" }) else { return false }
            if value(popup, kAXValueAttribute) as? String != length {
                guard press(popup) else { return false }
                try? await Task.sleep(for: .milliseconds(150))
                let nodes = descendants([popup]) + controls(app)
                guard let item = nodes.first(where: { label($0) == length }),
                      press(item) else {
                    AXUIElementPerformAction(popup, kAXCancelAction as CFString)
                    return false
                }
                try? await Task.sleep(for: .milliseconds(120))
                guard value(popup, kAXValueAttribute) as? String == length else { return false }
            }
        }
        if options.count > 1 {
            guard let stepper = fields.first(where: { label($0) == "Automatic songs per category selection" }) else { return false }
            if value(stepper, kAXValueAttribute) as? NSNumber != NSNumber(value: options.count) {
                guard AXUIElementSetAttributeValue(stepper, kAXValueAttribute as CFString,
                    NSNumber(value: options.count)) == .success,
                    value(stepper, kAXValueAttribute) as? NSNumber == NSNumber(value: options.count) else { return false }
            }
        }
        return true
    }

    @MainActor
    private static func startStation(_ app: AXUIElement, options: Options) async -> Bool {
        // Leave a desktop run alone if it was already in progress.
        guard !controls(app).contains(where: { label($0) == "Stop continuous generation" }),
              await configure(app, options: options) else { return false }
        var elements = controls(app)
        guard let station = elements.first(where: { label($0)?.hasPrefix(options.station + ",") == true }) else { return false }
        if value(station, kAXValueAttribute) as? NSNumber != 1 {
            guard press(station) else { return false }
            try? await Task.sleep(for: .milliseconds(350))
            elements = controls(app)
        }
        guard elements.contains(where: { label($0) == options.station }) else { return false }
        if let start = elements.first(where: { label($0) == "Start continuous generation" }) {
            guard press(start) else { return false }
        } else if !elements.contains(where: { label($0) == "Stop continuous generation" }) {
            return false
        }

        // Locomo keeps the in-flight song and clears the pending automatic queue.
        if options.count == 1 {
            for _ in 0..<20 {
                if let stop = controls(app).first(where: { label($0) == "Stop continuous generation" }),
                   press(stop) { break }
                try? await Task.sleep(for: .milliseconds(100))
            }
        }
        return true
    }

    private static func press(_ element: AXUIElement) -> Bool {
        AXUIElementPerformAction(element, kAXPressAction as CFString) == .success
    }

    private static func value(_ element: AXUIElement, _ attribute: String) -> CFTypeRef? {
        var result: CFTypeRef?
        return AXUIElementCopyAttributeValue(element, attribute as CFString, &result) == .success ? result : nil
    }

    private static func controls(_ app: AXUIElement) -> [AXUIElement] {
        // Electron exposes the station and generation controls in its accessible document.
        descendants(value(app, kAXWindowsAttribute) as? [AXUIElement] ?? [])
    }

    private static func descendants(_ roots: [AXUIElement]) -> [AXUIElement] {
        var pending = roots
        var found: [AXUIElement] = []
        while let element = pending.popLast(), found.count < 1000 {
            found.append(element)
            pending.append(contentsOf: value(element, kAXChildrenAttribute) as? [AXUIElement] ?? [])
        }
        return found
    }

    private static func label(_ element: AXUIElement) -> String? {
        for attribute in [kAXDescriptionAttribute, kAXTitleAttribute, kAXValueAttribute] {
            if let name = value(element, attribute) as? String, !name.isEmpty { return name }
        }
        return nil
    }

    struct LibraryEntry: Codable {
        let id: String
        let title: String
        let station: String
        let duration_ms: Int
        let favorite: Bool
    }

    struct FullTrack: Codable {
        let id: String
        let title: String
        let station: String
        let duration_ms: Int
        let favorite: Bool
        let played: Bool
        let remake: Bool
        let created_at: Int64
    }

    private struct Row: Decodable {
        let id: String
        let title: String?
        let category_key: String?
        let duration: Double
        let is_favorite: Int
        let is_played: Int?
        let remake_source_track_id: String?
        let created_at: Int64?

        var stationName: String {
            let slug = category_key?.split(separator: "/").last.map(String.init) ?? ""
            return stations.first {
                $0.lowercased().replacingOccurrences(of: " ", with: "-") == slug
            } ?? "Locomo Music"
        }

        var entry: LibraryEntry? {
            guard let uuid = UUID(uuidString: id), duration.isFinite, duration > 0, duration <= 600 else { return nil }
            return LibraryEntry(id: uuid.uuidString.lowercased(),
                title: String((title ?? "Untitled song").prefix(100)), station: stationName,
                duration_ms: max(1, Int(duration * 1000)), favorite: is_favorite != 0)
        }

        var full: FullTrack? {
            guard let uuid = UUID(uuidString: id), duration.isFinite, duration > 0, duration <= 600 else { return nil }
            return FullTrack(
                id: uuid.uuidString.lowercased(),
                title: String((title ?? "Untitled song").prefix(100)),
                station: stationName,
                duration_ms: max(1, Int(duration * 1000)),
                favorite: is_favorite != 0,
                played: (is_played ?? 0) != 0,
                remake: !(remake_source_track_id ?? "").isEmpty,
                created_at: created_at ?? 0
            )
        }
    }

    static func allTracks() throws -> [FullTrack] {
        let result = try rows("WHERE duration > 0 AND duration <= 600 ORDER BY created_at DESC, id")
        return result.compactMap(\.full)
    }

    static func toggleFavorite(_ id: UUID) throws -> Bool {
        let db = library.appendingPathComponent("music.sqlite")
        let key = literal(id.uuidString.lowercased())
        let child = Process()
        child.executableURL = URL(fileURLWithPath: "/usr/bin/sqlite3")
        child.arguments = ["-cmd", ".timeout 1500", db.path,
                           "UPDATE generation SET is_favorite = CASE WHEN is_favorite != 0 THEN 0 ELSE 1 END WHERE lower(id) = \(key); SELECT is_favorite FROM generation WHERE lower(id) = \(key) LIMIT 1;"]
        let pipe = Pipe()
        child.standardOutput = pipe
        child.standardError = FileHandle.nullDevice
        try child.run()
        let out = String(decoding: pipe.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
        child.waitUntilExit()
        guard child.terminationStatus == 0 else { throw Failure.library }
        return out == "1"
    }

    static func markPlayed(_ id: UUID) {
        let db = library.appendingPathComponent("music.sqlite")
        let key = literal(id.uuidString.lowercased())
        let child = Process()
        child.executableURL = URL(fileURLWithPath: "/usr/bin/sqlite3")
        child.arguments = ["-cmd", ".timeout 1000", db.path,
                           "UPDATE generation SET is_played = 1 WHERE lower(id) = \(key);"]
        child.standardOutput = FileHandle.nullDevice
        child.standardError = FileHandle.nullDevice
        try? child.run()
        child.waitUntilExit()
    }

    static func browse(query: String, page: Int, favorites: Bool) throws -> ([LibraryEntry], Bool) {
        let term = literal(String(query.prefix(70)).lowercased())
        let whereClause = "WHERE duration > 0 AND duration <= 600 "
            + (favorites ? "AND is_favorite != 0 " : "")
            + "AND (instr(lower(coalesce(title, '')), \(term)) > 0 OR instr(replace(lower(coalesce(category_key, '')), '-', ' '), \(term)) > 0) "
        let result = try rows(whereClause + "ORDER BY created_at DESC, id LIMIT 9 OFFSET \(max(0, min(100_000, page)) * 8)")
        return (result.prefix(8).compactMap(\.entry), result.count > 8)
    }

    static func read(_ id: UUID) throws -> Song {
        guard let row = try rows("WHERE lower(id) = " + literal(id.uuidString.lowercased()) + " LIMIT 1").first,
              let song = try audio(row) else { throw Failure.library }
        return song
    }

    static func originalM4a(_ id: UUID) throws -> Data {
        let key = id.uuidString.lowercased()
        let source = library.appendingPathComponent("generations").appendingPathComponent(key + ".m4a")
        guard FileManager.default.fileExists(atPath: source.path) else { throw Failure.library }
        return try Data(contentsOf: source)
    }

    static func cachedMp3(_ id: UUID, bitrate: String = "96k") throws -> Data {
        let key = id.uuidString.lowercased()
        let source = library.appendingPathComponent("generations").appendingPathComponent(key + ".m4a")
        guard FileManager.default.fileExists(atPath: source.path) else { throw Failure.library }
        let cacheDir = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("VioletAgent-Locomo", isDirectory: true)
        try? FileManager.default.createDirectory(at: cacheDir, withIntermediateDirectories: true)
        let cached = cacheDir.appendingPathComponent("\(key)-\(bitrate).mp3")
        if let data = try? Data(contentsOf: cached), !data.isEmpty {
            return data
        }
        let data = try encode(source, bitrate: bitrate)
        let tmp = cacheDir.appendingPathComponent("\(key)-\(bitrate).tmp")
        if (try? data.write(to: tmp, options: .atomic)) != nil {
            _ = try? FileManager.default.replaceItemAt(cached, withItemAt: tmp)
        }
        return data
    }

    private static func literal(_ value: String) -> String {
        "'" + value.replacingOccurrences(of: "'", with: "''").replacingOccurrences(of: "\0", with: "") + "'"
    }

    private static func rows(_ clause: String) throws -> [Row] {
        let db = library.appendingPathComponent("music.sqlite")
        let child = Process()
        child.executableURL = URL(fileURLWithPath: "/usr/bin/sqlite3")
        child.arguments = ["-readonly", "-json", "-cmd", ".timeout 750", db.path,
                           "SELECT id, title, category_key, duration, is_favorite, is_played, remake_source_track_id, created_at FROM generation " + clause]
        let pipe = Pipe()
        child.standardOutput = pipe
        child.standardError = FileHandle.nullDevice
        try child.run()
        let result = pipe.fileHandleForReading.readDataToEndOfFile()
        child.waitUntilExit()
        guard child.terminationStatus == 0 else { throw Failure.library }
        return result.isEmpty ? [] : try JSONDecoder().decode([Row].self, from: result)
    }

    private static func audio(_ row: Row) throws -> Song? {
        guard let entry = row.entry, let uuid = UUID(uuidString: entry.id) else { return nil }
        return Song(title: entry.title, durationMs: entry.duration_ms, audio: try cachedMp3(uuid, bitrate: "48k"), station: entry.station)
    }

    private static func encode(_ source: URL, bitrate: String = "48k") throws -> Data {
        guard let ffmpeg = encoder else { throw Failure.encoder }
        let child = Process()
        child.executableURL = URL(fileURLWithPath: ffmpeg)
        let limit = bitrate == "48k" ? maxBytes : 12 * 1024 * 1024
        child.arguments = ["-v", "error", "-nostdin", "-i", source.path, "-map", "0:a:0",
                           "-t", "600", "-ar", "48000", "-ac", "2", "-codec:a", "libmp3lame", "-b:a", bitrate, "-q:a", "0", "-f", "mp3", "-fs", String(limit), "pipe:1"]
        let pipe = Pipe()
        child.standardOutput = pipe
        child.standardError = FileHandle.nullDevice
        try child.run()
        let audio = pipe.fileHandleForReading.readDataToEndOfFile()
        child.waitUntilExit()
        guard child.terminationStatus == 0, !audio.isEmpty, audio.count < limit else { throw Failure.encoder }
        return audio
    }
}

/// Fast local LAN HTTP server so the VioletOS Locomo Music app can sync the full
/// library in milliseconds and stream/cache MP3s at Wi-Fi speed.
final class LocomoServer {
    static let shared = LocomoServer()
    private let tokenLock = NSLock()
    private var tokens: [String: String] = [:]

    func token(for owner: String) -> String {
        tokenLock.lock()
        defer { tokenLock.unlock() }
        if let token = tokens[owner] { return token }
        let token = UUID().uuidString + UUID().uuidString
        tokens[owner] = token
        return token
    }

    func revoke(_ owner: String) {
        tokenLock.lock()
        tokens.removeValue(forKey: owner)
        tokenLock.unlock()
    }

    private func owner(for token: String) -> String? {
        tokenLock.lock()
        defer { tokenLock.unlock() }
        return tokens.first { $0.value == token }?.key
    }
    private var listener: NWListener?
    private let queue = DispatchQueue(label: "com.immortal.violet.locomo-http", qos: .userInitiated)
    private(set) var port: UInt16 = 0
    private var logFn: ((String) -> Void)?
    @MainActor private var statusMessages: [String: String] = [:]
    @MainActor private var generating: Set<String> = []

    var urls: [String] {
        guard port > 0 else { return [] }
        return Self.lanIPs().map { "http://\($0):\(port)" }
    }

    func start(log: @escaping (String) -> Void) {
        self.logFn = log
        if listener != nil { return }
        do {
            let params = NWParameters.tcp
            params.allowLocalEndpointReuse = true
            let desiredPort: NWEndpoint.Port = AgentIsolation.isIsolated ? .any : NWEndpoint.Port(rawValue: 19470)!
            let l = try NWListener(using: params, on: desiredPort)
            l.stateUpdateHandler = { [weak self] state in
                guard let self else { return }
                if case .ready = state, let p = l.port?.rawValue {
                    self.port = p
                    log("locomo-http: listening on \(self.urls.joined(separator: ", "))")
                } else if case .failed(let e) = state {
                    log("locomo-http: failed: \(e)")
                }
            }
            l.newConnectionHandler = { [weak self] conn in
                self?.handle(conn)
            }
            l.start(queue: queue)
            listener = l
            port = AgentIsolation.isIsolated ? 0 : 19470
        } catch {
            log("locomo-http: could not start: \(error)")
        }
    }

    private func handle(_ conn: NWConnection) {
        conn.start(queue: queue)
        conn.receive(minimumIncompleteLength: 1, maximumLength: 16384) { [weak self] data, _, _, error in
            guard let self, let data, !data.isEmpty, error == nil else {
                conn.cancel()
                return
            }
            let reqStr = String(decoding: data, as: UTF8.self)
            let lines = reqStr.split(separator: "\r\n", omittingEmptySubsequences: false)
            guard let first = lines.first else { conn.cancel(); return }
            let parts = first.split(separator: " ")
            guard parts.count >= 2 else { conn.cancel(); return }
            let method = String(parts[0])
            let fullPath = String(parts[1])
            let pathParts = fullPath.split(separator: "?", maxSplits: 1)
            let path = String(pathParts[0])
            let query = pathParts.count > 1 ? String(pathParts[1]) : ""

            var headers: [String: String] = [:]
            for line in lines.dropFirst() {
                if line.isEmpty { break }
                if let idx = line.firstIndex(of: ":") {
                    let k = line[..<idx].trimmingCharacters(in: .whitespaces).lowercased()
                    let v = line[line.index(after: idx)...].trimmingCharacters(in: .whitespaces)
                    headers[k] = v
                }
            }

            let bearer = headers["authorization"].flatMap { $0.hasPrefix("Bearer ") ? String($0.dropFirst(7)) : nil }
            guard let token = bearer ?? self.parseQuery(query)["token"], let owner = self.owner(for: token) else {
                self.reply(conn, status: "401 Unauthorized", contentType: "application/json", body: Data(#"{"error":"unauthorized"}"#.utf8))
                return
            }

            let bodyData: Data
            if let sep = data.range(of: Data("\r\n\r\n".utf8)) {
                bodyData = Data(data[sep.upperBound...])
            } else {
                bodyData = Data()
            }

            DispatchQueue.global(qos: .userInitiated).async {
                self.dispatch(conn, method: method, path: path, query: query, range: headers["range"], bodyData: bodyData, owner: owner, token: token)
            }
        }
    }

    private func parseQuery(_ query: String) -> [String: String] {
        var out: [String: String] = [:]
        for pair in query.split(separator: "&") {
            let kv = pair.split(separator: "=", maxSplits: 1)
            if kv.count == 2 {
                let k = String(kv[0]).removingPercentEncoding ?? String(kv[0])
                let v = String(kv[1]).replacingOccurrences(of: "+", with: " ").removingPercentEncoding ?? String(kv[1])
                out[k] = v
            }
        }
        return out
    }

    private func dispatch(_ conn: NWConnection, method: String, path: String, query: String, range: String?, bodyData: Data, owner: String, token: String) {
        if method == "GET" && path == "/v1/ping" {
            reply(conn, status: "200 OK", contentType: "application/json", body: Data(#"{"ok":true}"#.utf8))
            return
        }
        if method == "GET" && path == "/v1/status" {
            Task { @MainActor in
                let obj: [String: Any] = ["status": statusMessages[owner] ?? "Ready — Mac Locomo Music connected.",
                                          "generating": generating.contains(owner)]
                let body = (try? JSONSerialization.data(withJSONObject: obj)) ?? Data("{}".utf8)
                reply(conn, status: "200 OK", contentType: "application/json", body: body)
            }
            return
        }
        if (method == "POST" || method == "GET") && path == "/v1/generate" {
            var req = (try? JSONSerialization.jsonObject(with: bodyData) as? [String: Any]) ?? [:]
            if req.isEmpty {
                let q = parseQuery(query)
                if let st = q["station"] { req["station"] = st }
                if let l = q["length"].flatMap(Int.init) { req["length"] = l }
                if let c = q["count"].flatMap(Int.init) { req["count"] = c }
                if let o = q["overnight"] { req["overnight"] = (o == "1" || o == "true") }
            }
            guard let opts = LocomoPlugin.Options(req) else {
                reply(conn, status: "400 Bad Request", contentType: "application/json", body: Data(#"{"error":"invalid options"}"#.utf8))
                return
            }
            let app = [LocomoSetup.installedApp, URL(fileURLWithPath: "/Applications/Locomo Music.app")]
                .first(where: { FileManager.default.fileExists(atPath: $0.path) })
            guard let app else {
                reply(conn, status: "500 Internal Server Error", contentType: "application/json", body: Data(#"{"error":"Locomo Music app not found"}"#.utf8))
                return
            }
            Task { @MainActor in
                guard self.generating.insert(owner).inserted else { return }
                defer { self.generating.remove(owner) }
                self.statusMessages[owner] = "Starting \(opts.station) on Mac…"
                do {
                    if let song = try await LocomoPlugin.run(app: app, options: opts, owner: owner,
                        valid: { self.owner(for: token) == owner }, status: { self.statusMessages[owner] = $0 }) {
                        self.statusMessages[owner] = "Finished \(song.title)!"
                    }
                } catch {
                    self.statusMessages[owner] = error.localizedDescription
                }
            }
            reply(conn, status: "200 OK", contentType: "application/json", body: Data(#"{"ok":true}"#.utf8))
            return
        }
        if (method == "POST" || method == "GET") && path == "/v1/control" {
            let req = (try? JSONSerialization.jsonObject(with: bodyData) as? [String: Any]) ?? [:]
            let q = parseQuery(query)
            let action = (req["control"] as? String) ?? q["action"] ?? "stop"
            let app = [LocomoSetup.installedApp, URL(fileURLWithPath: "/Applications/Locomo Music.app")]
                .first(where: { FileManager.default.fileExists(atPath: $0.path) })
            if let app {
                Task { @MainActor in
                    guard self.owner(for: token) == owner else { return }
                    let msg = (try? await LocomoPlugin.control(app: app, action: action, owner: owner)) ?? "Control failed."
                    self.statusMessages[owner] = msg
                }
            }
            reply(conn, status: "200 OK", contentType: "application/json", body: Data(#"{"ok":true}"#.utf8))
            return
        }
        if method == "GET" && path == "/v1/library" {
            do {
                let tracks = try LocomoPlugin.allTracks()
                let data = try JSONEncoder().encode(tracks)
                reply(conn, status: "200 OK", contentType: "application/json", body: data)
            } catch {
                reply(conn, status: "500 Internal Server Error", contentType: "application/json", body: Data(#"{"error":"library"}"#.utf8))
            }
            return
        }
        if method == "GET" && path.hasPrefix("/v1/audio/") {
            let raw = String(path.dropFirst("/v1/audio/".count))
                .replacingOccurrences(of: ".mp3", with: "")
                .replacingOccurrences(of: ".m4a", with: "")
            guard let uuid = UUID(uuidString: raw) else {
                reply(conn, status: "400 Bad Request", contentType: "text/plain", body: Data("bad id".utf8))
                return
            }
            // The phone's players decode only MP3 (symphonia "mp3"), so `.mp3` gets a
            // cached 192 kbps transcode; anything else gets the original AAC (.m4a) master.
            let wantsMp3 = path.hasSuffix(".mp3")
            let contentType = wantsMp3 ? "audio/mpeg" : "audio/mp4"
            do {
                let audioData = wantsMp3 ? try LocomoPlugin.cachedMp3(uuid, bitrate: "192k") : try LocomoPlugin.originalM4a(uuid)
                if let range, range.hasPrefix("bytes=") {
                    let spec = range.dropFirst(6).split(separator: "-", maxSplits: 1, omittingEmptySubsequences: false)
                    let start = Int(spec[0]) ?? 0
                    let end = spec.count > 1 && !spec[1].isEmpty ? min(audioData.count - 1, Int(spec[1]) ?? (audioData.count - 1)) : audioData.count - 1
                    if start >= 0 && start <= end && start < audioData.count {
                        let slice = audioData[start...end]
                        reply(conn, status: "206 Partial Content", contentType: contentType,
                              extraHeaders: ["Content-Range": "bytes \(start)-\(end)/\(audioData.count)", "Accept-Ranges": "bytes"],
                              body: Data(slice))
                        return
                    }
                }
                reply(conn, status: "200 OK", contentType: contentType,
                      extraHeaders: ["Accept-Ranges": "bytes"], body: audioData)
            } catch {
                reply(conn, status: "404 Not Found", contentType: "text/plain", body: Data("not found".utf8))
            }
            return
        }
        if (method == "POST" || method == "GET") && path.hasPrefix("/v1/favorite/") {
            let raw = String(path.dropFirst("/v1/favorite/".count))
            guard let uuid = UUID(uuidString: raw) else {
                reply(conn, status: "400 Bad Request", contentType: "application/json", body: Data(#"{"error":"bad id"}"#.utf8))
                return
            }
            do {
                let fav = try LocomoPlugin.toggleFavorite(uuid)
                let body = Data("{\"id\":\"\(uuid.uuidString.lowercased())\",\"favorite\":\(fav ? "true" : "false")}".utf8)
                reply(conn, status: "200 OK", contentType: "application/json", body: body)
            } catch {
                reply(conn, status: "500 Internal Server Error", contentType: "application/json", body: Data(#"{"error":"db"}"#.utf8))
            }
            return
        }
        if (method == "POST" || method == "GET") && path.hasPrefix("/v1/played/") {
            let raw = String(path.dropFirst("/v1/played/".count))
            if let uuid = UUID(uuidString: raw) {
                LocomoPlugin.markPlayed(uuid)
            }
            reply(conn, status: "200 OK", contentType: "application/json", body: Data(#"{"ok":true}"#.utf8))
            return
        }
        reply(conn, status: "404 Not Found", contentType: "text/plain", body: Data("not found".utf8))
    }

    private func reply(_ conn: NWConnection, status: String, contentType: String, extraHeaders: [String: String] = [:], body: Data) {
        var head = "HTTP/1.1 \(status)\r\nContent-Type: \(contentType)\r\nContent-Length: \(body.count)\r\nConnection: close\r\n"
        for (k, v) in extraHeaders { head += "\(k): \(v)\r\n" }
        head += "\r\n"
        var out = Data(head.utf8)
        out.append(body)
        conn.send(content: out, isComplete: true, completion: .contentProcessed { _ in
            conn.cancel()
        })
    }

    private static func lanIPs() -> [String] {
        var result: [String] = []
        var ifaddr: UnsafeMutablePointer<ifaddrs>?
        guard getifaddrs(&ifaddr) == 0, let first = ifaddr else { return result }
        defer { freeifaddrs(ifaddr) }
        var ptr: UnsafeMutablePointer<ifaddrs>? = first
        while let cur = ptr {
            let flags = Int32(cur.pointee.ifa_flags)
            if (flags & IFF_UP) != 0 && (flags & IFF_LOOPBACK) == 0,
               let addr = cur.pointee.ifa_addr, addr.pointee.sa_family == UInt8(AF_INET) {
                var host = [CChar](repeating: 0, count: Int(NI_MAXHOST))
                if getnameinfo(addr, socklen_t(addr.pointee.sa_len), &host, socklen_t(host.count), nil, 0, NI_NUMERICHOST) == 0 {
                    let ip = String(cString: host)
                    if ip.hasPrefix("192.168.") || ip.hasPrefix("10.") || ip.hasPrefix("172.") {
                        if !result.contains(ip) { result.append(ip) }
                    }
                }
            }
            ptr = cur.pointee.ifa_next
        }
        return result
    }
}

/// Drives `tools/locomo_usb_sync.py` over USB (`--list-devices` / `--progress-json`)
/// so Violet Agent can offer one-click offline USB syncing without Wi-Fi or Relay.
@MainActor
final class LocomoUsbSync: ObservableObject {
    struct Device: Identifiable, Decodable, Equatable {
        let product: String
        let port: String
        let location: String

        var id: String { "\(product):\(location != "0x00000000" && !location.isEmpty ? location : port)" }
        var selector: String {
            if product == "VioletOS Fogona", !location.isEmpty, location != "0x00000000" {
                return location
            }
            return !port.isEmpty ? port : location
        }
        var label: String {
            if product == "VioletOS Fogona", !location.isEmpty, location != "0x00000000" {
                return "\(product) (\(location))"
            }
            return port.isEmpty ? "\(product) (\(location))" : "\(product) (\(port))"
        }
    }

    @Published private(set) var devices: [Device] = []
    @Published var selectedDeviceID: String = ""
    @Published private(set) var scanning = false
    @Published private(set) var syncing = false
    @Published private(set) var progress: Double?
    @Published private(set) var status = "Connect a VioletOS phone via USB to sync without Wi-Fi."
    @Published private(set) var error: String?

    private var activeProcess: Process?
    private var syncTask: Task<Void, Never>?

    static func scriptURL() -> URL? {
        let fm = FileManager.default
        let env = ProcessInfo.processInfo.environment
        let infoRepo = Bundle.main.object(forInfoDictionaryKey: "VioletRepoPath") as? String
        let bundledRuntime = Bundle.main.resourceURL?.appendingPathComponent("violet-runtime").path
        let candidates = [
            env["VIOLET_REPO"],
            infoRepo,
            bundledRuntime,
            fm.homeDirectoryForCurrentUser.appendingPathComponent("VioletOS").path,
        ].compactMap { $0 }.filter { !$0.isEmpty }
        for base in candidates {
            let script = URL(fileURLWithPath: base)
                .standardizedFileURL
                .appendingPathComponent("tools/locomo_usb_sync.py")
            if fm.fileExists(atPath: script.path) {
                return script
            }
        }
        return nil
    }

    func refreshDevices() {
        guard !scanning else { return }
        guard let script = Self.scriptURL() else {
            devices = []
            selectedDeviceID = ""
            if !syncing {
                status = "USB sync helper is unavailable."
            }
            return
        }
        scanning = true
        Task {
            let found = await Task.detached(priority: .utility) { () -> [Device] in
                let proc = Process()
                proc.executableURL = URL(fileURLWithPath: "/usr/bin/python3")
                proc.arguments = [script.path, "--list-devices", "--json"]
                let pipe = Pipe()
                proc.standardOutput = pipe
                proc.standardError = FileHandle.nullDevice
                do {
                    try proc.run()
                    let data = pipe.fileHandleForReading.readDataToEndOfFile()
                    proc.waitUntilExit()
                    return (try? JSONDecoder().decode([Device].self, from: data)) ?? []
                } catch {
                    return []
                }
            }.value
            scanning = false
            devices = found
            if !found.contains(where: { $0.id == selectedDeviceID }) {
                selectedDeviceID = found.first?.id ?? ""
            }
            if !syncing {
                if found.isEmpty {
                    status = "Connect a VioletOS phone via USB to sync without Wi-Fi."
                } else if error == nil, status.hasPrefix("Connect a VioletOS") || status.hasPrefix("USB sync tool") {
                    status = "Ready to sync Locomo tracks over USB."
                }
            }
        }
    }

    func startSync(all: Bool) {
        guard !syncing else { return }
        guard let script = Self.scriptURL() else {
            error = "USB sync tool not found in VioletOS checkout."
            return
        }
        let target = devices.first(where: { $0.id == selectedDeviceID }) ?? devices.first
        guard let target else {
            error = "No VioletOS phone detected over USB."
            return
        }

        syncing = true
        error = nil
        progress = nil
        status = all ? "Preparing full library USB sync…" : "Preparing Favorites USB sync…"

        var args = [script.path, all ? "--all" : "--favorites", "--progress-json"]
        if !target.selector.isEmpty {
            args.append(contentsOf: ["--device", target.selector])
        }

        let proc = Process()
        proc.executableURL = URL(fileURLWithPath: "/usr/bin/python3")
        proc.arguments = args
        let outPipe = Pipe()
        let errPipe = Pipe()
        proc.standardOutput = outPipe
        proc.standardError = errPipe
        activeProcess = proc

        syncTask = Task { [weak self] in
            guard let self else { return }
            do {
                try proc.run()
            } catch {
                self.finishSync(error: "Could not launch USB sync: \(error.localizedDescription)")
                return
            }

            var sawDone = false
            var sawError = false
            do {
                for try await line in outPipe.fileHandleForReading.bytes.lines {
                    guard let data = line.data(using: .utf8),
                          let obj = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
                          let kind = obj["event"] as? String else { continue }
                    self.applyEvent(kind: kind, payload: obj, sawDone: &sawDone, sawError: &sawError)
                }
            } catch {
                if !Task.isCancelled {
                    sawError = true
                    self.error = "USB sync stream interrupted: \(error.localizedDescription)"
                }
            }

            let exitCode = await Task.detached(priority: .utility) { () -> Int32 in
                proc.waitUntilExit()
                return proc.terminationStatus
            }.value
            let errText = String(decoding: errPipe.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
                .trimmingCharacters(in: .whitespacesAndNewlines)

            if Task.isCancelled {
                self.finishSync(status: "USB sync stopped.")
            } else if exitCode != 0 && !sawError {
                self.finishSync(error: errText.isEmpty ? "USB sync failed (exit \(exitCode))." : errText)
            } else if !sawDone && !sawError {
                self.finishSync(status: "USB sync finished.")
            } else {
                self.finishSync()
            }
        }
    }

    func cancel() {
        syncTask?.cancel()
        if let proc = activeProcess, proc.isRunning {
            proc.terminate()
        }
    }

    private func applyEvent(kind: String, payload: [String: Any], sawDone: inout Bool, sawError: inout Bool) {
        let index = payload["index"] as? Int ?? 0
        let total = max(1, payload["total"] as? Int ?? 1)
        let title = payload["title"] as? String ?? "track"
        switch kind {
        case "start":
            let selected = payload["selected_total"] as? Int ?? 0
            let mode = payload["mode"] as? String ?? "favorites"
            status = "Syncing \(selected) \(mode == "all" ? "tracks" : "favorites") over USB…"
            progress = selected > 0 ? 0 : nil
        case "encode":
            status = "Encoding \(title) (\(index)/\(total))…"
        case "push":
            progress = Double(max(0, index - 1)) / Double(total)
            status = "Pushing \(title) (\(index)/\(total))…"
        case "skip":
            progress = Double(index) / Double(total)
        case "index":
            let count = payload["tracks"] as? Int ?? 0
            progress = 1.0
            status = "Updating library.json (\(count) tracks)…"
        case "done":
            sawDone = true
            let pushed = payload["pushed_tracks"] as? Int ?? 0
            let skipped = payload["skipped_tracks"] as? Int ?? 0
            let indexTracks = payload["index_tracks"] as? Int ?? 0
            status = "Synced \(pushed) tracks (\(skipped) already on phone) · \(indexTracks) in library."
        case "error":
            sawError = true
            error = payload["error"] as? String ?? "USB sync failed."
        default:
            break
        }
    }

    private func finishSync(status: String? = nil, error: String? = nil) {
        if let status { self.status = status }
        if let error { self.error = error }
        syncing = false
        progress = nil
        activeProcess = nil
        syncTask = nil
    }
}
