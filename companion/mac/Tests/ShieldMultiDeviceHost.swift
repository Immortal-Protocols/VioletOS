// Real Sentinel frames, signing and device state, with only the CoreML model
// replaced so this host test runs without the model assets.
import Foundation
import CryptoKit

// The engine serializes every inference call on modelQueue.
final class ShieldModel: @unchecked Sendable {
    static private(set) var loads = 0
    static weak var resident: ShieldModel?
    let computeUnits = "test"

    static func load() async throws -> ShieldModel {
        loads += 1
        let model = ShieldModel()
        resident = model
        return model
    }
    func tokenIds(_ text: String) -> [Int] { [1] }
    func countTokens(_ text: String) -> Int { 1 }
    func embed(_ text: String) throws -> (embedding: [Float], tokens: Int, ms: Double) { ([1, 0], 1, 0) }
    func score(embedding: [Float], side: [Float]) throws -> (verdict: [Float], action: [Float], tags: [Float]) {
        ([1, 0, 0, 0], [1, 0, 0, 0], [])
    }
}

@main
enum ShieldMultiDeviceHost {
    static func frame(_ kind: UInt8, _ text: String) -> Data {
        var data = Data([kind])
        data.appendLE(UInt32(text.utf8.count))
        data.append(contentsOf: text.utf8)
        return data
    }

    static func wait(_ label: String, until ready: () -> Bool) {
        let deadline = Date().addingTimeInterval(5)
        while !ready(), Date() < deadline { RunLoop.main.run(until: Date().addingTimeInterval(0.01)) }
        precondition(ready(), label)
    }

    static func main() throws {
        // The relay saw cdn.example.test; the phone said example.test. Still the same connection.
        let relay = RelayFlowSnapshot.Flow(id: 1, target: "cdn.Example.test:443", ageMs: 1000, up: 1, down: 1, endedMsAgo: nil)
        precondition(relay.kernelTarget == "example.test:443")
        let snapshot = RelayFlowSnapshot(source: "Mac", complete: true, flows: [relay])
        precondition(snapshot.observation(for: "example.test:443", eventMs: 9_500, sessionMs: 0, sampleMs: 10_000) == true)
        precondition(snapshot.observation(for: "cdn.example.test:443", eventMs: 9_500, sessionMs: 0, sampleMs: 10_000) == true)
        precondition(snapshot.observation(for: "other.test:443", eventMs: 5_000, sessionMs: 0, sampleMs: 10_000) == false)
        let fm = FileManager.default
        let dir = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try fm.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: dir) }
        let key = dir.appendingPathComponent("key.pem")
        try P256.Signing.PrivateKey().pemRepresentation.write(to: key, atomically: true, encoding: .utf8)
        let emulator = Shield.shared
        emulator.start(emulatorKey: key, dataDirectory: dir.appendingPathComponent("emulator"))
        let a = Shield(dataDirectory: dir.appendingPathComponent("a"))
        let b = Shield(dataDirectory: dir.appendingPathComponent("b"))
        let sessionA = UUID(), sessionB = UUID()
        var warningsA = [Data](), warningsB = [Data]()
        let socks = SentinelLink(queue: emulator.queue, shield: emulator, forward: { _ in preconditionFailure("unexpected emulator warning") })
        emulator.attachSentinel(socks)
        emulator.queue.async { socks.feed(frame(1, "VSL1 boot=emu")) }
        a.setEnabled(true)
        b.setEnabled(true)
        a.receiveAgent(frame(1, "VSL1 boot=a"), session: sessionA) { warningsA.append($0) }
        b.receiveAgent(frame(1, "VSL1 boot=b"), session: sessionB) { warningsB.append($0) }
        wait("three independent links") {
            a.ui.snap.bootId == "a" && b.ui.snap.bootId == "b" && emulator.ui.snap.bootId == "emu" && b.ui.snap.computeUnits == "test"
        }
        precondition(ShieldModel.loads == 1 && emulator.ui.snap.link == "SOCKS relay")

        // Both phones run the same binary with the same pid and hash. Learning
        // A's benign vector must leave B's first observation novel.
        // Also verify `modelHealth` stays invariant across telemetry frames (no spurious HostModel/AgentModel refreshes).
        let healthBeforeTelemetry = a.ui.modelHealth
        var healthEmissions = 0
        let healthCancellable = a.ui.$modelHealth.dropFirst().sink { _ in healthEmissions += 1 }
        defer { healthCancellable.cancel() }

        let benign = frame(2, "1\t7\treader\tfabbcafe\tEXEC\t0\t0\treader\t")
        a.receiveAgent(benign, session: sessionA) { _ in }
        wait("a scored") { a.ui.snap.windowsScored == 1 }
        a.receiveAgent(benign, session: sessionA) { _ in }
        b.receiveAgent(benign, session: sessionB) { _ in }
        wait("per-phone novelty") { a.ui.snap.windowsScored == 2 && b.ui.snap.windowsScored == 1 }
        precondition(a.ui.modelHealth == healthBeforeTelemetry && healthEmissions == 0,
                     "Telemetry scoring must not emit modelHealth changes (got \(healthEmissions))")
        precondition(a.ui.snap.decisions.first?.novelty == 0)
        precondition(b.ui.snap.decisions.first?.novelty == ShieldSchema.noHistory)
        precondition(emulator.ui.snap.events == 0)

        a.receiveAgent(frame(2, "3\t7\treader\tfabbcafe\tOPEN_W\t2\t0\t/bin/test\t"), session: sessionA) { _ in }
        wait("signed warning") { a.ui.snap.shieldsSent == 1 }
        a.queue.sync { precondition(warningsA.first?.first == 0x10 && warningsB.isEmpty) }
        func windows(_ device: String) throws -> [String] {
            let log = try String(contentsOf: dir.appendingPathComponent("\(device)/shield-verdicts.jsonl"), encoding: .utf8)
            return try log.split(separator: "\n").map { line in
                let row = try JSONSerialization.jsonObject(with: Data(line.utf8)) as! [String: Any]
                return row["window"] as! String
            }
        }
        let windowsA = try windows("a"), windowsB = try windows("b")
        precondition(windowsA.contains(where: { $0.contains("/bin/test") }))
        precondition(!windowsB.contains(where: { $0.contains("/bin/test") }))
        a.disconnectAgent(sessionA)
        a.setEnabled(false)
        wait("b and emulator remain active") { a.ui.snap.modelState == "off" && b.ui.snap.linkUp && emulator.ui.snap.linkUp }
        precondition(ShieldModel.resident != nil)
        b.setEnabled(false)
        emulator.setEnabled(false)
        wait("last device releases the model") { emulator.ui.snap.modelState == "off" && ShieldModel.resident == nil }
        print("Shield multi-device host: ok")
    }
}
