// Host tests for physical Violet + local emulator coexistence:
// - Violet tab (always physical phone status including offline; QR only when no physical Violet is saved)
// - Buy Violet visibility (strictly tied to physical phone pairing)
// - Default build/chat routing (emulator by default; never silently sending to physical phone when stopped)
// - Explicit "Send to Violet" targeting (physical phone only)
// - Unified Your Apps (both devices, clear origin, preserved offline caches, no same-name conflation, distinct open routing)
// - Chats coexistence (separate stores, separate labeled groups, owning-store open/rename/delete)
import Foundation

@main
enum DeviceCoexistenceHost {
    static func main() throws {
        try testBothPairedEmulatorRunningAndStopped()
        try testOfflinePairedPhysicalPhone()
        try testEmulatorOnly()
        try testSameNameAppsNoConflationAndDistinctOpenRouting()
        try testChatsCoexistenceSeparateStoresAndOwningMutations()
        try testLivePhysicalPhoneVisibilityAndRelaunchPersistence()
        print("DeviceCoexistenceHost: all tests passed")
    }

    private static let physicalKey = String(repeating: "a", count: 64)
    private static let emulatorKey = String(repeating: "b", count: 64)

    private static func makePhysical(label: String? = nil) -> PairedPhone {
        var p = PairedPhone(key: physicalKey, name: "Violet phone", relay: Store.productionRelay)
        p.label = label
        p.isPrimary = true
        p.discreetOnMac = false
        return p
    }

    private static func makeEmulator() -> PairedPhone {
        var e = PairedPhone(key: emulatorKey, name: "VioletOS emulator", relay: BuyVioletVisibility.emulatorRelay)
        e.isPrimary = false
        e.discreetOnMac = false
        return e
    }

    private static func testBothPairedEmulatorRunningAndStopped() throws {
        let physical = makePhysical()
        let emulator = makeEmulator()
        let phones = [physical, emulator]

        // (a) Both paired + emulator running:
        precondition(DeviceCoexistence.violetTabState(phones: phones, physicalOnline: true) == .pairedPhysical(physical, online: true))
        precondition(!DeviceCoexistence.violetTabState(phones: phones, physicalOnline: true).showsPairingQR)
        precondition(DeviceCoexistence.shouldShowBuyViolet(phones: phones) == false)
        precondition(DeviceCoexistence.defaultChatTarget(phones: phones, hasEmulatorCapability: true)?.key == emulatorKey)
        precondition(DeviceCoexistence.explicitSendToVioletTarget(phones: phones)?.key == physicalKey)

        // (b) Both paired + emulator stopped:
        // Physical phone pairing/status stays intact; emulator cache preserved; stopping emulator NEVER silently routes builds to physical phone.
        precondition(DeviceCoexistence.violetTabState(phones: phones, physicalOnline: true) == .pairedPhysical(physical, online: true))
        precondition(DeviceCoexistence.shouldShowBuyViolet(phones: phones) == false)
        precondition(DeviceCoexistence.defaultChatTarget(phones: phones, hasEmulatorCapability: true)?.key == emulatorKey)

        let emuApp = PhoneApp(name: "sketch", title: "Sketch", bytes: 4096, builtIn: false, runningOnPhone: false)
        let physApp = PhoneApp(name: "journal", title: "Journal", bytes: 8192, builtIn: false, runningOnPhone: false)
        let snap = CoexistingAppsCatalog.reconcile(
            emulator: .init(origin: .emulator, builds: [], inventory: .cachedOffline(deviceID: emulatorKey, apps: [emuApp]), workspace: nil),
            physical: .init(origin: .physical(deviceID: physicalKey, name: physical.displayName), builds: [], inventory: .synced(deviceID: physicalKey, apps: [physApp]), workspace: nil)
        )
        precondition(snap.emulatorOfflineCached == true)
        precondition(snap.physicalOfflineCached == false)
        precondition(snap.items.count == 2)
        let emuItem = snap.items.first { $0.origin.isEmulator }!
        let physItem = snap.items.first { $0.origin.isPhysical }!
        precondition(emuItem.appName == "sketch" && emuItem.isOfflineCached && !emuItem.canOpen)
        precondition(physItem.appName == "journal" && !physItem.isOfflineCached && physItem.canOpen)
        precondition(emuItem.openTarget == .emulator(packageName: "sketch"))
        precondition(physItem.openTarget == .physical(deviceID: physicalKey, packageName: "journal"))
    }

