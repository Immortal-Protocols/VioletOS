// Pure coexistence rules for using a physical Violet phone alongside the local VioletOS emulator:
// - Violet tab always represents the physical Violet (offline status if paired, QR only if no physical Violet is saved).
// - Buy Violet visibility depends strictly on whether a physical Violet is paired.
// - Default build & test target is the emulator; work stays local unless the user explicitly chooses "Send to Violet".
// - Your Apps shows both devices' apps with clear origin, preserved offline caches, no same-name conflation,
//   and per-device open/send routing.
// - Chats shows both devices' saved chat histories in separate labeled groups, keeping stores separate and
//   routing open/rename/delete to each chat's owning store.
// Foundation only so Tests/DeviceCoexistenceHost.swift checks all of it directly.
import Foundation

/// Where an app, build, or saved chat lives.
enum DeviceOrigin: Hashable, Codable {
    case emulator
    case physical(deviceID: String, name: String)

    var storageKey: String {
        switch self {
        case .emulator: return "emulator"
        case .physical(let deviceID, _): return "physical:\(deviceID)"
        }
    }

    var displayLabel: String {
        switch self {
        case .emulator: return "Emulator"
        case .physical(_, let name): return name
        }
    }

    var isEmulator: Bool {
        if case .emulator = self { return true }
        return false
    }

    var isPhysical: Bool { !isEmulator }

    var deviceID: String? {
        switch self {
        case .emulator: return nil
        case .physical(let id, _): return id
        }
    }
}

/// Action routing for opening an app from the unified Your Apps catalog.
enum AppOpenTarget: Equatable {
    case emulator(packageName: String)
    case physical(deviceID: String, packageName: String)
}

/// Violet tab state: strictly tied to physical Violet pairing, never replaced by the emulator.
enum VioletTabState: Equatable {
    case unpairedShowQR
    case pairedPhysical(PairedPhone, online: Bool)

    var showsPairingQR: Bool {
        if case .unpairedShowQR = self { return true }
        return false
    }
}

/// Coexistence policy helpers shared by HostModel, Sidebar, Your Apps, and Chats.
enum DeviceCoexistence {
    /// The paired physical Violet phone (primary physical phone first, else first physical phone).
    static func physicalPhone(in phones: [PairedPhone]) -> PairedPhone? {
        phones.first { !$0.isEmulator && $0.isPrimary == true }
            ?? phones.first { !$0.isEmulator }
    }

    /// The paired local VioletOS emulator, if any.
    static func emulatorPhone(in phones: [PairedPhone]) -> PairedPhone? {
        phones.first { $0.isEmulator }
    }

    /// Violet tab always shows the physical Violet (including offline status when paired),
    /// and shows a pairing QR only when no physical Violet is saved.
    static func violetTabState(phones: [PairedPhone], physicalOnline: Bool) -> VioletTabState {
        if let physical = physicalPhone(in: phones) {
            return .pairedPhysical(physical, online: physicalOnline)
        }
        return .unpairedShowQR
    }

    /// Buy Violet visibility is tied strictly to physical phone pairing.
    static func shouldShowBuyViolet(phones: [PairedPhone]) -> Bool {
        BuyVioletVisibility.shouldShow(phones: phones)
    }

    /// Default chat/build/test target:
    /// - Always prefers the local emulator when an emulator is paired (even if currently stopped,
    ///   so stopping the emulator NEVER silently routes builds to the physical phone).
    /// - When no emulator is paired yet but the app has emulator capability, returns nil so chat
    ///   boots & provisions the emulator instead of silently targeting a paired physical phone.
    /// - Falls back to the physical phone only when no emulator capability exists at all.
    static func defaultChatTarget(phones: [PairedPhone], hasEmulatorCapability: Bool) -> PairedPhone? {
        if let emu = emulatorPhone(in: phones) {
            return emu
        }
        if hasEmulatorCapability {
            return nil
        }
        return physicalPhone(in: phones)
    }

    /// Explicit "Send to Violet" target: always the paired physical Violet, never the emulator.
    static func explicitSendToVioletTarget(phones: [PairedPhone]) -> PairedPhone? {
        physicalPhone(in: phones)
    }

    /// True when an incoming turn on the paired physical Violet should automatically focus
    /// that phone's live chat view on the Mac. Focuses only when the user is sitting in an
    /// empty, idle default (emulator) chat so active emulator work is never interrupted.
    static func shouldAutoFocusIncomingPhysicalChat(
        currentPlaceIsDefault: Bool,
        defaultChatIsEmpty: Bool,
        defaultDraftIsEmpty: Bool,
        hasRunningDefaultBuild: Bool
    ) -> Bool {
        currentPlaceIsDefault && defaultChatIsEmpty && defaultDraftIsEmpty && !hasRunningDefaultBuild
    }

    /// Whether a non-default device group (such as the paired physical Violet while the emulator
    /// is the default target) should display a live conversation row at the top of its chat group.
    static func hasLiveDeviceConversation(
        liveLineCount: Int,
        heard: String,
        streaming: String?,
        isWorking: Bool,
        hasPersistedLive: Bool
    ) -> Bool {
        liveLineCount > 0
            || !heard.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            || !(streaming?.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ?? true)
            || isWorking
            || hasPersistedLive
    }

