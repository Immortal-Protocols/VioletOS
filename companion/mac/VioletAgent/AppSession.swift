// Phone apps' live voice sessions (docs/app-sessions.md). An app on the phone
// opens a session through /dev/violet/agent; the phone's Agent sends it here as
// `live_*` records. This service checks them, keeps one session per phone, and
// hands them to the phone's voice server as `app_session_*` commands on its
// stdin (violet_voice/app_session.py). The voice server's `app_session_*`
// events come back here and go to the phone as `live_*`. The audio is the
// phone's ordinary voice call. Nothing said in a session is kept on the Mac:
// this file writes to no chat store, and logs no words.
import AppKit
import Foundation
import IOKit.pwr_mgt

/// One phone's live session, between the phone and its voice server.
final class AppSessionService {
    struct Live {
        /// The phone's number for the session.
        let id: Int
        let app: String
        var ready = false
        /// Tool calls the app has not answered: the voice server's call id, and the timer's cancel.
        var calls: [String: (call: Any, cancel: () -> Void)] = [:]
        var startTimer: (() -> Void)?
    }

    /// The whole assembled session, as JSON.
    static let maxSessionBytes = 256 * 1024
    static let maxTools = 64
    static let maxToolName = 64
    static let maxDescription = 8 * 1024
    static let maxContext = 128
    static let maxHistory = 2000
    static let maxKickoff = 8 * 1024
    static let maxPersona = 64
    static let maxTurnWords = 64
    static let maxTurnWord = 40
    static let maxNote = 16 * 1024
    static let maxNudge = 4 * 1024
    static let maxNudgeKey = 64
    static let maxExpiry = 10 * 60 * 1000
    static let maxOutput = 64 * 1024
    /// How long the app has to answer a tool call before the Mac answers for it.
    static let toolTimeout: TimeInterval = 5
    /// Tools the 5 s rule does not apply to.
    static let untimedTools: Set<String> = ["handoff_agent"]
    static let lateTool = "The tool did not answer in time."
    /// How long the voice server may take to say the session is up.
    static let readyTimeout: TimeInterval = 60

    /// A JSON record for the phone.
    var send: ([String: Any]) -> Void = { _ in }
    /// A JSON command for the phone's voice server; false when none is running.
    var command: ([String: Any]) -> Bool = { _ in false }
    /// The phone's "Phone apps may ask this model" switch.
    var allowed: () -> Bool = { false }
    /// The voice server is ready and the chosen backend can hold a session (not Bro, not --no-speech).
    var hostable: () -> Bool = { false }
    var online: () -> Bool = { false }
    /// Keep the Mac from idle sleep (true) or let it sleep again (false).
    var hold: (Bool) -> Void
    /// Run `work` after `seconds` on the main queue; the result cancels it.
    var after: (TimeInterval, @escaping () -> Void) -> () -> Void = { seconds, work in
        let item = DispatchWorkItem(block: work)
        DispatchQueue.main.asyncAfter(deadline: .now() + seconds, execute: item)
        return { item.cancel() }
    }
    var log: (String) -> Void = { _ in }

    private(set) var live: Live?
    /// What the phone was last told about `live` (hello or live_available); nil before the hello.
    private var told: Bool?
    private var observers: [NSObjectProtocol] = []

    init() {
        let assertion = SleepAssertion()
        hold = { assertion.set($0) }
    }

    deinit {
        for o in observers { NotificationCenter.default.removeObserver(o); NSWorkspace.shared.notificationCenter.removeObserver(o) }
    }

    /// Apps may open a session now.
    var available: Bool { allowed() && hostable() }

    // MARK: phone → Mac

