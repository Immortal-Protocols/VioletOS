import CryptoKit
import Foundation

@main enum ProjectSaveBackupHost {
    typealias Backup = ProjectSaveBackup
    typealias Entry = Backup.Entry
    enum Fault: Error { case offline, changed, failedWrite, installFailed, expectedFailure }

    final class FakeSession: ProjectSaveSession {
        var target: Backup.Target
        var entries: [Entry]
        var offline = false, rejectWrite = false, ignoreWrite = false
        var changeOnNextRead: [Entry]?
        var writes = 0

        init(_ target: Backup.Target, _ entries: [Entry]) {
            self.target = target
            self.entries = entries
        }

        func readAll() throws -> [Entry] {
            if offline { throw Fault.offline }
            let result = entries
            if let changed = changeOnNextRead {
                entries = changed
                changeOnNextRead = nil
            }
            return result
        }

        func replaceAtomically(expected: [Entry], with replacement: [Entry]) throws {
            guard entries.sorted(by: { $0.path < $1.path }) == expected else { throw Fault.changed }
            if rejectWrite { throw Fault.failedWrite }
            writes += 1
            if !ignoreWrite { entries = replacement }
        }
    }

    static func refused(_ action: () throws -> Void) throws {
        do { try action() } catch { return }
        throw Fault.expectedFailure
    }