    /// Sidebar title for a live device conversation row.
    static func liveDeviceConversationTitle(
        firstUserText: String?,
        firstAnyText: String?,
        heard: String,
        fallbackDeviceName: String
    ) -> String {
        for raw in [firstUserText, firstAnyText, heard] {
            guard let raw else { continue }
            let words = raw.split(separator: " ").prefix(7).joined(separator: " ")
            let trimmed = words.trimmingCharacters(in: .punctuationCharacters.union(.whitespacesAndNewlines))
            if !trimmed.isEmpty {
                return trimmed.prefix(1).uppercased() + trimmed.dropFirst()
            }
        }
        return "Live on \(fallbackDeviceName)"
    }
}

/// Unified Your Apps catalog reconciling both emulator and physical Violet inventories
/// without conflating same-name apps and while preserving each device's offline cache.
enum CoexistingAppsCatalog {
    struct DeviceSource {
        let origin: DeviceOrigin
        let builds: [YourAppsCatalog.BuildInput]
        let inventory: PhoneAppInventory
        let workspace: URL?
    }

    struct Item: Identifiable, Equatable {
        /// Scoped globally by device origin so same-name apps on Emulator & Physical Violet stay distinct.
        let id: String
        let rawEntryID: String
        let origin: DeviceOrigin
        let entry: YourAppsCatalog.Entry
        let isOfflineCached: Bool
        let canOpen: Bool

        var appName: String? { entry.appName }

        var openTarget: AppOpenTarget? {
            guard let pkg = appName, !pkg.isEmpty else { return nil }
            switch origin {
            case .emulator:
                return .emulator(packageName: pkg)
            case .physical(let deviceID, _):
                return .physical(deviceID: deviceID, packageName: pkg)
            }
        }
    }

    struct Snapshot: Equatable {
        let items: [Item]
        let emptyState: YourAppsCatalog.EmptyState
        let emulatorOfflineCached: Bool
        let physicalOfflineCached: Bool
    }

    static func scopedID(origin: DeviceOrigin, entryID: String) -> String {
        "\(origin.storageKey)::\(entryID)"
    }

    static func reconcile(emulator: DeviceSource?, physical: DeviceSource?) -> Snapshot {
        var combined: [Item] = []
        var emulatorSnap: YourAppsCatalog.Snapshot?
        var physicalSnap: YourAppsCatalog.Snapshot?

        if let emulator {
            let snap = YourAppsCatalog.reconcile(
                builds: emulator.builds,
                inventory: emulator.inventory,
                workspace: emulator.workspace
            )
            emulatorSnap = snap
            for entry in snap.entries {
                combined.append(Item(
                    id: scopedID(origin: emulator.origin, entryID: entry.id),
                    rawEntryID: entry.id,
                    origin: emulator.origin,
                    entry: entry,
                    isOfflineCached: snap.isOfflineCached,
                    canOpen: snap.canOpenOnPhone
                ))
            }
        }

        if let physical {
            let snap = YourAppsCatalog.reconcile(
                builds: physical.builds,
                inventory: physical.inventory,
                workspace: physical.workspace
            )
            physicalSnap = snap
            for entry in snap.entries {
                combined.append(Item(
                    id: scopedID(origin: physical.origin, entryID: entry.id),
                    rawEntryID: entry.id,
                    origin: physical.origin,
                    entry: entry,
                    isOfflineCached: snap.isOfflineCached,
                    canOpen: snap.canOpenOnPhone
                ))
            }
        }

        let emptyState: YourAppsCatalog.EmptyState
        if !combined.isEmpty {
            emptyState = .none
        } else if emulatorSnap?.emptyState == .syncing || physicalSnap?.emptyState == .syncing {
            emptyState = .syncing
        } else if emulatorSnap?.emptyState == .unavailable || physicalSnap?.emptyState == .unavailable {
            emptyState = .unavailable
        } else {
            emptyState = .nothingYet
        }

        return Snapshot(
            items: combined,
            emptyState: emptyState,
            emulatorOfflineCached: emulatorSnap?.isOfflineCached ?? false,
            physicalOfflineCached: physicalSnap?.isOfflineCached ?? false
        )
    }
}

/// Separate labeled chat history groups for coexistence under Sidebar -> Chats.
struct CoexistingChatGroup: Identifiable, Equatable {
    let id: String
    let origin: DeviceOrigin
    let label: String
    let chatIDs: [UUID]
}

/// Pure store-ownership coordinator for saved chat groups (Foundation-only for host tests).
enum CoexistingChatGroups {
    struct StoreSlice {
        let origin: DeviceOrigin
        let chatIDs: [UUID]
    }

    /// Build separate labeled groups for Emulator and Physical Violet whenever each has saved chats
    /// (preserving both regardless of emulator running state or physical phone online state).
    static func groups(emulator: StoreSlice?, physical: StoreSlice?) -> [CoexistingChatGroup] {
        var out: [CoexistingChatGroup] = []
        if let emulator, !emulator.chatIDs.isEmpty {
            out.append(CoexistingChatGroup(
                id: emulator.origin.storageKey,
                origin: emulator.origin,
                label: emulator.origin.displayLabel,
                chatIDs: emulator.chatIDs
            ))
        }
        if let physical, !physical.chatIDs.isEmpty {
            out.append(CoexistingChatGroup(
                id: physical.origin.storageKey,
                origin: physical.origin,
                label: physical.origin.displayLabel,
                chatIDs: physical.chatIDs
            ))
        }
        return out
    }
}
