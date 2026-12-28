// Host test for the OS Store's work on this Mac: OSStoreHost.swift with a stand-in for tools/os_store.py in a
// checkout of its own, against what a phone says (apps/open/agent/src/store.rs).
import Foundation

private struct Failure: Error, CustomStringConvertible { let description: String }
private func check(_ ok: Bool, _ what: String) throws { if !ok { throw Failure(description: what) } }
private let fm = FileManager.default

/// Lets the main queue work until `done`, at most 20 s.
private func wait(_ what: String, _ done: () -> Bool) throws {
    let end = Date().addingTimeInterval(20)
    while !done() {
        guard Date() < end else { throw Failure(description: "timed out: \(what)") }
        RunLoop.main.run(until: Date().addingTimeInterval(0.01))
    }
}

private let tool = #"""
import json, sys, time
from pathlib import Path
root = Path(__file__).resolve().parents[1]
a = sys.argv[1:]
(root / "calls").open("a").write(json.dumps(a) + "\n")
opt = lambda n: a[a.index(n) + 1]
say = lambda **o: print(json.dumps(o), flush=True)
mode = (root / "mode").read_text()
def about(d):
    j = json.loads((d / "violet.json").read_text())
    return dict(j, id=d.name, picture=str(d / "phone.png") if (d / "phone.png").is_file() else "", pictures=[dict(name=p.name, path=str(p)) for p in sorted(d.glob("phone*.png"), key=lambda p: len(p.name))], repo=(d / "repo").read_text() if (d / "repo").is_file() else "")
if a[0] == "made":
    m = Path(opt("--made")); say(made=[about(d) for d in sorted(m.iterdir())] if m.is_dir() else [])
elif a[0] == "build":
    wanted = json.loads(Path(opt("--list")).read_text())["changes"]
    say(pct=8, step="fetch", message="Putting them together")
    if mode == "conflict":
        say(error="Snow and Rain change the same place, so they do not fit together.", conflict=["Snow", "Rain"]); sys.exit(1)
    while mode == "wait": time.sleep(.02)
    say(pct=60, step="build", message="Building the apps")
    name = "list-" + "-".join(c["repo"].split("/")[1] for c in wanted)
    files = {f: str(root / f) for f in (["owner-os.img"] if opt("--target") == "fogona" else ["initfs.cpio", "qemu64.bin", "qemu64.json"])}
    say(pct=100, step="phone", id=name, version=int(opt("--version")) if "--version" in a else 0, files=files, cached=False, seconds=1,
        warnings=["No cellular data: /x/ipa.tar is missing.", "No fingerprint unlock: the build has no --fp-service."] if opt("--target") == "fogona" else [])
elif a[0] == "mod":
    if "ann/gone" in a: say(error="ann/gone could not be found. Is this Mac online?"); sys.exit(1)
    into = Path(opt("--into")); into.mkdir(parents=True); mine = a[1] != "--into"
    say(ok=True, folder=str(into), base="b", **(dict(name="Snow", line="It snows", files=["apps/x.rs"], category="Fun", part="home", sign="flake", show=["wait 1"]) if mine else {}))
elif a[0] == "save":
    if opt("--name") == "x" * 25: say(error='violet.json: "name" has more than 24 letters.'); sys.exit(1)
    d = Path(opt("--made")) / opt("--name").lower().replace(" ", "-"); d.mkdir(parents=True, exist_ok=True)
    (d / "violet.json").write_text(json.dumps({"violet": 1, "name": opt("--name"), "line": opt("--line")})); say(ok=True, id=d.name, folder=str(d), name=opt("--name"))
elif a[0] == "prepare" and mode == "broken":
    say(error="It does not build with this VioletOS.", said="error[E0425]: cannot find value `snow`", log="/x/build.log"); sys.exit(1)
elif a[0] == "prepare":
    d = Path(a[1])
    for pct, step in ((2, "read"), (30, "build"), (82, "start"), (96, "record")): say(pct=pct, step=step, message=step)
    (d / "phone.png").write_bytes(b"png")
    say(pct=100, step="record", page=True, **about(d))
elif a[0] == "shoot":
    d = Path(a[1])
    if opt("--open") == "gone": say(error="Home has no gone."); sys.exit(1)
    say(pct=40, step="start", message="Opening it on a test phone")
    (d / "shot-1.png").write_bytes(b"music"); say(pct=100, step="record", shot=dict(name="shot-1.png", path=str(d / "shot-1.png")), **about(d))
