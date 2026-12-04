import SwiftUI
import UniformTypeIdentifiers

struct PublisherSettings: View {
    @EnvironmentObject var model: AgentModel
    @State private var retire = false
    @State private var key = ""
    @State private var revision = ""
    @State private var message = ""
    @State private var busy = false
    @State private var pick = false

    var body: some View {
        Section("App publishing") {
            Text(model.publisherAvailable ? "Publishing with the connected phone." : "Connect a phone provisioned for Chariot publishing.")
            Button("Show workspace usage") { run { try await model.publisher.usage() } }
            TextField("Backend app key", text: $key)
            TextField("Expected revision (optional)", text: $revision)
            Button("Publish JavaScript module…") { pick = true }
                .disabled(!validKey || !validRevision)
            Button("Retire backend…", role: .destructive) { retire = true }.disabled(!validKey || !validRevision)
            if !message.isEmpty { Text(message).textSelection(.enabled) }
        }
        .disabled(busy || !model.publisherAvailable)
        .confirmationDialog("Retire the published backend for " + key + "?", isPresented: $retire) {
            Button("Retire backend", role: .destructive) {
                run {
                    let release = try await model.publisher.publish(key: key, source: nil, revision: Int(revision))
                    return "Retired at revision " + String(release.revision)
                }
            }
        }
        .fileImporter(isPresented: $pick, allowedContentTypes: [.javaScript, .plainText]) { result in
            guard case .success(let url) = result else { return }
            run {
                let scoped = url.startAccessingSecurityScopedResource()
                defer { if scoped { url.stopAccessingSecurityScopedResource() } }
                let source = try String(contentsOf: url, encoding: .utf8)
                let release = try await model.publisher.publish(key: key, source: source, revision: Int(revision))
                return "Revision \(release.revision) · \(release.url)"
            }
        }
    }

    private var validRevision: Bool { revision.isEmpty || (Int(revision) ?? -1) >= 0 }

    private var validKey: Bool {
        key.range(of: #"^[a-zA-Z0-9_-]{1,80}$"#, options: .regularExpression) != nil
    }

    private func run(_ operation: @escaping @MainActor () async throws -> String) {
        busy = true
        Task { @MainActor in
            defer { busy = false }
            do { message = try await operation() }
            catch { message = error.localizedDescription }
        }
    }
}