    /// Any `live_*` record from the phone.
    func receive(_ o: [String: Any]) {
        guard let t = o["t"] as? String, let id = o["id"] as? Int else { return }
        if t == "live_start" { return start(id: id, o) }
        guard let current = live, current.id == id else { return }  // a session that already ended here
        switch t {
        case "live_tool_result":
            guard let call = Self.callKey(o["call"]), let pending = current.calls[call] else { return }
            guard let output = o["output"] as? String, output.utf8.count <= Self.maxOutput else {
                return refuse("invalid", "The tool's answer could not be read.")
            }
            pending.cancel()
            live?.calls[call] = nil
            forward(["cmd": "app_session_tool_result", "id": id, "call": pending.call, "output": output,
                     "reply": o["reply"] as? Bool ?? true])
        case "live_nudge":
            guard let text = Self.text(o["text"], max: Self.maxNudge) else { return refuse("invalid", "The nudge could not be read.") }
            var c: [String: Any] = ["cmd": "app_session_nudge", "id": id, "text": text,
                                    "reply": o["reply"] as? Bool ?? true, "urgent": o["urgent"] as? Bool ?? false,
                                    "expires_ms": 60000]
            if let key = o["key"] {
                guard let key = key as? String, !key.isEmpty, key.count <= Self.maxNudgeKey else { return refuse("invalid", "The nudge's key could not be read.") }
                c["key"] = key
            }
            if let ms = o["expires_ms"] {
                guard let ms = ms as? Int, ms > 0 else { return refuse("invalid", "The nudge's expiry could not be read.") }
                c["expires_ms"] = min(ms, Self.maxExpiry)
            }
            forward(c)
        case "live_cancel_nudge":
            guard let key = o["key"] as? String, !key.isEmpty, key.count <= Self.maxNudgeKey else { return }
            forward(["cmd": "app_session_cancel_nudge", "id": id, "key": key])
        case "live_context":
            guard let text = Self.text(o["text"], max: Self.maxNote) else { return refuse("invalid", "The note could not be read.") }
            forward(["cmd": "app_session_context", "id": id, "text": text])
        case "live_instructions":
            switch Self.instructions(o) {
            case .failure(let problem): refuse(problem.code, problem.message)
            case .success(var c):
                c["cmd"] = "app_session_instructions"
                c["id"] = id
                log("app session: \(current.app) hands over to \(c["persona"] as? String ?? "")")
                forward(c)
            }
        case "live_mute":
            guard let on = o["on"] as? Bool else { return }
            forward(["cmd": "app_session_mute", "id": id, "on": on])
        case "live_aside":
            // The user asks Violet mid-session (call waiting): the voice server holds the
            // session and gives the listener to Violet's own conversation until `on:false`.
            guard let on = o["on"] as? Bool else { return refuse("invalid", "The aside could not be read.") }
            log("app session: \(current.app) \(on ? "waits while the user talks to Violet" : "goes on after Violet")")
            forward(["cmd": "app_session_aside", "id": id, "on": on])
        case "live_interrupt":
            forward(["cmd": "app_session_interrupt", "id": id])
        case "live_end":
            end(reason: "end")
        default:
            break
        }
    }

    private func start(id: Int, _ o: [String: Any]) {
        let app = String((o["app"] as? String ?? "app").prefix(64))
        let refuse = { (code: String, message: String, reason: String) in
            self.send(["t": "live_error", "id": id, "code": code, "message": message])
            self.send(["t": "live_ended", "id": id, "reason": reason])
        }
        guard allowed() else {
            return refuse("denied", "Phone apps may not use the model on this Mac. Turn it on in the Violet window on your Mac.", "denied")
        }
        guard hostable() else {
            return refuse("no_live", "Live sessions are not available with the Mac's current model.", "error")
        }
        let session: [String: Any]
        switch Self.session(o["session"]) {
        case .failure(let problem): return refuse(problem.code, problem.message, "error")
        case .success(let s): session = s
        }
        if let old = live {
            log("app session: \(app) replaces \(old.app)")
            end(reason: "replaced")
        }
        live = Live(id: id, app: app)
        hold(true)
        guard command(["cmd": "app_session_start", "id": id, "app": app, "session": session]) else {
            return end(reason: "error", code: "no_live", message: "Violet's voice is not running on the Mac.")
        }
        live?.startTimer = after(Self.readyTimeout) { [weak self] in
            guard let self, let current = self.live, current.id == id, !current.ready else { return }
            self.end(reason: "error", code: "timeout", message: "The Mac's model took too long to start the session.")
        }
        let tools = (session["tools"] as? [Any])?.count ?? 0
        log("app session: \(app) starts (\(tools) tools\(session["resume"] as? Bool == true ? ", rejoining" : ""))")
    }

