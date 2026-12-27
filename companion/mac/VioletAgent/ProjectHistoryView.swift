import Foundation
import SwiftUI

/// The sheet can only read versions and restore source. It has no build, install or save-data capability.
@MainActor
final class ProjectHistoryPresentation: ObservableObject {
    typealias Load = (String) throws -> ProjectSourceRestore.Versions
    typealias Restore = (UUID, String, String) throws -> ProjectSourceRestore.Versions
    static let confirmation = "This changes the project on your Mac. Your installed app and saved progress stay as they are."
    static let restoredMessage = "Source restored. Build to update the app."

    @Published private(set) var versions: ProjectSourceRestore.Versions?
    @Published private(set) var selectedCheckpoint: String?
    @Published private(set) var busy = false
    @Published private(set) var error: String?
    @Published private(set) var message: String?
    private let buildID: String
    private let load: Load
    private let restore: Restore

    init(buildID: String, load: @escaping Load, restore: @escaping Restore) {
        self.buildID = buildID; self.load = load; self.restore = restore
    }

    var canRestore: Bool {
        guard !busy, let versions, let selectedCheckpoint else { return false }
        return selectedCheckpoint != versions.currentCheckpoint && versions.versions.contains { $0.checkpoint == selectedCheckpoint }
    }

    func select(_ checkpoint: String) {
        guard !busy, let versions, checkpoint != versions.currentCheckpoint,
              versions.versions.contains(where: { $0.checkpoint == checkpoint }) else { return }
        selectedCheckpoint = checkpoint
    }

    func reload() async {
        guard !busy else { return }
        busy = true; error = nil; message = nil
        let load = self.load, buildID = self.buildID
        let result = await Task.detached(priority: .userInitiated) { Result { try load(buildID) } }.value
        switch result {
        case .success(let list): versions = list; selectedCheckpoint = nil
        case .failure(let failure): error = failure.localizedDescription
        }
        busy = false
    }

    /// Called only by the confirmation's Restore project button.
    func restoreSelected() async {
        guard canRestore, let versions, let checkpoint = selectedCheckpoint else { return }
        busy = true; error = nil; message = nil
        let restore = self.restore, projectID = versions.projectID, expected = versions.currentCheckpoint
        let result = await Task.detached(priority: .userInitiated) { Result { try restore(projectID, checkpoint, expected) } }.value
        switch result {
        case .success(let list):
            self.versions = list; selectedCheckpoint = nil; message = Self.restoredMessage
        case .failure(let failure):
            // Refresh after a conflict or changed source; never retry the restore automatically.
            let explanation = failure.localizedDescription
            busy = false
            await reload()
            error = explanation
        }
        busy = false
    }
}

@MainActor
struct ProjectHistoryView: View {
    @Environment(\.dismiss) private var dismiss
    @StateObject private var model: ProjectHistoryPresentation
    @State private var confirming = false

    init(buildID: String, load: @escaping ProjectHistoryPresentation.Load, restore: @escaping ProjectHistoryPresentation.Restore) {
        _model = StateObject(wrappedValue: ProjectHistoryPresentation(buildID: buildID, load: load, restore: restore))
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text(model.versions?.title ?? "Project history").font(.title2.weight(.semibold))
            Text("Versions of the source on your Mac.").foregroundStyle(.secondary)
            if let list = model.versions, !list.versions.isEmpty {
                ScrollView {
                    VStack(spacing: 8) {
                        ForEach(Array(list.versions.indices), id: \.self) { index in
                            let version = list.versions[index]
                            let current = version.checkpoint == list.currentCheckpoint
                            Button { model.select(version.checkpoint) } label: {
                                HStack(spacing: 12) {
                                    Image(systemName: model.selectedCheckpoint == version.checkpoint ? "checkmark.circle.fill" : "circle")
                                    VStack(alignment: .leading, spacing: 4) {
                                        Text("Version \(list.versions.count - index)").font(.body.weight(.medium))
                                        Text(version.createdAt.formatted(.dateTime.month(.abbreviated).day().year().hour().minute().second()))
                                            .font(.caption).foregroundStyle(.secondary)
                                        Text(version.restoredFrom == nil ? "Built source" : "Restored source")
                                            .font(.caption).foregroundStyle(.secondary)
                                    }
                                    Spacer()
                                    if current { Text("Current").font(.caption.weight(.medium)).foregroundStyle(.secondary) }
                                }
                                .padding(12).contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                            .background(model.selectedCheckpoint == version.checkpoint ? Color.accentColor.opacity(0.12) : Color.secondary.opacity(0.06), in: RoundedRectangle(cornerRadius: 10))
                            .disabled(current || model.busy)
                            .accessibilityIdentifier("project_history.version.\(version.checkpoint)")
                        }
                    }
                }
            } else if !model.busy, model.error == nil {
                Text("No source versions yet.").foregroundStyle(.secondary)
                Spacer()
            }
            if model.busy { ProgressView(model.versions == nil ? "Loading versions" : "Updating project").controlSize(.small) }
            if let error = model.error {
                Text(error).foregroundStyle(.red).textSelection(.enabled)
                    .accessibilityIdentifier("project_history.error")
            }
            if let message = model.message {
                Text(message).foregroundStyle(.secondary)
                    .accessibilityIdentifier("project_history.restored")
            }
            HStack {
                if model.error != nil { Button("Refresh") { Task { await model.reload() } }.disabled(model.busy) }
                Spacer()
                Button("Done") { dismiss() }.keyboardShortcut(.cancelAction)
                Button("Restore project") { confirming = true }
                    .buttonStyle(.borderedProminent).disabled(!model.canRestore)
                    .accessibilityIdentifier("project_history.restore")
            }
        }
        .padding(24).frame(width: 480, height: 470)
        .task { await model.reload() }
        .confirmationDialog("Restore project?", isPresented: $confirming, titleVisibility: .visible) {
            Button("Restore project") { Task { await model.restoreSelected() } }
                .accessibilityIdentifier("project_history.confirm_restore")
            Button("Cancel", role: .cancel) {}
        } message: {
            Text(ProjectHistoryPresentation.confirmation)
        }
    }
}
