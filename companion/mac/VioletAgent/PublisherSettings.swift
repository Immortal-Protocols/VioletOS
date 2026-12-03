import SwiftUI
import UniformTypeIdentifiers

struct PublisherSettings: View {
    @EnvironmentObject var model: AgentModel
    @State private var retire = false
    @State private var scan = false
    @State private var code = ""
    @State private var key = ""
    @State private var revision = ""
    @State private var message = ""
    @State private var busy = false
    @State private var pick = false

    var body: some View {
        Section("App publishing") {
            Button("Link with paired phone") { model.requestPublisherLink() }
                .disabled(!model.online)
            if !model.publisherMessage.isEmpty { Text(model.publisherMessage) }
            SecureField("Paper recovery code", text: $code)
            Button("Scan recovery card…") { scan = true }
            Button("Link with paper code") {
                let entered = code.trimmingCharacters(in: .whitespacesAndNewlines)
                code = ""
                run {
                    try await Publisher.shared.link(code: entered)
                    return "This Mac is linked."
                }
            }.disabled(code.isEmpty)
            Button("Show workspace usage") { run { try await Publisher.shared.usage() } }
            TextField("Backend app key", text: $key)
            TextField("Expected revision (optional)", text: $revision)
            Button("Publish JavaScript module…") { pick = true }
                .disabled(!validKey || !validRevision)
            Button("Retire backend…", role: .destructive) { retire = true }.disabled(!validKey || !validRevision)
            if !message.isEmpty { Text(message).textSelection(.enabled) }
        }
        .disabled(busy)
        .confirmationDialog("Retire the published backend for " + key + "?", isPresented: $retire) {
            Button("Retire backend", role: .destructive) {
                run {
                    let release = try await Publisher.shared.publish(key: key, source: nil, revision: Int(revision))
                    return "Retired at revision " + String(release.revision)
                }
            }
        }
        .sheet(isPresented: $scan) {
            ScannerView(recovery: true, onCode: { value in code = value; scan = false }, onCancel: { scan = false })
        }
        .onDisappear { code = "" }
        .fileImporter(isPresented: $pick, allowedContentTypes: [.javaScript, .plainText]) { result in
            guard case .success(let url) = result else { return }
            run {
                let scoped = url.startAccessingSecurityScopedResource()
                defer { if scoped { url.stopAccessingSecurityScopedResource() } }
                let source = try String(contentsOf: url, encoding: .utf8)
                let release = try await Publisher.shared.publish(key: key, source: source, revision: Int(revision))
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