    // MARK: voice server → Mac

    /// Any `app_session_*` event from the voice server.
    func event(_ e: [String: Any]) {
        guard let ev = e["ev"] as? String, ev.hasPrefix("app_session_"), let id = e["id"] as? Int,
              let current = live, current.id == id else { return }
        let kind = String(ev.dropFirst("app_session_".count))
        var out: [String: Any] = ["t": "live_" + kind, "id": id]
        let fields: [String]
        switch kind {
        case "ready":
            live?.ready = true
            live?.startTimer?()
            live?.startTimer = nil
            fields = ["backend", "voice"]
            log("app session: \(current.app) is up on \(e["backend"] as? String ?? "?")")
        case "state": fields = ["phase", "barge_in"]
        case "user": fields = ["text", "final"]
        case "coach": fields = ["text", "final", "heard"]
        case "tool":
            guard let call = Self.callKey(e["call"]), let name = e["name"] as? String else { return }
            fields = ["call", "name"]
            var arguments = e["arguments"] ?? [String: Any]()
            if let text = arguments as? String {  // a model's arguments as text: the app gets the object
                arguments = (try? JSONSerialization.jsonObject(with: Data(text.utf8))) ?? [String: Any]()
            }
            out["arguments"] = arguments is [String: Any] ? arguments : [String: Any]()
            if let stale = current.calls[call] { stale.cancel() }
            let cancel: () -> Void = Self.untimedTools.contains(name) ? {} : after(Self.toolTimeout) { [weak self] in
                self?.late(call: call)
            }
            live?.calls[call] = (e["call"]!, cancel)
        case "error": fields = ["code", "message"]
        case "ended":
            send(["t": "live_ended", "id": id, "reason": e["reason"] as? String ?? "error"])
            finish()
            log("app session: \(current.app) ended (\(e["reason"] as? String ?? "error"))")
            return
        default:
            return
        }
        for f in fields { if let v = e[f] { out[f] = v } }
        send(out)
    }

    /// The app did not answer a tool call in time: the voice server gets the answer from the Mac.
    private func late(call: String) {
        guard let current = live, let pending = current.calls[call] else { return }
        pending.cancel()
        live?.calls[call] = nil
        log("app session: \(current.app) did not answer a tool call in time")
        forward(["cmd": "app_session_tool_result", "id": current.id, "call": pending.call, "output": Self.lateTool, "reply": true])
    }

    // MARK: the session's end

    /// End the session: the voice server stops it, and the phone hears `reason`
    /// (after `code` and `message` as an error, when given). A nil reason ends it
    /// silently, for a phone that is gone.
    func end(reason: String?, code: String? = nil, message: String = "") {
        guard let current = live else { return }
        _ = command(["cmd": "app_session_end", "id": current.id])
        finish()
        if let reason {
            if let code { send(["t": "live_error", "id": current.id, "code": code, "message": message]) }
            send(["t": "live_ended", "id": current.id, "reason": reason])
        }
        log("app session: \(current.app) ended (\(reason ?? "phone offline"))")
    }

    private func finish() {
        guard let current = live else { return }
        current.startTimer?()
        for pending in current.calls.values { pending.cancel() }
        live = nil
        hold(false)
    }

    /// The phone went offline: the session ends here without a word, and the phone
    /// opens it again (`resume`) when it comes back.
    func offline() {
        end(reason: nil)
        told = nil
    }

    /// The value for `live` in the Mac's hello.
    func hello() -> Bool {
        told = available
        return told!
    }

    /// Something apps' access depends on changed. A session that can no longer go
    /// on ends with `code`, `message` and `reason`; the phone hears `live_available`
    /// when the answer changed.
    func refresh(code: String = "failed", message: String = "Violet's voice stopped on the Mac.", reason: String = "error") {
        let now = available
        if !now, live != nil {
            if !allowed() { end(reason: "denied", code: "denied", message: "Phone apps may no longer use the model on this Mac.") }
            else { end(reason: reason, code: code, message: message) }
        }
        guard online(), let was = told, was != now else { return }
        told = now
        send(["t": "live_available", "enabled": now])
    }

