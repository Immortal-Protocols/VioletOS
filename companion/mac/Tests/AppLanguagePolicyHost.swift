// No app process, model, toolchain or device is started by this policy test.
@main
enum AppLanguagePolicyHost {
    static func main() {
        typealias Policy = AppLanguagePolicy
        precondition(Policy.choose() == .rust, "new apps and games default to Rust")
        for existing in Policy.Language.allCases {
            precondition(Policy.choose(existing: existing) == existing,
                         "edits preserve every supported source language")
            for requested in Policy.Language.allCases {
                precondition(Policy.choose(requested: requested, existing: existing) == requested,
                             "explicit owner choice overrides existing source language")
            }
        }
        for requested in Policy.Language.allCases {
            precondition(Policy.choose(requested: requested) == requested,
                         "explicit owner choice overrides the new-project default")
        }
        precondition(Policy.Language(rawValue: "javascript") == nil,
                     "unsupported language is not silently mapped to Rust")
        for (text, expected) in [
            ("Write a counter in C.", Policy.Language.c),
            ("Build this game using Rust", .rust),
            ("Please use Python for the app", .python),
            ("Rewrite it in C please", .c),
            ("I would like a Python app", .python),
            ("Make a C game", .c),
            ("Build a Python counter app", .python),
            ("Build a Python-only counter app", .python),
            ("Python-only counter app", .python),
            ("A Python-only counter app (package plumtap) that starts at zero and adds one per tap on a large +1 button", .python),
            ("Python-only", .python),
            ("Python only app", .python),
            ("Make a PYTHON–ONLY app", .python),
            ("Create a C-only game", .c),
            ("Rust-only implementation", .rust),
            ("Don't build a Python-only app; use C", .c),
            ("C please", .c),
            ("Don't use Python; use Rust", .rust),
        ] {
            precondition(Policy.requested(in: text) == expected, "explicit request: \(text)")
        }
        for text in ["A counter for learning Python", "Count the letter C", "Rust is fast",
                     "Write it in C++", "Use C#", "Don't use Python", "Do not use Rust",
                     "Use Python or Rust", "Use Python-only or Rust", "Build a Python-only or C app",
                     "Don't use Python-only", "Do not build a Python-only app", "Never create a Python-only app",
                     "Avoid Python-only apps", "Python-only tools are useful", "The Python-only app was slow",
                     "Build a counter app", "The Python version was slow",
                     "I use Python at work", "I am using Rust for another project"] {
            precondition(Policy.requested(in: text) == nil, "not an unambiguous supported request: \(text)")
        }
        print("AppLanguagePolicyHost: all checks passed")
    }
}