    private static func testOfflinePairedPhysicalPhone() throws {
        let physical = makePhysical(label: "My Violet")
        let emulator = makeEmulator()
        let phones = [physical, emulator]

        // Offline physical phone: Violet tab STILL shows physical phone with offline status (NO QR), Buy Violet stays hidden.
        let tab = DeviceCoexistence.violetTabState(phones: phones, physicalOnline: false)
        precondition(tab == .pairedPhysical(physical, online: false))
        precondition(!tab.showsPairingQR)
        precondition(DeviceCoexistence.shouldShowBuyViolet(phones: phones) == false)

        // Physical phone's last synced catalog is preserved while offline alongside live emulator apps.
        let emuApp = PhoneApp(name: "timer", title: "Timer", bytes: 2048, builtIn: false, runningOnPhone: false)
        let physApp = PhoneApp(name: "notespro", title: "Notes Pro", bytes: 4096, builtIn: false, runningOnPhone: false)
        let snap = CoexistingAppsCatalog.reconcile(
            emulator: .init(origin: .emulator, builds: [], inventory: .synced(deviceID: emulatorKey, apps: [emuApp]), workspace: nil),
            physical: .init(origin: .physical(deviceID: physicalKey, name: physical.displayName), builds: [], inventory: .cachedOffline(deviceID: physicalKey, apps: [physApp]), workspace: nil)
        )
        precondition(snap.physicalOfflineCached == true)
        precondition(snap.emulatorOfflineCached == false)
        precondition(snap.items.count == 2)
        let physItem = snap.items.first { $0.origin.isPhysical }!
        precondition(physItem.origin.displayLabel == "My Violet")
        precondition(physItem.appName == "notespro" && physItem.isOfflineCached && !physItem.canOpen)

        // Even with ONLY an offline physical phone + bundled emulator capability, default build does NOT silently target physical phone.
        precondition(DeviceCoexistence.defaultChatTarget(phones: [physical], hasEmulatorCapability: true) == nil)
        precondition(DeviceCoexistence.explicitSendToVioletTarget(phones: [physical])?.key == physicalKey)
    }

    private static func testEmulatorOnly() throws {
        let emulator = makeEmulator()
        let phones = [emulator]

        // Emulator-only: Violet tab shows pairing QR, Buy Violet visible, default build targets emulator, Send to Violet has no target.
        let tab = DeviceCoexistence.violetTabState(phones: phones, physicalOnline: false)
        precondition(tab == .unpairedShowQR && tab.showsPairingQR)
        precondition(DeviceCoexistence.shouldShowBuyViolet(phones: phones) == true)
        precondition(DeviceCoexistence.defaultChatTarget(phones: phones, hasEmulatorCapability: true)?.key == emulatorKey)
        precondition(DeviceCoexistence.explicitSendToVioletTarget(phones: phones) == nil)
    }

    private static func testSameNameAppsNoConflationAndDistinctOpenRouting() throws {
        let physical = makePhysical()
        let emuCounter = PhoneApp(name: "tapcounter", title: "Tap Counter", bytes: 5000, builtIn: false, runningOnPhone: false)
        let physCounter = PhoneApp(name: "tapcounter", title: "Tap Counter", bytes: 5200, builtIn: false, runningOnPhone: false)

        let snap = CoexistingAppsCatalog.reconcile(
            emulator: .init(origin: .emulator, builds: [], inventory: .synced(deviceID: emulatorKey, apps: [emuCounter]), workspace: nil),
            physical: .init(origin: .physical(deviceID: physicalKey, name: physical.displayName), builds: [], inventory: .synced(deviceID: physicalKey, apps: [physCounter]), workspace: nil)
        )
        precondition(snap.items.count == 2, "Same-name apps on Emulator & Physical Violet must not be conflated")
        let emuItem = snap.items.first { $0.origin.isEmulator }!
        let physItem = snap.items.first { $0.origin.isPhysical }!
        precondition(emuItem.id != physItem.id, "Same-name apps must have distinct IDs")
        precondition(emuItem.origin.displayLabel == "Emulator")
        precondition(physItem.origin.displayLabel == "Violet phone")
        precondition(emuItem.openTarget == .emulator(packageName: "tapcounter"))
        precondition(physItem.openTarget == .physical(deviceID: physicalKey, packageName: "tapcounter"))
    }

