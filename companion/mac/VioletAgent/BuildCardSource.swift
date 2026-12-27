import Foundation

/// The single file returned by the writer. Only the app supplies Cargo metadata.
struct BuildCardSource {
    typealias Language = AppLanguagePolicy.Language
    let language: Language
    let package: String
    enum Layout: String { case standard, deadWest, roadkill, west3d }
    var layout: Layout = .standard

    var filename: String {
        if layout == .west3d { return "tools/vulkan/dead-west/app.c" }
        if layout == .deadWest { return "src/dead-west.c" }
        if layout == .roadkill { return "game.js" }
        switch language {
        case .rust: return "main.rs"
        case .python: return "main.py"
        case .c: return "phone.c"
        }
    }

    var label: String { language == .c ? "C" : language.rawValue.capitalized }
    var directory: String { (language == .python ? "python/" : "apps/") + package }
    var entry: String { directory + (language == .rust ? "/src/" : "/") + filename }

    /// Bytes exposed at /apps/NAME and hashed by Phone Twin, after the runtime
    /// expands transport storage and separates the VMF1 permission manifest.
    /// The original artifact remains separately hashed for transfer/build integrity.
    static func twinProgramBytes(raw: Data) -> Data? {
        // Packages/bundles are exposed as archives, not VMF1 single-file programs.
        if raw.starts(with: Data("VGZ1".utf8)) || raw.starts(with: Data([86, 66, 68, 76, 49, 0, 0, 0])) { return raw }
        guard raw.suffix(4) == Data("VMF1".utf8) else { return raw }
        guard raw.count >= 6 else { return nil }
        let trailer = Array(raw.suffix(6)), end = raw.count - 6
        let count = Int(trailer[0]) | (Int(trailer[1]) << 8)
        guard count <= end, String(bytes: raw.dropFirst(end - count).prefix(count), encoding: .utf8) != nil,
              end != 0 || count != 0 else { return nil }
        return Data(raw.prefix(end - count))
    }

    static let rustUIRecipe = """
    The host supplies Cargo.toml with violet.workspace = true. Use only std and violet.
    Actual shipped immediate-mode API:
    App::run(title: &str, state: S, view: impl FnMut(&mut Ui, &mut S));
    ui.card_stat(label: &str, value: &str); // exactly two arguments
    ui.primary_button(label: &str) -> bool;
    ui.button(label: &str) -> bool;
    App has no new() constructor. Buttons return bool; do not pass callbacks to them.
    Put mutations inside if ui.primary_button(...) or if ui.button(...).
    """

    /// Compiled against the shipped SDK by the writer guidance regression.
    static let rustUIExample = """
    use violet::ui::App;
    fn main() {
        App::run("Counter", 0_i32, |ui, count| {
            ui.card_stat("Count", &count.to_string());
            if ui.primary_button("+1") { *count += 1; }
            if ui.button("Reset") { *count = 0; }
        });
    }
    """

    // runtime/open/abi.rs, apps/lib/violet/src/device.rs and tools/vulkan/play-phone/main.c
    static let cUIRecipe = """
    Write one phone.c with int main(void) for AArch64 VioletOS musl. Use libc only.
    Violet has no Linux framebuffer or evdev interface. Use /dev/violet/screen and /dev/violet/events.
    ioctl 0x5601 returns six uint32_t values: width, height, stride in bytes, BGRA8888 format (1),
    buffer count and bytes per buffer. Map buffer 0 shared. Draw opaque 0xFFRRGGBB pixels.
    Present by writing exactly six uint32_t words (x, y, width, height, buffer index, flags)
    to the screen fd. Writing pixel bytes or just changing mapped memory will leave the screen blank.
    Draw immediately, on focus gain and after each state change. Keep controls below the top 72 rows.
    Read 24-byte events. Kind 1 down, 2 move, 3 up, 7 lifecycle (value 1 gained, 2 lost, 3 quit).
    Use pixel coordinates. Render text and numbers yourself. No external libraries or host commands.
    """