elif a[0] == "star":
    if mode == "offline": say(error="gh could not do it: no route to host"); sys.exit(1)
    say(ok=True, repo=a[1], on="--off" not in a)
elif a[0] == "words":
    d = Path(a[1]); j = json.loads((d / "violet.json").read_text())
    for k in ("name", "line", "text", "category"):
        if "--" + k in a: j[k] = opt("--" + k)
    names = [a[i + 1] for i, x in enumerate(a) if x == "--picture"]
    if names:
        raw = [(d / n).read_bytes() for n in names]
        for p in [*d.glob("phone*.png"), *d.glob("shot-*.png")]: p.unlink()
        for i, r in enumerate(raw): (d / ("phone.png" if i == 0 else f"phone-{i + 1}.png")).write_bytes(r)
    (d / "violet.json").write_text(json.dumps(j)); say(ok=True, **about(d))
elif a[0] == "publish":
    if mode == "offline": say(error="gh could not do it: no route to host"); sys.exit(1)
    d = Path(a[1]); repo = opt("--owner") + "/violet-" + d.name; (d / "repo").write_text(repo)
    say(pct=100, step="publish", repo=repo, commit="c" * 40, id=d.name)
"""#

/// One Mac with an emulator beside it, or a phone.
private final class Bench {
    let root = fm.temporaryDirectory.appendingPathComponent("os-store-host-\(UUID().uuidString)")
    var heard: [[String: Any]] = []
    var pictures: [String] = []
    var started: [String] = []
    var handed: [(OwnerOSBuild.Image, String, String)] = []
    var refuse: String?
    var renewed = false
    var owner: String? = "bo"
    var store: OSStoreHost!

    init() throws {
        try fm.createDirectory(at: root.appendingPathComponent("tools"), withIntermediateDirectories: true)
        try tool.write(to: root.appendingPathComponent("tools/os_store.py"), atomically: true, encoding: .utf8)
        for f in ["owner-os.img", "initfs.cpio", "qemu64.bin", "qemu64.json"] { try Data(count: 1024).write(to: root.appendingPathComponent(f)) }
        try mode("")
        let snow = root.appendingPathComponent("support/os-store/made/more-snow")
        try fm.createDirectory(at: snow, withIntermediateDirectories: true)
        try #"{"violet": 1, "name": "More snow", "line": "Twice", "text": "", "category": "Fun"}"#.write(to: snow.appendingPathComponent("violet.json"), atomically: true, encoding: .utf8)
        open()
    }
    deinit { try? fm.removeItem(at: root) }

    /// This Mac has no checkout, and Violet's source is to be had at `root` (or nowhere).
    func noCheckout(online: Bool = true) throws {
        if online {
            for a in [["init", "-q", "-b", "main"], ["add", "-A"], ["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "violet"]] {
                let git = Process()
                (git.executableURL, git.arguments, git.currentDirectoryURL) = (URL(fileURLWithPath: "/usr/bin/git"), a, root)
                try git.run()
                git.waitUntilExit()
            }
        }
        own = root.appendingPathComponent("caches/source")
        origin = online ? "file://\(root.path)" : "file:///nowhere"
        open()
    }
    var own: URL?
    var origin = ""

    func mode(_ m: String) throws { try m.write(to: root.appendingPathComponent("mode"), atomically: true, encoding: .utf8) }
    /// The app starts (again).
    func open() {
        var around = OSStoreHost.Around(
            checkout: { [root, own] in own == nil ? root : nil }, tools: { ("/usr/bin/python3", [:]) },
            // (weak: the host may still be on its way with something when a test ends)
            send: { [weak self] _, m in self?.heard.append(m) },
            picture: { [weak self] _, name, _ in self?.pictures.append(name) },
            start: { [weak self] system in self?.started.append(system?.id ?? "stock") },
            hand: { [weak self] image, id, title, _, done in self?.handed.append((image, id, title)); if let why = self?.refuse { done(false, why) } },
            owner: { [weak self] in self?.owner }, service: { nil }, phones: { ["phone"] }, renewed: { [weak self] in self?.renewed == true }, log: { _ in })
        if let own { (around.own, around.origin) = (own, origin) }
        store = OSStoreHost(support: root.appendingPathComponent("support"), around: around)
    }
    func says(_ o: [String: Any], emulator: Bool = true) { store.receive(o.merging(["t": "store"]) { a, _ in a }, phoneKey: "phone", emulator: emulator, version: emulator ? nil : 20) }
    var job: [String: Any] { heard.last { $0["t"] as? String == "store_job" } ?? [:] }
    func state(_ s: String) throws { try wait("state \(s), it is \(job)") { job["state"] as? String == s } }
    func install(_ id: String, _ name: String, emulator: Bool = true) {
        says(["ask": "build", "job": id, "how": "install", "about": "ann/\(name)", "title": name, "list": [["repo": "ann/\(name)", "commit": "c"]]], emulator: emulator)
    }
    var calls: [String] { (try? String(contentsOf: root.appendingPathComponent("calls"), encoding: .utf8))?.split(separator: "\n").map(String.init) ?? [] }
}

private func test(_ name: String, _ body: () throws -> Void) -> Bool {
    do { try body(); print("ok \(name)"); return true } catch { print("FAIL \(name): \(error)"); return false }
}

@main private struct Main {
    static func main() {
        var ok = true
        ok = test("a change is built, started with a tap, and known to run by what the phone says") {
            let b = try Bench()
            b.install("j1", "snow")
            try b.state("restart")
            try check(b.job["system"] as? String == "list-snow" && b.job["pct"] as? Int == 100, "\(b.job)")
            try check(b.heard.contains { $0["message"] as? String == "Building the apps" && $0["pct"] as? Int == 60 && $0["step"] as? Int == 1 }, "its progress: \(b.heard)")
            try check(b.started.isEmpty, "nothing restarts by itself")
            // a star, given and taken back; the phone hears how it stands
            let star = { b.heard.last { $0["star"] != nil }?["star"] as? [String: Any] ?? [:] }
            b.says(["ask": "star", "repo": "ann/snow", "on": true, "as": "w1"])
            try wait("the star") { star()["as"] as? String == "w1" }
            try check(b.calls.contains { $0.contains(#"["star", "ann/snow"]"#) } && star()["on"] as? Bool == true && star()["ok"] as? Bool == true, "\(star())")
            b.says(["ask": "star", "repo": "ann/snow", "on": false, "as": "w2"])
            try wait("back") { star()["as"] as? String == "w2" }
            try check(b.calls.contains { $0.contains(#"["star", "ann/snow", "--off"]"#) } && star()["on"] as? Bool == false, "\(star())")
            try b.mode("offline")
            b.says(["ask": "star", "repo": "ann/snow", "on": true, "as": "w3"])
            try wait("refused") { star()["as"] as? String == "w3" }
            try check(star()["on"] as? Bool == false && star()["ok"] as? Bool == false, "it stands as before: \(star())")
            try b.mode("")
            // the app itself ends and is back meanwhile
            b.open()
            b.says(["ask": "hello", "system": "", "job": "j1", "state": "restart"])
            try check(b.job["state"] as? String == "restart", "it is still there")
            b.says(["ask": "restart", "job": "j1"])
            try wait("start") { b.started == ["list-snow"] }
            b.says(["ask": "hello", "system": "list-snow", "job": "", "state": ""])
            try check(b.store.job == nil, "done")
            // Undo: Violet as it came, and Undo again: the change
            b.says(["ask": "undo"])
            try wait("undo") { b.started.last == "stock" }
            b.says(["ask": "hello", "system": "", "job": "", "state": ""])
            b.says(["ask": "undo"])
            try wait("redo") { b.started == ["list-snow", "stock", "list-snow"] }
        } && ok
        ok = test("one that does not start is not what runs") {
            let b = try Bench()
            b.install("j1", "snow"); try b.state("restart")
            b.says(["ask": "restart"]); try wait("start") { b.started.count == 1 }
            b.says(["ask": "hello", "system": "list-snow"])
            b.install("j2", "rain"); try b.state("restart")
            b.says(["ask": "restart"]); try wait("start") { b.started.count == 2 }
            b.says(["ask": "hello", "system": "list-snow", "job": "", "state": ""])  // (it went back by itself)
            b.says(["ask": "undo"])
            try wait("undo") { b.started.count == 3 }
            try check(b.started.last == "stock", "before snow there was nothing: \(b.started)")
        } && ok
        ok = test("a newer Violet Agent starts its own Violet, and what ran is one Undo away") {
            let b = try Bench()
            b.install("j1", "snow"); try b.state("restart")
            b.says(["ask": "restart"]); try wait("start") { b.started.count == 1 }
            b.says(["ask": "hello", "system": "list-snow"])
            b.open(); b.store.appStarts()  // (the same app again)
            b.renewed = true
            b.open(); b.store.appStarts()
            try wait("its own") { b.started.count == 2 }
            try check(b.started.last == "stock", "\(b.started)")
            b.says(["ask": "hello", "system": "", "job": "", "state": ""])
            b.open(); b.store.appStarts()  // (nothing of the store's runs any more)
            b.says(["ask": "undo"])
            try wait("as it was") { b.started.count == 3 }
            try check(b.started == ["list-snow", "stock", "list-snow"], "\(b.started)")
        } && ok
        ok = test("two that do not fit are named, and one at a time") {
            let b = try Bench()
            try b.mode("conflict")
            b.install("j1", "snow"); try b.state("failed")
            try check(b.job["conflict"] as? [String] == ["Snow", "Rain"] && b.store.job == nil, "\(b.job)")
            try b.mode("wait")
            b.install("j2", "snow")
            try wait("building") { b.job["pct"] as? Int == 8 }
            b.install("j3", "rain")
            try check(b.job["id"] as? String == "j3" && b.job["state"] as? String == "failed", "\(b.job)")
            b.says(["ask": "cancel", "job": "j2"])
            try check(b.store.job == nil, "called off")
            try b.mode("")
            b.install("j4", "rain"); try b.state("restart")
            // a phone whose job this Mac lost hears of it
            b.says(["ask": "hello", "system": "", "job": "old", "state": "working"])
            try check(b.job["id"] as? String == "old" && b.job["state"] as? String == "failed", "\(b.job)")
        } && ok
        ok = test("what was made goes into the store by way of its page") {
            let b = try Bench()
            b.says(["ask": "mine"])
            try wait("mine") { b.heard.contains { $0["t"] as? String == "store_mine" } }
            let mine = b.heard.last { $0["t"] as? String == "store_mine" }?["made"] as? [[String: Any]]
            try check(mine?.first?["name"] as? String == "More snow" && b.pictures.isEmpty, "\(mine ?? [])")
            b.says(["ask": "prepare", "job": "p1", "id": "more-snow", "title": "More snow"])
            try b.state("page")
            try check(b.heard.contains { $0["step"] as? Int == 3 }, "the last of four steps")
            let page = b.job["page"] as? [String: Any]
            try check(page?["name"] as? String == "More snow" && b.pictures.count == 1, "\(b.job)")
            try check((page?["picture"] as? String)?.hasPrefix("/tmp/.osstore.p.more-snow-") == true, "where the phone keeps it: \(page ?? [:])")
            // Edit: another picture, its category, and which pictures in which order
            b.says(["ask": "picture", "job": "p1", "id": "more-snow", "open": "music"])
            try wait("another picture") { (b.job["page"] as? [String: Any])?["shot"] != nil }
            let shot = (b.job["page"] as? [String: Any])?["shot"] as? [String: String] ?? [:]
            try check(b.job["state"] as? String == "page" && shot["name"] == "shot-1.png" && shot["at"]?.hasPrefix("/tmp/.osstore.p.more-snow-shot1-") == true, "\(b.job)")
            try check(b.calls.contains { $0.contains("\"shoot\"") && $0.contains("\"--open\", \"music\"") }, "\(b.calls)")
            b.says(["ask": "words", "job": "p1", "name": "More snow", "category": "Looks", "pictures": ["shot-1.png", "phone.png"]])
            try wait("kept") { (b.job["page"] as? [String: Any])?["category"] as? String == "Looks" }
            let now = (b.job["page"] as? [String: Any])?["pictures"] as? [[String: String]] ?? []
            try check(now.map { $0["name"] } == ["phone.png", "phone-2.png"] && (b.job["page"] as? [String: Any])?["shot"] == nil, "\(b.job)")
            b.says(["ask": "picture", "job": "p1", "open": "gone"]); try b.state("failed")
            try check((b.job["message"] as? String)?.contains("gone") == true && b.job["page"] != nil, "its page stays: \(b.job)")
            b.owner = nil
            b.says(["ask": "publish", "job": "p1", "line": "Snow, twice"]); try wait("GitHub") { (b.job["message"] as? String)?.contains("GitHub") == true }
            try check((b.job["message"] as? String)?.contains("GitHub") == true && b.job["page"] != nil, "it can be tried again from its page: \(b.job)")
            b.owner = "bo"; try b.mode("offline")
            b.says(["ask": "publish", "job": "p1"]); try wait("offline") { (b.job["message"] as? String)?.contains("route") == true }
            try b.mode("")
            b.says(["ask": "publish", "job": "p1", "line": "Snow, twice"]); try b.state("published")
            try check((b.job["page"] as? [String: Any])?["line"] as? String == "Snow, twice", "\(b.job)")
            try check(b.calls.contains { $0.contains("\"publish\"") && $0.contains("\"--owner\", \"bo\"") }, "\(b.calls)")
            for bad in ["../x", "", "nothing"] {
                b.says(["ask": "prepare", "job": "x\(bad.count)", "id": bad, "title": "x"])
                try b.state("failed")
            }
        } && ok
        ok = test("the agent opens a change, saves its own, and hears what the compiler said") {
            let b = try Bench()
            var answer: (Bool, String)?
            let ask = { (work: @escaping () async -> (Bool, String)) throws -> (Bool, String) in
                answer = nil
                Task { @MainActor in answer = await work() }
                try wait("the tool") { answer != nil }
                return answer!
            }
            let folder = b.root.appendingPathComponent("w/os-changes/more-snow")
            var (fine, text) = try ask { await b.store.open("https://github.com/ann/snow", into: folder) }
            try check(fine && text.contains("os-changes/more-snow") && text.contains("apps/x.rs") && text.contains("ann/snow"), text)
            (fine, text) = try ask { await b.store.open("", into: folder.appendingPathExtension("2")) }
            try check(fine && text.contains("Nothing is changed"), text)
            (fine, text) = try ask { await b.store.open("ann/gone", into: folder) }
            try check(!fine && text.contains("online"), text)
            let words: [String: Any] = ["name": "Even more snow", "line": "Thrice", "text": "Snow.", "category": "Fun", "part": "home", "sign": "flake", "mod": "ann/snow", "show": ["wait 2"]]
            try b.mode("broken")
            (fine, text) = try ask { await b.store.save(words, from: folder) { _ in } }
            try check(!fine && text.contains("cannot find value") && text.contains("build.log"), text)
            try b.mode("")
            var steps: [String] = []
            (fine, text) = try ask { await b.store.save(words, from: folder) { steps.append($0) } }
            try check(fine && text.contains("phone.png"), text)
            try check(b.calls.contains { $0.contains("\"save\"") && $0.contains("\"--mod\", \"ann/snow\"") && $0.contains("\"--show\", \"wait 2\"") }, "\(b.calls)")
            try wait("the phone's store shows it") { (b.heard.last { $0["t"] as? String == "store_mine" }?["made"] as? [[String: Any]])?.contains { $0["name"] as? String == "Even more snow" } == true }
            (fine, text) = try ask { await b.store.save(["name": String(repeating: "x", count: 25), "line": "l"], from: folder) { _ in } }
            try check(!fine && text.contains("24 letters"), text)
        } && ok
        ok = test("a real phone gets it by its owner's own way") {
            let b = try Bench()
            b.install("j1", "snow", emulator: false)
            try wait("hand") { b.handed.count == 1 }
            let (image, id, title) = b.handed[0]
            try check(image.size == 1024 && image.version == 20 && id == "j1" && title == "snow", "\(image)")
            try check(b.job["pct"] as? Int == 78 && b.started.isEmpty, "\(b.job)")
            try check(b.job["note"] as? String == "This system has no cellular data and no fingerprint unlock: your Mac does not have the files for it." && image.warnings.count == 2, "\(b.job)")
            b.refuse = "Update VioletOS on your phone first."
            let c = try Bench(); c.refuse = b.refuse
            c.install("j2", "snow", emulator: false); try c.state("failed")
            try check(c.job["message"] as? String == b.refuse, "\(c.job)")
        } && ok
        ok = test("a Mac without a checkout fetches Violet's source once, and builds from the phone's own version") {
            let b = try Bench()
            try b.noCheckout()
            b.install("j1", "snow", emulator: false)
            try wait("hand") { b.handed.count == 1 }
            let calls = (try? String(contentsOf: b.own!.appendingPathComponent("calls"), encoding: .utf8)) ?? ""
            try check(calls.contains(#""--release", "20""#) && calls.contains(b.own!.path), calls)
            try check(b.heard.contains { $0["message"] as? String == "Getting Violet’s source, this once" }, "\(b.heard)")
            let c = try Bench()
            try c.noCheckout(online: false)
            c.install("j2", "snow"); try c.state("failed")
            try check((c.job["message"] as? String ?? "").contains("Is it online?"), "\(c.job)")
        } && ok
        exit(ok ? 0 : 1)
    }
}
