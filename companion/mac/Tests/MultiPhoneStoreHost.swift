import Foundation

@main
enum MultiPhoneStoreHost {
    static func main() throws {
        let alice = String(repeating: "a", count: 64)
        let bob = String(repeating: "b", count: 64)
        var fresh = Saved(seed: alice, phones: [])
        let first = fresh.paired(PairedPhone(key: alice, name: "Moto", relay: "local"))
        precondition(first.isPrimary == true && !first.discreet)
        let second = fresh.paired(PairedPhone(key: bob, name: "QEMU", relay: "local"))
        precondition(second.isPrimary == false && second.discreet)
        fresh.phones[0].isPrimary = false
        fresh.phones[0].discreetOnMac = true
        let repairedFirst = fresh.paired(PairedPhone(key: alice, name: "Moto", relay: "new"))
        precondition(repairedFirst.isPrimary == false && repairedFirst.discreet)
        let legacy: [String: Any] = ["seed": alice, "phones": [["key": alice, "name": "Moto", "relay": "old"]],
                                     "name": "Iris", "voice": "blue", "backend": "bro"]
        var saved = try JSONDecoder().decode(Saved.self, from: JSONSerialization.data(withJSONObject: legacy))
        saved.migrateSinglePhone()
        precondition(saved.phones[0].isPrimary == true && !saved.phones[0].discreet)
        precondition(saved.phones[0].agentName == "Iris" && saved.phones[0].voice == "blue")
        let other = saved.paired(PairedPhone(key: bob, name: "QEMU", relay: "local"))
        precondition(other.discreet && other.agentName == nil)
        saved.phones[1].label = "Jordan"
        saved.phones[1].allowPublishing = false
        let repaired = saved.paired(PairedPhone(key: bob, name: "Phone B", relay: "new"))
        precondition(saved.phones.count == 2 && repaired.displayName == "Jordan" && repaired.allowPublishing == false)
        saved.makePrimary(bob)
        precondition(!saved.phones[1].discreet && saved.phones[0].discreet)
        saved.forget(bob)
        saved.migrateSinglePhone()
        precondition(saved.phones.count == 1 && saved.phones[0].discreet && saved.legacyWorkspaceOwner == alice)
        let restored = try JSONDecoder().decode(Saved.self, from: JSONEncoder().encode(saved))
        precondition(restored.phones == saved.phones)
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        let fm = FileManager.default
        try fm.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: root) }
        let original = Data("Alice's conversation".utf8)
        try original.write(to: root.appendingPathComponent("agent.log"))
        let icons = root.appendingPathComponent("app-icons")
        try fm.createDirectory(at: icons, withIntermediateDirectories: true)
        try original.write(to: icons.appendingPathComponent("portrait.jpg"))
        let dirB = try PhoneFiles.prepare(key: bob, support: root, legacyOwner: alice)
        precondition(!fm.fileExists(atPath: dirB.appendingPathComponent("agent.log").path))
        let dirA = try PhoneFiles.prepare(key: alice, support: root, legacyOwner: alice)
        _ = try PhoneFiles.prepare(key: alice, support: root, legacyOwner: alice)
        let moved = try Data(contentsOf: dirA.appendingPathComponent("agent.log"))
        precondition(moved == original)
        precondition(!fm.fileExists(atPath: root.appendingPathComponent("agent.log").path))
        let iconsA = dirA.appendingPathComponent("app-icons"), iconsB = dirB.appendingPathComponent("app-icons")
        let app = PhoneApp(name: "portrait", title: "Portrait", bytes: nil, builtIn: false, runningOnPhone: false)
        precondition(PhoneAppCatalog.customIconURL(for: app.name, in: iconsA) != nil)
        precondition(PhoneAppCatalog.customIconURL(for: app.name, in: iconsB) == nil)
        precondition(PhoneAppCatalog.sections(for: [app], iconDirectory: iconsA).first?.category == .people)
        precondition(PhoneAppCatalog.sections(for: [app], iconDirectory: iconsB).first?.category == .personal)
        try fm.createDirectory(at: iconsB, withIntermediateDirectories: true)
        try fm.createSymbolicLink(at: iconsB.appendingPathComponent("portrait.jpg"),
                                  withDestinationURL: iconsA.appendingPathComponent("portrait.jpg"))
        precondition(PhoneAppCatalog.customIconURL(for: app.name, in: iconsB) == nil)
        print("Multi-phone store, preferences and private profile migration passed")
    }
}