    private static func testChatsCoexistenceSeparateStoresAndOwningMutations() throws {
        // Minimal mirror of ChatStore's on-disk chats.json persistence to verify separate per-device
        // stores and owning-store open/rename/delete without pulling SwiftUI/AgentModel into host tests.
        struct SavedLine: Codable, Equatable { let user: Bool; let text: String }
        struct Record: Codable, Equatable { let id: UUID; var title: String; let started: Date; let ended: Date; let lines: [SavedLine] }
        struct Blob: Codable { var chats: [Record]; var since: Date; var mission: String? }

        final class DiskStore {
            let file: URL
            var chats: [Record] = []
            init(folder: URL) {
                file = folder.appendingPathComponent("chats.json")
                if let data = try? Data(contentsOf: file), let blob = try? JSONDecoder().decode(Blob.self, from: data) {
                    chats = blob.chats
                }
            }
            func add(title: String, text: String) -> UUID {
                let id = UUID()
                chats.insert(Record(id: id, title: title, started: Date(), ended: Date(), lines: [SavedLine(user: true, text: text)]), at: 0)
                save()
                return id
            }
            func rename(_ id: UUID, to title: String) {
                if let i = chats.firstIndex(where: { $0.id == id }) { chats[i].title = title; save() }
            }
            func delete(_ id: UUID) {
                chats.removeAll { $0.id == id }
                save()
            }
            private func save() {
                try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
                try? JSONEncoder().encode(Blob(chats: chats, since: Date(), mission: nil)).write(to: file, options: .atomic)
            }
        }

        let fm = FileManager.default
        let tmp = fm.temporaryDirectory.appendingPathComponent("violet-chats-coexist-\(UUID().uuidString)")
        let emuDir = tmp.appendingPathComponent("phones/\(emulatorKey)", isDirectory: true)
        let physDir = tmp.appendingPathComponent("phones/\(physicalKey)", isDirectory: true)
        try fm.createDirectory(at: emuDir, withIntermediateDirectories: true)
        try fm.createDirectory(at: physDir, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: tmp) }

        let emuStore = DiskStore(folder: emuDir)
        let physStore = DiskStore(folder: physDir)

        let emuChatID = emuStore.add(title: "Build a tap counter", text: "Build a tap counter")
        let physChatID = physStore.add(title: "Check my battery on Violet", text: "Check my battery on Violet")

        // Both groups appear separately with clear labels regardless of emulator running/physical online state.
        let groups = CoexistingChatGroups.groups(
            emulator: .init(origin: .emulator, chatIDs: emuStore.chats.map(\.id)),
            physical: .init(origin: .physical(deviceID: physicalKey, name: "Violet phone"), chatIDs: physStore.chats.map(\.id))
        )
        precondition(groups.count == 2)
        precondition(groups[0].label == "Emulator" && groups[0].chatIDs == [emuChatID])
        precondition(groups[1].label == "Violet phone" && groups[1].chatIDs == [physChatID])

        // Renaming in emulator store does NOT touch physical store.
        emuStore.rename(emuChatID, to: "Counter Prototype")
        precondition(emuStore.chats[0].title == "Counter Prototype")
        precondition(physStore.chats[0].title == "Check my battery on Violet")

        // Deleting in emulator store does NOT touch physical store.
        emuStore.delete(emuChatID)
        precondition(emuStore.chats.isEmpty)
        precondition(physStore.chats.count == 1 && physStore.chats[0].id == physChatID)

