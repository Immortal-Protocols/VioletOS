import Foundation

/// One language choice for generated apps and games, regardless of the model or entry point.
enum AppLanguagePolicy {
    enum Language: String, CaseIterable {
        case rust, python, c
    }

    /// An explicit owner choice wins; editing keeps the existing source language otherwise.
    static func choose(requested: Language? = nil, existing: Language? = nil) -> Language {
        requested ?? existing ?? .rust
    }

    /// Conservative detection for build cards. A casual mention is not a language override.
    /// Ambiguous or unsupported choices remain nil so the caller can keep its normal policy.
    static func requested(in text: String) -> Language? {
        let language = "(rust|python|c)(?![a-z0-9_+#])"
        let only = "(?:\\s*[-–—]\\s*only|\\s+only)"
        let app = "(?:[a-z][a-z0-9_-]*\\s+){0,3}(?:app|game|version|implementation|source)\\b"
        let patterns = [
            "^\\s*" + language + "(?:" + only + ")?\\s*(?:please)?[.!]?\\s*$",
            "^\\s*(?:an?\\s+)?" + language + only + "\\s+" + app,
            "\\b(?:use|using)\\s+(?:the\\s+)?" + language,
            "\\b(?:write|build|make|create|implement|rewrite|convert|port|code|program|develop)\\b[^.!?;\\n]{0,100}?\\b(?:in|using|with|to)\\s+(?:the\\s+)?" + language,
            "\\b(?:want|need|would like|write|build|make|create|implement)\\b[^.!?;\\n]{0,60}?\\b" + language + "(?:" + only + ")?\\s+" + app,
        ]
        let range = NSRange(text.startIndex..., in: text)
        var choices = Set<String>()
        for pattern in patterns {
            guard let regex = try? NSRegularExpression(pattern: pattern, options: .caseInsensitive) else { continue }
            for match in regex.matches(in: text, range: range) {
                guard let whole = Range(match.range, in: text), let capture = Range(match.range(at: 1), in: text) else { continue }
                // "Don't use Python" is not a request for Python. Start again after a clause boundary.
                let prefix = text[..<whole.lowerBound].split(whereSeparator: { ".!?;\n".contains($0) }).last.map(String.init) ?? ""
                if prefix.range(of: #"(?:\bnot|\bnever|\bdon['’]t|\bavoid)\s*$"#,
                                options: [.regularExpression, .caseInsensitive]) != nil { continue }
                if text[whole].range(of: #"^(?:use|using)\b"#, options: [.regularExpression, .caseInsensitive]) != nil,
                   prefix.range(of: #"\b(?:i|we|they|he|she)(?:\s+am|['’]m|\s+are)?\s*$"#,
                                options: [.regularExpression, .caseInsensitive]) != nil { continue }
                choices.insert(text[capture].lowercased())
                let tail = String(text[capture.upperBound...])
                if let alternatives = try? NSRegularExpression(pattern: "^(?:" + only + ")?\\s*(?:or|and|/|,)\\s*" + language, options: .caseInsensitive),
                   let alternative = alternatives.firstMatch(in: tail, range: NSRange(tail.startIndex..., in: tail)),
                   let other = Range(alternative.range(at: 1), in: tail) {
                    choices.insert(tail[other].lowercased())
                }
            }
        }
        guard choices.count == 1, let choice = choices.first else { return nil }
        return Language(rawValue: choice)
    }

    static let instruction = """
    App and game language: use Rust for new apps and games unless the user explicitly requests Python or C. \
    When editing an existing app or game, preserve its source language and package name unless the user explicitly \
    asks to change them. Honor an explicit Rust, Python or C request. Inspect existing source before choosing its \
    language; do not infer it from the title or model. A build or tool failure is not permission to switch languages. \
    If the requested language cannot be built on the target, explain the limitation instead of silently substituting another.
    """

    static let buildSummary = "Build a workspace app or game for VioletOS inside a managed workspace. New projects default to Rust; honor an explicit Python or C request, and preserve existing source language when editing."
    static let languageHint = "Optional source-language hint (rust, python or c). New apps and games default to rust; an explicit user choice overrides the default. Preserve existing source language when editing unless the user requests a change. This hint does not convert source."
}