    static func main() throws {
        let fm = FileManager.default
        let base = fm.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent(UUID().uuidString)
        try fm.createDirectory(at: base, withIntermediateDirectories: false)
        defer { try? fm.removeItem(at: base) }
        let root = base.appendingPathComponent("private")
        let key = SymmetricKey(size: .bits256)
        let store = try Backup(root: root, key: key)
        let app = Backup.Target(projectID: UUID(), deviceID: "fixture", packageName: "counter")
        let secret = Data("synthetic progress marker 890112".utf8)
        let old = [Entry(path: "counter", mode: 0o700, bytes: nil),
                   Entry(path: "counter.bin", mode: 0o600, bytes: Data([0, 255])),
                   Entry(path: "counter/empty", mode: 0o600, bytes: Data()),
                   Entry(path: "counter/score", mode: 0o400, bytes: secret)]
        let new = [Entry(path: "counter", mode: 0o600, bytes: Data("later progress".utf8))]
        let session = FakeSession(app, old)
        var installs = 0
        var recorded: [Backup.Receipt] = []
        func remember(_ receipt: Backup.Receipt) { recorded.append(receipt) }
        func rollback() throws -> Backup.Receipt {
            try store.rollback(target: app, session: session, recordBackup: remember) { installs += 1 }
        }

        session.offline = true
        try refused { _ = try rollback() }
        session.offline = false
        for path in ["counter2.score", "counter/../other", "/data/counter", "counter//slot", "counter/slot", ".settings"] {
            session.entries = [Entry(path: path, mode: 0o600, bytes: secret)]
            try refused { _ = try rollback() }
        }
        session.entries = old + old
        try refused { _ = try rollback() }
        session.entries = old
        session.changeOnNextRead = new
        try refused { _ = try rollback() }
        precondition(installs == 0 && session.entries == new && session.writes == 0)

        // A directory removed after opening cannot accept a backup, even as root.
        let gone = base.appendingPathComponent("gone")
        let unavailable = try Backup(root: gone, key: key)
        try fm.removeItem(at: gone)
        try refused { _ = try unavailable.rollback(target: app, session: session, recordBackup: remember) { installs += 1 } }
        let link = base.appendingPathComponent("alias")
        try fm.createSymbolicLink(at: link, withDestinationURL: root)
        try refused { _ = try Backup(root: link, key: key) }
        precondition(installs == 0 && session.entries == new)
        print("PASS unavailable storage, unsafe paths, read and write failures, concurrent progress block installation")

        session.entries = old
        let selected = try rollback()
        let file = root.appendingPathComponent(selected.id.uuidString)
        let sealed = try Data(contentsOf: file)
        precondition(installs == 1 && session.entries == old && session.writes == 0 && sealed.range(of: secret) == nil)
        session.entries = new
        let restarted = try Backup(root: root, key: key)
        let receipt = try JSONDecoder().decode(Backup.Receipt.self, from: JSONEncoder().encode(selected))
        for other in [Backup.Target(projectID: UUID(), deviceID: app.deviceID, packageName: app.packageName),
                      Backup.Target(projectID: app.projectID, deviceID: "other", packageName: app.packageName),
                      Backup.Target(projectID: app.projectID, deviceID: app.deviceID, packageName: "other")] {
            session.target = other
            try refused { _ = try restarted.recover(receipt, session: session, recordBackup: remember) }
            let forged = Backup.Receipt(id: receipt.id, target: other, createdAt: receipt.createdAt)
            try refused { _ = try restarted.recover(forged, session: session, recordBackup: remember) }
        }
        session.target = app
        let wrongKey = try Backup(root: root, key: SymmetricKey(size: .bits256))
        try refused { _ = try wrongKey.recover(receipt, session: session, recordBackup: remember) }
        try sealed.dropLast().write(to: file)
        try refused { _ = try restarted.recover(receipt, session: session, recordBackup: remember) }
        try sealed.write(to: file)
        session.offline = true
        try refused { _ = try restarted.recover(receipt, session: session, recordBackup: remember) }
        session.offline = false
        session.rejectWrite = true
        try refused { _ = try restarted.recover(receipt, session: session, recordBackup: remember) }
        session.rejectWrite = false
        precondition(session.entries == new && session.writes == 0)
        print("PASS restart, scoped receipt, corruption, wrong key and recovery failures keep progress")

        try refused {
            _ = try restarted.recover(receipt, session: session) { _ in throw Fault.failedWrite }
        }
        try refused {
            _ = try restarted.rollback(target: app, session: session, recordBackup: { _ in throw Fault.failedWrite }) {
                installs += 1
            }
        }
        precondition(installs == 1 && session.entries == new && session.writes == 0)
        let undo = try restarted.recover(receipt, session: session, recordBackup: remember)
        precondition(session.entries == old && undo.id != selected.id && recorded.last == undo)
        _ = try restarted.recover(undo, session: session, recordBackup: remember)
        precondition(session.entries == new && session.writes == 2)
        session.ignoreWrite = true
        do {
            _ = try restarted.recover(selected, session: session, recordBackup: remember)
            throw Fault.expectedFailure
        } catch Backup.Failure.operationFailed(_, Backup.Failure.verificationFailed) {}
        session.ignoreWrite = false
        session.entries = []
        let empty = try rollback()
        session.entries = new
        try refused { _ = try restarted.recover(empty, session: session, recordBackup: remember) }
        precondition(session.entries == new)
        do {
            _ = try restarted.rollback(target: app, session: session, recordBackup: remember) { throw Fault.installFailed }
            throw Fault.expectedFailure
        } catch Backup.Failure.operationFailed(let retained, Fault.installFailed) {
            precondition(session.entries == new)
            session.entries = old
            _ = try restarted.recover(retained, session: session, recordBackup: remember)
            precondition(session.entries == new)
        }
        do {
            _ = try restarted.rollback(target: app, session: session, recordBackup: remember) {
                session.entries = [] // faulty installer silently clears progress
            }
            throw Fault.expectedFailure
        } catch Backup.Failure.operationFailed(let retained, Backup.Failure.progressChanged) {
            precondition(recorded.last == retained && session.entries.isEmpty)
            _ = try restarted.recover(retained, session: session, recordBackup: remember)
            precondition(session.entries == new)
        }
        print("PASS journal failures block mutation, installer reset detected and explicitly recovered")
        print("PASS explicit recovery, undo, read-back verification, no empty reset, retained backup on failed install")
    }
}