    static let cUIExample = """
    #include <stdint.h>
    #include <fcntl.h>
    #include <unistd.h>
    #include <sys/ioctl.h>
    #include <sys/mman.h>
    struct Event { uint64_t time; uint16_t kind, code; int32_t x, y, value; };
    int main(void) {
        int screen = open("/dev/violet/screen", O_RDWR);
        int events = open("/dev/violet/events", O_RDONLY);
        uint32_t info[6] = {0};
        if (screen < 0 || events < 0 || ioctl(screen, 0x5601, info) != 0 || info[3] != 1) return 1;
        uint32_t w = info[0], h = info[1], pitch = info[2] / 4;
        uint32_t *pixels = mmap(NULL, info[5], PROT_READ | PROT_WRITE, MAP_SHARED, screen, 0);
        if (pixels == MAP_FAILED) return 1;
        uint32_t rect[6] = {0, 72, w, h - 72, 0, 0};
        int active = 1, dirty = 1, lit = 0;
        struct Event e;
        for (;;) {
            if (active && dirty) {
                for (uint32_t y = 72; y < h; ++y)
                    for (uint32_t x = 0; x < w; ++x)
                        pixels[y * pitch + x] = lit ? 0xff238050 : 0xff282038;
                if (write(screen, rect, sizeof rect) < 0) return 1;
                dirty = 0;
            }
            if (read(events, &e, sizeof e) != sizeof e) break;
            if (e.kind == 7) {
                if (e.value == 3) break;
                if (e.value == 2) active = 0;
                if (e.value == 1) active = dirty = 1;
            } else if (active && e.kind == 1) {
                lit = !lit;
                dirty = 1;
            }
        }
        return 0;
    }
    """

