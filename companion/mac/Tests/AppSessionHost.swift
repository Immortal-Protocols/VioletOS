// Phone apps' live sessions (VioletAgent/AppSession.swift), with a fake voice
// server and a fake clock: checks and limits, routing both ways, the 5 s tool
// rule, one session per phone, every teardown, the hello flag, the sleep
// assertion, and that nothing said reaches a store.
import AppKit
import Foundation

final class FakeClock {
    var now: TimeInterval = 0
    var pending: [(at: TimeInterval, id: Int, work: () -> Void)] = []
    var next = 0
    func after(_ seconds: TimeInterval, _ work: @escaping () -> Void) -> () -> Void {
        next += 1
        let id = next
        pending.append((now + seconds, id, work))
        return { [weak self] in self?.pending.removeAll { $0.id == id } }
    }
    func advance(_ seconds: TimeInterval) {
        now += seconds
        while let k = pending.indices.filter({ pending[$0].at <= now }).min(by: { pending[$0].at < pending[$1].at }) {
            let job = pending.remove(at: k)
            job.work()
        }
    }
}

func session(_ extra: [String: Any] = [:]) -> [String: Any] {
    var s: [String: Any] = [
        "system": "You are a coach.", "kickoff": "Greet the user.", "persona": "coach",
        "context": ["Plan: squats"], "history": [["who": "user", "text": "hi"], ["who": "coach", "text": "hello"]],
        "tools": [["name": "workout_command", "description": "Log a set.",
                   "parameters": ["type": "object", "properties": ["set": ["type": "string"]]]],
                  ["name": "handoff_agent", "description": "Hand over.", "parameters": "{\"type\":\"object\"}"]],
        "turn": ["holds": [String](), "backchannels": [String](), "merge": true],
    ]
    for (k, v) in extra { s[k] = v }
    return s
}

func t(_ o: [String: Any]) -> String { o["t"] as? String ?? o["cmd"] as? String ?? "" }