    /// End the session when the Mac goes to sleep or Violet quits.
    func observeSystem() {
        guard observers.isEmpty else { return }
        observers.append(NSWorkspace.shared.notificationCenter.addObserver(
            forName: NSWorkspace.willSleepNotification, object: nil, queue: .main
        ) { [weak self] _ in self?.end(reason: "lost", code: "unreachable", message: "The Mac went to sleep.") })
        observers.append(NotificationCenter.default.addObserver(
            forName: NSApplication.willTerminateNotification, object: nil, queue: .main
        ) { [weak self] _ in self?.end(reason: "lost", code: "unreachable", message: "Violet quit on the Mac.") })
    }

    private func forward(_ c: [String: Any]) {
        guard command(c) else { return end(reason: "error", code: "failed", message: "Violet's voice stopped on the Mac.") }
    }

    /// An error about one record; the session goes on.
    private func refuse(_ code: String, _ message: String) {
        guard let current = live else { return }
        send(["t": "live_error", "id": current.id, "code": code, "message": message])
    }

    // MARK: checks

    struct Problem: Error {
        let code: String
        let message: String
        static func invalid(_ m: String) -> Problem { Problem(code: "invalid", message: m) }
    }

    static func callKey(_ v: Any?) -> String? {
        if let s = v as? String, !s.isEmpty, s.count <= 128 { return s }
        if let n = v as? Int { return String(n) }
        return nil
    }

    static func text(_ v: Any?, max: Int) -> String? {
        guard let s = v as? String, !s.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty, s.utf8.count <= max else { return nil }
        return s
    }

    /// A checked session with its defaults filled in, or why not.
    static func session(_ v: Any?) -> Result<[String: Any], Problem> {
        guard let s = v as? [String: Any] else { return .failure(.invalid("The session could not be read.")) }
        guard let body = try? JSONSerialization.data(withJSONObject: s), body.count <= maxSessionBytes else {
            return .failure(Problem(code: "too_large", message: "The session is larger than 256 KB."))
        }
        guard let system = text(s["system"], max: maxSessionBytes) else { return .failure(.invalid("The session has no system prompt.")) }
        guard let kickoff = text(s["kickoff"], max: maxKickoff) else { return .failure(.invalid("The session has no kickoff.")) }
        var out: [String: Any] = ["system": system, "kickoff": kickoff]
        let context = s["context"] ?? [String]()
        guard let notes = context as? [String], notes.count <= maxContext else { return .failure(.invalid("The session's context could not be read.")) }
        out["context"] = notes
        let history = s["history"] ?? [Any]()
        guard let turns = history as? [[String: Any]], turns.count <= maxHistory,
              turns.allSatisfy({ ["user", "coach"].contains($0["who"] as? String ?? "") && $0["text"] is String }) else {
            return .failure(.invalid("The session's history could not be read."))
        }
        out["history"] = turns.map { ["who": $0["who"]!, "text": $0["text"]!] }
        switch tools(s["tools"] ?? [Any]()) {
        case .failure(let p): return .failure(p)
        case .success(let t): out["tools"] = t
        }
        if let voice = s["voice"], !(voice is NSNull) {
            guard let name = voice as? String, !name.isEmpty, name.count <= 32,
                  name.allSatisfy({ $0.isASCII && ($0.isLowercase || $0 == "_") }) else {
                return .failure(.invalid("The session's voice could not be read."))
            }
            out["voice"] = name
        }
        if let turn = s["turn"], !(turn is NSNull) {
            guard let rules = turn as? [String: Any] else { return .failure(.invalid("The session's turn rules could not be read.")) }
            var checked: [String: Any] = ["merge": rules["merge"] as? Bool ?? false]
            for list in ["holds", "backchannels"] {
                let words = rules[list] ?? [String]()
                guard let words = words as? [String], words.count <= maxTurnWords,
                      words.allSatisfy({ !$0.isEmpty && $0.count <= maxTurnWord }) else {
                    return .failure(.invalid("The session's turn rules could not be read."))
                }
                checked[list] = words
            }
            out["turn"] = checked
        }
        guard let persona = persona(s["persona"]) else { return .failure(.invalid("The session's persona could not be read.")) }
        out["persona"] = persona
        out["resume"] = s["resume"] as? Bool ?? false
        return .success(out)
    }