    static func lastJSONLine(from stdout: String) -> [String: Any]? {
        for rawLine in stdout.split(whereSeparator: \.isNewline).reversed() {
            let trimmed = rawLine.trimmingCharacters(in: .whitespacesAndNewlines)
            guard trimmed.hasPrefix("{"),
                  let data = trimmed.data(using: .utf8),
                  let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
                continue
            }
            return obj
        }
        return nil
    }

    /// agent_build.py reports on stdout. A later process failure invalidates its JSON.
    static func compilerResult(stdout: String, exitCode: Int32) -> (fields: [String: Any], path: String)? {
        guard exitCode == 0, let fields = lastJSONLine(from: stdout),
              fields["ok"] as? Bool == true, let path = fields["path"] as? String, !path.isEmpty
        else { return nil }
        return (fields, path)
    }

    /// Keep the first actual diagnostic and its signature notes, not just a cargo tail.
    static func compilerFeedback(_ text: String) -> String {
        let lines = text.components(separatedBy: "\n")
        let first = lines.firstIndex {
            let line = $0.trimmingCharacters(in: .whitespaces)
            return line.hasPrefix("error[") || line.hasPrefix("error:") || line.hasPrefix("Traceback")
        } ?? 0
        let diagnostic = lines[first...].joined(separator: "\n")
        guard diagnostic.count > 12_000 else { return diagnostic }
        return String(diagnostic.prefix(9_000)) + "\n[intermediate output omitted]\n" + String(diagnostic.suffix(3_000))
    }

    func repairPrompt(_ error: String) -> String {
        var prompt = "The build failed. Return the complete corrected \(filename) only. Keep the app's requested behavior.\n"
        if language == .rust { prompt += Self.rustUIRecipe + "\nWorking API example:\n" + Self.rustUIExample + "\n" }
        if language == .c { prompt += Self.cUIRecipe + "\n" + Self.cUIExample + "\n" }
        return prompt + "Compiler/check diagnostics:\n" + Self.compilerFeedback(error)
    }

    /// A first-launch card must await the same SDK warmup as a phone workspace.
    /// A directory created during setup is not a complete template yet.
    func prepareTemplate(_ template: URL, warm: () async -> Bool) async throws {
        guard await warm() else {
            throw NSError(domain: "VioletBuild", code: 1,
                          userInfo: [NSLocalizedDescriptionKey: "The app workspace could not be prepared."])
        }
        var required = ["build", "pylib/violet.py"]
        if language == .rust { required += ["Cargo.toml", "apps/example/src/main.rs"] }
        guard required.allSatisfy({ FileManager.default.isReadableFile(atPath: template.appendingPathComponent($0).path) }) else {
            throw NSError(domain: "VioletBuild", code: 2,
                          userInfo: [NSLocalizedDescriptionKey: "The app workspace setup is incomplete. Try again."])
        }
    }

    var requiredPaths: [String] {
        switch layout {
        case .west3d: return [entry, directory + "/app.txt", directory + "/manifest.txt"]
        case .standard: return [entry] + (language == .rust ? [directory + "/Cargo.toml"] : [])
        case .deadWest: return [entry, directory + "/build/west.js"]
        case .roadkill: return [entry, directory + "/platform-render.js", directory + "/target-loop.js",
                               directory + "/embed-target.c", directory + "/quickjs/quickjs.c"]
        }
    }

    /// Match the same fixed native-game recipes as agent_build.py. Never invent a phone.c shim.
    static func resolved(package: String, language: Language? = nil, in root: URL) -> Self? {
        resolved(package: package, language: language, contains: {
            FileManager.default.isReadableFile(atPath: root.appendingPathComponent($0).path)
        })
    }

    static func resolved(package: String, language: Language, files: [String: Data]) -> Self? {
        resolved(package: package, language: language, contains: { files[$0] != nil })
    }

    private static func resolved(package: String, language: Language?, contains: (String) -> Bool) -> Self? {
        var candidates = Language.allCases.map { Self(language: $0, package: package) }
        candidates += [Self(language: .c, package: package, layout: .deadWest),
                       Self(language: .c, package: package, layout: .roadkill),
                       Self(language: .c, package: package, layout: .west3d)]
        let matches = candidates.filter { source in
            (language == nil || source.language == language) && source.requiredPaths.allSatisfy(contains)
        }
        guard matches.count == 1 else { return nil }
        return matches[0]
    }

    static func existing(_ package: String, in root: URL) -> Language? {
        resolved(package: package, in: root)?.language
    }

    /// Exact game inputs stored under build/ are source, unlike compiler output.
    static func gameBuildInput(_ relative: String) -> Bool {
        if ["build/west.js", "build/timing.z", "build/bank.ul", "build/textures.h", "build/west_art.h"].contains(relative) { return true }
        let parts = relative.split(separator: "/")
        return parts.count == 3 && parts[0] == "build" && parts[1] == "west-art"
            && !parts[2].hasPrefix(".") && parts[2].hasSuffix(".z")
    }

    func write(_ source: String, title: String, caps: [String], in root: URL, preservingProjectMetadata: Bool = false) throws {
        let fm = FileManager.default
        guard !package.isEmpty, package.count <= 12, package.utf8.allSatisfy({
            (97...122).contains($0) || (48...57).contains($0) || $0 == 45 || $0 == 95
        }) else { throw CocoaError(.fileWriteInvalidFileName) }
        let app = root.appendingPathComponent(directory)
        let file = root.appendingPathComponent(entry)
        try fm.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        if language == .rust && (!preservingProjectMetadata || !fm.fileExists(atPath: app.appendingPathComponent("Cargo.toml").path)) {
            let manifest = """
            [package]
            name = "\(package)"
            version = "0.1.0"
            edition = "2021"

            [dependencies]
            violet.workspace = true
            """
            try manifest.write(to: app.appendingPathComponent("Cargo.toml"), atomically: true, encoding: .utf8)
        }
        try source.write(to: file, atomically: true, encoding: .utf8)
        if !preservingProjectMetadata || !fm.fileExists(atPath: app.appendingPathComponent("app.txt").path) {
            try title.write(to: app.appendingPathComponent("app.txt"), atomically: true, encoding: .utf8)
        }
        let permissions = app.appendingPathComponent("manifest.txt")
        if !caps.isEmpty {
            if preservingProjectMetadata, let existing = try? String(contentsOf: permissions, encoding: .utf8) {
                let lines = existing.split(separator: "\n", omittingEmptySubsequences: false)
                var previous: [String] = []
                var comments: [String] = []
                let kept = lines.filter { line in
                    if line.trimmingCharacters(in: .whitespaces).hasPrefix("caps:"), let colon = line.firstIndex(of: ":") {
                        let body = line[line.index(after: colon)...].split(separator: "#", maxSplits: 1, omittingEmptySubsequences: false)
                        previous += body[0].split(whereSeparator: { $0.isWhitespace }).map(String.init)
                        if body.count > 1 { comments.append("#" + body[1]) }
                        return false
                    }
                    return true
                }
                let merged = Array(Set(previous + caps)).sorted()
                let text = "caps: " + merged.joined(separator: " ") + "\n" + (comments + kept.map(String.init)).joined(separator: "\n")
                try text.write(to: permissions, atomically: true, encoding: .utf8)
            } else {
                try "caps: \(caps.joined(separator: " "))\n".write(to: permissions, atomically: true, encoding: .utf8)
            }
        } else if !preservingProjectMetadata, fm.fileExists(atPath: permissions.path) {
            try fm.removeItem(at: permissions)
        }
    }
}
