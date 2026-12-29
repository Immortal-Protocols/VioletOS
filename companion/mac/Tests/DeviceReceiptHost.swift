// Run against a disposable copy of a managed West3D workspace, passed as argv[1].
// The existing compiled file is data only. No phone, app or compiler is launched.
import Foundation

@main enum DeviceReceiptHost {
    struct Failed: Error { let message: String }
    static func require(_ condition: @autoclosure () throws -> Bool, _ message: String) throws {
        if try !condition() { throw Failed(message: message) }
    }
    static func main() {
        do { try run() } catch { print("FAIL", error); exit(1) }
    }
    static func run() throws {
        let fm = FileManager.default
        guard CommandLine.arguments.count == 2 else { throw Failed(message: "Pass the managed West3D workspace directory") }
        let fixture = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true).standardizedFileURL
        let name = fixture.lastPathComponent, title = "Device receipt test"
        let root = fm.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent(UUID().uuidString)
        defer { try? fm.removeItem(at: root) }
        let workspace = root.appendingPathComponent("mac-builds")
        let work = root.appendingPathComponent("projects/" + name)
        let leaf = work.appendingPathComponent("apps/" + name)
        let compiled = work.appendingPathComponent("target/agent-out/" + name)
        let archive = compiled.appendingPathExtension("device.vbdl")
        for dir in [workspace, leaf.deletingLastPathComponent(), compiled.deletingLastPathComponent()] {
            try fm.createDirectory(at: dir, withIntermediateDirectories: true)
        }
        try fm.copyItem(at: fixture.appendingPathComponent("apps/" + name), to: leaf)
        try fm.copyItem(at: fixture.appendingPathComponent("target/agent-out/" + name), to: compiled)
        let data = try West3DPhoneBuild.package(compiled: Data(contentsOf: compiled), package: name)
        try data.write(to: archive)
        let marker = ["package": name, "originalPackage": "west3d", "privateDerivative": "true", "title": title]
        try JSONEncoder().encode(marker).write(to: leaf.appendingPathComponent(".violet-mod.json"), options: .atomic)
        let history = BuildCardHistory(support: root, workspace: workspace, gitExecutable: URL(fileURLWithPath: "/usr/bin/git"))
        try history.registerMod(workspace: work, leaf: leaf, package: name, original: "west3d", title: title,
            origin: .init(attribution: "Test", repository: nil, release: nil, sourceRevision: nil), parentWorkspace: nil)
        let source = leaf.appendingPathComponent("tools/vulkan/dead-west/app.c")
        func checkpoint() throws -> BuildCardHistory.Receipt {
            guard let ticket = try history.beginToolBuild(workspace: work, package: name) else { throw Failed(message: "missing ticket") }
            return try history.completeWest3DPhoneBuild(ticket, compiled: compiled, packaged: archive, toolchain: "fixture")
        }
        let first = try checkpoint()
        let sent = try history.verifiedDeviceReceipt(package: name, bytes: data)
        try require(sent?.buildID == first.buildID, "single receipt lost")
        try (Data(contentsOf: source) + Data("\n// identical binary\n".utf8)).write(to: source)
        let second = try checkpoint()
        try require(first.checkpoint != second.checkpoint && first.artifactSHA256 == second.artifactSHA256, "invalid fixture")
        try require(try history.verifiedDeviceReceipt(package: name, bytes: data)?.buildID == second.buildID, "selected a prior checkpoint")
        try require(try history.verifiedDeviceReceipt(package: name, bytes: data, buildID: first.buildID) == nil, "stale ID fell back")
        try require(try history.verifiedDeviceReceipt(package: name, bytes: data, buildID: second.buildID)?.checkpoint == second.checkpoint,
                    "current build ID did not resolve")
        try require(try history.verifiedDeviceReceipt(package: name, bytes: data, buildID: UUID()) == nil, "unknown ID fell back")
        guard let sent else { throw Failed(message: "no original send") }
        try history.recordInstalled(buildID: sent.buildID, device: "test-phone")
        let installed = try history.projectForBuild(buildID: second.buildID).installedRevisions["test-phone"]
        try require(installed == first.checkpoint, "acknowledgement reassigned to a newer build")
        // Simulate inconsistent on-disk records claiming two IDs for one current checkpoint.
        let oldURL = root.appendingPathComponent("project-history/builds/" + first.buildID.uuidString.lowercased() + ".json")
        let original = try Data(contentsOf: oldURL)
        var duplicate = try JSONSerialization.jsonObject(with: original) as! [String: Any]
        duplicate["checkpoint"] = second.checkpoint
        try JSONSerialization.data(withJSONObject: duplicate).write(to: oldURL, options: .atomic)
        do {
            _ = try history.verifiedDeviceReceipt(package: name, bytes: data)
            throw Failed(message: "ambiguous receipts accepted")
        } catch BuildCardHistory.Failure.staleBuild {}
        try require(try history.verifiedDeviceReceipt(package: name, bytes: data, buildID: second.buildID)?.buildID == second.buildID,
                    "exact ID lost amid duplicate receipts")
        try original.write(to: oldURL, options: .atomic)
        _ = try ProjectSourceRestore(history: history).restore(projectID: first.projectID, checkpoint: first.checkpoint, expectedCurrent: second.checkpoint)
        try require(try history.verifiedDeviceReceipt(package: name, bytes: data) == nil, "accepted stale receipt after source restore")
        print("PASS exact ID, current checkpoint, ambiguity rejection, in-flight confirmation, restored source refusal")
    }
}