@main
enum AppSessionHost {
    static func main() {
        let s = AppSessionService()
        let clock = FakeClock()
        var phone: [[String: Any]] = [], server: [[String: Any]] = [], holds: [Bool] = []
        var allowed = true, hostable = true, running = true, online = true
        s.send = { phone.append($0) }
        s.command = { c in
            guard running else { return false }
            server.append(c)
            return true
        }
        s.allowed = { allowed }
        s.hostable = { hostable }
        s.online = { online }
        s.hold = { holds.append($0) }
        s.after = { clock.after($0, $1) }
        let reset = { phone = []; server = []; holds = [] }

        // The hello flag needs both the switch and a voice server that can host.
        precondition(s.hello())
        hostable = false
        s.refresh()
        precondition(phone.count == 1 && t(phone[0]) == "live_available" && phone[0]["enabled"] as? Bool == false, "\(phone)")
        s.refresh()
        precondition(phone.count == 1, "told once")
        hostable = true
        s.refresh()
        precondition(phone.count == 2 && phone[1]["enabled"] as? Bool == true)
        online = false
        allowed = false
        s.refresh()
        precondition(phone.count == 2, "nothing while offline")
        online = true
        allowed = true
        reset()

        // Refusals: the switch, a backend that cannot host, bad sessions. Each gets error then ended.
        allowed = false
        s.receive(["t": "live_start", "id": 1, "app": "trainer", "session": session()])
        precondition(phone.map(t) == ["live_error", "live_ended"] && phone[0]["code"] as? String == "denied"
                     && phone[1]["reason"] as? String == "denied", "\(phone)")
        allowed = true
        hostable = false
        s.receive(["t": "live_start", "id": 1, "app": "trainer", "session": session()])
        precondition(phone[2]["code"] as? String == "no_live" && phone[3]["reason"] as? String == "error")
        hostable = true
        precondition(server.isEmpty && s.live == nil && holds.isEmpty)
        reset()
        let big = String(repeating: "x", count: 300 * 1024)
        let tools65 = (0..<65).map { ["name": "t\($0)", "description": "", "parameters": ["type": "object"]] as [String: Any] }
        let bad: [(Any, String)] = [
            ("not an object", "invalid"),
            (session(["system": big]), "too_large"),
            (session(["system": ""]), "invalid"),
            (session(["kickoff": NSNull()]), "invalid"),
            (session(["history": [["who": "violet", "text": "x"]]]), "invalid"),
            (session(["context": [1]]), "invalid"),
            (session(["tools": tools65]), "too_large"),
            (session(["tools": [["name": "bad name", "parameters": ["type": "object"]]]]), "invalid"),
            (session(["tools": [["name": "a"], ["name": "a"]]]), "invalid"),
            (session(["tools": [["name": "a", "parameters": ["type": "array"]]]]), "invalid"),
            (session(["voice": "Not A Voice"]), "invalid"),
            (session(["turn": ["holds": [String(repeating: "w", count: 41)]]]), "invalid"),
            (session(["persona": String(repeating: "p", count: 65)]), "invalid"),
        ]
        for (i, (body, code)) in bad.enumerated() {
            s.receive(["t": "live_start", "id": 10 + i, "app": "trainer", "session": body])
            precondition(phone.count == 2 * (i + 1) && phone[2 * i]["code"] as? String == code && phone[2 * i]["id"] as? Int == 10 + i,
                         "case \(i): \(phone.suffix(2))")
        }
        precondition(server.isEmpty && s.live == nil)
        reset()

        // A good start reaches the voice server with its defaults filled in, and holds the Mac awake.
        s.receive(["t": "live_start", "id": 5, "app": "trainer", "session": session(["voice": "zoey"])])
        precondition(phone.isEmpty && server.count == 1 && t(server[0]) == "app_session_start", "\(phone) \(server)")
        let sent = server[0]["session"] as! [String: Any]
        precondition(server[0]["id"] as? Int == 5 && server[0]["app"] as? String == "trainer")
        precondition(sent["resume"] as? Bool == false && sent["voice"] as? String == "zoey" && (sent["history"] as! [Any]).count == 2)
        let tools = sent["tools"] as! [[String: Any]]
        precondition(tools.count == 2 && (tools[1]["parameters"] as? [String: Any])?["type"] as? String == "object", "schema text is read")
        precondition(holds == [true] && s.live?.id == 5)
        // Minimal sessions are fine: no context, history, tools or turn rules.
        let minimal = try? AppSessionService.session(["system": "s", "kickoff": "k"]).get()
        precondition((minimal?["tools"] as? [Any])?.isEmpty == true && minimal?["turn"] == nil)

        // Voice server → phone.
        s.event(["ev": "app_session_ready", "id": 5, "backend": "codex", "voice": "zoey"])
        s.event(["ev": "app_session_state", "id": 5, "phase": "speaking", "barge_in": true])
        s.event(["ev": "app_session_coach", "id": 5, "text": "Hi!", "final": true, "heard": true])
        s.event(["ev": "app_session_user", "id": 5, "text": "ready", "final": false])
        s.event(["ev": "app_session_state", "id": 99, "phase": "speaking", "barge_in": true])  // not this session
        s.event(["ev": "bus", "id": 5])
        precondition(phone.map(t) == ["live_ready", "live_state", "live_coach", "live_user"], "\(phone)")
        precondition(phone[0]["backend"] as? String == "codex" && phone[2]["heard"] as? Bool == true && phone[3]["final"] as? Bool == false)
        precondition(phone.allSatisfy { $0["id"] as? Int == 5 && $0["ev"] == nil })
        clock.advance(120)
        precondition(s.live != nil, "ready stops the start timer")
        reset()

        // Phone → voice server.
        s.receive(["t": "live_nudge", "id": 5, "text": "Rest is over.", "key": "rest"])
        s.receive(["t": "live_nudge", "id": 5, "text": "Go", "expires_ms": 99_999_999, "urgent": true, "reply": false])
        s.receive(["t": "live_cancel_nudge", "id": 5, "key": "rest"])
        s.receive(["t": "live_context", "id": 5, "text": "Muted."])
        s.receive(["t": "live_mute", "id": 5, "on": true])
        s.receive(["t": "live_interrupt", "id": 5])
        s.receive(["t": "live_instructions", "id": 5, "system": "You are the planner.", "tools": [], "persona": "planner", "kickoff": "Say hi."])
        s.receive(["t": "live_mute", "id": 4, "on": true])  // an older session
        precondition(server.map(t) == ["app_session_nudge", "app_session_nudge", "app_session_cancel_nudge", "app_session_context",
                                        "app_session_mute", "app_session_interrupt", "app_session_instructions"], "\(server)")
        precondition(server[0]["expires_ms"] as? Int == 60000 && server[0]["reply"] as? Bool == true && server[0]["urgent"] as? Bool == false)
        precondition(server[1]["expires_ms"] as? Int == AppSessionService.maxExpiry && server[1]["reply"] as? Bool == false)
        precondition(server[6]["kickoff"] as? String == "Say hi." && server[6]["persona"] as? String == "planner")
        precondition(server.allSatisfy { $0["id"] as? Int == 5 && $0["t"] == nil })
        // Bad records are refused, and the session goes on.
        s.receive(["t": "live_nudge", "id": 5, "text": " "])
        s.receive(["t": "live_instructions", "id": 5, "system": "", "tools": []])
        precondition(phone.map(t) == ["live_error", "live_error"] && phone.allSatisfy { $0["code"] as? String == "invalid" } && s.live != nil)
        reset()

        // Aside (call waiting): on and off reach the voice server; another session's is dropped;
        // a bad one is refused and the session goes on.
        s.receive(["t": "live_aside", "id": 5, "on": true])
        s.receive(["t": "live_aside", "id": 4, "on": false])  // an older session
        s.receive(["t": "live_aside", "id": 5, "on": "yes"])
        s.receive(["t": "live_aside", "id": 5])
        precondition(phone.map(t) == ["live_error", "live_error"] && phone.allSatisfy { $0["code"] as? String == "invalid" && $0["id"] as? Int == 5 }
                     && s.live?.id == 5, "\(phone)")
        s.receive(["t": "live_aside", "id": 5, "on": false])
        precondition(server.map(t) == ["app_session_aside", "app_session_aside"] && server[0]["on"] as? Bool == true
                     && server[1]["on"] as? Bool == false && server.allSatisfy { $0["id"] as? Int == 5 && $0["t"] == nil }, "\(server)")
        // The session's events still come through after an aside.
        s.event(["ev": "app_session_state", "id": 5, "phase": "listening", "barge_in": false])
        precondition(phone.count == 3 && t(phone[2]) == "live_state")
        reset()

        // Tool calls: answered in time, late, exempt, and a late answer that is dropped.
        s.event(["ev": "app_session_tool", "id": 5, "call": "c1", "name": "workout_command", "arguments": ["set": "1"]])
        s.event(["ev": "app_session_tool", "id": 5, "call": "c2", "name": "workout_command", "arguments": "{\"set\":\"2\"}"])
        s.event(["ev": "app_session_tool", "id": 5, "call": "h1", "name": "handoff_agent"])
        precondition(phone.map(t) == ["live_tool", "live_tool", "live_tool"])
        precondition((phone[1]["arguments"] as? [String: Any])?["set"] as? String == "2", "arguments as text become an object")
        precondition((phone[2]["arguments"] as? [String: Any])?.isEmpty == true && phone[0]["call"] as? String == "c1")
        clock.advance(2)
        s.receive(["t": "live_tool_result", "id": 5, "call": "c1", "output": "Logged.", "reply": false])
        precondition(server.count == 1 && server[0]["call"] as? String == "c1" && server[0]["reply"] as? Bool == false
                     && server[0]["output"] as? String == "Logged.")
        clock.advance(3.1)
        precondition(server.count == 2 && server[1]["call"] as? String == "c2" && server[1]["output"] as? String == AppSessionService.lateTool
                     && server[1]["reply"] as? Bool == true, "\(server)")
        s.receive(["t": "live_tool_result", "id": 5, "call": "c2", "output": "too late"])
        s.receive(["t": "live_tool_result", "id": 5, "call": "c1", "output": "twice"])
        precondition(server.count == 2, "late and repeated answers are dropped")
        clock.advance(600)
        precondition(server.count == 2, "handoff_agent has no timer")
        s.receive(["t": "live_tool_result", "id": 5, "call": "h1", "output": "ok"])
        precondition(server.count == 3 && server[2]["reply"] as? Bool == true)
        reset()

        // A second start replaces the first: the old one ends on both sides, the new one starts.
        s.event(["ev": "app_session_tool", "id": 5, "call": "c9", "name": "workout_command"])
        s.receive(["t": "live_start", "id": 6, "app": "other", "session": session()])
        precondition(phone.map(t) == ["live_tool", "live_ended"] && phone[1]["id"] as? Int == 5 && phone[1]["reason"] as? String == "replaced")
        precondition(server.map(t) == ["app_session_end", "app_session_start"] && server[0]["id"] as? Int == 5 && server[1]["id"] as? Int == 6)
        precondition(s.live?.id == 6 && holds == [false, true])
        clock.advance(10)
        precondition(server.count == 2, "the old session's timers are gone")
        reset()

        // No ready within a minute: the session ends with a timeout.
        clock.advance(61)
        precondition(phone.map(t) == ["live_error", "live_ended"] && phone[0]["code"] as? String == "timeout" && s.live == nil, "\(phone)")
        precondition(server.map(t) == ["app_session_end"] && holds == [false])
        reset()

        // The app ends it: the voice server stops it and the phone hears `end`, once.
        s.receive(["t": "live_start", "id": 7, "app": "trainer", "session": session()])
        s.receive(["t": "live_end", "id": 7])
        precondition(server.map(t) == ["app_session_start", "app_session_end"] && phone.map(t) == ["live_ended"] && phone[0]["reason"] as? String == "end")
        s.event(["ev": "app_session_ended", "id": 7, "reason": "end"])
        precondition(phone.count == 1 && holds == [true, false])
        reset()

        // The voice server ends it.
        s.receive(["t": "live_start", "id": 8, "app": "trainer", "session": session()])
        s.event(["ev": "app_session_error", "id": 8, "code": "failed", "message": "The model failed."])
        s.event(["ev": "app_session_ended", "id": 8, "reason": "error"])
        precondition(phone.map(t) == ["live_error", "live_ended"] && s.live == nil && holds == [true, false])
        reset()

        // Teardowns: phone offline (silent), voice server gone, the switch turned off, backend change, sleep.
        s.receive(["t": "live_start", "id": 9, "app": "trainer", "session": session()])
        s.offline()
        precondition(phone.isEmpty && server.map(t) == ["app_session_start", "app_session_end"] && s.live == nil && holds == [true, false])
        online = false
        s.refresh()
        precondition(phone.isEmpty)
        online = true
        precondition(s.hello())
        reset()

        s.receive(["t": "live_start", "id": 10, "app": "trainer", "session": session()])
        running = false
        s.receive(["t": "live_context", "id": 10, "text": "note"])
        precondition(phone.map(t) == ["live_error", "live_ended"] && phone[0]["code"] as? String == "failed" && s.live == nil)
        running = true
        reset()
        running = false
        s.receive(["t": "live_start", "id": 11, "app": "trainer", "session": session()])
        precondition(phone.map(t) == ["live_error", "live_ended"] && phone[0]["code"] as? String == "no_live" && holds == [true, false])
        running = true
        reset()

        s.receive(["t": "live_start", "id": 12, "app": "trainer", "session": session()])
        allowed = false
        s.refresh()
        precondition(phone.map(t) == ["live_error", "live_ended", "live_available"] && phone[1]["reason"] as? String == "denied", "\(phone)")
        allowed = true
        s.refresh()
        reset()

        s.receive(["t": "live_start", "id": 13, "app": "trainer", "session": session()])
        hostable = false
        s.refresh(code: "failed", message: "The Mac's model changed.")
        precondition(phone.map(t) == ["live_error", "live_ended", "live_available"] && phone[0]["message"] as? String == "The Mac's model changed.")
        hostable = true
        s.refresh()
        reset()

        s.receive(["t": "live_start", "id": 14, "app": "trainer", "session": session()])
        s.observeSystem()
        NSWorkspace.shared.notificationCenter.post(name: NSWorkspace.willSleepNotification, object: nil)
        precondition(phone.map(t) == ["live_error", "live_ended"] && phone[1]["reason"] as? String == "lost" && holds == [true, false], "\(phone)")
        reset()

        // The real sleep assertion can be taken and given back.
        let assertion = SleepAssertion()
        assertion.set(true)
        assertion.set(true)
        assertion.set(false)

        // Nothing said is kept: the service has no store to write to, and names none.
        let here = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../VioletAgent/AppSession.swift")
        let source = [URL(fileURLWithPath: "companion/mac/VioletAgent/AppSession.swift"), here]
            .lazy.compactMap { try? String(contentsOf: $0, encoding: .utf8) }.first ?? ""
        precondition(!source.isEmpty)
        for store in ["UnifiedChatStore", "PhoneChats", "ChatDatabase", "transcript", "journal"] {
            precondition(!source.contains(store), "AppSession.swift mentions \(store)")
        }
        print("AppSessionHost: ok")
    }
}