    /// A checked `live_instructions`: system, tools, kickoff (optional), persona.
    static func instructions(_ o: [String: Any]) -> Result<[String: Any], Problem> {
        let fields = o.filter { ["system", "tools", "kickoff", "persona"].contains($0.key) }
        guard let body = try? JSONSerialization.data(withJSONObject: fields), body.count <= maxSessionBytes else {
            return .failure(Problem(code: "too_large", message: "The instructions are larger than 256 KB."))
        }
        guard let system = text(o["system"], max: maxSessionBytes) else { return .failure(.invalid("The instructions have no system prompt.")) }
        var out: [String: Any] = ["system": system]
        switch tools(o["tools"] ?? [Any]()) {
        case .failure(let p): return .failure(p)
        case .success(let t): out["tools"] = t
        }
        if let kickoff = o["kickoff"], !(kickoff is NSNull) {
            guard let k = text(kickoff, max: maxKickoff) else { return .failure(.invalid("The instructions' kickoff could not be read.")) }
            out["kickoff"] = k
        }
        guard let persona = persona(o["persona"]) else { return .failure(.invalid("The instructions' persona could not be read.")) }
        out["persona"] = persona
        return .success(out)
    }

    private static func persona(_ v: Any?) -> String? {
        guard let v, !(v is NSNull) else { return "" }
        guard let p = v as? String, p.count <= maxPersona else { return nil }
        return p
    }

    /// Tools as the model gets them: a unique name of letters, digits, `_` and `-`,
    /// a description and a JSON Schema object for the arguments.
    static func tools(_ v: Any) -> Result<[[String: Any]], Problem> {
        guard let list = v as? [[String: Any]] else { return .failure(.invalid("The tools could not be read.")) }
        guard list.count <= maxTools else { return .failure(Problem(code: "too_large", message: "An app may offer at most \(maxTools) tools.")) }
        var names = Set<String>()
        var out: [[String: Any]] = []
        for tool in list {
            guard let name = tool["name"] as? String, !name.isEmpty, name.count <= maxToolName,
                  name.allSatisfy({ $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "_" || $0 == "-") }),
                  names.insert(name).inserted else {
                return .failure(.invalid("A tool's name could not be read."))
            }
            let description = tool["description"] as? String ?? ""
            guard description.utf8.count <= maxDescription else { return .failure(.invalid("The tool \(name) has too long a description.")) }
            var parameters = tool["parameters"] ?? ["type": "object", "properties": [String: Any]()]
            if let text = parameters as? String,  // the schema as text: read it
               let parsed = try? JSONSerialization.jsonObject(with: Data(text.utf8)) { parameters = parsed }
            guard let schema = parameters as? [String: Any], (schema["type"] as? String ?? "object") == "object" else {
                return .failure(.invalid("The tool \(name)'s parameters are not a JSON Schema object."))
            }
            out.append(["name": name, "description": description, "parameters": schema])
        }
        return .success(out)
    }
}

/// Keeps the Mac from idle sleep while an app's session is live.
final class SleepAssertion {
    private var id: IOPMAssertionID = 0
    private var held = false

    func set(_ on: Bool) {
        if on == held { return }
        if on {
            held = IOPMAssertionCreateWithName(kIOPMAssertPreventUserIdleSystemSleep as CFString,
                                               IOPMAssertionLevel(kIOPMAssertionLevelOn),
                                               "Violet: a phone app's live session" as CFString, &id) == kIOReturnSuccess
        } else {
            IOPMAssertionRelease(id)
            held = false
        }
    }

    deinit { set(false) }
}
