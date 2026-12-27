import Foundation

struct BroBuildReceipt: Codable {
    let text: String
    let at: String

    init(installed: Bool, cancelled: Bool, app: String?, now: Date = Date(), previewApp: String? = nil, awaitingApproval: Bool = false) {
        if installed {
            let name = app?.trimmingCharacters(in: .whitespacesAndNewlines).prefix(100) ?? ""
            text = name.isEmpty ? "The phone confirmed the app install." : "Installed \(name) on your phone."
        } else if awaitingApproval, !cancelled {
            text = "Ready. Tap Install on your Violet."
        } else if let previewApp, !cancelled {
            text = "Installed \(previewApp.prefix(100)) in Preview."
        } else if cancelled {
            text = "The app build was stopped. The phone did not confirm an install."
        } else {
            text = "The latest app build ended without a confirmed phone install."
        }
        at = ISO8601DateFormatter().string(from: now)
    }

    func save(to url: URL) throws {
        try JSONEncoder().encode(self).write(to: url, options: .atomic)
    }
}
