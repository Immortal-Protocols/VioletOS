// Phone apps' questions answered by Codex (AppModel.swift): the builder's
// ChatGPT sign-in, or its local provider. Apart from AppModel.swift so the
// host test (Tests/AppModelHost.swift) builds that file alone.
import Foundation

/// Codex (the builder's sign-in or its local provider), in a process of its
/// own: a read-only sandbox, no tools, a fresh ephemeral thread per question.
final class CodexAnswerer: AppAnswerer {
    private let codex: Codex
    private var ready = false
    private var waiting: [() -> Void] = []
    private var failed: String?
    var label: String { "Codex (\(codex.model))" }

    init(login: CodexLogin, provider: LocalCodexProvider?, workspace: URL, log: @escaping (String) -> Void) {
        try? FileManager.default.createDirectory(at: workspace, withIntermediateDirectories: true)
        codex = Codex("apps", workspace: workspace, instructions: AppModelText.instructions, tools: [], sandbox: "read-only", effort: "low")
        codex.onLog = log
        codex.start(login: login, provider: provider, account: { _ in }, ready: { [weak self] error in
            guard let self else { return }
            self.ready = error == nil
            self.failed = error
            let w = self.waiting
            self.waiting.removeAll()
            w.forEach { $0() }
        })
    }

    func answer(_ q: AppQuestion, done: @escaping (Result<String, AppModelError>) -> Void) -> () -> Void {
        var cancelled = false
        let run = { [weak self] in
            guard let self, !cancelled else { return }
            guard self.ready else {
                return done(.failure(AppModelError(code: "unavailable", message: self.failed ?? "Codex is not ready.")))
            }
            var input: [[String: Any]] = [["type": "text", "text": AppModelText.system(q) + "\n\n---\n\n" + q.prompt]]
            for image in q.images {
                input.append(["type": "image", "url": "data:\(image.mime);base64,\(image.data.base64EncodedString())"])
            }
            let schema = q.schema.flatMap { AppModelText.strict($0) ? $0 : nil }
            self.codex.ask(input, schema: schema) { text, error in
                guard !cancelled else { return }
                if let text { done(.success(text)) } else { done(.failure(AppModelError(code: "failed", message: error ?? "Codex did not answer."))) }
            }
        }
        if ready || failed != nil { run() } else { waiting.append(run) }
        return { [weak self] in
            cancelled = true
            self?.codex.interrupt()
        }
    }

    func stop() { codex.stop() }
}
