import SwiftUI

struct RoseInstructionFields: Codable, Equatable {
    var style = ""
    var followUp = ""
    var workflow = ""

    var valid: Bool {
        [style, followUp, workflow].allSatisfy { !$0.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && $0.count <= 12_000 }
    }
}

struct RoseInstructionSnapshot: Decodable, Equatable {
    let sections: RoseInstructionFields
    let effective: String
    let local: String
    let runtime: String?
    let tools: [String]

    static func profile(repo: URL, profile: URL, name: String, operation: [String: Any]) throws -> Self {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/bin/python3")
        process.arguments = ["-I", "-B", repo.appendingPathComponent("companion/mac/violet_rose/instructions.py").path, profile.path, name]
        let input = Pipe(), output = Pipe()
        process.standardInput = input
        process.standardOutput = output
        try process.run()
        try input.fileHandleForWriting.write(contentsOf: JSONSerialization.data(withJSONObject: operation))
        try input.fileHandleForWriting.close()
        let data = output.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        if let error = (try? JSONDecoder().decode([String: String].self, from: data))?["error"] {
            throw NSError(domain: "RoseInstructions", code: 1, userInfo: [NSLocalizedDescriptionKey: error])
        }
        return try JSONDecoder().decode(Self.self, from: data)
    }
}

struct RoseInstructionSection: View {
    @EnvironmentObject var model: AgentModel
    @State private var draft = RoseInstructionFields()
    var body: some View {
        Section("Rose’s instructions") {
            if let snapshot = model.roseInstructions {
                editor("Speaking style", $draft.style)
                editor("Follow-up behavior", $draft.followUp)
                editor("App search and building", $draft.workflow)
                HStack {
                    Button("Save for next conversation") { model.saveRoseInstructions(draft) }
                        .disabled(draft == snapshot.sections || !draft.valid)
                    Button("Restore defaults") {
                        draft = snapshot.sections
                        model.saveRoseInstructions(nil)
                    }
                }
                DisclosureGroup(snapshot.runtime == nil ? "Saved conversation instructions" : "Effective conversation instructions") {
                    Text(snapshot.effective).textSelection(.enabled)
                }
                DisclosureGroup("Effective local voice instructions") {
                    Text(snapshot.local).textSelection(.enabled)
                }
                DisclosureGroup("Runtime-controlled rules and tools") {
                    if let runtime = snapshot.runtime {
                        Text(runtime).textSelection(.enabled)
                        Text(snapshot.tools.joined(separator: ", ")).textSelection(.enabled)
                    } else {
                        Text("The active permission rules and tools appear when Rose starts.")
                    }
                }
            }
            if let error = model.roseInstructionError { Text(error).foregroundStyle(.red) }
        }
        .onAppear {
            if let current = model.roseInstructions { draft = current.sections }
            model.refreshRoseInstructions()
        }
        .onChange(of: model.roseInstructions?.sections) { _, value in if let value { draft = value } }
    }

    @ViewBuilder private func editor(_ label: String, _ value: Binding<String>) -> some View {
        Text(label)
        TextEditor(text: value).frame(minHeight: 65).accessibilityLabel(label)
    }
}