        // Reloading from disk confirms physical chat store survived intact across emulator start/stop.
        let reloadedPhys = DiskStore(folder: physDir)
        precondition(reloadedPhys.chats.count == 1 && reloadedPhys.chats[0].title == "Check my battery on Violet")
        reloadedPhys.rename(physChatID, to: "Battery Check")
        precondition(DiskStore(folder: physDir).chats[0].title == "Battery Check")
        reloadedPhys.delete(physChatID)
        precondition(DiskStore(folder: physDir).chats.isEmpty)
    }

    private static func testLivePhysicalPhoneVisibilityAndRelaunchPersistence() throws {
        let phones = [makePhysical(), makeEmulator()]

        // Default Mac-created chat/build target stays emulator-first while physical Violet is paired.
        precondition(DeviceCoexistence.defaultChatTarget(phones: phones, hasEmulatorCapability: true)?.key == emulatorKey)

        // Incoming turn on physical Violet triggers live row visibility even when no saved chats exist yet.
        precondition(!DeviceCoexistence.hasLiveDeviceConversation(
            liveLineCount: 0, heard: "", streaming: nil, isWorking: false, hasPersistedLive: false))
        precondition(DeviceCoexistence.hasLiveDeviceConversation(
            liveLineCount: 0, heard: "what is the weather", streaming: nil, isWorking: false, hasPersistedLive: false))
        precondition(DeviceCoexistence.hasLiveDeviceConversation(
            liveLineCount: 2, heard: "", streaming: nil, isWorking: false, hasPersistedLive: false))
        precondition(DeviceCoexistence.hasLiveDeviceConversation(
            liveLineCount: 0, heard: "", streaming: nil, isWorking: false, hasPersistedLive: true))

        // Live row title comes from the phone-originated user turn, falling back to heard speech or device name.
        precondition(DeviceCoexistence.liveDeviceConversationTitle(
            firstUserText: "remind me to buy milk tomorrow",
            firstAnyText: "remind me to buy milk tomorrow",
            heard: "",
            fallbackDeviceName: "Violet phone"
        ) == "Remind me to buy milk tomorrow")
        precondition(DeviceCoexistence.liveDeviceConversationTitle(
            firstUserText: nil,
            firstAnyText: nil,
            heard: "check my calendar",
            fallbackDeviceName: "Violet phone"
        ) == "Check my calendar")
        precondition(DeviceCoexistence.liveDeviceConversationTitle(
            firstUserText: nil,
            firstAnyText: nil,
            heard: "",
            fallbackDeviceName: "Violet phone"
        ) == "Live on Violet phone")

        // Auto-focus rule: focuses physical live chat only when default emulator chat is empty and idle.
        precondition(DeviceCoexistence.shouldAutoFocusIncomingPhysicalChat(
            currentPlaceIsDefault: true, defaultChatIsEmpty: true, defaultDraftIsEmpty: true, hasRunningDefaultBuild: false))
        precondition(!DeviceCoexistence.shouldAutoFocusIncomingPhysicalChat(
            currentPlaceIsDefault: true, defaultChatIsEmpty: false, defaultDraftIsEmpty: true, hasRunningDefaultBuild: false))
        precondition(!DeviceCoexistence.shouldAutoFocusIncomingPhysicalChat(
            currentPlaceIsDefault: true, defaultChatIsEmpty: true, defaultDraftIsEmpty: false, hasRunningDefaultBuild: false))
        precondition(!DeviceCoexistence.shouldAutoFocusIncomingPhysicalChat(
            currentPlaceIsDefault: true, defaultChatIsEmpty: true, defaultDraftIsEmpty: true, hasRunningDefaultBuild: true))
        precondition(!DeviceCoexistence.shouldAutoFocusIncomingPhysicalChat(
            currentPlaceIsDefault: false, defaultChatIsEmpty: true, defaultDraftIsEmpty: true, hasRunningDefaultBuild: false))
    }
}
